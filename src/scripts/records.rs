//! Closed, typed building blocks for inventory movements and incident exports.
//! All numbers are signed whole units. A retry and a conflicting ID have
//! different meanings and must never silently change the totals.
use super::*;
use std::collections::BTreeMap;

pub(super) const ITEMS: &[Operation] = &[
    tool!(
        "distinct-id",
        "Odstraň opakované záznamy JSON podle id a odmítni rozpory",
        r#"[{"id":"A"},{"id":"A"}]"#,
        r#"[{"id":"A"}]"#,
        |input| {
            let mut ids = HashMap::new();
            let mut out = Vec::new();
            for item in strict_json::array(input)? {
                if first(&mut ids, &item, item.to_string())? {
                    out.push(item)
                }
            }
            Ok(serde_json::to_string(&out)?)
        }
    ),
    tool!(
        "invoice-base",
        "Sečti položky po jednotlivých slevách, ověř společnou měnu a sazbu daně",
        r#"[{"amount":"10.50","currency":"CZK","discount":"20%","tax":"21%"}]"#,
        "2100 8400000",
        |input| {
            let mut invoice = Invoice::default();
            for row in strict_json::array(input)? {
                invoice.add(&row)?;
            }
            invoice.pair()
        }
    ),
    tool!(
        "sum-qty",
        "Sečti celočíselné pohyby qty podle sku v poli JSON",
        r#"[{"sku":"A","qty":5},{"sku":"A","qty":-2}]"#,
        r#"{"A":3}"#,
        |input| totals(input, true)
    ),
    tool!(
        "to-grams",
        "Převeď celé pohyby qty v g, kg nebo t na gramy podle unit",
        r#"[{"sku":"A","qty":-4,"unit":"kg"}]"#,
        r#"[{"qty":-4000,"sku":"A","unit":"g"}]"#,
        |input| transform(input, to_grams)
    ),
    tool!(
        "returns-only",
        "Vyber záporné pohyby qty a vrať množství jako kladné číslo",
        r#"[{"qty":-3},{"qty":0},{"qty":4}]"#,
        r#"[{"qty":3}]"#,
        |input| transform(input, returned)
    ),
    tool!(
        "errors-only",
        "Vyber z pole JSON řádky se stavem error ve sloupci status",
        r#"[{"status":"ok"},{"status":"error"}]"#,
        r#"[{"status":"error"}]"#,
        |input| {
            let mut out = Vec::new();
            for item in strict_json::array(input)? {
                if failed(&item)? {
                    out.push(item)
                }
            }
            Ok(serde_json::to_string(&out)?)
        }
    ),
    tool!(
        "sla-late",
        "Vyber překročené časové limity a spočítej přesah v milisekundách",
        r#"[{"team":"A","duration":61,"unit":"s","limit":1,"limitUnit":"min"}]"#,
        r#"[{"excessMs":1000,"team":"A"}]"#,
        |input| late_rows(input, false)
    ),
    tool!(
        "sla-status-late",
        "Ověř stav každého požadavku a vyber překročení limitu se stavem a časem v milisekundách",
        r#"[{"team":"B","duration":3601,"unit":"s","limit":1,"limitUnit":"h","status":"ok"}]"#,
        r#"[{"excessMs":1000,"status":"ok","team":"B"}]"#,
        |input| late_rows(input, true)
    ),
    tool!(
        "sum-excess",
        "Sečti přesahy časových limitů v milisekundách podle týmu",
        r#"[{"team":"A","excessMs":5},{"team":"A","excessMs":30}]"#,
        r#"{"A":35}"#,
        |input| {
            let mut totals = Totals::default();
            for row in strict_json::array(input)? {
                totals.add_value(field(&row, "team")?, nonnegative(&row, "excessMs")?, None)?;
            }
            totals.finish()
        }
    ),
    tool!(
        "count-teams",
        "Spočítej záznamy podle team v poli JSON",
        r#"[{"team":"Beta"},{"team":"Beta"}]"#,
        r#"{"Beta":2}"#,
        |input| totals(input, false)
    ),
];

