//! Keep the installed bundle path (including Dock aliases) across releases.
//! The temporary directory and the application must be on the same volume.
use super::{VERSION, Version};
use onzy::{
    Result,
    lang::tr,
    transfer::{Package, Progress},
};
use std::{
    ffi::CString,
    fs::{self, File},
    os::unix::{
        ffi::OsStrExt,
        fs::{MetadataExt, PermissionsExt},
    },
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicBool, Ordering},
};

const APP: &str = "OnZy.app";
const EXECUTABLE: &str = "Contents/MacOS/OnZy";
const ID: &str = "local.onzy.app.v04";

fn installed() -> Result<PathBuf> {
    let exe = std::env::current_exe()?.canonicalize()?;
    let bundle = exe.ancestors().nth(3).ok_or("OnZy.app")?;
    if bundle.extension().is_none_or(|e| e != "app") || bundle.join(EXECUTABLE) != exe {
        return Err(tr("Spusťte OnZy ze složky Aplikace.").into());
    }
    Ok(bundle.to_owned())
}

fn validate(app: &Path, version: &str) -> Result<()> {
    let invalid = tr("Balíček neodpovídá aplikaci OnZy nebo očekávané verzi.");
    if !app.symlink_metadata()?.is_dir() || !app.join(EXECUTABLE).symlink_metadata()?.is_file() {
        return Err(invalid.into());
    }
    let output = Command::new("/usr/bin/plutil")
        .args(["-convert", "json", "-o", "-"])
        .arg(app.join("Contents/Info.plist"))
        .output()?;
    if !output.status.success() {
        return Err(invalid.into());
    }
    let plist: serde_json::Value = serde_json::from_slice(&output.stdout)?;
    if plist["CFBundleIdentifier"] != ID
        || plist["CFBundleExecutable"] != "OnZy"
        || plist["CFBundleShortVersionString"] != version
        || plist["CFBundleVersion"] != version
        || !Command::new("/usr/bin/codesign")
            .args(["--verify", "--deep", "--strict"])
            .arg(app)
            .output()?
            .status
            .success()
    {
        return Err(invalid.into());
    }
    Ok(())
}

/// Make a local developer copy. Never replace or launch the currently running bundle.
pub(crate) fn repair_bundle(
    binary: &Path,
    db: &onzy::store::Store,
    stop: &AtomicBool,
) -> Result<Option<PathBuf>> {
    let Ok(source) = installed() else {
        return Ok(None);
    };
    validate(&source, VERSION)?;
    let parent = db.0.join("Repairs");
    fs::create_dir_all(&parent)?;
    if !parent.symlink_metadata()?.is_dir() {
        return Err("Invalid repair directory".into());
    }
    let stage = tempfile::Builder::new()
        .permissions(fs::Permissions::from_mode(0o700))
        .prefix("build-")
        .tempdir_in(parent)?;
    let app = stage.path().join(APP);
    let run = |cmd: &mut Command| -> Result<()> {
        if stop.load(Ordering::Relaxed) {
            return Err(tr("Zastaveno").into());
        }
        let out = cmd.output()?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).into_owned().into());
        }
        Ok(())
    };
    run(Command::new("/usr/bin/ditto")
        .arg("--norsrc")
        .arg(source)
        .arg(&app))?;
    let dest = app.join(EXECUTABLE);
    if !binary.symlink_metadata()?.is_file() || !dest.symlink_metadata()?.is_file() {
        return Err("Invalid executable".into());
    }
    fs::remove_file(&dest)?;
    run(Command::new("/usr/bin/strip")
        .args(["-S", "-x", "-o"])
        .arg(&dest)
        .arg(binary))?;
    run(Command::new("/usr/bin/codesign")
        .args(["--force", "--sign", "-"])
        .arg(&app))?;
    validate(&app, VERSION)?;
    let _ = stage.keep();
    Ok(Some(app))
}

