//! Recheck the proposed files, independently of claims in an agent's answer.
//! Never evaluate a command suggested by a model, a README or a package script.
use crate::*;
use std::{path::Path, sync::atomic::AtomicBool};
use unicode_normalization::UnicodeNormalization;

/// Exact input and output examples belong to the current user request. A
/// project file, model response or earlier turn cannot supply executable args.
pub(crate) struct CliCheck {
    pub input: String,
    pub expected: Vec<String>,
}

impl CliCheck {
    pub(crate) fn for_task(task: &str) -> Result<Option<Self>> {
        let cli = Self::parse(task)?;
        if cli.is_some() && (!cfg!(target_os = "macos") || !requested(task)) {
            return Err("Test CLI: requires enabled tests in the macOS sandbox".into());
        }
        Ok(cli)
    }

    pub(crate) fn marker(line: &str) -> bool {
        let line = line.trim();
        line.eq_ignore_ascii_case("test cli:") || line.eq_ignore_ascii_case("otestuj cli:")
    }

    // Exclude the example from topic selection and from a blind review.
    // A real instruction after stdout still belongs to the task. This view
    // is never the authority for permissions or executing checks.
    pub(crate) fn instructions(task: &str) -> std::borrow::Cow<'_, str> {
        let Some(i) = task.lines().position(Self::marker) else {
            return task.into();
        };
        if !matches!(Self::parse(task), Ok(Some(_))) {
            return task.into();
        }
        let mut lines = task.split_inclusive('\n');
        let end: usize = lines.by_ref().take(i).map(str::len).sum();
        let start = end + lines.take(3).map(str::len).sum::<usize>();
        if start == task.len() {
            task[..end].trim_end().into()
        } else {
            format!("{}{}", &task[..end], &task[start..]).into()
        }
    }

    fn parse(task: &str) -> Result<Option<Self>> {
        let mut lines = task.lines();
        if !lines.any(Self::marker) {
            return Ok(None);
        }
        let field = |line: Option<&str>, key: &str| -> Result<Vec<String>> {
            let raw = line
                .and_then(|s| s.trim().strip_prefix(key))
                .filter(|s| s.len() <= 8192)
                .ok_or("Test CLI: stdin: [...] / stdout: [...]")?;
            let values: Vec<String> = serde_json::from_str(raw)?;
            if !(1..=64).contains(&values.len())
                || values.iter().any(|s| s.contains(['\n', '\r', '\0']))
            {
                return Err("Test CLI: 1–64 single-line strings required".into());
            }
            Ok(values)
        };
        let input = field(lines.next(), "stdin:")?;
        let expected = field(lines.next(), "stdout:")?;
        if lines.any(Self::marker) {
            return Err("Test CLI: only one input/output example per request".into());
        }
        Ok(Some(Self {
            input: input.join("\n") + "\n",
            expected,
        }))
    }
}

pub fn requested(task: &str) -> bool {
    let t = task.to_lowercase();
    if [
        "what is ",
        "explain ",
        "how ",
        "co je ",
        "co dělá ",
        "jak ",
        "vysvětli ",
        "popiš ",
    ]
    .iter()
    .any(|prefix| t.trim_start().starts_with(prefix))
    {
        return false;
    }
    ![
        "nespouštěj",
        "nespoustej",
        "netestuj",
        "bez test",
        "neprováděj",
        "neprovadej",
        "don't run",
        "do not run",
        "do not test",
        "don't test",
        "without test",
        "no tests",
        "skip tests",
        "nicht ",
        "sin pruebas",
        "sans test",
        "ne lance",
    ]
    .iter()
    .any(|k| t.contains(k))
        && (task.lines().any(CliCheck::marker)
            || [
                "otestuj",
                "spusť test",
                "spust test",
                "proveď test",
                "proveď kontrolu",
                "run test",
                "run the test",
                "run unit test",
                "cargo test",
                "node --test",
                "unittest discover",
                "teste das",
                "ejecuta las pruebas",
                "lance les tests",
            ]
            .iter()
            .any(|k| t.contains(k)))
}

pub fn json_files(changes: &[V]) -> Result<usize> {
    let mut count = 0;
    for file in changes {
        let path = s(&file["path"]);
        if path.ends_with(".json") && file["text"].is_string() {
            serde_json::from_str::<V>(s(&file["text"])).map_err(|e| format!("{path} · {e}"))?;
            count += 1;
        }
    }
    Ok(count)
}

#[cfg(target_os = "macos")]
pub fn check_project(root: &Path, stop: &AtomicBool, progress: &impl Fn(String)) -> Result<String> {
    check_with_tests(root, stop, progress, &[], None)
}