fn field<'a>(item: &'a V, name: &str) -> Result<&'a str> {
    item[name]
        .as_str()
        .filter(|v| !v.is_empty() && *v == v.trim() && !v.chars().any(char::is_control))
        .ok_or_else(|| format!("{} · {name}", tr("Neplatná hodnota.")).into())
}

fn first(ids: &mut HashMap<String, String>, item: &V, row: String) -> Result<bool> {
    let id = field(item, "id")?;
    if let Some(old) = ids.get(id) {
        if *old != row {
            return Err(tr("Stejné id má rozdílné údaje.").into());
        }
        return Ok(false);
    }
    if ids.len() >= 1_000_000 {
        return Err(tr("Překročen limit skriptu.").into());
    }
    ids.insert(id.into(), row);
    Ok(true)
}

fn quantity(item: &V) -> Result<i64> {
    let value = &item["qty"];
    value
        .as_i64()
        .or_else(|| value.as_str()?.parse().ok())
        .ok_or_else(|| format!("{} · qty", tr("Neplatná hodnota.")).into())
}

fn to_grams(item: &mut V) -> Result<bool> {
    field(item, "sku")?;
    let scale = match field(item, "unit")? {
        "g" => 1,
        "kg" => 1000,
        "t" => 1_000_000,
        _ => return Err(format!("{} · unit", tr("Neplatná hodnota.")).into()),
    };
    let grams = quantity(item)?
        .checked_mul(scale)
        .ok_or(tr("Překročen limit skriptu."))?;
    item["qty"] = json!(grams);
    item["unit"] = json!("g");
    Ok(true)
}
fn returned(item: &mut V) -> Result<bool> {
    let n = quantity(item)?;
    if n >= 0 {
        return Ok(false);
    }
    item["qty"] = json!(n.checked_neg().ok_or(tr("Překročen limit skriptu."))?);
    Ok(true)
}
fn transform(input: &str, update: fn(&mut V) -> Result<bool>) -> Result<String> {
    let mut out = Vec::new();
    for mut item in strict_json::array(input)? {
        if update(&mut item)? {
            out.push(item)
        }
    }
    Ok(serde_json::to_string(&out)?)
}

fn failed(item: &V) -> Result<bool> {
    match field(item, "status")? {
        "error" => Ok(true),
        "ok" => Ok(false),
        _ => Err(format!("{} · status", tr("Neplatná hodnota.")).into()),
    }
}

// TSV provides text, JSONL can also carry integer numbers. Reject signs,
// decimals and implicit units rather than guessing how to interpret them.
fn nonnegative(item: &V, key: &str) -> Result<i64> {
    let v = &item[key];
    v.as_i64()
        .filter(|x| *x >= 0)
        .or_else(|| {
            let text = v.as_str()?;
            if !text.bytes().all(|c| c.is_ascii_digit()) {
                return None;
            }
            text.parse().ok()
        })
        .ok_or_else(|| format!("{} · {key}", tr("Neplatná hodnota.")).into())
}

fn milliseconds(row: &V, key: &str, unit: &str) -> Result<i64> {
    let factor = match field(row, unit)? {
        "ms" => 1,
        "s" => 1_000,
        "min" => 60_000,
        "h" => 3_600_000,
        _ => return Err(format!("{} · {unit}", tr("Neplatná hodnota.")).into()),
    };
    nonnegative(row, key)?
        .checked_mul(factor)
        .ok_or_else(|| tr("Překročen limit skriptu.").into())
}

fn lateness(row: &V) -> Result<Option<(&str, i64)>> {
    let team = field(row, "team")?;
    let elapsed = milliseconds(row, "duration", "unit")?;
    let limit = milliseconds(row, "limit", "limitUnit")?;
    Ok((elapsed > limit).then_some((team, elapsed - limit)))
}

