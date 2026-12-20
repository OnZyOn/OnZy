//! Device-local timing and reliability of text workers. Never persist prompts,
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

pub(crate) fn record(db: &Store, kind: &str, model: &V, time: Duration, completed: bool) {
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
    if completed {
        ms += time.as_millis().min(1_200_000) as u64;
    } else {
        errors += 1;
    }
    *item = json!({"n":n+1,"errors":errors,"ms":ms});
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
    speed - (12 * errors / n) as i32
}

#[test]
fn memory_is_local_bounded_and_contains_only_aggregates() -> crate::Result<()> {
    let dir = tempfile::tempdir()?;
    let db = Store::init(dir.path().into(), None)?;
    let m = json!({"provider":"local","model":"small","output":"private"});
    for _ in 0..3 {
        record(&db, "analysis", &m, Duration::from_secs(2), true);
    }
    let data = load(&db);
    assert_eq!(
        data,
        json!({"analysis":{"local/small":{"n":3,"errors":0,"ms":6000}}})
    );
    assert!(adjustment(&data, "analysis", &m) > 0);
    assert_eq!(adjustment(&data, "coding", &m), 0);
    for _ in 0..4 {
        record(&db, "analysis", &m, Duration::ZERO, false);
    }
    assert!(adjustment(&load(&db), "analysis", &m) < 0);
    db.save(FILE, &json!([]))?;
    record(&db, "analysis", &m, Duration::ZERO, false);
    assert_eq!(load(&db), json!({}));
    assert_eq!(db.load(FILE, json!([]))?, json!([]));
    db.save(FILE, &json!({"analysis":"bad data"}))?;
    record(&db, "analysis", &m, Duration::ZERO, false);
    assert_eq!(adjustment(&load(&db), "analysis", &m), 0);
    Ok(())
}
