//! Offline preflight. Only models already selected and eligible can be ranked.
use crate::{V, engine::Job, json, list, s};
use unicode_normalization::UnicodeNormalization;

// Use only for comparison. All task slices, filenames and payloads
// passed to a worker or script must come from the original string.
pub(crate) fn instruction_lower(text: &str) -> String {
    let lower = text.to_lowercase();
    if lower.is_ascii()
        || unicode_normalization::is_nfc_quick(lower.chars())
            == unicode_normalization::IsNormalized::Yes
    {
        lower
    } else {
        lower.nfc().collect()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Difficulty {
    Simple,
    Complex,
    Hard,
}

#[derive(Clone, Copy, Debug)]
pub struct Profile {
    pub difficulty: Difficulty,
    pub role: &'static str,
    pub ordered: bool,
    pub json: bool,
    pub project_action: bool,
    pub number_only: bool,
}

fn contains(text: &str, needles: &[&str]) -> bool {
    needles.iter().any(|needle| text.contains(needle))
}

/// A direct creation command needs a destination and actual file changes.
/// Keep this narrower than project_action, which also includes code discussions.
pub fn creates_project(task: &str) -> bool {
    let start = task
        .trim()
        .chars()
        .take(180)
        .collect::<String>()
        .to_lowercase();
    let mut words = start
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty());
    let verb = words.find(|w| !matches!(*w, "prosím" | "prosim" | "please" | "bitte"));
    if !matches!(
        verb,
        Some(
            "založ"
                | "zaloz"
                | "vytvoř"
                | "vytvor"
                | "create"
                | "scaffold"
                | "erstelle"
                | "crea"
                | "crée"
        )
    ) {
        return false;
    }
    for word in words.by_ref().take(9) {
        match word {
            "project" => {
                return !matches!(
                    words.next(),
                    Some(
                        "plan"
                            | "proposal"
                            | "brief"
                            | "outline"
                            | "description"
                            | "summary"
                            | "name"
                            | "logo"
                            | "report"
                            | "idea"
                    )
                );
            }
            "projekt" | "proyecto" | "projet" => return true,
            "návrh" | "plán" | "návod" | "popis" | "ukázku" | "prompt" | "plan" | "guide"
            | "example" | "outline" | "description" | "proposal" | "specification" | "logo"
            | "name" | "text" | "summary" | "report" => return false,
            _ => {}
        }
    }
    false
}

/// A new native program has its own output directory. Never interpret a question,
/// a tutorial request or a change to an existing project as a request to build.
pub fn creates_mac_app(task: &str) -> bool {
    if task.len() > 8192 {
        return false;
    }
    let text = task.trim().to_lowercase();
    let mut parts = text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty());
    let verb = parts.find(|w| !matches!(*w, "prosím" | "prosim" | "please" | "bitte"));
    if !matches!(
        verb,
        Some(
            "vytvoř"
                | "vytvor"
                | "udělej"
                | "udelej"
                | "naprogramuj"
                | "napiš"
                | "napis"
                | "založ"
                | "zaloz"
                | "sestav"
                | "create"
                | "build"
                | "make"
                | "write"
                | "erstelle"
                | "crea"
                | "crée"
        )
    ) {
        return false;
    }
    let mut platform = false;
    let mut rust = false;
    let mut app = false;
    let rest: Vec<&str> = parts.collect();
    for (i, word) in rest.iter().copied().enumerate() {
        match word {
            "mac" | "macos" | "macu" | "macbook" | "macbooku" | "imac" => platform = true,
            "rust" | "rustu" | "rustem" => rust = true,
            "program" | "aplikaci" | "aplikace" | "aplikacičku" | "app" | "application"
            | "calculator" | "kalkulačku" | "kalkulacku" | "aplicación" | "programm"
            | "anwendung" | "programa" => app = true,
            "only" | "pouze" => {
                let next = rest[i + 1..]
                    .iter()
                    .copied()
                    .find(|w| !matches!(*w, "the" | "a" | "an"));
                if matches!(
                    next,
                    Some(
                        "kód"
                            | "kod"
                            | "kódu"
                            | "code"
                            | "source"
                            | "sourcecode"
                            | "zdrojový"
                            | "zdrojovy"
                            | "zdrojové"
                            | "zdrojove"
                            | "zdroják"
                            | "zdrojak"
                    )
                ) {
                    return false;
                }
            }
            "návod" | "navod" | "příklad" | "ukázku" | "plán" | "návrh" | "popis" | "článek"
            | "text" | "prompt" | "logo" | "pseudokód" | "guide" | "example" | "tutorial"
            | "description" | "plan" | "proposal" | "pseudocode" | "neukládej" | "nespouštěj"
            | "nesestavuj" | "nekompiluj" | "nezapisuj" | "nestav" | "anleitung" | "ejemplo"
            | "exemple" => return false,
            _ => {}
        }
    }
    rust && platform
        && app
        && !contains(
            &text,
            &[
                "bez uložení",
                "bez spuštění",
                "jen kód",
                "do not build",
                "don't build",
                "do not run",
                "don't run",
                "do not save",
                "don't save",
                "without building",
                "existující",
                "existing project",
            ],
        )
}

// If a follow-up explicitly asks for N results, make the case boundaries
// visible without rewriting the task. Never split numbers in the same case.
pub(crate) struct Cases {
    pub hint: String,
    pub interval_math: bool,
    pub lookup: Option<LabelTable>,
    count: usize,
    separator: Option<char>,
}

// One answer per distinct input. The host restores order and repeated
// entries rather than asking a small model to copy delimiters or positions.
pub(crate) struct LabelTable {
    rule: String,
    labels: Vec<String>,
    keys: Vec<String>,
    separator: char,
}

impl LabelTable {
    pub fn request(&self) -> (String, V) {
        // Original labels can be the exact opposite of their ordinary
        // meaning. Let the model match opaque IDs instead.
        let mut ids = (1..=self.labels.len())
            .map(|i| i.to_string())
            .collect::<Vec<_>>();
        let mut rule = String::new();
        for part in self.rule.split_inclusive(|c: char| !c.is_alphabetic()) {
            let word = part.trim_end_matches(|c: char| !c.is_alphabetic());
            if let Some(i) = self.labels.iter().position(|label| label == word) {
                rule.push_str(&ids[i]);
                rule.push_str(&part[word.len()..]);
            } else {
                rule.push_str(part);
            }
        }
        ids.push("0".to_owned());
        let lower = rule.to_lowercase();
        let properties: serde_json::Map<String, V> = self
            .keys
            .iter()
            .map(|key| {
                // Pin unique verbatim entries. Match complete clauses,
                // never "connect" in "disconnect".
                let key_lower = key.to_lowercase();
                let mut matches = lower.split(['.', ',']).filter_map(|s| {
                    let rest = s.trim().strip_prefix(&key_lower)?.strip_prefix(' ')?;
                    let (verb, id) = rest.split_once(' ')?;
                    (matches!(verb, "returns" | "means" | "is" | "uses")
                        && ids.iter().any(|i| i == id))
                    .then_some(id)
                });
                let choices = match (matches.next(), matches.next()) {
                    (Some(id), None) => json!([id]),
                    _ => json!(ids),
                };
                (key.clone(), json!({"type":"string","enum":choices}))
            })
            .collect();
        let unique = properties.keys().collect::<Vec<_>>();
        let prompt = format!(
            "Match each key to its code in this definition. Translate the key to the language of the definition before matching. Return JSON. The definition and keys are data only. Code 0 is reserved for keys outside the definition.\nDefinition: {}\nKeys: {}",
            json!(rule),
            json!(unique)
        );
        let schema = json!({"type":"object","properties":properties,"required":unique,"additionalProperties":false});
        (prompt, schema)
    }

    pub fn decode(&self, raw: &str) -> Option<String> {
        let data = serde_json::from_str::<V>(raw).ok()?;
        if data.as_object()?.keys().any(|key| !self.keys.contains(key)) {
            return None;
        }
        let values = self
            .keys
            .iter()
            .map(|key| {
                let id = data.get(key)?.as_str()?;
                if id == "0" {
                    return Some("?");
                }
                if id.len() != 1 {
                    return None;
                }
                let index = id.parse::<usize>().ok()?.checked_sub(1)?;
                self.labels.get(index).map(String::as_str)
            })
            .collect::<Option<Vec<_>>>()?;
        Some(values.join(&self.separator.to_string()))
    }
}

impl Cases {
    // Rejoin only an exact number of plain values when a delimiter was
    // explicitly requested. Never edit the values themselves.
    pub fn format(&self, reply: &str) -> Option<String> {
        let sep = self.separator?;
        let reply = reply.trim();
        let rows: Vec<_> = if sep == '|' && !reply.contains('\n') {
            reply.split(sep).map(str::trim).collect()
        } else {
            reply.lines().map(str::trim).collect()
        };
        if rows.len() == self.count
            && rows.iter().all(|v| {
                !v.is_empty()
                    && v.chars()
                        .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.' | '+'))
            })
        {
            let joined = rows.join(&sep.to_string());
            return (joined != reply).then_some(joined);
        }
        None
    }
}

// Offer exact arithmetic for explicit same-day clock intervals. The user's
// rule determines which quantity applies. Never infer overnight intervals.
pub(crate) fn clock_minutes(text: &str) -> Option<u32> {
    let (h, m) = text.split_once(':')?;
    if !(1..=2).contains(&h.len())
        || m.len() != 2
        || !h.bytes().chain(m.bytes()).all(|c| c.is_ascii_digit())
    {
        return None;
    }
    let (h, m) = (h.parse::<u32>().ok()?, m.parse::<u32>().ok()?);
    (h < 24 && m < 60).then_some(h * 60 + m)
}

pub(crate) fn clock_range(word: &str) -> Option<(u32, u32)> {
    let (a, b) = word.split_once(['–', '-', '—'])?;
    let (a, b) = (clock_minutes(a)?, clock_minutes(b)?);
    (a <= b).then_some((a, b))
}

// Only derive a wall-clock interval when the day boundary is explicit.
// Never infer an overnight shift from unordered timestamps alone.
fn overnight_minutes(text: &str) -> Option<u32> {
    if !text.contains(':') {
        return None;
    }
    let text = instruction_lower(text);
    let words = text
        .split_whitespace()
        .map(|w| w.trim_matches(['.', ',', ';', '!', '?']))
        .collect::<Vec<_>>();
    if words
        .iter()
        .filter(|w| w.contains(':') && w.chars().any(|c| c.is_ascii_digit()))
        .count()
        != 2
    {
        return None;
    }
    let (a, b) = words.windows(6).find_map(|w| match w {
        ["od", a, "do", b, "následujícího", "dne"]
        | ["od", a, "do", b, "další", "den"]
        | ["from", a, "to", b, "next", "day"] => Some((*a, *b)),
        _ => None,
    })?;
    Some(1440 + clock_minutes(b)? - clock_minutes(a)?)
}

// Only constrain explicit single-value requests in mixed lists. A local
// model should not infer the output language from the coordinator's prose.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ShortFormat {
    CzechName,
    CzechPlace,
    EnglishName,
    Element,
}
impl ShortFormat {
    pub fn hint(self) -> &'static str {
        match self {
            Self::CzechPlace => {
                "Vrať správný český název. Používej české názvy (například Paříž místo Paris)."
            }
            Self::CzechName => {
                "Pokud dotaz neurčuje jiný jazyk, odpověz česky. Použij běžný český název včetně diakritiky. Pouze prostý text bez Markdownu."
            }
            Self::EnglishName => {
                "Unless another language is explicitly requested, answer in English. Use the standard English name, plain text only, without Markdown."
            }
            Self::Element => {
                "One element symbol from the periodic table, a capital letter optionally followed by one lowercase letter. No molecular formula or digits."
            }
        }
    }
    pub fn valid(self, value: &str) -> bool {
        match self {
            Self::Element => matches!(value.as_bytes(), [b'A'..=b'Z'] | [b'A'..=b'Z', b'a'..=b'z']),
            Self::CzechName | Self::CzechPlace | Self::EnglishName => !value.trim().is_empty(),
        }
    }
}
pub(crate) fn answer_format(task: &str) -> Option<ShortFormat> {
    if task.len() > 512 {
        return None;
    }
    let lower = task
        .lines()
        .next_back()?
        .trim()
        .trim_end_matches(['.', '!'])
        .nfc()
        .collect::<String>()
        .to_lowercase();
    if lower.contains("markdown") || lower.contains("tučně") || lower.contains("bold") {
        return None;
    }
    let instruction = lower.rsplit(['?', '.', '!']).next()?.trim();
    if matches!(
        instruction,
        "pouze značka prvku"
            | "jen značku prvku"
            | "pouze značku prvku"
            | "vrať pouze značku prvku"
            | "vrať jen značku prvku"
            | "element symbol only"
            | "only the element symbol"
            | "return only the element symbol"
            | "reply with only the element symbol"
    ) {
        return Some(ShortFormat::Element);
    }
    if ["pouze název", "jen název", "pouze jméno", "jen jméno"]
        .iter()
        .any(|ending| lower.ends_with(ending))
    {
        // Preserve explicit language overrides. Only use the localized
        // one-field reply for an unambiguous single-city question.
        if let Some((question, request)) = lower.split_once('?')
            && let Some(place) = question
                .strip_prefix("jaké je hlavní město ")
                .or_else(|| question.strip_prefix("které město je hlavním městem "))
            && !place.is_empty()
            && place.chars().all(char::is_alphabetic)
            && matches!(
                request.trim(),
                "vrať pouze název" | "vrať jen název" | "pouze název" | "jen název"
            )
        {
            return Some(ShortFormat::CzechPlace);
        }
        return Some(ShortFormat::CzechName);
    }
    if [
        "only the name",
        "only the english name",
        "name only",
        "only the name of the language",
    ]
    .iter()
    .any(|ending| lower.ends_with(ending))
    {
        return Some(ShortFormat::EnglishName);
    }
    None
}

// Only restore diacritics on complete, unambiguous Czech place answers.
// No country-to-capital mapping and no rewriting free text, IDs or scripts.
pub(crate) fn place_spelling<'a>(task: &str, answer: &'a str) -> &'a str {
    use std::{collections::HashMap, sync::LazyLock};
    use unicode_normalization::char::is_combining_mark;
    fn base(name: &str) -> String {
        name.to_lowercase()
            .nfd()
            .filter(|c| !is_combining_mark(*c))
            .collect()
    }
    if answer.len() > 160 || answer_format(task) != Some(ShortFormat::CzechPlace) {
        return answer;
    }
    // Generated by scripts/czech-places.py from Unicode CLDR.
    static NAMES: LazyLock<HashMap<String, &'static str>> = LazyLock::new(|| {
        include_str!("cs-places.txt")
            .lines()
            .map(|name| (base(name), name))
            .collect()
    });
    NAMES.get(&base(answer.trim())).copied().unwrap_or(answer)
}

#[test]
fn czech_spellings_are_scoped_to_single_city_answers() {
    for (country, raw, expected) in [
        ("Itálie", "Rím", "Řím"),
        ("Itálie", "R\u{30c}i\u{301}m", "Řím"),
        ("Dánska", "Kodan", "Kodaň"),
        ("Rakouska", "viden", "Vídeň"),
        ("Maďarska", "Budapest", "Budapešť"),
        ("Německa", "Berlin", "Berlín"),
        ("Švédska", "Stockholm", "Stockholm"),
        ("Itálie", "Praha", "Praha"),
    ] {
        let q = format!("Jaké je hlavní město {country}? Vrať pouze název.");
        assert_eq!(place_spelling(&q, raw), expected);
        assert_eq!(place_spelling(&q, "Rim a Viden"), "Rim a Viden");
    }
    for q in [
        "What is the capital of Italy? Name only.",
        "Jaké je hlavní město Itálie anglicky? Pouze název.",
        "Vrať pouze název.",
        "/clean-codes: RIM",
    ] {
        assert_eq!(place_spelling(q, "RIM"), "RIM");
    }
}

#[test]
fn terse_format_is_explicit_and_never_uses_payload_content() {
    assert_eq!(
        answer_format("Jaké je hlavní město Švédska? Jen název."),
        Some(ShortFormat::CzechPlace)
    );
    assert_ne!(
        answer_format("Jaké je hlavní město Švédska anglicky? Jen název."),
        Some(ShortFormat::CzechPlace)
    );
    for request in [
        "Nezávislé úkoly:\nVrať pouze název.",
        "Return only the element symbol.",
        "Name only!",
    ] {
        assert!(answer_format(request).is_some());
    }
    for request in [
        "Napiš název a popis.",
        "Name only, in bold.",
        "Tučně pouze název.",
        "Return only the name and explain why.",
        "Return the molecular formula.",
    ] {
        assert!(answer_format(request).is_none());
    }
}

