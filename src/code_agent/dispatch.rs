//! Narrow Rust CLI changes to one command arm and a new test.
use super::{BTreeMap, Result, project_checks, routing};

// rustfmt may add punctuation to a multiline match arm and a literal test
// array. Compare only the two new fragments. In particular a trailing comma
// inside a macro is NOT optional and #[test] bodies can contain macros.
#[cfg(target_os = "macos")]
pub(super) fn formatted_tokens(arm: &str, test: &str) -> Option<String> {
    use syn::visit::{self, Visit};

    struct Optional(Vec<proc_macro2::Span>);
    impl<'ast> Visit<'ast> for Optional {
        fn visit_expr_array(&mut self, a: &'ast syn::ExprArray) {
            if let Some(syn::punctuated::Pair::Punctuated(_, comma)) = a.elems.pairs().next_back() {
                self.0.push(comma.span);
            }
            visit::visit_expr_array(self, a);
        }

        fn visit_expr_match(&mut self, m: &'ast syn::ExprMatch) {
            if let Some(comma) = m.arms.last().and_then(|arm| arm.comma) {
                self.0.push(comma.span);
            }
            visit::visit_expr_match(self, m);
        }

        fn visit_block(&mut self, block: &'ast syn::Block) {
            // rustfmt inserts a semicolon after a final explicit return.
            // Ordinary tail expressions must keep their original type.
            if let Some(syn::Stmt::Expr(syn::Expr::Return(_), Some(semi))) = block.stmts.last() {
                self.0.push(semi.span);
            }
            visit::visit_block(self, block);
        }

        fn visit_arm(&mut self, arm: &'ast syn::Arm) {
            if let syn::Expr::Block(b) = &*arm.body
                && b.attrs.is_empty()
                && b.label.is_none()
                && matches!(
                    b.block.stmts.as_slice(),
                    [syn::Stmt::Expr(syn::Expr::If(_), None)]
                )
            {
                let braces = b.block.brace_token.span;
                self.0.extend([braces.open(), braces.close()]);
            }
            visit::visit_arm(self, arm);
        }
    }

    syn::parse_str::<syn::Arm>(arm).ok()?;
    syn::parse_str::<syn::ItemFn>(test).ok()?;
    let mut body = format!("fn check() {{ match () {{\n{arm}\n}} }}\n{test}");
    let mut optional = Optional(Vec::new());
    optional.visit_file(&syn::parse_file(&body).ok()?);
    for token in optional.0 {
        let range = token.byte_range();
        if !matches!(body.get(range.clone())?, "," | "{" | "}" | ";") {
            return None;
        }
        body.replace_range(range, " ");
    }
    Some(body.parse::<proc_macro2::TokenStream>().ok()?.to_string())
}

// In a CLI with a single command dispatcher the model supplies one arm
// and its test. Adding cannot replace an existing command. Fixing targets
// only a unique arm, preserving the dispatcher's pattern type.
fn command_name(pattern: &syn::Pat, batch: bool) -> Option<String> {
    let head = match (pattern, batch) {
        (syn::Pat::Slice(slice), false) => slice.elems.first()?,
        (syn::Pat::Lit(_), true) => pattern,
        _ => return None,
    };
    let syn::Pat::Lit(literal) = head else {
        return None;
    };
    let syn::Lit::Str(name) = &literal.lit else {
        return None;
    };
    Some(name.value())
}

pub(super) struct CommandSlot<'a> {
    pub(super) name: String,
    pub(super) boundary: &'a str,
    pub(super) previous: Option<&'a str>,
    // A production function processing stdin as one string. This is
    // distinct from a helper defined inside the test module.
    pub(super) batch: Option<&'a str>,
    arity: Option<usize>,
    omitted: Vec<std::ops::Range<usize>>,
}

