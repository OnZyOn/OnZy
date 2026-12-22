//! Changes in display units must not silently discard a remainder.
//! Use only the user's instructions and the test's pre-edit expectations.
//! An assistant's old answer is not evidence for a rounding policy.
use super::*;

#[cfg(target_os = "macos")]
mod totals;
#[cfg(target_os = "macos")]
pub(super) use totals::{FollowUp, TotalEdit, fingerprint, follow_up, stale_question};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Rounding {
    Down,
    Up,
    HalfUp,
    HalfDown,
}

impl Rounding {
    fn apply(self, value: u64, divisor: u64) -> u64 {
        match self {
            Self::Down => value / divisor,
            Self::Up => value.div_ceil(divisor),
            Self::HalfUp => value / divisor + u64::from(value % divisor >= divisor.div_ceil(2)),
            Self::HalfDown => value / divisor + u64::from(value % divisor > divisor / 2),
        }
    }

    fn formula(self, value: &str, divisor: u64) -> String {
        match self {
            Self::Down => format!("({value} / {divisor}).to_string()"),
            Self::Up => format!("{value}.div_ceil({divisor}).to_string()"),
            // For an even divisor, count complete half-units and round up
            // by pairs. Adding half a unit to the raw counter can overflow.
            Self::HalfUp => format!("({value} / {}).div_ceil(2).to_string()", divisor / 2),
            Self::HalfDown => format!("({value}.div_ceil({}) / 2).to_string()", divisor / 2),
        }
    }

    fn key(self) -> &'static str {
        match self {
            Self::Down => "down",
            Self::Up => "up",
            Self::HalfUp => "nearest_up",
            Self::HalfDown => "nearest_down",
        }
    }
}

// Make the two tie policies explicit at both stages. A plain "nearest"
// is ambiguous, and cannot be accepted as evidence for one of them.
pub(super) fn rounding_choices() -> V {
    use Rounding::*;
    json!([Down.key(), Up.key(), HalfUp.key(), HalfDown.key(), ""])
}

// Reuse the same overflow-safe choices for repairs. Only offer alternatives
// for an exact, existing integer display expression.
#[cfg(target_os = "macos")]
pub(crate) fn display_alternatives(source: &str, call: &syn::ExprMethodCall) -> Option<Vec<V>> {
    use syn::{Expr, spanned::Spanned};
    if call.method != "to_string" || !call.args.is_empty() {
        return None;
    }
    let (value, divisor) = match &*call.receiver {
        Expr::MethodCall(m) if m.method == "div_ceil" && m.args.len() == 1 => {
            (&*m.receiver, &m.args[0])
        }
        Expr::Paren(p) => {
            let Expr::Binary(b) = &*p.expr else {
                return None;
            };
            if !matches!(b.op, syn::BinOp::Div(_)) {
                return None;
            }
            (&*b.left, &*b.right)
        }
        _ => return None,
    };
    if !matches!(value, Expr::Path(_))
        && !matches!(value, Expr::Field(f) if matches!(*f.base, Expr::Path(_)))
    {
        return None;
    }
    let before = source.get(call.span().byte_range())?;
    let name = source.get(value.span().byte_range())?;
    let divisor = source
        .get(divisor.span().byte_range())?
        .parse::<u64>()
        .ok()?;
    if divisor < 2
        || !divisor.is_multiple_of(2)
        || before.len() > 96
        || source.matches(before).count() != 1
    {
        return None;
    }
    let modes = [Rounding::Down, Rounding::Up, Rounding::HalfUp];
    let options = modes.map(|m| (m, m.formula(name, divisor)));
    if !options.iter().any(|(_, formula)| formula == before) {
        return None;
    }
    Some(
        options
            .into_iter()
            .filter(|(_, s)| s != before)
            .map(|(mode, after)| {
                // Show both sides of the next boundary to distinguish
                // ceil and nearest without relying on a model's arithmetic.
                let mut edit = json!({"rounding":mode.key(),"before":before,"after":after});
                if let Some(twice) = divisor.checked_mul(2) {
                    edit["examples"] = json!(
                        [divisor + 1, twice - 1]
                            .map(|n| format!("{n} -> {}", mode.apply(n, divisor)))
                    );
                }
                edit
            })
            .collect(),
    )
}

pub(super) enum Conversion<T = Plan> {
    Ask(String),
    Edit(T),
}

// One numeric result may have many expectations. Ask the agent to choose
// the conversion, but derive assertions from the old values, never from
// the new implementation or the output of a failed test.
pub(super) struct Plan {
    line: usize,
    expected: BTreeMap<String, String>,
    pub(super) rule: Rule,
}

