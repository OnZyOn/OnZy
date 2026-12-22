//! Paired phone UI. Only explicit ZeroTier persistence can survive an app restart.
use eframe::egui::*;
use onzy::lang::tr;
use onzy::{
    store::{thread, web},
    *,
};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};
use tiny_http::{Header, Method, Request, Response, Server};
mod network;
mod server;
use onzy::store::Store;
pub use server::{Phone, Preferences, diagnose};

pub enum Operation {
    State(String),
    Prompts,
    Effort(String),
    Options(V),
    Bible(V),
    Send(V),
    Stop(String),
}
pub struct Incoming {
    pub operation: Operation,
    pub reply: mpsc::Sender<(u16, V)>,
    deadline: Instant,
    generation: u64,
}
fn header(name: &str, value: &str) -> Header {
    Header::from_bytes(name.as_bytes(), value.as_bytes()).expect("valid HTTP header")
}
fn respond(r: Request, status: u16, result: V, cookie: Option<&str>) {
    let mut reply = Response::from_string(result.to_string())
        .with_status_code(status)
        .with_header(header("Content-Type", "application/json; charset=utf-8"))
        .with_header(header("Cache-Control", "no-store"));
    if let Some(key) = cookie {
        reply.add_header(header(
            "Set-Cookie",
            &format!("onzy={key}; HttpOnly; SameSite=Strict; Path=/"),
        ));
    }
    let _ = r.respond(reply);
}
fn value<'a>(r: &'a Request, name: &'static str) -> &'a str {
    r.headers()
        .iter()
        .find(|h| h.field.equiv(name))
        .map_or("", |h| h.value.as_str())
}
/// Only ship the UI strings used by the paired page. No account data or
/// conversation content belongs in this unpaired GET response.
fn phone_page() -> String {
    use onzy::lang::{LANGUAGES, current};
    const JS: &str = include_str!("../Resources/phone.js");
    let keys = JS
        .split("uiText('")
        .skip(1)
        .map(|s| s.split_once("')").unwrap().0)
        .collect::<std::collections::BTreeSet<_>>();
    let mut translations = json!({});
    for &language in LANGUAGES {
        for &key in &keys {
            translations[language.code()][key] = json!(language.translate(key));
        }
    }
    let script = translations.to_string().replace('<', r"\u003c");
    include_str!("../Resources/phone.html")
        .replacen("lang=\"en\"", &format!("lang=\"{}\"", current().code()), 1)
        .replacen("/*ONZY_CSS*/", include_str!("../Resources/phone.css"), 1)
        .replacen(
            "/*ONZY_JS*/",
            &JS.replacen("/*ONZY_TRANSLATIONS*/{}", &script, 1),
            1,
        )
}

#[test]
fn phone_page_translates_every_ui_key_without_exposing_other_strings() {
    for &lang in onzy::lang::LANGUAGES {
        let page = lang.scoped(phone_page);
        assert!(page.contains(&format!("lang=\"{}\"", lang.code())));
        let json = page
            .split_once("const dictionaries=")
            .unwrap()
            .1
            .lines()
            .next()
            .unwrap()
            .strip_suffix(';')
            .unwrap();
        let translations: serde_json::Value = serde_json::from_str(json).unwrap();
        let keys: std::collections::BTreeSet<_> = page
            .split("uiText('")
            .skip(1)
            .map(|s| s.split_once("')").unwrap().0)
            .collect();
        let actual = translations[lang.code()].as_object().unwrap();
        assert_eq!(keys.len(), actual.len());
        for key in keys {
            assert_eq!(actual[key], lang.translate(key));
            if lang != onzy::lang::Language::Czech && key != "Bible" {
                assert_ne!(actual[key], key, "{lang:?} {key}");
            }
        }
    }
}

const HISTORY_LIMIT: usize = 20;
const ANSWER_LIMIT: usize = 60_000;

fn visible<'a>(
    runs: &'a [V],
    active: Option<&'a V>,
    settings: &'a V,
) -> impl Iterator<Item = &'a V> {
    active.into_iter().chain(runs.iter().rev()).filter(|r| {
        !web(r)
            && r["modelCheck"] != true
            && !list(&settings["archived"]).iter().any(|a| a == thread(r))
    })
}