#[cfg(target_os = "macos")]
fn check_with_tests(
    root: &Path,
    stop: &AtomicBool,
    progress: &impl Fn(String),
    new_tests: &[(&str, String)],
    cli: Option<&CliCheck>,
) -> Result<String> {
    use std::{fs, process::Command, sync::atomic::Ordering};
    if stop.load(Ordering::Relaxed) {
        return Err(lang::tr("Zastaveno").into());
    }
    let mut results = vec![];
    if root.join("Cargo.toml").is_file() {
        let n = repair::verify_only(root, stop, progress, new_tests, cli)?;
        results.push(format!(
            "Rust · Clippy · cargo test ({n}) · cargo build --release"
        ));
        if let Some(example) = cli {
            results.push(format!("CLI ({})", example.expected.len()));
        }
    } else if cli.is_some() {
        return Err("Test CLI: Rust Cargo.toml required".into());
    }
    let copy = workspace::Workspace::new(root, stop)?;
    let dir = copy.path().canonicalize()?;
    let mut files = vec![];
    let mut dirs = vec![dir.clone()];
    while let Some(p) = dirs.pop() {
        for e in fs::read_dir(p)? {
            let e = e?;
            if e.file_type()?.is_dir() {
                dirs.push(e.path());
            } else if let Some(name) = e.file_name().to_str() {
                files.push(name.to_owned());
            }
        }
    }
    let python = files
        .iter()
        .any(|f| (f.starts_with("test") && f.ends_with(".py")) || f.ends_with("_test.py"));
    let node = files.iter().any(|f| {
        matches!(f.as_str(), "test.js" | "test.mjs" | "test.cjs")
            || [".test.js", ".test.mjs", ".test.cjs"]
                .iter()
                .any(|ext| f.ends_with(ext))
    });
    if !node && !python && results.is_empty() {
        return Err(lang::tr("Nenašel jsem podporované testy.").into());
    }
    for (enabled, label) in [(python, "Python"), (node, "Node.js")] {
        if !enabled {
            continue;
        }
        progress(format!("{label} · {}", lang::tr("Kontroluji kód a testy")));
        let mut cmd = Command::new("/usr/bin/sandbox-exec");
        for name in ["WORK", "REG", "RUST"] {
            cmd.arg("-D").arg(format!("{name}={}", dir.display()));
        }
        let profile = format!(
            "{}\n(allow file-read* (subpath \"/opt/homebrew/Cellar\") (subpath \"/usr/local/Cellar\"))",
            include_str!("app_builder/compiler.sb")
        );
        cmd.args([
            "-p",
            &profile,
            "/usr/bin/env",
            "-i",
            "PATH=/usr/bin:/bin",
            "OPENSSL_CONF=/dev/null",
        ])
        .arg(format!("HOME={}", dir.display()))
        .arg(format!("TMPDIR={}", dir.display()));
        if label == "Python" {
            // /usr/bin/python3 is an Xcode launcher. Resolve the system tool
            // from a fixed working directory before entering the sandbox. Only
            // the sandboxed interpreter ever sees project files or test code.
            let found = Command::new("/usr/bin/xcrun")
                .env_clear()
                .env("PATH", "/usr/bin:/bin")
                .current_dir("/")
                .args(["--find", "python3"])
                .output()?;
            if !found.status.success() {
                return Err(
                    format!("Python · {}", String::from_utf8_lossy(&found.stderr).trim()).into(),
                );
            }
            let interpreter = Path::new(std::str::from_utf8(&found.stdout)?.trim());
            if !interpreter.is_absolute()
                || !interpreter.ends_with("python3")
                || !interpreter.is_file()
            {
                return Err("Missing Python 3".into());
            }
            cmd.arg(interpreter).args(["-I", "-B", "-c", PYTHON]);
        } else {
            cmd.arg(provider::find("node").ok_or("Missing Node.js")?)
                .args([
                    "--openssl-config=/dev/null",
                    "--test",
                    "--test-reporter=tap",
                ]);
        }
        let out = provider::run(&mut cmd, &dir, "", stop).map_err(|e| {
            let diagnostic = e.to_string().replace(&*dir.to_string_lossy(), "<project>");
            format!("{label} · {diagnostic}")
        })?;
        let n = out
            .lines()
            .rev()
            .find_map(|l| l.strip_prefix("# pass ")?.parse::<usize>().ok())
            .filter(|n| *n > 0)
            .ok_or(lang::tr("Projekt nemá žádné spustitelné testy."))?;
        let runner = if label == "Python" {
            "Python · unittest"
        } else {
            "Node.js · node --test"
        };
        results.push(format!("{runner} ({n})"));
    }
    Ok(results.join(" · "))
}

#[cfg(target_os = "macos")]
const PYTHON: &str = r#"import os,sys,unittest,importlib.util,pathlib
sys.path.insert(0, os.getcwd())
suite=unittest.TestSuite()
# Collect once, including non-package directories and duplicate test basenames.
paths=sorted(p for p in pathlib.Path('.').rglob('*.py') if p.name.startswith('test') or p.name.endswith('_test.py'))
for i, path in enumerate(paths):
    base=path.parent
    names=[path.stem]
    while base!=base.parent and (base/'__init__.py').is_file():
        names.insert(0,base.name)
        base=base.parent
    name='.'.join(names) if len(names)>1 else '_onzy_test_'+str(i)
    sys.path.insert(0,str(base.resolve()))
    try:
        spec=importlib.util.spec_from_file_location(name,path)
        module=importlib.util.module_from_spec(spec)
        sys.modules[name]=module
        spec.loader.exec_module(module)
        suite.addTests(unittest.defaultTestLoader.loadTestsFromModule(module))
    finally:
        sys.path.pop(0)
result=unittest.TextTestRunner().run(suite)
if not result.wasSuccessful(): sys.exit(1)
print('# pass',result.testsRun-len(result.skipped))
"#;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TestRequest {
    Add,
    EditAndAddOne,
}

// Only recognize affirmative instructions. Asking to run existing tests or
// mentioning tests in a restriction must never require another edit.
pub(crate) fn new_test_request(task: &str) -> Option<TestRequest> {
    let task = task.to_lowercase();
    for (start, _) in task.match_indices(['a', 'p', 'd']) {
        if !["add ", "přidej ", "doplň "]
            .iter()
            .any(|v| task[start..].starts_with(v))
        {
            continue;
        }
        let prefix = task[..start].trim_end();
        if !prefix.is_empty()
            && !prefix.ends_with(['.', '!', ';', ','])
            && !task[..start].ends_with('\n')
            && !prefix.ends_with(" and")
            && !prefix.ends_with(" a")
            && !matches!(prefix, "please" | "prosím")
        {
            continue;
        }
        let mut words = task[start..].split_whitespace().skip(1);
        let Some(test) = words.find(|w| {
            !matches!(
                *w,
                "a" | "an"
                    | "one"
                    | "jeden"
                    | "1"
                    | "new"
                    | "unit"
                    | "regression"
                    | "nový"
                    | "nové"
                    | "jednotkový"
                    | "jednotkové"
                    | "regresní"
                    | "unitární"
            )
        }) else {
            continue;
        };
        // A test fixture, test server or test runner is not a request
        // to add a Rust test function.
        if test == "test"
            && matches!(
                words.next(),
                Some(
                    "runner"
                        | "server"
                        | "fixture"
                        | "environment"
                        | "framework"
                        | "data"
                        | "command"
                        | "mode"
                        | "flag"
                        | "account"
                )
            )
        {
            continue;
        }
        let test = test.trim_end_matches(['.', '!', ';', ',', ':']);
        if matches!(test, "test" | "tests" | "testy") {
            return Some(if test == "test" && routing::edit_request(prefix) {
                TestRequest::EditAndAddOne
            } else {
                TestRequest::Add
            });
        }
    }
    None
}

