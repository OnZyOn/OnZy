//! Constrained answers for standalone numeric questions on a single local model.
use super::{inventory::Inventory, *};

pub(super) enum Numeric<'a> {
    Inventory(Inventory),
    Problem(&'a str),
}

pub(crate) fn number_only_question(text: &str) -> Option<&str> {
    let (question, instruction) = text.split_once('?')?;
    let instruction = crate::routing::instruction_lower(instruction.trim().trim_end_matches('.'));
    if !matches!(
        instruction.as_str(),
        "return only the number"
            | "answer only with a number"
            | "return only a number"
            | "vrať pouze číslo"
            | "vrať jen číslo"
            | "pouze číslo"
            | "jen číslo"
            | "odpověz pouze číslem"
            | "odpověz jen číslem"
            | "gib nur die zahl zurück"
            | "devuelve solo el número"
            | "réponds uniquement par le nombre"
    ) {
        return None;
    }
    Some(question.trim())
}

impl<'a> Numeric<'a> {
    pub(super) fn parse(text: &'a str) -> Option<Self> {
        if let Some(items) = Inventory::parse(text) {
            return Some(Self::Inventory(items));
        }
        if text.len() > 2048 || text.contains(['{', '}', '`', '<', '>']) {
            return None;
        }
        let question = number_only_question(text)?;
        let lower = crate::routing::instruction_lower(question);
        let mut numbers = lower
            .split(|c: char| !c.is_ascii_digit())
            .filter(|s| !s.is_empty());
        numbers.next()?;
        let word = |allowed: &[&str]| {
            lower
                .split(|c: char| !c.is_alphabetic())
                .any(|s| allowed.contains(&s))
        };
        if lower.contains("://")
            || lower.contains(['\n', '\r'])
            || !(word(&["kolik", "cuánto", "cuántos", "cuántas", "combien"])
                || [
                    "how many ",
                    "how much ",
                    "how long ",
                    "how far ",
                    "how deep ",
                    "how tall ",
                    "how old ",
                    "what is the total ",
                    "wie viel",
                    "wie lange ",
                ]
                .iter()
                .any(|q| lower.contains(q)))
            || (numbers.next().is_none()
                && !word(&[
                    "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
                    "twice", "half", "dva", "dvě", "tři", "čtyři", "pět", "dvakrát", "polovinu",
                ]))
        {
            return None;
        }
        Some(Self::Problem(question))
    }

    pub(super) fn request(&self) -> (String, V) {
        match self {
            Self::Inventory(items) => items.request(),
            Self::Problem(q) => (
                format!(
                    "Solve this math word problem. Identify the quantity asked for, ignore irrelevant numbers, and use the correct units. Return JSON with calculation (one complete arithmetic expression using numbers, + - * / and parentheses) and result (its numeric value). Example: 3 boxes of 8 apples, 5 eaten, how many remain? {{\"calculation\":\"3*8-5\",\"result\":19}}\nProblem: {q}?"
                ),
                json!({"type":"object","properties":{"calculation":{"type":"string"},"result":{"type":"number"}},"required":["calculation","result"],"additionalProperties":false}),
            ),
        }
    }

    pub(super) fn answer(&self, raw: &str) -> Option<(&'static str, String)> {
        match self {
            Self::Inventory(items) => Some(("inventorySum", items.total(raw)?.to_string())),
            Self::Problem(_) => {
                let v: V = serde_json::from_str(raw).ok()?;
                let expr = v["calculation"].as_str()?.trim();
                if v.as_object()?.len() != 2 || !v["result"].is_number() {
                    return None;
                }
                // Never trust a guessed result when arithmetic overflows, divides
                // by zero or cannot be represented without rounding.
                if let Some(n) = exact_expression::<0>(expr) {
                    return Some(("integerCalculation", n.to_string()));
                }
                Some(("decimalCalculation", decimal_answer(expr)?))
            }
        }
    }
}

#[test]
fn explicit_single_numeric_question_only() {
    for q in [
        "Mám 25 Kč a utratím 3 Kč. Kolik mi zbude? Odpověz pouze číslem.",
        "I bought two packs of 6 batteries. How many batteries do I have?\nReturn only the number.",
        "Ich habe 2 mal 4 Äpfel. Wie viele Äpfel sind es? Gib nur die Zahl zurück.",
        "J'ai 3 sacs de 4 billes. Combien de billes ? Réponds uniquement par le nombre.",
        "Tengo 3 bolsas de 4 canicas. ¿Cuántas canicas tengo? Devuelve solo el número.",
    ] {
        assert!(
            matches!(Numeric::parse(q), Some(Numeric::Problem(_))),
            "{q}"
        );
    }
    for q in [
        "How many seats are left out of 8?",
        "How many are 2 plus 3? Return only the number. Explain why.",
        "Kolik je hodin? Kolik je 2 plus 3? Vrať pouze číslo.",
        "How many pages on https://example.org/1/2? Return only the number.",
        "Compare 4 and 5. What is newer? Return only the number.",
        "How many rows? Return only the number.",
        "Count 2\nHow many are left after 3? Return only the number.",
        "How many times does `i += 2` run for 6 elements? Return only the number.",
    ] {
        assert!(Numeric::parse(q).is_none(), "{q}");
    }
    let inventory = Numeric::parse(
        "I have a dog and two cars. How many animals do I have? Return only the number.",
    )
    .unwrap();
    assert_eq!(
        inventory.answer(r#"{"dog":true,"cars":false}"#),
        Some(("inventorySum", "1".into()))
    );
}

#[test]
fn recalculate_formulas_and_reject_invalid_ones() {
    let q = Numeric::parse("I had 9 apples and ate 2. How many remain? Return only the number.")
        .unwrap();
    let calc = |expression: &str| {
        q.answer(&json!({"calculation":expression,"result":99}).to_string())
            .map(|(_, n)| n)
    };
    for (expr, want) in [
        ("9-2", "7"),
        ("2.50 * 30 - (20 + 1.5 * 30)", "10"),
        ("-1.25 ÷ 2", "-0.625"),
        ("2/4*3", "1.5"),
        ("0.1+0.2", "0.3"),
        ("1 ÷ 1000000", "0.000001"),
        ("0.0001 - 0.0001", "0"),
    ] {
        assert_eq!(calc(expr).as_deref(), Some(want), "{expr}");
    }
    for expr in [
        "",
        "42",
        "1/0",
        "2**4",
        "1/3",
        "2+3=",
        "(1+2",
        "1.0000001+2",
        "9-2; print(7)",
        "9-2 and 3",
        "9223372036854775807+1",
        "1.2.3+1",
        &"1+".repeat(200),
    ] {
        assert_eq!(calc(expr), None, "{expr}");
    }
    for raw in [
        "not json",
        r#"{"result":7}"#,
        r#"{"calculation":"9-2","result":"7"}"#,
        r#"{"calculation":"9-2","result":7,"extra":0}"#,
    ] {
        assert!(q.answer(raw).is_none());
    }
}