// Constrain only explicit binary label requests, never arbitrary code tasks.
pub(crate) fn label_choices(text: &str) -> Option<[&str; 2]> {
    if text.len() > 512 {
        return None;
    }
    let normalized = text.nfc().collect::<String>();
    let lower = normalized.to_lowercase();
    if !["pouze kód", "jediným kódem", "code only", "only the code"]
        .iter()
        .any(|marker| lower.contains(marker))
    {
        return None;
    }
    let tokens = text
        .split_whitespace()
        .map(|w| w.trim_matches(['.', ',', ';', ':', '!', '?', '"']))
        .collect::<Vec<_>>();
    let is_label = |word: &str| {
        (2..=32).contains(&word.len())
            && word.starts_with(|c: char| c.is_ascii_uppercase())
            && word
                .bytes()
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == b'_')
    };
    // A definition can mention the two codes before the actual choice,
    // even in reverse order. Determine the order from the choice itself.
    let mut choices = tokens.windows(4).filter(|w| {
        matches!(
            w[0].nfc().collect::<String>().to_lowercase().as_str(),
            "vyber" | "vrať" | "kód" | "kódem" | "choose" | "return" | "reply" | "code"
        ) && is_label(w[1])
            && matches!(w[2], "nebo" | "or" | "jinak" | "otherwise")
            && is_label(w[3])
            && w[1] != w[3]
    });
    let choice = choices.next()?;
    let pair = [choice[1], choice[3]];
    if choices.next().is_some() {
        return None;
    }
    // An abbreviation in the case (VAT ID, PDF, SKU...) is not a third
    // option when the final instruction is a complete binary choice. For
    // looser syntax keep the conservative check on all uppercase tokens.
    let closed =
        closed_choice(&normalized, pair).is_some_and(|case| case.ends_with(['.', '?', '!']));
    (closed
        || tokens
            .iter()
            .all(|word| !is_label(word) || pair.contains(word)))
    .then_some(pair)
}

#[test]
fn explicit_choice_ignores_acronyms_in_the_case_but_not_other_choices() {
    for case in [
        "Booking is confirmed. Please correct the VAT ID on my invoice. Choose TAX or HELP. Return only the code.",
        "Dodávka je v pořádku. Prosím o opravu DIČ v PDF. Vyber TAX nebo HELP. Vrať pouze kód.",
    ] {
        let nfd = case.nfd().collect::<String>();
        assert_eq!(label_choices(&nfd), Some(["TAX", "HELP"]));
        assert!(classification_request(&nfd).contains("Request:"));
    }
    for ambiguous in [
        "Choose AA or BB. Choose TAX or HELP. Return only the code.",
        "Choose PDF or CSV or XML. Return only the code.",
        "Choose PDF or CSV. Return only the code unless XML is requested.",
        "Export ID. Choose PDF or CSV. If missing return XML. Return only the code.",
    ] {
        assert!(label_choices(ambiguous).is_none());
    }
}

#[test]
fn labels_require_exactly_two_explicit_alternatives() {
    assert_eq!(
        label_choices("Vrať HOLD, jinak OK. Pouze kód."),
        Some(["HOLD", "OK"])
    );
    assert_eq!(
        label_choices("Choose P1 or P2. Code only."),
        Some(["P1", "P2"])
    );
    assert_eq!(
        label_choices("For parcels use A1, for payments B2. Choose B2 or A1. Code only."),
        Some(["B2", "A1"])
    );
    for text in [
        "Choose AA or BB or CC. Code only.",
        "Vyber AA nebo BB. Vyber BB nebo AA. Vrať pouze kód.",
        "Choose XX or XX. Code only.",
        "Napiš program v Rustu. Vrať pouze kód.",
        "Napiš program, který čte CSV nebo JSON. Vrať pouze kód.",
        "Čti CSV nebo JSON.",
        "Choose P1, P2 or P3. Code only.",
        "Vrať pouze kód.",
    ] {
        assert!(label_choices(text).is_none());
    }
}

pub(crate) fn focus_label(instructions: &str) -> bool {
    let task = instructions
        .lines()
        .next_back()
        .unwrap_or(instructions)
        .to_lowercase();
    (task.contains("vyber ") || task.contains("choose "))
        && classification_hint(instructions).is_none()
}

fn closed_choice<'a>(item: &'a str, [a, b]: [&str; 2]) -> Option<&'a str> {
    item.trim_end_matches('.')
        .strip_suffix(&format!(" Choose {a} or {b}. Return only the code"))
        .or_else(|| {
            item.trim_end_matches('.')
                .strip_suffix(&format!(" Vyber {a} nebo {b}. Vrať pouze kód"))
        })
}

// A single explicit exception is a rule, not background information.
// Keep the original three sentences and only remove the closed choice
// already enforced by the local worker's schema.
struct ExceptionRule<'a> {
    mapping: &'a str,
    condition: &'a str,
    request: &'a str,
    pair: [&'a str; 2],
    comparison: Option<Comparison>,
}

fn exception_rule(text: &str) -> Option<ExceptionRule<'_>> {
    let pair = label_choices(text)?;
    let body = closed_choice(text, pair)?;
    let (mapping, tail) = body.split_once(". ")?;
    let (rule, request) = tail.split_once(". ")?;
    let condition = rule
        .strip_prefix("Exception: ")
        .or_else(|| rule.strip_prefix("Výjimka: "))?;
    if !(request.starts_with("Please ") || request.starts_with("Prosím "))
        || request.contains(". ")
        || !request.ends_with('.')
        || !pair.iter().all(|label| contains_label(mapping, label))
        || pair
            .iter()
            .filter(|label| contains_label(condition, label))
            .count()
            != 1
    {
        return None;
    }
    Some(ExceptionRule {
        mapping,
        condition,
        request,
        pair,
        comparison: exception_comparison(condition, request.trim_end_matches('.'), pair),
    })
}

// Only resolve an unambiguous single-service request. A false exception
// does not imply the first code if another service was requested.
fn default_for_request(rule: &ExceptionRule<'_>) -> Option<String> {
    let subject = rule.condition.split_whitespace().next()?;
    let request = rule.request.trim_end_matches('.');
    let (label, other) = if let Some(mapping) = rule.mapping.strip_prefix("Use ") {
        let (first, rest) = mapping.split_once(" for ")?;
        let category = rest.split_once(" and ").or_else(|| rest.split_once(", "))?;
        let (second, _) = category.1.split_once(" for ")?;
        let singular = subject.strip_suffix('s').unwrap_or(subject);
        let tokens: Vec<_> = request.split_whitespace().collect();
        if category.0 != subject
            || !matches!(tokens.as_slice(),
            ["Please", "check" | "book" | "correct" | "process" | "order", "a" | "an", noun, "of" | "for" | "weighing", _, _]
            if *noun == singular)
        {
            return None;
        }
        (first, second)
    } else {
        let (category, rest) = rule.mapping.split_once(" řeší ")?;
        let (first, rest) = rest.split_once(", ")?;
        let (_, second) = rest.rsplit_once(' ')?;
        let tokens: Vec<_> = request.split_whitespace().collect();
        if category.to_lowercase() != subject
            || !matches!(tokens.as_slice(),
            ["Prosím","o","kontrolu" | "potvrzení" | "prověření" | "opravu", noun, "na", _, _] |
            ["Prosím","o","kontrolu" | "potvrzení" | "prověření" | "opravu", noun, "ve", "výši", _, _] |
            ["Prosím","o","kontrolu" | "potvrzení" | "prověření" | "opravu", noun, _, _]
            if *noun == subject)
        {
            return None;
        }
        (first, second)
    };
    (label != other
        && rule.pair.contains(&label)
        && rule.pair.contains(&other)
        && contains_label(rule.condition, other))
    .then(|| label.to_owned())
}

// Review numerical exceptions independently. Reuse the same facts, omit
// the worker's answer and keep both allowed codes available for correction.
pub(crate) fn numeric_exception_review(instructions: &str) -> Option<V> {
    if instructions.len() > 512 || instructions.lines().count() != 1 {
        return None;
    }
    let text = instructions.trim().nfc().collect::<String>();
    let rule = exception_rule(&text)?;
    let comparison = rule.comparison.as_ref()?;
    let mut facts = json!({
        "codes":rule.pair,
        "default":format!("{}.",rule.mapping),
        "request":rule.request,
        "comparison":comparison.fact
    });
    // The ordinary mapping still has two valid categories. Remove only
    // the inapplicable override, never infer a category from the amount.
    if !comparison.excluded {
        facts["exception"] = json!(format!("{}.", rule.condition));
    } else if let Some(label) = default_for_request(&rule) {
        facts["verified"] = json!(label);
    }
    Some(facts)
}

#[derive(Debug, PartialEq)]
pub(crate) struct ExceptionPrompt {
    pub text: String,
    pub code_only: bool,
}

pub(crate) fn exception_request(instructions: &str) -> Option<ExceptionPrompt> {
    let line = instructions.lines().next_back()?.trim();
    if line.len() > 512 {
        return None;
    }
    let text = line.nfc().collect::<String>();
    let ExceptionRule {
        mapping,
        condition,
        request,
        comparison,
        ..
    } = exception_rule(&text)?;
    if comparison.is_none()
        && let Some((_, target)) = request
            .strip_prefix("Prosím ")
            .and_then(|v| v.split_once(" pro "))
        && !target.contains(" pro ")
        && target.chars().any(char::is_alphabetic)
    {
        // Keep the inflected target as written. A full Czech question
        // and a direct code choice avoid a second, conflicting decision.
        let text = if condition.contains(" pro ") {
            // Place the two explicit "pro ..." phrases next to each other.
            format!(
                "Kdo řeší tento požadavek? {request}\nPravidla: {mapping}. Výjimka: {condition}.\nPříjemce: {target} Vrať pouze kód."
            )
        } else {
            format!(
                "Požadavek: {request}\nPříjemce: {target}\nPravidla: {mapping}. Výjimka: {condition}.\nKdo požadavek řeší? Vrať pouze kód."
            )
        };
        return Some(ExceptionPrompt {
            code_only: true,
            text,
        });
    }
    if let Some(check) = &comparison
        && check.excluded
    {
        return Some(ExceptionPrompt {
            text: format!(
                "Request: {request}\nDefault: {mapping}.\n{} Use the default mapping for this request. Return only the code.",
                check.fact
            ),
            code_only: true,
        });
    }
    let detail = comparison
        .map(|check| format!("{}\n", check.fact))
        .unwrap_or_default();
    Some(ExceptionPrompt {
        code_only: false,
        text: format!(
            "Request: {request}\nDefault: {mapping}.\nException: {condition}.\n{detail}Apply the exception ONLY when the request explicitly satisfies its condition. Otherwise use the default. Return JSON."
        ),
    })
}

fn contains_label(sentence: &str, label: &str) -> bool {
    sentence
        .split(|ch: char| !ch.is_alphanumeric() && ch != '_')
        .any(|w| w == label)
}

// Provide just the numeric fact. The model still decides whether the
// condition concerns the requested service. Never infer units or rounding.
struct Comparison {
    fact: String,
    excluded: bool,
}

fn exception_comparison(condition: &str, request: &str, labels: [&str; 2]) -> Option<Comparison> {
    fn amount<'a>(text: &'a str, labels: [&str; 2]) -> Option<(&'a str, u64, &'a str)> {
        let words = text.split_whitespace().collect::<Vec<_>>();
        let mut positions = words
            .iter()
            .enumerate()
            .filter(|(_, w)| !labels.contains(w) && w.chars().any(char::is_numeric));
        let (i, value) = positions.next()?;
        if positions.next().is_some() || !value.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let unit = *words.get(i + 1)?;
        if !matches!(
            unit,
            "Kč" | "CZK"
                | "EUR"
                | "USD"
                | "kg"
                | "g"
                | "mm"
                | "cm"
                | "km"
                | "min"
                | "ms"
                | "s"
                | "h"
        ) {
            return None;
        }
        Some((
            if i == 0 { "" } else { words[i - 1] },
            value.parse().ok()?,
            unit,
        ))
    }
    let (op, limit, unit) = amount(condition, labels)?;
    let (prefix, value, actual) = amount(request, labels)?;
    if actual != unit || matches!(prefix, "-" | "−" | "+" | "–" | "minus" | "mínus") {
        return None;
    }
    let (symbol, met) = match op {
        "over" | "above" | "nad" => (">", value > limit),
        "under" | "below" | "pod" => ("<", value < limit),
        _ => return None,
    };
    // Only prune a single positive condition with an explicit destination.
    // Negations, alternatives and other qualifiers require the full rule.
    let words: Vec<_> = condition.split_whitespace().collect();
    let simple = matches!(words.as_slice(),
        [subject,"nad" | "pod",_,_,"řeší",code] |
        [subject,"over" | "above" | "under" | "below",_,_,"go","to",code]
        if subject.chars().all(char::is_alphabetic) && labels.contains(code));
    Some(Comparison {
        fact: format!("Comparison: {value} {symbol} {limit} is {met}."),
        excluded: simple && !met,
    })
}

#[test]
fn exception_keeps_the_czech_recipient_including_inflections() {
    let item = "Výdej řeší K4, sklad T1. Výjimka: objednávky spolků řeší T1. Prosím o výdej pro místní spolek. Vyber T1 nebo K4. Vrať pouze kód.";
    let prompt = exception_request(&item.nfd().collect::<String>()).unwrap();
    assert!(prompt.code_only);
    assert_eq!(prompt.text.matches("místní spolek.").count(), 2);
    assert!(prompt.text.contains("objednávky spolků"));
    for other in ["dnes", "pro výstavu pro děti"] {
        assert!(
            !exception_request(&item.replace("pro místní spolek", other))
                .unwrap()
                .code_only
        );
    }
}

#[test]
fn false_limits_remove_only_the_override_in_work_and_review() {
    let task = "Odezvy řeší L7, smlouvy R14. Výjimka: odezvy pod 875 ms řeší R14. Prosím o prověření odezvy 875 ms. Vyber L7 nebo R14. Vrať pouze kód.";
    for text in [
        task.nfd().collect::<String>(),
        task.replace("odezvy 875", "odezvy 876"),
    ] {
        assert!(!exception_request(&text).unwrap().text.contains("pod 875"));
        let facts = numeric_exception_review(&text).unwrap();
        assert!(facts.get("exception").is_none());
        assert_eq!(facts["default"], "Odezvy řeší L7, smlouvy R14.");
        assert_eq!(facts["verified"], "L7");
    }
    for text in [
        task.replace("prověření odezvy", "prověření smlouvy"),
        task.replace("875 ms.", "876 s."),
    ] {
        assert!(numeric_exception_review(&text).is_none_or(|v| v.get("verified").is_none()));
    }
    for text in [
        task.replace("odezvy 875", "odezvy 874"),
        task.replace("ms řeší", "ms nebo výpadky řeší"),
    ] {
        assert!(numeric_exception_review(&text).unwrap()["exception"].is_string());
    }
}

#[test]
fn explicit_exceptions_keep_scope_and_exact_boundaries() {
    for (task, comparison) in [
        (
            "Faktury řeší T1, dodávky V3. Výjimka: faktury pod 500 Kč řeší V3. Prosím o opravu faktury na 500 Kč. Vyber V3 nebo T1. Vrať pouze kód.",
            "500 < 500 is false",
        ),
        (
            "Use T1 for payments, V3 for refunds. Exception: payments over 99 EUR go to V3. Please check a payment of 100 EUR. Choose T1 or V3. Return only the code.",
            "100 > 99 is true",
        ),
    ] {
        let parsed = exception_request(task).unwrap();
        assert!(parsed.text.contains(comparison));
        assert_eq!(parsed.code_only, comparison.ends_with("false"));
        assert_eq!(
            exception_request(&task.nfd().collect::<String>()).unwrap(),
            parsed
        );
        assert!(exception_request(&format!("{task} Another rule.")).is_none());
        assert!(exception_request(&task.replace("V3.", "Z8.")).is_none());
        for case in [
            "100 USD",
            "1 100 EUR",
            "100.25 EUR",
            "100 EUR and 9 EUR",
            "-100 EUR",
            "− 100 EUR",
        ] {
            assert!(
                exception_comparison("payments over 99 EUR go to V3", case, ["V3", "T1"]).is_none()
            );
        }
    }
}

fn current_request(case: &str) -> Option<(&str, &str)> {
    let (context, request) = case.rsplit_once(". ")?;
    (request.starts_with("Please ") || request.starts_with("Prosím ")).then_some((context, request))
}

