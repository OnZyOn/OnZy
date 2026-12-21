//! Separate official CLI profiles. Never copy or read authentication files.
use crate::{
    provider::{find, run},
    *,
};
use std::{fs, path::PathBuf, process::Command, sync::atomic::AtomicBool};

fn folder(service: &str, n: usize) -> Result<PathBuf> {
    if !matches!(service, "claude" | "chatgpt") {
        return Err("Nepodporovaný profil".into());
    }
    Ok(store::Store::open()?
        .0
        .join("OnZy-Accounts")
        .join(service)
        .join(n.to_string()))
}
pub fn count(service: &str) -> usize {
    let mut n = 1;
    while n < 100 && folder(service, n).is_ok_and(|p| p.is_dir() && !p.is_symlink()) {
        n += 1;
    }
    n
}
pub fn add(service: &str) -> Result<usize> {
    let n = count(service);
    if n >= 100 {
        return Err("Příliš mnoho profilů".into());
    }
    let path = folder(service, n)?;
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder
        .recursive(true)
        .create(path.parent().ok_or("Chybí cesta")?)?;
    builder.recursive(false).create(path)?;
    Ok(n)
}
pub(crate) fn profile(cmd: &mut Command, service: &str, n: usize) -> Result<()> {
    if n != 0 {
        let path = folder(service, n)?;
        if path.is_symlink() || !path.is_dir() {
            return Err("Neplatný profil".into());
        }
        cmd.env(
            if service == "claude" {
                "CLAUDE_CONFIG_DIR"
            } else {
                "CODEX_HOME"
            },
            path,
        );
    }
    Ok(())
}
#[derive(Clone, Debug, Default)]
pub struct Status {
    pub signed: bool,
    pub label: String,
    pub plan: Option<String>,
    pub limits: Vec<(String, f64, i64, String)>,
    pub models: Vec<String>,
}
impl Status {
    pub fn available(&self, name: &str, multiple: bool, now: i64) -> bool {
        (self.models.is_empty() || self.models.iter().any(|m| m == name))
            && self.has_quota(name, multiple, now)
    }
    pub(crate) fn has_quota(&self, name: &str, multiple: bool, now: i64) -> bool {
        self.signed && self.blocked_until(name, multiple, now) <= now
    }

