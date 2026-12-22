use onzy::{engine::*, provider::*, store::*, *};
#[cfg(unix)]
use std::fs;
#[cfg(unix)]
use tempfile::tempdir;
#[cfg(unix)]
use url::Url;
#[test]
#[cfg(unix)]
fn import_once() -> Result<()> {
    let dir = tempdir()?;
    let old = dir.path().join("OnZy 0.3");
    let new = dir.path().join("OnZy 0.4");
    let original = Store::init(old.clone(), None)?;
    original.save("slozky.json", &json!([{"name":"Kód"}]))?;
    original.save("credentials.json", &json!({}))?;
    fs::create_dir(old.join("photos"))?;
    fs::write(old.join("photos/a.jpg"), "data")?;
    std::os::unix::fs::symlink(old.join("credentials.json"), old.join("photos/link"))?;
    let url = Url::from_file_path(old.join("photos/a.jpg")).unwrap();
    let run = json!({"id":id(),"task":"Žluťoučký","state":"running","photos":[url.as_str(),"file:///etc/hosts"]});
    original.save("runs/a.json", &run)?;
    let db = Store::init(new.clone(), Some(&old))?;
    let r = &db.runs()?[0];
    assert_eq!(r["state"], "cancelled");
    assert_eq!(r["task"], "Žluťoučký");
    assert_eq!(list(&r["photos"]).len(), 1);
    assert_eq!(
        s(&r["photos"][0]),
        Url::from_file_path(new.join("photos/a.jpg"))
            .unwrap()
            .as_str()
    );
    assert!(!new.join("credentials.json").exists());
    assert!(!new.join("photos/link").exists());
    assert_eq!(original.load("runs/a.json", json!({}))?, run);
    assert_eq!(db.load("slozky.json", json!([]))?[0]["name"], "Kód");
    db.save("slozky.json", &json!([]))?;
    Store::init(new, Some(&old))?;
    assert_eq!(db.load("slozky.json", json!([]))?, json!([]));
    Ok(())
}
#[test]
fn separate_web_and_folders() {
    let folders = json!([{"id":"f","threads":["a","b"]}]);
    let runs = json!([{"id":"a","state":"done","task":"one"},{"id":"b","state":"done","task":"two"},{"id":"c","state":"done","task":"three"},{"id":"d","state":"done","task":"four","browserTask":true}]);
    let a = context(list(&runs), &folders, "a", "f", false);
    assert!(a.contains("one") && a.contains("two") && !a.contains("three") && !a.contains("four"));
    let all = context(list(&runs), &folders, "a", "f", true);
    assert!(all.contains("three") && !all.contains("four"));
}
#[test]
fn routing() {
    let pref = json!({"priority":"claude","off":["gemini"],"effort":"Free"});
    assert!(pool(&pref, "quick", false, false, &[]).is_empty());
    assert!(pool(&pref, "quick", true, false, &[]).is_empty());
    assert!(pool(&pref, "quick", false, true, &[]).is_empty());
    let pref = json!({"priority":"claude","effort":"Medium"});
    assert_eq!(
        pool(&pref, "quick", true, false, &[])[0]["provider"],
        "claude"
    );
    assert!(!pool(&pref, "quick", false, true, &[]).is_empty());
    assert!(
        pool(&pref, "quick", false, true, &[])
            .iter()
            .all(|m| m["provider"] == "chatgpt")
    );
}
#[test]
fn response_formats() -> Result<()> {
    for (service, raw) in [
        (
            "chatgpt",
            r#"{"type":"item.completed","item":{"type":"agent_message","text":"ok"}}
{"type":"turn.completed","usage":{"input_tokens":3}}"#,
        ),
        (
            "claude",
            r#"{"result":"ok","usage":{"input_tokens":1,"cache_read_input_tokens":2}}"#,
        ),
        (
            "gemini",
            r#"{"result":{"status":"SUCCESS","response":"ok","usage":{"input_tokens":3}}}"#,
        ),
        (
            "copilot",
            r#"{"type":"assistant.message","data":{"content":"ok"}}
{"type":"assistant.usage","data":{"inputTokens":3}}"#,
        ),
        (
            "copilot",
            r#"{"type":"assistant.message_delta","data":{"deltaContent":"o"}}
{"type":"assistant.message_delta","data":{"deltaContent":"k"}}
{"type":"result","usage":{"input_tokens":3}}"#,
        ),
        ("local", r#"{"response":"ok","prompt_eval_count":3}"#),
    ] {
        let reply = parse(service, raw)?;
        assert_eq!(reply.text, "ok");
        assert_eq!(reply.usage["input"], 3);
    }
    assert!(parse("claude", r#"{"is_error":true,"result":"error"}"#).is_err());
    Ok(())
}
#[test]
#[cfg(unix)]
fn proposals_and_undo() -> Result<()> {
    let dir = tempdir()?;
    let root = dir.path();
    let path = root.join("a");
    fs::write(&path, "old")?;
    std::os::unix::fs::symlink(root, root.join("link"))?;
    let mut proposals = drafts::proposals(
        root,
        "<<<SOUBOR a>>>\nnew\n<<<KONEC>>>\n<<<SOUBOR ../b>>>\nb\n<<<KONEC>>>\n<<<SOUBOR link/c>>>\nc\n<<<KONEC>>>",
    );
    assert_eq!(proposals.len(), 1);
    let draft = &mut proposals[0];
    drafts::apply(root, draft)?;
    assert_eq!(fs::read_to_string(&path)?, "new\n");
    draft["applied"] = json!(true);
    drafts::apply(root, draft)?;
    assert_eq!(fs::read_to_string(&path)?, "old");
    draft["applied"] = json!(false);
    fs::write(&path, "changed")?;
    assert!(drafts::apply(root, draft).is_err());
    Ok(())
}
#[test]
#[cfg(unix)]
fn cli_plan_and_usage() -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let home = tempdir()?;
    let bin = home.path().join(".local/bin");
    fs::create_dir_all(&bin)?;
    let db = Store::init(home.path().join("data"), None)?;
    let tool = bin.join("codex");
    fs::write(
        &tool,
        r#"#!/bin/sh
test -z "$OPENAI_API_KEY" || exit 1
if [ "$1" = app-server ]; then
 echo '{"id":1,"result":{"account":{"type":"chatgpt"}}}'
 echo '{"id":2,"result":{}}'
 echo '{"id":3,"result":{}}'
 exit 0
fi
if [ "$1" = login ]; then echo "Logged in using ChatGPT" >&2; exit 0; fi
case "$(cat)" in
 *"Rozděl úkol"*) echo '{"type":"item.completed","item":{"type":"agent_message","text":"{\"steps\":[{\"kind\":\"analysis\",\"instructions\":\"test\"}]}"}}';;
 *) echo '{"type":"item.completed","item":{"type":"agent_message","text":"výsledek"}}';;
esac
echo '{"type":"turn.completed","usage":{"input_tokens":2,"output_tokens":5}}'
"#,
    )?;
    fs::set_permissions(&tool, fs::Permissions::from_mode(0o700))?;
    db.save("settings.json", &json!({"off":["claude"]}))?;
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_onzy"))
        .env("HOME", home.path())
        .env("ONZY_DATA", &db.0)
        .env("OPENAI_API_KEY", "test-value")
        .args(["--multi", "test"])
        .output()?;
    assert!(output.status.success(), "{:?}", output);
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "výsledek");
    let runs = db.runs()?;
    assert_eq!(list(&runs[0]["steps"]).len(), 3);
    assert_eq!(runs[0]["steps"][1]["title"], "test");
    assert_eq!(runs[0]["steps"][2]["model"]["model"], "gpt-6.1-terra");
    assert_eq!(runs[0]["steps"][2]["role"], "review");
    assert_eq!(db.totals().values().map(|u| u[0]).sum::<u64>(), 21);
    Ok(())
}