impl CommandSlot<'_> {
    // Keep the actual panic and the production arm. The transcript is
    // already included in the task. Repeating the generated test, runner
    // warnings and build paths wastes context and can hide the failure.
    #[cfg(any(test, target_os = "macos"))]
    pub(super) fn panic_context(error: &str, edits: &super::V) -> Option<super::V> {
        let [arm, _] = super::list(edits) else {
            return None;
        };
        let path = arm["path"].as_str()?;
        let (_, panic) = error.split_once(&format!("panicked at {path}:"))?;
        let detail = panic
            .lines()
            .take_while(|line| !line.is_empty() && !line.starts_with("note:"))
            .take(5)
            .collect::<Vec<_>>()
            .join("\n");
        let code = arm["after"].as_str()?;
        let code = code.strip_suffix(arm["before"].as_str()?).unwrap_or(code);
        Some(serde_json::json!({
            "error": crate::store::excerpt(&detail, 800),
            "tested_code": crate::store::excerpt(code.trim(), 1800)
        }))
    }

    // Cargo's short diagnostics omit the original Clippy help. Repeating
    // the same rejected loop with a type annotation does not fix the lint.
    pub(super) fn retry_hint(error: &str) -> &'static str {
        if error.contains("the loop variable") && error.contains("used to index") {
            "Clippy rejected a range loop that only indexes a collection. Remove that loop. Iterate the slice directly with iter or iter_mut, use enumerate if the index is needed, or use slice.fill(value) for a uniform assignment. A type annotation will not fix this."
        } else if error.contains("out of range for slice")
            || error.contains("attempt to subtract with overflow")
        {
            "The tested code panicked on a boundary. Check bounds BEFORE subtraction. For overlapping slices use slice.windows(width) with width > 0 instead of a manual range or indexing. It includes the last window and handles the whole slice."
        } else {
            ""
        }
    }

    // When the project already has a batch driver, compile the actual
    // user-provided transcript into a regression test. The model never
    // chooses expected outputs, quotes the samples or has to simulate I/O.
    pub(super) fn transcript_test(
        &self,
        task: &str,
        signature: &str,
        source: &str,
    ) -> Option<String> {
        let cli = project_checks::CliCheck::for_task(task).ok()??;
        let instruction = project_checks::CliCheck::instructions(task);
        let requested_name = project_checks::required_test_name(&instruction);
        let generic = instruction.split(['.', ';', '\n']).any(|s| {
            let clause = s.trim().to_lowercase();
            // A comma can also introduce a specific test requirement.
            // Only strip a request to preserve the original tests.
            let request = match clause.split_once(',') {
                Some((first, rest))
                    if matches!(
                        rest.trim(),
                        "neměň původní testy"
                            | "původní testy neměň"
                            | "keep existing tests"
                            | "keep the original tests"
                    ) =>
                {
                    first.trim_end()
                }
                _ => &clause,
            };
            matches!(
                request,
                "přidej jeden test"
                    | "přidej test"
                    | "přidej jednotkový test"
                    | "přidej jeden jednotkový test"
                    | "add a test"
                    | "add one test"
                    | "add a unit test"
                    | "add one unit test"
            )
        });
        if (!generic && requested_name.is_none())
            || !cli
                .input
                .lines()
                .any(|line| line.split_whitespace().next() == Some(&self.name))
            || cli.input.lines().count() != cli.expected.len()
        {
            return None;
        }
        let sig = syn::parse_str::<syn::Signature>(signature).ok()?;
        let name = sig.ident;
        let needle = match requested_name {
            Some(id) => format!("fn {id}"),
            None => format!("fn test_{}_cli", self.name.to_ascii_lowercase()),
        };
        let syn::FnArg::Typed(arg) = sig.inputs.first()? else {
            return None;
        };
        let syn::ReturnType::Type(_, out) = sig.output else {
            return None;
        };
        use syn::spanned::Spanned;
        let compact = |t: &syn::Type| {
            Some(
                t.span()
                    .source_text()?
                    .split_whitespace()
                    .collect::<String>(),
            )
        };
        if sig.inputs.len() != 1
            || !sig.generics.params.is_empty()
            || compact(&out)? != "Vec<String>"
            || source.contains(&needle)
        {
            return None;
        }
        let (inputs, call) = match (self.batch.is_some(), compact(&arg.ty)?.as_str()) {
            (true, "&str") => (format!("{:?}", cli.input), format!("super::{name}(input)")),
            (false, "&[&str]") => (
                format!("{:?}", cli.input.lines().collect::<Vec<_>>()),
                format!("{name}(&input)"),
            ),
            _ => return None,
        };
        let outputs = cli.expected;
        // Debug string literals are escaped for Rust, including quotes,
        // backslashes and control characters. No example is parsed as code.
        let test = format!(
            "#[test]\n{needle}() {{\n    let input = {inputs};\n    assert_eq!({call}, vec!{outputs:?});\n}}"
        );
        (test.len() <= 2500).then_some(test)
    }

    pub(super) fn check(&self, anchor: &str, position: &str, text: &str) -> Result<()> {
        let CommandSlot {
            name,
            boundary,
            arity,
            ..
        } = self;
        let arm = syn::parse_str::<syn::Arm>(text).map_err(|e|format!(
            "Expected one complete match arm for {name} including the pattern, => and the entire corrected expression. {e}"
        ))?;
        if anchor != *boundary
            || position != self.position()
            || !arm.attrs.is_empty()
            || arm.guard.is_some()
            || command_name(&arm.pat, self.batch.is_some()).as_ref() != Some(name)
        {
            return Err(
                "Supply just one match arm for the requested command at the designated slot."
                    .into(),
            );
        }
        if let Some(n) = arity
            && let syn::Pat::Slice(slice) = &arm.pat
            && (slice.elems.len() != n + 1
                || slice.elems.iter().skip(1).any(|p| {
                    !matches!(
                        p,
                        syn::Pat::Wild(_) | syn::Pat::Ident(syn::PatIdent { subpat: None, .. })
                    )
                }))
        {
            return Err(format!("{name} expects {n} argument(s) after its name. Use exactly {} tokens in its slice pattern, without '..'.", n+1).into());
        }
        if let Some(previous) = self.previous {
            let tokens = |body: &str| {
                body.trim()
                    .trim_end_matches(',')
                    .parse::<proc_macro2::TokenStream>()
                    .ok()
                    .map(|t| t.to_string())
            };
            if tokens(previous) == tokens(text) {
                return Err("The replacement command still has the original implementation. Correct the production logic as well as adding its test.".into());
            }
        }
        Ok(())
    }

    pub(super) fn instructions(&self) -> String {
        let name = &self.name;
        let shape = match self.arity {
            Some(0) => {
                format!(r#"Use exactly ["{name}"] as the pattern, with no arguments."#)
            }
            Some(n) => format!("Match exactly {n} arguments after the command name."),
            None => "Match the exact number of tokens in valid calls.".to_string(),
        };
        let where_ = if self.previous.is_some() {
            "replacing the complete original arm. Reproduce the failure exactly, retaining all IDs, inputs, their order and units. The new test must FAIL on the original and PASS after the fix"
        } else {
            "immediately before the existing wildcard"
        };
        if self.batch.is_some() {
            let count = self
                .arity
                .map(|n| format!(" There must be exactly {n} argument(s)."))
                .unwrap_or_default();
            return format!(
                "Check argument count inside the arm.{count} Push one String per line into the same output vector. Never return from the enclosing function."
            );
        }
        format!(
            "In match_arm write one Rust arm for command {name}, {where_}. {shape} Leave invalid forms to the existing wildcard. Do not copy the enclosing match or change other commands."
        )
    }

    pub(super) fn position(&self) -> &'static str {
        if self.previous.is_some() {
            "replace"
        } else {
            "before"
        }
    }

    pub(super) fn excerpt(&self, source: &str) -> Option<String> {
        let mut text = source.to_owned();
        for range in self.omitted.iter().rev() {
            text.get(range.clone())?;
            text.replace_range(range.clone(), "/* omitted */");
        }
        Some(text)
    }
}