pub(super) struct Rule {
    operand: String,
    divisor: u64,
    rounding: Rounding,
    examples: Vec<String>,
}

impl Rule {
    pub(super) fn select_total(&self, task: &str) -> (String, V) {
        let options = [
            Rounding::Down,
            Rounding::Up,
            Rounding::HalfUp,
            Rounding::HalfDown,
        ]
        .map(|r| (r.key(), r.formula(&self.operand, self.divisor)));
        let prompt = format!(
            "Choose the implementation key for conversion AFTER summing. Options (key, Rust): {}. down = round down / dolů, up = round up / nahoru, nearest_up = nearest with ties up / poloviny nahoru, nearest_down = nearest with ties down / poloviny dolů. OnZy updates and checks the tests. Return an empty key if unsupported. Task: {task}",
            json!(options)
        );
        (
            prompt,
            json!({"type":"object","properties":{"implementation":{"type":"string","enum":rounding_choices()}},"required":["implementation"],"additionalProperties":false}),
        )
    }

    pub(super) fn request(&self, task: &str) -> (String, V) {
        let options = [
            Rounding::Down,
            Rounding::Up,
            Rounding::HalfUp,
            Rounding::HalfDown,
        ]
        .map(|mode| mode.formula(&self.operand, self.divisor));
        let question = format!(
            "Select the Rust expression for the requested display conversion of the final total. OnZy handles the matching test changes, verification and saving separately. Original output: {}.to_string(). Divide by {} before formatting. Options for down (dolů), up (nahoru), nearest with ties up (poloviny nahoru), nearest with ties down (poloviny dolů), respectively: {}. Choose the exact expression. Return an empty formula only if the requested behavior is unsupported. Output JSON only. Task: {task}",
            self.operand,
            self.divisor,
            json!(options)
        );
        (
            question,
            json!({"type":"object","properties":{"formula":{"type":"string","enum":[options[0],options[1],options[2],options[3],""]}},"required":["formula"],"additionalProperties":false}),
        )
    }

    fn selected(&self, reply: &V) -> Result<String> {
        let formula = self.rounding.formula(&self.operand, self.divisor);
        if reply["formula"] != formula {
            return Err("The selected conversion does not match the requested rounding.".into());
        }
        Ok(formula)
    }
    pub(super) fn review(&self, name: &str, changes: &[&str]) -> ReviewCheck {
        ReviewCheck {
            question: format!(
                "Identify the rounding requested for {name}. Select down (dolů), up (nahoru), nearest_up (nearest, ties up, poloviny nahoru) or nearest_down (nearest, ties down, poloviny dolů). If unspecified or conflicting return an empty string. Corrections: {}",
                json!(changes)
            ),
            value: self.rounding.key().to_owned(),
            summary: format!("{name} · {}", self.examples.join(" · ")),
        }
    }
}

impl Plan {
    pub(super) fn patch(&self, reply: &V) -> Result<V> {
        let formula = self.rule.selected(reply)?;
        Ok(
            json!({"edits":[{"line":format!("L{}",self.line),"replacement":formula}],"expected":self.expected}),
        )
    }

    pub(super) fn check(&self, action: &V) -> Result<()> {
        for (id, value) in &self.expected {
            if action["expected"][id] != *value {
                return Err(format!(
                    "Preserve other outputs. After applying the conversion, {id} should be {value}."
                )
                .into());
            }
        }
        Ok(())
    }
}

fn has(text: &str, terms: &[&str]) -> bool {
    terms.iter().any(|term| text.contains(term))
}