pub(super) struct Prepared {
    work: tempfile::TempDir,
    target: PathBuf,
    identity: (u64, u64),
    version: String,
}

fn identity(path: &Path) -> Result<(u64, u64)> {
    let metadata = path.symlink_metadata()?;
    Ok((metadata.dev(), metadata.ino()))
}

pub(super) fn prepare(
    package: &Package,
    progress: &Progress,
    stop: &AtomicBool,
) -> Result<Prepared> {
    let target = installed()?;
    let update = Prepared::new(target, package.version())?;
    let zip = update.work.path().join("package.zip");
    package.fetch_verified(&zip, progress, stop)?;
    progress.stage(tr("Ověřuji aplikaci…"));
    update.unpack(&zip)?;
    if stop.load(Ordering::Relaxed) {
        return Err(tr("Zastaveno").into());
    }
    Ok(update)
}

impl Prepared {
    fn new(target: PathBuf, version: &str) -> Result<Self> {
        if Version::parse(version)? <= Version::parse(VERSION)? {
            return Err(tr("Používáte aktuální verzi.").into());
        }
        let identity = identity(&target)?;
        validate(&target, VERSION)?;
        let parent = target.parent().ok_or("OnZy.app")?;
        let work = tempfile::Builder::new()
            .permissions(fs::Permissions::from_mode(0o700))
            .prefix(".onzy-")
            .tempdir_in(parent)
            .map_err(|_| {
                tr("Do složky aplikace nelze zapisovat. Použijte instalátor z GitHubu.")
            })?;
        Ok(Self {
            work,
            target,
            identity,
            version: version.into(),
        })
    }

    fn unpack(&self, zip: &Path) -> Result<()> {
        // Only the CLI alias in our signed bundle may be a symlink.
        let mut archive = zip::ZipArchive::new(File::open(zip)?)?;
        let invalid = tr("Balíček neodpovídá aplikaci OnZy nebo očekávané verzi.");
        if archive.len() > 4096 {
            return Err(invalid.into());
        }
        // ditto uses ZIP data descriptors. The archive-wide size is None,
        // but the central directory still supplies the size of each entry.
        let mut remaining = 1024u64 * 1024 * 1024;
        for i in 0..archive.len() {
            let item = archive.by_index(i)?;
            remaining = remaining.checked_sub(item.size()).ok_or(invalid)?;
            let name = item.enclosed_name().ok_or(invalid)?;
            if !name.starts_with(APP)
                || name
                    .components()
                    .any(|c| matches!(c, std::path::Component::ParentDir))
                || (item.is_symlink()
                    && (name != Path::new("OnZy.app/Contents/MacOS/onzy-cli")
                        || item.size() != 4
                        || std::io::read_to_string(item)? != "OnZy"))
            {
                return Err(invalid.into());
            }
        }
        if !Command::new("/usr/bin/ditto")
            .args(["-x", "-k"])
            .arg(zip)
            .arg(self.work.path())
            .status()?
            .success()
        {
            return Err(invalid.into());
        }
        validate(&self.work.path().join(APP), &self.version)
    }

    pub(super) fn install(self) -> Result<()> {
        self.replace(|path| {
            Ok(Command::new("/usr/bin/open")
                .arg("-n")
                .arg(path)
                .status()?
                .success())
        })
    }

    fn replace(self, launch: impl FnOnce(&Path) -> std::io::Result<bool>) -> Result<()> {
        let staged = self.work.path().join(APP);
        validate(&staged, &self.version)?;
        validate(&self.target, VERSION)?;
        if identity(&self.target)? != self.identity {
            return Err(tr("Aplikace se během aktualizace změnila.").into());
        }
        swap(&self.target, &staged)?;
        if !launch(&self.target).unwrap_or(false) {
            if let Err(e) = swap(&self.target, &staged) {
                // Never let TempDir delete the previous bundle if rollback failed.
                let _ = self.work.keep();
                return Err(format!("{e} · {}", staged.display()).into());
            }
            return Err(
                tr("Novou verzi se nepodařilo spustit. Původní verze byla obnovena.").into(),
            );
        }
        // A package installed by macOS Installer can belong to root.
        if staged.metadata().map(|m| m.uid()).ok()
            != self.work.path().metadata().map(|m| m.uid()).ok()
        {
            let _ = trash(&staged);
        }
        Ok(())
    }
}

