//! Closed two-label rules. Only match the full request, including the
//! requested output. Any extra condition is for the regular model route.
use crate::routing::{counted_part, label_choices};

pub(super) fn answer(task: &str) -> Option<&str> {
    if task.contains(['\n', '\r']) {
        return None;
    }
    let labels = label_choices(task)?;
    let task = task.trim();
    let lower = crate::routing::instruction_lower(task.strip_suffix('.').unwrap_or(task));
    let (prefix, cz) = if let Some(text) = lower.strip_suffix(". vrať pouze kód") {
        (text, true)
    } else {
        (lower.strip_suffix(". return only the code")?, false)
    };
    let suffix = if cz {
        format!(" vrať {}, jinak {}", labels[0], labels[1])
    } else {
        format!(" return {}, otherwise {}", labels[0], labels[1])
    }
    .to_lowercase();
    let rule = prefix.strip_suffix(&suffix)?;
    let (facts, test) = if cz {
        rule.strip_suffix(',')?.split_once(". pokud ")?
    } else {
        rule.split_once(". if ")?
    };
    let (condition, limit) = test.rsplit_once(if cz {
        " přesáhne "
    } else if test.ends_with('%') {
        " exceed "
    } else {
        " exceeds "
    })?;
    let applies = if let Some(percent) = limit.strip_suffix('%') {
        let percent = percent.trim().parse::<u64>().ok()?;
        if percent > 100 || condition != if cz { "podíl vad" } else { "defects" } {
            return None;
        }
        let (counts, aux) = facts
            .split_once(". ")
            .map_or((facts, None), |(a, b)| (a, Some(b)));
        if let Some(extra) = aux {
            let t = extra.split_whitespace().collect::<Vec<_>>();
            match t.as_slice() {
                ["zpoždění" | "delay", n, "h" | "min" | "s"]
                | ["truck", "delay", n, "h" | "min" | "s"] => {
                    n.parse::<u64>().ok()?;
                }
                _ => return None,
            }
        }
        let counts = counts
            .strip_prefix("v dodávce je ")
            .or_else(|| counts.strip_prefix("batch has "))
            .unwrap_or(counts);
        let tokens = counts
            .split_whitespace()
            .map(|s| s.strip_suffix(',').unwrap_or(s))
            .collect::<Vec<_>>();
        match tokens.as_slice() {
            [_, _, "z", "toho", _, "vadné" | "vadných"] if cz => {}
            [_, _, "with", _, "defects" | "defective"] if !cz => {}
            _ => return None,
        }
        let (total, part) = counted_part(&tokens)?;
        u128::from(part) * 100 > u128::from(total) * u128::from(percent)
    } else {
        state_and_measure(facts, condition, limit, cz)?
    };
    Some(labels[usize::from(!applies)])
}

// A binary state combined with a measurement in the same unit. Both
// subject names must match, even if the labels happen to be familiar.
fn state_and_measure(facts: &str, test: &str, limit: &str, cz: bool) -> Option<bool> {
    let (state, measurement) = facts.split_once(", ")?;
    let (name, value) = state.split_once(' ')?;
    let (key, amount) = measurement.split_once(' ')?;
    let (n, unit) = amount.split_once(' ')?;
    let (bound, unit2) = limit.split_once(' ')?;
    if unit != unit2
        || !matches!(
            unit,
            "h" | "min" | "s" | "ms" | "kg" | "g" | "mm" | "cm" | "m"
        )
    {
        return None;
    }
    let above = n.parse::<u64>().ok()? > bound.parse::<u64>().ok()?;
    let clause = test.strip_suffix(key)?.strip_suffix(' ')?;
    let (lhs, either) = if let Some(lhs) = clause.strip_suffix(if cz { " nebo" } else { " or" }) {
        (lhs, true)
    } else {
        (clause.strip_suffix(if cz { " a" } else { " and" })?, false)
    };
    let target = if cz {
        lhs.strip_prefix("je ")?
            .strip_prefix(name)?
            .strip_prefix(' ')?
    } else {
        lhs.strip_prefix("the ")?
            .strip_prefix(name)?
            .strip_prefix(" is ")?
    };
    let same = match (value, target) {
        ("intact", "broken")
        | ("broken", "intact")
        | ("open", "closed")
        | ("closed", "open")
        | ("porušená", "neporušená")
        | ("neporušená", "porušená")
        | ("otevřená", "zavřená")
        | ("zavřená", "otevřená") => false,
        (a, b) if a == b && !a.is_empty() && a.chars().all(char::is_alphabetic) => true,
        _ => return None,
    };
    Some(if either { same || above } else { same && above })
}

#[test]
fn validate_units_names_and_strict_bounds() {
    for (q, want) in [
        (
            "600 items with 18 defects. If defects exceed 3% return A1, otherwise B2. Return only the code.",
            "B2",
        ),
        (
            "500 ks, z toho 11 vadných. Pokud podíl vad přesáhne 2 %, vrať ODESLAT, jinak DRŽ. Vrať pouze kód.",
            "",
        ),
        (
            "500 ks, z toho 11 vadných. Pokud podíl vad přesáhne 2 %, vrať ODESLAT, jinak STOP. Vrať pouze kód.",
            "ODESLAT",
        ),
        (
            "Door open, weight 7 kg. If the door is closed or weight exceeds 6 kg return NO, otherwise YES. Return only the code.",
            "NO",
        ),
        (
            "Door open, weight 7 kg. If the door is closed and weight exceeds 6 kg return NO, otherwise YES. Return only the code.",
            "YES",
        ),
        (
            "Door open, weight 7 g. If the door is open or weight exceeds 6 kg return NO, otherwise YES. Return only the code.",
            "",
        ),
        (
            "Door open, weight 7 g. If the gate is open or weight exceeds 6 g return NO, otherwise YES. Return only the code.",
            "",
        ),
        (
            "600 items with 18 defects. If defects exceed 3% and price exceeds 1 return A1, otherwise B2. Return only the code.",
            "",
        ),
        (
            "0 items with 0 defects. If defects exceed 3% return A1, otherwise B2. Return only the code.",
            "",
        ),
        (
            "Explain 600 items with 18 defects. If defects exceed 3% return A1, otherwise B2. Return only the code.",
            "",
        ),
    ] {
        assert_eq!(answer(q).unwrap_or_default(), want, "{q}");
        use unicode_normalization::UnicodeNormalization;
        assert_eq!(
            answer(&q.nfd().collect::<String>()).unwrap_or_default(),
            want
        );
    }
}
