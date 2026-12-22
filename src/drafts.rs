//! Validate file proposals before manual or automatic application. Keep both versions for undo.
use crate::*;
use std::{
    fs,
    io::Write,
    path::{Component, Path},
};

pub(crate) fn target(root: &Path, name: &str) -> Result<std::path::PathBuf> {
    let root = root.canonicalize()?;
    let mut path = root.clone();
    for component in Path::new(name).components() {
        let Component::Normal(part) = component else {
            return Err("Neplatná cesta".into());
        };
        if part.to_string_lossy().starts_with('.') {
            return Err("Skrytý soubor".into());
        }
        path.push(part);
        if path.is_symlink() {
            return Err("Symbolický odkaz".into());
        }
    }
    if backup::protected(&path) {
        return Err("Nepovolená cesta".into());
    }
    if path == root || path.is_dir() {
        return Err("Chybí název souboru".into());
    }
    Ok(path)
}

/// Keep the surrounding explanation and paths. Call only when the actual
/// content is available separately (the diff or the same saved project).
pub(crate) fn file_index(text: &str) -> std::borrow::Cow<'_, str> {
    let Some((head, rest)) = text.split_once("<<<SOUBOR ") else {
        return text.into();
    };
    let mut out = head.to_owned();
    for block in rest.split("<<<SOUBOR ") {
        if let Some((path, body)) = block.split_once(">>>")
            && !path.contains('\n')
            && let Some((_, tail)) = body.split_once("<<<KONEC>>>")
        {
            out.push_str(&format!("[soubor: {path}]{tail}"));
        } else {
            out.push_str("<<<SOUBOR ");
            out.push_str(block);
        }
    }
    out.into()
}

fn proposal(root: &Path, block: &str) -> Option<V> {
    let (name, rest) = block
        .split_once(">>>\n")
        .or_else(|| block.split_once(">>>\r\n"))?;
    let (body, _) = rest.split_once("<<<KONEC>>>")?;
    let path = target(root, name).ok()?;
    let original = if path.try_exists().ok()? {
        if !path.is_file() || path.metadata().ok()?.len() > 1024 * 1024 {
            return None;
        }
        Some(fs::read_to_string(path).ok()?)
    } else {
        None
    };
    Some(json!({"path":name,"text":body,"before":original,"applied":false}))
}

// Manual review can inspect individual valid blocks. Never commit a partial
// set automatically if a path is unsafe or the response was cut short.
pub(crate) fn checked_proposals(root: &Path, text: &str, strict: bool) -> Result<Vec<V>> {
    let mut changes = Vec::new();
    for (index, block) in text.split("<<<SOUBOR ").skip(1).enumerate() {
        let parsed = (index < 30).then(|| proposal(root, block)).flatten();
        match parsed {
            Some(d) if d["before"] != d["text"] => changes.push(d),
            None if strict => {
                return Err("Neúplná nebo neplatná sada souborů. Nic se neuložilo.".into());
            }
            _ => {}
        }
    }
    Ok(changes)
}

pub fn proposals(root: &Path, text: &str) -> Vec<V> {
    checked_proposals(root, text, false).unwrap_or_default()
}
pub fn apply(root: &Path, draft: &V) -> Result<()> {
    let path = target(root, s(&draft["path"]))?;
    let undo = draft["applied"] == true;
    let (before, after) = if undo {
        (&draft["text"], &draft["before"])
    } else {
        (&draft["before"], &draft["text"])
    };
    let exists = path.try_exists()?;
    if exists != before.is_string() || exists && fs::read_to_string(&path)? != s(before) {
        return Err("Soubor se mezitím změnil. Nic jsem nepřepsal.".into());
    }
    if undo && after.is_null() {
        // Keep the new file as a backup instead of deleting it.
        fs::rename(&path, path.with_file_name(format!(".onzy-{}", id())))?;
        return Ok(());
    }
    let parent = path.parent().ok_or("Neplatná cesta")?;
    fs::create_dir_all(parent)?;
    let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
    tmp.write_all(after.as_str().ok_or("Chybí návrh")?.as_bytes())?;
    if exists {
        tmp.as_file()
            .set_permissions(fs::metadata(&path)?.permissions())?;
        tmp.persist(path)?;
    } else {
        tmp.persist_noclobber(path)?;
    }
    Ok(())
}

/// Preflight every target before changing any of them. A concurrent modification
/// during the write phase is checked again by apply and triggers compensation.
pub fn batch(run: &mut V, undo: bool) -> Result<usize> {
    let mut paths = std::collections::BTreeSet::new();
    let mut pending = Vec::new();
    if store::web(run) {
        return Err("Webový úkol nemůže upravovat projekty".into());
    }
    for (i, d) in list(&run["proposals"]).iter().enumerate() {
        if (d["applied"] == true) != undo {
            continue;
        }
        let idx = d["projectIndex"].as_u64().unwrap_or_default() as usize;
        let v = if idx == 0 {
            &run["folder"]
        } else {
            &run["moreFolders"][idx - 1]
        };
        let root = url::Url::parse(s(v))?
            .to_file_path()
            .map_err(|_| "Neplatná cesta")?;
        workspace::validate(&root)?;
        let path = target(&root, s(&d["path"]))?;
        if !paths.insert(path.clone()) {
            return Err("Dva návrhy mění stejný soubor".into());
        }
        let before = if undo { &d["text"] } else { &d["before"] };
        if path.try_exists()? != before.is_string()
            || before.is_string() && fs::read_to_string(&path)? != s(before)
        {
            return Err(format!("Soubor {} se změnil, nic nebylo zapsáno.", path.display()).into());
        }
        pending.push((i, root));
    }
    for (n, (i, root)) in pending.iter().enumerate() {
        if let Err(e) = apply(root, &run["proposals"][*i]) {
            let mut failures = vec![];
            for (prev, dir) in pending[..n].iter().rev() {
                let d = &mut run["proposals"][*prev];
                if let Err(e) = apply(dir, d) {
                    failures.push(e.to_string())
                } else {
                    d["applied"] = json!(undo)
                }
            }
            if failures.is_empty() {
                return Err(e);
            }
            return Err(format!("{e}. Neúplný návrat změn · {}", failures.join(" · ")).into());
        }
        run["proposals"][*i]["applied"] = json!(!undo);
    }
    Ok(pending.len())
}
#[test]
fn multi_root_preflight_and_undo() -> Result<()> {
    let a = tempfile::tempdir()?;
    let b = tempfile::tempdir()?;
    let url = |d: &tempfile::TempDir| url::Url::from_directory_path(d.path()).unwrap().to_string();
    fs::write(b.path().join("b"), "conflict")?;
    let mut run = json!({"folder":url(&a),"moreFolders":[url(&b)],"proposals":[{"path":"a","text":"first"},{"projectIndex":1,"path":"b","before":"old","text":"second"}]});
    assert!(batch(&mut run, false).is_err());
    assert!(!a.path().join("a").exists());
    fs::write(b.path().join("b"), "old")?;
    assert_eq!(batch(&mut run, false)?, 2);
    assert_eq!(fs::read_to_string(b.path().join("b"))?, "second");
    assert_eq!(batch(&mut run, true)?, 2);
    assert_eq!(fs::read_to_string(b.path().join("b"))?, "old");
    assert!(!a.path().join("a").exists());
    Ok(())
}