fn late_rows(input: &str, with_status: bool) -> Result<String> {
    let mut out = Vec::new();
    for row in strict_json::array(input)? {
        // A bad status invalidates the export even if the ticket was on time.
        if with_status {
            failed(&row)?;
        }
        if let Some((team, excess)) = lateness(&row)? {
            let mut item = json!({"team":team,"excessMs":excess});
            if with_status {
                item["status"] = row["status"].clone();
            }
            out.push(item);
        }
    }
    Ok(serde_json::to_string(&out)?)
}

#[derive(Default)]
struct Totals(BTreeMap<String, (Option<String>, i128)>);
impl Totals {
    fn add(&mut self, item: &V, stock: bool) -> Result<()> {
        let (key, qty) = if stock {
            (field(item, "sku")?, quantity(item)?)
        } else {
            (field(item, "team")?, 1)
        };
        // Preserve the unit per SKU. A missing unit is distinct from an
        // explicit one. Mass recipes have already normalized to grams here.
        let unit = if stock && item.get("unit").is_some() {
            Some(field(item, "unit")?)
        } else {
            None
        };
        self.add_value(key, qty, unit)
    }
    fn add_value(&mut self, key: &str, qty: i64, unit: Option<&str>) -> Result<()> {
        let (previous, total) = self
            .0
            .entry(key.into())
            .or_insert_with(|| (unit.map(str::to_owned), 0));
        if previous.as_deref() != unit {
            return Err(tr("Stejné SKU má různé jednotky. Před součtem je sjednoťte.").into());
        }
        *total += i128::from(qty);
        Ok(())
    }
    fn finish(self) -> Result<String> {
        let mut result = json!({});
        for (key, (_, n)) in self.0 {
            result[key] = json!(i64::try_from(n)?);
        }
        let text = result.to_string();
        if text.len() > MAX {
            return Err(tr("Překročen limit skriptu.").into());
        }
        Ok(text)
    }
}
fn totals(input: &str, stock: bool) -> Result<String> {
    let mut totals = Totals::default();
    for row in strict_json::array(input)? {
        totals.add(&row, stock)?;
    }
    totals.finish()
}

// Each row can have its own discount. Keep the unrounded amount in
// millionths and apply the common rate only after all rows are checked.
#[derive(Default)]
struct Invoice {
    terms: Option<([u8; 3], i128)>,
    base: i128,
}
impl Invoice {
    fn add(&mut self, row: &V) -> Result<()> {
        let bad = || tr("Neplatná hodnota.");
        let currency: [u8; 3] = field(row, "currency")?
            .as_bytes()
            .try_into()
            .map_err(|_| bad())?;
        if !currency.iter().all(u8::is_ascii_uppercase) {
            return Err(bad().into());
        }
        let tax = rates::rate(field(row, "tax")?).ok_or_else(bad)?;
        if *self.terms.get_or_insert((currency, tax)) != (currency, tax) {
            return Err(tr("Položky musí mít stejnou měnu a sazbu daně.").into());
        }
        let discount = rates::rate(field(row, "discount")?).ok_or_else(bad)?;
        // Decimal JSON numbers may already have lost precision at the parser.
        // Require the original text so the two-place check cannot be bypassed.
        let cents = row["amount"]
            .as_str()
            .and_then(rates::hundredths)
            .ok_or(tr(
                "Částku uveďte jako text s nejvýše dvěma desetinnými místy.",
            ))?;
        self.base = self
            .base
            .checked_add(cents * (10_000 - discount))
            .ok_or(tr("Překročen limit skriptu."))?;
        Ok(())
    }
    fn pair(self) -> Result<String> {
        let (_, tax) = self.terms.ok_or(tr("Chybí vstup pro skript."))?;
        Ok(format!("{tax} {}", self.base))
    }
}