    pub(crate) fn blocked_until(&self, name: &str, multiple: bool, now: i64) -> i64 {
        let lower = name.to_ascii_lowercase();
        let ceiling = if multiple { 100. } else { 95. };
        self.limits
            .iter()
            .filter(|(_, used, reset, family)| {
                *reset > now && (family.is_empty() || lower.contains(family)) && *used >= ceiling
            })
            .map(|(_, _, until, _)| *until)
            .max()
            .unwrap_or(now)
    }
}
fn plan(v: &V) -> Option<String> {
    let raw = s(v).trim();
    if raw.is_empty()
        || ["unknown", "null", "none"]
            .iter()
            .any(|x| raw.eq_ignore_ascii_case(x))
    {
        return None;
    }
    let mut label = raw.replace(['_', '-'], " ");
    label.get_mut(..1)?.make_ascii_uppercase();
    Some(label)
}
fn claude_status(v: &V) -> Status {
    Status {
        signed: v["loggedIn"] == true && v["authMethod"] == "claude.ai",
        label: s(&v["email"]).to_owned(),
        plan: plan(&v["subscriptionType"]),
        ..Default::default()
    }
}
fn codex_status(raw: &str) -> Status {
    let mut st = Status::default();
    for line in raw.lines() {
        let Ok(v) = serde_json::from_str::<V>(line) else {
            continue;
        };
        let r = &v["result"];
        match v["id"].as_i64() {
            Some(1) => {
                st.signed = r["account"]["type"] == "chatgpt";
                st.label = s(&r["account"]["email"]).into();
                st.plan = plan(&r["account"]["planType"]).or(st.plan);
            }
            Some(2) => {
                let main = r["rateLimits"]
                    .as_object()
                    .map(|_| &r["rateLimits"])
                    .unwrap_or(&r["rateLimitsByLimitId"]["codex"]);
                if st.plan.is_none() {
                    st.plan = plan(&main["planType"]);
                }
                let mut buckets = vec![(String::new(), main)];
                if let Some(extra) = r["rateLimitsByLimitId"].as_object() {
                    for (id, b) in extra {
                        if main["limitId"] != *id && id != "codex" {
                            buckets.push((id.to_lowercase(), b));
                        }
                    }
                }
                for (family, b) in buckets {
                    for key in ["primary", "secondary"] {
                        let w = &b[key];
                        if let Some(p) = w["usedPercent"].as_f64() {
                            let title = match w["windowDurationMins"].as_i64() {
                                Some(300) => "5 h",
                                Some(10080) => "Týden",
                                Some(1440) => "Den",
                                Some(_) => "Kvóta",
                                _ if key == "primary" => "5 h",
                                _ => "Týden",
                            };
                            st.limits.push((
                                title.into(),
                                p,
                                w["resetsAt"].as_i64().unwrap_or(i64::MAX),
                                family.clone(),
                            ))
                        }
                    }
                }
            }
            Some(3) => {
                st.models = list(&r["data"])
                    .iter()
                    .filter(|m| m["hidden"] != true)
                    .filter_map(|m| m["model"].as_str().or(m["id"].as_str()).map(String::from))
                    .collect()
            }
            _ => {}
        }
    }
    st
}
fn claude_reset(value: &str, now: chrono::DateTime<chrono::Local>) -> Option<i64> {
    use chrono::{Datelike, Local, NaiveDateTime, TimeZone};
    let raw = value
        .split_once("resets ")?
        .1
        .split(" (")
        .next()?
        .trim()
        .replace(" at ", " ");
    let raw = if raw.contains(':') {
        raw
    } else {
        raw.replace("am", ":00am").replace("pm", ":00pm")
    };
    let mut best = None;
    for year in now.year() - 1..=now.year() + 1 {
        for fmt in ["%Y %b %e %I:%M%P", "%Y %b %e %H:%M"] {
            let Ok(dt) = NaiveDateTime::parse_from_str(&format!("{year} {raw}"), fmt) else {
                continue;
            };
            if let Some(ts) = Local.from_local_datetime(&dt).earliest() {
                let diff = ts.timestamp() - now.timestamp();
                if (-3600..=8 * 86400).contains(&diff) {
                    best = Some(ts.timestamp());
                }
            }
        }
    }
    best
}
fn reset_iso(v: &V) -> i64 {
    chrono::DateTime::parse_from_rfc3339(s(v))
        .map(|d| d.timestamp())
        .unwrap_or(i64::MAX)
}
fn free_usage(service: &str, v: &V) -> Status {
    let mut st = Status::default();
    if service == "gemini" {
        for group in list(&v["command"]["data"]["groups"]) {
            for b in list(&group["buckets"]) {
                if let Some(left) = b["remaining_fraction"]
                    .as_f64()
                    .filter(|n| (0.0..=1.0).contains(n))
                {
                    let label = match s(&b["window"]) {
                        "weekly" => "Týden",
                        "daily" => "Den",
                        "monthly" => "Měsíc",
                        "five_hour" | "5h" => "5 h",
                        _ => "Kvóta",
                    };
                    st.limits.push((
                        label.into(),
                        100. * (1. - left),
                        reset_iso(&b["reset_time"]),
                        s(&group["name"]).to_string(),
                    ));
                }
            }
        }
    } else if let Some(quotas) = v["result"]["quotaSnapshots"].as_object() {
        for (key, b) in quotas {
            if b["entitlementRequests"] == -1 || b["entitlementRequests"] == 0 {
                continue;
            }
            if let Some(left) = b["remainingPercentage"]
                .as_f64()
                .filter(|n| (0.0..=100.0).contains(n))
            {
                let label = match key.as_str() {
                    "premium_interactions" => "Premium",
                    "chat" => "Chat",
                    "completions" => "Doplňování",
                    _ => key,
                };
                st.limits.push((
                    label.into(),
                    100. - left,
                    reset_iso(&b["resetDate"]),
                    String::new(),
                ));
            }
        }
    }
    st.signed = !st.limits.is_empty();
    st
}
pub fn free_status(service: &str, stop: &AtomicBool) -> Result<Status> {
    let dir = tempfile::tempdir()?;
    let data = if service == "gemini" {
        let raw = run(
            Command::new(find("agy").ok_or("Chybí Gemini")?).args(["usage", "--json"]),
            dir.path(),
            "",
            stop,
        )?;
        serde_json::from_str(&raw)?
    } else {
        let msg =
            json!({"jsonrpc":"2.0","id":1,"method":"account.getQuota","params":{}}).to_string();
        let raw = run(
            Command::new(find("copilot").ok_or("Chybí Copilot")?).args([
                "--headless",
                "--stdio",
                "--no-auto-update",
            ]),
            dir.path(),
            &format!("Content-Length: {}\r\n\r\n{msg}", msg.len()),
            stop,
        )?;
        raw.split("Content-Length: ")
            .filter_map(|piece| {
                let (_, body) = piece.split_once("\r\n\r\n")?;
                serde_json::from_str::<V>(body).ok()
            })
            .find(|v| v["id"] == 1)
            .ok_or("Copilot nevrátil kvótu")?
    };
    let mut st = free_usage(service, &data);
    if service == "gemini" {
        let models = run(
            Command::new(find("agy").ok_or("Chybí Gemini")?).arg("models"),
            dir.path(),
            "",
            stop,
        )?;
        st.models = models
            .lines()
            .filter_map(|line| line.split_whitespace().next())
            .filter(|name| name.starts_with("gemini-"))
            .map(str::to_owned)
            .collect();
        st.signed = !st.models.is_empty();
    }
    Ok(st)
}
pub fn countdown(reset: i64, now: i64) -> String {
    use crate::lang::{tr, trf};
    if reset == i64::MAX {
        return tr("čas neuveden").into();
    }
    let t = reset.saturating_sub(now);
    if t <= 0 {
        return tr("čekám na obnovu").into();
    }
    let m = t.saturating_add(59) / 60;
    match m {
        1 if t < 60 => "< 1 min".into(),
        1..=59 => trf("za {} min", &[&m]),
        60..=1439 => trf("za {} h {} min", &[&(m / 60), &(m % 60)]),
        _ => trf(
            "za {} d {} h {} min",
            &[&(m / 1440), &((m / 60) % 24), &(m % 60)],
        ),
    }
}
pub fn percent(used: f64) -> String {
    let n = if used > 0. && used < 0.1 {
        "<0.1".into()
    } else if used > 99.9 && used < 100. {
        "<100".into()
    } else if used.fract().abs() < 0.00001 {
        format!("{used:.0}")
    } else {
        format!("{used:.1}")
    };
    crate::lang::percent(&n)
}

