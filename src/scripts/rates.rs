//! Two-step totals. Work in hundredths and basis points, so applying
//! the rate produces millionths exactly, with no floating-point rounding.
use super::*;
use std::{io::BufRead, sync::atomic::AtomicBool};

pub(super) const ITEMS: &[Operation] = &[
    tool!(
        "collect-rate",
        "Připrav sazbu a součet částek v setinách",
        "12.5%\n15 9",
        "1250 2400",
        |s| {
            let input = parse(s).ok_or(tr("Neplatná hodnota."))?;
            Ok(format!("{} {}", input.bps, input.cents))
        }
    ),
    tool!(
        "remaining-rate",
        "Nahraď sazbu v setinách procenta doplňkem do sta procent",
        "1250 2400",
        "8750 2400",
        |s| {
            let (rate, cents) = pair(s, 10000)?;
            Ok(format!("{} {cents}", 10_000 - rate))
        }
    ),
    tool!(
        "apply-rate",
        "Uplatni sazbu v setinách procenta na částku v setinách",
        "1250 2400",
        "3",
        |s| {
            let (rate, cents) = pair(s, 10000)?;
            Ok(engine::format_micros(
                rate.checked_mul(cents)
                    .ok_or(tr("Překročen limit skriptu."))?,
            ))
        }
    ),
    tool!(
        "discounted-base",
        "Připrav sazbu daně v setinách procenta a částku po slevě v miliontinách",
        "15% 21%\n35 5",
        "2100 34000000",
        |s| reduce(s.as_bytes(), true, &AtomicBool::new(false))
    ),
    tool!(
        "include-base",
        "Přičti k sazbě v setinách procenta sto procent pro výpočet ceny s daní",
        "2100 34000000",
        "12100 34000000",
        |s| {
            let (rate, base) = pair(s, 10000)?;
            Ok(format!("{} {base}", 10_000 + rate))
        }
    ),
    tool!(
        "rate-rounded",
        "Uplatni sazbu na miliontiny a zaokrouhli výsledek na setiny, poloviny od nuly",
        "12100 34000000",
        "41.14",
        |s| {
            let (rate, base) = pair(s, 20000)?;
            // 1e6 units per amount and 1e4 per rate -> 1e8 per cent.
            // Keep the signed remainder so ties round away from zero even
            // on credit notes. Only the final amount is rounded.
            let value = rate
                .checked_mul(base)
                .ok_or(tr("Překročen limit skriptu."))?;
            let mut cents = value / 100_000_000;
            if (value % 100_000_000).abs() >= 50_000_000 {
                cents += value.signum();
            }
            Ok(engine::format_micros(cents * 10_000))
        }
    ),
];

fn pair(input: &str, max_rate: i128) -> Result<(i128, i128)> {
    let (a, b) = input.split_once(' ').ok_or(tr("Neplatná hodnota."))?;
    let rate = a.parse()?;
    if !(0..=max_rate).contains(&rate) {
        return Err(tr("Neplatná hodnota.").into());
    }
    Ok((rate, b.parse()?))
}

struct Input {
    key: Option<&'static str>,
    bps: i128,
    cents: i128,
}
// Parse the two decimal places directly. Avoid allocating a normalized
// string per row and reject ambiguous thousands separators or exponents.
pub(super) fn hundredths(word: &str) -> Option<i128> {
    let (digits, sign) = word.strip_prefix('-').map_or((word, 1), |abs| (abs, -1));
    let (whole, fraction) = match digits.split_once(['.', ',']) {
        None => (digits, 0),
        Some((whole, raw)) => {
            if !(1..=2).contains(&raw.len()) || !raw.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            (
                whole,
                raw.parse::<i128>().ok()? * if raw.len() == 1 { 10 } else { 1 },
            )
        }
    };
    if !whole.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let cents = whole
        .parse::<i128>()
        .ok()?
        .checked_mul(100)?
        .checked_add(fraction)?;
    // The following percentage operation uses millionths.
    cents.checked_mul(10_000)?;
    Some(sign * cents)
}

pub(super) fn rate(text: &str) -> Option<i128> {
    let n = hundredths(text.trim().strip_suffix('%')?.trim())?;
    (0..=10_000).contains(&n).then_some(n)
}