// Only an explicit, single identifier in a request for a new test. Do not
// infer function names from descriptions, CLI samples or existing test runs.
pub(crate) fn required_test_name(task: &str) -> Option<&str> {
    let instructions = task.lines().filter(|line| {
        !line.trim_start().starts_with("stdin:") && !line.trim_start().starts_with("stdout:")
    });
    let mut names = instructions
        .flat_map(|line| line.split(['.', ';', '!']))
        .filter_map(|sentence| {
            let clause = sentence.trim();
            let (prefix, token) = clause.rsplit_once(char::is_whitespace)?;
            let name = token.trim_matches(['\u{60}', '\'', '"']);
            if name.len() > 96 || !name.starts_with("test_") || name.len() == 5 {
                return None;
            }
            let lower = prefix.trim().to_lowercase();
            let (verb, rest) = lower.split_once(' ')?;
            if !matches!(
                verb,
                "add" | "write" | "create" | "přidej" | "napiš" | "doplň" | "vytvoř"
            ) || !matches!(
                rest,
                "test"
                    | "a test"
                    | "tests including"
                    | "testy včetně"
                    | "a test named"
                    | "a unit test named"
                    | "one test named"
                    | "test s názvem"
                    | "jeden test s názvem"
                    | "jednotkový test s názvem"
            ) || syn::parse_str::<syn::Ident>(name).ok()? != name
            {
                return None;
            }
            Some(name)
        });
    let name = names.next()?;
    names.all(|n| n == name).then_some(name)
}

// Unit tests often live in the same file as production Rust. Compare
// token streams to allow reformatting without dropping assertions.
pub(crate) fn rust_tests(code: &str) -> std::collections::BTreeMap<String, String> {
    parsed_tests(code).unwrap_or_default().source
}

#[derive(Default)]
struct RustTests {
    source: std::collections::BTreeMap<String, String>,
    candidates: Vec<String>,
}

fn parsed_tests(code: &str) -> syn::Result<RustTests> {
    fn collect(code: &str, items: &[syn::Item], prefix: &str, names: &mut RustTests) {
        for item in items {
            match item {
                syn::Item::Fn(f) if f.attrs.iter().any(|a| a.path().is_ident("test")) => {
                    use syn::spanned::Spanned;
                    let raw = f.span().source_text().unwrap_or_else(|| code.to_owned());
                    let tokens = raw
                        .parse::<proc_macro2::TokenStream>()
                        .map(|t| t.to_string())
                        .unwrap_or(raw);
                    let name = format!("{prefix}{}", f.sig.ident);
                    if !f.block.stmts.is_empty()
                        && !f.attrs.iter().any(|a| a.path().is_ident("ignore"))
                    {
                        names.candidates.push(name.clone());
                    }
                    names.source.insert(name, tokens);
                }
                syn::Item::Mod(m) if let Some((_, inner)) = &m.content => {
                    collect(code, inner, &format!("{prefix}{}::", m.ident), names);
                }
                _ => {}
            }
        }
    }
    let mut names = RustTests::default();
    let file = syn::parse_file(code)?;
    collect(code, &file.items, "", &mut names);
    Ok(names)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TestTarget<'a> {
    Function(&'a str),
    Command(&'a str),
}

impl<'a> TestTarget<'a> {
    // A command may have tests in several files. Naming a path in a
    // subdirectory is not permission to change a shorter suffix path.
    pub fn applies_to(self, task: &str, path: &str) -> bool {
        match self {
            Self::Function(_) => task.contains(path),
            Self::Command(_) => {
                !path.is_empty()
                    && task.match_indices(path).any(|(i, _)| {
                        let before = task[..i].chars().next_back();
                        let after = task[i + path.len()..].chars().next();
                        before.is_none_or(|c| {
                            c.is_whitespace() || matches!(c, '\u{60}' | '"' | '\'' | '(' | '[')
                        }) && after.is_none_or(|c| {
                            c.is_whitespace()
                                || matches!(c, '\u{60}' | '"' | '\'' | ')' | ']' | ',' | ';' | ':')
                                || (c == '.'
                                    && task[i + path.len() + 1..]
                                        .chars()
                                        .next()
                                        .is_none_or(char::is_whitespace))
                        })
                    })
            }
        }
    }

    pub fn label(self) -> &'a str {
        match self {
            Self::Function(id) | Self::Command(id) => id,
        }
    }

    pub fn matches(self, name: &str, source: &str) -> bool {
        match self {
            Self::Function(id) => name == id,
            Self::Command(cmd) => {
                format!("_{}_", name.to_ascii_uppercase()).contains(&format!("_{cmd}_"))
                    && source.contains(&format!("\"{cmd}\""))
            }
        }
    }
}

// Only the expected string of a direct assertion about this command is
// replaceable. Keep every other token, including inputs and setup. Apply
// the same check to free-form fallback patches as to numbered-line edits.
pub(crate) fn command_output(
    statement: &syn::Stmt,
    command: &str,
) -> Option<std::ops::Range<usize>> {
    let (input, expected) = asserted_command(statement)?;
    (input.split_whitespace().next()? == command).then(|| expected.span().byte_range())
}

pub(crate) fn asserted_command(statement: &syn::Stmt) -> Option<(String, syn::LitStr)> {
    let syn::Stmt::Macro(item) = statement else {
        return None;
    };
    if !item.mac.path.is_ident("assert_eq") {
        return None;
    }
    let (call, expected) = item
        .mac
        .parse_body_with(|input: syn::parse::ParseStream<'_>| {
            let call = input.parse::<syn::ExprCall>()?;
            input.parse::<syn::Token![,]>()?;
            let expected = input.parse::<syn::LitStr>()?;
            Ok((call, expected))
        })
        .ok()?;
    // Both dispatch(&mut state, "CMD") and dispatch("CMD", &mut state)
    // occur in real projects. Never guess between two string arguments.
    let mut strings = call.args.iter().enumerate().filter_map(|(i, arg)| {
        if let syn::Expr::Lit(arg) = arg
            && let syn::Lit::Str(input) = &arg.lit
        {
            Some((i, input))
        } else {
            None
        }
    });
    let (index, input) = strings.next()?;
    (strings.next().is_none() && (index == 0 || index + 1 == call.args.len()))
        .then(|| (input.value(), expected))
}