fn claude_usage(st: &mut Status, text: &str) {
    for line in text.lines() {
        let Some((scope, value)) = line.trim().split_once(": ") else {
            continue;
        };
        let title = if scope.starts_with("Current session") {
            "5 h"
        } else if scope.starts_with("Current week") {
            "Týden"
        } else {
            continue;
        };
        let family = scope
            .split_once('(')
            .map(|(_, x)| x.trim_end_matches(')').to_lowercase().replace(" only", ""))
            .filter(|f| f != "all models")
            .unwrap_or_default();
        if let Some(p) = value.split('%').next().and_then(|v| v.parse().ok()) {
            st.limits.push((
                title.into(),
                p,
                claude_reset(value, chrono::Local::now()).unwrap_or(i64::MAX),
                family,
            ))
        }
    }
}
pub fn status(service: &str, n: usize, stop: &AtomicBool) -> Result<Status> {
    let tool = if service == "claude" {
        "claude"
    } else {
        "codex"
    };
    let exe = find(tool).ok_or("Nástroj není nainstalovaný")?;
    let dir = tempfile::tempdir()?;
    let mut cmd = Command::new(&exe);
    profile(&mut cmd, service, n)?;
    if service == "chatgpt" {
        let input = concat!(
            "{\"method\":\"initialize\",\"id\":0,\"params\":{\"clientInfo\":{\"name\":\"onzy\",\"title\":\"OnZy\",\"version\":\"0.5\"}}}\n",
            "{\"method\":\"initialized\",\"params\":{}}\n",
            "{\"method\":\"account/read\",\"id\":1,\"params\":{\"refreshToken\":false}}\n",
            "{\"method\":\"account/rateLimits/read\",\"id\":2}\n",
            "{\"method\":\"model/list\",\"id\":3,\"params\":{\"limit\":100,\"includeHidden\":false}}\n"
        );
        let raw = run(cmd.arg("app-server"), dir.path(), input, stop)?;
        if raw.lines().any(|l| {
            serde_json::from_str::<V>(l).is_ok_and(|v| v["id"] == 1 && v["result"].is_object())
        }) {
            return Ok(codex_status(&raw));
        }
        return Err("Codex nevrátil stav".into());
    }
    let raw = run(cmd.args(["auth", "status"]), dir.path(), "", stop)?;
    let v: V = serde_json::from_str(&raw)?;
    let mut st = claude_status(&v);
    if st.signed {
        let mut cmd = Command::new(exe);
        profile(&mut cmd, service, n)?;
        if let Ok(out) = run(
            cmd.args([
                "-p",
                "/usage",
                "--output-format",
                "json",
                "--setting-sources",
                "",
                "--strict-mcp-config",
                "--no-session-persistence",
            ]),
            dir.path(),
            "",
            stop,
        ) && let Ok(v) = serde_json::from_str::<V>(&out)
        {
            claude_usage(&mut st, s(&v["result"]))
        }
    }
    Ok(st)
}
pub fn exhausted(message: &str) -> bool {
    let text = message.to_lowercase();
    [
        "usage_limit_reached",
        "usage limit reached",
        "hit your usage limit",
        "rate_limit_exceeded",
        "weekly limit reached",
        "5-hour limit reached",
        "hit your limit",
        "quota exceeded",
        "hit your weekly",
        "out of extra usage",
    ]
    .iter()
    .any(|s| text.contains(s))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn service_plans() {
        let st = claude_status(
            &json!({"loggedIn":true,"authMethod":"claude.ai","subscriptionType":"max"}),
        );
        assert!(st.signed);
        assert_eq!(st.plan.as_deref(), Some("Max"));
        let limits = r#"{"id":2,"result":{"rateLimits":{"planType":"plus"}}}"#;
        let account = r#"{"id":1,"result":{"account":{"type":"chatgpt","planType":"pro"}}}"#;
        assert_eq!(codex_status(limits).plan.as_deref(), Some("Plus"));
        for raw in [
            format!("{limits}\n{account}"),
            format!("{account}\n{limits}"),
        ] {
            assert_eq!(codex_status(&raw).plan.as_deref(), Some("Pro"));
        }
        assert_eq!(plan(&json!("ultra")).as_deref(), Some("Ultra"));
        assert!(plan(&json!("unknown")).is_none());
        assert!(claude_status(&json!({})).plan.is_none());
    }
    #[test]
    fn limits() {
        let st = codex_status(
            "{\"id\":1,\"result\":{\"account\":{\"type\":\"chatgpt\"}}}\n{\"id\":2,\"result\":{\"rateLimits\":{\"primary\":{\"usedPercent\":99,\"resetsAt\":15},\"secondary\":{\"usedPercent\":100,\"resetsAt\":10}}}}",
        );
        assert!(!st.available("x", true, 9));
        assert!(st.available("x", true, 10));
        assert!(!st.available("x", false, 10));
        assert!(st.available("x", false, 15));
        let mut st = Status {
            signed: true,
            ..Default::default()
        };
        claude_usage(
            &mut st,
            "Current session: 98% used\nCurrent week (Opus only): 100% used",
        );
        assert!(!st.available("opus", true, 1));
        assert!(st.available("sonnet", true, 1));
        assert!(!exhausted("transport failed"));
    }
}

