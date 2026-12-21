//! UI strings only. Keep the original IDs in saved settings, routing and service payloads.
//! The templates are embedded so switching languages works without internet or a restart.
use std::{
    cell::Cell,
    collections::HashMap,
    fmt::Display,
    sync::{
        OnceLock,
        atomic::{AtomicU8, Ordering},
    },
};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Language {
    Czech,
    English,
    #[cfg(feature = "preview-languages")]
    German,
    #[cfg(feature = "preview-languages")]
    Spanish,
    #[cfg(feature = "preview-languages")]
    French,
}
use Language::*;
pub const LANGUAGES: &[Language] = &[
    English,
    Czech,
    #[cfg(feature = "preview-languages")]
    German,
    #[cfg(feature = "preview-languages")]
    Spanish,
    #[cfg(feature = "preview-languages")]
    French,
];
type Dictionary = HashMap<String, String>;
fn load(cell: &'static OnceLock<Dictionary>, data: &str) -> &'static Dictionary {
    cell.get_or_init(|| serde_json::from_str(data).expect("Invalid embedded translations"))
}
impl Language {
    pub fn from_code(code: &str) -> Option<Self> {
        LANGUAGES.iter().copied().find(|lang| lang.code() == code)
    }
    pub const fn code(self) -> &'static str {
        match self {
            Czech => "cs",
            English => "en",
            #[cfg(feature = "preview-languages")]
            German => "de",
            #[cfg(feature = "preview-languages")]
            Spanish => "es",
            #[cfg(feature = "preview-languages")]
            French => "fr",
        }
    }
    pub const fn name(self) -> &'static str {
        match self {
            Czech => "Čeština (CZ)",
            English => "English (EN)",
            #[cfg(feature = "preview-languages")]
            German => "Deutsch (DE)",
            #[cfg(feature = "preview-languages")]
            Spanish => "Español (ES)",
            #[cfg(feature = "preview-languages")]
            French => "Français (FR)",
        }
    }
    pub const fn speech(self) -> &'static str {
        match self {
            Czech => "cs-CZ",
            English => "en-US",
            #[cfg(feature = "preview-languages")]
            German => "de-DE",
            #[cfg(feature = "preview-languages")]
            Spanish => "es-ES",
            #[cfg(feature = "preview-languages")]
            French => "fr-FR",
        }
    }
    pub fn date_time(self) -> &'static str {
        match self.code() {
            "en" => "%b %-d, %H:%M",
            "de" => "%d.%m. %H:%M",
            "es" | "fr" => "%d/%m %H:%M",
            _ => "%d. %m. %H:%M",
        }
    }
    /// Whitespace separators leave a gap between the wheels of a live counter.
    pub fn thousands(self) -> char {
        match self.code() {
            "en" => ',',
            "de" => '.',
            _ => '\u{a0}',
        }
    }
    fn dictionary(self) -> &'static Dictionary {
        static EN: OnceLock<Dictionary> = OnceLock::new();
        match self {
            Czech => load(&EN, include_str!("lang/en.json")),
            English => load(&EN, include_str!("lang/en.json")),
            #[cfg(feature = "preview-languages")]
            German => {
                static DE: OnceLock<Dictionary> = OnceLock::new();
                load(&DE, include_str!("lang/de.json"))
            }
            #[cfg(feature = "preview-languages")]
            Spanish => {
                static ES: OnceLock<Dictionary> = OnceLock::new();
                load(&ES, include_str!("lang/es.json"))
            }
            #[cfg(feature = "preview-languages")]
            French => {
                static FR: OnceLock<Dictionary> = OnceLock::new();
                load(&FR, include_str!("lang/fr.json"))
            }
        }
    }
    pub fn translate(self, source: &str) -> &str {
        if self == Czech {
            return source;
        }
        self.dictionary()
            .get(source)
            .or_else(|| English.dictionary().get(source))
            .map_or(source, String::as_str)
    }
    // Render a whole frame in one language even if the selection changes mid-frame.
    pub fn scoped<T>(self, f: impl FnOnce() -> T) -> T {
        struct Restore(Option<Language>);
        impl Drop for Restore {
            fn drop(&mut self) {
                LOCAL.set(self.0)
            }
        }
        let _restore = Restore(LOCAL.replace(Some(self)));
        f()
    }
}
static CURRENT: AtomicU8 = AtomicU8::new(Czech as u8);
thread_local! {static LOCAL:Cell<Option<Language>>=const{Cell::new(None)};}
pub fn select(lang: Language) {
    CURRENT.store(lang as u8, Ordering::Relaxed);
}
pub fn current() -> Language {
    LOCAL.get().unwrap_or_else(|| {
        let id = CURRENT.load(Ordering::Relaxed);
        LANGUAGES
            .iter()
            .copied()
            .find(|lang| *lang as u8 == id)
            .unwrap_or(English)
    })
}
pub fn tr(source: &str) -> &str {
    current().translate(source)
}
/// Insert values once, without interpreting braces or translated words in user data.
pub fn trf(source: &str, values: &[&dyn Display]) -> String {
    use std::fmt::Write;
    let mut parts = tr(source).split("{}");
    let mut result = String::from(parts.next().unwrap_or_default());
    for (value, part) in values.iter().zip(parts) {
        write!(result, "{value}{part}").expect("write string");
    }
    result
}
pub fn decimal(value: &str) -> String {
    if current() == English {
        value.to_owned()
    } else {
        value.replace('.', ",")
    }
}
pub fn percent(value: &str) -> String {
    let space = if current() == English { "" } else { " " };
    format!("{}{space}%", decimal(value))
}
pub fn integer(value: u64) -> String {
    let digits = value.to_string();
    if digits.len() <= 3 {
        return digits;
    }
    let separator = current().thousands();
    let mut result = String::with_capacity(digits.len() + digits.len() / 3 * separator.len_utf8());
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            result.push(separator);
        }
        result.push(digit);
    }
    result
}