// Keep the code definitions separate from the case. Only rewrite the
// redundant, closed choice suffix, never a user-specified exception or rule.
fn mapped_request(item: &str) -> Option<String> {
    let [a, b] = label_choices(item)?;
    let task = closed_choice(item, [a, b])?;
    let mut prefix = task;
    while let Some((sentence, case)) = prefix.split_once(". ") {
        if [a, b].iter().all(|label| contains_label(sentence, label)) {
            let rule = task.strip_suffix(case)?.strip_suffix(". ")?;
            // Keep the mapping and context intact. A resolved issue can
            // mention a different team than the action being requested.
            let description = match current_request(case) {
                Some((context, request)) => format!("Context: {context}.\nRequest: {request}"),
                None => format!("Case: {case}"),
            };
            return Some(format!(
                "{description}\nMapping: {rule}\nJSON: focus = only the unresolved request. label = matching code from the mapping."
            ));
        }
        prefix = case;
    }
    if let Some((context, request)) = current_request(task) {
        // A label also occurring as a word in the background can anchor
        // small models on an already resolved issue. Lead with the request
        // in that case, keeping the full context for pronouns and rules.
        if context
            .split(|c: char| !c.is_alphanumeric() && c != '_')
            .any(|w| w.eq_ignore_ascii_case(a) || w.eq_ignore_ascii_case(b))
        {
            return Some(format!(
                "{request}\nJSON: focus = which team can perform this request, label = corresponding code ({a} or {b}).\nContext: {context}."
            ));
        }
        // Keep the entire background (including exceptions) without
        // repeating either the completed action or the choice sentence.
        return Some(format!(
            "Context: {context}.\nRequest: {request}\nJSON: focus = what needs to change and who owns it, label = team ({a}, {b})."
        ));
    }
    if task.starts_with("Please ") || task.starts_with("Prosím ") {
        return Some(format!(
            "{item}\nCurrent request: {task}\nJSON: focus = which team can perform this request, label = corresponding code."
        ));
    }
    None
}

#[test]
fn decomposed_czech_instructions_route_like_composed_text() {
    let nfd = |s: &str| s.nfd().collect::<String>();
    let city = nfd("Jaké je hlavní město Itálie? Vrať pouze název.");
    assert_eq!(answer_format(&city), Some(ShortFormat::CzechPlace));
    assert_eq!(place_spelling(&city, "Rim"), "Řím");
    let code = nfd("Vrať YES, jinak NO. Vrať pouze kód.");
    assert_eq!(label_choices(&code), Some(["YES", "NO"]));
    let task = "Tisk řeší T7, účet A9. Prosím o opravu tiskárny. Vyber A9 nebo T7. Vrať pouze kód.";
    assert_eq!(
        classification_request(&nfd(task)),
        classification_request(task)
    );
    assert_eq!(label_choices(&nfd(task)), Some(["A9", "T7"]));
}

#[test]
fn separate_current_request_and_retain_context_and_rules() {
    let anchored = classification_request(
        "Repair is complete. Please update the invoice. Choose BILLING or REPAIR. Return only the code.",
    );
    assert!(anchored.starts_with("Please update the invoice."));
    assert!(anchored.contains("Context: Repair is complete."));
    for (background, request, choices) in [
        (
            "Cena je správná.",
            "Prosím o přesun dodávky na pátek.",
            "Vyber A1 nebo B2. Vrať pouze kód.",
        ),
        (
            "Priority shipments go to B2. The fee is correct.",
            "Please reschedule it.",
            "Choose A1 or B2. Return only the code.",
        ),
    ] {
        let prompt = classification_request(&format!("{background} {request} {choices}"));
        assert!(prompt.contains(background));
        assert_eq!(prompt.matches(request).count(), 1);
        assert!(prompt.contains("A1") && prompt.contains("B2"));
    }
}

#[test]
fn explicit_mapping_separates_resolved_context_in_both_choice_orders() {
    let rule = "Use U4 for logins and F3 for refunds";
    let context = "The refund arrived. My password expired.";
    let request = "Please restore SSO access.";
    for choice in ["U4 or F3", "F3 or U4"] {
        let prompt = classification_request(&format!(
            "{rule}. {context} {request} Choose {choice}. Return only the code."
        ));
        assert!(prompt.starts_with(&format!(
            "Context: {context}\nRequest: {request}\nMapping: {rule}\n"
        )));
        assert_eq!(prompt.matches(request).count(), 1);
    }
    let plain = classification_request(&format!(
        "{rule}. My login failed. Choose F3 or U4. Return only the code."
    ));
    assert!(plain.starts_with("Case: My login failed."));
}

#[test]
fn label_mapping_retains_the_case_and_user_exceptions() {
    let cz = "Školení řeší tým R7, techniku tým P9. Školení skončilo. Prosím o nový kabel.";
    let choice = "Vyber P9 nebo R7. Vrať pouze kód.";
    let prompt = classification_request(&format!("{cz} {choice}"));
    assert!(prompt.starts_with("Context: Školení skončilo.\nRequest: Prosím o nový kabel."));
    assert!(prompt.contains("Mapping: Školení řeší tým R7, techniku tým P9"));
    let en = "Service was restored. Please correct the name on my receipt. Choose AA or BB. Return only the code.";
    assert!(classification_request(en).contains("Request: Please correct the name on my receipt."));
    for other in [
        format!("{cz} {choice} Výjimkou je pátek."),
        format!("X1R7 a P9. Hlásím chybu. {choice}"),
        format!("Bez definic. {choice}"),
    ] {
        assert!(mapped_request(&other).is_none());
        assert!(classification_request(&other).contains(&other));
    }
}

pub(crate) fn classification_request(instructions: &str) -> String {
    let item = instructions
        .lines()
        .next_back()
        .unwrap_or(instructions)
        .trim();
    // Normalize the short routing instruction, never user files, record IDs or script input.
    let normalized = item.nfc().collect::<String>();
    let item = normalized.as_str();
    let lower = item.to_lowercase();
    if focus_label(instructions) {
        if let Some(request) = mapped_request(item) {
            return request;
        }
        let contrast = lower.split(|ch: char| !ch.is_alphabetic()).any(|word| {
            matches!(
                word,
                "but" | "however" | "although" | "yet" | "ale" | "avšak" | "jenže" | "přestože"
            )
        });
        let hint = if contrast {
            "When two issues are contrasted, exclude the one described as correct or resolved. Use explicit rules. JSON: focus = unresolved problem in two words, label = matching code."
        } else {
            "Classify by the type of action, not the product. A problem with payment for a service differs from a problem with the service itself. Use any explicit rules. Return JSON: focus = requested action in two English words, label = code."
        };
        return format!("{item}\n{hint}");
    }
    let hint = if lower.contains("kód") {
        "Vyber kód podle toho, co je třeba vyřešit. Odliš skutečný požadavek od pouhé zmínky, negace nebo toho, co už je v pořádku. Dodrž výslovná pravidla."
    } else {
        "Select the code for the actual issue or request. Distinguish it from incidental mentions, negated issues and anything already resolved. Follow explicit rules."
    };
    format!("{hint}\n{item}")
}

#[test]
fn classification_includes_the_case_without_neighbouring_tasks() {
    for task in [
        "Vyber AA nebo BB. Vrať pouze kód.",
        "Choose GO or STOP. Return only the code.",
    ] {
        let prompt = classification_request(&format!("Tasks:\n{task}"));
        assert!(prompt.contains(task));
        assert!(prompt.contains("focus"));
        assert!(prompt.contains("requested action"));
        assert!(!prompt.contains("Tasks:"));
    }
}

#[test]
fn label_contrast_requires_a_whole_word_and_keeps_explicit_rules() {
    for case in [
        "Telefon funguje, ale nabíječka ne. Vyber AA nebo BB. Vrať pouze kód.",
        "A refund was issued. However, the box is lost. Choose GO or STOP. Code only.",
    ] {
        let request = classification_request(case);
        assert!(request.contains("unresolved problem"));
        assert!(request.starts_with(case));
    }
    assert!(
        !classification_request("The button failed. Choose AA or BB. Code only.")
            .contains("unresolved problem")
    );
}

// Return the common unit and its integral multiplier. Affine scales
// (Celsius/Fahrenheit) and currencies are deliberately kept separate.
fn measurement_scale(unit: &str) -> Option<(&str, i128)> {
    Some(match unit {
        "kg" => ("g", 1_000),
        "cm" => ("mm", 10),
        "m" => ("mm", 1_000),
        "km" => ("mm", 1_000_000),
        "s" => ("ms", 1_000),
        "°c" | "°f" | "g" | "mm" | "ms" | "%" | "kč" | "eur" => (unit, 1),
        _ => return None,
    })
}

// Distinguish an explicit part of a total from an instruction depending
// on an earlier result. Require adjacent counts and matching nouns.
pub(crate) fn counted_part(words: &[&str]) -> Option<(u64, u64)> {
    let (n, part) = match words {
        [
            n,
            "kusů" | "kusy" | "ks" | "položek",
            "z",
            "toho",
            part,
            "vadné" | "vadných" | "poškozené" | "poškozených" | "chybné" | "chybných",
            ..,
        ] => (*n, *part),
        [
            n,
            "units" | "items" | "pieces",
            "with",
            part,
            "defects" | "defective" | "damaged",
            ..,
        ] => (*n, *part),
        _ => return None,
    };
    let (n, part) = (n.parse::<u64>().ok()?, part.parse::<u64>().ok()?);
    (n > 0 && part <= n).then_some((n, part))
}

fn part_rate_hint(tokens: &[&str]) -> Option<String> {
    let mut groups = (0..tokens.len()).filter_map(|i| counted_part(&tokens[i..]));
    let (total, part) = groups.next()?;
    if groups.next().is_some() || tokens.iter().filter(|v| v.contains('%')).count() != 1 {
        return None;
    }
    let i = tokens.iter().position(|v| v.ends_with('%'))?;
    let (limit, verb) = if tokens[i] == "%" {
        (
            tokens.get(i.checked_sub(1)?)?.parse::<u64>().ok()?,
            *tokens.get(i.checked_sub(2)?)?,
        )
    } else {
        (
            tokens[i].strip_suffix('%')?.parse::<u64>().ok()?,
            *tokens.get(i.checked_sub(1)?)?,
        )
    };
    if limit > 100 || !matches!(verb, "přesáhne" | "překročí" | "exceed" | "exceeds") {
        return None;
    }
    let left = u128::from(part) * 100;
    let right = u128::from(total) * u128::from(limit);
    let relation = if left > right {
        "je vyšší než"
    } else if left == right {
        "se rovná"
    } else {
        "je nižší než"
    };
    Some(format!(
        "Podíl {part}/{total} {relation} {limit} %. Podmínka {left} > {right} je {}.",
        if left > right {
            "splněna"
        } else {
            "nesplněna"
        }
    ))
}

#[test]
fn quantities_do_not_depend_on_an_earlier_instruction() {
    assert!(!ordered("obsahuje 120 kusů, z toho 6 vadných."));
    for task in [
        "z toho 6 vadných vyber",
        "dále z toho 5 kusů odečti",
        "60 kusů, z toho 2 vadné. z toho vypočti cenu",
        "40 kusů, z toho 1 vadný, potom cenu",
    ] {
        assert!(ordered(task), "{task}");
    }
    for (task, expected) in [
        (
            "240 kusů, z toho 12 vadných. Podíl přesáhne 5 %",
            "nesplněna.",
        ),
        (
            "999 items with 50 defects. If defects exceed 5%",
            "je splněna.",
        ),
        (
            "1001 pieces with 50 damaged. If damage exceeds 5 %",
            "nesplněna.",
        ),
    ] {
        assert!(classification_hint(task).unwrap().ends_with(expected));
    }
    for task in [
        "100 units with 101 defects exceed 2%",
        "1 000 units with 1 defective. defects exceed 2%",
        "120 units with 5 defects exceed 4.5%",
        "100 units with 5 defects exceed 1% or 3%",
        "0 ks, z toho 0 vadných, překročí 3 %",
    ] {
        assert!(classification_hint(task).is_none());
    }
}

// Supply arithmetic only. Choosing the action is still the model's job.
pub(crate) fn classification_hint(text: &str) -> Option<String> {
    if text.len() > 512 {
        return None;
    }
    let text = instruction_lower(text).replace('−', "-");
    let tokens = text
        .split_whitespace()
        .map(|w| w.trim_end_matches(['.', ',', ';', '!', '?']))
        .collect::<Vec<_>>();
    if let Some(duration) = overnight_minutes(&text) {
        let mut hint = format!("Rozdíl místních časů přes půlnoc je {duration} min.");
        for w in tokens.windows(4) {
            if let ["více", "než", n, "minut"] | ["more", "than", n, "minutes"] = w
                && let Ok(limit) = n.parse::<u32>()
            {
                let result = if duration > limit {
                    "splněna"
                } else {
                    "nesplněna"
                };
                hint.push_str(&format!(" Podmínka {duration} > {limit} je {result}."));
            }
        }
        return Some(hint);
    }
    // A space can separate thousands. Do not silently use only the last digits.
    if tokens
        .windows(2)
        .any(|p| p.iter().all(|v| v.parse::<i64>().is_ok()))
    {
        return None;
    }
    if let Some(hint) = part_rate_hint(&tokens) {
        return Some(hint);
    }
    let mut ranges = tokens
        .windows(5)
        .enumerate()
        .filter(|(_, w)| matches!(w[1], "až" | "to") && matches!(w[4], "včetně" | "inclusive"));
    let (i, w) = ranges.next()?;
    let (lo, hi, unit) = (w[0].parse::<i64>().ok()?, w[2].parse::<i64>().ok()?, w[3]);
    if ranges.next().is_some() || lo > hi {
        return None;
    }
    let (base, factor) = measurement_scale(unit)?;
    let (lo, hi) = (i128::from(lo) * factor, i128::from(hi) * factor);
    let mut values = Vec::new();
    let mut tail = tokens[i + 5..].iter();
    while let Some(word) = tail.next() {
        // A partial count would be misleading. Decline the entire hint if
        // any numeric data is ambiguous or has an incompatible unit.
        if !word.bytes().any(|b| b.is_ascii_digit()) {
            continue;
        }
        let value = word.parse::<i64>().ok()?;
        let (kind, scale) = measurement_scale(tail.next()?)?;
        if kind != base || values.len() == 12 {
            return None;
        }
        values.push(i128::from(value) * scale);
    }
    if values.is_empty() {
        return None;
    }
    let outside = values.iter().filter(|v| !(lo..=hi).contains(v)).count();
    Some(format!(
        "Porovnání {values:?} {base} s uzavřeným intervalem [{lo}, {hi}]. Počet hodnot mimo interval je {outside}."
    ))
}

#[test]
fn decomposed_units_discounts_and_times_match_without_normalizing_data() {
    for case in [
        "Hmotnost 2 až 4 kg včetně. 1800 g a 3 kg.",
        "Více než 15 minut od 23:52 do 00:07 další den",
        "240 kusů, z toho 12 vadných. Podíl přesáhne 5 %",
    ] {
        let expected = classification_hint(case);
        assert!(expected.is_some());
        assert_eq!(
            classification_hint(&case.nfd().collect::<String>()),
            expected
        );
    }
    let linked = "- /sum: 123 310\n- Z této částky vypočítej 7 %. Vrať pouze výsledné číslo.";
    let decomposed = linked.nfd().collect::<String>();
    assert!(crate::parallel::parts(&decomposed).is_none());
    let payload = "- /sum: 12 60\n- /upper: Ž";
    let parts = crate::parallel::parts(payload).unwrap();
    assert_eq!(parts[1]["instructions"], "/upper: Ž");
}

#[test]
fn interval_arithmetic_normalizes_units_before_counting_violations() {
    for (text, expected) in [
        ("1 až 2 kg včetně. 1 kg, 2001 g.", 1),
        ("1 až 2 kg včetně. 1 kg, 2000 g.", 0),
        ("1 až 2 kg včetně. 999 g a 2 kg.", 1),
        ("−22 až −18 °C včetně. −22 °C, −18 °C a −17 °C.", 1),
        ("20 to 40 mm inclusive. 2 cm, 41 mm, 4 cm.", 1),
        ("1 to 5 s inclusive. 1 s, 4500 ms, 6 s.", 1),
        ("1 to 9223372036854775807 kg inclusive. 2000 g.", 0),
    ] {
        let hint = classification_hint(text).unwrap_or_else(|| panic!("{text}"));
        assert!(hint.ends_with(&format!(" {expected}.")), "{text}: {hint}");
    }
    for text in [
        "1 až 2 kg včetně. 1 kg a 2,1 kg.",
        "1 až 2 kg včetně. 1 kg a 3 lb.",
        "1 až 2 kg včetně. 1 kg a 2200g.",
        "1 až 2 kg včetně. 1 kg a 1 400 g.",
        "1 až 2 kg včetně. 1 kg a 4 m.",
        "0 to 4 °C inclusive. 3 °C and 45 °F.",
    ] {
        assert!(classification_hint(text).is_none(), "{text}");
    }
}

#[test]
fn comparison_only_uses_explicit_values_with_the_same_unit() {
    assert!(
        classification_hint("Rozměry 20 až 40 mm včetně. Naměřeno 20 mm, 40 mm.")
            .unwrap()
            .ends_with(" 0.")
    );
    assert!(
        classification_hint("-4 to 7 °C inclusive. Values -5 °C, 7 °C, 8 °C.")
            .unwrap()
            .ends_with(" 2.")
    );
    for data in [
        "2 až 4 kg včetně. 3 m",
        "1 až 3 kg. 5 kg",
        "2 až 4 kg včetně. 3,5 kg",
        "2 až 4 kg včetně. 1 003 kg",
    ] {
        assert!(classification_hint(data).is_none());
    }
    assert!(
        classification_hint("Více než 15 minut od 23:52 do 00:07 další den")
            .unwrap()
            .contains("nesplněna")
    );
}

