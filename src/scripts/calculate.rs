//! Closed grammars for standalone calculations. If the question contains
//! additional instructions, grouping separators or incompatible units, defer.
use super::{engine, range};
use unicode_normalization::UnicodeNormalization;

pub(super) fn answer(input: &str) -> Option<String> {
    question(input).or_else(|| engine::integer_answer(input).map(|v| v.to_string()))
}

pub(super) fn question(input: &str) -> Option<String> {
    if input.len() > 256 || !input.contains('?') {
        return None;
    }
    let raw = engine::number_only_question(input)?;
    if raw.contains(['\n', '\r']) {
        return None;
    }
    let q = raw.nfc().collect::<String>().replace('−', "-");
    let words: Vec<_> = q.split_whitespace().collect();
    let (value, from, to, cs) = match words.as_slice() {
        ["Kolik" | "kolik", to, "je", value, from] => (*value, *from, *to, true),
        ["How" | "how", "many", to, "are" | "is", "in", value, from] => (*value, *from, *to, false),
        ["Convert" | "convert", value, from, "to", to] => (*value, *from, *to, false),
        ["Převeď" | "převeď", value, from, "na", to] => (*value, *from, *to, true),
        _ => return expression(&q),
    };
    if !cs && value.contains(',') {
        return None;
    }
    let (src, micros) = range::quantity(value, from)?;
    let (dst, scale) = range::quantity("1", to)?;
    let factor = scale / 1_000_000;
    if src != dst || !matches!(src, "mass" | "length" | "volume" | "time") || micros % factor != 0 {
        return None;
    }
    Some(engine::format_micros(micros / factor))
}

fn expression(q: &str) -> Option<String> {
    let q = q.to_lowercase();
    let expr = if let Some(cs) = q.strip_prefix("kolik je ") {
        if cs.contains(',') && cs.contains('.') {
            return None;
        }
        cs.replace(',', ".")
    } else {
        if q.contains(',') {
            return None;
        }
        q.strip_prefix("what is ")?.to_owned()
    };
    if let Some((rate, rest)) = expr.split_once('%') {
        let amount =
            rest.trim_start()
                .strip_prefix(if q.starts_with("kolik") { "z " } else { "of " })?;
        let (_, rate) = range::quantity(rate.trim(), "%")?;
        let (_, amount) = range::quantity(amount.trim(), "%")?;
        let product = rate.checked_mul(amount)?;
        return (product % 100_000_000 == 0).then(|| engine::format_micros(product / 100_000_000));
    }
    engine::decimal_answer(expr.trim())
}

#[test]
fn exact_questions_have_no_model_calls() -> crate::Result<()> {
    use crate::{engine::Job, store::Store};
    let temp = tempfile::tempdir()?;
    let db = Store::init(temp.path().join("db"), None)?;
    for (q, want) in [
        ("Kolik cm je 0,007 km? Jen číslo.", "700"),
        ("Převeď 123 g na kg? Vrať pouze číslo.", "0.123"),
        ("How many min are in 1.75 h? Return only the number.", "105"),
        ("Convert 0.375 l to ml? Return only a number.", "375"),
        ("Kolik je (2,1 − 1,9) × 3? Odpověz jen číslem.", "0.6"),
        ("What is 2.5 / (3 + 2)?\nReturn only the number.", "0.5"),
        ("What is 125% of 8.16? Return only the number.", "10.2"),
        ("Kolik je 7,5 % z 12? Vrať jen číslo.", "0.9"),
    ] {
        assert_eq!(
            question(&q.nfd().collect::<String>()).as_deref(),
            Some(want)
        );
        let job = Job {
            task: q.to_owned(),
            ..Default::default()
        };
        let result = job.execute(&db, &std::sync::atomic::AtomicBool::new(false), |_| {})?;
        assert_eq!(result["result"], want, "{q}");
        assert_eq!(result["routing"]["deterministic"], true);
        assert!(result["routing"]["leader"].is_null());
    }
    assert!(db.totals().is_empty());
    Ok(())
}

#[test]
fn ambiguous_or_inexact_requests_are_not_scripts() {
    for s in [
        "How many g are in 1 km",
        "What is 1,500% of 20",
        "What is 1 / 3",
        "What is 50% of 20 plus 8",
        "What is 1 / 0",
        "What is 1.2.3 + 4",
        "How many ml are in 1 ML",
        "How many kg are in 0.1 mg",
        "What is 12.5% of 0.000001",
        "What is 40 % of 100 or 20",
        "Convert 4 min to h",
        "What is 8 + 4? Explain why",
        "What is 9999999999999999% of 999999999999999999999",
    ] {
        let text = format!("{s}? Return only the number.");
        assert!(!super::accepts(&text, true), "{text}");
    }
    assert!(!super::accepts(
        "What is 10% of 50? Return only the number. Then explain.",
        true
    ));
    assert!(!super::accepts(
        "What is 10% of 50? Return only the number.",
        false
    ));
}