impl Status {
    pub fn low_usage(&self, short_only: bool, now: i64) -> bool {
        let window = |label: &str| {
            self.limits.iter().any(|(title, percent, reset, family)| {
                title == label && family.is_empty() && *reset > now && *percent < 10.
            })
        };
        self.signed
            && window("5 h")
            && (if short_only {
                !self.limits.iter().any(|(label, p, reset, family)| {
                    label == "Týden" && family.is_empty() && *reset > now && *p >= 100.
                })
            } else {
                window("Týden")
            })
    }
}
pub fn ready_for_delay(settings: &V, short_only: bool, stop: &AtomicBool) -> bool {
    ["claude", "chatgpt"].into_iter().any(|key| {
        !list(&settings["off"]).iter().any(|x| x == key)
            && (0..count(key)).any(|n| {
                !stop.load(std::sync::atomic::Ordering::Relaxed)
                    && status(key, n, stop)
                        .is_ok_and(|v| v.low_usage(short_only, chrono::Utc::now().timestamp()))
            })
    })
}
#[test]
fn delay_needs_fresh_general_limits() {
    let mut st = Status {
        signed: true,
        ..Default::default()
    };
    assert!(!st.low_usage(true, 5));
    st.limits.push(("5 h".into(), 9., 10, String::new()));
    assert!(st.low_usage(true, 5));
    assert!(!st.low_usage(false, 5));
    st.limits.push(("Týden".into(), 10., 20, String::new()));
    assert!(!st.low_usage(false, 5));
    st.limits[1].1 = 100.;
    assert!(!st.low_usage(true, 5));
    st.limits[1].1 = 0.;
    assert!(st.low_usage(false, 5));
    assert!(!st.low_usage(true, 10));
}