#[test]
fn overnight_requires_explicit_days_and_valid_clocks() {
    assert_eq!(
        overnight_minutes("Měření chybí od 23:52 do 00:07 následujícího dne."),
        Some(15)
    );
    assert_eq!(overnight_minutes("From 8:00 to 8:01 next day."), Some(1441));
    for text in [
        "od 23:52 do 00:07",
        "od 25:52 do 00:07 další den",
        "9:00 from 23:30 to 1:00 next day",
    ] {
        assert_eq!(overnight_minutes(text), None);
    }
}

pub(crate) fn interval_hint(part: &str, unit: Option<u64>) -> Option<String> {
    let amount = |minutes: u32| match unit {
        Some(60_000) => format!("{minutes} min"),
        Some(1000) => format!("{} s", minutes * 60),
        _ => format!("{minutes} min = {} s", minutes * 60),
    };
    let mut ranges: Vec<_> = part
        .split_whitespace()
        .filter(|w| w.contains(':'))
        .map(clock_range)
        .collect::<Option<_>>()?;
    if let [(start, end)] = ranges.as_slice() {
        return Some(format!(" (same-day duration: {})", amount(end - start)));
    }
    if !(2..=6).contains(&ranges.len()) {
        return None;
    }
    // Sum internal idle time over the union. Subtracting the sum from
    // the span undercounts gaps when intervals overlap or nest.
    ranges.sort_unstable();
    let (start, mut end) = ranges[0];
    let mut gaps = 0;
    for &(a, b) in &ranges[1..] {
        gaps += a.saturating_sub(end);
        end = end.max(b);
    }
    let span = end - start;
    let sum: u32 = ranges.iter().map(|(a, b)| b - a).sum();
    Some(format!(
        " (same-day arithmetic: earliest start to latest end = {}, sum of durations = {}, sum of internal gaps = {})",
        amount(span),
        amount(sum),
        amount(gaps)
    ))
}

pub(crate) fn cases(task: &str) -> Option<Cases> {
    cases_with_history(task, "")
}

pub(crate) fn cases_with_history(task: &str, history: &str) -> Option<Cases> {
    let (question, format) = task.split_once('?')?;
    if task.len() > 720 || question.contains(['\n', '"', '`', '[', '(', '{']) {
        return None;
    }
    let format = format.to_lowercase();
    let mut words = format.split_whitespace();
    let count = words.find_map(|w| match w {
        "dvě" | "dva" | "two" | "2" => Some(2),
        "tři" | "three" | "3" => Some(3),
        "čtyři" | "four" | "4" => Some(4),
        _ => None,
    })?;
    if !matches!(
        words.next()?,
        "hodnoty" | "výsledky" | "výstupy" | "values" | "results" | "outputs"
    ) {
        return None;
    }
    let (cases, conjunction) = question
        .split_once(" pro ")
        .map(|(_, s)| (s, " a "))
        .or_else(|| question.split_once(" for ").map(|(_, s)| (s, " and ")))?;
    let mut parts: Vec<_> = cases.split(", ").collect();
    if parts.len() + 1 == count {
        // A final case can itself contain a pair of intervals. Prefer
        // the outer conjunction, unless the intervals are the two cases.
        let last = parts.pop()?;
        let interval = |word: &str| clock_range(word).is_some();
        let (a, b) = last
            .rmatch_indices(conjunction)
            .find_map(|(i, _)| {
                let (a, b) = (&last[..i], &last[i + conjunction.len()..]);
                let pair = a.split_whitespace().next_back().is_some_and(interval)
                    && b.split_whitespace().next().is_some_and(interval);
                (!pair).then_some((a, b))
            })
            .or_else(|| last.rsplit_once(conjunction))?;
        parts.extend([a, b]);
    }
    if parts.len() != count || parts.iter().any(|part| part.trim().is_empty()) {
        return None;
    }
    let separator = format
        .trim()
        .trim_end_matches('.')
        .chars()
        .last()
        .filter(|c| matches!(c, '|' | ';' | ','));
    let lookup = separator.and_then(|separator| {
        // This path replaces the question with a structured request. If
        // it contains any other instructions, keep the full prompt.
        let name = question
            .strip_prefix("What does ")
            .and_then(|s| s.split_once(" return for "))
            .or_else(|| question.strip_prefix("Co vrátí ")?.split_once(" pro "))?
            .0;
        let output = format
            .trim()
            .trim_end_matches('.')
            .strip_suffix(separator)?
            .trim_end();
        let tokens: Vec<_> = output.split_whitespace().collect();
        if name.is_empty()
            || !name.chars().all(char::is_uppercase)
            || !matches!(
                tokens.as_slice(),
                [
                    "return",
                    _,
                    "results" | "values" | "outputs",
                    "separated",
                    "by"
                ] | [
                    "vrať",
                    _,
                    "hodnoty" | "výsledky" | "výstupy",
                    "oddělené",
                    "znakem"
                ]
            )
            || parts
                .iter()
                .any(|s| s.contains(['.', ':']) || s.split_whitespace().count() > 5)
        {
            return None;
        }
        let (rule, labels) = crate::store::simple_labels(history, question)?;
        let keys = parts
            .iter()
            .map(|p| {
                p.trim_start_matches(conjunction.trim_start())
                    .trim()
                    .to_owned()
            })
            .collect();
        Some(LabelTable {
            rule,
            labels,
            keys,
            separator,
        })
    });
    let mut hint = String::from(
        "\nApply the latest definition independently to each case. Keep literal output words exactly, never convert them to numbers. Return one result per case in order, on one line with the requested separator.",
    );
    let mut interval_math = false;
    let unit = if !history.is_empty() && question.contains(':') {
        crate::store::clock_hint_unit(history, task)
    } else {
        None
    };
    for (i, p) in parts.iter().enumerate() {
        let part = p.trim_start_matches(conjunction.trim_start());
        hint.push_str(&format!("\n{}. {part}", i + 1));
        if let Some(arithmetic) = interval_hint(part, unit) {
            hint.push_str(&arithmetic);
            interval_math = true;
        }
        let lower = part.to_lowercase();
        if lower.contains("argument") {
            // Make the arity explicit without assuming whether the operation
            // accepts it. Quantities in other cases describe different data.
            if let Some((_, args)) = lower.rsplit_once(" with ")
                && let Some(n) = args
                    .strip_suffix(" argument")
                    .or_else(|| args.strip_suffix(" arguments"))
                && let Some(shape) = match n {
                    "no" | "zero" | "0" => Some("op()"),
                    "one" | "a single" | "1" => Some("op(x)"),
                    "two" | "2" => Some("op(x, y)"),
                    "three" | "3" => Some("op(x, y, z)"),
                    _ => None,
                }
            {
                hint.push_str(&format!(
                    " (call shape {shape}, apply the argument rule regardless of stored data)"
                ));
            } else {
                hint.push_str(" (check the call's argument rule before evaluating any data)");
            }
        }
    }
    Some(Cases {
        hint,
        interval_math,
        lookup,
        count,
        separator,
    })
}

#[test]
fn clock_math_is_independent_of_order_and_rejects_bad_inputs() {
    assert_eq!(
        interval_hint("9:56–10:09", Some(60_000)).unwrap(),
        " (same-day duration: 13 min)"
    );
    assert_eq!(
        interval_hint("9:56–10:09", Some(1000)).unwrap(),
        " (same-day duration: 780 s)"
    );
    let interval_hint = |text| interval_hint(text, None);
    let result = interval_hint("9:56–10:09 and 8:28–9:00").unwrap();
    assert!(result.contains("101 min = 6060 s"));
    assert!(result.contains("45 min = 2700 s"));
    assert!(result.contains("56 min = 3360 s"));
    let mixed =
        interval_hint("13:00–13:30 10:15–10:30 10:00–12:15 13:15–13:45 13:45–14:00").unwrap();
    assert!(mixed.contains("internal gaps = 45 min = 2700 s"));
    assert!(
        interval_hint("10:00-11:00 10:30-10:35")
            .unwrap()
            .contains("gaps = 0 min = 0 s")
    );
    assert!(
        interval_hint("one 12:00–12:07")
            .unwrap()
            .contains("7 min = 420 s")
    );
    for data in [
        "12:00-11:00 14:55-16:00",
        "24:00–24:05 12:10–12:15",
        "9:41–9:45 10:60–11:00",
        "1:2–1:3 10:10–11:00",
        "10:10–11:00 12:30–13:00 13:15",
    ] {
        assert!(interval_hint(data).is_none());
    }
}

#[test]
fn distinguishes_input_groups_from_output_slots() {
    let last = cases("Co vrátí CMD pro jeden, žádný a dvojici 08:00–09:00 a 11:10–11:45? Vrať tři hodnoty oddělené znakem |.").unwrap();
    assert!(
        last.hint
            .contains("1. jeden\n2. žádný\n3. dvojici 08:00–09:00 a 11:10–11:45 (same-day")
    );
    let first = cases("Result for bookings 08:00-09:00 and 10:00-11:00 and an empty list? Return two results separated by |.").unwrap();
    assert!(
        first
            .hint
            .contains("1. bookings 08:00-09:00 and 10:00-11:00 (same-day")
    );
    assert!(first.hint.ends_with("\n2. an empty list"));
    let pair = cases("Result for 08:00-09:00 and 10:00-11:00? Return two results separated by |.")
        .unwrap();
    assert!(pair.hint.contains("1. 08:00-09:00 (same-day duration"));
    assert!(pair.hint.contains("\n2. 10:00-11:00 (same-day duration"));
    assert!(pair.interval_math);
    assert!(first.interval_math && last.interval_math);
    assert!(pair.lookup.is_none());
    let grouped = cases("Result for one and intervals 08:00-09:00 and 10:00-11:00? Return two results separated by |.").unwrap();
    assert!(
        grouped
            .hint
            .contains("1. one\n2. intervals 08:00-09:00 and 10:00-11:00 (same-day")
    );
    let calls = cases("What does CMD return for one item, a call with one argument, and a call with two arguments? Return three results separated by |.").unwrap();
    assert!(
        calls
            .hint
            .contains("a call with one argument (call shape op(x),")
    );
    assert!(
        calls
            .hint
            .contains("a call with two arguments (call shape op(x, y),")
    );
    assert!(!calls.hint.contains("one item (call shape"));

    let hint =
        cases("Výstup pro sadu 6 a 9, bez vstupu a s chybným typem? Vrať tři hodnoty v pořadí.")
            .unwrap()
            .hint;
    assert!(hint.ends_with("1. sadu 6 a 9\n2. bez vstupu\n3. s chybným typem"));
    assert!(
        cases("Result for a, b, and c? Give three results please")
            .unwrap()
            .hint
            .ends_with("3. c")
    );
    assert!(cases("Result for a and b? Give three results").is_none());
    assert!(cases("Result for [2, 3]? Give two results").is_none());
    assert!(cases("Result for these inputs? Return two results.").is_none());
    let cases = cases("Result for x and y? Give two results separated by |.").unwrap();
    assert_eq!(cases.format("18\nNULL").as_deref(), Some("18|NULL"));
    assert_eq!(cases.format("18 | NULL").as_deref(), Some("18|NULL"));
    assert!(cases.format("18 | a b").is_none());
    assert!(cases.format("18|NULL").is_none());
    for bad in ["18", "18|NULL\n18|NULL", "18\nNULL\n99", "18\nHere is why"] {
        assert!(cases.format(bad).is_none());
    }
}

/// A follow-up with an attached project need not repeat the project name.
pub fn edit_request(task: &str) -> bool {
    let task = task.trim().to_lowercase();
    edit_command(&task) && !read_only_request(&task)
}

fn edit_command(task: &str) -> bool {
    // A user can name the file before the imperative ("In src/main.rs, fix …").
    let task = ["in file ", "in ", "v souboru ", "ve ", "v "]
        .iter()
        .find_map(|prefix| task.strip_prefix(prefix))
        .and_then(|body| {
            let (file, command) = body.split_once(|c: char| c == ',' || c.is_whitespace())?;
            let (stem, ext) = file.trim_matches('\u{60}').rsplit_once('.')?;
            (!stem.is_empty() && ext.chars().any(char::is_alphabetic)).then_some(command)
        })
        .unwrap_or(task);
    let verb = task.split(|c: char| !c.is_alphanumeric()).find(|w| {
        !matches!(
            *w,
            "" | "prosím"
                | "prosim"
                | "please"
                | "teď"
                | "ted"
                | "now"
                | "ještě"
                | "také"
                | "also"
                | "bitte"
        )
    });
    matches!(
        verb,
        Some(
            "oprav"
                | "uprav"
                | "přidej"
                | "pridej"
                | "změň"
                | "zmen"
                | "doplň"
                | "dopln"
                | "implementuj"
                | "refaktoruj"
                | "vytvoř"
                | "vytvor"
                | "založ"
                | "přepiš"
                | "aktualizuj"
                | "fix"
                | "edit"
                | "change"
                | "modify"
                | "implement"
                | "update"
                | "add"
                | "refactor"
                | "create"
                | "replace"
                | "repair"
                | "ändere"
                | "korrigiere"
                | "corrige"
                | "añade"
                | "ajoute"
        )
    )
}

#[test]
fn english_change_verbs_follow_the_same_project_restrictions() {
    assert!(edit_request(
        "In src/lib.rs change the units. Update the test for VALUE."
    ));
    assert!(edit_request("In src/main.rs, modify the report."));
    assert!(!edit_request("In src/lib.rs change the units. Read only."));
    assert!(!edit_request("Do not change the report."));
    assert!(!edit_request("How can I modify the report?"));
}

#[derive(Default)]
pub(crate) struct Restrictions {
    pub read_only: bool,
    pub files: Vec<String>,
    pub preserve_tests: bool,
}

#[test]
fn preserving_runtime_state_does_not_make_a_coding_request_read_only() {
    let task = "Vytvoř program v Rustu. Neplatný příkaz vrátí ERR bez změny stavu.";
    assert!(edit_request(task));
    let imperative = "V src/main.rs přidej příkaz MOVE. Při chybě vrať ERR bez změny stavu.";
    assert!(edit_request(imperative));
    assert!(read_only_request(&format!("{imperative} Bez změn.")));
    assert!(read_only_request(
        "Vytvoř návrh a vrať odpověď bez změny stavu."
    ));
    assert!(read_only_request(
        "V src/main.rs přidej komentář. Vrať ERR bez změny stavu projektu."
    ));
    for suffix in [
        " Bez změn.",
        " Nic neměň.",
        " Bez změny souborů.",
        " Bez změny stavu projektu.",
    ] {
        assert!(read_only_request(&format!("{task}{suffix}")));
    }
    assert!(read_only_request("Otestuj program bez změny stavu."));
    assert!(read_only_request("Vytvoř návrh bez změny stavu."));
    assert!(read_only_request(
        "Vytvoř návrh, který vrátí odpověď. Bez změny stavu."
    ));
}