#[test]
#[cfg(unix)]
fn cli_switches_profiles_on_both_limits() -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let home = tempdir()?;
    let db = Store::init(home.path().join("data"), None)?;
    fs::create_dir_all(db.0.join("OnZy-Accounts/chatgpt/1"))?;
    db.save("settings.json", &json!({"off":["claude"]}))?;
    let bin = home.path().join(".local/bin");
    fs::create_dir_all(&bin)?;
    let tool = bin.join("codex");
    fs::write(
        &tool,
        r#"#!/bin/sh
n=1
if [ "$CODEX_HOME" = "$HOME/data/OnZy-Accounts/chatgpt/1" ]; then n=2; fi
if [ "$1" = app-server ]; then
 echo '{"id":1,"result":{"account":{"type":"chatgpt"}}}'
 if [ "$n" = 1 ]; then cat "$HOME/limit"; else echo '{"id":2,"result":{}}'; fi
 echo '{"id":3,"result":{}}'
 exit 0
fi
if [ "$1" = login ]; then echo "Logged in using ChatGPT" >&2; exit 0; fi
echo "{\"type\":\"item.completed\",\"item\":{\"type\":\"agent_message\",\"text\":\"account $n\"}}"
"#,
    )?;
    fs::set_permissions(&tool, fs::Permissions::from_mode(0o700))?;
    for (period, percentage, account) in [
        ("primary", 100, 2),
        ("secondary", 100, 2),
        ("primary", 99, 1),
    ] {
        fs::write(
            home.path().join("limit"),
            format!(
                "{}\n",
                json!({"id":2,"result":{"rateLimits":{(period):{"usedPercent":percentage}}}})
            ),
        )?;
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_onzy"))
            .env("HOME", home.path())
            .env_remove("CODEX_HOME")
            .env("ONZY_DATA", &db.0)
            .arg("test")
            .output()?;
        assert!(out.status.success(), "{out:?}");
        assert_eq!(
            String::from_utf8_lossy(&out.stdout).trim(),
            format!("account {account}")
        );
    }
    Ok(())
}