// Run only the verified pipeline shapes below as streaming reductions. State
// spans the whole file, so even the last line can invalidate an earlier ID.
use std::{io::BufRead, sync::atomic::AtomicBool};
#[derive(Clone, Copy)]
pub(super) enum Measure {
    Stock,
    Incidents,
    Late {
        errors_only: bool,
        sum_ms: bool,
    },
    ReturnCounts {
        errors_only: bool,
    },
    Grams {
        errors_only: bool,
        returns_only: bool,
    },
    Invoice {
        gross: bool,
    },
}

#[derive(Clone, Copy)]
pub(super) enum Reduction {
    Events,
    Ledger { tsv: bool, measure: Measure },
}

impl Reduction {
    pub(super) fn for_steps(steps: &[String]) -> Option<Self> {
        let names = steps.iter().map(String::as_str).collect::<Vec<_>>();
        let (tsv, rest) = match names.as_slice() {
            ["from-jsonl", "json-compact", "json-unique", "json-size"]
            | ["from-jsonl", "json-unique", "json-compact", "json-size"] => {
                return Some(Self::Events);
            }
            ["from-jsonl", "json-compact", "distinct-id", rest @ ..] => (false, rest),
            ["tsv-json", "distinct-id", rest @ ..] => (true, rest),
            _ => return None,
        };
        let measure = match rest {
            ["invoice-base", "rate-rounded"] => Measure::Invoice { gross: false },
            ["invoice-base", "include-base", "rate-rounded"] => Measure::Invoice { gross: true },
            ["sla-late", action @ ("count-teams" | "sum-excess")]
            | [
                "sla-status-late",
                "errors-only",
                action @ ("count-teams" | "sum-excess"),
            ] => Measure::Late {
                errors_only: rest[0] == "sla-status-late",
                sum_ms: *action == "sum-excess",
            },
            ["sum-qty"] => Measure::Stock,
            ["to-grams", filters @ .., "sum-qty"] => {
                let (errors_only, returns_only) = match filters {
                    [] => (false, false),
                    ["returns-only"] => (false, true),
                    ["errors-only"] => (true, false),
                    ["errors-only", "returns-only"] => (true, true),
                    _ => return None,
                };
                Measure::Grams {
                    errors_only,
                    returns_only,
                }
            }
            ["to-grams", "returns-only", "count-teams"] => {
                Measure::ReturnCounts { errors_only: false }
            }
            ["to-grams", "errors-only", "returns-only", "count-teams"] => {
                Measure::ReturnCounts { errors_only: true }
            }
            ["errors-only", "count-teams"] => Measure::Incidents,
            _ => return None,
        };
        Some(Self::Ledger { tsv, measure })
    }