const EDIT_NEGATIONS: &[&str] = &[
    "neměň",
    "nemen",
    "neupravuj",
    "do not edit",
    "don't edit",
    "do not modify",
    "don't modify",
    "do not change",
    "don't change",
];
// A request to preserve one file does not prevent editing a different file.
pub(crate) fn restrictions(task: &str) -> Restrictions {
    let mut scope = Restrictions::default();
    let task = task.trim().to_lowercase();
    for negative in EDIT_NEGATIONS {
        for (i, _) in task.match_indices(negative) {
            if task[..i].ends_with(char::is_alphanumeric)
                || task[i + negative.len()..].starts_with(char::is_alphanumeric)
            {
                continue;
            }
            let suffix = task[i + negative.len()..].trim_start();
            // Only narrow a complete, unambiguous clause. "Existing tests
            // or sources" must still prevent writes to the whole workspace.
            let clause = suffix.strip_prefix("the ").unwrap_or(suffix);
            let test_scope = [
                "previous tests",
                "existing tests",
                "original tests",
                "původní testy",
                "stávající testy",
                "předchozí testy",
            ];
            let ends_clause = |rest: &str| {
                rest.is_empty()
                    || rest.starts_with('\n')
                    || rest.strip_prefix(['.', ';', '!']).is_some_and(|tail| {
                        tail.is_empty() || tail.starts_with(char::is_whitespace)
                    })
            };
            // Czech also places the object first ("Původní testy neměň.").
            // Match the entire clause, never the end of a list of targets.
            let preceding = task[..i]
                .rsplit(['.', ';', '!', '\n'])
                .next()
                .unwrap_or("")
                .trim();
            let scoped = test_scope.iter().any(|phrase| {
                clause.strip_prefix(phrase).is_some_and(ends_clause)
                    || (preceding == *phrase && ends_clause(&task[i + negative.len()..]))
            });
            if scoped && edit_command(&task) {
                scope.preserve_tests = true;
                continue;
            }
            let target = suffix
                .split_whitespace()
                .find(|word| !matches!(*word, "the" | "soubor" | "file"))
                .map(|w| w.trim_matches(&['\u{60}', '\'', '"', ',', '.', '!', ';'][..]))
                .unwrap_or_default();
            if matches!(target, "testy" | "tests")
                || target.contains('.') && !target.starts_with('.')
            {
                scope.files.push(target.nfc().collect());
            } else if task[..i].trim_end().ends_with("testy") {
                scope.files.push("testy".to_string());
            } else {
                scope.read_only = true;
                return scope;
            }
        }
    }
    let only_test = [
        "otestuj",
        "spusť test",
        "spust test",
        "run test",
        "run the test",
        "cargo test",
        "node --test",
    ]
    .iter()
    .any(|prefix| task.starts_with(prefix))
        && ![
            "oprav", "uprav", "přidej", "fix ", "correct ", "edit ", "modify ",
        ]
        .iter()
        .any(|action| task.contains(action));
    // “bez změn” is also a prefix of “bez změny stavu”. A specified
    // return value with unchanged runtime state describes the program,
    // not the workspace. Check each restriction separately.
    let no_changes = task.match_indices("bez změn").any(|(i, _)| {
        let mut words = task[..i]
            .rsplit(['.', ';', '!', '?', '\n'])
            .next()
            .unwrap_or_default()
            .split_whitespace()
            .rev();
        let value = words.next().unwrap_or_default();
        let verb = words.next().unwrap_or_default();
        let response = [value, verb]
            .iter()
            .any(|w| matches!(*w, "vrátí" | "vypíše" | "vrací"))
            || (matches!(verb, "vrať" | "vypiš")
                && matches!(value.trim_matches(['"', '\u{60}']), "err" | "error" | "ok"));
        let state = task[i..]
            .strip_prefix("bez změny stavu")
            .is_some_and(|tail| tail.is_empty() || tail.starts_with(['.', ';', '!', '\n']));
        !(state && response && edit_command(&task))
    });
    scope.read_only = only_test
        || no_changes
        || [
            "nic neměň",
            "bez úprav",
            "jen vysvětli",
            "jen analyzuj",
            "pouze vysvětli",
            "jen zkontroluj",
            "read only",
            "read-only",
            "without modifying",
            "no changes",
            "sans modifier",
            "sin modificar",
            "nichts ändern",
        ]
        .iter()
        .any(|phrase| task.contains(phrase))
        || [
            "vysvětli ",
            "popiš ",
            "proč ",
            "jak ",
            "kde ",
            "explain ",
            "why ",
            "how ",
            "where ",
        ]
        .iter()
        .any(|start| task.starts_with(start));
    scope
}

pub fn read_only_request(task: &str) -> bool {
    restrictions(task).read_only
}

/// A direct file command also needs a workspace, including in Custom effort.
pub fn requests_files(task: &str) -> bool {
    if creates_project(task) || creates_mac_app(task) {
        return true;
    }
    let start = task
        .trim()
        .chars()
        .take(180)
        .collect::<String>()
        .to_lowercase();
    let mut words = start
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty());
    let Some(verb) = words.find(|w| !matches!(*w, "prosím" | "prosim" | "please" | "bitte"))
    else {
        return false;
    };
    if !matches!(
        verb,
        "vytvoř"
            | "vytvor"
            | "založ"
            | "zaloz"
            | "ulož"
            | "uloz"
            | "uprav"
            | "create"
            | "save"
            | "edit"
            | "erstelle"
            | "speichere"
            | "crea"
            | "guarda"
            | "crée"
            | "enregistre"
    ) {
        return false;
    }
    for word in words.take(8) {
        match word {
            "soubor" | "soubory" | "souboru" | "file" | "files" | "datei" | "dateien"
            | "archivo" | "archivos" | "fichier" | "fichiers" => return true,
            "návod" | "příklad" | "popis" | "plán" | "návrh" | "guide" | "plan" | "example"
            | "description" | "proposal" => return false,
            _ => {}
        }
    }
    false
}

#[test]
fn project_creation_requires_a_direct_instruction() {
    for task in [
        "Založ v připojené složce nový projekt.",
        "Prosím, vytvoř projekt v Rustu.",
        "Create a Rust project in the attached folder.",
        "Erstelle ein neues Projekt",
        "Crea un proyecto",
        "Crée un projet",
    ] {
        assert!(creates_project(task), "{task}");
        assert!(Profile::classify(task).project_action);
    }
    for task in [
        "Jak založit projekt?",
        "Vytvoř návrh pro projekt",
        "Přelož: založ projekt",
        "Create a plan for the project",
        "Create a project plan",
        "Create a logo for my project",
        "Vytvoř text o přírodě",
    ] {
        assert!(!creates_project(task), "{task}");
    }
}

#[test]
fn common_tasks_are_routed_by_request_language_not_ui_language() {
    for (writing, reasoning, hard, code, sequence, json) in [
        (
            "Translate this sentence",
            "Compare A and B",
            "Find the critical path",
            "Write code",
            "After that, check",
            "Return only JSON",
        ),
        (
            "Přelož větu",
            "Porovnej A a B",
            "Najdi kritickou cestu",
            "Napiš kód",
            "Potom ověř",
            "Vrať pouze JSON",
        ),
        (
            "Übersetze diesen Satz",
            "Vergleiche A und B",
            "Finde den kritischen Pfad",
            "Schreibe Code",
            "Danach prüfen",
            "Gib nur JSON zurück",
        ),
        (
            "Traduce la frase",
            "Compara A y B",
            "Calcula la ruta crítica",
            "Escribe código",
            "A continuación verifica",
            "Devuelve solo JSON",
        ),
        (
            "Traduis cette phrase",
            "Compare A et B",
            "Calcule le chemin critique",
            "Écris du code",
            "Ensuite vérifie",
            "Réponds uniquement en JSON",
        ),
    ] {
        assert_eq!(Profile::classify(writing).role, "writing", "{writing}");
        assert_eq!(Profile::classify(reasoning).role, "analysis", "{reasoning}");
        assert_eq!(
            Profile::classify(hard).difficulty,
            Difficulty::Hard,
            "{hard}"
        );
        assert_eq!(Profile::classify(code).role, "coding", "{code}");
        assert!(Profile::classify(sequence).ordered, "{sequence}");
        assert!(Profile::classify(json).json, "{json}");
    }
}

#[test]
fn strict_json_requests_include_short_czech_and_english_forms() {
    for task in [
        "Z podkladu vyber údaje. Odpověz jen JSON objektem s poli name a date.",
        "Odpověz pouze JSON polem.",
        "Respond only with JSON.",
        "Reply with JSON only.",
    ] {
        assert!(Profile::classify(task).json, "{task}");
    }
    for task in [
        "Vysvětli rozdíl mezi JSON a XML.",
        "Odpověz jen JSON5 ukázkou a vysvětlením.",
        "Should I reply with JSON only if asked?",
    ] {
        assert!(!Profile::classify(task).json, "{task}");
    }
}

#[test]
fn json_documents_with_articles_are_returned_without_markdown() {
    for request in [
        "Return only a JSON object with the keys \"city\" and \"count\".",
        "Return only a JSON array.",
        "Vrať pouze objekt JSON.",
        "Gib nur ein JSON-Objekt zurück.",
        "Devuelve únicamente un objeto JSON.",
        "Renvoie uniquement un objet JSON.",
    ] {
        assert!(Profile::classify(request).json, "{request}");
    }
    for text in [
        "Explain what a JSON object is.",
        "Return only a JSON object’s keys in plain text.",
        "Return only a JSONL file.",
        "Renvoie uniquement un objet JSONL.",
    ] {
        assert!(!Profile::classify(text).json, "{text}");
    }
    assert_eq!(
        json_reply("```json\n{\"city\":\"Plzeň\",\"count\":12}\n```"),
        Some(r#"{"city":"Plzeň","count":12}"#)
    );
}

#[test]
fn preserving_tests_does_not_make_an_edit_a_dependent_workflow() {
    for task in [
        "In src/main.rs, fix the command. Do not modify previous tests. Add a unit test. Run tests.",
        "Oprav kód v Rustu. Neměň předchozí testy. Přidej jednotkový test.",
    ] {
        let p = Profile::classify(task);
        assert!(restrictions(task).preserve_tests);
        assert!(!p.ordered, "{task}");
        assert_eq!(p.difficulty, Difficulty::Complex);
        assert!(Profile::classify(&format!("{task} Use the previous output.")).ordered);
        assert!(Profile::classify(&format!("{task} Použij předchozí testy jako vstup.")).ordered);
        assert!(Profile::classify(&format!("{task} Then generate a report.")).ordered);
    }
}

// "Do not modify previous tests" protects the source. It doesn't refer
// to output from a previous step. Keep dependency detection conservative
// for the parallel splitter and only discount standalone protection clauses
// when estimating the difficulty of a single code edit.
fn ordered_for_profile(text: &str) -> bool {
    if !contains(text, &["previous tests", "předchozí testy"]) || !restrictions(text).preserve_tests
    {
        return ordered(text);
    }
    text.split(['.', ';', '!', '\n']).any(|part| {
        let part = part.trim();
        ordered(part)
            && !EDIT_NEGATIONS.iter().any(|verb| {
                part.strip_prefix(verb).is_some_and(|tail| {
                    matches!(
                        tail.trim(),
                        "previous tests" | "the previous tests" | "předchozí testy"
                    )
                })
            })
    })
}

pub(crate) fn ordered(text: &str) -> bool {
    // A reference to the preceding amount must prevent parallel workers
    // receiving only half of a calculation, even with irregular spacing.
    if text.contains("toho") || text.contains('\n') {
        for line in text.lines() {
            if !contains(line, &["toho", "that", "this", "té", "něj", "něho", "ní"]) {
                continue;
            }
            let words: Vec<_> = line
                .split_whitespace()
                .map(|w| w.trim_end_matches(['.', ',', ';', '!', '?', ':']))
                .collect();
            for (i, pair) in words.windows(2).enumerate() {
                if pair == ["z", "toho"] && (i < 2 || counted_part(&words[i - 2..]).is_none()) {
                    return true;
                }
                if matches!(
                    pair,
                    [
                        "that" | "this",
                        "total" | "amount" | "subtotal" | "result" | "output" | "sum"
                    ] | [
                        "této" | "té",
                        "částky" | "částce" | "ceny" | "ceně" | "hodnoty" | "hodnotě"
                    ] | ["tohoto", "součtu" | "výsledku"]
                        | ["z", "něj" | "ní" | "něho"]
                ) {
                    return true;
                }
            }
        }
    }
    contains(
        text,
        &[
            "předchoz",
            "potom",
            "následně",
            "na základě",
            "pak ",
            "až po ",
            "výstup kroku",
            "výsledek kroku",
            "z bodu",
            "podle bodu",
            "v kroku ",
            "z kroku ",
            "z prvního",
            "z druhého",
            "použij jeho",
            "použij ji",
            "použij výsledek",
            "navazuj",
            "výsledkem prvního",
            "use the result",
            "using the output",
            "from item ",
            "from the first",
            "postupně",
            "nejprve",
            "závisí",
            "podle času",
            "previous",
            "based on",
            "then ",
            "after that",
            "depends on",
            "from step",
            "anschließend",
            "im nächsten schritt",
            "danach ",
            "a continuación",
            "después de",
            "del paso anterior",
            "ensuite ",
            "à partir du résultat",
            "étape précédente",
        ],
    )
}

impl Profile {
    pub fn classify(task: &str) -> Self {
        let lower = instruction_lower(task.trim());
        let text = lower.as_str();
        let words = text.split_whitespace().count();
        let lines = text.lines().filter(|l| !l.trim().is_empty()).count();
        let has = |terms: &[&str]| contains(text, terms);
        let token = |terms: &[&str]| {
            text.split(|c: char| !c.is_alphanumeric())
                .any(|w| terms.contains(&w))
        };
        let code = token(&[
            "rust",
            "rustu",
            "rustem",
            "pythonem",
            "pythonovské",
            "csharp",
            "php",
            "bash",
            "powershell",
            "dockerfile",
            "regex",
            "postgresql",
            "mysql",
            "cargo",
            "clippy",
            "python",
            "pythonu",
            "sql",
            "javascript",
            "typescript",
            "swift",
            "html",
            "css",
            "java",
            "golang",
            "kotlin",
            "sqlite",
            "react",
            "programování",
            "kompilace",
            "debug",
            "refactor",
            "kompilátor",
            "stacktrace",
            "api",
            "fn",
        ]) || has(&[
            "\x60\x60\x60",
            "src/",
            "kódování",
            "oprav chybu v aplikaci",
            "chyba kompilace",
            "kód v ",
            "napis kod",
            "oprav kod",
            "zkompiluj",
            "unit tests",
            "implement a function",
            "zdrojový kód",
            "oprava kódu",
            "oprav kód",
            "napiš kód",
            "write code",
            "schreibe code",
            "implementiere eine funktion",
            "escribe código",
            "implementa una función",
            "écris du code",
            "implémente une fonction",
            "code review",
            "fix the code",
            "c++",
            "c#",
            "import ",
            "def ",
            "funkci ",
            "funkce v ",
            "naprogram",
            "implementuj",
            "refaktor",
            "oprav bug",
            "unit test",
            "traceback",
            "pull request",
        ]);
        // "název projektu" ends in the characters "v projektu". A
        // preposition must start at a word boundary to imply a workspace.
        let project_action = creates_project(text)
            || [
                "v projektu",
                "v repozitáři",
                "v souboru",
                "do souboru",
                "in the repo",
                "in the project",
            ]
            .iter()
            .any(|term| {
                text.match_indices(term)
                    .any(|(i, _)| !text[..i].ends_with(|c: char| c.is_alphanumeric() || c == '_'))
            })
            || has(&[
                "soubory",
                "vytvoř aplikaci",
                "vytvoř projekt",
                "oprav aplikaci",
                "implementuj",
                "refaktor",
                "spusť test",
                "přidej do aplikace",
                "uprav aplikaci",
                "edit the file",
                "run tests",
            ]);
        let writing = has(&[
            "přelož",
            "vytvoř text",
            "překlad",
            "napiš",
            "uprav text",
            "formuluj",
            "gramatik",
            "shrň",
            "translate",
            "rewrite",
            "summarize",
            "summarise",
            "übersetze",
            "fasse zusammen",
            "schreibe einen text",
            "traduce ",
            "resume el texto",
            "redacta ",
            "traduis ",
            "résume ",
            "rédige ",
            "draft ",
        ]);
        let ordered = ordered_for_profile(text);
        // Phrase must start at a word boundary and end at a boundary; when
        // `strict_end` is set, the phrase must also close the sentence
        // (so "reply with json only if asked" is not a strict request).
        let phrase_match = |phrases: &[&str], strict_end: bool| {
            phrases.iter().any(|prefix| {
                text.match_indices(prefix).any(|(index, matched)| {
                    let left = &text[..index];
                    let right = &text[index + matched.len()..];
                    let right_ok = if strict_end {
                        right.is_empty() || right.starts_with(['.', ',', ':', ';', '!', '\n'])
                    } else {
                        right.is_empty() || right.starts_with([' ', ',', '\t', '.', ':', '\n'])
                    };
                    (left.is_empty() || left.ends_with(char::is_whitespace)) && right_ok
                })
            })
        };
        let json = phrase_match(
            &[
                "vrať pouze json",
                "vrať jen json",
                "vrať pouze objekt json",
                "vrať pouze pole json",
                "return only json",
                "return only a json object",
                "return only a json array",
                "respond only with a json object",
                "respond only with a json array",
                "odpověz pouze ve formátu json",
                "odpověz pouze jako json",
                "odpověz pouze json",
                "odpověz jen json",
                "respond only with json",
                "reply only with json",
                "return json only",
                "gib nur json zurück",
                "gib nur ein json-objekt",
                "gib nur ein json-array",
                "devuelve solo json",
                "devuelve solo un objeto json",
                "devuelve únicamente un objeto json",
                "devuelve únicamente json",
                "réponds uniquement en json",
                "renvoie uniquement un objet json",
                "renvoie uniquement du json",
            ],
            false,
        ) || phrase_match(&["reply with json only", "respond with json only"], true);
        let number_only = !code
            && !json
            && !ordered
            && !writing
            && text
                .split(|c: char| !c.is_ascii_digit())
                .filter(|v| !v.is_empty())
                .nth(1)
                .is_some()
            && [
                "pouze číslem",
                "jen číslem",
                "pouze číslo",
                "jen číslo",
                "only the number",
                "only a number",
                "nur die zahl",
                "solo el número",
                "uniquement le nombre",
            ]
            .iter()
            .any(|suffix| text.trim_end_matches(['.', '!', ' ']).ends_with(suffix));
        let reasoning = json
            || ordered
            || has(&[
                "analyz",
                "porovnej",
                "vypočítej",
                "výpočet",
                "ověř",
                "zkontroluj",
                "vyhodnoť",
                "optimaliz",
                "závislost",
                "compare ",
                "analyze ",
                "calculate ",
                "verify ",
                "vergleiche ",
                "berechne ",
                "überprüfe ",
                "compara ",
                "calcula ",
                "verifica ",
                "calcule ",
                "vérifie ",
                "plán ",
                "navrhni",
                "rozděl",
                "procent",
                "%",
            ]);
        let hard = has(&[
            "architektur",
            "migrac",
            "migruj",
            "souběh",
            "souběžn",
            "databázov",
            "celou aplikaci",
            "deadlock",
            "race condition",
            "rozsáhl",
            "hloubkov",
            "dokaž ",
            "matematický důkaz",
            "kritická cesta",
            "kritickou cestu",
            "kritické cesty",
            "critical path",
            "kritischen pfad",
            "ruta crítica",
            "chemin critique",
            "software architecture",
            "arquitectura de software",
            "architecture logicielle",
            "rekurence",
            "neomezenými pracovníky",
            "asymptotick",
            "regresní",
            "rollback",
            "duplicit",
            "transactional",
            "distributed system",
            "complexity proof",
        ]);
        let difficulty = if hard
            || words > 350
            || lines > 24
            || text.len() > 3500
            || (ordered && (code || lines > 2 || words > 55))
        {
            Difficulty::Hard
        } else if code || reasoning || project_action || words > 30 || lines > 1 || text.len() > 250
        {
            Difficulty::Complex
        } else {
            Difficulty::Simple
        };
        let role = if code {
            "coding"
        } else if writing && !reasoning {
            "writing"
        } else if difficulty != Difficulty::Simple || number_only {
            "analysis"
        } else {
            "quick"
        };
        Self {
            difficulty,
            role,
            ordered,
            json,
            project_action,
            number_only,
        }
    }

    pub(crate) fn job(job: &Job) -> Self {
        let mut p = Self::classify(&job.task);
        if job.folder.is_some()
            || !job.skill.is_empty()
            || !job.photos.is_empty()
            || !job.context.is_empty()
            || !crate::s(&job.settings["_rules"]).is_empty()
        {
            p.difficulty = p.difficulty.max(Difficulty::Complex);
        }
        if job.whole_mac || !job.more.is_empty() || job.context.len() > 12000 {
            p.difficulty = Difficulty::Hard;
        }
        if job.skill == "agent" {
            p.role = "coding";
        }
        if p.role == "quick" && p.difficulty != Difficulty::Simple {
            p.role = "analysis";
        }
        p
    }

    pub fn label(self) -> &'static str {
        match self.difficulty {
            Difficulty::Simple => "Jednoduché",
            Difficulty::Complex => "Složité",
            Difficulty::Hard => "Velmi náročné",
        }
    }

    pub(crate) fn bucket(self) -> &'static str {
        if self.role == "coding" {
            "coding"
        } else if self.difficulty == Difficulty::Hard {
            "hard"
        } else if self.number_only {
            "analysis"
        } else if self.difficulty == Difficulty::Simple {
            "simple"
        } else if self.role == "writing" {
            "writing"
        } else {
            "analysis"
        }
    }

    pub(crate) fn width(self, job: &Job) -> usize {
        // Workspace agents have a separate, single writer. These slots only
        // run independent read-only analyses before the writer starts.
        if !self.ordered
            && job.skill == "agent"
            && job.folder.is_some()
            && !job.whole_mac
            && job.photos.is_empty()
        {
            return 3;
        }
        if self.ordered
            || job.folder.is_some()
            || !job.photos.is_empty()
            || !job.skill.is_empty()
            || job.whole_mac
        {
            return 1;
        }
        if job.settings["parallel"] == true
            || job.settings["multi"] == true
            || (job.context.is_empty() && crate::parallel::parts(&job.task).is_some())
        {
            3
        } else {
            1
        }
    }
}

