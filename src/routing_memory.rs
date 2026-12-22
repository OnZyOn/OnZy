//! Device-local timing, token costs and reliability. Never persist prompts,
//! replies or exception text here. A delivered answer is not a correctness grade.
use crate::{V, json, s, store::Store};
use std::sync::Mutex;
use std::time::Duration;

const FILE: &str = "routing-stats.json";
static WRITE: Mutex<()> = Mutex::new(());

pub(crate) fn load(db: &Store) -> V {
    db.load(FILE, json!({})).unwrap_or_else(|_| json!({}))
}

fn key(m: &V) -> String {
    format!("{}/{}", s(&m["provider"]), s(&m["model"]))
}

pub(crate) fn record(db: &Store, kind: &str, model: &V, time: Duration, usage: Option<&V>) {
    let Ok(_lock) = WRITE.lock() else { return };
    let Ok(mut data) = db.load(FILE, json!({})) else {
        return;
    };
    if !data[kind].is_null() && !data[kind].is_object() {
        return;
    }
    let item = &mut data[kind][key(model)];
    let mut n = item["n"].as_u64().unwrap_or_default().min(64);
    let mut errors = item["errors"].as_u64().unwrap_or_default().min(n);
    let mut ms = item["ms"].as_u64().unwrap_or_default().min(1_200_000 * n);
    if n == 64 {
        n /= 2;
        errors /= 2;
        ms /= 2;
    }
    let mut samples = item["samples"].as_u64().unwrap_or_default().min(64);
    let mut tokens = item["tokens"]
        .as_u64()
        .unwrap_or_default()
        .min(samples * 10_000_000);
    if let Some(usage) = usage {
        ms += time.as_millis().min(1_200_000) as u64;
        let total = usage["input"]
            .as_u64()
            .unwrap_or_default()
            .saturating_add(usage["output"].as_u64().unwrap_or_default());
        if total > 0 {
            if samples == 64 {
                samples /= 2;
                tokens /= 2;
            }
            samples += 1;
            tokens += total.min(10_000_000);
        }
    } else {
        errors += 1;
    }
    *item = json!({"n":n+1,"errors":errors,"ms":ms,"samples":samples,"tokens":tokens});
    // An unwritable preferences directory must not invalidate an answer.
    let _ = db.save(FILE, &data);
}

pub(crate) fn adjustment(data: &V, kind: &str, model: &V) -> i32 {
    let item = &data[kind][key(model)];
    let n = item["n"].as_u64().unwrap_or_default().min(64);
    if n < 3 {
        return 0;
    }
    let errors = item["errors"].as_u64().unwrap_or_default().min(n);
    let latency = item["ms"].as_u64().unwrap_or_default() / (n - errors).max(1);
    let speed = if errors == n {
        0
    } else if latency < 5000 {
        2
    } else if latency > 30000 {
        -2
    } else {
        0
    };
    // Compare measured responses only with peers doing the same kind of
    // work. A low token count alone is no evidence of a good answer.
    let mean = |v: &V| {
        let samples = v["samples"].as_u64()?;
        (3..=64)
            .contains(&samples)
            .then(|| v["tokens"].as_u64().unwrap_or_default() / samples)
            .filter(|&avg| avg > 0)
    };
    let cost = mean(item).map_or(0, |own| {
        let best = data[kind]
            .as_object()
            .into_iter()
            .flat_map(|o| o.values())
            .filter_map(mean)
            .min()
            .unwrap_or(own);
        ((own / best).saturating_sub(1)).min(4) as i32
    });
    speed - (12 * errors / n) as i32 - cost
}

#[test]
fn memory_is_local_bounded_and_contains_only_aggregates() -> crate::Result<()> {
    let dir = tempfile::tempdir()?;
    let db = Store::init(dir.path().into(), None)?;
    let m = json!({"provider":"local","model":"small","output":"private"});
    for _ in 0..3 {
        record(
            &db,
            "analysis",
            &m,
            Duration::from_secs(2),
            Some(&json!({"input":75,"output":25})),
        );
    }
    let data = load(&db);
    assert_eq!(
        data,
        json!({"analysis":{"local/small":{"n":3,"errors":0,"ms":6000,"samples":3,"tokens":300}}})
    );
    assert!(adjustment(&data, "analysis", &m) > 0);
    assert_eq!(adjustment(&data, "coding", &m), 0);
    let other = json!({"provider":"local","model":"large"});
    for _ in 0..3 {
        record(
            &db,
            "analysis",
            &other,
            Duration::from_secs(2),
            Some(&json!({"input":150,"output":250})),
        );
    }
    let data = load(&db);
    assert!(adjustment(&data, "analysis", &m) > adjustment(&data, "analysis", &other));
    for _ in 0..4 {
        record(&db, "analysis", &m, Duration::ZERO, None);
    }
    assert!(adjustment(&load(&db), "analysis", &m) < 0);
    db.save(FILE, &json!([]))?;
    record(&db, "analysis", &m, Duration::ZERO, None);
    assert_eq!(load(&db), json!({}));
    assert_eq!(db.load(FILE, json!([]))?, json!([]));
    db.save(FILE, &json!({"analysis":"bad data"}))?;
    record(&db, "analysis", &m, Duration::ZERO, None);
    assert_eq!(adjustment(&load(&db), "analysis", &m), 0);
    Ok(())
}