#[test]
#[cfg(unix)]
fn cli_agent_in_two_folders() -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let home = tempdir()?;
    let db = Store::init(home.path().join("db"), None)?;
    let bin = home.path().join(".local/bin");
    fs::create_dir_all(&bin)?;
    let exe = bin.join("codex");
    fs::write(
        &exe,
        r#"#!/bin/sh
if [ "$1" = app-server ]; then
 echo '{"id":1,"result":{"account":{"type":"chatgpt"}}}'
 echo '{"id":2,"result":{}}'
 echo '{"id":3,"result":{}}'
 exit 0
fi
case "$(cat)" in
 *"Rozděl úkol jako koordinátor"*)
    test ! -e projekt-1 && test ! -e projekt-2 || exit 4
    case "$*" in *features.shell_tool=false*) ;; *) exit 5 ;; esac
    echo planning >> "$HOME/phases"
    echo '{"type":"item.completed","item":{"type":"agent_message","text":"{\"steps\":[{\"worker\":1,\"kind\":\"coding\",\"instructions\":\"Změň oba soubory\"}]}"}}'
    exit 0 ;;
esac
test -f projekt-1/code && test -f projekt-2/code || exit 3
case "$*" in
 *workspace-write*)
    echo writing >> "$HOME/phases"
    echo A > projekt-1/code
    echo B > projekt-2/code ;;
 *read-only*) echo reading >> "$HOME/phases" ;;
 *) exit 6 ;;
