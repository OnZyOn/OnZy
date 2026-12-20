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
        let mut line = serde_json::to_vec(&json!({"date":now(),"model":model,"usage":usage}))?;
        line.push(b'\n');
        fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(self.0.join("usage.jsonl"))?
            .write_all(&line)?;
        USAGE_REVISION.fetch_add(1, std::sync::atomic::Ordering::Release);
        Ok(())
    }
    pub fn totals(&self) -> std::collections::BTreeMap<String, [u64; 2]> {
        let mut out = std::collections::BTreeMap::new();
        let today = Local::now().date_naive();
        let Ok(file) = fs::File::open(self.0.join("usage.jsonl")) else {
            return out;
        };
        let mut reader = BufReader::new(file);
        let mut line = Vec::new();
        loop {
            line.clear();
            if !matches!(reader.read_until(b'\n',&mut line),Ok(n) if n>0) {
                break;
            }
            let Ok(v) = serde_json::from_slice::<V>(&line) else {
                continue;
            };
            let Some(date) = Local
                .timestamp_opt(
                    (v["date"].as_f64().unwrap_or_default() + 978307200.) as i64,
                    0,
                )
                .single()
            else {
                continue;
            };
            if (date.year(), date.month()) != (today.year(), today.month()) {
                continue;
            }
            let n = v["usage"]["input"].as_u64().unwrap_or_default()
                + v["usage"]["output"].as_u64().unwrap_or_default();
            let row = out
                .entry(s(&v["model"]["model"]).to_owned())
                .or_insert([0, 0]);
            row[1] += n;
            if date.day() == today.day() {
                row[0] += n
            }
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
    let mut parts = vec![];
    for same in [false, true] {
        let mut left = if same { 48000 } else { 24000 };
        let mut lines = vec![];
        for r in runs.iter().rev().filter(|r| {
            !web(r)
                && r["state"] == "done"
                && !archived.iter().any(|a| a == thread(r))
                && (thread(r) == t) == same
        }) {
            if !same && !(share || !folder.is_empty() && group(folders, thread(r)) == folder) {
                continue;
            }
            let line = format!(
                "<uzivatel>\n{}\n</uzivatel>\n<odpoved>\n{}\n</odpoved>",
                s(&r["task"]),
                s(&r["result"])
            )
            .chars()
            .take(left)
            .collect::<String>();
            left -= line.chars().count();
            lines.push(line);
            if left == 0 {
                break;
            }
        }
        parts.extend(lines.into_iter().rev())
    }
    parts.join("\n")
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