// None means this is outside the narrow integer conversion path. Unknown
// decimal formats, fractions and multi-step rules stay with the agent.
fn policy(task: &str, changes: &[&str]) -> Option<Option<Rounding>> {
    let rules = std::iter::once(task)
        .chain(changes.iter().copied().rev())
        .map(str::to_lowercase)
        .collect::<Vec<_>>();
    if !rules.iter().any(|s| {
        has(
            s,
            &[
                "celé číslo",
                "celých minut",
                "celé minuty",
                "integer",
                "whole number",
                "whole minute",
                "whole second",
                "whole hour",
                "whole millisecond",
                "celé sekundy",
                "celé hodiny",
                "celé milisekundy",
            ],
        )
    }) {
        return None;
    }
    // Rounding each measurement separately can produce a different total.
    // A display-only edit is not sufficient for that requirement.
    if rules.iter().any(|text| {
        has(
            text,
            &[
                "each ",
                "per interval",
                "per measurement",
                "before summing",
                "každ",
                "jednotliv",
                "před sečtením",
                "před součtem",
            ],
        )
    }) {
        return None;
    }
    for text in rules {
        if has(
            &text,
            &[
                "decimal",
                "float",
                "fraction",
                "desetinn",
                "zlomek",
                "nezaokrouhl",
                "do not round",
                "don't round",
                "never round",
                "not round",
            ],
        ) {
            return None;
        }
        if has(&text, &["nearest", "nejbliž"]) {
            let up = has(
                &text,
                &[
                    "ties rounded up",
                    "ties up",
                    "half up",
                    "poloviny nahoru",
                    "půlky nahoru",
                ],
            );
            let down = has(
                &text,
                &[
                    "ties rounded down",
                    "ties down",
                    "half down",
                    "poloviny dolů",
                    "půlky dolů",
                ],
            );
            return Some(match (up, down) {
                (true, false) => Some(Rounding::HalfUp),
                (false, true) => Some(Rounding::HalfDown),
                _ => None,
            });
        }
        let down = has(
            &text,
            &[
                "round down",
                "rounded down",
                "rounding down",
                "zaokrouhli dolů",
                "zaokrouhluj dolů",
                "zaokrouhlení dolů",
            ],
        );
        let up = has(
            &text,
            &[
                "round up",
                "rounded up",
                "rounding up",
                "zaokrouhli nahoru",
                "zaokrouhluj nahoru",
                "zaokrouhlení nahoru",
            ],
        );
        match (down, up) {
            (true, false) => return Some(Some(Rounding::Down)),
            (false, true) => return Some(Some(Rounding::Up)),
            (true, true) => return Some(None),
            _ => {}
        }
    }
    Some(None)
}

fn clarify(sample: u64, divisor: u64) -> String {
    lang::trf(
        "Při převodu {} ÷ {} zůstává zbytek. Mám výsledek zaokrouhlit dolů, nahoru, nebo na nejbližší celé číslo? U poslední možnosti upřesni, jak zaokrouhlit poloviny. Zatím jsem nic nezměnil.",
        &[&sample, &divisor],
    )
}

