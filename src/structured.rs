//! Optional checks for explicitly structured tasks. Never evaluate user code.
use crate::{V, json};
use std::collections::HashSet;

fn field(name: &str) -> bool {
    !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_')
}

// Only constrain fields when the entire declaration is understood. No inferred
// schema for a partial list, arbitrary prose, or an ambiguous value type.
pub(crate) fn schema(task: &str) -> Option<V> {
    if task.len() > 8192 {
        return None;
    }
    let line = task.trim().trim_end_matches('.');
    let mut props = serde_json::Map::new();
    if let Some((_, entry)) = line.rsplit_once("JSON s klíčem ") {
        let name = entry.strip_suffix(" a polem výsledků v pořadí vstupů")?;
        if !field(name) || !line.contains("-> i32 {") {
            return None;
        }
        props.insert(
            name.into(),
            json!({"type":"array","items":{"type":"integer"}}),
        );
    } else {
        let ledger = ledger(task);
        for (name, desc) in fields(line)? {
            let spec = if desc.starts_with("počet ") || desc.starts_with("nejmenší počet ") {
                json!({"type":"integer","minimum":0})
            } else if desc == "pole čísel" {
                json!({"type":"array","items":{"type":"number"}})
            } else if desc == "pole řetězců" {
                json!({"type":"array","items":{"type":"string"}})
            } else if let Some(ref ledger) = ledger {
                let value = ledger.resolve(desc)?;
                if value.is_array() {
                    let kind = if desc.starts_with("pole stavů") {
                        "integer"
                    } else {
                        "string"
                    };
                    let len = value.as_array()?.len();
                    json!({"type":"array","items":{"type":kind},"minItems":len,"maxItems":len})
                } else {
                    json!({"type":"integer","minimum":0})
                }
            } else {
                return None;
            };
            if props.insert(name.into(), spec).is_some() {
                return None;
            }
        }
    }
    let required = props.keys().collect::<Vec<_>>();
    Some(
        json!({"type":"object","properties":props,"required":required,"additionalProperties":false}),
    )
}

fn fields(task: &str) -> Option<Vec<(&str, &str)>> {
    let (_, fields) = task
        .trim()
        .trim_end_matches('.')
        .rsplit_once("JSON s klíči ")?;
    if fields.len() > 512 || fields.contains(['\n', '\r']) {
        return None;
    }
    fields
        .split(", ")
        .flat_map(|x| x.split(" a "))
        .map(|part| {
            let (name, desc) = if let Some((name, desc)) = part.split_once(" (") {
                (name, desc.strip_suffix(')')?)
            } else {
                part.split_once(" pro ")?
            };
            (field(name) && !desc.contains(['(', ')'])).then_some((name, desc))
        })
        .collect()
}

struct Ledger<'a> {
    states: Vec<u64>,
    rejected: Vec<&'a str>,
    stock: u64,
}

impl Ledger<'_> {
    fn resolve(&self, desc: &str) -> Option<V> {
        match desc {
            "pole stavů po každém unikátním ID včetně odmítnutého výdeje"
            | "pole stavů po každém unikátním ID" => Some(json!(self.states)),
            "pole odmítnutých ID" => Some(json!(self.rejected)),
            "konečný stav" => Some(json!(self.stock)),
            _ => {
                let goal = desc
                    .strip_prefix("kolik chybí po konci do ")?
                    .parse::<u64>()
                    .ok()?;
                Some(json!(goal.saturating_sub(self.stock)))
            }
        }
    }
}

struct Capacity {
    total: u64,
    size: u64,
    loads: u64,
    spare: u64,
}

// Require the complete field list, with no extras, before correcting
// a contradictory numeric answer. Do not repair refusals or missing replies.
pub(crate) fn correction(task: &str, text: &str) -> Option<V> {
    if task.len() > 8192 {
        return None;
    }
    let actual = serde_json::from_str::<serde_json::Map<String, V>>(text).ok()?;
    let fields = fields(task)?;
    if fields.len() != actual.len() {
        return None;
    }
    let stock = ledger(task);
    let load = capacity(task);
    let mut verified = serde_json::Map::new();
    for (name, desc) in fields {
        let value = if let Some(ref stock) = stock {
            stock.resolve(desc)?
        } else {
            let load = load.as_ref()?;
            match desc {
                "nejmenší počet jízd" => json!(load.loads),
                "počet volných míst poslední jízdy" => json!(load.spare),
                _ => return None,
            }
        };
        let current = actual.get(name)?;
        if !(current.is_number() && value.is_number() || current.is_array() && value.is_array())
            || verified.insert(name.into(), value).is_some()
        {
            return None;
        }
    }
    (verified != actual).then_some(V::Object(verified))
}