esac
echo '{"type":"item.completed","item":{"type":"agent_message","text":"ok"}}'
"#,
    )?;
    fs::set_permissions(&exe, fs::Permissions::from_mode(0o700))?;
    db.save("settings.json", &json!({"off":["claude"]}))?;
    let mut cmd = std::process::Command::new(env!("CARGO_BIN_EXE_onzy"));
    cmd.env("HOME", home.path()).env("ONZY_DATA", &db.0);
    for name in ["first", "second"] {
        let dir = home.path().join(name);
        fs::create_dir(&dir)?;
        fs::write(dir.join("code"), "original")?;
        cmd.arg("--folder").arg(dir);
    }
    let result = cmd.args(["--skill", "agent", "test"]).output()?;
    assert!(result.status.success(), "{result:?}");
    assert_eq!(
        fs::read_to_string(home.path().join("phases"))?,
        "planning\nwriting\nreading\n"
    );
    let mut r = db.runs()?.remove(0);
    assert_eq!(list(&r["proposals"]).len(), 2);
    let file = home.path().join("second/code");
    assert_eq!(fs::read_to_string(&file)?, "original");
    drafts::batch(&mut r, false)?;
    assert_eq!(fs::read_to_string(&file)?, "B\n");
    drafts::batch(&mut r, true)?;
    assert_eq!(fs::read_to_string(&file)?, "original");
    Ok(())
}

#[test]
#[cfg(unix)]
fn check_all_runs_full_test_even_in_free_mode() -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let home = tempdir()?;
    let bin = home.path().join(".local/bin");
    fs::create_dir_all(&bin)?;
    let db = Store::init(home.path().join("data"), None)?;
    db.save("settings.json", &json!({"effort":"Medium","off":["local"]}))?;
    for (name, script) in [
        (
            "codex",
            r#"case "$1" in
app-server)
echo '{"id":1,"result":{"account":{"type":"chatgpt"}}}'
echo '{"id":2,"result":{}}'
echo '{"id":3,"result":{"data":[{"model":"gpt-6.3-astra"}]}}'
;;
exec)
echo "$*" >> "$HOME/checked"
echo '{"type":"item.completed","item":{"type":"agent_message","text":"13"}}'
echo '{"type":"turn.completed","usage":{"input_tokens":11,"output_tokens":2}}'
;;
esac"#,
        ),
        (
            "claude",
            r#"case "$1 $2" in
"auth status") echo '{"loggedIn":true,"authMethod":"claude.ai"}';;
"-p /usage") echo '{"result":"Current session: 11% used"}';;
*) while [ "$#" -gt 1 ]; do
     if [ "$1" = "--model" ]; then echo "$2" >> "$HOME/claude-models"; break; fi
     shift
   done
   case "$(cat)" in
 *"Zkontroluj testy"*) echo '{"type":"result","result":"{\"answer\":13,\"failed\":[1]}","usage":{"input_tokens":23,"output_tokens":2}}';;
 *) echo '{"type":"result","result":"13","usage":{"input_tokens":23,"output_tokens":2}}';;
 esac;;