#[cfg(test)]
mod quota_tests {
    use super::*;
    use chrono::{Local, TimeZone};
    #[test]
    fn reads_session_and_week_reset_times() {
        let now = Local.with_ymd_and_hms(2026, 12, 30, 11, 45, 0).unwrap();
        for (text, expected) in [
            (
                "8% used · 2h 16m of 5h · resets Dec 30 at 2pm (Europe/Prague)",
                Local.with_ymd_and_hms(2026, 12, 30, 14, 0, 0).unwrap(),
            ),
            (
                "85% used · day 5 of 7 · resets Jan 2 at 7:15am (Europe/Prague)",
                Local.with_ymd_and_hms(2027, 1, 2, 7, 15, 0).unwrap(),
            ),
        ] {
            assert_eq!(claude_reset(text, now), Some(expected.timestamp()));
        }
        assert_eq!(countdown(3660, 0), "za 1 h 1 min");
        assert_eq!(countdown(90060, 0), "za 1 d 1 h 1 min");
    }
    #[test]
    fn quota_remaining_is_not_usage() {
        let g = free_usage(
            "gemini",
            &json!({"command":{"data":{"groups":[{"buckets":[{"window":"weekly","remaining_fraction":0.25,"reset_time":"2026-12-26T13:25:34Z"}]}]}}}),
        );
        assert_eq!(g.limits[0].0, "Týden");
        assert_eq!(g.limits[0].1, 75.);
        assert_ne!(g.limits[0].2, i64::MAX);
        let c = free_usage(
            "copilot",
            &json!({"result":{"quotaSnapshots":{"premium_interactions":{"remainingPercentage":32.5},"chat":{"entitlementRequests":-1,"remainingPercentage":100}}}}),
        );
        assert_eq!(c.limits.len(), 1);
        assert_eq!(c.limits[0].1, 67.5);
    }
}
