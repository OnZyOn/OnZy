//! A repair is a guarded input conversion on a specific operation. The original
//! function always gets first refusal. No executable source or input is stored.
use super::*;
const PATH: &str = "script-fixes.json";
#[derive(Clone, Copy)]
struct Adapter {
    id: &'static str,
    label: &'static str,
    targets: &'static [&'static str],
    sample: &'static str,
    canonical: &'static str,
    convert: fn(&str) -> Option<String>,
}
const INTEGERS: &[&str] = &[
    "sum",
    "mean",
    "median",
    "mode",
    "range",
    "min",
    "max",
    "product",
    "running-sum",
    "lcm",
    "gcd",
    "color",
];
const ADAPTERS: &[Adapter] = &[
    Adapter {
        id: "json-block",
        label: "JSON v bloku Markdown",
        targets: &[
            "json",
            "minify",
            "json-keys",
            "json-values",
            "json-size",
            "json-join",
            "json-unique",
            "json-unquote",
            "json-lines",
            "json-compact",
            "from-jsonl",
        ],
        sample: "```json\n[1,2]\n```",
        canonical: "[1,2]",
        convert: |x| {
            let (start, body) = x.trim().split_once('\n')?;
            if !matches!(
                start.trim().to_ascii_lowercase().as_str(),
                "```" | "```json" | "```jsonl"
            ) {
                return None;
            }
            let inner = body.strip_suffix("\n```")?.trim();
            (!inner.is_empty() && !inner.lines().any(|l| l.trim() == "```")).then(|| inner.into())
        },
    },
    Adapter {
        id: "integer-array",
        label: "Celá čísla v poli JSON",
        targets: INTEGERS,
        sample: "[1, -3, 5]",
        canonical: "1 -3 5",
        convert: |x| {
            let ns = serde_json::from_str::<Vec<i64>>(x).ok()?;
            (!ns.is_empty()).then(|| ns.iter().map(i64::to_string).collect::<Vec<_>>().join(" "))
        },
    },
    Adapter {
        id: "comma-space",
        label: "Celá čísla oddělená čárkou a mezerou",
        targets: INTEGERS,
        sample: "12, 4, -2",
        canonical: "12 4 -2",
        convert: |x| {
            if !x.contains(", ") {
                return None;
            }
            x.split(", ")
                .map(|n| n.trim().parse::<i64>().ok().map(|n| n.to_string()))
                .collect::<Option<Vec<_>>>()
                .map(|v| v.join(" "))
        },
    },
    Adapter {
        id: "css-short",
        label: "Zkrácené barvy #RGB",
        targets: &["rgb", "invert-color"],
        sample: "#f08",
        canonical: "#ff0088",
        convert: |x| {
            let code = x.trim().strip_prefix('#')?;
            (code.len() == 3 && code.bytes().all(|b| b.is_ascii_hexdigit()))
                .then(|| format!("#{}", code.chars().flat_map(|c| [c, c]).collect::<String>()))
        },
    },
    Adapter {
        id: "base64-no-padding",
        label: "Base64 bez koncových znaků =",
        targets: &["unbase64"],
        sample: "SGk",
        canonical: "SGk=",
        convert: |x| {
            let x = x.trim();
            if x.contains('=') || !matches!(x.len() % 4, 2 | 3) {
                return None;
            }
            Some(format!("{x}{}", "=".repeat(4 - x.len() % 4)))
        },
    },
    Adapter {
        id: "year-first",
        label: "Datum RRRR/MM/DD",
        targets: &[
            "iso-date",
            "week",
            "weekday",
            "ordinal",
            "month-end",
            "quarter",
            "week-start",
            "cz-date",
        ],
        sample: "2024/03/02",
        canonical: "2024-03-02",
        convert: |x| {
            x.trim()
                .split_once('/')
                .filter(|(year, _)| year.len() == 4)
                .map(|_| x.trim().replace('/', "-"))
        },
    },
    Adapter {
        id: "hex-prefix",
        label: "Hexadecimální čísla s předponou 0x",
        targets: &["from-hex"],
        sample: "0x2A",
        canonical: "2A",
        convert: |x| {
            x.trim()
                .strip_prefix("0x")
                .or_else(|| x.trim().strip_prefix("0X"))
                .map(String::from)
        },
    },
    Adapter {
        id: "binary-prefix",
        label: "Dvojková čísla s předponou 0b",
        targets: &["from-binary"],
        sample: "0b110",
        canonical: "110",
        convert: |x| {
            x.trim()
                .strip_prefix("0b")
                .or_else(|| x.trim().strip_prefix("0B"))
                .map(String::from)
        },
    },
];

