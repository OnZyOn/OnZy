//! Developer-initiated repairs. Discover a real failure before consulting a model.
//! Test code, dependency manifests, shell commands and delivery are host-owned.
mod compiler_retry;
pub(crate) use compiler_retry::CompilerRetry;
pub(crate) mod draft_lints;
mod entry;
pub(crate) use entry::EntryEdit;
mod target;
#[cfg(test)]
mod tests;
use crate::{
    app_builder::{cancelled, compiler::Compiler},
    engine::Job,
    lang::tr,
    store::Store,
    *,
};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};
type Inputs = BTreeMap<String, Vec<u8>>;

/// Reuse the same compiler-location checks for an unpublished local draft.
/// Only a never-saved draft can also opt into an owned return value.
pub(crate) struct DraftRepair {
    target: target::Target,
    file: usize,
    string_result: Option<std::ops::Range<usize>>,
}

// E0515 from returning computed text cannot generally be fixed inside a
// function promising a static reference. Offer exactly one type change,
// never a model-selected signature, path, input lifetime or test change.
fn borrowed_text(target: &target::Target) -> Option<std::ops::Range<usize>> {
    use syn::{ItemFn, ReturnType, Type, spanned::Spanned};
    let item: ItemFn = syn::parse_str(target.original.get(target.item.clone())?).ok()?;
    let ReturnType::Type(_, ty) = &item.sig.output else {
        return None;
    };
    let Type::Reference(reference) = &**ty else {
        return None;
    };
    if reference.mutability.is_some()
        || !matches!(&*reference.elem, Type::Path(p) if p.path.is_ident("str"))
    {
        return None;
    }
    let span = ty.span().byte_range();
    let range = target.item.start + span.start..target.item.start + span.end;
    matches!(target.original.get(range.clone())?, "&str" | "&'static str").then_some(range)
}

impl DraftRepair {
    pub(crate) fn locate(draft: &V, report: &str) -> Option<Self> {
        let files = draft.as_array()?;
        let file = files
            .iter()
            .position(|f| f["path"] == "src/main.rs" && f["before"] == "")?;
        let code = files[file]["after"].as_str()?;
        let inputs = Inputs::from([("src/main.rs".into(), code.as_bytes().to_vec())]);
        let target = target::locate(&inputs, report, false)?;
        // A body-only edit cannot fix an unused method declaration or
        // unrelated errors in other functions. Keep the broader draft
        // available for a set of small, independently anchored edits.
        let start = code[..target.item.start]
            .bytes()
            .filter(|&b| b == b'\n')
            .count()
            + 1;
        let end = start + code[target.item.clone()].lines().count();
        let mut temporary_reference = false;
        for line in report.lines().filter(|l| l.contains(": error")) {
            if let Some(location) = line.strip_prefix("src/main.rs:") {
                let mut fields = location.splitn(3, ':');
                let row = fields.next()?.parse::<usize>().ok()?;
                if !(start..end).contains(&row) || location.contains("never used") {
                    return None;
                }
                temporary_reference |= fields.next()?.parse::<usize>().is_ok()
                    && fields.next()?.trim_start().starts_with("error[E0515]:");
            }
        }
        let string_result = temporary_reference
            .then(|| borrowed_text(&target))
            .flatten();
        Some(Self {
            target,
            file,
            string_result,
        })
    }

    pub(crate) fn prompt(&self) -> String {
        if self.string_result.is_some() {
            return self.target.instructions("", "This is an unpublished function returning borrowed text. For computed output choose owned=true so the host changes the return type to String. Return an owned String on EVERY branch including early returns. Never leak or return a reference to a temporary. Return JSON with owned (boolean) and body (one corrected block with braces, no signature).");
        }
        let hint = if self
            .target
            .evidence
            .contains("can be collapsed into the outer `match`")
        {
            "Clippy requires a guard on the outer match arm. Move its initial if condition before the =>. Preserve the false case in a following arm or the original fallback. Check all arms for the same issue. Do not suppress lints."
        } else {
            ""
        };
        self.target.instructions(hint, "Return a JSON object with field body holding the entire corrected Rust function body, including outer braces. Keep the signature and return type unchanged. No signature or Markdown in body.")
    }

