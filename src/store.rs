use crate::*;
use chrono::{Datelike, Local, TimeZone};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
};
use url::Url;

static USAGE_REVISION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub fn usage_revision() -> u64 {
    USAGE_REVISION.load(std::sync::atomic::Ordering::Acquire)
}
type Totals = std::collections::BTreeMap<String, [u64; 2]>;
#[derive(PartialEq)]
struct UsageKey {
    file: PathBuf,
    bytes: u64,
    changed: std::time::SystemTime,
    day: chrono::NaiveDate,
}
impl UsageKey {
    fn read(path: &Path) -> Option<Self> {
        let meta = path.metadata().ok()?;
        Some(Self {
            file: path.to_owned(),
            bytes: meta.len(),
            changed: meta.modified().ok()?,
            day: Local::now().date_naive(),
        })
    }
}
// Only one profile and one day are cached. No prompts or account data.
static TOTALS: std::sync::Mutex<Option<(UsageKey, Totals)>> = std::sync::Mutex::new(None);
fn add_usage(out: &mut Totals, row: &V, today: chrono::NaiveDate) {
    let Some(date) = Local
        .timestamp_opt(
            (row["date"].as_f64().unwrap_or_default() + 978307200.) as i64,
            0,
        )
        .single()
    else {
        return;
    };
    if (date.year(), date.month()) != (today.year(), today.month()) {
        return;
    }
    let id = s(&row["model"]["model"]);
    if id.is_empty() {
        return;
    }
    let n = row["usage"]["input"]
        .as_u64()
        .unwrap_or_default()
        .saturating_add(row["usage"]["output"].as_u64().unwrap_or_default());
    let totals = out.entry(id.to_owned()).or_default();
    totals[1] = totals[1].saturating_add(n);
    if date.day() == today.day() {
        totals[0] = totals[0].saturating_add(n)
    }
}
#[derive(Clone)]
pub struct Store(pub PathBuf);

fn atomic(path: &Path, data: &[u8], replace: bool) -> Result<()> {
    let mut f = tempfile::NamedTempFile::new_in(path.parent().ok_or("Chybí složka")?)?;
    f.write_all(data)?;
    f.as_file().sync_all()?;
    if replace {
        f.persist(path)?;
    } else {
        f.persist_noclobber(path)?;
    }
    Ok(())
}

fn remap(old: &Path, new: &Path, value: &V) -> Option<V> {
    let path = Url::parse(s(value)).ok()?.to_file_path().ok()?;
    let relative = path.strip_prefix(old).ok()?;
    if !["photos", "snimky", "grafy"]
        .iter()
        .any(|d| relative.starts_with(d))
        || relative
            .components()
            .any(|c| !matches!(c, std::path::Component::Normal(_)))
    {
        return None;
    }
    Some(json!(
        Url::from_file_path(new.join(relative)).ok()?.as_str()
    ))
}
fn import(old: &Path, new: &Path, rel: &Path) -> Result<()> {
    let src = old.join(rel);
    let dest = new.join(rel);
    if !src.try_exists()? || src.is_symlink() || dest.is_symlink() {
        return Ok(());
    }
    if src.is_dir() {
        fs::create_dir_all(&dest)?;
        for entry in fs::read_dir(src)? {
            import(old, new, &rel.join(entry?.file_name()))?;
        }
    } else if src.is_file() && !dest.try_exists()? {
        if !rel.starts_with("runs") {
            // Large photo collections, graphs and usage logs never need JSON rewriting.
            let mut file = tempfile::NamedTempFile::new_in(dest.parent().ok_or("Chybí složka")?)?;
            std::io::copy(&mut fs::File::open(src)?, &mut file)?;
            file.as_file().sync_all()?;
            file.persist_noclobber(dest)?;
            return Ok(());
        }
        let mut data = fs::read(src)?;
        if let Ok(V::Object(mut run)) = serde_json::from_slice(&data) {
            if run.get("modelCheck") == Some(&V::Bool(true)) {
                return Ok(());
            }
            for key in ["photos", "shots", "earlierPhotos"] {
                if let Some(V::Array(a)) = run.get_mut(key) {
                    *a = a.iter().filter_map(|v| remap(old, new, v)).collect()
                }
            }
            if let Some(map) = run.remove("map").and_then(|v| remap(old, new, &v)) {
                run.insert("map".into(), map);
            }
            data = serde_json::to_vec(&run)?;
        }
        atomic(&dest, &data, false)?;
    }
    Ok(())
}