#[derive(Default)]
pub struct Extensions {
    flags: HashMap<String, bool>,
}

fn name(key: &str, a: &Adapter) -> String {
    format!("{key}/{}", a.id)
}
impl Extensions {
    pub fn load(db: &Store) -> Result<Self> {
        let flags = serde_json::from_value(db.load(PATH, json!({}))?)?;
        Ok(Self { flags })
    }
    pub fn is_empty(&self) -> bool {
        self.flags.is_empty()
    }
    pub fn entries(&self, key: &str) -> Vec<(&'static str, bool)> {
        ADAPTERS
            .iter()
            .filter(|a| a.targets.contains(&key))
            .filter_map(|a| self.flags.get(&name(key, a)).map(|&on| (tr(a.label), on)))
            .collect()
    }
    pub fn toggle(&mut self, db: &Store, key: &str, label: &str) -> Result<()> {
        let _guard = EDIT.lock().unwrap_or_else(|e| e.into_inner());
        let mut latest = Self::load(db)?;
        let a = ADAPTERS
            .iter()
            .find(|a| a.targets.contains(&key) && tr(a.label) == label)
            .ok_or(tr("Neznámý krok skriptu."))?;
        let flag = latest
            .flags
            .get_mut(&name(key, a))
            .ok_or(tr("Neznámý krok skriptu."))?;
        *flag = !*flag;
        db.save(PATH, &json!(latest.flags))?;
        *self = latest;
        Ok(())
    }

    fn discover(&self, op: &Operation, source: &str) -> Option<(String, String)> {
        for a in ADAPTERS.iter().filter(|a| a.targets.contains(&op.key)) {
            let id = name(op.key, a);
            if self.flags.get(&id) == Some(&false) {
                continue;
            }
            let Some(normalized) = (a.convert)(source) else {
                continue;
            };
            if normalized.len() > MAX {
                continue;
            }
            // A verified, previously installed fallback needs no candidate search or replay.
            if self.flags.get(&id) == Some(&true) {
                return Some((id, (op.run)(&normalized).ok()?));
            }
            if (a.convert)(a.sample).as_deref() != Some(a.canonical)
                || (op.run)(op.example).ok().as_deref() != Some(op.expected)
            {
                continue;
            }
            // Reject invalid conversions and unstable results before learning.
            let output = (op.run)(&normalized).ok()?;
            if output.len() <= MAX && (op.run)(&normalized).ok().as_ref() == Some(&output) {
                return Some((id, output));
            }
        }
        None
    }

    pub(super) fn remember(&self, db: &Store, ids: &[String]) -> Result<()> {
        if ids.iter().all(|id| self.flags.contains_key(id)) {
            return Ok(());
        }
        let _guard = EDIT.lock().unwrap_or_else(|e| e.into_inner());
        let mut latest = Self::load(db)?;
        for id in ids {
            latest.flags.entry(id.clone()).or_insert(true);
        }
        db.save(PATH, &json!(latest.flags))
    }