    pub(super) fn execute(self, mut source: impl BufRead, stop: &AtomicBool) -> Result<String> {
        let mut totals = Totals::default();
        let mut invoice = Invoice::default();
        let mut events = HashSet::new();
        let mut ids = HashMap::new();
        let tsv = matches!(self, Self::Ledger { tsv: true, .. });
        let mut column_count = 0;
        let mut columns = Vec::new();
        let mut line = String::new();
        let mut line_no = 0;
        loop {
            bulk::check(stop)?;
            line.clear();
            if std::io::Read::take(&mut source, MAX as u64 + 3).read_line(&mut line)? == 0 {
                break;
            }
            line_no += 1;
            let text = line
                .strip_suffix('\n')
                .map(|s| s.strip_suffix('\r').unwrap_or(s))
                .unwrap_or(&line);
            if text.len() > MAX {
                return Err(tr("Překročen limit skriptu.").into());
            }
            let text = if line_no == 1 {
                data::without_bom(text)
            } else {
                text
            };
            let mut row = if tsv {
                if line_no == 1 {
                    let keys = text.split('\t').collect::<Vec<_>>();
                    data::check_headers(&keys)?;
                    column_count = keys.len();
                    let names: &[&str] = match self {
                        Self::Ledger {
                            measure:
                                Measure::Late {
                                    errors_only: true, ..
                                },
                            ..
                        } => &[
                            "id",
                            "team",
                            "duration",
                            "unit",
                            "limit",
                            "limitUnit",
                            "status",
                        ],
                        Self::Ledger {
                            measure: Measure::Late { .. },
                            ..
                        } => &["id", "team", "duration", "unit", "limit", "limitUnit"],
                        Self::Ledger {
                            measure: Measure::ReturnCounts { errors_only: true },
                            ..
                        } => &["id", "sku", "qty", "unit", "team", "status"],
                        Self::Ledger {
                            measure: Measure::ReturnCounts { errors_only: false },
                            ..
                        } => &["id", "sku", "qty", "unit", "team"],
                        Self::Ledger {
                            measure: Measure::Stock,
                            ..
                        } if !keys.contains(&"unit") => &["id", "sku", "qty"],
                        Self::Ledger {
                            measure:
                                Measure::Grams {
                                    errors_only: true, ..
                                },
                            ..
                        } => &["id", "sku", "qty", "unit", "status"],
                        Self::Ledger {
                            measure: Measure::Stock | Measure::Grams { .. },
                            ..
                        } => &["id", "sku", "qty", "unit"],
                        Self::Ledger {
                            measure: Measure::Invoice { .. },
                            ..
                        } => &["id", "amount", "currency", "discount", "tax"],
                        _ => &["id", "team", "status"],
                    };
                    for &name in names {
                        let index = keys
                            .iter()
                            .position(|&key| key == name)
                            .ok_or(tr("Neplatná hlavička tabulky."))?;
                        columns.push((name, index));
                    }
                    continue;
                }
                let cells = text.split('\t').collect::<Vec<_>>();
                if cells.len() != column_count {
                    return Err(tr("Řádky mají různý počet sloupců.").into());
                }
                // Project only required fields. Keep the original line for
                // conflict detection, including differences in extra columns.
                columns
                    .iter()
                    .map(|&(key, index)| (key.to_owned(), json!(cells[index])))
                    .collect::<V>()
            } else {
                if text.trim().is_empty() {
                    continue;
                }
                let value: V =
                    strict_json::parse(text).map_err(|e| format!("JSONL #{line_no} · {e}"))?;
                if value.is_null() {
                    continue;
                }
                value
            };
            match self {
                Self::Events => {
                    events.insert(row.to_string());
                    if events.len() > 1_000_000 {
                        return Err(tr("Překročen limit skriptu.").into());
                    }
                }
                Self::Ledger { measure, .. } => {
                    let original = if tsv {
                        text.to_owned()
                    } else {
                        row.to_string()
                    };
                    if !first(&mut ids, &row, original)? {
                        continue;
                    }
                    // Compare the original event before conversion or filtering.
                    // Two different payloads can have the same normalized mass.
                    match measure {
                        Measure::Late {
                            errors_only,
                            sum_ms,
                        } => {
                            let include = !errors_only || failed(&row)?;
                            // Validate both time values even for tickets excluded by status.
                            if let Some((team, excess)) = lateness(&row)?
                                && include
                            {
                                totals.add_value(team, if sum_ms { excess } else { 1 }, None)?;
                            }
                            continue;
                        }
                        Measure::Incidents => {
                            field(&row, "team")?;
                            if !failed(&row)? {
                                continue;
                            }
                        }
                        Measure::ReturnCounts { errors_only } => {
                            to_grams(&mut row)?;
                            if (errors_only && !failed(&row)?) || !returned(&mut row)? {
                                continue;
                            }
                        }
                        Measure::Grams {
                            errors_only,
                            returns_only,
                        } => {
                            to_grams(&mut row)?;
                            // Even discarded rows must have valid units, quantities and status.
                            if errors_only && !failed(&row)? {
                                continue;
                            }
                            if returns_only && !returned(&mut row)? {
                                continue;
                            }
                        }
                        Measure::Invoice { .. } => {
                            invoice.add(&row)?;
                            continue;
                        }
                        Measure::Stock => {}
                    }
                    totals.add(
                        &row,
                        !matches!(measure, Measure::Incidents | Measure::ReturnCounts { .. }),
                    )?;
                }
            }
        }
        if line_no == 0 {
            return Err(tr("Chybí vstup pro skript.").into());
        }
        match self {
            Self::Events => Ok(events.len().to_string()),
            Self::Ledger {
                measure: Measure::Invoice { gross },
                ..
            } => {
                let steps = ["include-base".to_owned(), "rate-rounded".to_owned()];
                run(&steps[usize::from(!gross)..], &invoice.pair()?)
            }
            Self::Ledger { .. } => totals.finish(),
        }
    }
}