fn swap(a: &Path, b: &Path) -> std::io::Result<()> {
    let a = CString::new(a.as_os_str().as_bytes())?;
    let b = CString::new(b.as_os_str().as_bytes())?;
    // SAFETY: both nul-terminated paths live until the atomic rename returns.
    if unsafe { libc::renamex_np(a.as_ptr(), b.as_ptr(), libc::RENAME_SWAP) } == 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}

fn trash(path: &Path) -> Result<()> {
    use objc2_foundation::{NSFileManager, NSURL};
    let url = NSURL::from_file_path(path).ok_or("OnZy.app")?;
    NSFileManager::defaultManager()
        .trashItemAtURL_resultingItemURL_error(&url, None)
        .map_err(|e| e.to_string().into())
}

// 0.6.6 and earlier used a different Finder name per build. Only offer these
// exact, verified siblings once. Other locations and renamed copies are private.
fn legacy_version(path: &Path) -> Option<&str> {
    let v = path
        .file_name()?
        .to_str()?
        .strip_prefix("OnZy ")?
        .strip_suffix(".app")?;
    let parsed = Version::parse(v).ok()?;
    (parsed.pre.is_empty()
        && parsed.build.is_empty()
        && parsed < Version::new(0, 6, 7)
        && validate(path, v).is_ok())
    .then_some(v)
}

fn running(path: &Path) -> bool {
    use objc2_app_kit::NSRunningApplication;
    use objc2_foundation::NSString;
    // Finder and Launch Services may use different Unicode normalization.
    let Ok(candidate) = identity(path) else {
        return true;
    };
    NSRunningApplication::runningApplicationsWithBundleIdentifier(&NSString::from_str(ID))
        .iter()
        .any(|app| {
            app.bundleURL()
                .and_then(|url| url.to_file_path())
                .and_then(|p| identity(&p).ok())
                .is_none_or(|id| id == candidate)
        })
}