/// Hardware tags in the model inventory are shared with the CLI.
pub fn mac(label: &str) -> String {
    let Some(name) = label.strip_prefix("Mac ") else {
        return tr(label).into();
    };
    if let Some(chips) = name.strip_suffix(" · experimentálně") {
        trf("Mac {} · experimentálně", &[&tr(chips)])
    } else {
        format!("Mac {}", tr(name))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn formatted_numbers_and_dates_follow_the_live_selection() {
        let day = chrono::NaiveDate::from_ymd_opt(2026, 12, 9)
            .unwrap()
            .and_hms_opt(7, 5, 0)
            .unwrap();
        for &lang in LANGUAGES {
            lang.scoped(|| {
                let (grouped, date) = match lang.code() {
                    "en" => ("1,234,567", "Dec 9, 07:05"),
                    "de" => ("1.234.567", "09.12. 07:05"),
                    "fr" | "es" => ("1\u{a0}234\u{a0}567", "09/12 07:05"),
                    _ => ("1\u{a0}234\u{a0}567", "09. 12. 07:05"),
                };
                assert_eq!(integer(0), "0");
                assert_eq!(integer(999), "999");
                assert_eq!(integer(1_234_567), grouped);
                assert_eq!(day.format(lang.date_time()).to_string(), date);
                assert_eq!(
                    integer(u64::MAX).replace(lang.thousands(), ""),
                    u64::MAX.to_string()
                );
            });
        }
    }

    #[test]
    fn dictionaries_are_complete_and_interpolation_preserves_values() {
        let reference = English.dictionary();
        for &language in LANGUAGES {
            assert_eq!(Language::from_code(language.code()), Some(language));
            if language != Czech {
                let dict = language.dictionary();
                assert_eq!(dict.len(), reference.len(), "{language:?}");
                for (key, en) in reference {
                    let value = dict
                        .get(key)
                        .unwrap_or_else(|| panic!("{language:?} {key:?}"));
                    assert!(!value.trim().is_empty());
                    assert_eq!(
                        key.matches("{}").count(),
                        value.matches("{}").count(),
                        "{key} → {value}"
                    );
                    assert_eq!(
                        value.matches('\n').count(),
                        en.matches('\n').count(),
                        "{language:?} {value:?}"
                    );
                }
            }
            language.scoped(|| {
                assert_eq!(current(), language);
                assert!(trf("Zapnout {} v režimu {}?", &[&"A {} {1}", &"B"]).contains("A {} {1}"));
                assert_eq!(tr("unrecognized string"), "unrecognized string");
                assert!(crate::accounts::countdown(2 * 86400 + 60, 0).contains('2'));
                assert_eq!(
                    crate::accounts::percent(9.5),
                    if language == English { "9.5%" } else { "9,5 %" }
                );
            });
        }
    }
}
