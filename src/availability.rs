//! Session-local pauses for individual Free models. Manual checks always run.
use crate::lang::{tr, trf};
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

// Never infer quota or sign-in status from a translated error message.
#[derive(Debug)]
pub(crate) enum AccountIssue {
    Limit(String),
    Access(String),
    SignIn(String),
}
impl AccountIssue {
    pub fn title(&self) -> &'static str {
        tr(match self {
            Self::Limit(_) => "Vyčerpaný limit služby",
            Self::Access(_) => "Omezení přístupu",
            Self::SignIn(_) => "Chyba přihlášení",
        })
    }
}
impl std::fmt::Display for AccountIssue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Limit(s) | Self::Access(s) | Self::SignIn(s) => s,
        })
    }
}
impl std::error::Error for AccountIssue {}

const POLICY: &str = "Copilot CLI · přístup zamítnut zásadami účtu. Zkontrolujte povolení Copilot CLI a předplatné na GitHubu. U firemního účtu může být nutné povolení správce.";
const REQUEST: &str = " ID požadavku ";
fn message(reason: &str) -> String {
    if let Some((POLICY, id)) = reason.split_once(REQUEST) {
        return format!("{}{}", tr(POLICY), trf(" ID požadavku {}", &[&id]));
    }
    tr(reason).to_owned()
}

struct Pause {
    until: Instant,
    reason: String,
    service: String,
}
static PAUSES: LazyLock<Mutex<HashMap<String, Pause>>> = LazyLock::new(Default::default);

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
        let mut message = POLICY.to_string();
        if let Some((_, tail)) = text.split_once("Request ID: ") {
            let id: String = tail
                .chars()
                .take_while(|c| c.is_ascii_hexdigit() || *c == ':')
                .take(80)
                .collect();
            message.push_str(REQUEST);
            message.push_str(&id);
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
// Session limits belong to the previous account. A completed login/logout
// must not clear other providers' throttles or block the new account.
pub(crate) fn account_changed(service: &str) {
    PAUSES
        .lock()
        .unwrap()
        .retain(|_, entry| entry.service != service);
}
pub fn paused(id: &str) -> Option<String> {
    let mut pauses = PAUSES.lock().unwrap();
    let Pause { until, reason, .. } = pauses.get(id)?;
    let left = until.saturating_duration_since(Instant::now());
    if left.is_zero() {
        pauses.remove(id);
        return None;
    }
    Some(trf(
        "{} · další pokus {}",
        &[
            &message(reason),
            &accounts::countdown(left.as_secs().max(1) as i64, 0),
        ],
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
            PAUSES.lock().unwrap().insert(
                id.to_owned(),
                Pause {
                    until,
                    reason: problem.message.clone(),
                    service: service.to_owned(),
                },
            );
            let detail = paused(id).unwrap_or_else(|| message(&problem.message));
            match service {
                "gemini" if problem.message == "Gemini · vyčerpaný limit účtu" => {
                    Err(AccountIssue::Limit(detail).into())
                }
                "copilot" if problem.message.starts_with(POLICY) => {
                    Err(AccountIssue::Access(detail).into())
                }
                _ => Err(detail.into()),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn account_errors_keep_their_kind_when_the_language_changes() {
        let id = "policy-fixture-i18n";
        for &language in crate::lang::LANGUAGES {
            language.scoped(|| {
                let error = run::<()>("copilot", id, true, || {
                    Err("Access denied by policy settings (Request ID: ACE:432)".into())
                })
                .unwrap_err();
                let Some(AccountIssue::Access(detail)) = error.downcast_ref::<AccountIssue>()
                else {
                    panic!("Wrong account status for {language:?}")
                };
                assert!(detail.contains("ACE:432") && detail.contains(tr(POLICY)));
                assert!(paused(id).unwrap().contains(tr(POLICY)));
                let error = run::<()>("gemini", "quota-fixture-i18n", true, || {
                    Err("Individual quota reached. Resets in 2h".into())
                })
                .unwrap_err();
                assert!(matches!(
                    error.downcast_ref::<AccountIssue>(),
                    Some(AccountIssue::Limit(_))
                ));
                assert!(
                    error
                        .to_string()
                        .contains(tr("Gemini · vyčerpaný limit účtu"))
                );
            });
        }
        clear(id);
        clear("quota-fixture-i18n");
    }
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
    fn new_session_clears_only_the_changed_service() {
        for (service, id) in [
            ("test-one", "test-a"),
            ("test-one", "test-b"),
            ("test-two", "test-c"),
        ] {
            let _ = run::<()>(service, id, false, || {
                Err(Problem {
                    message: "rate".into(),
                    seconds: 600,
                }
                .into())
            });
            assert!(paused(id).is_some());
        }
        account_changed("test-one");
        assert!(paused("test-a").is_none() && paused("test-b").is_none());
        assert!(paused("test-c").is_some());
        account_changed("test-two");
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