// Expose only text already visible on the paired phone. Do not send the
// desktop's shared project context or the contents of proposed files.
pub fn context(runs: &[V], selected: &str, active: Option<&V>, settings: &V) -> V {
    let mut rows: Vec<_> = visible(runs, active, settings)
        .filter(|r| thread(r) == selected)
        .take(HISTORY_LIMIT)
        .filter(|r| r["state"] == "done")
        .map(|r| {
            json!({"thread":selected,"state":"done","task":r["task"],
            "result":s(&r["result"]).chars().take(ANSWER_LIMIT).collect::<String>()})
        })
        .collect();
    rows.reverse();
    let [_, points] =
        onzy::store::context_points(&rows, &[], &V::Null, (selected, ""), "", false, None);
    V::Array(
        points
            .into_iter()
            .map(|p| json!({"task":p.task,"answer":p.answer}))
            .collect(),
    )
}

pub fn state(runs: &[V], selected: &str, active: Option<&V>, settings: &V, busy: bool) -> V {
    let mut seen = std::collections::HashSet::new();
    let mut threads = vec![];
    let mut history = vec![];
    for r in visible(runs, active, settings) {
        let id = thread(r);
        if threads.len() < 40 && seen.insert(id) {
            threads.push(json!({"id":id,"title":s(&r["task"]).chars().take(100).collect::<String>(),"running":r["state"]=="running"}))
        }
        if id == selected && history.len() < HISTORY_LIMIT {
            let steps = list(&r["steps"])
                .iter()
                .map(|x| json!({"state":x["state"],"model":x["model"]["model"],"title":tr(s(&x["title"]))}))
                .collect::<Vec<_>>();
            history.push(json!({"id":r["id"],"task":r["task"],"result":s(&r["result"]).chars().take(ANSWER_LIMIT).collect::<String>(),"error":r["error"].as_str().map(tr),"steps":steps,"state":r["state"]}));
        }
    }
    let mut state = json!({"threads":threads,"model":settings["effort"],"language":onzy::lang::current().code()});
    if settings["effort"] == "Free" {
        state["paid"] = json!(
            onzy::engine::pool(settings, "quick", false, false, &[])
                .iter()
                .any(|m| matches!(s(&m["provider"]), "chatgpt" | "claude" | "copilot"))
        );
    }
    if busy {
        state["obstacle"] = json!(tr("Na počítači běží úkol."))
    }
    if !history.is_empty() {
        history.reverse();
        state["title"] = history[0]["task"].clone();
        state["runs"] = json!(history);
    }
    state
}

#[test]
fn phone_omits_web_and_archived_projects() {
    let runs = vec![
        json!({"id":"web","skill":"playwright","task":"web-only"}),
        json!({"id":"archive","task":"archived-only"}),
        json!({"id":"visible","task":"visible-only"}),
    ];
    for t in ["web", "archive", "visible"] {
        let v = state(&runs, t, None, &json!({"archived":["archive"]}), false);
        assert_eq!(list(&v["threads"]).len(), 1);
        assert_eq!(v["threads"][0]["id"], "visible");
        assert_eq!(v["runs"].is_array(), t == "visible");
    }
}

pub fn set_effort(db: &onzy::store::Store, settings: &mut V, level: &str) -> (u16, V) {
    if !matches!(level, "Free" | "Medium" | "High" | "Custom") {
        return (400, json!({"error":tr("Neplatný režim Effort.")}));
    }
    let mut next = settings.clone();
    next["effort"] = json!(level);
    if db.save("settings.json", &next).is_err() {
        return (500, json!({"error":tr("Režim se nepodařilo uložit.")}));
    }
    *settings = next;
    (200, json!({"model":level}))
}
#[test]
fn phone_effort_changes_preserve_choices() -> onzy::Result<()> {
    let dir = tempfile::tempdir()?;
    let db = onzy::store::Store::init(dir.path().into(), None)?;
    let mut cfg = json!({"effort":"Medium","effortModels":{"Free":{"claude":{"opus":true}}}});
    for level in ["Custom", "High", "Medium", "Free"] {
        assert_eq!(set_effort(&db, &mut cfg, level).0, 200);
        assert_eq!(db.load("settings.json", json!({}))?["effort"], level);
    }
    assert_eq!(set_effort(&db, &mut cfg, "other").0, 400);
    assert_eq!(cfg["effort"], "Free");
    assert_eq!(state(&[], "", None, &cfg, false)["paid"], true);
    Ok(())
}