    pub(crate) fn schema(&self) -> V {
        let mut schema = json!({"type":"object","properties":{"body":{"type":"string"}},"required":["body"],"additionalProperties":false});
        if self.string_result.is_some() {
            schema["properties"]["owned"] = json!({"type":"boolean"});
            schema["required"] = json!(["owned", "body"]);
        }
        schema
    }

    pub(crate) fn apply(&self, draft: &V, answer: &V) -> Result<V> {
        let mut next = draft.clone();
        let body = s(&answer["body"]).trim();
        let source = if answer["owned"] == true {
            let range = self
                .string_result
                .clone()
                .ok_or("Unexpected signature change")?;
            // Some models echo the amended signature. Only accept that
            // precise signature, then validate the block exactly as usual.
            let t = &self.target;
            let signature = format!("{}String", &t.original[t.item.start..range.start]);
            let mut source = t.replace(body.strip_prefix(&signature).unwrap_or(body))?;
            source.replace_range(range, "String");
            source
        } else {
            self.target.replace(body)?
        };
        next[self.file]["after"] = json!(source);
        Ok(next)
    }
}

fn snapshot(root: &Path, own: bool, stop: &AtomicBool) -> Result<Inputs> {
    cancelled(stop)?;
    workspace::validate(root)?;
    let mut files = Inputs::new();
    let mut queue = vec!["Cargo.toml".to_owned(), "Cargo.lock".into(), "src".into()];
    if root.join("tests").try_exists()? {
        queue.push("tests".into());
    }
    if own {
        queue.extend(["templates", "Resources"].map(str::to_owned));
    }
    let mut left = 16 * 1024 * 1024u64;
    while let Some(key) = queue.pop() {
        cancelled(stop)?;
        let p = root.join(&key);
        let info = match p.symlink_metadata() {
            Err(e) if key == "Cargo.lock" && !own && e.kind() == std::io::ErrorKind::NotFound => {
                continue;
            }
            result => result?,
        };
        if key == "Cargo.lock" && !info.is_file() {
            return Err("Invalid lockfile".into());
        }
        if info.is_symlink() || key.len() > 512 || files.len() >= 1024 {
            return Err("Invalid project entry".into());
        }
        if info.is_dir() {
            for entry in fs::read_dir(p)? {
                let name = entry?
                    .file_name()
                    .into_string()
                    .map_err(|_| "Invalid filename")?;
                if !name.starts_with('.')
                    && !matches!(name.as_str(), "target" | "node_modules" | "build" | "dist")
                {
                    let child = format!("{key}/{name}");
                    if key == "Resources"
                        && !matches!(
                            name.as_str(),
                            "OnZy-logo.png" | "phone.js" | "phone.css" | "phone.html" | "bic.wav"
                        )
                    {
                        continue;
                    }
                    queue.push(child);
                }
            }
        } else if key.ends_with(".rs")
            || key == "Cargo.toml"
            || key == "Cargo.lock"
            || own
                && (key.starts_with("Resources/")
                    || key.starts_with("templates/macos/")
                    || key.starts_with("src/")
                        && [".json", ".txt", ".sb"].iter().any(|e| key.ends_with(e)))
        {
            if !info.is_file()
                || info.len() > left
                || matches!(key.as_str(), "src/settings.json" | "src/credentials.json")
            {
                return Err("Invalid project input".into());
            }
            left -= info.len();
            files.insert(key, fs::read(p)?);
        }
    }
    if !files.contains_key("Cargo.toml")
        || (own && !files.contains_key("Cargo.lock"))
        || !files.contains_key("src/main.rs") && !files.contains_key("src/lib.rs")
    {
        return Err("Missing Cargo.toml, Cargo.lock or src".into());
    }
    Ok(files)
}