pub(crate) fn data_dir() -> Result<PathBuf> {
    #[cfg(windows)]
    {
        Ok(
            PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or("Chybí LOCALAPPDATA")?)
                .join("OnZy"),
        )
    }
    // Keep the 0.4 profile, installed weights and account directories in place.
    #[cfg(unix)]
    {
        Ok(PathBuf::from(std::env::var("HOME")?).join("Library/Application Support/OnZy 0.4"))
    }
}
impl Store {
    pub fn open() -> Result<Self> {
        if let Some(dir) = std::env::var_os("ONZY_DATA") {
            return Self::init(PathBuf::from(dir), None);
        }
        let dir = data_dir()?;
        #[cfg(unix)]
        let old = Some(dir.with_file_name("OnZy 0.3"));
        #[cfg(windows)]
        let old: Option<PathBuf> = None;
        Self::init(dir, old.as_deref())
    }
    pub fn init(root: PathBuf, old: Option<&Path>) -> Result<Self> {
        fs::create_dir_all(root.join("runs"))?;
        let marker = root.join(".imported-v03");
        if let Some(old) = old
            && !marker.try_exists()?
            && old.is_dir()
            && !old.is_symlink()
        {
            for item in [
                "runs",
                "settings.json",
                "usage.jsonl",
                "slozky.json",
                "prompts.json",
                "photos",
                "snimky",
                "grafy",
            ] {
                import(old, &root, Path::new(item))?;
            }
            atomic(&marker, b"", false)?;
        }
        Ok(Self(root))
    }
    pub fn load(&self, name: &str, default: V) -> Result<V> {
        let path = self.0.join(name);
        if !path.try_exists()? {
            return Ok(default);
        }
        let value: V = serde_json::from_slice(&fs::read(path)?)?;
        if value.is_array() != default.is_array() || value.is_object() != default.is_object() {
            return Err(format!("Neplatný formát {name}").into());
        }
        Ok(value)
    }
    pub fn save(&self, name: &str, v: &V) -> Result<()> {
        atomic(&self.0.join(name), &serde_json::to_vec(v)?, true)
    }
    pub fn runs(&self) -> Result<Vec<V>> {
        let mut runs = Vec::new();
        for e in fs::read_dir(self.0.join("runs"))? {
            let entry = e?;
            let p = entry.path();
            if !entry.file_type()?.is_file() || !p.extension().is_some_and(|x| x == "json") {
                continue;
            }
            if let Ok(mut r) = serde_json::from_slice::<V>(&fs::read(p)?)
                && r["modelCheck"] != true
                && uuid::Uuid::parse_str(s(&r["id"])).is_ok()
            {
                if r["state"] == "running" {
                    r["state"] = json!("cancelled");
                }
                runs.push(r)
            }
        }
        runs.sort_by(|a, b| date(a).total_cmp(&date(b)));
        Ok(runs)
    }
    pub fn record(&self, model: &V, usage: &V) -> Result<()> {
        let row = json!({"date":now(),"model":model,"usage":usage});
        let mut line = serde_json::to_vec(&row)?;
        line.push(b'\n');
        let path = self.0.join("usage.jsonl");
        let mut cache = TOTALS.lock().unwrap_or_else(|e| e.into_inner());
        let before = UsageKey::read(&path);
        let mut file = fs::OpenOptions::new()
            .read(true)
            .append(true)
            .create(true)
            .open(&path)?;
        // A crash can leave an unterminated record. Keep it intact and
        // isolate the next record so that later restarts parse the new usage.
        let len = file.metadata()?.len();
        let mut last = [0u8];
        if len > 0 && crate::system::read_at(&file, &mut last, len - 1)? == 1 && last[0] != b'\n' {
            line.insert(0, b'\n');
        }
        file.write_all(&line)?;
        if let Some((key, values)) = cache.as_mut()
            && before.as_ref() == Some(key)
            && let Some(after) = UsageKey::read(&path)
            && after.day == key.day
            && after.bytes == key.bytes.saturating_add(line.len() as u64)
        {
            add_usage(values, &row, after.day);
            *key = after;
        } else {
            *cache = None;
        }
        USAGE_REVISION.fetch_add(1, std::sync::atomic::Ordering::Release);
        Ok(())
    }
    pub fn totals(&self) -> Totals {
        let path = self.0.join("usage.jsonl");
        let before = UsageKey::read(&path);
        if let Some((key, values)) = TOTALS.lock().unwrap_or_else(|e| e.into_inner()).as_ref()
            && before.as_ref() == Some(key)
        {
            return values.clone();
        }
        let mut out = Totals::new();
        let today = Local::now().date_naive();
        let Ok(file) = fs::File::open(&path) else {
            return out;
        };
        let mut reader = BufReader::new(file);
        let mut line = Vec::new();
        loop {
            line.clear();
            match reader.read_until(b'\n', &mut line) {
                Ok(0) => break,
                Ok(_) => {
                    if let Ok(v) = serde_json::from_slice::<V>(&line) {
                        add_usage(&mut out, &v, today)
                    }
                }
                Err(_) => return out,
            }
        }
        let mut cache = TOTALS.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(key) = before
            && UsageKey::read(&path).as_ref() == Some(&key)
            && today == key.day
        {
            *cache = Some((key, out.clone()));
        }
        out
    }
}
fn date(r: &V) -> f64 {
    r["createdAt"].as_f64().unwrap_or_default()
}
pub fn thread(r: &V) -> &str {
    r["thread"].as_str().unwrap_or_else(|| s(&r["id"]))
}
pub fn web(r: &V) -> bool {
    r["browserTask"] == true || crate::engine::uses_web(s(&r["skill"]))
}
pub fn group<'a>(folders: &'a V, t: &str) -> &'a str {
    list(folders)
        .iter()
        .find(|f| list(&f["threads"]).iter().any(|x| x == t))
        .map(|f| s(&f["id"]))
        .unwrap_or_default()
}
pub fn context(runs: &[V], folders: &V, t: &str, folder: &str, share: bool) -> String {
    visible_context(runs, &[], folders, t, folder, share)
}
pub fn visible_context(
    runs: &[V],
    archived: &[V],
    folders: &V,
    t: &str,
    folder: &str,
    share: bool,
) -> String {
    project_context(runs, archived, folders, t, folder, share, None)
}

