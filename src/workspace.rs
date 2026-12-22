//! Work on disposable copies. Changes are presented as per-file diffs with conflict checks.
use crate::*;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};
pub struct Workspace {
    dir: tempfile::TempDir,
    original: BTreeMap<PathBuf, String>,
}
pub fn validate(root: &Path) -> Result<()> {
    let real = root.canonicalize()?;
    if !real.is_dir()
        || real.parent().is_none()
        || std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
            .is_some_and(|home| Path::new(&home).canonicalize().is_ok_and(|p| real == p))
        || real.components().any(|c| {
            matches!(
                c.as_os_str().to_string_lossy().to_lowercase().as_str(),
                ".ssh"
                    | ".gnupg"
                    | ".codex"
                    | ".claude"
                    | "onzy-accounts"
                    | "keychains"
                    | "keychain"
            )
        })
    {
        return Err("Vyberte samostatnou nechráněnou složku projektu.".into());
    }
    Ok(())
}
fn files(root: &Path, stop: &AtomicBool) -> Result<BTreeMap<PathBuf, String>> {
    let mut budget = 64 * 1024 * 1024;
    let mut result = BTreeMap::new();
    let mut queue = vec![PathBuf::new()];
    while let Some(sub) = queue.pop() {
        for entry in fs::read_dir(root.join(sub))? {
            if stop.load(Ordering::Relaxed) {
                return Err("Zastaveno".into());
            }
            let e = entry?;
            let name = e.file_name().to_string_lossy().to_lowercase();
            if name.starts_with('.')
                || backup::protected(Path::new(&name))
                || matches!(
                    name.as_str(),
                    "target"
                        | "node_modules"
                        | "build"
                        | "dist"
                        | "vendor"
                        | "onzy-accounts"
                        | "keychains"
                        | "credentials.json"
                        | "auth.json"
                )
                || name.ends_with(".pem")
                || name.ends_with(".key")
            {
                continue;
            }
            let path = e.path();
            let rel = path.strip_prefix(root)?.to_path_buf();
            let ty = e.file_type()?;
            if ty.is_dir() {
                queue.push(rel);
                continue;
            }
            if !ty.is_file() || e.metadata()?.len() > 1024 * 1024 {
                continue;
            }
            let Ok(body) = fs::read_to_string(path) else {
                continue;
            };
            if body.contains('\0') {
                continue;
            }
            if body.len() > budget || result.len() >= 10000 {
                return Err("Projekt je příliš velký. Vyberte menší složku.".into());
            }
            budget -= body.len();
            result.insert(rel, body);
        }
    }
    Ok(result)
}
impl Workspace {
    pub fn new(source: &Path, stop: &AtomicBool) -> Result<Self> {
        validate(source)?;
        Self::many(&[source.to_owned()], stop)
    }
    pub fn many(roots: &[PathBuf], stop: &AtomicBool) -> Result<Self> {
        if roots.is_empty() || roots.len() > 12 {
            return Err("Vyberte jednu až dvanáct složek".into());
        }
        let mut original = BTreeMap::new();
        let mut size = 0;
        let dir = tempfile::tempdir()?;
        for (i, source) in roots.iter().enumerate() {
            validate(source)?;
            let base = if roots.len() > 1 {
                PathBuf::from(format!("projekt-{}", i + 1))
            } else {
                PathBuf::new()
            };
            fs::create_dir_all(dir.path().join(&base))?;
            for (name, text) in files(source, stop)? {
                size += text.len();
                if size > 64 * 1024 * 1024 {
                    return Err("Složky jsou příliš velké".into());
                }
                let rel = base.join(&name);
                let path = dir.path().join(&rel);
                fs::create_dir_all(path.parent().ok_or("Chybí složka")?)?;
                fs::write(&path, &text)?;
                fs::set_permissions(path, fs::metadata(source.join(name))?.permissions())?;
                original.insert(rel, text);
            }
        }
        Ok(Self { dir, original })
    }
    pub fn path(&self) -> &Path {
        self.dir.path()
    }
    pub(crate) fn sources(&self) -> &BTreeMap<PathBuf, String> {
        &self.original
    }
    pub fn proposals(&self, stop: &AtomicBool) -> Result<Vec<V>> {
        let after = files(self.path(), stop)?;
        let mut changes = vec![];
        for (path, text) in after {
            let before = self.original.get(&path);
            if before != Some(&text) {
                changes.push(json!({"path":path,"before":before,"text":text,"applied":false}));
            }
        }
        Ok(changes)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn changes_are_only_proposals() -> Result<()> {
        let stop = AtomicBool::new(false);
        let source = tempfile::tempdir()?;
        fs::write(source.path().join("file"), "before")?;
        fs::write(source.path().join(".env"), "ignored")?;
        let work = Workspace::new(source.path(), &stop)?;
        assert!(!work.path().join(".env").exists());
        fs::write(work.path().join("file"), "after")?;
        let p = work.proposals(&stop)?;
        assert_eq!(p.len(), 1);
        assert_eq!(fs::read_to_string(source.path().join("file"))?, "before");
        drafts::apply(source.path(), &p[0])?;
        assert_eq!(fs::read_to_string(source.path().join("file"))?, "after");
        Ok(())
    }
}