pub struct Fix {
    pub preview: String,
    pub path: String,
    pub tests: usize,
    pub attempts: usize,
    pub model: String,
    pub root: PathBuf,
    pub bundle: Option<PathBuf>,
    pub applied: bool,
    own: bool,
    inputs: Inputs,
    draft: V,
    work: Option<tempfile::TempDir>,
}

impl Fix {
    pub fn finish_build(
        &mut self,
        package: impl FnOnce(&Path) -> Result<Option<PathBuf>>,
    ) -> Result<()> {
        if let Some(work) = self.work.take() {
            self.bundle = package(&work.path().join("target/release/onzy"))?;
        }
        Ok(())
    }

    pub fn change(&mut self, db: &Store, stop: &AtomicBool) -> Result<()> {
        cancelled(stop)?;
        if !self.applied {
            if snapshot(&self.root, self.own, stop)? != self.inputs {
                return Err(tr("Soubor se mezitím změnil. Nic jsem nepřepsal.").into());
            }
            let backup = db.0.join("Repairs");
            fs::create_dir_all(&backup)?;
            if !backup.symlink_metadata()?.is_dir() {
                return Err("Invalid backup directory".into());
            }
            let saved = tempfile::Builder::new()
                .prefix("backup-")
                .tempdir_in(&backup)?;
            fs::write(saved.path().join("before.rs"), s(&self.draft["before"]))?;
            fs::write(saved.path().join("after.rs"), s(&self.draft["text"]))?;
            fs::write(
                saved.path().join("path.txt"),
                self.root.join(&self.path).display().to_string(),
            )?;
            let _ = saved.keep();
        }
        cancelled(stop)?;
        drafts::apply(&self.root, &self.draft)?;
        self.applied = !self.applied;
        self.draft["applied"] = json!(self.applied);
        Ok(())
    }
}

// A new #[test] in a file excluded by cfg or not linked into the crate
// must not get credit for successful runs of pre-existing tests.
fn new_test_passed(out: &str, expected: &[(&str, String)]) -> bool {
    out.lines().any(|line| {
        let Some(name) = line
            .strip_prefix("test ")
            .and_then(|s| s.strip_suffix(" ... ok"))
        else {
            return false;
        };
        let name = name.strip_suffix(" - should panic").unwrap_or(name);
        expected.iter().any(|(path, test)| {
            // Only a separate module can have an enclosing module prefix
            // that is absent from the source file itself.
            if matches!(*path, "src/main.rs" | "src/lib.rs")
                || path
                    .strip_prefix("tests/")
                    .is_some_and(|p| !p.contains('/'))
            {
                name == test
            } else {
                name == test
                    || name
                        .strip_suffix(test.as_str())
                        .is_some_and(|p| p.ends_with("::"))
            }
        })
    })
}

fn verify(
    c: &Compiler,
    progress: &impl Fn(String),
    new_tests: &[(&str, String)],
    cli: Option<&project_checks::CliCheck>,
) -> Result<usize> {
    progress("Clippy".into());
    c.check_project(&[
        "clippy",
        "--frozen",
        "--release",
        "--all-targets",
        "--quiet",
        "--message-format=short",
        "--",
        "-D",
        "warnings",
    ])?;
    progress("cargo test".into());
    let mut args = vec![
        "test",
        "--frozen",
        "--release",
        "--tests",
        "--quiet",
        "--message-format=short",
        "--",
        "--test-threads=4",
    ];
    if !new_tests.is_empty() {
        args.extend(["--format=pretty", "--color=never"]);
    }
    let out = c.check_project(&args)?;
    let n = out
        .lines()
        .filter_map(|s| s.strip_prefix("test result: ok. "))
        .filter_map(|s| s.split_whitespace().next()?.parse::<usize>().ok())
        .sum::<usize>();
    if !new_tests.is_empty() && !new_test_passed(&out, new_tests) {
        return Err(tr("Přidej nový spustitelný test #[test].").into());
    }
    if n == 0 {
        return Err(tr("Projekt nemá žádné spustitelné testy.").into());
    }
    progress("cargo build --release".into());
    let build = c.check_project(&[
        "build",
        "--frozen",
        "--quiet",
        "--release",
        if cli.is_some() {
            "--message-format=json-render-diagnostics"
        } else {
            "--message-format=short"
        },
    ])?;
    if let Some(example) = cli {
        progress("CLI · stdin → stdout".into());
        c.check_cli(&build, example)?;
    }
    Ok(n)
}

