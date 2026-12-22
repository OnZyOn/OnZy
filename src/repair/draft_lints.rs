//! Apply machine-applicable Clippy suggestions to an unsaved new binary.
//! Coordinates come from a fresh compiler run on the frozen draft, never
//! from provider output. The caller still verifies the entire project.
use super::*;
use std::collections::BTreeSet;

const MAIN: &str = "src/main.rs";

fn corrected(source: &str, output: &str) -> Option<(String, usize)> {
    let mut edits = BTreeSet::new();
    for line in output.lines() {
        let Ok(value) = serde_json::from_str::<V>(line) else {
            continue;
        };
        let msg = &value["message"];
        if value["reason"] != "compiler-message" || msg["level"] != "warning" {
            continue;
        }
        for help in list(&msg["children"]) {
            let spans = list(&help["spans"]);
            if help["level"] != "help"
                || spans.is_empty()
                || !spans.iter().all(|span| {
                    span["file_name"] == MAIN
                        && span["expansion"].is_null()
                        && span["suggestion_applicability"] == "MachineApplicable"
                        && span["suggested_replacement"].is_string()
                })
            {
                continue;
            }
            // A multipart suggestion is indivisible. Deduplicate identical
            // reports from the bin and bin-test invocations.
            for span in spans {
                let start = usize::try_from(span["byte_start"].as_u64()?).ok()?;
                let end = usize::try_from(span["byte_end"].as_u64()?).ok()?;
                let replacement = span["suggested_replacement"].as_str()?;
                source.get(start..end)?;
                edits.insert((start, end, replacement.to_owned()));
            }
        }
    }
    let n = edits.len();
    if !(1..=32).contains(&n) {
        return None;
    }
    let mut previous = None;
    let mut updated = source.to_owned();
    for (start, end, replacement) in edits.into_iter().rev() {
        if previous.is_some_and(|p| p < end || p == start) {
            return None;
        }
        updated.replace_range(start..end, &replacement);
        previous = Some(start);
    }
    if updated == source
        || syn::parse_file(&updated).is_err()
        || project_checks::rust_tests(&updated) != project_checks::rust_tests(source)
    {
        return None;
    }
    Some((updated, n))
}

pub(crate) fn fix(draft: &V, stop: &AtomicBool) -> Option<(V, usize)> {
    let files = draft.as_array()?;
    if files.iter().any(|e| e["before"] != "") {
        return None;
    }
    let manifest = files.iter().find(|e| e["path"] == "Cargo.toml")?["after"].as_str()?;
    let file = files.iter().position(|f| f["path"] == MAIN)?;
    let source = files[file]["after"].as_str()?;
    let stage = tempfile::tempdir().ok()?;
    let root = stage.path().canonicalize().ok()?;
    let compiler = Compiler::for_repair(&root, stop, manifest.as_bytes(), b"", false).ok()?;
    fs::write(compiler.project.join(MAIN), source).ok()?;
    let out = compiler
        .check_project(&[
            "clippy",
            "--offline",
            "--release",
            "--all-targets",
            "--quiet",
            "--message-format=json",
        ])
        .ok()?;
    let (updated, n) = corrected(source, &out)?;
    let mut next = draft.clone();
    next[file]["after"] = json!(updated);
    Some((next, n))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suggestions_are_atomic_scoped_and_do_not_weaken_tests() {
        let src = "// ň\nfn main(){let _x = 0;}\n#[test] fn check(){assert!(true);}";
        let span = |word: &str, replace: &str| {
            let start = src.find(word).unwrap();
            json!({"file_name":MAIN,"byte_start":start,"byte_end":start+word.len(),
            "suggestion_applicability":"MachineApplicable","suggested_replacement":replace})
        };
        let report = |parts: &[V]| {
            json!({"reason":"compiler-message","message":{"level":"warning","children":[{"level":"help","spans":parts}]}}).to_string()
        };
        let e = span("_x", "_y");
        let one = report(std::slice::from_ref(&e));
        assert_eq!(
            corrected(src, &format!("{one}\n{one}")),
            Some((src.replace("_x", "_y"), 1))
        );
        for (field, invalid) in [
            ("file_name", json!("src/lib.rs")),
            ("byte_start", json!(4)),
            ("suggestion_applicability", json!("MaybeIncorrect")),
        ] {
            let mut wrong = span("0", "2");
            wrong[field] = invalid;
            assert!(corrected(src, &report(&[e.clone(), wrong])).is_none());
        }
        assert!(corrected(src, &report(&[e, span("_x = 0", "_x = 1")])).is_none());
        assert!(corrected(src, &report(&[span("true", "false")])).is_none());
    }

    #[test]
    #[ignore = "requires installed Rust tooling and the macOS compiler sandbox"]
    fn draft_lints_resolve_in_the_real_sandbox() {
        let draft = json!([{"path":"Cargo.toml","before":"","after":"[package]\nname=\"sample\"\nversion=\"0.1.0\"\nedition=\"2024\"\n"},
            {"path":MAIN,"before":"","after":"fn flag(n:usize) -> bool {n >= 1 && n <= 12}\nfn main(){println!(\"{}\",flag(1));}\n#[test] fn covered(){assert!(flag(5));}\n"}]);
        let (updated, n) = fix(&draft, &AtomicBool::new(false)).unwrap();
        assert!(n > 0);
        assert_eq!(updated[0], draft[0]);
        assert!(s(&updated[1]["after"]).contains(".contains("));
        assert!(fix(&updated, &AtomicBool::new(false)).is_none());
    }
}
