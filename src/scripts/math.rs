use super::*;

pub(super) fn decimal(n: f64) -> Result<String> {
    if !n.is_finite() {
        return Err(tr("Neplatný číselný výsledek.").into());
    }
    if n == 0. {
        return Ok("0".into());
    }
    if n.abs() < 1e-9 || n.abs() > 1e15 {
        return Ok(n.to_string());
    }
    Ok(format!("{n:.10}")
        .trim_end_matches('0')
        .trim_end_matches('.')
        .into())
}
pub(super) fn real(x: &str) -> Result<f64> {
    let f = x.trim().replace(',', ".").parse::<f64>()?;
    if !f.is_finite() {
        return Err(tr("Neplatná hodnota.").into());
    }
    Ok(f)
}
fn pair(s: &str, f: fn(f64, f64) -> f64) -> Result<String> {
    let mut it = s.split_whitespace();
    let (Some(a), Some(b), None) = (it.next(), it.next(), it.next()) else {
        return Err(tr("Zadejte dvě čísla oddělená mezerou.").into());
    };
    decimal(f(real(a)?, real(b)?))
}
fn pos(s: &str) -> Result<u64> {
    Ok(s.trim().parse()?)
}
fn gcd(mut a: u64, mut b: u64) -> u64 {
    while b != 0 {
        (a, b) = (b, a % b)
    }
    a
}
fn base(s: &str, radix: u32) -> Result<String> {
    Ok(u128::from_str_radix(s.trim(), radix)?.to_string())
}

pub(super) const ITEMS: &[Operation] = &[
    tool!(
        "min",
        "Najdi nejmenší celé číslo",
        "9 3 -5",
        "-5",
        |s| Ok(numbers(s)?.into_iter().min().unwrap().to_string())
    ),
    tool!(
        "max",
        "Najdi největší celé číslo",
        "9 3 -5",
        "9",
        |s| Ok(numbers(s)?.into_iter().max().unwrap().to_string())
    ),
    tool!(
        "range",
        "Vypočítej rozpětí celých čísel",
        "9 3 -5",
        "14",
        |s| {
            let v = numbers(s)?;
            Ok(v.iter()
                .max()
                .unwrap()
                .abs_diff(*v.iter().min().unwrap())
                .to_string())
        }
    ),
    tool!(
        "mean",
        "Spočítej průměr celých čísel",
        "1 2 3 4",
        "2.5",
        |s| {
            let v = numbers(s)?;
            decimal(v.iter().map(|n| i128::from(*n)).sum::<i128>() as f64 / v.len() as f64)
        }
    ),
    tool!(
        "median",
        "Najdi medián celých čísel",
        "7 1 4 2",
        "3",
        |s| {
            let mut v = numbers(s)?;
            v.sort_unstable();
            let sum = i128::from(v[(v.len() - 1) / 2]) + i128::from(v[v.len() / 2]);
            Ok(format!(
                "{}{}{}",
                if sum < 0 { "-" } else { "" },
                sum.abs() / 2,
                if sum % 2 != 0 { ".5" } else { "" }
            ))
        }
    ),
    tool!(
        "mode",
        "Najdi nejčastější celá čísla",
        "2 2 1 3 3",
        "2 3",
        |s| {
            let mut freq = std::collections::BTreeMap::new();
            for n in numbers(s)? {
                *freq.entry(n).or_insert(0usize) += 1
            }
            let max = *freq.values().max().unwrap();
            Ok(freq
                .into_iter()
                .filter(|(_, count)| *count == max)
                .map(|(n, _)| n.to_string())
                .collect::<Vec<_>>()
                .join(" "))
        }
    ),
    tool!("product", "Vynásob celá čísla", "2 3 -4", "-24", |s| Ok(
        numbers(s)?
            .into_iter()
            .map(i128::from)
            .try_fold(1i128, i128::checked_mul)
            .ok_or(tr("Neplatný číselný výsledek."))?
            .to_string()
    )),
    tool!(
        "running-sum",
        "Vypočítej průběžné součty celých čísel",
        "4 -2 5",
        "4 2 7",
        |s| {
            let mut total = 0i128;
            Ok(numbers(s)?
                .into_iter()
                .map(|n| {
                    total += i128::from(n);
                    total.to_string()
                })
                .collect::<Vec<_>>()
                .join(" "))
        }
    ),
    tool!(
        "gcd",
        "Najdi největší společný dělitel",
        "12 18 42",
        "6",
        |s| Ok(numbers(s)?
            .into_iter()
            .map(i64::unsigned_abs)
            .fold(0, gcd)
            .to_string())
    ),
    tool!(
        "lcm",
        "Najdi nejmenší společný násobek",
        "12 18",
        "36",
        |s| {
            let v = numbers(s)?;
            if v.contains(&0) {
                return Ok("0".into());
            }
            Ok(v.into_iter()
                .map(i64::unsigned_abs)
                .try_fold(1u64, |a, n| (a / gcd(a, n)).checked_mul(n))
                .ok_or(tr("Neplatný číselný výsledek."))?
                .to_string())
        }
    ),
    tool!(
        "percent",
        "Vypočítej procenta ze základu (procenta základ)",
        "15 200",
        "30",
        |s| pair(s, |p, n| p / 100. * n)
    ),
    tool!(
        "share",
        "Vyjádři podíl v procentech (část celek)",
        "30 200",
        "15",
        |s| pair(s, |p, n| p / n * 100.)
    ),
    tool!(
        "change",
        "Vypočítej procentní změnu (původní nová)",
        "80 100",
        "25",
        |s| pair(s, |a, b| (b - a) / a * 100.)
    ),
    tool!(
        "discount",
        "Vypočítej cenu po slevě (cena procenta)",
        "800 25",
        "600",
        |s| pair(s, |n, p| n * (1. - p / 100.))
    ),
    tool!(
        "gross",
        "Přičti procentní přirážku (základ procenta)",
        "100 21",
        "121",
        |s| pair(s, |n, p| n * (1. + p / 100.))
    ),
    tool!(
        "net",
        "Odstraň procentní přirážku (celkem procenta)",
        "121 21",
        "100",
        |s| pair(s, |n, p| n / (1. + p / 100.))
    ),
    tool!("sqrt", "Vypočítej druhou odmocninu", "144", "12", |s| {
        decimal(real(s)?.sqrt())
    }),
    tool!(
        "hypot",
        "Vypočítej přeponu ze dvou odvěsen",
        "3 4",
        "5",
        |s| pair(s, f64::hypot)
    ),
    tool!(
        "factorial",
        "Vypočítej faktoriál od 0 do 34",
        "6",
        "720",
        |s| {
            let n = pos(s)?;
            if n > 34 {
                return Err(tr("Neplatná hodnota.").into());
            }
            Ok((1..=n).map(u128::from).product::<u128>().to_string())
        }
    ),
    tool!(
        "binary",
        "Převeď nezáporné číslo do dvojkové soustavy",
        "42",
        "101010",
        |s| Ok(format!("{:b}", s.trim().parse::<u128>()?))
    ),
    tool!(
        "from-binary",
        "Převeď dvojkové číslo na desítkové",
        "101010",
        "42",
        |s| base(s, 2)
    ),
    tool!(
        "hex",
        "Převeď celé nezáporné číslo na hexadecimální",
        "255",
        "FF",
        |s| Ok(format!("{:X}", s.trim().parse::<u128>()?))
    ),
    tool!(
        "from-hex",
        "Převeď hexadecimální číslo na desítkové",
        "FF",
        "255",
        |s| base(s, 16)
    ),
];
