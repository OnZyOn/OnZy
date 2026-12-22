use super::*;

#[test]
fn preserving_a_handler_prevents_intercepting_its_commands_in_main() {
    let src = r#"
        fn handle(parts:&[&str]) { match parts { ["POP"] => (), _ => () } }
        fn main() { match "x" { "COUNT" => (), _ => handle(&[]) } }
    "#;
    for constraint in ["Ponech funkci handle.", "Preserve POP."] {
        let task = format!("Change only main in src/main.rs. {constraint} Run cargo test.");
        let plan = EntryEdit::locate(&task, src).unwrap();
        assert!(
            plan.edit(r#"{ match "x" { "POP" => (), _ => handle(&[]) } }"#)
                .is_err()
        );
        assert!(plan.edit("{ println!(\"handle()\"); }").is_err());
        assert!(
            plan.edit(r#"{ match "x" { "COUNT" => println!("POP"), _ => handle(&[]) } }"#)
                .is_ok()
        );
    }
}

#[test]
fn entry_edit_never_expands_beyond_one_explicit_main() -> Result<()> {
    let task = "In src/main.rs fix the CLI. Change only main so it compiles. Run cargo test.";
    let src = "// háčky\r\nfn helper() { todo!() }\r\nfn main() {\r\n    helper();\r\n}\r\n#[test] fn secret_case() {}\r\n";
    let change = EntryEdit::locate(task, src).unwrap();
    let (prompt, _) = change.request(task, "", &V::Null);
    assert!(!prompt.contains("secret_case") && !prompt.contains("todo!"));
    let patch = change.edit("{\n    println!(\"čau\");\n}")?;
    assert_eq!(
        patch["edits"][0]["before"],
        "fn main() {\r\n    helper();\r\n}"
    );
    assert_eq!(
        patch["edits"][0]["after"],
        "fn main() {\r\n    println!(\"čau\");\r\n}"
    );
    for bad in [
        "{\r\n    helper();\r\n}",
        "{ } fn main() {}",
        "{ include!(\"x\"); }",
        "{ unsafe {} }",
    ] {
        assert!(change.edit(bad).is_err());
    }
    assert!(EntryEdit::locate("Uprav pouze funkci main v souboru src/main.rs.", src).is_some());
    for task in [
        "Change only src/main.rs.",
        "Change only main.rs in src/main.rs.",
        "In src/main.rs change main and the tests.",
        "Change only main and run in src/main.rs.",
    ] {
        assert!(EntryEdit::locate(task, src).is_none());
    }
    assert!(EntryEdit::locate(task, &format!("{src}\nfn main() {{}}")).is_none());
    assert!(EntryEdit::locate(task, "#[cfg(test)] fn main() {}").is_none());
    assert!(EntryEdit::locate(task, "mod nested { fn main() {} }").is_none());
    Ok(())
}
const CODE: &str = "// Čísla\nfn double(n: i32) -> i32 { n + 2 }\n#[test]\nfn example(){assert_eq!(double(3), 6);}\n";
const FAILURE: &str = "thread 'example' panicked at src/routing.rs:4:16:";

fn inputs(path: &str, code: &str) -> Inputs {
    [(path.to_string(), code.as_bytes().to_vec())]
        .into_iter()
        .collect()
}

#[test]
fn newly_requested_tests_need_a_matching_success() {
    let names = [("src/lib.rs", "checks::overflow".to_owned())];
    for rejected in [
        "test checks::old ... ok\ntest checks::overflow ... ignored\ntest result: ok. 1 passed",
        "test not_checks::overflow ... ok",
        "test unrelated::checks::overflow ... ok",
        "test checks::overflow ... FAILED",
        "test checks::overflow_old ... ok",
    ] {
        assert!(!new_test_passed(rejected, &names));
    }
    assert!(new_test_passed("test checks::overflow ... ok", &names));
    assert!(new_test_passed(
        "test math::checks::overflow - should panic ... ok",
        &[("src/math.rs", "checks::overflow".to_owned())]
    ));
}

#[test]
fn compiler_retry_requires_every_new_error_line_in_one_function() -> Result<()> {
    let before = "fn sum(a:&i32,b:&i32) -> i32 {\n    0\n}\n";
    let body = "    let x:i32 = a;\n    let y:i32 = b;\n    x+y";
    let edits = json!([{"path":"src/lib.rs","before":"    0","after":body}]);
    let changes =
        [json!({"path":"src/lib.rs","before":before,"text":before.replace("    0",body)})];
    let line = |row| {
        format!("src/lib.rs:{row}:17: error[E0308]: mismatched types: expected i32, found &i32")
    };
    let report = format!("{}\n{}\n{}", line(3), line(2), line(3));
    let fix = CompilerRetry::locate(&changes, &edits, &report, 1).unwrap();
    assert_eq!(fix.count(), 2);
    assert!(fix.borrow_adjustment().is_none());
    assert!(fix.apply(&json!({"line_2":"*a"})).is_err());
    let corrected = fix.apply(&json!({"line_2":"*a","line_3":"*b"}))?;
    assert_eq!(
        corrected[0]["after"],
        "    let x:i32 = *a;\n    let y:i32 = *b;\n    x+y"
    );
    let mixed = format!("{report}\nsrc/lib.rs:1:5: error[E0308]: original code");
    assert!(CompilerRetry::locate(&changes, &edits, &mixed, 1).is_none());
    let ambiguous = json!([edits[0], edits[0]]);
    assert!(CompilerRetry::locate(&changes, &ambiguous, &report, 1).is_none());
    Ok(())
}

#[test]
fn borrowed_key_adjustment_requires_a_matching_typed_diagnostic() -> Result<()> {
    let before =
        "fn f(k: &&str, map: &std::collections::BTreeMap<String,usize>) -> bool {\n    false\n}";
    for (argument, ty) in [("k", "&str"), ("&k", "&&str")] {
        let line = format!("    map.contains_key({argument})");
        let col = line.find('(').unwrap() + 2;
        let changes =
            [json!({"path":"src/lib.rs","before":before,"text":before.replace("    false",&line)})];
        let edits = json!([{"path":"src/lib.rs","before":"    false","after":line}]);
        let error = format!(
            "src/lib.rs:2:{col}: error[E0277]: the trait bound 'String: Borrow<{ty}>' is not satisfied"
        );
        let fix = CompilerRetry::locate(&changes, &edits, &error, 1).unwrap();
        let proposal = fix
            .borrow_adjustment()
            .expect("only remove the excess reference layers");
        assert_eq!(
            fix.apply(&proposal)?[0]["after"],
            "    map.contains_key(*k)"
        );
        let unrelated = error.replace(ty, "u8");
        assert!(
            CompilerRetry::locate(&changes, &edits, &unrelated, 1)
                .unwrap()
                .borrow_adjustment()
                .is_none()
        );
    }
    Ok(())
}

#[test]
fn borrow_a_range_only_when_rustc_points_at_the_new_unsized_binding() -> Result<()> {
    let before = "fn sample(a: &[u16]) {\n    let _ = a;\n}";
    let diagnostic =
        "error[E0277]: the size for values of type `[u16]` cannot be known at compilation time";
    let retry = |line: &str, column: usize, diagnostic: &str| {
        let changes = [json!({"path":"src/lib.rs","before":before,
            "text":before.replace("    let _ = a;",line)})];
        let edits = json!([{"path":"src/lib.rs","before":"    let _ = a;","after":line}]);
        let error = format!("src/lib.rs:2:{column}: {diagnostic}");
        CompilerRetry::locate(&changes, &edits, &error, 1)
    };
    let line = "    let část = a[1..=4];";
    let fix = retry(line, 9, diagnostic).unwrap();
    let action = fix.borrow_adjustment().expect("borrow a slice in place");
    assert_eq!(fix.apply(&action)?[0]["after"], "    let část = &a[1..=4];");
    for (source, col, issue) in [
        (line, 12, diagnostic),
        (line, 9, "error[E0277]: other trait bound"),
        ("    let x = a[1];", 9, diagnostic),
        ("    let x = &a[1..];", 9, diagnostic),
        ("    let x = f()[1..];", 9, diagnostic),
        ("    let x = a[1..]; let y = 2;", 9, diagnostic),
    ] {
        assert!(
            retry(source, col, issue)
                .and_then(|f| f.borrow_adjustment())
                .is_none()
        );
    }
    Ok(())
}

#[test]
fn typed_retry_keeps_unicode_and_only_changes_the_failing_argument() -> Result<()> {
    let before = "fn positive(i: i32) -> bool { i>0 }\nfn f(n: &i32) -> bool {\n    false\n}";
    let line = "    /* č */ positive(n)";
    let next = before.replace("    false", line);
    let changes = [json!({"path":"src/lib.rs","before":before,"text":next})];
    let edits = json!([{"path":"src/lib.rs","before":"    false","after":line}]);
    let col = line.split_once("(n)").unwrap().0.chars().count() + 2;
    let err =
        format!("src/lib.rs:3:{col}: error[E0308]: mismatched types: expected 'i32', found '&i32'");
    let fix = CompilerRetry::locate(&changes, &edits, &err, 1).unwrap();
    let (_, schema) = fix.request();
    assert!(list(&schema["properties"]["line_3"]["enum"]).contains(&json!("*n")));
    assert!(fix.apply(&json!({"line_3":"positive(n)"})).is_err());
    let corrected = fix.apply(&json!({"line_3":"*n"}))?;
    assert_eq!(corrected[0]["after"], line.replace("(n)", "(*n)"));
    Ok(())
}

#[test]
fn rejected_changes_keep_the_compiler_location_without_resending_tests() -> Result<()> {
    let before = "// Čísla\r\nfn double(n: i32) -> i32 {\r\n    n\r\n}\r\n";
    let after = before.replace("    n\r\n", "    n * 2.0\r\n");
    let test = "#[test] fn check(){ assert_eq!(double(2),4); }\r\n";
    let edits = json!([
        {"path":"src/lib.rs","before":"    n","after":"    n * 2.0"},
        {"path":"src/lib.rs","before":"}\r\n","after":format!("}}\r\n{test}")}
    ]);
    let changes = [json!({"path":"src/lib.rs","before":before,"text":format!("{after}{test}")})];
    let err = "exit status: 101\nsrc/lib.rs:3:7: error[E0277]: cannot multiply integer by float";
    let retry = CompilerRetry::locate(&changes, &edits, err, 1).expect("compiler position");
    let (prompt, schema) = retry.request();
    assert!(prompt.contains("E0277") && prompt.contains("n * 2.0"));
    assert!(!prompt.contains("assert_eq!"));
    assert_eq!(schema["required"], json!(["line_3"]));
    let fixed = retry.apply(&json!({"line_3":"n * 2"}))?;
    assert_eq!(fixed[0]["after"], "    n * 2");
    assert_eq!(fixed[1], edits[1]);
    for bad in [
        json!({}),
        json!({"line_3":"n * 2.0"}),
        json!({"line_3":"n * 2\n// bad"}),
        json!({"line_3":"std::process::exit(2)"}),
        json!({"line_3":"n * 2","path":"lib.rs"}),
    ] {
        assert!(retry.apply(&bad).is_err());
    }
    for other in [
        "src/lib.rs:5:25: error[E0308]: inside test",
        "src/lib.rs:2:5: error[E0308]: existing signature",
        "src/main.rs:3:7: error[E0308]: unrelated file",
        "src/lib.rs:3:7: warning: lint",
        "thread 'x' panicked at src/lib.rs:3:7:",
    ] {
        assert!(CompilerRetry::locate(&changes, &edits, other, 1).is_none());
    }
    Ok(())
}

#[test]
fn temporary_text_in_a_new_draft_can_become_owned_without_rewriting_parameters() {
    let file = "// Žluťoučký\nfn label(input: &str) -> &'static str { &input.to_owned() }\n#[test] fn check() {}\n";
    let draft = json!([{"path":"src/main.rs","before":"","after":file}]);
    let error = "src/main.rs:2:41: error[E0515]: cannot return reference to temporary value";
    let fix = DraftRepair::locate(&draft, error).unwrap();
    assert!(fix.schema()["properties"]["owned"].is_object());
    let body = "{ input.to_owned() }";
    let answer = json!({"owned":true,"body":body});
    let next = fix.apply(&draft, &answer).unwrap();
    assert_eq!(
        fix.apply(
            &draft,
            &json!({"owned":true,"body":"fn label(input: &str) -> String { input.to_owned() }"})
        )
        .unwrap(),
        next
    );
    assert!(
        fix.apply(
            &draft,
            &json!({"owned":true,"body":"fn label(other: &str) -> String { other.to_owned() }"})
        )
        .is_err()
    );
    assert_eq!(
        next[0]["after"],
        file.replace("&'static str", "String")
            .replace("&input.to_owned()", "input.to_owned()")
    );
    assert!(
        fix.apply(
            &draft,
            &json!({"owned":false,"body":"{ Box::leak(input.to_owned().into_boxed_str()) }"})
        )
        .is_err()
    );
    let other = DraftRepair::locate(&draft, &error.replace("E0515", "E0308")).unwrap();
    assert!(other.apply(&draft, &answer).is_err());
    let existing = json!([{"path":"src/main.rs","before":file,"after":file}]);
    assert!(DraftRepair::locate(&existing, error).is_none());
}

#[test]
fn targeted_draft_retry_can_only_change_the_identified_function() {
    let draft = json!([{"path":"Cargo.toml","before":"","after":"unchanged"},{"path":"src/main.rs","before":"","after":CODE}]);
    let fix = DraftRepair::locate(&draft, "src/main.rs:2:26: error: wrong operation").unwrap();
    assert!(fix.prompt().contains("fn double"));
    let corrected = fix.apply(&draft, &json!({"body":"{ n * 2 }"})).unwrap();
    assert_eq!(corrected[0], draft[0]);
    assert_eq!(corrected[1]["after"], CODE.replace("n + 2", "n * 2"));
    for bad in [
        "{ n + 2 }",
        "{ 0 } fn fake() {}",
        "{ std::process::exit(1) }",
    ] {
        assert!(fix.apply(&draft, &json!({"body":bad})).is_err());
    }
    assert!(DraftRepair::locate(&draft, "src/other.rs:2:26: error: unrelated").is_none());
    assert!(
        DraftRepair::locate(&draft, "src/main.rs:2:4: error: function is never used").is_none()
    );
    let multiple = "src/main.rs:2:26: error: wrong operation\nsrc/main.rs:4:20: error: unrelated";
    assert!(DraftRepair::locate(&draft, multiple).is_none());
}

#[test]
fn repairs_only_the_suspect_body_and_never_the_test() {
    let t = target::locate(&inputs("src/routing.rs", CODE), FAILURE, true).unwrap();
    let next = t.replace("{ n * 2 }").unwrap();
    let options = t.operator_choices();
    assert_eq!(options.len(), 3);
    assert!(
        options
            .iter()
            .any(|edit| t.patch(&edit.to_string()).is_ok_and(|s| s == next))
    );
    assert_eq!(
        t.patch(r#"{"before":"n + 2","after":"n * 2"}"#).unwrap(),
        next
    );
    for edit in [
        r#"{"before":"double(3)","after":"double(4)"}"#,
        r#"{"before":"n","after":"std::process::exit(1)"}"#,
        r#"{"before":"n","after":"n"}"#,
        r#"{"before":"n","after":"n} fn extra(){n"}"#,
    ] {
        assert!(t.patch(edit).is_err());
    }
    assert_eq!(
        t.replace("fn double(n: i32) -> i32 { n * 2 }").unwrap(),
        next
    );
    assert!(t.replace("fn double(n: u32) -> u32 { n * 2 }").is_err());
    assert!(
        t.replace("fn double(n: i32) -> i32 { n * 2 } fn extra() {}")
            .is_err()
    );
    assert_eq!(next, CODE.replace("n + 2", "n * 2"));
    assert!(t.formatted(&next).is_ok());
    assert!(t.formatted(&next.replace("6", "5")).is_err());
    for candidate in [
        "{ n + 2 }",
        "{n} fn fake(){}",
        "{unsafe {n}}",
        "{std::fs::read(\".\"); n}",
        "{ include_str!(\"file\"); n }",
        "{ #[allow(warnings)] let a=3; n }",
        "{n} //more",
    ] {
        assert!(t.replace(candidate).is_err(), "{candidate}");
    }
}

#[test]
fn ambiguity_infrastructure_sensitive_inputs_and_maintenance_are_not_sent() {
    let a =
        format!("{CODE}fn another(n:i32)->i32 {{n}}\n").replace("double(3)", "double(another(3))");
    assert!(target::locate(&inputs("src/routing.rs", &a), FAILURE, true).is_none());
    assert!(
        target::locate(
            &inputs("src/routing.rs", CODE),
            "No space left on device",
            true
        )
        .is_none()
    );
    for file in [
        "src/repair/mod.rs",
        "src/vault.rs",
        "src/provider.rs",
        "src/gui/updates/macos.rs",
    ] {
        assert!(
            target::locate(
                &inputs(file, CODE),
                &FAILURE.replace("src/routing.rs", file),
                true
            )
            .is_none()
        );
    }
    let private = CODE.replace("n + 2", "/* password=secret */ n");
    assert!(target::locate(&inputs("src/routing.rs", &private), FAILURE, true).is_none());
}

#[test]
fn repairs_compiler_error_and_recognizes_separate_integration_test() {
    let mut files = inputs("src/lib.rs", "pub fn count(n:u8)->u8 { n + 1 }");
    let err = "src/lib.rs:1:28: error[E0308]: mismatched types";
    assert!(target::locate(&files, err, false).is_some());
    let czech = "pub fn čtení()->u8 { \"žluťoučký\" }";
    let col = czech.chars().count() - 1;
    assert!(
        target::locate(
            &inputs("src/lib.rs", czech),
            &format!("src/lib.rs:1:{col}: error: type"),
            false
        )
        .is_some()
    );
    files.insert(
        "tests/demo.rs".into(),
        b"#[test] fn check() {assert_eq!(count(1),2);}".to_vec(),
    );
    let t = target::locate(
        &files,
        "thread 'check' panicked at tests/demo.rs:1:21:",
        false,
    )
    .unwrap();
    assert_eq!(t.file, "src/lib.rs");
    assert!(t.prompt("", false).contains("count(1)"));
}

#[test]
fn target_is_stable_across_parallel_test_order_and_ignores_console_secrets() {
    let files = inputs(
        "src/lib.rs",
        concat!(
            "fn value(x:i32)->i32{x+1}\n",
            "fn report()->i32{value(3)}\n",
            "#[test] fn dependent(){assert_eq!(report(),3);}\n",
            "#[test] fn first(){assert_eq!(value(2),2);}\n",
            "#[test] fn second(){assert_eq!(value(4),4);}\n"
        ),
    );
    let failure = |row| {
        format!(
            "thread 'example' panicked at src/lib.rs:{row}:22:\nleft: 3\nright: 2\nleft: password=mustneverforward\n"
        )
    };
    for order in [[3, 4, 5], [5, 4, 3], [4, 3, 5]] {
        let report = order.map(failure).join("\n");
        let target = target::locate(&files, &report, false).unwrap();
        let prompt = target.prompt("", true);
        assert!(
            prompt.contains("fn value(")
                && prompt.contains("left: 3")
                && !prompt.contains("mustneverforward")
        );
    }
    let tie = [3, 3, 4].map(failure).join("\n");
    assert!(target::locate(&files, &tie, false).is_none());
}

#[test]
fn direct_test_of_dependency_wins_over_failing_caller() {
    let code = "struct S;\nimpl S {\nfn one(&self)->i32{self.two()}\nfn two(&self)->i32{3}\n}\n#[test] fn a(){assert_eq!(S.one(),2);}\n#[test] fn b(){assert_eq!(S.two(),2);}\n";
    let report = "panicked at src/lib.rs:6:16:\npanicked at src/lib.rs:7:16:";
    let resolve = |code| target::locate(&inputs("src/lib.rs", code), report, false);
    assert!(resolve(code).unwrap().prompt("", true).contains("fn two("));
    assert!(resolve(&code.replace("self.two()", "/* self.two() */ 4")).is_none());
}

#[test]
fn follows_one_read_only_command_without_exposing_other_outputs() {
    let code = r#"struct Meter(u64);
impl Meter {
    fn read(&self) -> String { self.0.div_ceil(10).to_string() }
}
fn run(cmd: &str, m: &mut Meter) -> String {
    match cmd {
        "READ" => m.read(),
        _ => "ERROR".to_string(),
    }
}
#[test]
fn check_read() {
    let mut m = Meter(42);
    assert_eq!(run("READ", &mut m), "4");
}
"#;
    let resolve = |text: &str| {
        let report =
            "panicked at src/lib.rs:14:5:\nleft: \"5\"\nright: \"4\"\nleft: \"never forward this\"";
        target::locate(&inputs("src/lib.rs", text), report, false)
    };
    let t = resolve(code).expect("accessor");
    let prompt = t.prompt("", true);
    assert!(prompt.contains("fn read(") && !prompt.contains("fn run("));
    assert!(prompt.contains("left: 5\nright: 4") && !prompt.contains("never forward"));
    let repaired = t.replace("{ (self.0 / 10).to_string() }").unwrap();
    let edits = t.operator_choices();
    assert_eq!(edits.len(), 2);
    assert_eq!(t.patch(&edits[0].to_string()).unwrap(), repaired);
    assert_eq!(edits[1]["after"], "(self.0 / 5).div_ceil(2).to_string()");
    assert_eq!(
        repaired,
        code.replace("self.0.div_ceil(10)", "(self.0 / 10)")
    );
    for other in [
        code.replace("fn read(", "pub fn read("),
        code.replace("read(&self", "read(&mut self"),
        code.replace("_ =>", r#""OTHER" => m.read(), _ =>"#),
        code.replace("m: &mut Meter", "m: &mut Other"),
        code.replace("m.read()", "another.read()"),
        code.replace("run(\"READ\"", "run(\"OTHER\""),
    ] {
        assert!(resolve(&other).is_none_or(|t| !t.prompt("", true).contains("fn read(")));
    }
}

#[test]
fn wrong_manifest_links_cancellation_and_unrelated_files() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let stop = AtomicBool::new(false);
    assert!(Compiler::for_repair(root, &stop, b"other", b"other", true).is_err());
    fs::create_dir(root.join("src"))?;
    for name in [
        "src/lib.rs",
        "Cargo.toml",
        "Cargo.lock",
        ".env",
        "settings.json",
        "other.rs",
    ] {
        fs::write(root.join(name), "x")?;
    }
    assert_eq!(snapshot(root, false, &stop)?.len(), 3);
    std::os::unix::fs::symlink(root.join("other.rs"), root.join("src/link.rs"))?;
    assert!(snapshot(root, false, &stop).is_err());
    assert!(
        inspect(
            root,
            false,
            &json!({}),
            &Store::init(root.join("db"), None)?,
            &AtomicBool::new(true),
            |_| {}
        )
        .is_err()
    );
    Ok(())
}

#[test]
fn edit_keeps_backup_supports_undo_and_detects_concurrent_changes() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let db = Store::init(root.join("db"), None)?;
    let stop = AtomicBool::new(false);
    fs::create_dir(root.join("src"))?;
    let file = root.join("src/lib.rs");
    for name in ["src/lib.rs", "Cargo.toml", "Cargo.lock"] {
        fs::write(root.join(name), "old")?;
    }
    let mut fix = Fix {
        path: "src/lib.rs".into(),
        model: "test".into(),
        root: root.into(),
        own: false,
        tests: 1,
        attempts: 1,
        inputs: snapshot(root, false, &stop)?,
        draft: json!({"path":"src/lib.rs","before":"old","text":"new","applied":false}),
        work: None,
        preview: String::new(),
        bundle: None,
        applied: false,
    };
    fs::write(root.join("Cargo.lock"), "manual")?;
    assert!(fix.change(&db, &stop).is_err());
    fs::write(root.join("Cargo.lock"), "old")?;
    fix.change(&db, &stop)?;
    assert_eq!(fs::read_to_string(&file)?, "new");
    let backup = fs::read_dir(db.0.join("Repairs"))?.next().unwrap()?.path();
    assert_eq!(fs::read_to_string(backup.join("before.rs"))?, "old");
    fix.change(&db, &stop)?;
    assert_eq!(fs::read_to_string(&file)?, "old");
    fix.change(&db, &stop)?;
    fs::write(&file, "user edit")?;
    assert!(fix.change(&db, &stop).is_err());
    assert_eq!(fs::read_to_string(file)?, "user edit");
    assert!(db.runs()?.is_empty());
    Ok(())
}

#[test]
#[ignore = "requires installed Rust tooling and the macOS compiler sandbox"]
fn verifies_a_rust_project_without_writing_a_lockfile_to_the_source() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let stop = AtomicBool::new(false);
    fs::create_dir(root.join("src"))?;
    fs::write(
        root.join("Cargo.toml"),
        "[package]\nname=\"fixture\"\nversion=\"0.1.0\"\nedition=\"2024\"\n",
    )?;
    fs::write(
        root.join("src/main.rs"),
        "fn main() {}\n#[test] fn invariant() {}\n",
    )?;
    assert!(snapshot(root, true, &stop).is_err());
    assert_eq!(verify_only(root, &stop, &|_| {}, &[], None)?, 1);
    let lock = root.join("Cargo.lock");
    assert!(!lock.exists());
    std::os::unix::fs::symlink("missing-file", &lock)?;
    assert!(snapshot(root, false, &stop).is_err());
    fs::remove_file(&lock)?;
    fs::write(&lock, "invalid manifest!")?;
    assert!(verify_only(root, &stop, &|_| {}, &[], None).is_err());
    assert_eq!(fs::read_to_string(lock)?, "invalid manifest!");
    Ok(())
}