// Do not round individual lines, materialize the full attachment or strip
// a second BOM. The rest of the validated recipe operates on a single pair.
pub(super) fn reduce(mut reader: impl BufRead, dual: bool, stop: &AtomicBool) -> Result<String> {
    let invalid = || tr("Neplatná hodnota.");
    let mut line = String::new();
    let mut first = true;
    let (discount, tax) = loop {
        bulk::check(stop)?;
        line.clear();
        if reader.read_line(&mut line)? == 0 {
            return Err(invalid().into());
        }
        let header = if first {
            data::without_bom(&line)
        } else {
            &line
        };
        first = false;
        if header.trim().is_empty() {
            continue;
        }
        if !dual {
            break (rate(header).ok_or_else(invalid)?, None);
        }
        let (one, two) = header.split_at(header.find('%').ok_or_else(invalid)? + 1);
        if !two.starts_with(char::is_whitespace) {
            return Err(invalid().into());
        }
        break (
            rate(one).ok_or_else(invalid)?,
            Some(rate(two).ok_or_else(invalid)?),
        );
    };
    let mut cents = None;
    loop {
        bulk::check(stop)?;
        line.clear();
        if reader.read_line(&mut line)? == 0 {
            break;
        }
        for (i, word) in line.split_whitespace().enumerate() {
            if i > 0 && i % 4096 == 0 {
                bulk::check(stop)?;
            }
            cents = Some(
                cents
                    .unwrap_or(0i128)
                    .checked_add(hundredths(word).ok_or_else(invalid)?)
                    .ok_or_else(invalid)?,
            );
        }
    }
    let cents = cents.ok_or_else(invalid)?;
    cents.checked_mul(10_000).ok_or_else(invalid)?;
    Ok(match tax {
        Some(tax) => format!("{tax} {}", cents * (10_000 - discount)),
        None => format!("{discount} {cents}"),
    })
}

fn parse(text: &str) -> Option<Input> {
    let text = data::without_bom(text);
    let (first, rest) = text.trim().split_once('\n')?;
    let first = first.trim();
    let (key, rate, amounts) = if let Some(rate) = first.strip_suffix('%') {
        (None, rate.trim(), rest)
    } else {
        let mut lines = text.trim().lines().map(str::trim);
        let mut sum = lines.next()?;
        if matches!(
            crate::routing::instruction_lower(sum).as_str(),
            "tasks:" | "úkoly:" | "prikazy:" | "příkazy:"
        ) {
            sum = lines.next()?;
        }
        let second = lines.next()?;
        if lines.next().is_some() || second.len() > 256 {
            return None;
        }
        let (sum, second) = [
            ("- ", "- "),
            ("* ", "* "),
            ("• ", "• "),
            ("1. ", "2. "),
            ("1) ", "2) "),
        ]
        .into_iter()
        .find_map(|(a, b)| Some((sum.strip_prefix(a)?, second.strip_prefix(b)?)))?;
        let amounts = sum.trim_start().strip_prefix("/sum:")?;
        // The second instruction is deliberately a closed grammar. Anything
        // asking for both outputs, rounding, tax or another step stays with AI.
        let second = crate::routing::instruction_lower(
            &second.split_whitespace().collect::<Vec<_>>().join(" "),
        );
        let second = second.strip_suffix('.').unwrap_or(&second);
        let (kind, rate) = if let Some(rule) = second.strip_suffix(". return only the final number")
        {
            if let Some(rate) = rule.strip_prefix("calculate ") {
                (
                    "total-share",
                    rate.strip_suffix(" of that total")
                        .or_else(|| rate.strip_suffix(" of that amount"))?,
                )
            } else {
                let rate = rule.strip_prefix("apply a ")?;
                (
                    "total-discount",
                    rate.strip_suffix(" discount to that amount")
                        .or_else(|| rate.strip_suffix(" discount to that total"))?,
                )
            }
        } else {
            let rule = second.strip_suffix(". vrať pouze výsledné číslo")?;
            let rest = rule
                .strip_prefix("z toho ")
                .or_else(|| rule.strip_prefix("z této částky "))?
                .trim_start();
            if let Some(rate) = rest.strip_prefix("odečti ") {
                ("total-discount", rate)
            } else {
                (
                    "total-share",
                    rest.strip_prefix("spočítej ")
                        .or_else(|| rest.strip_prefix("vypočítej "))?,
                )
            }
        };
        let bps = hundredths(rate.strip_suffix('%')?.trim())?;
        return build(Some(kind), bps, amounts);
    };
    build(key, hundredths(rate)?, amounts)
}