esac"#,
        ),
        (
            "agy",
            r#"echo '{"result":{"status":"SUCCESS","response":"13","usage":{"input_tokens":9,"output_tokens":2}}}'"#,
        ),
        (
            "copilot",
            r#"echo 'Error: No authentication information found.' >&2; exit 1"#,
        ),
    ] {
        let file = bin.join(name);
        fs::write(&file, format!("#!/bin/sh\n{script}\n"))?;
        fs::set_permissions(&file, fs::Permissions::from_mode(0o700))?;
    }
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_onzy"))
        .env("HOME", home.path())
        .env("ONZY_DATA", &db.0)
        .args(["--all-models", "--effort", "Free"])
        .output()?;
    let report = String::from_utf8_lossy(&out.stdout);
    assert!(!out.status.success());
    assert!(report.contains("Copilot není přihlášený"), "{report}");
    assert!(
        report.contains("Závěrečná kontrola · Opus 5.6 · Model potvrdil"),
        "{report}"
    );
    assert!(report.contains("Sonnet 5.6 · OK · 13"), "{report}");
    assert_eq!(
        fs::read_to_string(home.path().join("claude-models"))?
            .lines()
            .collect::<Vec<_>>(),
        ["haiku", "claude-sonnet-5-6", "claude-opus-5-6"]
    );
    assert_eq!(report.matches(" · OK · 13").count(), 13, "{report}");
    assert_eq!(fs::read_dir(db.0.join("runs"))?.count(), 0);
    let actual = fs::read_to_string(home.path().join("checked"))?;
    let ids = actual
        .lines()
        .map(|line| {
            line.split_once("-m ")
                .unwrap()
                .1
                .split_whitespace()
                .next()
                .unwrap()
        })
        .collect::<Vec<_>>();
    assert_eq!(
        ids,
        MODEL_GROUPS[1].1.iter().copied().rev().collect::<Vec<_>>()
    );
    let totals = db.totals();
    assert_eq!(totals.len(), 14);
    for id in [
        "gpt-5.6-luna",
        "gpt-6-astra",
        "gpt-6-sol",
        "gpt-6.1-sol",
        "gpt-6.2-astra",
    ] {
        assert_eq!(totals[id], [13, 13]);
    }
    assert_eq!(totals["opus"], [25, 25]);
    assert_eq!(totals["gpt-6.3-astra"], [13, 13]);
    Ok(())
}

#[test]
#[cfg(unix)]
fn parallel_bullets_overlap_and_preserve_order() -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let home = tempdir()?;
    let bin = home.path().join(".local/bin");
    fs::create_dir_all(&bin)?;
    let db = Store::init(home.path().join("data"), None)?;
    db.save(
        "settings.json",
        &json!({"off":["claude","local","copilot"],"effort":"Custom","effortModels":{"Custom":{"chatgpt":{"gpt-6.2-sol":true,"gpt-6-luna":true},"gemini":{"gemini-4-hydrogen-medium":true}}}}),
    )?;
    for (name, other, answer) in [
        (
            "codex",
            "agy",
            r#"sleep 0.1
echo '{"type":"item.completed","item":{"type":"agent_message","text":"one"}}'
echo '{"type":"turn.completed","usage":{"input_tokens":11,"output_tokens":2}}'"#,
        ),
        (
            "agy",
            "codex",
            r#"echo '{"result":{"status":"SUCCESS","response":"two","usage":{"input_tokens":9,"output_tokens":2}}}'"#,
        ),
    ] {
        let path = bin.join(name);
        let script = r#"#!/bin/sh
if [ "$1" = app-server ]; then
 echo '{"id":1,"result":{"account":{"type":"chatgpt"}}}'
 echo '{"id":2,"result":{}}'
 echo '{"id":3,"result":{"data":[]}}'
 exit 0
fi
input=$(cat)
case "$input" in
 *"Rozděl úkol jako koordinátor"*)
 printf '%s' "$input" > "$HOME/plan.in"
 echo '{"type":"item.completed","item":{"type":"agent_message","text":"{\"steps\":[{\"worker\":2,\"kind\":\"quick\",\"instructions\":\"Přelož první\"},{\"worker\":1,\"kind\":\"quick\",\"instructions\":\"Přelož druhý\"}]}"}}'
 exit 0;;
 *"Zkontroluj celé původní zadání"*)
 printf '%s' "$input" > "$HOME/review.in"
 echo '{"type":"item.completed","item":{"type":"agent_message","text":"ověřeno"}}'
 echo '{"type":"turn.completed","usage":{"input_tokens":11,"output_tokens":2}}'
 exit 0;;
esac
printf '%s' "$input" > "$HOME/SELF.in"
for i in $(seq 1 50); do
 if [ -s "$HOME/OTHER.in" ]; then
  ANSWER
  exit 0
 fi
 sleep 0.05
