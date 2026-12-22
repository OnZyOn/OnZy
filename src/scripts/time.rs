use super::*;

use chrono::{DateTime, Datelike, Days, NaiveDate, Utc};
fn date(s: &str) -> Result<NaiveDate> {
    let s = s.trim();
    Ok(NaiveDate::parse_from_str(s, "%Y-%m-%d")
        .or_else(|_| NaiveDate::parse_from_str(s, "%d.%m.%Y"))?)
}
fn iso(n: Option<NaiveDate>) -> Result<String> {
    Ok(n.ok_or(tr("Neplatná hodnota."))?.to_string())
}
fn shift(s: &str, count: i64) -> Result<String> {
    let d = date(s)?;
    let delta = Days::new(count.unsigned_abs());
    iso(if count >= 0 {
        d.checked_add_days(delta)
    } else {
        d.checked_sub_days(delta)
    })
}
fn two(s: &str) -> Result<(&str, &str)> {
    s.trim()
        .split_once(char::is_whitespace)
        .ok_or_else(|| tr("Neplatná hodnota.").into())
}
fn month_end(s: &str) -> Result<NaiveDate> {
    date(s)?
        .with_day(1)
        .and_then(|d| d.checked_add_months(chrono::Months::new(1)))
        .and_then(|d| d.pred_opt())
        .ok_or_else(|| tr("Neplatná hodnota.").into())
}

pub(super) const ITEMS: &[Operation] = &[
    tool!(
        "iso-date",
        "Převeď datum D.M.RRRR na ISO",
        "2.3.2024",
        "2024-03-02",
        |s| Ok(date(s)?.to_string())
    ),
    tool!(
        "cz-date",
        "Převeď ISO datum na české datum",
        "2024-03-02",
        "2. 3. 2024",
        |s| Ok(date(s)?.format("%-d. %-m. %Y").to_string())
    ),
    tool!(
        "weekday",
        "Zjisti den týdne z ISO data (pondělí je 1)",
        "2024-01-01",
        "1",
        |s| Ok(date(s)?.weekday().number_from_monday().to_string())
    ),
    tool!(
        "week",
        "Zjisti ISO týden a rok",
        "2021-01-01",
        "2020-W53",
        |s| Ok(date(s)?.format("%G-W%V").to_string())
    ),
    tool!(
        "ordinal",
        "Zjisti pořadí dne v roce",
        "2024-03-01",
        "61",
        |s| Ok(date(s)?.ordinal().to_string())
    ),
    tool!(
        "quarter",
        "Zjisti čtvrtletí z data",
        "2024-11-30",
        "Q4",
        |s| Ok(format!("Q{}", date(s)?.month0() / 3 + 1))
    ),
    tool!(
        "month-end",
        "Zjisti poslední den měsíce z data",
        "2024-02-05",
        "2024-02-29",
        |s| Ok(month_end(s)?.to_string())
    ),
    tool!(
        "week-start",
        "Najdi pondělí daného týdne",
        "2024-03-03",
        "2024-02-26",
        |s| shift(s, -i64::from(date(s)?.weekday().num_days_from_monday()))
    ),
    tool!(
        "days-between",
        "Spočítej rozdíl dní mezi dvěma ISO daty",
        "2024-02-28 2024-03-01",
        "2",
        |s| {
            let (a, b) = two(s)?;
            Ok((date(b)? - date(a)?).num_days().to_string())
        }
    ),
    tool!(
        "add-days",
        "Přičti dny k datu (ISO datum počet)",
        "2024-03-01 -1",
        "2024-02-29",
        |s| {
            let (a, b) = two(s)?;
            shift(a, b.trim().parse()?)
        }
    ),
    tool!(
        "unix",
        "Převeď čas RFC 3339 na unixové sekundy",
        "1970-01-01T01:00:00+01:00",
        "0",
        |s| Ok(DateTime::parse_from_rfc3339(s.trim())?
            .timestamp()
            .to_string())
    ),
    tool!(
        "from-unix",
        "Převeď unixové sekundy do UTC",
        "86400",
        "1970-01-02T00:00:00Z",
        |s| Ok(DateTime::<Utc>::from_timestamp(s.trim().parse()?, 0)
            .ok_or(tr("Neplatná hodnota."))?
            .to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
    ),
    tool!(
        "utc",
        "Převeď čas RFC 3339 do UTC",
        "2024-01-01T01:00:00+02:00",
        "2023-12-31T23:00:00Z",
        |s| Ok(DateTime::parse_from_rfc3339(s.trim())?
            .to_utc()
            .to_rfc3339_opts(chrono::SecondsFormat::AutoSi, true))
    ),
    tool!(
        "duration",
        "Převeď sekundy na HH:MM:SS",
        "3661",
        "01:01:01",
        |s| {
            let n = s.trim().parse::<u64>()?;
            Ok(format!("{:02}:{:02}:{:02}", n / 3600, n / 60 % 60, n % 60))
        }
    ),
    tool!(
        "seconds",
        "Převeď HH:MM:SS na sekundy",
        "25:10:01",
        "90601",
        |s| {
            let fields = s
                .trim()
                .split(':')
                .map(str::parse::<u64>)
                .collect::<std::result::Result<Vec<_>, _>>()?;
            if let [h, m, sec] = fields.as_slice()
                && *m < 60
                && *sec < 60
            {
                return Ok((u128::from(*h) * 3600 + u128::from(*m * 60 + *sec)).to_string());
            }
            Err(tr("Neplatná hodnota.").into())
        }
    ),
];