// A dispatcher may be just a thin wrapper. Follow a single private, read-only
// accessor only if the receiver is a typed argument of that very dispatcher.
pub(crate) fn command_accessor(
    source: &str,
    command: &str,
    dispatcher: &std::ops::Range<usize>,
) -> Option<proc_macro2::Span> {
    use syn::{Expr, Item, Pat, Type, spanned::Spanned, visit::Visit};
    struct Sites<'a>(&'a syn::Ident, usize);
    impl<'ast> Visit<'ast> for Sites<'_> {
        fn visit_expr_method_call(&mut self, call: &'ast syn::ExprMethodCall) {
            self.1 += usize::from(call.method == *self.0);
            syn::visit::visit_expr_method_call(self, call);
        }
    }

    let file = syn::parse_file(source).ok()?;
    let function = file.items.iter().find_map(|i| match i {
        Item::Fn(f)
            if f.span().byte_range().contains(&dispatcher.start)
                && f.span().byte_range().end >= dispatcher.end =>
        {
            Some(f)
        }
        _ => None,
    })?;
    let syn::Stmt::Expr(Expr::Match(table), None) = function.block.stmts.last()? else {
        return None;
    };
    let mut arms = table.arms.iter().filter(|arm| {
        let pattern = match &arm.pat {
            Pat::Slice(s) if s.elems.len() == 1 => &s.elems[0],
            pat => pat,
        };
        matches!(pattern, Pat::Lit(p) if matches!(&p.lit, syn::Lit::Str(l) if l.value() == command))
    });
    let arm = arms.next()?;
    let Expr::MethodCall(call) = &*arm.body else {
        return None;
    };
    let Expr::Path(receiver) = &*call.receiver else {
        return None;
    };
    if arms.next().is_some()
        || arm.guard.is_some()
        || !call.args.is_empty()
        || call.turbofish.is_some()
        || call.method != command.to_ascii_lowercase()
    {
        return None;
    }
    let receiver = receiver.path.get_ident()?;
    let ty = function.sig.inputs.iter().find_map(|arg| {
        let syn::FnArg::Typed(a) = arg else {
            return None;
        };
        let (Pat::Ident(p), Type::Reference(t)) = (&*a.pat, &*a.ty) else {
            return None;
        };
        let Type::Path(path) = &*t.elem else {
            return None;
        };
        (p.ident == *receiver)
            .then(|| path.path.get_ident())
            .flatten()
    })?;
    let mut sites = Sites(&call.method, 0);
    sites.visit_file(&file);
    let mut methods = file
        .items
        .iter()
        .filter_map(|i| match i {
            Item::Impl(b)
                if b.trait_.is_none()
                    && b.unsafety.is_none()
                    && b.attrs.is_empty()
                    && matches!(&*b.self_ty, Type::Path(t) if t.path.is_ident(ty)) =>
            {
                Some(&b.items)
            }
            _ => None,
        })
        .flatten()
        .filter_map(|i| match i {
            syn::ImplItem::Fn(f) if f.sig.ident == call.method => Some(f),
            _ => None,
        });
    let method = methods.next()?;
    let this = method.sig.receiver()?;
    (sites.1 == 1
        && methods.next().is_none()
        && method.attrs.is_empty()
        && matches!(method.vis, syn::Visibility::Inherited)
        && method.sig.inputs.len() == 1
        && method.sig.unsafety.is_none()
        && this.reference.is_some()
        && this.mutability.is_none())
    .then(|| method.span())
}

fn command_shape(source: &str, command: &str) -> Option<String> {
    let function = syn::parse_str::<syn::ItemFn>(source).ok()?;
    let mut shape = source.to_owned();
    let mut found = false;
    for stmt in function.block.stmts.iter().rev() {
        if let Some(range) = command_output(stmt, command) {
            source.get(range.clone())?;
            shape.replace_range(range, "");
            found = true;
        }
    }
    found.then_some(shape)
}

// A request to change one named assertion set does not authorize replacing
// the rest of the test suite. Leave ambiguous and plural requests alone.
pub(crate) fn named_test_update(task: &str) -> Option<TestTarget<'_>> {
    let mut names = task.split(['.', ';', '\n']).filter_map(|sentence| {
        let mut words = sentence.split_whitespace();
        let action = words.next()?.to_lowercase();
        if !matches!(
            action.as_str(),
            "oprav" | "uprav" | "update" | "fix" | "edit"
        ) {
            return None;
        }
        let mut noun = words.next()?;
        if noun.eq_ignore_ascii_case("the") {
            noun = words.next()?;
        }
        if !noun.eq_ignore_ascii_case("test") {
            return None;
        }
        let mut id = words.next()?;
        let command = id.eq_ignore_ascii_case("for") || id.eq_ignore_ascii_case("příkazu");
        if command {
            id = words.next()?;
        }
        let name = id
            .trim_matches(['\u{60}', '\'', '"', ':'])
            .trim_end_matches(',');
        if syn::parse_str::<syn::Ident>(name).is_err()
            || matches!(words.next(), Some("and" | "a" | "or" | "nebo"))
        {
            return None;
        }
        if command {
            (name.len() <= 80
                && name.chars().any(|c| c.is_ascii_uppercase())
                && name
                    .chars()
                    .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_'))
            .then_some(TestTarget::Command(name))
        } else {
            Some(TestTarget::Function(name))
        }
    });
    let one = names.next()?;
    names.next().is_none().then_some(one)
}

pub(crate) fn suite_update(task_lower: &str) -> bool {
    // A reference to a single test (including one without an underscore)
    // must not grant write access to the rest of the suite. Only explicit
    // plural requests can opt out of preservation during verification.
    task_lower.split(['.', ';', '\n']).any(|sentence| {
        let mut words = sentence.split_whitespace();
        let first = words.next();
        let verb = if matches!(first, Some("please" | "prosím")) {
            words.next()
        } else {
            first
        };
        matches!(verb, Some("uprav" | "oprav" | "update" | "fix" | "edit"))
            && matches!(words.next(), Some("tests" | "testy"))
    })
}