done
exit 1
"#
        .replace("SELF", name)
        .replace("OTHER", other)
        .replace("ANSWER", answer);
        fs::write(&path, script)?;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700))?;
    }
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_onzy"))
        .env("HOME", home.path())
        .env("ONZY_DATA", &db.0)
        .args(["--parallel", "Přelož:\n- první\n- druhý"])
        .output()?;
    assert!(out.status.success(), "{out:?}");
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "ověřeno");
    let review = fs::read_to_string(home.path().join("review.in"))?;
    assert!(review.contains("one\n\ntwo") && review.contains("první") && review.contains("druhý"));
    let runs = db.runs()?;
    let plan = fs::read_to_string(home.path().join("plan.in"))?;
    assert!(
        plan.contains("první")
            && plan.contains("druhý")
            && plan.contains("gpt-6-luna")
            && !plan.contains("gpt-6.2-sol")
    );
    let steps = list(&runs[0]["steps"]);
    assert_eq!(steps.len(), 4);
    assert_eq!(steps[0]["model"]["model"], "gpt-6.2-sol");
    assert_eq!(steps[1]["model"]["model"], "gpt-6-luna");
    assert_eq!(steps[2]["model"]["model"], "gemini-4-hydrogen-medium");
    assert_eq!(steps[3]["model"]["model"], "gpt-6.2-sol");
    for (name, own, other) in [("codex", "první", "druhý"), ("agy", "druhý", "první")] {
        let text = fs::read_to_string(home.path().join(format!("{name}.in")))?;
        assert!(
            text.contains("Přelož") && text.contains(own) && !text.contains(other),
            "{text}"
        );
    }
    Ok(())
}

#[test]
fn graph_and_browser_toggles_are_independent() {
    for (first, second) in [("graphify", "playwright"), ("playwright", "graphify")] {
        let mut skill = String::new();
        set_tool(&mut skill, first, true);
        set_tool(&mut skill, second, true);
        assert!(uses_graph(&skill) && uses_web(&skill));
        assert!(web(&json!({"skill":skill})));
        set_tool(&mut skill, first, false);
        assert_eq!(skill, second);
        set_tool(&mut skill, second, false);
        assert!(skill.is_empty());
    }
}

#[test]
#[cfg(unix)]
fn combined_web_and_graph_review_is_isolated() -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let home = tempdir()?;
    let db = Store::init(home.path().join("data"), None)?;
    let bin = home.path().join(".local/bin");
    let project = home.path().join("project");
    fs::create_dir_all(&bin)?;
    fs::create_dir_all(&project)?;
    fs::write(project.join("local-only"), "project")?;
    db.save(
        "settings.json",
        &json!({"effort":"Custom","effortModels":{"Custom":{"chatgpt":{"gpt-6.1-terra":true}}}}),
    )?;
    for (name, script) in [
        (
            "playwright-cli",
            r#"test ! -e local-only || exit 5
case "$*" in
 *location.href*) echo https://example.org/ ;;
 *innerText*) echo "WEB_CZ" ;;
 *close*) touch "$HOME/web-closed" ;;
esac"#,
        ),
        (
            "graphify",
            r#"test -f "$HOME/web-closed" && test -f "$2/local-only" || exit 4
echo "GRAPH_CZ" > "$GRAPHIFY_OUT/GRAPH_REPORT.md"
touch "$GRAPHIFY_OUT/graph.html""#,
        ),
        (
            "codex",
            r#"if [ "$1" = app-server ]; then
 echo '{"id":1,"result":{"account":{"type":"chatgpt"}}}'
 echo '{"id":2,"result":{}}'
 echo '{"id":3,"result":{"data":[]}}'
 exit 0
fi
test ! -e local-only || exit 7
input=$(cat)
case "$input" in
 *WEB_CZ*GRAPH_CZ*) echo '{"type":"item.completed","item":{"type":"agent_message","text":"ověřeno"}}' ;;
 *WEB_CZ*) echo '{"type":"item.completed","item":{"type":"agent_message","text":"WEB_CZ"}}' ;;
 *) exit 2 ;;
