//! Project snapshots are separate from the model's disposable text workspace.
use crate::{store::Store, *};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::{Read, Write},
    path::{Component, Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};
const CAP: u64 = 2_000_000_000;
type Index = BTreeMap<String, String>;
// macOS CommonCrypto CommonDigest.h, CC_SHA256_CTX contains 26 CC_LONG values.
#[cfg(unix)]
type Context = [u32; 26];
#[cfg(unix)]
unsafe extern "C" {
    fn CC_SHA256_Init(c: *mut Context) -> i32;
    fn CC_SHA256_Update(c: *mut Context, p: *const u8, n: u32) -> i32;
    fn CC_SHA256_Final(out: *mut u8, c: *mut Context) -> i32;
}
pub(crate) fn file_sha256(path: &Path, stop: &AtomicBool) -> Result<String> {
    let mut budget = u64::MAX;
    let (_, bytes) = digest(path, None, &mut budget, stop)?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}
fn fingerprint(
    path: &Path,
    copy: Option<&mut File>,
    budget: &mut u64,
    stop: &AtomicBool,
) -> Result<String> {
    let (mode, bytes) = digest(path, copy, budget, stop)?;
    Ok(format!("{mode:o}-{bytes:02x?}"))
}
fn digest(
    path: &Path,
    mut copy: Option<&mut File>,
    budget: &mut u64,
    stop: &AtomicBool,
) -> Result<(u32, [u8; 32])> {
    let mut src = system::regular_file(path, false)?;
    let meta = src.metadata()?;
    if !meta.is_file() {
        return Err("Neplatný soubor snímku".into());
    }
    #[cfg(unix)]
    let mut ctx = [0; 26];
    #[cfg(unix)]
    let mut bytes = [0; 32];
    #[cfg(windows)]
    use sha2::{Digest, Sha256};
    #[cfg(windows)]
    let mut hash = Sha256::new();
    let mut buf = vec![0; meta.len().clamp(4096, 128 * 1024) as usize];
    // SAFETY: context and digest match CommonCrypto's declared sizes. Each
    // update reads only the initialized prefix of this bounded buffer.
    #[cfg(unix)]
    unsafe {
        CC_SHA256_Init(&mut ctx);
    }
    loop {
        if stop.load(Ordering::Relaxed) {
            return Err("Zastaveno".into());
        }
        let n = src.read(&mut buf)?;
        if n == 0 {
            break;
        }
        *budget = budget
            .checked_sub(n as u64)
            .ok_or("Záloha všech projektů přesahuje 2 GB.")?;
        #[cfg(unix)]
        unsafe {
            CC_SHA256_Update(&mut ctx, buf.as_ptr(), n as u32);
        }
        #[cfg(windows)]
        hash.update(&buf[..n]);
        if let Some(dst) = copy.as_mut() {
            dst.write_all(&buf[..n])?
        }
    }
    #[cfg(unix)]
    unsafe {
        CC_SHA256_Final(bytes.as_mut_ptr(), &mut ctx);
    }
    #[cfg(windows)]
    let bytes: [u8; 32] = hash.finalize().into();
    #[cfg(windows)]
    let mode = u32::from(meta.permissions().readonly());
    #[cfg(unix)]
    use std::os::unix::fs::PermissionsExt;
    #[cfg(unix)]
    let mode = meta.permissions().mode() & 0o777;
    if let Some(dst) = copy {
        #[cfg(unix)]
        dst.set_permissions(fs::Permissions::from_mode(mode))?;
        dst.sync_all()?
    }
    Ok((mode, bytes))
}
pub fn protected(p: &Path) -> bool {
    p.components().any(|part| {
        let n = part.as_os_str().to_string_lossy().to_lowercase();
        matches!(
            n.as_str(),
            ".ssh"
                | ".gnupg"
                | ".aws"
                | ".codex"
                | ".claude"
                | ".env"
                | ".netrc"
                | ".npmrc"
                | ".git-credentials"
                | "keychain"
                | "keychains"
                | "onzy-accounts"
                | "auth.json"
                | "credentials.json"
        ) || n.starts_with(".env.")
            || [".keychain", ".keychain-db", ".pem", ".key", ".p12"]
                .iter()
                .any(|x| n.ends_with(x))
    })
}
fn scan(
    roots: &[PathBuf],
    target: Option<&Path>,
    cap: u64,
    stop: &AtomicBool,
) -> Result<(Index, u64)> {
    let mut files = Index::new();
    let mut budget = cap;
    for (i, root) in roots.iter().enumerate() {
        let mut dirs = vec![root.clone()];
        while let Some(dir) = dirs.pop() {
            if dir.is_symlink() || dir.canonicalize()? != dir {
                return Err("Změněná cesta při zálohování".into());
            }
            for entry in fs::read_dir(&dir)? {
                let e = entry?;
                let path = e.path();
                let ty = e.file_type()?;
                let name = e.file_name().to_string_lossy().to_lowercase();
                if protected(&path) || name == ".ds_store" || ty.is_symlink() {
                    continue;
                }
                if ty.is_dir() {
                    if !matches!(
                        name.as_str(),
                        ".git" | ".build" | "node_modules" | "deriveddata"
                    ) && !name.ends_with(".app")
                        && !(name == "target" && dir.join("Cargo.toml").exists())
                    {
                        dirs.push(path)
                    }
                    continue;
                }
                if !ty.is_file() {
                    continue;
                }
                let rel = path
                    .strip_prefix(root)?
                    .to_str()
                    .ok_or("Nepodporovaný název souboru")?;
                let key = format!("{i}/{}", rel.replace(std::path::MAIN_SEPARATOR, "/"));
                let mut out = if let Some(base) = target {
                    let dst = base.join(&key);
                    fs::create_dir_all(dst.parent().ok_or("Chybí složka")?)?;
                    Some(File::create_new(dst)?)
                } else {
                    None
                };
                files.insert(key, fingerprint(&path, out.as_mut(), &mut budget, stop)?);
            }
        }
    }
    Ok((files, cap - budget))
}
pub(crate) fn roots(db: &Store, r: &V) -> Result<Vec<PathBuf>> {
    if store::web(r) {
        return Err("Webový úkol nemá přístup k projektům".into());
    }
    let storage = db.0.canonicalize()?;
    let mut result: Vec<PathBuf> = Vec::new();
    for v in std::iter::once(&r["folder"]).chain(list(&r["moreFolders"])) {
        let p = url::Url::parse(s(v))?
            .to_file_path()
            .map_err(|_| "Neplatná cesta")?;
        workspace::validate(&p)?;
        let root = p.canonicalize()?;
        if p.is_symlink()
            || protected(&root)
            || storage.starts_with(&root)
            || (root.starts_with(&storage) && !root.starts_with(storage.join("Projekty")))
            || result
                .iter()
                .any(|prev| root.starts_with(prev) || prev.starts_with(&root))
        {
            return Err("Vyberte samostatné projekty bez překrývání nebo odkazů.".into());
        }
        result.push(root);
    }
    Ok(result)
}
fn safe(base: &Path, key: &str) -> Result<PathBuf> {
    let mut path = base.to_owned();
    for part in Path::new(key).components() {
        let Component::Normal(name) = part else {
            return Err("Neplatná cesta snímku".into());
        };
        path.push(name);
        if path.is_symlink() {
            return Err(format!("Obnova blokována odkazem · {}", path.display()).into());
        }
    }
    if path == base || protected(&path) {
        return Err("Nepovolená cesta".into());
    }
    Ok(path)
}
pub struct Snapshot {
    folder: Store,
    roots: Vec<PathBuf>,
    before: Index,
    key: String,
    size: u64,
}
impl Snapshot {
    pub fn capture(db: &Store, run: &V, stop: &AtomicBool) -> Result<Self> {
        let roots = roots(db, run)?;
        let base = safe(&db.0, "Versions")?;
        fs::create_dir_all(&base)?;
        let tmp = tempfile::tempdir_in(&base)?;
        let (before, size) = scan(&roots, Some(&tmp.path().join("before")), CAP, stop)?;
        let key = id();
        let folder = Store(base.join(&key));
        Store(tmp.path().to_owned()).save("start.json",&json!({"roots":roots,"files":before,"size":size,"run":run["id"],"applied":list(&run["proposals"]).iter().map(|d|d["applied"]==true).collect::<Vec<_>>()}))?;
        fs::rename(tmp.path(), &folder.0)?;
        Ok(Self {
            folder,
            roots,
            before,
            key,
            size,
        })
    }
    pub fn discard(self) -> Result<()> {
        fs::remove_dir_all(self.folder.0)?;
        Ok(())
    }
    pub fn finish(&self, run: &mut V) -> Result<()> {
        let after = if run["wholeMac"] == true || !run["proposals"].is_array() {
            scan(&self.roots, None, u64::MAX, &AtomicBool::new(false))?.0
        } else {
            // During long builds, unrelated user edits must never enter the undo set.
            let mut index = self.before.clone();
            let mut budget = u64::MAX;
            for d in list(&run["proposals"]) {
                let i = d["projectIndex"].as_u64().unwrap_or_default() as usize;
                let rel = s(&d["path"]);
                let key = format!("{i}/{}", rel.replace(std::path::MAIN_SEPARATOR, "/"));
                let file = safe(self.roots.get(i).ok_or("Chybí projekt")?, rel)?;
                let expected = if d["applied"] == true {
                    &d["text"]
                } else {
                    &d["before"]
                };
                if expected.is_string()
                    && file.try_exists()?
                    && fs::read(&file)? == s(expected).as_bytes()
                {
                    index.insert(
                        key,
                        fingerprint(&file, None, &mut budget, &AtomicBool::new(false))?,
                    );
                } else if expected.is_null() && !file.try_exists()? {
                    index.remove(&key);
                }
            }
            index
        };
        let changes = changed(&self.before, &after);
        self.folder.save("after.json", &json!(after))?;
        if !changes.is_empty() {
            run["snapshot"] = json!(self.key);
            run["changes"] = json!(changes);
        }
        if changes.is_empty() {
            fs::remove_dir_all(&self.folder.0)?
        } else {
            let _ = self.prune();
        }
        Ok(())
    }
    fn prune(&self) -> Result<()> {
        let mut older = vec![];
        for entry in fs::read_dir(self.folder.0.parent().ok_or("Chybí úložiště")?)? {
            let entry = entry?;
            let p = entry.path();
            if !entry.file_type()?.is_dir()
                || p == self.folder.0
                || uuid::Uuid::parse_str(&entry.file_name().to_string_lossy()).is_err()
                || !p.join("after.json").is_file()
            {
                continue;
            }
            let data = Store(p.clone()).load("start.json", json!({}))?;
            if let Some(size) = data["size"].as_u64() {
                older.push((entry.metadata()?.modified()?, p, size))
            }
        }
        older.sort_by_key(|v| std::cmp::Reverse(v.0));
        let mut total = self.size;
        for (t, p, n) in older {
            if total.saturating_add(n) > CAP
                || t.elapsed().is_ok_and(|age| age.as_secs() > 30 * 86400)
            {
                fs::remove_dir_all(p)?
            } else {
                total += n
            }
        }
        Ok(())
    }
}
fn changed(before: &Index, after: &Index) -> BTreeSet<String> {
    before
        .keys()
        .chain(after.keys())
        .filter(|k| before.get(*k) != after.get(*k))
        .cloned()
        .collect()
}
fn replace(path: &Path, from: Option<&Path>, expected: Option<&String>) -> Result<()> {
    if let Some(source) = from {
        let parent = path.parent().ok_or("Chybí složka")?;
        fs::create_dir_all(parent)?;
        let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
        let mut budget = u64::MAX;
        let hash = fingerprint(
            source,
            Some(tmp.as_file_mut()),
            &mut budget,
            &AtomicBool::new(false),
        )?;
        if expected != Some(&hash) {
            return Err("Poškozená kopie souboru".into());
        }
        tmp.persist(path)?;
    } else {
        fs::remove_file(path)?
    }
    Ok(())
}
pub fn restore(db: &Store, run: &mut V) -> Result<usize> {
    let roots = roots(db, run)?;
    let key = s(&run["snapshot"]);
    uuid::Uuid::parse_str(key)?;
    let dir = safe(&db.0, &format!("Versions/{key}"))?;
    let folder = Store(dir.clone());
    let start = folder.load("start.json", json!({}))?;
    if start["roots"] != json!(roots) || start["run"] != run["id"] {
        return Err("Záloha patří jinému úkolu".into());
    }
    let before: Index = serde_json::from_value(start["files"].clone())?;
    let after: Index = serde_json::from_value(folder.load("after.json", json!({}))?)?;
    let rollback = tempfile::tempdir_in(&dir)?;
    let mut pending = Vec::new();
    let stop = AtomicBool::new(false);
    let mut remaining = u64::MAX;
    for key in changed(&before, &after) {
        let (idx, rel) = key.split_once('/').ok_or("Neplatný snímek")?;
        let root = roots.get(idx.parse::<usize>()?).ok_or("Neznámý projekt")?;
        let path = safe(root, rel)?;
        let orig = safe(&dir, &format!("before/{key}"))?;
        let undo = rollback.path().join(&key);
        if let Some(hash) = before.get(&key)
            && fingerprint(&orig, None, &mut remaining, &stop)? != *hash
        {
            return Err(format!("Poškozená záloha · {key}").into());
        }
        if let Some(hash) = after.get(&key) {
            fs::create_dir_all(undo.parent().ok_or("Chybí cesta")?)?;
            if fingerprint(
                &path,
                Some(&mut File::create_new(&undo)?),
                &mut remaining,
                &stop,
            )? != *hash
            {
                return Err(format!("Soubor byl později změněn · {key}").into());
            }
        } else if path.try_exists()? {
            return Err(format!("Cesta je obsazena · {key}").into());
        }
        pending.push((key, path, orig, undo));
    }
    for (i, (key, path, orig, _)) in pending.iter().enumerate() {
        let result = (|| -> Result<()> {
            let (idx, rel) = key.split_once('/').ok_or("Neplatná cesta")?;
            if safe(&roots[idx.parse::<usize>()?], rel)? != *path {
                return Err("Změněná cesta".into());
            }
            let current = if path.try_exists()? {
                Some(fingerprint(path, None, &mut remaining, &stop)?)
            } else {
                None
            };
            if current.as_ref() != after.get(key) {
                return Err("Soubor se změnil během obnovy".into());
            }
            replace(
                path,
                before.contains_key(key).then_some(orig.as_path()),
                before.get(key),
            )
        })();
        if let Err(e) = result {
            for (k, p, _, undo) in pending[..i].iter().rev() {
                replace(
                    p,
                    after.contains_key(k).then_some(undo.as_path()),
                    after.get(k),
                )
                .map_err(|r| format!("{e} · Neúplný návrat změn · {r}"))?;
            }
            return Err(e);
        }
    }
    run["snapshot"] = V::Null;
    run["changes"] = json!([]);
    for (i, d) in run["proposals"]
        .as_array_mut()
        .into_iter()
        .flatten()
        .enumerate()
    {
        d["applied"] = json!(start["applied"][i] == true)
    }
    Ok(pending.len())
}