// A regression task may name an exact expected output. Show the reviewer
// the new implementation, then check its verdict against the passing test.
pub(super) fn regression_fact(
    changes: &[super::V],
    edits: &[super::V],
    task: &str,
) -> Option<(String, String, String)> {
    let [change] = changes else { return None };
    let [code, test] = edits else { return None };
    let source = change["before"].as_str()?;
    if source.len() > super::MAX_TEST_SOURCE || edits.iter().any(|e| e["path"] != change["path"]) {
        return None;
    }
    let insertion = super::test_insertion(source, task)?;
    let slot = insertion.command?;
    let before = slot.previous?;
    if code["before"] != before || test["before"] != insertion.import {
        return None;
    }
    let arm = code["after"].as_str()?;
    let added = test["after"].as_str()?;
    if change["text"]
        != source
            .replacen(before, arm, 1)
            .replacen(insertion.import, added, 1)
    {
        return None;
    }
    slot.check(slot.boundary, slot.position(), arm).ok()?;
    let function = added.strip_prefix(insertion.import)?.trim();
    let f = syn::parse_str::<syn::ItemFn>(function).ok()?;
    if f.attrs.len() != 1
        || !f.attrs[0].path().is_ident("test")
        || arm.len() + function.len() > 4000
    {
        return None;
    }
    let mut results = f
        .block
        .stmts
        .iter()
        .filter_map(project_checks::asserted_command)
        .filter(|(input, _)| input.trim() == slot.name);
    let expected = results.next()?.1.value();
    if results.next().is_some()
        || expected.parse::<u64>().is_err()
        || !task
            .split(|c: char| !c.is_alphanumeric())
            .any(|s| s == expected)
    {
        return None;
    }
    let tokens = arm.parse::<proc_macro2::TokenStream>().ok()?;
    Some((slot.name, expected, tokens.to_string()))
}

// Replay just the new test against the unchanged dispatcher, even if an
// intermediate compiler retry produced the final edit pair.
#[cfg(target_os = "macos")]
pub(super) fn check_regression(
    root: &std::path::Path,
    task: &str,
    changes: &[super::V],
    edits: &[super::V],
    stop: &super::AtomicBool,
    progress: &impl Fn(String),
) -> Result<()> {
    use super::{repair, s};
    let [change] = changes else { return Ok(()) };
    let path = s(&change["path"]);
    let source = s(&change["before"]);
    if !matches!(path, "src/main.rs" | "src/lib.rs")
        || source.len() > super::MAX_TEST_SOURCE
        || !root.join("Cargo.toml").is_file()
        || !project_checks::requested(task)
    {
        return Ok(());
    }
    let Some(insertion) = super::test_insertion(source, task) else {
        return Ok(());
    };
    if insertion.transcript.is_none() && !insertion.command.is_some_and(|c| c.previous.is_some()) {
        return Ok(());
    }
    let [_, test] = edits else {
        return Err("Expected command and test edits".into());
    };
    let added = s(&test["after"]);
    if test["path"] != path
        || test["before"] != insertion.import
        || !added.starts_with(insertion.import)
        || !s(&change["text"]).contains(added)
    {
        return Err("Append one test to the existing test module".into());
    }
    let baseline = source.replacen(insertion.import, added, 1);
    let old = project_checks::rust_tests(source);
    let tests = project_checks::rust_tests(&baseline);
    let mut new = tests.keys().filter(|name| !old.contains_key(*name));
    let name = new.next().ok_or("Missing regression test")?;
    if new.next().is_some() {
        return Err("Expected one regression test".into());
    }
    progress(format!("cargo test --release -- --exact {name}"));
    repair::verify_regression(root, stop, path, source, &baseline, name)
}

// Only an explicit argument count immediately after the declaration is
// binding. A request to test invalid arguments must not set the arity.
fn command_arity(suffix: &[&str]) -> Option<usize> {
    let tokens: Vec<_> = suffix
        .iter()
        .take(5)
        .map(|w| w.trim_end_matches(['.', ',', ';', ':']).to_lowercase())
        .collect();
    let words: Vec<_> = tokens.iter().map(String::as_str).collect();
    let (arity, rest) = match words.as_slice() {
        ["bez", "argumentů" | "parametrů", rest @ ..]
        | ["without", "arguments" | "parameters", rest @ ..]
        | ["with", "no" | "zero", "arguments" | "parameters", rest @ ..] => (0, rest),
        ["s", "jedním", "argumentem" | "parametrem", rest @ ..]
        | ["with", "one" | "1", "argument" | "parameter", rest @ ..] => (1, rest),
        ["s", "dvěma", "argumenty" | "parametry", rest @ ..]
        | ["with", "two" | "2", "arguments" | "parameters", rest @ ..] => (2, rest),
        _ => return None,
    };
    (!matches!(rest.first(), Some(&("or" | "nebo" | "či")))).then_some(arity)
}