esac"#,
        ),
    ] {
        let path = bin.join(name);
        fs::write(&path, format!("#!/bin/sh\n{script}\n"))?;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700))?;
    }
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_onzy"))
        .env("HOME", home.path())
        .env("ONZY_DATA", &db.0)
        .arg("--folder")
        .arg(&project)
        .args([
            "--skill",
            "playwright",
            "--skill",
            "graphify",
            "--allow",
            "example.org",
            "Porovnej https://example.org/",
        ])
        .output()?;
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "ověřeno");
    let run = db.runs()?.remove(0);
    assert!(web(&run) && run["map"].is_string());
    Ok(())
}

#[cfg(unix)]
#[test]
fn fallback_waits_for_busy_worker_and_keeps_finished_points() -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    for fail_second in [false, true] {
        let home = tempdir()?;
        let bin = home.path().join(".local/bin");
        fs::create_dir_all(&bin)?;
        let db = Store::init(home.path().join("data"), None)?;
        db.save("settings.json",&json!({"off":["claude","local","copilot"],"effort":"Custom","effortModels":{"Custom":{"chatgpt":{"gpt-6.2-sol":true,"gpt-6-luna":true},"gemini":{"gemini-4-hydrogen-medium":true}}}}))?;
        let codex = r#"#!/bin/sh
if [ "$1" = app-server ]; then
 echo '{"id":1,"result":{"account":{"type":"chatgpt"}}}'
 echo '{"id":2,"result":{}}'
 echo '{"id":3,"result":{"data":[]}}'
 exit 0
fi
input=$(cat)
case "$input" in
 *"Rozděl úkol jako koordinátor"*)
 echo '{"type":"item.completed","item":{"type":"agent_message","text":"{\"steps\":[{\"worker\":2,\"instructions\":\"první\"},{\"worker\":1,\"instructions\":\"druhý\"}]}"}}'
 exit 0;;
 *"Zkontroluj celé původní zadání"*)
 printf '%s' "$input" > "$HOME/review"
 echo '{"type":"item.completed","item":{"type":"agent_message","text":"OK"}}'
 exit 0;;
esac
mkdir "$HOME/active" || { touch "$HOME/conflict";exit 2; }
trap 'rmdir "$HOME/active"' EXIT
case "$input" in
 *první*) echo first >> "$HOME/calls"; sleep 0.6; value=one;;
 *druhý*) echo second >> "$HOME/calls"; if test -f "$HOME/fail";then echo unavailable >&2;exit 1;fi; value=two;;
 *) exit 3;;
esac
printf '{"type":"item.completed","item":{"type":"agent_message","text":"%s"}}\n' "$value"
"#;
        for (name, script) in [
            ("codex", codex),
            ("agy", "#!/bin/sh\necho unavailable >&2\nexit 1\n"),
        ] {
            let path = bin.join(name);
            fs::write(&path, script)?;
            fs::set_permissions(path, fs::Permissions::from_mode(0o700))?;
        }
        if fail_second {
            fs::write(home.path().join("fail"), "")?;
        }
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_onzy"))
            .env("HOME", home.path())
            .env("ONZY_DATA", &db.0)
            .args(["--parallel", "Přelož:\n- první\n- druhý"])
            .output()?;
        assert_eq!(out.status.success(), !fail_second, "{out:?}");
        assert!(!home.path().join("conflict").exists());
        let calls = fs::read_to_string(home.path().join("calls"))?;
        assert_eq!(calls.lines().filter(|l| *l == "first").count(), 1);
        assert_eq!(calls.lines().filter(|l| *l == "second").count(), 1);
        let runs = db.runs()?;
        let steps = list(&runs[0]["steps"]);
        assert_eq!(steps[1]["output"], "one");
        if fail_second {
            assert_eq!(steps[2]["state"], "failed");
            assert!(!home.path().join("review").exists());
        } else {
            assert_eq!(steps[2]["output"], "two");
            assert!(fs::read_to_string(home.path().join("review"))?.contains("one\n\ntwo"));
        }
    }
    Ok(())
}