pub enum Outcome {
    Healthy(usize),
    Fixed(Box<Fix>),
}

fn prepare<'a>(
    staging: &'a Path,
    stop: &'a AtomicBool,
    inputs: &Inputs,
    own: bool,
) -> Result<Compiler<'a>> {
    let c = Compiler::for_repair(
        staging,
        stop,
        &inputs["Cargo.toml"],
        inputs.get("Cargo.lock").map_or(&[], Vec::as_slice),
        own,
    )?;
    for (name, data) in inputs {
        let p = c.project.join(name);
        fs::create_dir_all(p.parent().ok_or("Missing source directory")?)?;
        fs::write(p, data)?;
    }
    // A project may intentionally omit its lockfile. Resolve it only in
    // this disposable sandbox, then use --frozen for all checks as usual.
    // Never regenerate an existing lock or run unpinned dependencies.
    if !inputs.contains_key("Cargo.lock") {
        c.check_project(&["generate-lockfile", "--offline"])
            .map_err(|e| c.diagnostic(&e.to_string()))?;
        let lock = fs::read_to_string(c.project.join("Cargo.lock"))?;
        if lock.lines().filter(|line| *line == "[[package]]").count() != 1 {
            return Err("Supply Cargo.lock for a project with dependencies.".into());
        }
    }
    Ok(c)
}

pub(crate) fn verify_only(
    root: &Path,
    stop: &AtomicBool,
    progress: &impl Fn(String),
    new_tests: &[(&str, String)],
    cli: Option<&project_checks::CliCheck>,
) -> Result<usize> {
    let mut inputs = snapshot(root, false, stop)?;
    let own = inputs["Cargo.toml"] == include_bytes!("../../Cargo.toml");
    if own {
        inputs = snapshot(root, true, stop)?;
    }
    let temp = tempfile::tempdir()?;
    let staging = temp.path().canonicalize()?;
    let c = prepare(&staging, stop, &inputs, own)?;
    verify(&c, progress, new_tests, cli).map_err(|e| c.diagnostic(&e.to_string()).into())
}

// A regression test must distinguish the candidate from the original.
// Run only that test in a fresh copy. A build error, an unrelated failure,
// a missing test or a cancelled run cannot demonstrate the reported bug.
pub(crate) fn verify_regression(
    root: &Path,
    stop: &AtomicBool,
    path: &str,
    original: &str,
    with_test: &str,
    name: &str,
) -> Result<()> {
    let mut inputs = snapshot(root, false, stop)?;
    let target = match path {
        "src/main.rs" => "--bins",
        "src/lib.rs" => "--lib",
        _ => return Err("Not a crate root".into()),
    };
    if inputs.get(path).map(Vec::as_slice) != Some(original.as_bytes()) {
        return Err(tr("Soubor se mezitím změnil. Nic jsem nepřepsal.").into());
    }
    inputs.insert(path.to_owned(), with_test.as_bytes().to_vec());
    let temp = tempfile::tempdir()?;
    let staging = temp.path().canonicalize()?;
    let c = prepare(&staging, stop, &inputs, false)?;
    let result = c.check_project(&[
        "test",
        "--frozen",
        "--release",
        target,
        "--quiet",
        "--message-format=short",
        "--",
        "--format=pretty",
        "--color=never",
        "--exact",
        name,
    ]);
    cancelled(stop)?;
    match result {
        Ok(_) => Err(format!("Test {name} did not expose the original bug. Reproduce the user's exact failing inputs, preserving IDs, order and units. Correct the production logic. The test must fail before and pass after.").into()),
        Err(e) => {
            let report = e.to_string();
            let failure = format!("test {name} ... FAILED");
            if report.lines().any(|line| line == failure)
                && report.contains("test result: FAILED. 0 passed; 1 failed;")
                && report.contains("panicked at ")
            {
                Ok(())
            } else {
                Err(format!("Unable to confirm regression {name} on original source. Use existing interfaces in the test. {}", c.diagnostic(&report)).into())
            }
        }
    }
}

