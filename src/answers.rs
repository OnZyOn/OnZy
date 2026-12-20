//! Stack Exchange citations. Only a user-entered query or a list of known
//! programming topics may be sent to the public endpoint.
use crate::*;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
static PAUSE: AtomicI64 = AtomicI64::new(0);
fn request(path: &str, params: &[(&str, &str)], stop: &AtomicBool) -> Result<V> {
    if PAUSE.load(Ordering::Relaxed) > chrono::Utc::now().timestamp() {
        return Err("Stack Overflow požádal o pauzu".into());
    }
    let mut url = url::Url::parse(&format!("https://api.stackexchange.com/2.3/{path}"))?;
    url.query_pairs_mut()
        .append_pair("site", "stackoverflow")
        .append_pair("order", "desc")
        .extend_pairs(params);
    let dir = tempfile::tempdir()?;
    let text = provider::run(
        std::process::Command::new("/usr/bin/curl").args([
            "-q",
            "-fsS",
            "--compressed",
            "--max-time",
            "15",
            url.as_str(),
        ]),
        dir.path(),
        "",
        stop,
    )?;
    let v: V = serde_json::from_str(&text)?;
    if let Some(wait) = v["backoff"].as_i64() {
        PAUSE.store(
            chrono::Utc::now().timestamp().saturating_add(wait),
            Ordering::Relaxed,
        )
    }
    Ok(v["items"].clone())
}
fn plain(text: &str) -> String {
    let mut in_tag = false;
    text.chars()
        .filter(|c| match c {
            '<' => {
                in_tag = true;
                false
            }
            '>' => {
                in_tag = false;
                false
            }
            _ => !in_tag,
        })
        .take(1500)
        .collect::<String>()
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
}
fn sources(questions: &[V], answers: &[V]) -> String {
    let mut out = Vec::new();
    for q in questions.iter().take(3) {
        let Some(best) = answers
            .iter()
            .filter(|a| {
                a["question_id"] == q["question_id"] && a["score"].as_i64().is_some_and(|n| n >= 0)
            })
            .max_by_key(|a| {
                a["score"]
                    .as_i64()
                    .unwrap_or_default()
                    .saturating_add(if a["is_accepted"] == true { 5 } else { 0 })
            })
        else {
            continue;
        };
        let Some(id) = best["answer_id"].as_u64() else {
            continue;
        };
        out.push(format!(
            "{} · {} · {}\nhttps://stackoverflow.com/a/{id}\n{}",
            plain(s(&q["title"])),
            plain(s(&best["owner"]["display_name"])),
            s(&best["content_license"]),
            plain(s(&best["body"]))
        ));
    }
    out.join("\n\n")
}
pub fn search(query: &str, stop: &AtomicBool) -> Result<String> {
    let questions = request(
        "search/advanced",
        &[
            ("q", query.trim()),
            ("answers", "1"),
            ("pagesize", "3"),
            ("sort", "relevance"),
        ],
        stop,
    )?;
    let ids = list(&questions)
        .iter()
        .filter_map(|q| q["question_id"].as_u64().map(|n| n.to_string()))
        .collect::<Vec<_>>()
        .join(";");
    if ids.is_empty() {
        return Err("Žádné výsledky".into());
    }
    let answers = request(
        &format!("questions/{ids}/answers"),
        &[
            ("sort", "votes"),
            ("filter", "withbody"),
            ("pagesize", "30"),
        ],
        stop,
    )?;
    let text = sources(list(&questions), list(&answers));
    if text.is_empty() {
        return Err("Žádné výsledky".into());
    }
    Ok(text)
}
pub fn topics(task: &str) -> String {
    let lower = task.to_lowercase();
    let words = lower
        .split(|c: char| !c.is_alphanumeric())
        .collect::<std::collections::HashSet<_>>();
    [
        "rust",
        "cargo",
        "clippy",
        "tokio",
        "python",
        "javascript",
        "typescript",
        "react",
        "css",
        "html",
        "java",
        "swift",
        "sql",
        "sqlite",
        "postgresql",
        "docker",
        "git",
        "async",
        "borrow",
        "lifetime",
        "error",
        "compile",
        "compiler",
        "exception",
        "timeout",
        "memory",
        "array",
        "string",
        "json",
        "http",
        "api",
    ]
    .into_iter()
    .filter(|term| words.contains(term))
    .take(5)
    .collect::<Vec<_>>()
    .join(" ")
}
#[test]
fn attributes_accepted_answer() {
    let q = json!([{"question_id":3,"title":"Q"}]);
    let a = json!([{"question_id":3,"answer_id":7,"score":3},{"question_id":3,"answer_id":8,"score":1,"is_accepted":true,"body":"<p>yes</p>","owner":{"display_name":"Author"}}]);
    let out = sources(list(&q), list(&a));
    assert!(out.contains("Author") && out.contains("/a/8") && out.contains("yes"));
    assert_eq!(topics("Rust secretproject Cargo"), "rust cargo");
}