#[test]
fn script_only_never_falls_back_to_models() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let db = Store::init(dir.path().join("profile"), None)?;
    db.save(
        "settings.json",
        &json!({"off":["claude","chatgpt","local","gemini","copilot"]}),
    )?;
    let invoke = |args: &[&str]| {
        std::process::Command::new(env!("CARGO_BIN_EXE_onzy"))
            .env("ONZY_DATA", &db.0)
            .env("ONZY_OFFLINE", "1")
            .args(args)
            .output()
    };
    let result = invoke(&[
        "--script-only",
        "--",
        "CSV:\nKolik řádků má výdaje > příjmy?\npříjmy;výdaje\n50;60\n40;40\n35;20",
    ])?;
    assert!(result.status.success(), "{result:?}");
    assert_eq!(String::from_utf8_lossy(&result.stdout).trim(), "1");
    let file = dir.path().join("data.csv");
    std::fs::write(&file, "a,b\n1,2\n3,4\n")?;
    let from_file = invoke(&[
        "--script-only",
        "--input",
        file.to_str().unwrap(),
        "--",
        "/csv-count",
    ])?;
    assert!(from_file.status.success(), "{from_file:?}");
    assert_eq!(String::from_utf8_lossy(&from_file.stdout).trim(), "2");
    let rejected = invoke(&["--script-only", "--", "Tell me a story"])?;
    assert!(!rejected.status.success());
    assert!(String::from_utf8_lossy(&rejected.stderr).contains("No matching script"));
    for args in [
        vec!["--script-only"],
        vec!["--script-only", "--all-models", "--", "task"],
        vec!["--status", "--script-only"],
        vec!["--script-only", "--"],
    ] {
        assert!(!invoke(&args)?.status.success());
    }
    assert_eq!(db.runs()?.len(), 2);
    assert!(db.totals().is_empty());
    Ok(())
}

#[test]
fn learned_file_commands_work_without_teacher_accounts() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let db = Store::init(dir.path().join("fresh"), None)?;
    let file = dir.path().join("warehouse.txt");
    let path = file.to_str().unwrap();
    let invoke = |args: &[&str]| {
        std::process::Command::new(env!("CARGO_BIN_EXE_onzy"))
            .env("ONZY_DATA", &db.0)
            .env("ONZY_OFFLINE", "1")
            .args(args)
            .output()
    };
    assert!(!invoke(&["--learn-procedures"])?.status.success());
    assert!(!db.0.join("learned-procedures.json").exists());
    std::fs::write(&file, format!(" Z1\n{} A2\nz1\n", " a2 \n".repeat(30000)))?;
    for (command, want) in [
        ("Očisti a seřaď skladové kódy", "A2\nZ1"),
        ("Find duplicate IDs ignoring case", "a2\nz1"),
        ("Spočítej výskyty stavů", "30001\ta2\n2\tz1"),
    ] {
        let out = invoke(&["--input", path, "--", command])?;
        assert!(out.status.success(), "{out:?}");
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim_end(), want);
    }
    let data = format!("false\n{}null\nfalse\n", "{\"x\":1}\n".repeat(20000));
    std::fs::write(&file, &data)?;
    let out = invoke(&[
        "--script-only",
        "--input",
        path,
        "--",
        "Count distinct non-null JSONL events",
    ])?;
    assert!(out.status.success(), "{out:?}");
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "2");
    std::fs::write(&file, format!("{data}invalid"))?;
    assert!(
        !invoke(&["--input", path, "--", "/event-count"])?
            .status
            .success()
    );
    assert!(
        !invoke(&[
            "--input",
            path,
            "--",
            "Count statuses ignoring case and explain"
        ])?
        .status
        .success()
    );
    assert!(db.totals().is_empty());
    assert!(!db.0.join("usage.jsonl").exists());
    Ok(())
}