pub fn inspect(
    root: &Path,
    own: bool,
    settings: &V,
    db: &Store,
    stop: &AtomicBool,
    progress: impl Fn(String),
) -> Result<Outcome> {
    let root = root.canonicalize()?;
    progress(tr("Kontroluji kód a testy").into());
    let inputs = snapshot(&root, own, stop)?;
    if !own && inputs["Cargo.toml"] == include_bytes!("../../Cargo.toml") {
        return Err(lang::tr("Vyberte odpovídající verzi zdrojového kódu OnZy.").into());
    }
    let work = tempfile::tempdir()?;
    let staging = work.path().canonicalize()?;
    let c = prepare(&staging, stop, &inputs, own)?;
    let report = match verify(&c, &progress, &[], None) {
        Ok(n) => return Ok(Outcome::Healthy(n)),
        Err(e) => c.diagnostic(&e.to_string()),
    };
    cancelled(stop)?;
    let target = target::locate(&inputs, &report, own).ok_or_else(|| {
        format!(
            "{}\n{report}",
            tr("Chybu nelze bezpečně přiřadit jedné funkci.")
        )
    })?;
    let local = Job {
        settings: settings.clone(),
        ..Job::default()
    }
    .text_models();
    let leader = engine::reviewer(settings, false, false, &local)
        .ok_or_else(|| engine::no_model_message(settings, false))?;
    let alternate = engine::local_project_order(settings, &local)
        .into_iter()
        .find(|m| leader["provider"] == "local" && m["model"] != leader["model"]);
    let path = c.project.join(&target.file);
    let mut feedback = String::new();
    let mut local_session = if leader["provider"] == "local" {
        Some(provider::LocalSession::open(s(&leader["model"]), stop)?)
    } else {
        None
    };
    let mut retry_patch: Option<String> = None;
    let options = if leader["provider"] == "local" {
        target.operator_choices()
    } else {
        vec![]
    };
    // For a display conversion the alternatives are small and exhaustive
    // for the supported modes. Try the constrained response before a patch.
    let menu_attempt = if options.len() == 2 && options.iter().all(|v| v["rounding"].is_string()) {
        1
    } else {
        2
    };
    for attempt in 1..=3 {
        cancelled(stop)?;
        let model = if attempt == 3 {
            alternate.as_ref().unwrap_or(&leader)
        } else {
            &leader
        };
        let name = s(&model["model"]).to_owned();
        // Ask smaller local models for an exact, bounded edit first. A full
        // body remains available when multiple changes are actually needed.
        let patch = attempt <= 2 && model["provider"] == "local";
        let mut request = model.clone();
        request["briefWorker"] = json!(true);
        request["planning"] = json!(true);
        let mut prompt = target.prompt(&feedback, patch);
        let choices = if patch && attempt == menu_attempt {
            options.as_slice()
        } else {
            &[]
        };
        if !choices.is_empty() {
            let mut keys = vec![String::from("none")];
            let mut menu = String::new();
            for (index, edit) in choices.iter().enumerate() {
                let key = (index + 1).to_string();
                menu.push_str(&format!("\n{key}. {edit}"));
                keys.push(key);
            }
            request["jsonOutput"] = json!(true);
            request["jsonSchema"] = json!({"type":"object","properties":{
                "choice":{"type":"string","enum":keys}
            },"required":["choice"],"additionalProperties":false});
            prompt = target.instructions("", "Select the correct replacement from the numbered list below. Return only JSON with field choice set to its number as a string, or none if no listed solution is correct.");
            prompt.push_str(&menu);
        } else if patch {
            request["jsonOutput"] = json!(true);
            let limit = if attempt == 1 { 32 } else { 200 };
            request["jsonSchema"] = json!({"type":"object","properties":{
                "before":{"type":"string","maxLength":limit},"after":{"type":"string","maxLength":limit}
            },"required":["before","after"],"additionalProperties":false});
        }
        progress(format!(
            "{} · {name} · {attempt}/3 · {}",
            tr("Opravuji chyby sestavení"),
            target.file
        ));
        let effort = engine::effort(settings);
        let answer = if let Some(alternative) = retry_patch.take() {
            alternative
        } else {
            let reply = if let Some(session) = &mut local_session {
                session.switch_to(&name, stop)?;
                // Discard truncated structured patches but retain usage.
                request["projectTool"] = json!(patch);
                session.generate(&request, effort, &prompt, stop, None, attempt < 3)?
            } else {
                provider::ask(&request, effort, &prompt, None, &[], stop)?
            };
            db.record(model, &reply.usage)?;
            reply.text
        };
        let mut selected = None;
        let check = (|| -> Result<_> {
            let next = if !choices.is_empty() {
                let result: V = serde_json::from_str(&answer)?;
                let index = s(&result["choice"])
                    .parse::<usize>()
                    .ok()
                    .and_then(|n| n.checked_sub(1))
                    .filter(|&i| i < choices.len())
                    .ok_or("Expected a different solution")?;
                selected = Some(index);
                target.patch(&choices[index].to_string())?
            } else if patch {
                target.patch(&answer)?
            } else {
                target.replace(&answer)?
            };
            fs::write(&path, next)?;
            c.check_project(&["fmt", "--all"])?;
            let text = fs::read_to_string(&path)?;
            let after = target.formatted(&text)?;
            // A formatter may have touched other files. Only the proposed function
            // may differ in the tree on which we run verification.
            for (file, bytes) in &inputs {
                if file != &target.file && fs::read(c.project.join(file))? != *bytes {
                    return Err("Run cargo fmt before attempting repairs".into());
                }
            }
            let n = verify(&c, &progress, &[], None)?;
            cancelled(stop)?;
            if fs::read_to_string(&path)? != text {
                return Err("Source changed during verification".into());
            }
            Ok((n, text, after))
        })();
        match check {
            Ok((tests, text, after)) => {
                let preview = format!("− {}\n\n+ {after}", &target.original[target.item.clone()]);
                let draft = json!({"path":target.file,"before":target.original,"text":text,"applied":false});
                return Ok(Outcome::Fixed(Box::new(Fix {
                    preview,
                    path: target.file,
                    tests,
                    attempts: attempt,
                    model: name,
                    root,
                    bundle: None,
                    applied: false,
                    own,
                    inputs,
                    draft,
                    work: Some(work),
                })));
            }
            Err(e) => {
                cancelled(stop)?;
                let error = c.diagnostic(&e.to_string());
                // If the model selected one of two rounding modes and a
                // real assertion disproved it, use the next attempt to
                // verify the remaining mode in the same isolated copy.
                // Never infer a choice from "none" or a compiler error.
                if attempt == 1
                    && !own
                    && let ([first, second], Some(index)) = (choices, selected)
                    && error.contains("panicked at ")
                    && error.contains("assertion `left == right` failed")
                {
                    let remaining = if index == 0 { second } else { first };
                    retry_patch = Some(remaining.to_string());
                }
                feedback = format!(
                    "Previous attempt:\n{}\n{}",
                    answer.chars().take(4000).collect::<String>(),
                    error
                        .lines()
                        .filter(|l| l.starts_with(&target.file)
                            || l.starts_with("test ") && l.ends_with("FAILED")
                            || l.starts_with("Expected ")
                            || l.starts_with("Disallowed "))
                        .take(8)
                        .collect::<Vec<_>>()
                        .join("\n")
                );
                if attempt == 3 {
                    return Err(format!(
                        "{} · {error}",
                        tr("Ověření aplikace selhalo. Nic se neuložilo.")
                    )
                    .into());
                }
            }
        }
    }
    unreachable!()
}
