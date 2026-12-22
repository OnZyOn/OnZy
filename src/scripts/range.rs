//! Exact, inclusive checks for measured values. Never infer units or a missing bound.
use super::without_accents;

pub(super) fn quantity(value: &str, unit: &str) -> Option<(&'static str, i128)> {
    let (dimension, scale): (_, i128) = match unit {
        "mg" => ("mass", 1),
        "g" => ("mass", 1000),
        "kg" => ("mass", 1_000_000),
        "mm" => ("length", 1),
        "cm" => ("length", 10),
        "m" => ("length", 1000),
        "km" => ("length", 1_000_000),
        "°c" => ("celsius", 1),
        "°f" => ("fahrenheit", 1),
        "ml" => ("volume", 1),
        "l" => ("volume", 1000),
        "ms" => ("time", 1),
        "s" => ("time", 1000),
        "min" => ("time", 60000),
        "h" => ("time", 3600000),
        "%" => ("percent", 1),
        _ => return None,
    };
    let value = value
        .strip_prefix('-')
        .map_or((value, 1), |rest| (rest, -1));
    let (whole, frac) = value.0.split_once(['.', ',']).unwrap_or((value.0, ""));
    if whole.is_empty()
        || frac.len() > 6
        || !whole
            .bytes()
            .chain(frac.bytes())
            .all(|b| b.is_ascii_digit())
        || value.0.ends_with(['.', ','])
    {
        return None;
    }
    let amount = format!("{whole}{frac}")
        .parse::<i128>()
        .ok()?
        .checked_mul(10_i128.pow(6 - frac.len() as u32))?
        .checked_mul(scale)?;
    Some((dimension, amount * value.1))
}

pub(super) fn evaluate(input: &str) -> Option<&str> {
    if input.len() > 512 {
        return None;
    }
    let (bounds, rest) = input.split_once(". ")?;
    let (measured, labels) = rest.split_once(". ")?;
    let bounds = without_accents(&bounds.to_lowercase());
    let measured = without_accents(&measured.to_lowercase());
    let bounds = bounds.split_whitespace().collect::<Vec<_>>();
    let measured = measured.split_whitespace().collect::<Vec<_>>();
    let (lo, hi, unit) = match bounds.as_slice() {
        [
            "prijatelna" | "povolena",
            "hmotnost" | "teplota" | "delka" | "hodnota",
            "je",
            lo,
            "az",
            hi,
            unit,
            "vcetne",
        ]
        | ["rozsah", lo, "az", hi, unit, "vcetne"]
        | ["range", lo, "to", hi, unit, "inclusive"] => (*lo, *hi, *unit),
        _ => return None,
    };
    let ["namereno" | "measured", actual, observed_unit] = measured.as_slice() else {
        return None;
    };
    let (dimension, low) = quantity(lo, unit)?;
    let (_, high) = quantity(hi, unit)?;
    let (actual_dimension, value) = quantity(actual, observed_unit)?;
    let compatible = match bounds[1] {
        "teplota" => matches!(dimension, "celsius" | "fahrenheit"),
        "hmotnost" => dimension == "mass",
        "delka" => dimension == "length",
        _ => true,
    };
    if !compatible || dimension != actual_dimension || low > high {
        return None;
    }
    let labels = labels.trim_end_matches('.');
    let codes = labels
        .strip_prefix("Při shodě vrať ")
        .and_then(|s| {
            s.strip_suffix(". Vrať pouze kód")
                .unwrap_or(s)
                .split_once(", jinak ")
        })
        .or_else(|| {
            labels
                .strip_prefix("If in range return ")?
                .split_once(", otherwise ")
        })?;
    if ![codes.0, codes.1].iter().all(|v| {
        !v.is_empty() && v.len() <= 24 && v.bytes().all(|b| b.is_ascii_uppercase() || b == b'_')
    }) {
        return None;
    }
    Some(if (low..=high).contains(&value) {
        codes.0
    } else {
        codes.1
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn units_must_agree_with_the_quantity() {
        for text in [
            "Povolená teplota je 1 až 2 kg včetně. Naměřeno 3 kg. Při shodě vrať OK, jinak STOP.",
            "Přijatelná délka je 1 až 3 °C včetně. Naměřeno 2 °C. Při shodě vrať OK, jinak STOP.",
        ] {
            assert!(evaluate(text).is_none())
        }
    }

    #[test]
    fn exact_boundaries_and_dimensions() {
        let check = |v: &str| {
            evaluate(&format!(
                "Rozsah 0,25 až 1.5 kg včetně. Naměřeno {v}. Při shodě vrať OK, jinak STOP."
            ))
            .map(String::from)
        };
        for v in ["250 g", "1500000 mg", "0.25 kg"] {
            assert_eq!(check(v).as_deref(), Some("OK"))
        }
        for v in ["249.999999 g", "1500.000001 g", "-1 g"] {
            assert_eq!(check(v).as_deref(), Some("STOP"))
        }
        for v in ["250 ml", "500", "3e2 g", "NaN g", "500 g plus 1", "1. kg"] {
            assert!(check(v).is_none())
        }
        assert_eq!(
            evaluate(
                "Range -8 to -2 °C inclusive. Measured -2 °C. If in range return YES, otherwise NO."
            ),
            Some("YES")
        );
        assert!(
            evaluate("Rozsah 4 až 1 m včetně. Naměřeno 3 m. Při shodě vrať OK, jinak STOP.")
                .is_none()
        );
    }
}
