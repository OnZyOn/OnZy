//! NSIS must wait for the GUI process to release its executable and DLLs.
use onzy::{
    Result,
    lang::tr,
    transfer::{Package, Progress},
};
use std::{
    ffi::OsString, os::windows::process::CommandExt, path::PathBuf, process::Command,
    sync::atomic::AtomicBool,
};

pub(super) struct Prepared {
    directory: PathBuf,
    installer: PathBuf,
    package: Package,
}

pub(super) fn prepare(
    package: &Package,
    progress: &Progress,
    stop: &AtomicBool,
) -> Result<Prepared> {
    let exe = std::env::current_exe()?;
    let directory = exe.parent().ok_or("OnZy.exe")?.to_owned();
    if exe
        .file_name()
        .is_none_or(|name| !name.eq_ignore_ascii_case("OnZy.exe"))
        || !directory.join("onzy_media.pyd").is_file()
        || !directory.join("WebView2Loader.dll").is_file()
    {
        return Err(tr("Balíček neodpovídá aplikaci OnZy nebo očekávané verzi.").into());
    }
    tempfile::tempdir_in(&directory)
        .map_err(|_| tr("Do složky aplikace nelze zapisovat. Použijte instalátor z GitHubu."))?;
    let installer = package.download(progress, stop)?;
    Ok(Prepared {
        directory,
        installer,
        package: package.clone(),
    })
}

impl Prepared {
    pub(super) fn install(self) -> Result<()> {
        self.package
            .verify(&self.installer, &AtomicBool::new(false))?;
        let mut cmd = Command::new(self.installer);
        cmd.arg(format!("/ONZYUPDATE={}", std::process::id()));
        // The portable distribution has no uninstaller or Start Menu entry.
        if !self.directory.join("Uninstall.exe").is_file() {
            cmd.arg("/PORTABLE");
        }
        // NSIS requires /D to be the last argument, unquoted even with spaces.
        let mut dest = OsString::from("/D=");
        dest.push(&self.directory);
        cmd.raw_arg(dest).spawn()?;
        Ok(())
    }
}