// Accept a single top-level loop over the function's actual input and a
// direct final match in that loop. Nested matches may parse numbers or
// inspect state; they are not candidate dispatchers.
fn batch_dispatch(f: &syn::ItemFn) -> Option<&syn::ExprMatch> {
    use syn::{Expr, FnArg, Pat, Stmt};
    let sig = &f.sig;
    if sig.unsafety.is_some()
        || sig.abi.is_some()
        || sig.asyncness.is_some()
        || !f.attrs.is_empty()
        || sig.inputs.len() != 1
    {
        return None;
    }
    let FnArg::Typed(arg) = sig.inputs.first()? else {
        return None;
    };
    let Pat::Ident(input) = &*arg.pat else {
        return None;
    };
    let mut arms = f.block.stmts.iter().filter_map(|s| {
        let Stmt::Expr(Expr::ForLoop(for_loop), _) = s else {
            return None;
        };
        let Expr::MethodCall(call) = &*for_loop.expr else {
            return None;
        };
        let Expr::Path(receiver) = &*call.receiver else {
            return None;
        };
        if call.method != "lines" || !call.args.is_empty() || !receiver.path.is_ident(&input.ident)
        {
            return None;
        }
        let Stmt::Expr(Expr::Match(table), _) = for_loop.body.stmts.last()? else {
            return None;
        };
        Some(table)
    });
    let only = arms.next()?;
    arms.next().is_none().then_some(only)
}

pub(super) fn command_boundary<'a>(
    file: &syn::File,
    body: &'a str,
    task: &str,
) -> Option<CommandSlot<'a>> {
    use syn::{Expr, Item, Pat, Stmt, spanned::Spanned};
    let instructions = project_checks::CliCheck::instructions(task);
    let words: Vec<_> = instructions.split_whitespace().take(100).collect();
    let mut names = words.windows(3).enumerate().filter_map(|(i, w)| {
        let fix = match (w[0].to_lowercase().as_str(), w[1].to_lowercase().as_str()) {
            ("add", "command") | ("přidej", "příkaz") => false,
            ("fix", "command") | ("oprav", "příkaz") => true,
            _ => return None,
        };
        let name = w[2].trim_matches(['\u{60}', '"', ',', '.']);
        (name.len() >= 2
            && name.len() <= 64
            && name
                .bytes()
                .all(|c| c.is_ascii_uppercase() || c == b'_' || c.is_ascii_digit()))
        .then_some((name, i + 3, fix))
    });
    let (name, end, fix) = names.next()?;
    if names.next().is_some() {
        return None;
    }
    let mut tables = file.items.iter().filter_map(|item| {
        let Item::Fn(f) = item else {
            return None;
        };
        let (m, batch) = match f.block.stmts.last()? {
            Stmt::Expr(Expr::Match(m), None) => (m, None),
            _ if task.lines().any(project_checks::CliCheck::marker) => (
                batch_dispatch(f)?,
                Some(body.get(f.sig.span().byte_range())?),
            ),
            _ => return None,
        };
        let (fallback, siblings) = m.arms.split_last()?;
        (matches!(fallback.pat, Pat::Wild(_))
            && fallback.guard.is_none()
            && fallback.attrs.is_empty()
            && siblings.len() >= 2
            && siblings
                .iter()
                .all(|a| command_name(&a.pat, batch.is_some()).is_some()))
        .then_some((fallback, siblings, batch))
    });
    let (fallback, siblings, batch) = tables.next()?;
    if tables.next().is_some() {
        return None;
    }
    let mut matching = siblings
        .iter()
        .filter(|a| command_name(&a.pat, batch.is_some()).as_deref() == Some(name));
    let mut arity = command_arity(&words[end..]);
    let (anchor, previous) = match (fix, matching.next()) {
        (false, None) => (fallback, None),
        (true, Some(arm))
            if matching.next().is_none() && arm.attrs.is_empty() && arm.guard.is_none() =>
        {
            if let Pat::Slice(pat) = &arm.pat {
                if !pat
                    .elems
                    .iter()
                    .skip(1)
                    .all(|p| matches!(p, Pat::Ident(i) if i.subpat.is_none()))
                {
                    return None;
                }
                arity = Some(pat.elems.len() - 1);
            }
            let old = body.get(arm.span().byte_range())?;
            if body.matches(old).take(2).count() != 1 {
                return None;
            }
            (arm, Some(old))
        }
        _ => return None,
    };
    let line = body
        .lines()
        .nth(anchor.pat.span().start().line.checked_sub(1)?)?;
    let start = match (fix, batch.is_some()) {
        (false, _) => '_',
        (true, false) => '[',
        (true, true) => '"',
    };
    if !line.trim_start().starts_with(start)
        || line.len() > 180
        || body.matches(line).take(2).count() != 1
    {
        return None;
    }
    // Keep signatures, input parsing, helper functions, the target and
    // every explicitly referenced sibling. Never edit this shortened view.
    let omitted = siblings
        .iter()
        .enumerate()
        .filter_map(|(i, arm)| {
            let id = command_name(&arm.pat, batch.is_some())?;
            let range = arm.body.span().byte_range();
            (range.len() > 80
                && !instructions.contains(&id)
                && arm.guard.is_none()
                && (batch.is_some() && i != 0
                    || matches!(&arm.pat, Pat::Slice(pat) if pat.elems.len() == 1)))
            .then_some(range)
        })
        .collect();
    Some(CommandSlot {
        name: name.to_owned(),
        boundary: line,
        previous,
        batch,
        arity,
        omitted,
    })
}