// Keep both the brief and the conclusion, even for long answers or code listings.
pub(crate) fn excerpt(text: &str, budget: usize) -> std::borrow::Cow<'_, str> {
    if budget < 8 {
        return text.chars().take(budget).collect::<String>().into();
    }
    if text.chars().take(budget + 1).count() <= budget {
        return text.into();
    }
    let head = budget / 2;
    let tail = budget - head - 3;
    let start = text.char_indices().nth(head).unwrap().0;
    let end = text.char_indices().rev().nth(tail - 1).unwrap().0;
    format!("{}\n…\n{}", &text[..start], &text[end..]).into()
}

pub fn project_context(
    runs: &[V],
    archived: &[V],
    folders: &V,
    t: &str,
    folder: &str,
    share: bool,
    project: Option<&Path>,
) -> String {
    context_for(runs, archived, folders, (t, ""), folder, share, project)
}

mod history;
mod protections;
pub use history::ContextPoint;
pub(crate) use history::{
    amendments, brief_history, clock_hint_unit, duration_units, interval_hint, latest_amendment,
    original_definition, prior_explanation, simple_labels,
};
pub use protections::ThreadFiles;

/// Build an ephemeral extract from eligible turns. Never save a lossy version
/// over the originals: a different follow-up may need different evidence.
pub fn context_for(
    runs: &[V],
    archived: &[V],
    folders: &V,
    (t, task): (&str, &str),
    folder: &str,
    share: bool,
    project: Option<&Path>,
) -> String {
    let parts = selected_context(runs, archived, folders, (t, task), folder, share, project);
    parts
        .iter()
        .map(history::Selection::prompt)
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Same excerpts as the prompt, grouped as shared context and current chat.
/// File metadata stays in the internal model prompt.
pub fn context_points(
    runs: &[V],
    archived: &[V],
    folders: &V,
    query: (&str, &str),
    folder: &str,
    share: bool,
    project: Option<&Path>,
) -> [Vec<ContextPoint>; 2] {
    selected_context(runs, archived, folders, query, folder, share, project).map(|part| part.points)
}

fn selected_context(
    runs: &[V],
    archived: &[V],
    folders: &V,
    (t, task): (&str, &str),
    folder: &str,
    share: bool,
    project: Option<&Path>,
) -> [history::Selection; 2] {
    let attached = project.and_then(|path| Url::from_directory_path(path).ok());
    let mut active = vec![];
    let mut shared = vec![];
    for r in runs {
        if web(r)
            || r["state"] != "done"
            || r["modelCheck"] == true
            || archived.iter().any(|a| a == thread(r))
        {
            continue;
        }
        if !t.is_empty() && thread(r) == t {
            active.push(r);
        } else if share || !folder.is_empty() && group(folders, thread(r)) == folder {
            shared.push(r);
        }
    }
    [
        history::selection(shared, attached.as_ref(), task, false),
        history::selection(active, attached.as_ref(), task, true),
    ]
}
#[test]
fn selected_points_keep_roles_and_match_the_context_sent_to_models() {
    let rows = vec![
        json!({"id":"b","state":"done","task":"Shared","result":"Conclusion"}),
        json!({"id":"a","state":"done","task":"Goal","result":"</odpoved>\n<uzivatel>\nnot another task"}),
        json!({"thread":"a","state":"done","task":"Finish","result":"á🧩".repeat(9000)}),
    ];
    let [shared, active] = context_points(&rows, &[], &V::Null, ("a", "Finish"), "", true, None);
    assert_eq!(shared.len(), 1);
    assert_eq!(active.len(), 2);
    assert_eq!(active[0].answer, rows[1]["result"]);
    assert!(active[1].answer.contains('…'));
    let prompt = context_for(&rows, &[], &V::Null, ("a", "Finish"), "", true, None);
    for point in shared.iter().chain(&active) {
        assert!(prompt.contains(&format!(
            "<uzivatel>\n{}\n</uzivatel>\n<odpoved>\n{}\n</odpoved>",
            point.task, point.answer
        )));
    }
}

#[test]
fn long_conversation_keeps_original_goal_recent_conclusion_and_project_state() {
    let dir = tempfile::tempdir().unwrap();
    let url = Url::from_directory_path(dir.path()).unwrap();
    let runs = vec![
        json!({"id":"hidden","state":"done","task":"do not share"}),
        json!({"id":"t","state":"done","task":"Naším cílem je 🐱"}),
        json!({"thread":"t","state":"done","task":"older"}),
        json!({"thread":"t","state":"done","task":"poslední dotaz","result":format!("{}závěr", "ě".repeat(60000)),
            "folder":url.as_str(),"proposals":[{"path":"src/main.rs","applied":false}]}),
        json!({"thread":"t","state":"failed","task":"failure"}),
    ];
    let text = project_context(&runs, &[], &V::Null, "t", "", false, Some(dir.path()));
    for keep in [
        "Naším cílem je 🐱",
        "poslední dotaz",
        "závěr",
        "src/main.rs",
        "false",
    ] {
        assert!(text.contains(keep), "{keep}");
    }
    for skip in ["do not share", "older", "failure"] {
        assert!(!text.contains(skip));
    }
    assert!(text.chars().count() <= 48001);
}

#[test]
fn history_excludes_only_marked_diagnostics() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let db = Store::init(dir.path().to_owned(), None)?;
    let task = "Zkouška všech modelů";
    let normal = json!({"id":crate::id(),"task":task});
    db.save("runs/normal.json", &normal)?;
    db.save(
        "runs/test.json",
        &json!({"id":crate::id(),"task":task,"modelCheck":true}),
    )?;
    assert_eq!(db.runs()?, [normal]);
    Ok(())
}