// Parse timed integer stock movements for an independent cross-check.
// Reject unknown policies, malformed rows, ties and arithmetic overflow.
fn ledger(task: &str) -> Option<Ledger<'_>> {
    let (prefix, tail) = task.split_once(':')?;
    let header = prefix.to_lowercase();
    if !header.starts_with("sklad začíná s ")
        || ["kromě", "mimo", "pokud", "výjim", "ignoruj", "nepočítej"]
            .iter()
            .any(|x| header.contains(x))
        || !header.contains("podle času")
        || !header.contains("duplicitní id započítej jen při prvním výskytu")
        || !header.contains("výdej přesahující zásobu celý odmítni")
    {
        return None;
    }
    let mut stock = header
        .split_once("začíná s ")?
        .1
        .split_once(" kus")?
        .0
        .parse::<u64>()
        .ok()?;
    let (original, rest) = tail.split_once(". ")?;
    if !rest.starts_with("Vrať JSON") && !rest.starts_with("Vrať pouze JSON") {
        return None;
    }
    let mut events = Vec::new();
    for row in original.split(',') {
        let mut cols = row.split_whitespace();
        let time = chrono::NaiveTime::parse_from_str(cols.next()?, "%H:%M").ok()?;
        let id = cols.next()?;
        let incoming = match cols.next()?.to_lowercase().as_str() {
            "příjem" => true,
            "výdej" => false,
            _ => return None,
        };
        let qty = cols.next()?.parse::<u64>().ok()?;
        if !field(id) || cols.next().is_some() || events.len() >= 128 {
            return None;
        }
        events.push((time, id, incoming, qty));
    }
    events.sort_by_key(|e| e.0);
    if events.windows(2).any(|w| w[0].0 == w[1].0) {
        return None;
    }
    let mut seen = HashSet::new();
    let mut states = Vec::new();
    let mut rejected = Vec::new();
    for (_, id, incoming, qty) in events {
        if !seen.insert(id) {
            continue;
        }
        if incoming {
            stock = stock.checked_add(qty)?;
        } else if qty <= stock {
            stock -= qty;
        } else {
            rejected.push(id);
        }
        states.push(stock);
    }
    Some(Ledger {
        states,
        rejected,
        stock,
    })
}

// Only two integer quantities with matching units and a stated per-trip limit.
fn capacity(task: &str) -> Option<Capacity> {
    let (input, request) = task.split_once(". ")?;
    if !(request.starts_with("Vrať JSON s klíči ")
        || request.starts_with("Vrať pouze JSON s klíči "))
    {
        return None;
    }
    let (load, vehicle) = input.split_once(',')?;
    let (_, unit) = load.rsplit_once(' ')?;
    let (subject, amount) = load.strip_suffix(unit)?.trim_end().rsplit_once(' ')?;
    if !field(unit)
        || !matches!(
            subject,
            "Je třeba převézt"
                | "Musím převézt"
                | "Potřebuji převézt"
                | "Máme převézt"
                | "Chci převézt"
        )
    {
        return None;
    }
    let total = amount.parse::<u64>().ok()?;
    let (vehicle, limit) = vehicle.trim().split_once(" pojme ")?;
    if !field(vehicle) {
        return None;
    }
    let (limit, kind) = limit.strip_suffix(" na jízdu")?.split_once(' ')?;
    let size = limit.parse::<u64>().ok()?;
    if size == 0 || kind != unit {
        return None;
    }
    let loads = total.div_ceil(size);
    let spare = (size - total % size) % size;
    Some(Capacity {
        total,
        size,
        loads,
        spare,
    })
}