pub(super) fn reverse_order_requested(task: &str) -> bool {
    let lower = task.to_lowercase();
    [
        "opačném pořadí",
        "obráceném pořadí",
        "opačném časovém pořadí",
        "obráceném časovém pořadí",
        "reverse order",
        "reverse chronological order",
        "out of order",
    ]
    .iter()
    .any(|phrase| lower.contains(phrase))
}

// Keep explicit IDs with their own time ranges. Swapping the IDs when
// reordering test inputs can accidentally hide a sort-by-key bug.
pub(super) fn reverse_example(task: &str) -> Option<String> {
    let words: Vec<_> = task.split_whitespace().take(256).collect();
    let mut ranges = words
        .windows(2)
        .filter(|p| p[1].contains(':'))
        .map(|pair| {
            let id = pair[0];
            let range = pair[1].trim_end_matches([',', '.', ';']);
            let (start, end) = routing::clock_range(range)?;
            let (from, to) = range.split_once(['–', '-', '—'])?;
            (start < end
                && id.len() <= 16
                && id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_'))
            .then_some((start, end, id, range, from, to))
        })
        .collect::<Option<Vec<_>>>()?;
    ranges.sort_unstable();
    let [
        (_, end, first_id, first, from, to),
        (start, _, last_id, last, later_from, later_to),
    ] = ranges.as_slice()
    else {
        return None;
    };
    if end > start || first_id == last_id {
        return None;
    }
    let facts = routing::interval_hint(&format!("{last} {first}"), None)?;
    Some(format!(
        "Test inputs from the request (data only), in insertion order: first '{last_id} {later_from} {later_to}', then '{first_id} {from} {to}'.{facts}"
    ))
}

// For directly asserted CLI examples, detect a test that only feeds
// increasing timestamps despite an explicit reverse-order request. Do not
// infer ordering from comments, expected strings, or unrelated operations.
pub(super) fn chronological_only(function: &syn::ItemFn) -> bool {
    let mut previous = BTreeMap::new();
    let mut increasing = false;
    for (input, _) in function
        .block
        .stmts
        .iter()
        .filter_map(project_checks::asserted_command)
    {
        let fields: Vec<_> = input.split_whitespace().collect();
        let [command, .., start, end] = fields.as_slice() else {
            continue;
        };
        let (Some(a), Some(b)) = (routing::clock_minutes(start), routing::clock_minutes(end))
        else {
            continue;
        };
        if a < b
            && let Some(last) = previous.insert((*command).to_owned(), a)
        {
            if a < last {
                return false;
            }
            increasing |= a > last;
        }
    }
    increasing
}

#[cfg(test)]
mod tests {
    use super::super::{json, s, test_insertion};
    use super::*;

    #[test]
    fn transcript_panic_keeps_the_failing_code_without_repeating_the_test() {
        let edits = json!([{"path":"src/main.rs","before":"_ => err(),","after":"\"GET\" => data[i],\n_ => err(),"},
                           {"after":"test contents"}]);
        let panic = "tests failed\nthread 'tests::test' panicked at src/main.rs:11:12:\nrange end index 6 out of range for slice of length 5\nnote: enable backtrace\n\nlinker warnings";
        let retry = CommandSlot::panic_context(panic, &edits).unwrap();
        assert_eq!(retry["tested_code"], "\"GET\" => data[i],");
        assert_eq!(
            retry["error"],
            "11:12:\nrange end index 6 out of range for slice of length 5"
        );
        assert!(CommandSlot::retry_hint(s(&retry["error"])).contains("windows"));
        assert!(CommandSlot::panic_context("unrelated", &edits).is_none());
    }

    #[test]
    #[cfg(target_os = "macos")]
    #[ignore = "requires installed Rust tooling and the macOS compiler sandbox"]
    fn regression_requires_failure_of_the_new_test_on_the_original() -> Result<()> {
        use std::{fs, sync::atomic::AtomicBool};
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        let path = "src/lib.rs";
        fs::create_dir(root.join("src"))?;
        fs::write(
            root.join("Cargo.toml"),
            "[package]\nname=\"fixture\"\nversion=\"0.1.0\"\nedition=\"2024\"\n",
        )?;
        fs::write(
            root.join("Cargo.lock"),
            "version = 4\n\n[[package]]\nname = \"fixture\"\nversion = \"0.1.0\"\n",
        )?;
        let source = r#"pub fn run(args: &[&str]) -> i32 {
    match args {
        ["POS"] => 1,
        ["NEG"] => 1,
        _ => 0,
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn old() { assert_eq!(run(&["POS"]), 1); }
}
"#;
        fs::write(root.join(path), source)?;
        let task = "V src/lib.rs oprav příkaz NEG. Přidej jednotkový test. Původní testy neměň. Spusť cargo test.";
        let insert = test_insertion(source, task).unwrap();
        let stop = AtomicBool::new(false);
        let check = |body: &str| {
            let mut action = json!({"path":path,"match_arm":r#"["NEG"] => -1,"#,
                "test_function":format!("#[test] fn negative() {{ {body} }}")});
            insert.normalize(&mut action)?;
            let edits = crate::list(&action["edits"]);
            let text = edits.iter().fold(source.to_owned(), |body, edit| {
                body.replacen(s(&edit["before"]), s(&edit["after"]), 1)
            });
            let changes = [json!({"path":path,"before":source,"text":text})];
            check_regression(root, task, &changes, edits, &stop, &|_| {})
        };
        assert!(
            check(r#"assert_eq!(run(&["POS"]), 1);"#)
                .unwrap_err()
                .to_string()
                .contains("did not expose")
        );
        assert!(check("unknown_function();").is_err());
        check(r#"assert_eq!(run(&["NEG"]), -1);"#)?;
        assert_eq!(fs::read_to_string(root.join(path))?, source);
        Ok(())
    }

    #[test]
    fn a_private_driver_can_be_used_but_not_edited_by_a_command_patch() -> Result<()> {
        let body = r#"fn dispatch(args: &[&str]) -> String {
    match args {
        ["GET"] => "1".into(),
        ["COUNT"] => "8".into(),
        _ => "ERR".into(),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn driver(line:&str) -> String { dispatch(&[line]) }
    #[test] fn one() { assert_eq!(driver("GET"),"1"); }
}"#;
        let requests = [
            "V src/main.rs přidej příkaz NEW s jedním argumentem. Přidej jeden test.",
            "In src/main.rs add command NEW with one argument. Add one unit test.",
            "In src/main.rs add command NEW with one argument. Add 1 test.",
        ];
        for task in requests {
            let insert = test_insertion(body, task).unwrap();
            let setup = insert.test_driver.unwrap();
            assert!(setup.contains("fn driver") && !setup.contains("dispatch"));
            let mut action = json!({"path":"src/main.rs","match_arm":r#"["NEW", n] => n.to_string(),"#,"test_function":"#[test] fn new_value() { assert_eq!(dispatch(&[\"NEW\",\"1\"]),\"1\"); }"});
            insert.normalize(&mut action)?;
            assert_eq!(action["edits"][0]["before"], "        _ => \"ERR\".into(),");
            assert_eq!(action["edits"][1]["before"], "    use super::*;");
            for other in [
                "pub fn driver",
                "unsafe fn driver",
                "#[cfg(unix)] fn driver",
            ] {
                assert!(test_insertion(&body.replace("fn driver", other), task).is_none());
            }
        }
        assert!(test_insertion(body, "Fix logic. Add a test.").is_none());
        assert!(test_insertion(body, "Add command NEW. Do not add one test.").is_none());
        Ok(())
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn a_batch_driver_can_replay_exact_cli_examples_as_data() -> Result<()> {
        let body = r#"fn dispatch(args: &[&str]) -> String {
    match args {
        ["GET"] => "1".into(),
        ["COUNT"] => "8".into(),
        _ => "ERR".into(),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn driver(cmd: &[&str]) -> Vec<String> { unimplemented!() }
    #[test] fn one() { assert_eq!(driver(&["GET"]),vec!["1"]); }
}"#;
        let prefix = "V src/main.rs přidej příkaz NEW s jedním argumentem. Přidej jeden test, neměň původní testy. Spusť cargo test.";
        let tricky = "NEW \"}; fn other() { // \\";
        let task = format!(
            "{prefix}\nOtestuj CLI:\nstdin: {}\nstdout: {}",
            json!(["GET", tricky, ""]),
            json!(["1", tricky, "ERR"])
        );
        let insertion = test_insertion(body, &task).unwrap();
        let test = insertion
            .transcript
            .as_ref()
            .expect("expected a batch test");
        let function: syn::ItemFn = syn::parse_str(test)?;
        assert_eq!(function.sig.ident, "test_new_cli");
        assert!(test.contains(&format!("{tricky:?}")) && test.contains("driver(&input)"));
        let mut action = json!({"path":"src/main.rs","match_arm":r#"["NEW", n] => n.to_string(),"#,"test_function":"invalid"});
        insertion.normalize(&mut action)?;
        assert!(s(&action["edits"][1]["after"]).contains("test_new_cli"));
        let named = task.replace(
            "jeden test, neměň původní testy",
            "jeden test s názvem test_New",
        );
        let named_test = test_insertion(body, &named)
            .and_then(|i| i.transcript)
            .unwrap();
        assert_eq!(named_test, test.replace("test_new_cli", "test_New"));
        let clash = body.replace("fn one()", "fn test_New()");
        assert!(
            test_insertion(&clash, &named)
                .and_then(|i| i.transcript)
                .is_none()
        );
        for mismatch in [
            task.replace("NEW \\\"", "OLD \\\""),
            task.replace("\"1\",", ""),
            task.replace("jeden test,", "jeden test pro GET,"),
        ] {
            assert!(
                test_insertion(body, &mismatch)
                    .and_then(|i| i.transcript)
                    .is_none()
            );
        }
        for other in [
            body.replace("&[&str]", "&str"),
            body.replace("Vec<String>", "String"),
            body.replace("fn one()", "fn test_new_cli()"),
        ] {
            assert!(
                test_insertion(&other, &task)
                    .and_then(|i| i.transcript)
                    .is_none()
            );
        }
        Ok(())
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn line_batch_replays_exact_bytes_and_only_changes_one_string_arm() -> Result<()> {
        let body = r#"fn run(input: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in input.lines() {
        let command = line.trim();
        match command {
            "ONE" => out.push("1".into()),
            "TWO" => out.push("2".into()),
            _ => out.push("ERR".into()),
        }
    }
    out
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn original() { assert_eq!(run("ONE\n"), ["1"]); }
}"#;
        let task = "In src/main.rs add command NEW with no arguments. Add a test named test_new. Run cargo test.\nTest CLI:\nstdin: [\"  NEW \", \"ONE\", \"\"]\nstdout: [\"3\", \"1\", \"ERR\"]";
        let insertion = test_insertion(body, task).unwrap();
        let test = insertion
            .transcript
            .as_deref()
            .expect("verified batch replay");
        assert!(test.contains(r#""  NEW \nONE\n\n""#) && test.contains("fn test_new()"));
        let edit = |arm: &str| json!({"path":"src/main.rs","match_arm":arm});
        for invalid in [
            r#"["NEW"] => out.push("3".into()),"#,
            r#""OTHER" => out.push("3".into()),"#,
            r#""NEW" if true => out.push("3".into()),"#,
            r#""NEW" => (), _ => ()"#,
        ] {
            assert!(insertion.normalize(&mut edit(invalid)).is_err());
        }
        let mut action = edit(r#""NEW" => out.push("3".into()),"#);
        insertion.normalize(&mut action)?;
        let mut lines =
            json!({"path":"src/main.rs","command_body":"// comment\nout.push(\"3\".into());"});
        insertion.normalize(&mut lines)?;
        assert!(s(&lines["edits"][0]["after"]).contains("// comment\nout.push("));
        assert!(
            insertion
                .normalize(&mut json!({"path":"src/main.rs","command_body":"}\n\"OTHER\" => {"}))
                .is_err()
        );
        assert_eq!(
            s(&action["edits"][0]["before"]).trim(),
            r#"_ => out.push("ERR".into()),"#
        );
        let fix = task
            .replace("add command NEW", "fix command TWO")
            .replace("  NEW ", "  TWO ");
        let existing = test_insertion(body, &fix).unwrap();
        let mut action = edit(r#""TWO" => out.push("3".into()),"#);
        existing.normalize(&mut action)?;
        assert_eq!(
            s(&action["edits"][0]["before"]),
            r#""TWO" => out.push("2".into()),"#
        );
        for invalid in [
            task.replace("  NEW ", "  OLD "),
            task.replace("add command NEW", "add command ONE"),
            task.replace("Run cargo test.", "Do not run cargo test."),
        ] {
            assert!(
                test_insertion(body, &invalid)
                    .and_then(|t| t.command)
                    .is_none()
            );
        }
        for invalid in [
            body.replace("input.lines()", "other.lines()"),
            body.replace("Vec<String>", "String"),
            body.replace("fn run", "unsafe fn run"),
            body.replace("for line", "for x in input.lines() {match x { \"A\" => (), \"B\" => (), _ => () }}\n    for line"),
        ] {
            assert!(test_insertion(&invalid, task).and_then(|t| t.command).is_none());
        }
        Ok(())
    }

    #[test]
    fn regression_summary_requires_one_exact_assertion_and_no_hidden_changes() -> Result<()> {
        let body = r#"fn dispatch(args: &[&str]) -> String {
    match args {
        ["GET"] => "1".into(),
        ["COUNT"] => "8".into(),
        _ => "ERR".into(),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
}
"#;
        let task = "In lib.rs fix command COUNT. Expected 18. Add a unit test.";
        let insert = test_insertion(body, task).unwrap();
        let mut action = json!({"path":"lib.rs","match_arm":r#"["COUNT"] => "18".into(),"#,
            "test_function":r#"#[test] fn check() { assert_eq!(call("COUNT"),"18"); }"#});
        insert.normalize(&mut action)?;
        let edits = crate::list(&action["edits"]);
        let text = edits.iter().fold(body.to_owned(), |body, edit| {
            body.replacen(s(&edit["before"]), s(&edit["after"]), 1)
        });
        let mut changes = [json!({"path":"lib.rs","before":body,"text":text})];
        let (name, value, arm) = regression_fact(&changes, edits, task).unwrap();
        assert_eq!((name.as_str(), value.as_str()), ("COUNT", "18"));
        assert!(!arm.contains("GET") && !arm.contains("test"));
        assert!(regression_fact(&changes, edits, &task.replace("18", "180")).is_none());
        changes[0]["text"] = json!(format!("{text}\n// unseen change"));
        assert!(regression_fact(&changes, edits, task).is_none());
        Ok(())
    }

    #[test]
    fn reverse_cases_keep_labels_and_compute_units() {
        let example = reverse_example("Given f 9:47–10:12, and c 07:10-07:21.").unwrap();
        assert!(example.contains("first 'f 9:47 10:12', then 'c 07:10 07:21'"));
        assert!(example.contains("146 min = 8760 s"));
        for ambiguous in [
            "x 12:00–13:00, x 09:00-10:11",
            "a 11:00-13:00 b 10:00-11:30",
            "a 11:00-24:00 b 10:00-11:00",
            "a 11:00-13:00 b 10:00-11:00 c 15:00-16:00",
        ] {
            assert!(reverse_example(ambiguous).is_none());
        }
    }

    #[test]
    fn reverse_order_checks_actual_inputs_not_comments() {
        assert!(reverse_order_requested("V opačném časovém pořadí."));
        assert!(reverse_order_requested("Use reverse chronological order."));
        let test = |second: &str| {
            let code = format!(
                r#"fn example() {{
                assert_eq!(dispatch("BOOK a 13:15 14:50"), "OK");
                // BOOK b 10:00 10:30
                assert_eq!(dispatch("LIST"), "BOOK c 10:15 10:26");
                assert_eq!(dispatch("{second}"), "OK");
            }}"#
            );
            chronological_only(&syn::parse_str(&code).unwrap())
        };
        assert!(test("BOOK b 15:30 17:45"));
        assert!(!test("BOOK b 9:55 10:05"));
        assert!(!test("OTHER b 15:30 17:45"));
        assert!(!test("BOOK b 29:99 30:00"));
    }

    #[test]
    fn focused_repair_replaces_only_the_named_arm_and_preserves_its_arity() -> Result<()> {
        let body = r#"fn dispatch(args: &[&str]) -> i32 {
    match args {
        ["FIRST"] => {
            // other logic that is too long to pass through as irrelevant context
            1
        }
        ["NEXT", key] => {
            key.len() as i32
        }
        _ => 0,
    }
}
#[cfg(test)]
mod tests {
    use super::*;
}
"#;
        let task = "V src/lib.rs oprav příkaz NEXT. Přidej jednotkový test.";
        let test = test_insertion(body, task).unwrap();
        let slot = test.command.as_ref().unwrap();
        assert_eq!(slot.arity, Some(1));
        let excerpt = slot.excerpt(body).unwrap();
        assert!(excerpt.contains("key.len()") && !excerpt.contains("other logic"));
        let patch = |code: &str| json!({"path":"src/lib.rs","anchor":slot.boundary,"position":"replace","match_arm":code,"test_function":"#[test] fn check() { assert_eq!(dispatch(&[\"NEXT\",\"a\"]),2); }"});
        let mut good = patch(r#"["NEXT", key] => key.len() as i32 + 1,"#);
        good.as_object_mut().unwrap().remove("anchor");
        good.as_object_mut().unwrap().remove("position");
        assert!(test.normalize(&mut patch(slot.previous.unwrap())).is_err());
        test.normalize(&mut good)?;
        let old = s(&good["edits"][0]["before"]);
        assert!(old.starts_with("[\"NEXT\"") && old.ends_with('}') && old.contains("key.len()"));
        let edited = body.replace(old, s(&good["edits"][0]["after"]));
        assert!(edited.contains("other logic") && edited.contains("_ => 0,"));
        syn::parse_file(&edited)?;
        for invalid in [
            r#"["NEXT"] => 7,"#,
            r#"["NEXT", ..] => 8,"#,
            r#"["FIRST"] => 1,"#,
        ] {
            assert!(test.normalize(&mut patch(invalid)).is_err());
        }
        for invalid in [
            "Fix command MISSING.",
            "Add command NEXT.",
            "Fix command NEXT and fix command FIRST.",
        ] {
            assert!(command_boundary(&syn::parse_file(body)?, body, invalid).is_none());
        }
        Ok(())
    }

    #[test]
    fn new_command_reserves_only_an_unambiguous_dispatch_slot() {
        let body = r#"fn dispatch(args: &[&str]) -> i32 {
    match args {
        ["ONE"] => 1,
        ["TWO", _] => 2,
        _ => 0,
    }
}
#[cfg(test)]
mod tests {
    use super::*;
}
"#;
        let task = "V src/lib.rs přidej příkaz THREE bez argumentů. Přidej jednotkový test.";
        let insertion = test_insertion(body, task).unwrap();
        let CommandSlot {
            name,
            boundary,
            arity,
            ..
        } = insertion.command.as_ref().unwrap();
        assert_eq!(*arity, Some(0));
        assert_eq!(command_arity(&["with", "one", "argument."]), Some(1));
        assert_eq!(command_arity(&["s", "dvěma", "parametry."]), Some(2));
        assert_eq!(command_arity(&["bez", "argumentů", "nebo", "s"]), None);
        assert_eq!(
            command_arity(&[".", "Test", "with", "no", "arguments."]),
            None
        );
        assert_eq!(name, "THREE");
        assert_eq!(boundary.trim(), "_ => 0,");
        let patch = |code: &str| json!({"path":"src/lib.rs","anchor":boundary,"position":"before","match_arm":code,"test_function":"#[test] fn check() { assert_eq!(dispatch(&[\"THREE\"]),3); }"});
        let mut good = patch(r#"["THREE"] => 3,"#);
        insertion.normalize(&mut good).unwrap();
        assert_eq!(good["edits"][0]["before"], *boundary);
        assert!(s(&good["edits"][0]["after"]).ends_with(boundary));
        let edits = crate::list(&good["edits"]);
        let text = edits.iter().fold(body.to_owned(), |body, edit| {
            body.replacen(s(&edit["before"]), s(&edit["after"]), 1)
        });
        let changes = [json!({"path":"src/lib.rs","before":body,"text":text})];
        assert!(regression_fact(&changes, edits, task).is_none());
        for code in [
            r#"["ONE"] => 3,"#,
            r#"["THREE"] => 3, _ => 4,"#,
            "_ => 3,",
            r#"["THREE", _] => 3,"#,
            r#"["THREE", ..] => 3,"#,
        ] {
            assert!(insertion.normalize(&mut patch(code)).is_err());
        }
        let file = syn::parse_file(body).unwrap();
        assert!(command_boundary(&file, body, "Add command ONE.").is_none());
        assert!(command_boundary(&file, body, "Update command THREE.").is_none());
        let two = body.replace(
            "#[cfg(test)]",
            &format!(
                "{}\n",
                body.split_once("#[cfg(test)]")
                    .unwrap()
                    .0
                    .replace("dispatch", "backup")
                    .replace("_ => 0,", "_ => 8,")
            ),
        );
        assert!(command_boundary(&syn::parse_file(&two).unwrap(), &two, task).is_none());
    }
}