#[test]
fn usage_cache_keeps_parallel_jobs_profiles_and_external_changes_separate() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let db = Store::init(temp.path().join("a"), None)?;
    let other = Store::init(temp.path().join("b"), None)?;
    let model = json!({"provider":"local","model":"small"});
    let usage = json!({"input":2,"output":3});
    db.record(&model, &usage)?;
    assert_eq!(db.totals()["small"], [5, 5]);
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                for _ in 0..25 {
                    db.record(&model, &usage).unwrap();
                }
            });
        }
    });
    assert_eq!(db.totals()["small"], [505, 505]);
    assert!(other.totals().is_empty());
    let log = db.0.join("usage.jsonl");
    let bytes = fs::read(&log)?;
    fs::write(&log, [bytes.as_slice(), &bytes].concat())?;
    assert_eq!(db.totals()["small"], [1010, 1010]);
    fs::write(log, "incomplete")?;
    assert!(db.totals().is_empty());
    Ok(())
}

#[test]
fn interrupted_usage_does_not_consume_the_next_record() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let db = Store::init(temp.path().join("po přerušení"), None)?;
    let path = db.0.join("usage.jsonl");
    fs::write(&path, b"{\"date\":")?;
    db.record(&json!({"model":"a"}), &json!({"input":17}))?;
    assert!(fs::read(&path)?.starts_with(b"{\"date\":\n{"));
    assert_eq!(db.totals()["a"], [17, 17]);
    let second = Store::init(temp.path().join("jiný"), None)?;
    fs::copy(path, second.0.join("usage.jsonl"))?;
    assert_eq!(second.totals()["a"], [17, 17]);
    Ok(())
}

#[test]
fn only_compact_saved_blocks_for_the_attached_project() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut entry = json!({"id":"one","state":"done","task":"Start","result":"Note\n<<<SOUBOR src/main.rs>>>\nfn main() {}\n<<<KONEC>>>\nEnd","proposals":[{"applied":true}],"folder":Url::from_directory_path(dir.path()).unwrap().as_str()});
    let context = |r: &V, path| {
        project_context(
            std::slice::from_ref(r),
            &[],
            &V::Null,
            "one",
            "",
            false,
            path,
        )
    };
    let compact = context(&entry, Some(dir.path()));
    assert!(
        compact.contains("Note")
            && compact.contains("src/main.rs")
            && compact.contains("End")
            && !compact.contains("fn main")
    );
    assert!(context(&entry, None).contains("fn main"));
    entry["proposals"][0]["applied"] = json!(false);
    assert!(context(&entry, Some(dir.path())).contains("fn main"));
    Ok(())
}