pub(crate) fn proposals(
    root: &Path,
    changes: &[V],
    task: &str,
    stop: &AtomicBool,
    progress: &impl Fn(String),
) -> Result<String> {
    let task_lower = task.to_lowercase();
    let scope = routing::restrictions(task);
    let required_name = required_test_name(task);
    let require_test = !changes.is_empty()
        && (changes.iter().any(|d| s(&d["path"]).ends_with(".rs"))
            || (task_lower.contains(".rs") && root.join("Cargo.toml").is_file()))
        && (required_name.is_some() || new_test_request(task).is_some());
    let mut new_tests = Vec::new();
    let protected = scope
        .files
        .iter()
        .any(|target| matches!(target.as_str(), "testy" | "tests"));
    let named = named_test_update(task);
    let suite_update = suite_update(&task_lower);
    let preserve = scope.preserve_tests
        || require_test
        || (requested(task) && named.is_none() && !suite_update);
    for d in changes {
        let name: String = s(&d["path"])
            .replace('\\', "/")
            .to_lowercase()
            .nfc()
            .collect();
        let test = name.split('/').any(|p| {
            matches!(p, "test" | "tests" | "__tests__")
                || p.starts_with("test_")
                || (p.starts_with("test") && p.ends_with(".py"))
                || matches!(p, "test.js" | "test.mjs" | "test.cjs")
                || p.contains(".test.")
                || p.ends_with("_test.py")
        });
        if scope.read_only
            || scope.files.iter().any(|target| {
                name == *target
                    || name.ends_with(&format!("/{target}"))
                    || (test && matches!(target.as_str(), "testy" | "tests"))
            })
        {
            return Err(format!("{} · {name}", lang::tr("Soubor je jen pro čtení.")).into());
        }
        if (preserve || protected || named.is_some() && name.ends_with(".rs"))
            && (d["before"].is_string() || require_test && name.ends_with(".rs"))
        {
            let before = s(&d["before"]);
            let after = s(&d["text"]);
            let changed = if name.ends_with(".rs") {
                let old = rust_tests(before);
                // A failed parse is not evidence that all tests were deleted.
                // Give the next attempt the location of the actual syntax error.
                let new = match parsed_tests(after) {
                    Ok(tests) => tests,
                    // Leave ordinary syntax validation to the compiler if
                    // there are no original unit tests to compare.
                    Err(_) if old.is_empty() && !require_test => Default::default(),
                    Err(error) => {
                        let pos = error.span().start();
                        return Err(format!(
                            "{}:{}:{} · {error}",
                            s(&d["path"]),
                            pos.line,
                            pos.column + 1
                        )
                        .into());
                    }
                };
                let allowed = named
                    .filter(|_| !preserve && !protected)
                    .and_then(|target| {
                        if matches!(target, TestTarget::Command(_))
                            && !target.applies_to(task, s(&d["path"]))
                        {
                            return None;
                        }
                        let mut matching = old.iter().filter_map(|(n, src)| {
                            target.matches(n.rsplit("::").next()?, src).then_some(n)
                        });
                        let one = matching.next()?;
                        if let TestTarget::Command(command) = target {
                            let before = command_shape(old.get(one)?, command)?;
                            if before != command_shape(new.source.get(one)?, command)? {
                                return None;
                            }
                        }
                        (matching.next().is_none() && new.candidates.contains(one)).then_some(one)
                    });
                // A separately added display test also needs to run, even
                // when the task names an existing command's test.
                if require_test || matches!(named, Some(TestTarget::Command(_))) {
                    new_tests.extend(
                        new.candidates
                            .into_iter()
                            .filter(|n| !old.contains_key(n))
                            .map(|n| (s(&d["path"]), n)),
                    );
                }
                (protected && old.len() != new.source.len())
                    || old.iter().any(|(key, body)| {
                        Some(key) != allowed && new.source.get(key) != Some(body)
                    })
                    || (test && !after.contains(before))
            } else {
                test && !after.contains(before)
            };
            if changed {
                return Err(format!("{} · {name}", lang::tr("Zachovej stávající testy.")).into());
            }
        }
    }
    if require_test && let Some(id) = required_name {
        // The compiler must report success for this test. A different
        // passing test cannot stand in for one excluded by #[cfg].
        new_tests.retain(|(_, name)| name.rsplit("::").next() == Some(id));
        if new_tests.is_empty() {
            return Err(format!(
                "{} · fn {id}()",
                lang::tr("Přidej nový spustitelný test #[test].")
            )
            .into());
        }
    }
    if require_test && new_tests.is_empty() {
        return Err(lang::tr("Přidej nový spustitelný test #[test].").into());
    }
    let count = json_files(changes)?;
    let mut result = if count > 0 {
        format!("JSON ({count})")
    } else {
        String::new()
    };
    let cli = CliCheck::for_task(task)?;
    #[cfg(target_os = "macos")]
    if requested(task) {
        if changes.is_empty() {
            return check_with_tests(root, stop, progress, &[], cli.as_ref());
        }
        let stage = workspace::Workspace::new(root, stop)?;
        for change in changes {
            drafts::apply(stage.path(), change)?;
        }
        let report = check_with_tests(stage.path(), stop, progress, &new_tests, cli.as_ref())?;
        if !result.is_empty() {
            result.push_str(" · ");
        }
        result.push_str(&report);
    }
    #[cfg(not(target_os = "macos"))]
    let _ = (&mut result, root, cli, stop, progress);
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cli_contract_preserves_spaces_and_rejects_ambiguous_examples() -> Result<()> {
        let task = "Otestuj CLI:\nstdin: [\"příliš\", \" \", \"\"]\nstdout: [\"\", \"OK \"]";
        assert!(requested(task));
        let example = CliCheck::parse(task)?.unwrap();
        assert_eq!(example.input, "příliš\n \n\n");
        assert_eq!(example.expected, ["", "OK "]);
        assert!(CliCheck::parse("Run cargo test.\nstdin: [\"no marker\"]")?.is_none());
        assert!(!requested(&format!("Do not run commands.\n{task}")));
        assert!(!requested(&format!("Explain how it works.\n{task}")));
        for bad in [
            format!("{task}\n{task}"),
            task.replace("příliš", "a\\nb"),
            task.replace("příliš", "a\\u0000b"),
            task.replace("příliš", &"a".repeat(8193)),
            task.replace("stdout:", "command:"),
            "Test CLI:\nstdin: []\nstdout: [\"x\"]".into(),
            "Test CLI:\nstdin: [\"x\"]\nstdout: [false]".into(),
        ] {
            assert!(CliCheck::parse(&bad).is_err());
        }
        Ok(())
    }

    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "requires installed Rust tooling and the macOS compiler sandbox"]
    fn cli_contract_checks_the_sandboxed_release_before_saving() -> Result<()> {
        let d = tempfile::tempdir()?;
        let root = d.path();
        std::fs::create_dir(root.join("src"))?;
        let file = root.join("src/main.rs");
        std::fs::write(
            root.join("Cargo.toml"),
            "[package]\nname=\"io-probe\"\nversion=\"0.1.0\"\nedition=\"2024\"\n",
        )?;
        let original = "fn main() { println!(\"čau\"); }\n#[test] fn internal() {}\n";
        std::fs::write(&file, original)?;
        let task = "Run cargo test.\nTest CLI:\nstdin: [\"čau\", \"\", \"  \"]\nstdout: [\"čau\", \"\", \"  \"]";
        let check =
            |changes: &[V]| proposals(root, changes, task, &AtomicBool::new(false), &|_| {});
        let error = check(&[]).unwrap_err().to_string();
        assert!(error.contains("stdout") && error.contains('2'), "{error}");
        let corrected = r#"fn main() {
            assert!(std::env::var("HOME").is_err());
            assert!(std::fs::read("/etc/hosts").is_err());
            std::io::copy(&mut std::io::stdin(), &mut std::io::stdout()).unwrap();
        }
        #[test] fn internal() {}"#;
        let report = check(&[json!({"path":"src/main.rs","before":original,"text":corrected})])?;
        assert!(report.contains("CLI (3)"), "{report}");
        for (code, message) in [
            (
                "println!(\"{}\", \"x\".repeat(18_000));",
                "stdout too large",
            ),
            (
                "std::thread::sleep(std::time::Duration::from_secs(8));",
                "timed out",
            ),
            ("std::process::exit(2);", "non-zero exit"),
        ] {
            let candidate = format!("fn main() {{ {code} }}\n#[test] fn internal() {{}}\n");
            let error = check(&[json!({"path":"src/main.rs","before":original,"text":candidate})])
                .unwrap_err()
                .to_string();
            assert!(error.contains(message), "{error}");
        }
        assert_eq!(std::fs::read_to_string(file)?, original);
        assert!(!root.join("Cargo.lock").exists());
        assert!(!root.join("target").exists());
        Ok(())
    }

    #[test]
    fn a_decomposed_path_cannot_bypass_a_one_turn_restriction() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let check = |path: &str| {
            proposals(
                dir.path(),
                &[json!({"path":path,"before":null,"text":"data"})],
                "Vytvoř soubor. Neměň soubor nápis.txt.",
                &AtomicBool::new(false),
                &|_| {},
            )
        };
        assert!(check("docs/na\u{301}pis.txt").is_err());
        check("docs/napis.txt")?;
        Ok(())
    }

    #[test]
    fn command_scope_does_not_expand_to_similarly_named_paths_or_commands() {
        let target = TestTarget::Command("UNIT_RATE");
        assert!(target.matches("test_unit_rate_as_text", r#"call("UNIT_RATE")"#));
        assert!(!target.matches("test_unit_rates", r#"call("UNIT_RATE")"#));
        for task in [
            "Edit src/lib.rs.",
            "V \u{60}src/lib.rs\u{60} oprav",
            "In src/lib.rs, change",
        ] {
            assert!(target.applies_to(task, "src/lib.rs"));
            assert!(!target.applies_to(task, "lib.rs"));
        }
        for task in [
            "Edit example/src/lib.rs",
            "Change src/lib.rs.bak",
            "Update src/lib.rs2",
        ] {
            assert!(!target.applies_to(task, "src/lib.rs"));
        }
    }

    #[test]
    fn a_command_reference_allows_only_a_single_associated_test() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let body = r#"mod tests {
            #[test] fn test_rate() { assert_eq!(dispatch("RATE"), "ONE"); }
            #[test] fn test_tax() { assert_eq!(dispatch("TAX"), "ONE"); }
        }"#;
        let change = |request: &str, before: &str, after: &str| {
            proposals(
                dir.path(),
                &[json!({"path":"src/main.rs","before":before,"text":after})],
                request,
                &AtomicBool::new(false),
                &|_| {},
            )
        };
        for request in [
            "V src/main.rs oprav RATE. Uprav test příkazu RATE, aby odpovídal novému pravidlu.",
            "In src/main.rs fix RATE. Update the test for RATE to match the new rule.",
        ] {
            change(request, body, &body.replacen("ONE", "ONE_NEW", 1))?;
            for attempt in [
                body.replace(r#"assert_eq!(dispatch("RATE"), "ONE")"#, "assert!(true)"),
                body.replace(r#"dispatch("RATE")"#, r#"dispatch("TAX")"#),
                body.replace(r#"dispatch("RATE")"#, r#"dispatch("RATE x")"#),
                body.replace(
                    r#"dispatch("RATE"), "ONE""#,
                    r#"dispatch("RATE"), dispatch("RATE")"#,
                ),
                body.replace("fn test_rate() {", "fn test_rate() { return;"),
            ] {
                assert!(change(request, body, &attempt).is_err(), "{attempt}");
            }
            assert!(change(request, body, &body.replace("ONE", "ALL")).is_err());
            assert!(
                change(
                    request,
                    body,
                    &body.replace("fn test_rate", "#[ignore] fn test_rate")
                )
                .is_err()
            );
            let two = body
                .replace("test_tax", "test_rate_again")
                .replace("TAX", "RATE");
            assert!(change(request, &two, &two.replacen("ONE", "WRONG", 1)).is_err());
            assert!(change(request, body, &body.replace("test_tax", "test_missing")).is_err());
        }
        Ok(())
    }

    #[test]
    fn a_named_test_correction_cannot_drop_or_weaken_the_other_tests() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let task = "In main.rs, fix rounding. Update test test_small to reflect the new rule.";
        let old = "mod tests { #[test] fn test_small(){ assert_eq!(round(), 1); } #[test] fn normal(){ assert_eq!(round(), 5); } }";
        let propose = |task: &str, text: &str| {
            proposals(
                dir.path(),
                &[json!({"path":"main.rs","before":old,"text":text})],
                task,
                &AtomicBool::new(false),
                &|_| {},
            )
        };
        assert_eq!(
            named_test_update(task),
            Some(TestTarget::Function("test_small"))
        );
        assert_eq!(
            named_test_update("Update test test_small and other_test"),
            None
        );
        assert_eq!(
            named_test_update("Update test test_one. Edit test test_two."),
            None
        );
        let updated = old.replace("(), 1", "(), 2");
        let short = "Update test normal.";
        let second = old.replace("(), 5", "(), 8");
        propose(short, &second)?;
        assert!(propose(short, &updated).is_err());
        for request in [
            "Fix test runner. Run tests.",
            "Update test test_small and other_test. Run tests.",
        ] {
            let err = propose(request, &second).unwrap_err();
            assert!(err.to_string().contains("Zachovej"), "{err}");
        }
        propose(task, &updated)?;
        assert!(propose(task, &updated.replace("(), 5", "(), 7")).is_err());
        assert!(
            propose(
                task,
                &updated.replace("fn test_small", "#[ignore] fn test_small")
            )
            .is_err()
        );
        assert!(propose(task, &updated.replace("fn test_small", "fn test_missing")).is_err());
        assert!(propose(&format!("{task} Do not modify previous tests."), &updated).is_err());
        Ok(())
    }

    #[test]
    fn in_source_tests_cannot_be_substituted_or_weakened_by_an_agent() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let old = "mod checks { #[test] fn boundary() { assert!(valid()); } }";
        let propose = |task: &str, text: &str| {
            proposals(
                dir.path(),
                &[json!({"path":"src/main.rs","before":old,"text":text})],
                task,
                &AtomicBool::new(false),
                &|_| {},
            )
        };
        let syntax = propose(
            "Fix the program and run tests.",
            &format!("{old}\nfn new() {{ let n = ; }}"),
        )
        .unwrap_err()
        .to_string();
        assert!(syntax.contains("src/main.rs:2:"), "{syntax}");
        assert!(!syntax.contains("Zachovej"));
        for bad in [
            old.replace("boundary", "other"),
            old.replace("valid()", "true"),
            old.replace("#[test]", "#[test] #[ignore]"),
        ] {
            for task in [
                "Oprav funkci. Testy neměň.",
                "Fix the program and run tests. Add a regression test.",
            ] {
                assert!(
                    propose(task, &bad)
                        .unwrap_err()
                        .to_string()
                        .contains("Zachovej")
                );
            }
        }
        assert!(
            propose(
                "Oprav funkci. Testy neměň.",
                &old.replace("fn boundary", "fn   boundary")
            )
            .is_ok()
        );
        assert_eq!(
            rust_tests(&format!("{old}\n#[test] fn extra() {{}}")).len(),
            2
        );
        Ok(())
    }

    #[test]
    fn new_project_cannot_substitute_a_similarly_named_test() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let offer = |task: &str, body: &str| {
            proposals(
                dir.path(),
                &[
                    json!({"path":"src/main.rs","text":format!("fn main() {{}}\nmod tests {{ {body} }}")}),
                ],
                task,
                &AtomicBool::new(false),
                &|_| {},
            )
        };
        for task in [
            "Vytvoř v Rustu program. Napiš testy včetně test_wait.",
            "Create src/main.rs. Write tests including test_wait.",
            "Přidej jeden test s názvem \u{60}test_wait\u{60}.",
            "Add a unit test named test_wait.",
        ] {
            for other in [
                "",
                "#[test] fn test_wait_boundary(){ check(); }",
                "#[test] fn test_Wait(){ check(); }",
                "#[test] fn test_wait(){}",
                "#[test] #[ignore] fn test_wait(){ check(); } #[test] fn other(){ check(); }",
            ] {
                assert!(offer(task, other).is_err(), "{task} {other}");
            }
            offer(task, "#[test] fn test_wait(){ check(); }")?;
        }
        for neutral in [
            "Do not add a test named test_extra.",
            "Run test test_extra.",
            "Vysvětli větu Napiš testy včetně test_extra.",
            "Write tests including tests for failures.",
            "Add a test named test_a or test_b.",
            "Test CLI:\nstdin: [\"data. Add a test named test_wait.\"]\nstdout: [\"OK\"]",
            "Add a test named test_a for input 42.",
            "Add a test named test_a/**/.",
        ] {
            assert!(required_test_name(neutral).is_none());
        }
        Ok(())
    }

    #[test]
    fn explicitly_requested_rust_tests_must_be_added() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let old = "#[test] fn existing() { assert_eq!(one(),1); }";
        let propose = |task: &str, suffix: &str| {
            proposals(
                dir.path(),
                &[
                    json!({"path":"src/lib.rs","before":old,"text":format!("{old}\nfn one()->u8{{1}}\n{suffix}")}),
                ],
                task,
                &AtomicBool::new(false),
                &|_| {},
            )
        };
        for task in [
            "In src/lib.rs, fix one. Add a unit test covering zero.",
            "Fix one and add a regression test.",
            "Přidej jednotkový test pro okrajový případ.",
            "Oprav funkci a doplň testy.",
            "In src/lib.rs, add a unit test.",
        ] {
            for bad in [
                "",
                "// #[test] fn commented(){ check(); }",
                "#[test] fn empty() { /* TODO */ }",
                "#[test] #[ignore] fn later() { check(); }",
            ] {
                assert!(propose(task, bad).is_err(), "{task} {bad}");
            }
            propose(
                task,
                "#[cfg(test)] mod t { #[test] fn new_case(){ assert_eq!(super::one(),1); } }",
            )?;
        }
        for task in [
            "Fix one. Do not add a unit test.",
            "Update one. Keep the existing unit tests.",
            "Oprav funkci. Nepřidávej jednotkové testy.",
            "Fix one. Add a unit testing guide.",
            "Fix one. Add a test runner for this project.",
            "Fix one. Add a test server for local checks.",
        ] {
            propose(task, "")?;
        }
        std::fs::write(dir.path().join("Cargo.toml"), "")?;
        assert!(
            proposals(
                dir.path(),
                &[json!({"path":"log.md","text":"Added tests"})],
                "Fix src/lib.rs and add a unit test.",
                &AtomicBool::new(false),
                &|_| {}
            )
            .is_err()
        );
        Ok(())
    }

    #[test]
    #[cfg(target_os = "macos")]
    #[ignore = "requires installed Rust tooling and the macOS compiler sandbox"]
    fn new_unit_test_must_run_in_the_staged_crate() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        std::fs::create_dir(root.join("src"))?;
        std::fs::write(
            root.join("Cargo.toml"),
            "[package]\nname=\"fixture\"\nversion=\"0.1.0\"\nedition=\"2024\"\n",
        )?;
        std::fs::write(
            root.join("Cargo.lock"),
            "version = 4\n\n[[package]]\nname = \"fixture\"\nversion = \"0.1.0\"\n",
        )?;
        let old =
            "pub fn twice(n:i32)->i32 {n*2}\n#[test] fn original(){assert_eq!(twice(1),2);}\n";
        std::fs::write(root.join("src/lib.rs"), old)?;
        let check = |cfg: &str| {
            let source = format!(
                "{old}{cfg}\nmod checks {{ #[test] fn zero() {{ assert_eq!(super::twice(0),0); }} }}\n"
            );
            proposals(
                root,
                &[json!({"path":"src/lib.rs","before":old,"text":source})],
                "Add a unit test. Run tests.",
                &AtomicBool::new(false),
                &|_| {},
            )
        };
        let failure = check("#[cfg(any())]").unwrap_err().to_string();
        assert!(failure.contains("#[test]"), "{failure}");
        assert!(check("#[cfg(test)]")?.contains("cargo test (2)"));
        let task = "Write tests including test_zero. Run cargo test.";
        let named = |cfg: &str| {
            let source = format!(
                "{old}#[test] fn other() {{ assert_eq!(twice(1),2); }}\n{cfg}\n#[test] fn test_zero() {{ assert_eq!(twice(0),0); }}\n"
            );
            proposals(
                root,
                &[json!({"path":"src/lib.rs","before":old,"text":source})],
                task,
                &AtomicBool::new(false),
                &|_| {},
            )
        };
        assert!(named("#[cfg(any())]").is_err());
        assert!(named("#[cfg(test)]")?.contains("cargo test (3)"));
        assert_eq!(std::fs::read_to_string(root.join("src/lib.rs"))?, old);
        Ok(())
    }

    #[test]
    fn file_prefix_without_comma_does_not_hide_the_requested_edit_and_test() {
        for task in [
            "V src/main.rs přidej příkaz DELTA. Přidej jednotkový test pro více termínů.",
            "V souboru src/lib.rs uprav výpočet. Doplň test pro nulu.",
            "In src/main.rs add a new operation. Add a unit test.",
        ] {
            assert_eq!(
                new_test_request(task),
                Some(TestRequest::EditAndAddOne),
                "{task}"
            );
        }
        for task in [
            "V src/main.rs nic neměň.",
            "In file test.py explain this function.",
            "In release 1.0, add a test.",
        ] {
            assert!(!routing::edit_request(task), "{task}");
        }
    }

    #[test]
    fn existing_tests_may_be_extended_but_not_replaced() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let old = "#[test] fn boundary() { assert_eq!(a(), 12); }";
        let more = format!("{old}\n#[test] fn another() {{ assert_eq!(b(), 7); }}");
        let check = |task: &str, new: &str| {
            proposals(
                tmp.path(),
                &[json!({"path":"src/main.rs","before":old,"text":new})],
                task,
                &AtomicBool::new(false),
                &|_| {},
            )
        };
        for task in [
            "In src/main.rs, implement DURATION. Do not modify previous tests. Add a unit test.",
            "Add a command. Don't change the existing tests.",
            "Přidej příkaz. Neměň původní testy.",
            "V src/main.rs oprav příkaz NEXT. Přidej jednotkový test. Původní testy neměň.",
            "Přidej příkaz. Stávající testy neupravuj!",
            "V souboru src/main.rs, přidej další příkaz. Neupravuj stávající testy.",
        ] {
            assert!(routing::edit_request(task), "{task}");
            check(task, &more)?;
            assert!(check(task, &more.replace("12", "13")).is_err());
            assert!(check(task, "#[test] fn replacement() {}").is_err());
        }
        assert!(check("Add a command. Do not change tests.", &more).is_err());
        for task in [
            "Přidej příkaz. Testy neměň.",
            "Přidej příkaz. Zdroj i původní testy neměň.",
            "Přidej příkaz. Původní testy neměň ani nerozšiřuj.",
        ] {
            assert!(check(task, &more).is_err(), "{task}");
        }
        for task in [
            "Do not modify previous tests or any code.",
            "Add a command. Don't modify existing tests or source files.",
            "Add a command. Do not modify previous tests.rs.",
            "Do not modify previous tests. Read only.",
            "Explain how to add a test. Do not modify previous tests.",
            "Don't change the existing tests.",
        ] {
            assert!(routing::read_only_request(task), "{task}");
        }
        Ok(())
    }

    #[test]
    fn file_scoped_restrictions_and_review_only_are_enforced() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let stop = AtomicBool::new(false);
        let propose = |task: &str, name: &str| {
            proposals(
                tmp.path(),
                &[json!({"path":name,"text":"new","before":"old"})],
                task,
                &stop,
                &|_| {},
            )
        };
        for task in [
            "Oprav chybu. Neměň Cargo.toml.",
            "Fix this, do not edit the Cargo.toml.",
        ] {
            assert!(!routing::read_only_request(task));
            assert!(propose(task, "Cargo.toml").is_err());
            assert!(propose(task, "src/lib.rs").is_ok());
        }
        assert!(propose("Oprav funkci. Testy neměň.", "tests/edge.rs").is_err());
        assert!(propose("Oprav funkci. Testy neměň.", "src/lib.rs").is_ok());
        for task in [
            "Nic neměň.",
            "Vysvětli mi kód.",
            "Run tests",
            "Otestuj projekt.",
        ] {
            assert!(routing::read_only_request(task), "{task}");
            assert!(propose(task, "src/lib.rs").is_err());
        }
        assert!(!requested("Jak funguje cargo test?"));
        assert!(!routing::read_only_request("Otestuj a oprav chybu."));
        Ok(())
    }

    #[test]
    fn only_explicit_project_test_requests_enable_runners() {
        for task in [
            "Oprav a otestuj",
            "Run the tests",
            "Spusť testy",
            "Proveď cargo test",
            "Don't publish, run tests",
        ] {
            assert!(requested(task), "{task}");
        }
        for task in [
            "Oprav výpočet",
            "Nespouštěj cargo test",
            "Do not run the tests",
            "Skip tests",
            "Bez testů",
            "Write unit tests",
        ] {
            assert!(!requested(task), "{task}");
        }
    }
    #[test]
    fn invalid_json_fails_the_batch_without_writing_anything() -> Result<()> {
        let d = tempfile::tempdir()?;
        let changes = [
            json!({"path":"ok.json","text":"[0]"}),
            json!({"path":"bad.json","text":"{oops"}),
        ];
        assert_eq!(json_files(&changes[..1])?, 1);
        assert!(proposals(d.path(), &changes, "", &AtomicBool::new(false), &|_| {}).is_err());
        assert_eq!(d.path().read_dir()?.count(), 0);
        Ok(())
    }
    #[cfg(target_os = "macos")]
    #[test]
    fn project_verification_covers_root_and_nested_python_tests() -> Result<()> {
        let d = tempfile::tempdir()?;
        let root = d.path();
        let test = "import unittest\nclass Case(unittest.TestCase):\n def test_valid(self): self.assertTrue(True)\n";
        std::fs::create_dir_all(root.join("tests"))?;
        std::fs::create_dir_all(root.join("backend/tests"))?;
        std::fs::write(root.join("test_same.py"), test)?;
        std::fs::write(root.join("tests/test_same.py"), test)?;
        let nested = root.join("backend/tests/cart_test.py");
        std::fs::write(&nested, test.replace("(True)", "(False)"))?;
        let verify = || check_project(root, &AtomicBool::new(false), &|_| {});
        assert!(verify().is_err());
        std::fs::write(&nested, test)?;
        assert_eq!(verify()?, "Python · unittest (3)");
        Ok(())
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn missing_tests_and_stopped_checks_cannot_claim_success() -> Result<()> {
        let d = tempfile::tempdir()?;
        std::fs::write(d.path().join("latest.js"), "")?;
        assert!(check_project(d.path(), &AtomicBool::new(false), &|_| {}).is_err());
        assert!(check_project(d.path(), &AtomicBool::new(true), &|_| panic!()).is_err());
        Ok(())
    }
}