#[test]
fn bounded_reductions_validate_the_full_export() {
    let stop = AtomicBool::new(false);
    let stock = Reduction::Ledger {
        tsv: true,
        measure: Measure::Stock,
    };
    for bad in [
        "sku\tqty",
        "id\tsku\tqty\tref\nx\tA\t1\t1\nx\tA\t1\t2",
        "id\tsku\tqty\nx\tA\t9223372036854775807\ny\tA\t1",
    ] {
        assert!(stock.execute(bad.as_bytes(), &stop).is_err());
    }
    assert!(
        Reduction::Events
            .execute("1".as_bytes(), &AtomicBool::new(true))
            .is_err()
    );
    assert!(
        Reduction::Events
            .execute("1".repeat(MAX + 10).as_bytes(), &stop)
            .is_err()
    );
}

#[test]
fn utf8_signature_is_removed_only_at_the_start_of_an_export() -> Result<()> {
    for (keys, body, expected) in [
        (
            "tsv-json distinct-id sum-qty",
            "\u{feff}sku\tid\tqty\r\nŘ\t07\t2\r\n\u{feff}Ř\t08\t5",
            "{\"Ř\":2,\"\u{feff}Ř\":5}",
        ),
        (
            "from-jsonl json-compact distinct-id errors-only count-teams",
            "\u{feff}{\"id\":\"1\",\"team\":\"Č\",\"status\":\"error\"}",
            "{\"Č\":1}",
        ),
        (
            "from-jsonl json-compact json-unique json-size",
            "\u{feff}false\nnull\nfalse",
            "1",
        ),
    ] {
        let recipe: Vec<_> = keys.split_whitespace().map(str::to_owned).collect();
        let mode = Reduction::for_steps(&recipe).unwrap();
        assert_eq!(
            mode.execute(body.as_bytes(), &AtomicBool::new(false))?,
            expected
        );
        assert_eq!(run(&recipe, body)?, expected);
    }
    assert!(
        Reduction::Events
            .execute("1\n\u{feff}2".as_bytes(), &AtomicBool::new(false))
            .is_err()
    );
    Ok(())
}

#[test]
fn same_sku_requires_consistent_units_even_after_retries() -> Result<()> {
    for input in [
        r#"[{"sku":"X","qty":2,"unit":"kg"},{"sku":"X","qty":-5,"unit":"g"}]"#,
        r#"[{"sku":"X","qty":2},{"sku":"X","qty":-5,"unit":"ks"}]"#,
        r#"[{"sku":"X","qty":2,"unit":null}]"#,
    ] {
        assert!(totals(input, true).is_err());
    }
    let body = "qty\tunit\tid\tsku\n3\tkg\tr\tA\n3\tkg\tr\tA\n-2\tg\ts\tA";
    assert!(run(&["stock-net-tsv".into()], body).is_err());
    assert_eq!(run(&["mass-net-tsv".into()], body)?, r#"{"A":2998}"#);
    assert_eq!(
        run(
            &["stock-net-tsv".into()],
            &body.replace("-2\tg\ts\tA", "-2\tg\ts\tB")
        )?,
        r#"{"A":3,"B":-2}"#
    );
    Ok(())
}