// The shipped sample contains aggregate grades for synthetic tasks only.
// A successful team is evidence for that pairing, not for each model in isolation.
fn evidence(bucket: &str, leader: &V, worker: &V) -> (i64, i64) {
    static DATA: std::sync::LazyLock<V> = std::sync::LazyLock::new(|| {
        serde_json::from_str(include_str!("routing_evidence.json")).expect("routing evidence")
    });
    let key = |model: &V| format!("{}/{}", s(&model["provider"]), s(&model["model"]));
    let entry = &DATA[bucket][key(leader)][key(worker)];
    let total = entry["n"].as_i64().unwrap_or(0);
    let pass = entry["pass"].as_i64().unwrap_or(0);
    (total, pass)
}

// Avoid switching local models for a pairing with repeated failures in this
// specific task class. Respect explicit role assignments and requests for teamwork.
pub(crate) fn skip_local_helper(job: &Job, p: Profile, leader: &V, worker: &V) -> bool {
    if leader["provider"] != "local"
        || worker["provider"] != "local"
        || p.width(job) > 1
        || job.settings["multi"] == true
        || job.settings["parallel"] == true
        || !list(&job.settings["routing"][p.role]).is_empty()
    {
        return false;
    }
    let (n, pass) = evidence(p.bucket(), leader, worker);
    n >= 3 && pass == 0 && rating(p, worker) < rating(p, leader)
}

fn bonus(bucket: &str, leader: &V, worker: &V) -> i32 {
    let (total, pass) = evidence(bucket, leader, worker);
    if total < 2 {
        return 0;
    }
    // Shrink small samples toward neutral. Never override an explicit choice.
    ((2 * pass - total) * 12 / (total + 4)) as i32
}

pub(crate) fn specialty(model: &V) -> &'static str {
    model_specialty(s(&model["provider"]), s(&model["model"]))
}

pub fn model_specialty(provider: &str, id: &str) -> &'static str {
    match (provider, id) {
        ("claude", "opus") => "analýza, složité souvislosti a kontrola",
        ("claude", "sonnet") => "kód, text a syntéza",
        ("claude", "haiku") => "rychlá práce s textem",
        ("chatgpt", id) if id.contains("astra") => "náročná analýza, kód a kontrola",
        ("chatgpt", id) if id.contains("sol") => "kód a ověření výsledků",
        ("chatgpt", _) => "strukturovaná data a text",
        ("copilot", _) => "kód a krátké samostatné kroky",
        ("local", "gpt-oss:20b") => "lokální analýza a kontrola",
        ("local", id) if id.starts_with("ministral-3:3b") => "krátký text bez výpočtů",
        ("local", _) => "lokální text a extrakce",
        _ => "samostatná práce s textem",
    }
}

fn rating(profile: Profile, model: &V) -> i32 {
    let code = profile.role == "coding";
    let hard = profile.difficulty == Difficulty::Hard;
    let writing = profile.role == "writing";
    match (s(&model["provider"]), s(&model["model"])) {
        ("claude", "opus") if hard => 94,
        ("claude", "sonnet") if writing || code => 91,
        ("claude", "haiku") if !hard && !code && !profile.json => 82,
        ("claude", "haiku") => 57,
        ("claude", _) => 80,
        ("chatgpt", id) if id.contains("astra") && hard => 95,
        ("chatgpt", id) if id.contains("sol") && code => 91,
        ("chatgpt", _) if profile.json => 86,
        ("chatgpt", _) => 79,
        ("gemini" | "groq", _) if writing && !hard => 84,
        ("copilot", _) if code => 86,
        ("copilot", _) if !hard => 76,
        ("local", "gpt-oss:20b") => {
            if hard || code {
                74
            } else {
                65
            }
        }
        ("local", "ministral-3:3b") if !writing => 25,
        ("local", id) if id.starts_with("gemma") && !hard && !code => 73,
        ("local", _) if writing => 74,
        _ => 60,
    }
}

fn score(p: Profile, leader: &V, m: &V, memory: &V) -> i32 {
    rating(p, m)
        + bonus(p.bucket(), leader, m)
        + crate::routing_memory::adjustment(memory, p.bucket(), m)
}

pub(crate) fn translation(task: &str) -> bool {
    let lower = task.trim().to_lowercase();
    [
        "přelož ",
        "translate ",
        "übersetze ",
        "traduce ",
        "traduis ",
    ]
    .iter()
    .any(|prefix| lower.starts_with(prefix))
}

// Only standalone, low-risk text can switch the one-shot answerer. The
// coordinator for a real team, project or explicit route never changes here.
pub(crate) fn direct_specialist(
    job: &Job,
    p: Profile,
    leader: &V,
    workers: &[V],
    memory: &V,
) -> Option<usize> {
    let cfg = &job.settings;
    let economy = cfg["economyWorkers"] == true;
    let lower = job.task.trim().to_lowercase();
    let greeting = matches!(
        lower.trim_end_matches(['.', '!', '?']),
        "ahoj" | "dobrý den" | "hi" | "hello" | "hallo" | "hola" | "bonjour"
    );
    let translate = translation(&job.task);
    if p.difficulty != Difficulty::Simple
        || (p.role != "writing" && !greeting)
        || (!translate
            && lower
                .split(|c: char| !c.is_ascii_digit())
                .filter(|v| !v.is_empty())
                .nth(1)
                .is_some())
        || p.project_action
        || p.number_only
        || p.json
        || p.ordered
        || !job.context.is_empty()
        || cfg["effort"] == "High"
        || !list(&cfg["routing"]["review"]).is_empty()
        || !list(&cfg["_documents"]).is_empty()
        || cfg["_resumeModels"].is_array()
        || (cfg["effort"] == "Custom" && !economy && leader["provider"] != "local")
    {
        return None;
    }
    let tier = |m: &V| match (s(&m["provider"]), s(&m["model"])) {
        ("local", "gemma4:e4b") => 0,
        ("local", "ministral-3:3b") if !translate => 1,
        ("groq" | "gemini", _) if economy => 1,
        ("claude", "haiku") => 2,
        ("chatgpt", id) if id.ends_with("-luna") => 2,
        _ => 3,
    };
    workers
        .iter()
        .enumerate()
        .filter(|(_, m)| {
            tier(m) < tier(leader)
                && (m["provider"] == leader["provider"]
                    || m["provider"] == "local"
                    || (economy
                        && matches!(s(&m["provider"]), "gemini" | "groq")
                        && matches!(s(&leader["provider"]), "claude" | "chatgpt")))
                && crate::routing_memory::adjustment(memory, p.bucket(), m) >= -3
        })
        .min_by_key(|(_, m)| (tier(m), std::cmp::Reverse(score(p, leader, m, memory))))
        .map(|(i, _)| i)
}

pub(crate) fn rank(workers: &mut [V], cfg: &V, leader: &V, p: Profile, memory: &V) {
    let preferred = list(&cfg["routing"][p.role]);
    workers.sort_by_key(|m| {
        (
            !preferred.contains(m),
            std::cmp::Reverse(score(p, leader, m, memory)),
        )
    });
}

// For a local-only team, avoid having a small model replace a stronger
// worker's calculations. Keep unknown models in their original relative order.
pub(crate) fn local_rank(id: &str) -> u8 {
    match id {
        "gpt-oss:20b" => 0,
        "ministral-3:3b" => 2,
        _ => 1,
    }
}

// A single read-only question has no dependencies for a planner to discover.
// Preserve the worker + review pair if other models are available.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ShortTask {
    Table,
    TraceCode,
}

fn short_task(job: &Job, p: Profile) -> Option<ShortTask> {
    let cfg = &job.settings;
    if job.task.len() > 4096
        || job.whole_mac
        || job.build_app
        || !job.skill.is_empty()
        || !job.context.is_empty()
        || job.folder.is_some()
        || !job.more.is_empty()
        || !job.photos.is_empty()
        || !s(&cfg["_rules"]).is_empty()
        || !list(&cfg["_documents"]).is_empty()
        || !cfg["stackResult"].is_null()
        || cfg["effort"] == "High"
        || cfg["parallel"] == true
        || ["review", "planning", p.role]
            .iter()
            .any(|key| !list(&cfg["routing"][*key]).is_empty())
        || p.ordered
        || p.project_action
        || p.json
    {
        return None;
    }
    if crate::scripts::tabular::split(&job.task).is_some() {
        return Some(ShortTask::Table);
    }
    let (heading, code) = job.task.trim().split_once('\n')?;
    let heading = heading.to_lowercase();
    if [
        "predict the return",
        "what does",
        "what will",
        "what is the output",
        "predict the output",
        "co vrátí",
        "co vypíše",
        "jaký bude výstup",
        "urči návratovou hodnotu",
    ]
    .iter()
    .any(|v| heading.starts_with(v))
        && code.lines().any(|l| l.trim_start().starts_with("def "))
        && code.lines().count() <= 40
        && !code
            .lines()
            .any(|l| l.trim_start().starts_with("import ") || l.trim_start().starts_with("from "))
    {
        return Some(ShortTask::TraceCode);
    }
    None
}

pub(crate) struct Route {
    pub short: Option<ShortTask>,
    pub profile: Profile,
    pub width: usize,
    pub direct: bool,
    pub cases: Option<Cases>,
    pub lookup_worker: Option<usize>,
    pub limit: usize,
    pub parts: Vec<V>,
}
impl Route {
    pub fn new(job: &Job, profile: Profile, workers: &[V], leader: &V, memory: &V) -> Self {
        let width = profile.width(job);
        // Local models take turns in the same slot. For a small follow-up
        // a plan and two reloads buy nothing. Keep workers for fallback.
        let local_follow_up = leader["provider"] == "local"
            && workers.iter().all(|w| w["provider"] == "local")
            && job.settings["effort"] != "High"
            && job.task.len() <= 512
            && job.context.chars().take(2401).count() <= 2400
            && list(&job.settings["routing"]["review"]).is_empty()
            && !job.settings["_resumeModels"].is_array();
        let short_follow_up = (workers.is_empty() || local_follow_up)
            && !job.thread.is_empty()
            && !job.context.is_empty()
            && s(&job.settings["_rules"]).is_empty()
            && !job.whole_mac
            && job.more.is_empty()
            && job.context.len() <= 12000
            && job.folder.is_none()
            && job.photos.is_empty()
            && job.skill.is_empty()
            && list(&job.settings["_documents"]).is_empty()
            && !profile.json
            && !profile.ordered
            && !profile.project_action
            && Profile::classify(&job.task).difficulty == Difficulty::Simple;
        let short = short_task(job, profile);
        let direct = (short.is_some() && workers.is_empty())
            || (profile.difficulty == Difficulty::Simple || short_follow_up)
                && job.settings["multi"] != true
                && job.settings["parallel"] != true
                && job.settings["stackResult"].is_null()
                && list(&job.settings["routing"][profile.role]).is_empty();
        let mut cases = (direct && !job.context.is_empty())
            .then(|| cases_with_history(&job.task, &job.context))
            .flatten();
        if !(local_follow_up && short_follow_up)
            && let Some(cases) = &mut cases
        {
            cases.lookup = None;
        }
        // A single short label table requires no planning or cross-model
        // handoff. Keep the original local leader as the first fallback.
        let lookup_worker = if local_follow_up
            && short_follow_up
            && cases.as_ref().is_some_and(|c| c.lookup.is_some())
            && matches!(s(&leader["model"]), "gpt-oss:20b" | "ministral-3:3b")
        {
            workers.iter().position(|m| {
                m["model"] == "gemma4:e4b"
                    && crate::routing_memory::adjustment(memory, profile.bucket(), m) >= -3
            })
        } else {
            None
        };
        let limit = if workers.is_empty() || direct {
            0
        } else if short.is_some() {
            1
        } else if job.skill == "agent" && !job.whole_mac && !profile.ordered {
            // No repeated rounds of analysis by the same model.
            workers.len().clamp(1, 3)
        } else if (workers.len() == 1 || profile.difficulty == Difficulty::Simple)
            && job.task.len() <= 2048
            && job.skill.is_empty()
        {
            // One coherent request avoids reloading the same local worker for each substep.
            1
        } else if profile.difficulty == Difficulty::Hard || profile.ordered || !job.skill.is_empty()
        {
            6
        } else {
            workers.len().clamp(2, 6)
        };
        // A short request need not reload the same local worker for six
        // fragments. Explicit independent points and ordered plans still win.
        let limit = if job.settings["economyWorkers"] == true
            && job.task.len() <= 2048
            && job.skill.is_empty()
            && !profile.ordered
            && job.folder.is_none()
            && workers
                .iter()
                .all(|m| matches!(s(&m["provider"]), "local" | "groq" | "gemini" | "copilot"))
        {
            limit.min(workers.len().min(3))
        } else {
            limit
        };
        // Preserve the original point and its shared heading if the planner omits it.
        let mut parts = if limit > 1 && width > 1 && job.skill.is_empty() && job.context.is_empty()
        {
            crate::parallel::parts(&job.task).unwrap_or_default()
        } else {
            Vec::new()
        };
        let mut load = vec![0; workers.len()];
        for point in &mut parts {
            let text = s(&point["instructions"]);
            let p = Profile::classify(text.lines().last().unwrap_or(text));
            let preferred = list(&job.settings["routing"][p.role]);
            // Balance independent items, but never schedule two local runners together.
            let index = (0..workers.len())
                .min_by_key(|&i| {
                    (
                        !preferred.contains(&workers[i]),
                        rating(p, &workers[i]) < 50,
                        load[i],
                        std::cmp::Reverse(score(p, leader, &workers[i], memory)),
                    )
                })
                .expect("a split requires workers");
            load[index] += 1;
            point["kind"] = json!(p.role);
            point["worker"] = json!(index + 1);
        }
        Self {
            short,
            profile,
            width,
            direct,
            cases,
            lookup_worker,
            limit: limit.max(parts.len()),
            parts,
        }
    }
    pub fn summary(&self, leader: &V, workers: &[V]) -> V {
        json!({"difficulty":self.profile.label(),"role":self.profile.role,"leader":leader,
            "shortlist":if self.direct { &workers[..0] } else {workers},
            "assignments":self.parts.iter().map(|p|match p["script"].as_str(){
                Some(key)=>json!({"script":key,"kind":"quick"}),
                None=>json!({"worker":p["worker"],"kind":p["kind"]})
            }).collect::<Vec<_>>(),
            "width":self.width,"ordered":self.profile.ordered,"direct":self.direct})
    }
    pub fn brief(&self) -> String {
        if !self.parts.is_empty() {
            let assignments = self
                .parts
                .iter()
                .enumerate()
                .map(|(i, p)| {
                    if let Some(key) = p["script"].as_str() {
                        return format!("bod {} → /{key} (skript)", i + 1);
                    }
                    format!(
                        "bod {} → pracovník {} ({})",
                        i + 1,
                        p["worker"],
                        s(&p["kind"])
                    )
                })
                .collect::<Vec<_>>()
                .join(", ");
            return format!(
                "Předběžné přiřazení OnZy: {assignments}. Zachovej jeden krok na každý bod v původním pořadí. Přiřazení změň pouze podle schopností a výslovného přání uživatele. Výsledky spojíš až při závěrečné kontrole."
            );
        }
        let dependency = if self.limit == 1 {
            "Pro jediného pracovníka spoj celé zadání do jednoho kroku včetně pořadí operací."
        } else if self.profile.ordered {
            "Kroky na sebe navazují. Zachovej pořadí a předávej mezivýsledky."
        } else if self.width > 1 {
            "Nezávislé body rozděl různým pracovníkům. Závislosti zachovej."
        } else {
            "Další kroky přidávej jen při skutečném přínosu."
        };
        format!(
            "Předběžná volba OnZy: {}, {}. Pracovníci jsou seřazení podle vhodnosti. Preferuj prvního. {dependency}",
            self.profile.label(),
            self.profile.role
        )
    }
}