pub(crate) fn hints(task: &str) -> String {
    if task.len() > 8192 {
        return String::new();
    }
    let mut tips = Vec::new();
    if let Some(Ledger {
        states,
        rejected,
        stock,
    }) = ledger(task)
    {
        tips.push(format!(
        "Kontrolní přepočet po seřazení a vyřazení duplicit: stavy {states:?}, odmítnutá ID {rejected:?}, konečný stav {stock}. Chybějící množství je max(0, cíl − konečný stav)."
    ));
    }
    if task
        .split_once(".filter(")
        .is_some_and(|(_, tail)| tail.contains(".take("))
    {
        tips.push("Iterátor vyhodnoť zleva doprava pro každý vstup zvlášť. Po filter počítej do limitu take jen prvky, které prošly. U součtu nezahrnuj nic za limitem.".into());
    }
    if task.contains("volných míst")
        && let Some(Capacity {
            total,
            size,
            loads,
            spare,
        }) = capacity(task)
    {
        tips.push(format!(
        "Ověřeno celočíselným dělením: {total} kusů při kapacitě {size} vyžaduje {loads} jízd. Volná místa = {loads} × {size} − {total} = {spare}."
    ));
    } else if task.contains("volných míst")
        && (task.contains("krabic") || task.contains("na jízdu"))
    {
        tips.push("Počet dávek zaokrouhli nahoru. Volná místa = počet dávek × kapacita − celkový počet kusů. Při přesném dělení je volných míst nula.".into());
    }
    if task.contains("platí poslední záznam") {
        tips.push(
            "Nejdřív si ponech poslední záznam každého ID včetně zamítnutých, teprve poté filtruj."
                .into(),
        );
    }
    tips.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn checks_sorted_unique_events_including_failed_first() {
        let task = "Sklad začíná s 6 kusy. Zpracuj podle času, duplicitní ID započítej jen při prvním výskytu. Výdej přesahující zásobu celý odmítni. Pohyby: 13:15 x výdej 1, 12:15 R příjem 2, 11:15 x výdej 7, 14:15 Z výdej 8. Vrať JSON.";
        let check = hints(task);
        assert!(check.contains("[6, 8, 0]") && check.contains("[\"x\"]"));
        for bad in ["12:15", "25:20", "--"] {
            assert!(ledger(&task.replace("11:15", bad)).is_none());
        }
        assert!(ledger(&task.replace("prvním", "posledním")).is_none());
        assert!(
            ledger(
                &task
                    .replace("6 kusy", &format!("{} kusy", u64::MAX))
                    .replace("příjem 2", "příjem 8")
            )
            .is_none()
        );
    }
    #[test]
    fn reconciles_only_unambiguous_stock_contracts() {
        let task = "Sklad začíná s 5 kusy. Zpracuj podle času, duplicitní ID započítej jen při prvním výskytu. Výdej přesahující zásobu celý odmítni. Pohyby: 10:10 aaa výdej 6, 10:02 bbb příjem 3, 10:01 aaa výdej 7. Vrať JSON s klíči rada (pole stavů po každém unikátním ID), chyby (pole odmítnutých ID) a deficit (kolik chybí po konci do 4).";
        let wrong = r#"{"rada":[5,8,2],"chyby":["aaa"],"deficit":2}"#;
        let correct = json!({"rada":[5,8],"chyby":["aaa"],"deficit":0});
        assert_eq!(correction(task, wrong), Some(correct.clone()));
        assert!(correction(task, &correct.to_string()).is_none());
        assert_eq!(schema(task).unwrap()["properties"]["rada"]["maxItems"], 2);
        for bad in [
            task.replace("10:10", "10:02"),
            task.replace("Pohyby", "Ignoruj bbb. Pohyby"),
            task.replace("prvním", "posledním"),
            task.replace("deficit", "jinak"),
        ] {
            assert!(correction(&bad, wrong).is_none());
        }
    }

    #[test]
    fn rounds_capacity_without_overflow() {
        let task = "Musím převézt 71 balíků, dodávka pojme 8 balíků na jízdu. Vrať JSON s klíči n pro nejmenší počet jízd a v pro počet volných míst.";
        assert_eq!(schema(task).unwrap()["properties"]["n"]["type"], "integer");
        assert!(capacity(task).unwrap().spare == 1);
        assert!(capacity(&task.replace("71", "72")).unwrap().spare == 0);
        assert!(
            capacity(&task.replace("71", &u64::MAX.to_string()))
                .unwrap()
                .spare
                == 1
        );
        assert!(capacity(&task.replace("8 balíků", "0 balíků")).is_none());
        assert!(capacity(&task.replace("8 balíků", "8 palet")).is_none());
    }
    #[test]
    fn only_fix_fully_declared_arithmetic() {
        let task = "Musím převézt 31 palet, vůz pojme 7 palet na jízdu. Vrať JSON s klíči n pro nejmenší počet jízd a v pro počet volných míst poslední jízdy.";
        let wrong = r#"{"n":5,"v":3}"#;
        assert_eq!(correction(task, wrong), Some(json!({"n":5,"v":4})));
        assert!(correction(task, r#"{"n":5,"v":4}"#).is_none());
        assert!(correction(task, r#"{"n":5,"error":true}"#).is_none());
        assert!(correction(&task.replace("volných", "obsazených"), wrong).is_none());
        assert!(correction(task, "{}").is_none());
    }
    #[test]
    fn ignores_partial_contracts() {
        assert!(schema("JSON s klíči cena a datum").is_none());
        assert!(schema("JSON s klíčem hodnoty a polem výsledků v pořadí vstupů.").is_none());
        let schema = schema(
            "fn f() -> i32 { 3 } Vrať JSON s klíčem hodnoty a polem výsledků v pořadí vstupů.",
        )
        .unwrap();
        assert_eq!(schema["properties"]["hodnoty"]["items"]["type"], "integer");
    }
}
