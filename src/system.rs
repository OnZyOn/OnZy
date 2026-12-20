//! OS-specific process and file handling shared by desktop and CLI.
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Child, Command},
};
pub fn curl_command() -> Command {
    let cmd = Command::new(curl());
    #[cfg(windows)]
    let cmd = {
        use std::os::windows::process::CommandExt;
        let mut hidden = cmd;
        hidden.creation_flags(0x08000000);
        hidden
    };
    cmd
}
fn curl() -> PathBuf {
    #[cfg(windows)]
    {
        system_dir().join("curl.exe")
    }
    #[cfg(unix)]
    {
        "/usr/bin/curl".into()
    }
}
#[cfg(windows)]
pub fn system_dir() -> PathBuf {
    PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into()))
        .join("System32")
}
pub fn executable(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        path.metadata()
            .is_ok_and(|f| f.is_file() && f.permissions().mode() & 0o111 != 0)
    }
    #[cfg(windows)]
    {
        path.is_file()
            && path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
    }
}
pub fn prepare(cmd: &mut Command) {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
        for key in [
            "SystemRoot",
            "WINDIR",
            "USERPROFILE",
            "APPDATA",
            "LOCALAPPDATA",
            "ProgramData",
            "ProgramFiles",
            "ProgramFiles(x86)",
            "TEMP",
            "TMP",
            "PATHEXT",
            "COMSPEC",
            "HOMEDRIVE",
            "HOMEPATH",
            "USERNAME",
            "PROCESSOR_ARCHITECTURE",
            "NUMBER_OF_PROCESSORS",
        ] {
            if let Some(value) = std::env::var_os(key) {
                cmd.env(key, value);
            }
        }
    }
}
pub fn stop(child: &mut Child) {
    #[cfg(unix)]
    // SAFETY: the unreaped child leads a separate process group.
    unsafe {
        libc::kill(-(child.id() as i32), libc::SIGKILL);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        if matches!(child.try_wait(), Ok(None)) {
            let _ = Command::new(system_dir().join("taskkill.exe"))
                .creation_flags(0x08000000)
                .args(["/T", "/F", "/PID", &child.id().to_string()])
                .output();
            let _ = child.kill();
        }
    }
}
pub fn read_at(file: &fs::File, buf: &mut [u8], offset: u64) -> std::io::Result<usize> {
    #[cfg(unix)]
    {
        std::os::unix::fs::FileExt::read_at(file, buf, offset)
    }
    #[cfg(windows)]
    {
        std::os::windows::fs::FileExt::seek_read(file, buf, offset)
    }
}

pub fn regular_file(path: &Path, append: bool) -> std::io::Result<fs::File> {
    let mut opts = fs::OpenOptions::new();
    opts.read(!append).append(append).create(append);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        opts.custom_flags(0x00200000); // FILE_FLAG_OPEN_REPARSE_POINT
    }
    let file = opts.open(path)?;
    if !file.metadata()?.is_file() {
        return Err(std::io::Error::other("Očekáván běžný soubor"));
    }
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn read_at_offset_and_check_regular_files() -> std::io::Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("soubor s mezerami.txt");
        fs::write(&path, b"OnZy 0.5")?;
        let file = regular_file(&path, false)?;
        let mut tail = [0; 3];
        assert_eq!(read_at(&file, &mut tail, 5)?, 3);
        assert_eq!(&tail, b"0.5");
        assert!(regular_file(dir.path(), false).is_err());
        Ok(())
    }
}