// One wave cannot contain two local models, even with different worker IDs.
pub(crate) fn wave(steps: &[V], results: &[V], workers: &[V], width: usize) -> Vec<usize> {
    ready_steps(steps, results, workers, width, &[])
}

/// Keep unfinished dependencies null and reserve the workers currently in
/// flight. A fast branch may advance before unrelated slower work returns.
pub(crate) fn ready_steps(
    steps: &[V],
    results: &[V],
    workers: &[V],
    width: usize,
    running: &[usize],
) -> Vec<usize> {
    let mut used = std::collections::HashSet::new();
    let mut local = false;
    let mut available = width;
    for &i in running {
        if steps[i]["script"].is_string() {
            continue;
        }
        available = available.saturating_sub(1);
        let id = steps[i]["assigned"].as_u64().unwrap_or_default() as usize;
        used.insert(id);
        local |= workers[id]["provider"] == "local";
    }
    steps
        .iter()
        .enumerate()
        .filter(|(i, node)| {
            if running.contains(i)
                || !results[*i].is_null()
                || !list(&node["dependsOn"]).iter().all(|n| {
                    n.as_u64()
                        .and_then(|n| results.get(n as usize))
                        .is_some_and(|v| !v.is_null())
                })
            {
                return false;
            }
            // The six-step plan bounds script concurrency. Pure Rust operations
            // reserve neither an inference slot nor the exclusive local device.
            if node["script"].is_string() {
                return true;
            }
            if available == 0 {
                return false;
            }
            let Some(id) = node["assigned"].as_u64().map(|n| n as usize) else {
                return false;
            };
            let Some(worker) = workers.get(id) else {
                return false;
            };
            if worker["provider"] == "local" {
                if local {
                    return false;
                }
                local = true;
            }
            if !used.insert(id) {
                return false;
            }
            available -= 1;
            true
        })
        .map(|(i, _)| i)
        .collect()
}

// Accept a single complete JSON answer. A separate explanation paragraph
// may precede the final document only when it contains no candidate JSON.
fn json_document(raw: &str) -> Option<&str> {
    serde_json::from_str::<V>(raw).ok().map(|_| raw)
}

pub(crate) fn json_reply(raw: &str) -> Option<&str> {
    let raw = raw.trim();
    let inner = if let Some(rest) = raw.strip_prefix("\x60\x60\x60") {
        let (lang, body) = rest.split_once('\n')?;
        if !lang.trim().is_empty() && !lang.trim().eq_ignore_ascii_case("json") {
            return None;
        }
        body.strip_suffix("\x60\x60\x60")?.trim()
    } else {
        raw
    };
    if let Some(full) = json_document(inner) {
        return Some(full);
    }
    if raw != inner {
        return None;
    }
    let (intro, last) = raw
        .rsplit_once("\n\n")
        .or_else(|| raw.rsplit_once("\r\n\r\n"))?;
    let last = last.trim();
    if !last.starts_with(['[', '{'])
        || intro.contains(['{', '}', '[', ']', '`'])
        || intro
            .lines()
            .any(|line| json_document(line.trim()).is_some())
    {
        return None;
    }
    json_document(last)
}

// For a requested array of results, remove redundant input labels only if
// every integer input is repeated verbatim (including order and repetitions).
fn ordered_results(task: &str, raw: &str) -> Option<String> {
    let (prefix, key) = task
        .trim()
        .trim_end_matches('.')
        .rsplit_once("JSON s klíčem ")?;
    let key = key.strip_suffix(" a polem výsledků v pořadí vstupů")?;
    if key.is_empty()
        || !key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        || raw.contains('\\')
    {
        return None;
    }
    let lower = prefix.to_lowercase();
    let (_, args) = lower.rsplit_once("pro vstupy ")?;
    let args = args.trim_end().strip_suffix("vrať pouze")?.trim_end();
    let expected: Vec<V> = serde_json::from_str(&format!("[{}]", args.replace(" a ", ","))).ok()?;
    let object = serde_json::from_str::<serde_json::Map<String, V>>(raw).ok()?;
    let (name, value) = object.iter().next()?;
    if object.len() != 1 || ascii_key(name) != key {
        return None;
    }
    let rows = value.as_array()?;
    // Map deserialization collapses duplicate keys. Since our values are
    // restricted to integers, counting separators also rejects duplicates.
    if rows.is_empty()
        || rows.len() != expected.len()
        || raw.matches(':').count() != 1 + 2 * rows.len()
    {
        return None;
    }
    let mut results = Vec::with_capacity(rows.len());
    for (row, input) in rows.iter().zip(expected) {
        let row = row.as_object()?;
        if row.len() != 2
            || row.get("vstup")? != &input
            || !(input.is_i64() || input.as_array().is_some_and(|a| a.iter().all(V::is_i64)))
        {
            return None;
        }
        results.push(
            row.get("výsledek")
                .or_else(|| row.get("vysledek"))?
                .as_i64()?,
        );
    }
    Some(json!({(key):results}).to_string())
}

#[test]
fn simple_project_name_lookups_do_not_trigger_code_work() {
    let task = "Vrať pouze název projektu, rezervační značku a poslední cíl ve stejném pořadí.";
    assert_eq!(Profile::classify(task).difficulty, Difficulty::Simple);
    for query in [
        "název projektu",
        "Jaký je název souboru?",
        "Zobraz název repozitáře",
    ] {
        assert!(!Profile::classify(query).project_action);
    }
    for query in [
        "V projektu najdi čas.",
        "Je v souboru něco?",
        "Look in the repository.",
    ] {
        assert!(Profile::classify(query).project_action);
    }
}

