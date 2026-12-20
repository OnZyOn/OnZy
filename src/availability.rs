//! Session-local pauses for individual Free models. Manual checks always run.
use crate::*;
use std::{
    collections::HashMap,
    sync::{LazyLock, Mutex},
    time::{Duration, Instant},
};

#[derive(Debug)]
pub(crate) struct Problem {
    pub message: String,
    pub seconds: u64,
}
impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}
impl std::error::Error for Problem {}

static PAUSES: LazyLock<Mutex<HashMap<String, (Instant, String)>>> =
    LazyLock::new(Default::default);

fn reset_seconds(text: &str) -> Option<u64> {
    let mut rest = text.split_once("resets in ")?.1;
    let mut seconds = 0u64;
    for (unit, factor) in [('d', 86400), ('h', 3600), ('m', 60), ('s', 1)] {
        rest = rest.trim_start();
        let n = rest.bytes().take_while(u8::is_ascii_digit).count();
        if n > 0
            && let Some(tail) = rest[n..].strip_prefix(unit)
        {
            seconds = seconds.checked_add(rest[..n].parse::<u64>().ok()?.checked_mul(factor)?)?;
            rest = tail;
        }
    }
    (1..=31 * 86400).contains(&seconds).then_some(seconds)
}

fn classify(service: &str, text: &str) -> Option<Problem> {
    let lower = text.to_lowercase();
    if service == "gemini" && lower.contains("individual quota reached") {
        return Some(Problem {
            message: "Gemini · vyčerpaný limit účtu".into(),
            seconds: reset_seconds(&lower).unwrap_or(300),
        });
    }
    if service == "copilot" && lower.contains("access denied by policy settings") {
        let mut message="Copilot CLI · přístup zamítnut zásadami účtu. Zkontrolujte povolení Copilot CLI a předplatné na GitHubu. U firemního účtu může být nutné povolení správce.".to_string();
        if let Some((_, tail)) = text.split_once("Request ID: ") {
            let id: String = tail
                .chars()
                .take_while(|c| c.is_ascii_hexdigit() || *c == ':')
                .take(80)
                .collect();
            message.push_str(&format!(" ID požadavku {id}"));
        }
        return Some(Problem {
            message,
            seconds: 900,
        });
    }
    None
}

pub(crate) fn clear(id: &str) {
    PAUSES.lock().unwrap().remove(id);
}
pub fn paused(id: &str) -> Option<String> {
    let mut pauses = PAUSES.lock().unwrap();
    let (until, reason) = pauses.get(id)?;
    let left = until.saturating_duration_since(Instant::now());
    if left.is_zero() {
        pauses.remove(id);
        return None;
    }
    Some(format!(
        "{reason} · další pokus {}",
        accounts::countdown(left.as_secs().max(1) as i64, 0)
    ))
}

pub(crate) fn run<T>(
    service: &str,
    id: &str,
    checking: bool,
    call: impl FnOnce() -> Result<T>,
) -> Result<T> {
    if !checking && let Some(message) = paused(id) {
        return Err(message.into());
    }
    match call() {
        Ok(reply) => {
            clear(id);
            Ok(reply)
        }
        Err(e) => {
            let problem = if let Some(p) = e.downcast_ref::<Problem>() {
                Problem {
                    message: p.message.clone(),
                    seconds: p.seconds,
                }
            } else if let Some(p) = classify(service, &e.to_string()) {
                p
            } else {
                return Err(e);
            };
            let until = Instant::now() + Duration::from_secs(problem.seconds.clamp(1, 31 * 86400));
            PAUSES
                .lock()
                .unwrap()
                .insert(id.to_owned(), (until, problem.message.clone()));
            Err(paused(id).unwrap_or(problem.message).into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn free_model_pause_and_recheck() {
        let id = "gemini-test-only";
        let result = run::<()>("gemini", id, false, || {
            Err("Individual quota reached. Resets in 145h52m14s.".into())
        });
        assert!(result.unwrap_err().to_string().contains("6 d 1 h"));
        assert!(run::<()>("gemini", id, false, || panic!()).is_err());
        assert!(run("gemini", id, true, || Ok(())).is_ok());
        assert!(paused(id).is_none());
        assert_eq!(reset_seconds("resets in 145h52m10s."), Some(525130));
        assert_eq!(reset_seconds("resets in 9m2s"), Some(542));
    }
    #[test]
    fn policy_is_not_a_login_failure() {
        let p = classify(
            "copilot",
            "exit status: 1 Error: Access denied by policy settings (Request ID: E475:B36A)",
        )
        .unwrap();
        assert!(p.message.contains("E475:B36A"));
        assert!(p.message.contains("správce"));
        assert!(classify("copilot", "network error").is_none());
    }
}