pub(super) fn migrate(db: &onzy::store::Store) -> Result<()> {
    use rfd::{MessageButtons, MessageDialog, MessageDialogResult};
    const MARKER: &str = "legacy-apps.json";
    let Ok(target) = installed() else {
        return Ok(());
    };
    let Some(parent) = target.parent() else {
        return Ok(());
    };
    if target.file_name().is_none_or(|name| name != APP)
        || !(parent == Path::new("/Applications")
            || std::env::var_os("HOME")
                .is_some_and(|home| parent == Path::new(&home).join("Applications")))
        || db.0.join(MARKER).exists()
    {
        return Ok(());
    }
    let old: Vec<_> = fs::read_dir(parent)?
        .flatten()
        .map(|e| e.path())
        .filter(|path| legacy_version(path).is_some() && !running(path))
        .collect();
    if old.is_empty() {
        return Ok(());
    }
    validate(&target, VERSION)?;
    let names = old
        .iter()
        .map(|p| p.display().to_string())
        .collect::<Vec<_>>()
        .join("\n");
    let remove = tr("Přesunout do koše");
    let choice = MessageDialog::new().set_title(tr("Starší verze OnZy"))
        .set_description(format!("{}\n\n{names}", tr("OnZy.app je připravená. Přesunout starší kopie do koše? Historie i nastavení zůstanou zachované.")))
        .set_buttons(MessageButtons::OkCancelCustom(remove.into(),tr("Ponechat").into())).show();
    if choice == MessageDialogResult::Custom(remove.into()) {
        for path in old {
            if legacy_version(&path).is_some() && !running(&path) {
                trash(&path)?;
            }
        }
    }
    db.save(MARKER, &serde_json::Value::Bool(true))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    // Real ad-hoc bundles and ditto archives, never the installed OnZy.
    fn fixture(app: &Path, version: &str, id: &str) -> Result<()> {
        fs::create_dir_all(app.join("Contents/MacOS"))?;
        fs::copy("/usr/bin/true", app.join(EXECUTABLE))?;
        symlink("OnZy", app.join("Contents/MacOS/onzy-cli"))?;
        fs::write(
            app.join("Contents/Info.plist"),
            format!(
                r#"<plist version="1.0"><dict>
<key>CFBundleExecutable</key><string>OnZy</string>
<key>CFBundleIdentifier</key><string>{id}</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>{version}</string>
<key>CFBundleVersion</key><string>{version}</string></dict></plist>"#
            ),
        )?;
        let out = Command::new("/usr/bin/codesign")
            .args(["--force", "--sign", "-"])
            .arg(app)
            .output()?;
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        Ok(())
    }

    fn staged(dir: &Path) -> Result<Prepared> {
        let target = dir.join("Moje aplikace").join(APP);
        fixture(&target, VERSION, ID)?;
        let update = Prepared::new(target, "999.0.0")?;
        let app = dir.join(APP);
        fixture(&app, "999.0.0", ID)?;
        let zip = dir.join("package.zip");
        assert!(
            Command::new("/usr/bin/ditto")
                .args(["-c", "-k", "--keepParent", "--norsrc"])
                .arg(app)
                .arg(&zip)
                .status()?
                .success()
        );
        update.unpack(&zip)?;
        Ok(update)
    }

    #[test]
    fn in_place_update_preserves_path_and_siblings() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let update = staged(tmp.path())?;
        let path = update.target.clone();
        let other = path.with_file_name("projekt");
        fs::write(&other, "test")?;
        update.replace(|new| {
            assert_eq!(path, new);
            assert!(validate(new, "999.0.0").is_ok());
            Ok(true)
        })?;
        validate(&path, "999.0.0")?;
        assert_eq!(fs::read_to_string(other)?, "test");
        assert_eq!(fs::read_dir(path.parent().unwrap())?.count(), 2);
        Ok(())
    }

    #[test]
    fn launch_failure_restores_original() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let update = staged(tmp.path())?;
        let path = update.target.clone();
        let old = identity(&path)?;
        assert!(update.replace(|_| Ok(false)).is_err());
        assert_eq!(identity(&path)?, old);
        validate(&path, VERSION)
    }

    #[test]
    fn refuses_downgrades_wrong_bundle_and_modified_staging() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let update = staged(tmp.path())?;
        let path = update.target.clone();
        assert!(Prepared::new(path.clone(), VERSION).is_err());
        assert!(Prepared::new(path.clone(), "0.0.1").is_err());
        let next = update.work.path().join(APP);
        assert!(validate(&next, VERSION).is_err());
        fs::write(next.join(EXECUTABLE), b"broken")?;
        assert!(update.replace(|_| panic!("must not launch")).is_err());
        validate(&path, VERSION)?;
        let sibling = path.with_file_name("OnZy 0.6.5.app");
        fixture(&sibling, "0.6.5", "other.app")?;
        assert!(legacy_version(&sibling).is_none());
        Ok(())
    }

    #[test]
    fn migration_ignores_links_renamed_and_newer_apps() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let old = tmp.path().join("OnZy 0.6.5.app");
        fixture(&old, "0.6.5", ID)?;
        assert_eq!(legacy_version(&old), Some("0.6.5"));
        let renamed = tmp.path().join("Archiv.app");
        fs::rename(&old, &renamed)?;
        symlink(&renamed, &old)?;
        assert!(legacy_version(&old).is_none());
        assert!(legacy_version(&renamed).is_none());
        let new = tmp.path().join("OnZy 1.0.0.app");
        fixture(&new, "1.0.0", ID)?;
        assert!(legacy_version(&new).is_none());
        Ok(())
    }
}
