//! Hand off classification only. Quantities stay in Rust and are never inferred
//! from a model's prose. Ambiguous inventories keep the normal chat path.
use super::*;

pub(super) struct Inventory {
    counts: Vec<u32>,
    names: Vec<String>,
    category: String,
}

fn amount(word: &str) -> Option<u32> {
    match word {
        "a" | "an" | "one" => Some(1),
        _ if word.bytes().all(|b| b.is_ascii_digit()) => word.parse().ok(),
        _ => [
            "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
            "eleven", "twelve",
        ]
        .iter()
        .position(|v| *v == word)
        .map(|n| n as u32),
    }
}
fn noun(text: &str) -> bool {
    let n = text.split_whitespace().count();
    (1..=4).contains(&n)
        && text.split_whitespace().all(|w| {
            !matches!(
                w,
                "and"
                    | "or"
                    | "not"
                    | "except"
                    | "without"
                    | "per"
                    | "each"
                    | "with"
                    | "plus"
                    | "minus"
                    | "but"
                    | "only"
                    | "other"
                    | "more"
                    | "less"
            ) && amount(w).is_none()
                && w.bytes().all(|b| b.is_ascii_lowercase() || b == b'-')
        })
}

impl Inventory {
    pub(super) fn parse(text: &str) -> Option<Self> {
        if text.len() > 1024 {
            return None;
        }
        let lower = text.trim().to_ascii_lowercase();
        let lower = lower
            .strip_suffix("return only the number.")
            .or_else(|| lower.strip_suffix("answer only with a number."))
            .or_else(|| lower.strip_suffix("return only the number"))?
            .trim_end();
        let (items, query) = lower.split_once(". how many ")?;
        let (items, suffix) = if let Some(items) = items.strip_prefix("i have ") {
            (items, " do i have?")
        } else {
            (items.strip_prefix("we have ")?, " do we have?")
        };
        let category = query.strip_suffix(suffix)?.trim();
        if !noun(category) {
            return None;
        }
        let mut counts = vec![];
        let mut names = vec![];
        let items = items.replace(", and ", ", ").replace(" and ", ", ");
        for phrase in items.split(',') {
            let (n, name) = phrase.trim().split_once(' ')?;
            if !noun(name) || names.len() >= 24 || names.iter().any(|k| k == name) {
                return None;
            }
            counts.push(amount(n)?);
            names.push(name.to_string());
        }
        (names.len() >= 2).then_some(Self {
            counts,
            names,
            category: category.to_owned(),
        })
    }
    pub(super) fn request(&self) -> (String, V) {
        let properties: serde_json::Map<_, _> = self
            .names
            .iter()
            .map(|name| (name.clone(), json!({"type":"boolean"})))
            .collect();
        // Match the exact key order in the constrained decoder. Repeating the
        // category per item helps small models avoid skipping plural nouns.
        let names = properties.keys().collect::<Vec<_>>();
        let mut question = format!(
            "Category: {}. Decide whether each of the following is in the category. Respond using JSON booleans. True means yes. It is possible that all answers are true.",
            self.category
        );
        for name in &names {
            question.push_str(&format!(
                "\nIs \"{name}\" in the category \"{}\"? ",
                self.category
            ));
        }
        let schema = json!({"type":"object","properties":properties,"required":names,"additionalProperties":false});
        (question, schema)
    }

    pub(super) fn total(&self, raw: &str) -> Option<u64> {
        let answers: std::collections::BTreeMap<String, bool> = serde_json::from_str(raw).ok()?;
        if answers.len() != self.names.len() {
            return None;
        }
        let mut total = 0;
        for (name, count) in self.names.iter().zip(&self.counts) {
            if *answers.get(name)? {
                total += u64::from(*count);
            }
        }
        Some(total)
    }
}

#[test]
fn classification_requires_complete_inventory() {
    let text = "We have four trucks, a pear and 11 buses. How many vehicles do we have? Return only the number.";
    let inv = Inventory::parse(text).unwrap();
    let (prompt, schema) = inv.request();
    let fields = schema["required"].as_array().unwrap();
    assert_eq!(fields.len(), 3);
    for (field, question) in fields.iter().zip(prompt.lines().skip(1)) {
        assert!(question.starts_with(&format!("Is {field} in the category")));
    }
    assert_eq!(
        inv.total(r#"{"pear":false,"buses":true,"trucks":true}"#),
        Some(15)
    );
    assert_eq!(inv.total(r#"{"pear":false,"buses":true}"#), None);
    assert_eq!(
        inv.total(r#"{"pear":false,"boats":true,"trucks":true}"#),
        None
    );
    assert_eq!(inv.total(r#"{"pear":false,"buses":4,"trucks":true}"#), None);
    for other in [
        "four or five trucks",
        "-2 trucks",
        "two buses",
        "two trucks each",
        "some trucks",
    ] {
        assert!(Inventory::parse(&text.replace("four trucks", other)).is_none());
    }
    assert!(Inventory::parse(&format!("{text} Explain why.")).is_none());
}