pub fn edit(
    db: &Store,
    run: &mut V,
    stop: &AtomicBool,
    single: Option<(usize, PathBuf)>,
    undo: bool,
) -> Result<usize> {
    let snap = Snapshot::capture(db, run, stop)?;
    if stop.load(Ordering::Relaxed) {
        snap.discard()?;
        return Err("Zastaveno".into());
    }
    let result = if let Some((j, dir)) = single {
        let draft = &mut run["proposals"][j];
        drafts::apply(&dir, draft).map(|()| {
            draft["applied"] = json!(draft["applied"] != true);
            1
        })
    } else {
        drafts::batch(run, undo)
    };
    snap.finish(run)?;
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nested_paths_round_trip() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let root = tmp.path().canonicalize()?;
        let db = Store::init(root.join("data"), None)?;
        let project = root.join("český projekt");
        fs::create_dir_all(project.join("src"))?;
        let path = project.join("src/číslo.txt");
        fs::write(&path, "před")?;
        let mut run = json!({"id":id(),"folder":url::Url::from_directory_path(&project).unwrap().as_str(),"proposals":[{"path":"src/číslo.txt","before":"před","text":"po","applied":false}]});
        let snap = Snapshot::capture(&db, &run, &AtomicBool::new(false))?;
        drafts::batch(&mut run, false)?;
        snap.finish(&mut run)?;
        assert_eq!(list(&run["changes"]).len(), 1);
        assert_eq!(fs::read_to_string(&path)?, "po");
        restore(&db, &mut run)?;
        assert_eq!(fs::read_to_string(&path)?, "před");
        Ok(())
    }
    #[test]
    fn proposal_undo_preserves_parallel_edit_and_detects_damaged_backup() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let root = tmp.path().canonicalize()?;
        let db = Store(root.join("data"));
        let project = root.join("project");
        fs::create_dir(&db.0)?;
        fs::create_dir(&project)?;
        let file = project.join("main.rs");
        let other = project.join("other");
        fs::write(&file, "before")?;
        fs::write(&other, "first")?;
        let mut run = json!({"id":id(),"folder":url::Url::from_directory_path(&project).unwrap().as_str(),"proposals":[{"path":"main.rs","before":"before","text":"after","applied":false}]});
        let snap = Snapshot::capture(&db, &run, &AtomicBool::new(false))?;
        drafts::batch(&mut run, false)?;
        fs::write(&other, "edited during build")?;
        snap.finish(&mut run)?;
        assert_eq!(list(&run["changes"]).len(), 1);
        let copy = snap.folder.0.join("before/0/main.rs");
        fs::write(&copy, "damaged")?;
        assert!(restore(&db, &mut run).is_err());
        assert_eq!(fs::read_to_string(&file)?, "after");
        fs::write(copy, "before")?;
        restore(&db, &mut run)?;
        assert_eq!(fs::read_to_string(&file)?, "before");
        assert_eq!(fs::read_to_string(other)?, "edited during build");
        assert_eq!(run["proposals"][0]["applied"], false);
        Ok(())
    }
    #[test]
    #[cfg(unix)]
    fn binary_conflict_and_undo() -> Result<()> {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir()?;
        let root = tmp.path().canonicalize()?;
        let db = Store(root.join("data"));
        let a = root.join("one");
        let b = root.join("two");
        for dir in [&db.0, &a, &b] {
            fs::create_dir(dir)?
        }
        let file = a.join("bin");
        let other = b.join("file");
        fs::write(&file, [0, 255])?;
        fs::set_permissions(&file, fs::Permissions::from_mode(0o751))?;
        fs::write(&other, "old")?;
        fs::write(b.join(".env"), "ignored")?;
        let stop = AtomicBool::new(false);
        assert!(scan(std::slice::from_ref(&a), None, 1, &stop).is_err());
        let mut run = json!({"id":id(),"folder":url::Url::from_directory_path(&a).unwrap().as_str(),"moreFolders":[url::Url::from_directory_path(&b).unwrap().as_str()]});
        let snap = Snapshot::capture(&db, &run, &stop)?;
        assert_eq!(snap.size, 5);
        fs::remove_file(&file)?;
        fs::write(a.join("new"), "new")?;
        fs::write(&other, "after")?;
        snap.finish(&mut run)?;
        fs::write(&other, "conflict")?;
        assert!(restore(&db, &mut run).is_err());
        assert!(!file.exists());
        assert!(a.join("new").exists());
        fs::write(&other, "after")?;
        std::os::unix::fs::symlink(&other, &file)?;
        assert!(restore(&db, &mut run).is_err());
        fs::remove_file(&file)?;
        assert_eq!(restore(&db, &mut run)?, 3);
        assert_eq!(fs::read(&file)?, [0, 255]);
        assert_eq!(file.metadata()?.permissions().mode() & 0o777, 0o751);
        assert!(!a.join("new").exists());
        assert_eq!(fs::read_to_string(other)?, "old");
        Ok(())
    }
}