    pub fn preview(&self, steps: &[String], input: &str) -> Result<String> {
        self.process(steps, input).map(|(out, _)| out)
    }
    pub(super) fn process(&self, steps: &[String], input: &str) -> Result<(String, Vec<String>)> {
        let mut applied = vec![];
        let result = super::evaluate(steps, input, |op, text| {
            let (id, out) = self.discover(op, text)?;
            applied.push(id);
            Some(out)
        })?;
        Ok((result, applied))
    }
}
pub(super) fn execute(
    db: &Store,
    steps: &[String],
    input: &str,
) -> Result<(String, Vec<String>, Option<String>)> {
    let extensions = Extensions::load(db)?;
    let (result, ids) = extensions.process(steps, input)?;
    // Only commit conversions after the entire pipeline has succeeded.
    let warning = extensions.remember(db, &ids).err().map(|e| e.to_string());
    Ok((result, ids, warning))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn new_formats_are_checked_saved_reused_and_reversible() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let db = Store::init(dir.path().into(), None)?;
        let examples = [
            (
                "json-keys",
                "```json\n{\"privateSample\":42}\n```",
                "privateSample",
            ),
            ("sum", "[101, -5]", "96"),
            ("mean", "8, 4, 6", "6"),
            ("rgb", "#abc", "170 187 204"),
            ("unbase64", "SGk", "Hi"),
            ("iso-date", "2024/03/02", "2024-03-02"),
            ("from-hex", "0x2a", "42"),
            ("from-binary", "0b011", "3"),
        ];
        for (key, value, want) in examples {
            let steps = [key.to_string()];
            assert!(
                run(&steps, value).is_err(),
                "unexpected strict success {key}"
            );
            assert_eq!(Extensions::load(&db)?.preview(&steps, value)?, want);
            assert!(Extensions::load(&db)?.entries(key).is_empty());
            let (result, ids, warning) = execute(&db, &steps, value)?;
            assert_eq!(result, want);
            assert_eq!(ids.len(), 1);
            assert!(warning.is_none());
            let restored = Store::init(dir.path().into(), None)?;
            assert_eq!(execute(&restored, &steps, value)?.0, want);
            let mut catalog = Extensions::load(&restored)?;
            let (label, on) = catalog.entries(key)[0];
            assert!(on);
            catalog.toggle(&restored, key, label)?;
            assert!(execute(&db, &steps, value).is_err());
            let op = operation(key).unwrap();
            assert_eq!(execute(&db, &steps, op.example)?.0, op.expected);
            catalog.toggle(&db, key, label)?;
            assert_eq!(execute(&db, &steps, value)?.0, want);
        }
        let saved = std::fs::read_to_string(dir.path().join(PATH))?;
        assert!(!saved.contains("privateSample"));
        assert_eq!(Extensions::load(&db)?.flags.len(), ADAPTERS.len());
        Ok(())
    }
    #[test]
    fn no_learning_on_failure_or_ambiguous_values() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let db = Store::init(dir.path().into(), None)?;
        for q in [
            "/sum: 1,5",
            "/sum: [1,2.1]",
            "/day: 12",
            "/json: ```json\n{bad}\n```",
            "/rgb: #x1z",
            "/mean: 1, 2,",
            "/sum|json-keys: [10,20]",
            "/unbase64: %%%",
        ] {
            assert!(parse(q, true).unwrap().direct(&db).is_err(), "{q}");
        }
        assert!(!dir.path().join(PATH).exists());
        assert!(super::super::load(&db)?.is_empty());
        Ok(())
    }
    #[test]
    fn custom_pipeline_can_recover_at_an_intermediate_step() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let db = Store::init(dir.path().into(), None)?;
        update(
            &db,
            None,
            Some(Script::new(
                "total",
                "Součet hodnot",
                vec!["json-values".into(), "sum".into()],
            )),
        )?;
        let reply = parse("/total: {\"x\":1,\"y\":2}", false)
            .unwrap()
            .direct(&db)?;
        assert_eq!(reply["output"], "3");
        assert_eq!(reply["extensions"], json!(["sum/integer-array"]));
        assert_eq!(reply["usage"]["input"], 0);
        assert_eq!(super::super::load(&db)?[0].context, "Součet hodnot");
        Ok(())
    }
}