pub(super) fn conversion(
    lines: &NamedLines<'_>,
    (old, new): (u64, u64),
    task: &str,
    changes: &[&str],
) -> Option<Conversion> {
    if old == 0 || new <= old || !new.is_multiple_of(old) {
        return None;
    }
    let divisor = new / old;
    let rounding = policy(task, changes)?;
    let mut expected = BTreeMap::new();
    let mut examples = Vec::new();
    let mut sample = None;
    for (i, range) in &lines.expectations {
        let mut literal = syn::parse_str::<syn::LitStr>(&lines.lines[i][range.clone()])
            .ok()?
            .value();
        if let Ok(value) = literal.parse::<u64>() {
            if !value.is_multiple_of(divisor) {
                sample.get_or_insert(value);
            }
            if let Some(mode) = rounding {
                literal = mode.apply(value, divisor).to_string();
                if !value.is_multiple_of(divisor) && examples.len() < 3 {
                    examples.push(format!("{value} ÷ {divisor} → {literal}"));
                }
            }
        }
        expected.insert(format!("L{i}"), literal);
    }
    let sample = sample?;
    let Some(rounding) = rounding else {
        return Some(Conversion::Ask(clarify(sample, divisor)));
    };
    // Do not compose another conversion over a previous formula. Limit the
    // short path to changes of display units alone, on a single counter.
    if changes.len() != 1
        || !divisor.is_multiple_of(2)
        || changes.iter().any(|rule| {
            has(
                &rule.to_lowercase(),
                &["replace ", "místo ", "rename ", "instead of "],
            )
        })
    {
        return None;
    }
    let mut operand = None;
    for (&line, text) in lines.lines.range(..lines.test_start) {
        let Some(value) = text.trim().strip_suffix(".to_string()") else {
            continue;
        };
        let expr = syn::parse_str::<syn::Expr>(value).ok()?;
        match expr {
            syn::Expr::Lit(_) => continue,
            syn::Expr::Path(_) => {}
            syn::Expr::Field(field) if matches!(*field.base, syn::Expr::Path(_)) => {}
            _ => return None,
        }
        if operand.replace((line, value.to_owned())).is_some() {
            return None;
        }
    }
    let (line, operand) = operand?;
    Some(Conversion::Edit(Plan {
        line,
        rule: Rule {
            operand,
            divisor,
            rounding,
            examples,
        },
        expected,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn counter() -> NamedLines<'static> {
        let lines = BTreeMap::from([
            (2, r#""BUSY".to_string()"#),
            (3, "self.counter.to_string()"),
            (6, r#"assert_eq!(q("LAG"), "BUSY");"#),
            (7, r#"assert_eq!(q("LAG"), "61");"#),
            (8, r#"assert_eq!(q("LAG"), "119");"#),
        ]);
        NamedLines {
            path: "src/lib.rs".into(),
            test_start: 5,
            expectations: lines
                .iter()
                .filter_map(|(&k, line)| Some((k, command_assertion(line, "LAG")?)))
                .collect(),
            lines,
        }
    }

    #[test]
    fn rounding_is_not_inferred_from_unrelated_or_ambiguous_instructions() {
        let source = counter();
        let change = ["Oprava LAG. Výstup v minutách, celé číslo."];
        for instruction in [
            "",
            "Round to the nearest minute.",
            "Round down or round up?",
            "Round to nearest, ties up or ties down?",
        ] {
            let Some(Conversion::Ask(question)) =
                conversion(&source, (1000, 60_000), instruction, &change)
            else {
                panic!("no clarification");
            };
            assert!(question.contains("61") && question.contains("60") && question.contains('?'));
        }
        assert!(conversion(&source, (60_000, 1000), "", &change).is_none());
        assert!(conversion(&source, (1000, 60_000), "Use a decimal.", &change).is_none());
        for request in [
            "Round down before summing.",
            "Zaokrouhli nahoru každé měření zvlášť.",
            "Never round down.",
        ] {
            assert!(conversion(&source, (1000, 60_000), request, &change).is_none());
        }
        assert!(conversion(&source, (1000, 60_000), "", &["Use minutes."]).is_none());
        let mut exact = counter();
        exact.lines.insert(7, r#"assert_eq!(q("LAG"), "60");"#);
        exact.lines.insert(8, r#"assert_eq!(q("LAG"), "120");"#);
        assert!(conversion(&exact, (1000, 60_000), "", &change).is_none());
        exact.lines.insert(7, r#"assert_eq!(q("LAG"), "61");"#);
        exact.lines.insert(3, "(self.counter / 60).to_string()");
        assert!(conversion(&exact, (1000, 60_000), "Round down.", &change).is_none());
    }

    #[test]
    fn rounded_edits_reference_original_cases_and_only_change_selected_outputs() -> Result<()> {
        let counter = counter();
        let change = ["Correction LAG. Return whole minutes as an integer."];
        for (request, first, second, formula) in [
            (
                "Zaokrouhli dolů.",
                "1",
                "1",
                "(self.counter / 60).to_string()",
            ),
            (
                "Round up.",
                "2",
                "2",
                "self.counter.div_ceil(60).to_string()",
            ),
            (
                "Round to the nearest minute, ties up.",
                "1",
                "2",
                "(self.counter / 30).div_ceil(2).to_string()",
            ),
            (
                "Na nejbližší, poloviny dolů.",
                "1",
                "2",
                "(self.counter.div_ceil(30) / 2).to_string()",
            ),
        ] {
            let Some(Conversion::Edit(plan)) =
                conversion(&counter, (1000, 60_000), request, &change)
            else {
                panic!("missing conversion")
            };
            let mut action = plan.patch(&json!({"formula":formula}))?;
            assert_eq!(
                action["expected"],
                json!({"L6":"BUSY","L7":first,"L8":second})
            );
            assert!(
                plan.patch(&json!({"formula":"self.counter.to_string()"}))
                    .is_err()
            );
            let mut wrong = action.clone();
            wrong["expected"]["L6"] = json!("0");
            assert!(plan.check(&wrong).is_err());
            plan.check(&action)?;
            counter.expand(&mut action)?;
            assert_eq!(list(&action["edits"]).len(), 3);
        }
        Ok(())
    }

    #[test]
    fn nearest_rounding_preserves_ties_and_does_not_overflow() {
        for d in [60u64, 1000, 60000, 3600000] {
            for n in [
                0,
                1,
                d / 2 - 1,
                d / 2,
                d / 2 + 1,
                d - 1,
                d,
                d + 1,
                d + d / 2,
                u64::MAX - 1,
                u64::MAX,
            ] {
                let expected = ((n as u128 + (d / 2) as u128) / d as u128) as u64;
                assert_eq!(Rounding::HalfUp.apply(n, d), expected);
                assert_eq!((n / (d / 2)).div_ceil(2), expected);
                let expected = ((n as u128 + (d / 2 - 1) as u128) / d as u128) as u64;
                assert_eq!(Rounding::HalfDown.apply(n, d), expected);
                assert_eq!(n.div_ceil(d / 2) / 2, expected);
            }
        }
    }
}