fn build(key: Option<&'static str>, bps: i128, values: &str) -> Option<Input> {
    if !(0..=10000).contains(&bps) || values.trim().is_empty() {
        return None;
    }
    let cents = values
        .split_whitespace()
        .try_fold(0i128, |acc, value| acc.checked_add(hundredths(value)?))?;
    cents.checked_mul(10_000)?;
    Some(Input { key, bps, cents })
}

pub(super) fn linked(text: &str) -> Option<&'static str> {
    if text.len() > MAX || !text.contains("/sum:") {
        return None;
    }
    parse(text)?.key
}

#[test]
fn closed_rate_requests_require_a_complete_dependency() -> Result<()> {
    for (task, expected) in [
        (
            "Úkoly:\n- /sum: 39 61\n- Z   toho odečti 22,5 %. Vrať pouze výsledné číslo.",
            "77.5",
        ),
        (
            "Tasks:\n1) /sum: 16 84\n2) Calculate 0.01% of that total. Return only the final number.",
            "0.01",
        ),
        (
            "* /sum: -100 66\n* Apply a 50% discount to that amount. Return only the final number.",
            "-17",
        ),
    ] {
        let key = linked(task).unwrap();
        let decomposed = task.nfd().collect::<String>();
        assert_eq!(linked(&decomposed), Some(key));
        assert_eq!(run(&[key.to_owned()], &decomposed)?, expected);
        assert_eq!(run(&[key.to_owned()], task)?, expected);
        assert!(crate::parallel::parts(task).is_none());
        assert!(!accepts(task, false));
    }
    for task in [
        "Translate:\n- /sum: 12 13\n- Calculate 50% of that total. Return only the final number.",
        "- /sum: 12 13\n- Calculate 50% of that total. Return both values.",
        "- /sum: 12 13\n- Apply a 3% discount to that amount. Return only the final number.\n- Double it.",
        "- /sum: 12 13\n- Z této částky vypočítej 2 % a DPH. Vrať pouze výsledné číslo.",
        "- /sum: 12 13\n- Z\ttoho stanov průměr.",
        "- /sum: 12 USD 13 EUR\n- Calculate 8% of that total. Return only the final number.",
    ] {
        assert!(linked(task).is_none(), "{task}");
        assert!(crate::parallel::parts(task).is_none(), "{task}");
    }
    assert!(
        crate::parallel::parts("- /sum: 1 5\n- 150 kusů,  z  toho  7 vadných. Kolik je v pořádku?")
            .is_some()
    );
    Ok(())
}

#[test]
fn discounted_totals_round_only_once_and_reject_invalid_pairs() -> Result<()> {
    for (input, total, tax) in [
        ("50% 0%\n-1.01", "-0.51", "0"),
        ("50% 0%\n1.01", "0.51", "0"),
        ("12,5 % 14 %\r\n0,04", "0.04", "0"),
        ("0% 50%\n-0.01", "-0.02", "-0.01"),
        ("100% 100%\n30 40", "0", "0"),
        ("0% 100%\n30 40", "140", "70"),
    ] {
        for (op, expected) in [("discount-tax", total), ("tax-only", tax)] {
            assert_eq!(run(&[op.to_owned()], input)?, expected);
        }
    }
    for bad in [
        "12%21%\n10",
        "3% 20% 5%\n1",
        "1% -2%\n7",
        "2% 5%\n1 USD",
        "0% 100%\n999999999999999999999999999999",
    ] {
        assert!(run(&["discount-tax".to_owned()], bad).is_err(), "{bad}");
    }
    assert!(run(&["apply-rate".to_owned()], "10001 32").is_err());
    assert!(run(&["rate-rounded".to_owned()], "20001 32").is_err());
    assert!(
        run(
            &["rate-rounded".to_owned()],
            &format!("10000 {}", i128::MIN)
        )
        .is_err()
    );
    Ok(())
}

#[test]
fn hundredths_match_fixed_point_for_signed_values() {
    for case in [
        "-3,50",
        "1.1",
        "0.01",
        "00",
        "-0.00",
        "123456789012345.79",
        "-20",
        "0,0",
        "00003.4",
    ] {
        assert_eq!(
            hundredths(case),
            range::quantity(case, "%").map(|(_, n)| n / 10_000),
            "{case}"
        );
    }
    for case in [
        "-", "", "1.0.0", "9,8,7", ".01", "2.", "1,", "2,+1", "+2", "2.1e2", "1.222", "1 23",
        "-+3", "--4", "١.٢", "3.四",
    ] {
        assert!(hundredths(case).is_none(), "{case}");
    }
}