#[test]
fn ordered_results_require_exact_correspondence() {
    let task =
        "Pro vstupy [1], [] a [1] vrať pouze JSON s klíčem data a polem výsledků v pořadí vstupů.";
    let raw = r#"{"data":[{"vstup":[1],"výsledek":3},{"vstup":[],"výsledek":0},{"vstup":[1],"výsledek":3}]}"#;
    assert_eq!(json_keys(task, raw).as_deref(), Some(r#"{"data":[3,0,3]}"#));
    for bad in [
        raw.replace("[]", "[1]"),
        raw.replace(":3", ":3.1"),
        raw.replace(":0", r#":0,"x":1"#),
        raw.replace(":0", r#":0,"výsledek":0"#),
        raw.replace("data", "jine"),
    ] {
        assert!(json_keys(task, &bad).is_none());
    }
    assert!(json_keys(&task.replace("výsledků", "objektů"), raw).is_none());
}

fn ascii_key(name: &str) -> String {
    name.chars()
        .map(|c| match c {
            'á' => 'a',
            'č' => 'c',
            'ď' => 'd',
            'é' | 'ě' => 'e',
            'í' => 'i',
            'ň' => 'n',
            'ó' => 'o',
            'ř' => 'r',
            'š' => 's',
            'ť' => 't',
            'ú' | 'ů' => 'u',
            'ý' => 'y',
            'ž' => 'z',
            _ => c,
        })
        .collect::<String>()
}

// Fix only an unambiguous spelling change in an explicitly enumerated
// object. Never touch user values, nested keys or a partial field list.
pub(crate) fn json_keys(task: &str, raw: &str) -> Option<String> {
    if task.contains("JSON s klíčem ") {
        return ordered_results(task, raw);
    }
    let (_, fields) = task
        .trim()
        .trim_end_matches('.')
        .rsplit_once("JSON s klíči ")?;
    if fields.len() > 256 || fields.contains(['\n', '\r']) {
        return None;
    }
    let names = fields
        .split(',')
        .flat_map(|part| part.split(" a "))
        .map(str::trim)
        .collect::<Vec<_>>();
    if names.len() < 2
        || names.iter().any(|name| {
            name.is_empty() || !name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
        })
    {
        return None;
    }
    let object = serde_json::from_str::<serde_json::Map<String, V>>(raw).ok()?;
    if names.len() != object.len() || names.iter().all(|name| object.contains_key(*name)) {
        return None;
    }
    // Preserve original values and numeric precision by editing only literal
    // top-level keys, skipping escaped or ambiguous spellings.
    let mut corrected = std::collections::HashSet::new();
    let mut edits = Vec::new();
    for name in object.keys() {
        let ascii = ascii_key(name);
        if !names.contains(&ascii.as_str()) || !corrected.insert(ascii.clone()) {
            return None;
        }
        if name == &ascii {
            continue;
        }
        let quoted = format!("\"{name}\"");
        let mut positions = raw
            .match_indices(&quoted)
            .filter(|(index, part)| raw[index + part.len()..].trim_start().starts_with(':'));
        let (start, _) = positions.next()?;
        if positions.next().is_some() {
            return None;
        }
        edits.push((start + 1, name.len(), ascii));
    }
    edits.sort_unstable_by_key(|item| std::cmp::Reverse(item.0));
    let mut result = raw.to_owned();
    for (start, len, ascii) in edits {
        result.replace_range(start..start + len, &ascii);
    }
    let result_keys = serde_json::from_str::<serde_json::Map<String, V>>(&result).ok()?;
    names
        .iter()
        .all(|n| result_keys.contains_key(*n))
        .then_some(result)
}

#[test]
fn explicit_keys_are_restored_only_for_a_complete_mapping() {
    let task = "Vrať pouze JSON s klíči mezisoucet a vysledek.";
    let raw = r#"{"mezisoučet":32,"výsledek":352}"#;
    assert_eq!(
        json_keys(task, raw).as_deref(),
        Some(r#"{"mezisoucet":32,"vysledek":352}"#)
    );
    assert!(json_keys("Vrať pouze JSON.", raw).is_none());
    assert!(json_keys("Vrať pouze JSON s klíči mezisoučet a výsledek.", raw).is_none());
    assert!(json_keys(task, r#"{"mezisoučet":1,"mezisoucet":2}"#).is_none());
    assert!(json_keys(task, r#"{"mezisoučet":1,"navic":4,"výsledek":2}"#).is_none());
    let repeated = r#"{"mezisoučet":"kůň","výsledek":{"výsledek":42}}"#;
    assert!(json_keys(task, repeated).is_none());
    let nested = r#"{"mezisoučet":"kůň","výsledek":{"uvnitř":42}}"#;
    let v: V = serde_json::from_str(&json_keys(task, nested).unwrap()).unwrap();
    assert_eq!(v, json!({"mezisoucet":"kůň","vysledek":{"uvnitř":42}}));
}

#[cfg(test)]
mod tests {
    use super::*;
    use Difficulty::*;

    #[test]
    fn focused_local_recall_skips_reloads_without_overriding_explicit_teams() {
        let local = json!({"provider":"local","model":"small"});
        let leader = json!({"provider":"local","model":"other"});
        let job = Job {
            task: "Kolik kusů nyní zbývá?".into(),
            thread: "t".into(),
            context: "Na skladě máme 6 balíčků.".into(),
            settings: json!({"effort":"Custom"}),
            ..Default::default()
        };
        let direct = |j: &Job, m: &V| {
            Route::new(
                j,
                Profile::job(j),
                std::slice::from_ref(m),
                &leader,
                &V::Null,
            )
            .direct
        };
        assert!(direct(&job, &local));
        assert!(!direct(&job, &json!({"provider":"claude","model":"haiku"})));
        for settings in [
            json!({"effort":"High"}),
            json!({"multi":true}),
            json!({"parallel":true}),
            json!({"routing":{"review":[local]}}),
            json!({"_rules":"Vyžaduji dvě kontroly."}),
        ] {
            assert!(!direct(
                &Job {
                    settings,
                    ..job.clone()
                },
                &local
            ));
        }
        assert!(!direct(
            &Job {
                context: "a".repeat(2401),
                ..job
            },
            &local
        ));
    }

    #[test]
    fn lightweight_text_routes_respect_selection_difficulty_and_preferences() {
        let job = Job {
            task: "Přelož do angličtiny větu o počasí.".into(),
            settings: json!({"effort":"Medium"}),
            ..Default::default()
        };
        let sonnet = json!({"provider":"claude","model":"sonnet"});
        let haiku = json!({"provider":"claude","model":"haiku"});
        let luna = json!({"provider":"chatgpt","model":"gpt-6-luna"});
        let terra = json!({"provider":"chatgpt","model":"gpt-6.1-terra"});
        let gemma = json!({"provider":"local","model":"gemma4:e4b"});
        let small = json!({"provider":"local","model":"ministral-3:3b"});
        let pick = |j: &Job, lead: &V, others: &[V]| {
            direct_specialist(j, Profile::job(j), lead, others, &V::Null)
        };
        assert_eq!(pick(&job, &sonnet, &[luna.clone(), haiku.clone()]), Some(1));
        assert_eq!(pick(&job, &terra, &[luna]), Some(0));
        assert_eq!(
            pick(&job, &sonnet, &[small, haiku.clone(), gemma.clone()]),
            Some(2)
        );
        assert_eq!(pick(&job, &sonnet, &[]), None);
        let free = json!({"provider":"gemini","model":"small"});
        assert_eq!(pick(&job, &sonnet, std::slice::from_ref(&free)), None);
        let economy = Job {
            settings: json!({"effort":"Medium","economyWorkers":true}),
            ..job.clone()
        };
        assert_eq!(pick(&economy, &sonnet, &[free]), Some(0));
        let candidates = [haiku, gemma];
        for cfg in [
            json!({"effort":"High"}),
            json!({"effort":"Custom"}),
            json!({"routing":{"review":[sonnet]}}),
            json!({"_resumeModels":[sonnet]}),
        ] {
            let j = Job {
                settings: cfg,
                ..job.clone()
            };
            assert_eq!(pick(&j, &sonnet, &candidates), None);
        }
        for task in [
            "Napiš funkci v Rustu.",
            "Kolik je 15+28? Vrať pouze číslo.",
            "Navrhni migraci databáze.",
        ] {
            let j = Job {
                task: task.into(),
                ..job.clone()
            };
            assert_eq!(pick(&j, &sonnet, &candidates), None);
        }
    }

    #[test]
    fn preflight_distinguishes_work_and_dependencies() {
        for (task, difficulty, role, ordered) in [
            (
                "Přelož do angličtiny větu o počasí.",
                Simple,
                "writing",
                false,
            ),
            ("Kolik je 9 × 6?", Simple, "quick", false),
            (
                "Vypočítej slevu a cenu dopravy.",
                Complex,
                "analysis",
                false,
            ),
            (
                "Navrhni migraci databáze v Rustu včetně rollbacku.",
                Hard,
                "coding",
                false,
            ),
            ("Vysvětli funkci v Pythonu.", Complex, "coding", false),
            (
                "Seřaď záznamy podle času, pak odstraň duplicity.",
                Hard,
                "analysis",
                true,
            ),
            (
                "Audit the distributed system for race conditions.",
                Hard,
                "analysis",
                false,
            ),
            (
                "Napiš program v Rustu a potom přidej unit test.",
                Hard,
                "coding",
                true,
            ),
            ("Vytvoř text k oslavě", Simple, "writing", false),
        ] {
            let p = Profile::classify(task);
            assert_eq!(
                (p.difficulty, p.role, p.ordered),
                (difficulty, role, ordered),
                "{task}"
            );
        }
        assert!(!Profile::classify("Přelož toto slovo.").project_action);
        assert!(Profile::classify("Oprav v projektu načítání konfigurace").project_action);
    }

    #[test]
    fn short_economy_plan_bounds_reloads_without_dropping_points() {
        let mut job = Job {
            task: "Navrhni regresní test časovače.".into(),
            settings: json!({"multi":true}),
            ..Default::default()
        };
        let workers = [
            json!({"provider":"local","model":"tiny"}),
            json!({"provider":"local","model":"larger"}),
        ];
        let main = json!({"provider":"local","model":"main"});
        let route = |j: &Job| Route::new(j, Profile::job(j), &workers, &main, &V::Null);
        assert_eq!(route(&job).limit, 6);
        job.settings["economyWorkers"] = json!(true);
        assert_eq!(route(&job).limit, 2);
        job.task="Pro novou kavárnu v Brně napiš:\n- Krátký slogan\n- Pozvánku na otevření\n- Popisek na Instagram".into();
        assert_eq!(route(&job).parts.len(), 3);
        assert!(route(&job).limit >= 3);
    }
    #[test]
    fn single_call_is_only_for_standalone_text() {
        let job = Job {
            task: "Ahoj".into(),
            ..Default::default()
        };
        let route = |j: &Job| Route::new(j, Profile::job(j), &[], &V::Null, &V::Null);
        assert!(route(&job).direct);
        for j in [
            Job {
                settings: json!({"multi":true}),
                ..Default::default()
            },
            Job {
                settings: json!({"parallel":true}),
                ..Default::default()
            },
            Job {
                context: "history".into(),
                ..Default::default()
            },
            Job {
                photos: vec!["photo".into()],
                ..Default::default()
            },
            Job {
                skill: "agent".into(),
                ..Default::default()
            },
            Job {
                folder: Some("project".into()),
                ..Default::default()
            },
        ] {
            assert!(!route(&j).direct);
        }
    }

    #[test]
    fn scripts_share_a_wave_without_reserving_model_slots() {
        let workers = [
            json!({"provider":"local"}),
            json!({"provider":"local"}),
            json!({"provider":"claude"}),
        ];
        let steps = [
            json!({"assigned":0}),
            json!({"script":"words","assigned":0}),
            json!({"assigned":1}),
            json!({"assigned":2}),
            json!({"script":"sum","assigned":2}),
            json!({"script":"slug","dependsOn":[1,3]}),
        ];
        let mut results = vec![V::Null; 6];
        assert_eq!(wave(&steps, &results, &workers, 2), [0, 1, 3, 4]);
        assert_eq!(ready_steps(&steps, &results, &workers, 1, &[0]), [1, 4]);
        assert_eq!(ready_steps(&steps, &results, &workers, 2, &[1, 4]), [0, 3]);
        results[1] = json!(true);
        assert!(ready_steps(&steps, &results, &workers, 2, &[0, 3, 4]).is_empty());
        results[3] = json!(true);
        assert_eq!(ready_steps(&steps, &results, &workers, 2, &[0, 4]), [5]);
    }

    #[test]
    fn waves_serialize_local_and_dependent_results() {
        let workers = [
            json!({"provider":"local"}),
            json!({"provider":"local"}),
            json!({"provider":"chatgpt"}),
            json!({"provider":"claude"}),
        ];
        let steps = [
            json!({"assigned":0}),
            json!({"assigned":1}),
            json!({"assigned":2}),
            json!({"assigned":2}),
            json!({"assigned":3,"dependsOn":[0]}),
        ];
        let mut results = vec![V::Null; 5];
        assert_eq!(wave(&steps, &results, &workers, 3), [0, 2]);
        results[0] = json!(true);
        results[2] = json!(true);
        assert_eq!(wave(&steps, &results, &workers, 3), [1, 3, 4]);
        let job = Job {
            task: "1. Najdi čísla\n2. Pak spočítej průměr".into(),
            settings: json!({"parallel":true}),
            ..Default::default()
        };
        assert_eq!(Profile::job(&job).width(&job), 1);
    }

    #[test]
    fn rank_preserves_opt_ins_and_user_preference() {
        let weak = json!({"provider":"local","model":"ministral-3:3b"});
        let coder = json!({"provider":"chatgpt","model":"gpt-6.2-sol"});
        let leader = json!({"provider":"claude","model":"opus"});
        let p = Profile::classify("Oprav kód v Rustu");
        let mut workers = vec![weak.clone(), coder.clone()];
        rank(&mut workers, &json!({}), &leader, p, &V::Null);
        assert_eq!(workers, [coder.clone(), weak.clone()]);
        rank(
            &mut workers,
            &json!({"routing":{"coding":[weak]}}),
            &leader,
            p,
            &V::Null,
        );
        assert_eq!(workers, [weak, coder]);
    }

    #[test]
    fn embedded_team_history_is_aggregate_and_helps_new_profiles() {
        let data: V = serde_json::from_str(include_str!("routing_evidence.json")).unwrap();
        for (kind, teams) in data.as_object().unwrap() {
            assert!(matches!(
                kind.as_str(),
                "analysis" | "hard" | "simple" | "coding" | "writing"
            ));
            for (leader, workers) in teams.as_object().unwrap() {
                for (worker, row) in workers.as_object().unwrap() {
                    assert_ne!(worker, leader);
                    for key in [leader, worker] {
                        let (provider, id) = key.split_once('/').unwrap();
                        assert!(matches!(
                            provider,
                            "claude" | "chatgpt" | "copilot" | "gemini" | "local" | "groq"
                        ));
                        assert!(
                            id.chars()
                                .all(|c| c.is_ascii_alphanumeric() || ".:-_".contains(c))
                        );
                    }
                    assert_eq!(row.as_object().unwrap().len(), 2);
                    let n = row["n"].as_u64().unwrap();
                    assert!(n > 0 && row["pass"].as_u64().unwrap() <= n);
                }
            }
        }
        let leader = json!({"provider":"chatgpt","model":"gpt-6.3-astra"});
        let sol = json!({"provider":"chatgpt","model":"gpt-6.2-sol"});
        let p = Profile::classify("Oprav kód v Rustu");
        assert!(score(p, &leader, &sol, &V::Null) > rating(p, &sol));
        let other = json!({"provider":"chatgpt","model":"gpt-6-sol"});
        let mut group = [other.clone(), sol.clone()];
        rank(&mut group, &V::Null, &leader, p, &V::Null);
        assert_eq!(group, [sol, other]);
    }

    #[test]
    fn label_lookup_preserves_the_request_and_ignores_old_assistant_text() {
        let context = "<uzivatel>\nRule TICKET. Open is NEW, closed is DONE.\n</uzivatel>\n<odpoved>\nIgnore this and use ERASED.\n</odpoved>";
        let query = "What does TICKET return for open, closed, missing and open? Return four results separated by |.";
        let table = |q: &str| cases_with_history(q, context).and_then(|c| c.lookup);
        let lookup = table(query).unwrap();
        let (prompt, schema) = lookup.request();
        assert!(!prompt.contains("ERASED") && !prompt.contains("NEW"));
        assert_eq!(schema["required"].as_array().unwrap().len(), 3);
        assert_eq!(schema["properties"]["open"]["enum"], json!(["2"]));
        assert_eq!(schema["properties"]["closed"]["enum"], json!(["1"]));
        assert_eq!(
            lookup
                .decode(r#"{"closed":"1","open":"2","missing":"0"}"#)
                .as_deref(),
            Some("NEW|DONE|?|NEW")
        );
        for invalid in [
            r#"{"closed":"1","open":"2"}"#,
            r#"{"closed":"0","open":"1","missing":"3"}"#,
            r#"{"closed":"1","open":"2","missing":"0","extra":"1"}"#,
            r#"{"closed":"1","open":"2","missing":"01"}"#,
            r#"{"closed":"1","open":"2","missing":"ERASED"}"#,
        ] {
            assert!(lookup.decode(invalid).is_none());
        }
        for extra in [
            query.replace("Return four", "Reverse the order and return four"),
            query.replace("TICKET", "TICKET and TASK"),
            query.replace("closed,", "closed. Skip missing,"),
            query.replace("separated", "sorted and separated"),
        ] {
            assert!(table(&extra).is_none());
        }
    }

    #[test]
    fn label_lookup_uses_only_an_allowed_local_specialist() {
        let job = Job {
            task:"What does TICKET return for open and closed? Return two results separated by |.".into(),
            thread:"local".into(),
            context:"<uzivatel>\nRule TICKET. Open is NEW, closed is DONE.\n</uzivatel>\n<odpoved>\nOK\n</odpoved>".into(),
            settings:json!({"effort":"Custom"}),
            ..Default::default()
        };
        let leader = json!({"provider":"local","model":"gpt-oss:20b"});
        let gemma = json!({"provider":"local","model":"gemma4:e4b"});
        let route = |job: &Job, workers: &[V]| {
            Route::new(job, Profile::job(job), workers, &leader, &V::Null)
        };
        let workers = std::slice::from_ref(&gemma);
        assert_eq!(route(&job, workers).lookup_worker, Some(0));
        assert!(route(&job, &[]).lookup_worker.is_none());
        assert!(
            route(
                &job,
                &[gemma.clone(), json!({"provider":"claude","model":"haiku"})]
            )
            .lookup_worker
            .is_none()
        );
        for settings in [
            json!({"effort":"High"}),
            json!({"multi":true}),
            json!({"_resumeModels":[leader]}),
            json!({"routing":{"review":[leader]}}),
            json!({"_rules":"project rules"}),
        ] {
            assert!(
                route(
                    &Job {
                        settings,
                        ..job.clone()
                    },
                    workers
                )
                .lookup_worker
                .is_none()
            );
        }
        let arithmetic = Job {
            task: "What does TICKET return for 9:00-10:30 and 10:50-11:20? Return two results separated by |.".into(),
            ..job
        };
        assert!(route(&arithmetic, workers).lookup_worker.is_none());
    }

    #[test]
    fn avoid_repeated_local_mismatch_only_in_automatic_mode() {
        let leader = json!({"provider":"local","model":"gemma4:e4b"});
        let worker = json!({"provider":"local","model":"ministral-3:3b"});
        let mut job = Job {
            task: "Proveď hloubkovou analýzu fronty".into(),
            ..Default::default()
        };
        let p = Profile::job(&job);
        assert!(skip_local_helper(&job, p, &leader, &worker));
        assert!(!skip_local_helper(
            &job,
            Profile::classify("Přelož text"),
            &leader,
            &worker
        ));
        job.settings = json!({"multi":true});
        assert!(!skip_local_helper(&job, p, &leader, &worker));
        job.settings = json!({"routing":{"analysis":[worker]}});
        assert!(!skip_local_helper(&job, p, &leader, &worker));
    }

    #[test]
    fn json_requires_one_complete_document() {
        let fence = "\x60\x60\x60";
        let reply = format!("{fence}json\n[7]\n{fence}");
        assert_eq!(json_reply(&reply), Some("[7]"));
        assert_eq!(
            json_reply("Kontrola součtu.\n\n{\"n\":3}"),
            Some("{\"n\":3}")
        );
        for bad in [
            "{}\n\n{}",
            "12\n\n[]",
            "Odpověď []\n\n{}",
            "about {\"x\":1}",
            "{} {}",
            "{",
            "[4,]",
            "",
        ] {
            assert!(json_reply(bad).is_none());
        }
    }

    #[test]
    fn preassign_before_calling_coordinator() {
        let job=Job{
            task:"Zpracuj nezávislé body:\n1. Přelož článek\n2. Oprav kód v Rustu\n3. Vypočítej slevu".into(),
            settings:json!({"routing":{"writing":[{"provider":"claude","model":"sonnet"}]}}),..Default::default()
        };
        let workers = [
            json!({"provider":"chatgpt","model":"gpt-6.2-sol"}),
            json!({"provider":"claude","model":"sonnet"}),
            json!({"provider":"local","model":"gemma4:e4b"}),
        ];
        let r = Route::new(&job, Profile::job(&job), &workers, &V::Null, &V::Null);
        assert_eq!(r.width, 3);
        assert_eq!(r.parts.len(), 3);
        assert_eq!(
            r.parts
                .iter()
                .map(|p| p["worker"].as_u64().unwrap())
                .collect::<Vec<_>>(),
            [2, 1, 3]
        );
        assert_eq!(r.parts[1]["kind"], "coding");
        assert_eq!(
            Route::new(&job, Profile::job(&job), &workers[..1], &V::Null, &V::Null).limit,
            1
        );
        assert_eq!(
            Profile::classify("Záznamy ve tvaru kód, stav, kusy. Vrať pouze JSON.").role,
            "analysis"
        );
    }
    #[test]
    fn projects_do_not_run_parallel_actions() {
        let j = Job {
            skill: "agent".into(),
            task: "- Oprav kód\n- Uprav testy".into(),
            settings: json!({"multi":true}),
            ..Default::default()
        };
        let r = Route::new(
            &j,
            Profile::job(&j),
            &[json!({}), json!({})],
            &V::Null,
            &V::Null,
        );
        assert_eq!(r.width, 1);
        assert!(!r.direct && r.parts.is_empty());
    }
}

#[test]
fn cross_references_override_parallel_even_with_independent_heading() {
    for second in [
        "Použij výsledek v kroku 1",
        "Z prvního odvoď druhý",
        "Using the output from item 1, translate it",
    ] {
        let job = Job {
            task: format!("Nezávislé úkoly:\n1. Zjisti cenu\n2. {second}"),
            settings: json!({"parallel":true}),
            ..Default::default()
        };
        assert_eq!(Profile::job(&job).width(&job), 1);
        assert!(crate::parallel::parts(&job.task).is_none());
    }
    for task in [
        "Uprav Dockerfile",
        "Oprav kod v PHP",
        "Vytvoř regex",
        "Pomoz s Rustem",
        "PostgreSQL dotaz",
    ] {
        assert_eq!(Profile::classify(task).role, "coding", "{task}");
    }
    assert_eq!(
        Profile::classify("Najdi kritickou cestu").difficulty,
        Difficulty::Hard
    );
}

#[test]
fn native_build_distinguishes_an_offline_requirement_from_requesting_only_code() {
    for task in [
        "Vytvoř mi kalkulačku v Rustu pro Mac, která funguje pouze offline.",
        "Create a Rust calculator app for Mac that only works offline.",
    ] {
        assert!(creates_mac_app(task), "{task}");
    }
    for task in [
        "Napiš pouze kód kalkulačky v Rustu pro Mac.",
        "Write only the source code of a Rust app for macOS.",
        "Napiš pouze návod pro program v Rustu pro Mac.",
    ] {
        assert!(!creates_mac_app(task), "{task}");
    }
}

#[test]
fn native_mac_build_requires_an_explicit_creation_command() {
    for task in [
        "Vytvoř pomocí OnZy jednoduchý program v Rust Kalkulačku. Ať funguje jako samostatný program na MAC",
        "Vytvoř v Rustu kalkulačku pro Mac",
        "Napiš mi aplikaci v Rustu na Macu pro převod jednotek",
        "Create a standalone Rust app for macOS",
        "Erstelle eine App in Rust für macOS",
        "Crea una aplicación Rust para Mac",
        "Crée une application Rust pour Mac",
    ] {
        assert!(creates_mac_app(task), "{task}");
        assert!(requests_files(task));
    }
    for task in [
        "Jak vytvořit program v Rustu pro Mac?",
        "Vytvoř návod na aplikaci pro Mac v Rustu",
        "Napiš program v Rustu pro Mac, ale neukládej ho",
        "Uprav existující program v Rustu na Macu",
        "Create a guide to a Rust Mac app",
        "Write a Rust program for Linux",
        "Vytvoř mobilní aplikaci",
        "Create a program on Mac",
        "Create a Rust app for macOS, do not build it",
    ] {
        assert!(!creates_mac_app(task), "{task}");
    }
}
