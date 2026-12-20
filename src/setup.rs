//! Optional per-user tools. Only invoked after confirmation in the GUI.
use crate::{
    Result,
    provider::{find, run},
};
use std::{
    process::Command,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Component {
    Claude,
    Codex,
    Ollama,
    Media,
}
use Component::*;
pub const ALL: [Component; 4] = [Claude, Codex, Ollama, Media];

impl Component {
    pub fn tool(self) -> &'static str {
        match self {
            Claude => "claude",
            Codex => "codex",
            Ollama => "ollama",
            Media => "uv",
        }
    }
    pub fn title(self) -> &'static str {
        match self {
            Claude => "Claude",
            Codex => "ChatGPT",
            Ollama => "Local · Ollama",
            Media => "Místní média",
        }
    }
    pub fn description(self) -> &'static str {
        match self {
            Claude => "Claude Code pro chat, projekty a konektory",
            Codex => "Codex CLI pro chat a práci s projekty",
            Ollama => "Textové modely stažené do tohoto Macu",
            Media => "uv pro Python a modely z Hugging Face",
        }
    }
    pub fn url(self) -> &'static str {
        match self {
            Claude => "https://claude.ai/install.sh",
            Codex => "https://chatgpt.com/codex/install.sh",
            Ollama => "https://ollama.com/download/Ollama-darwin.zip",
            Media => "https://astral.sh/uv/install.sh",
        }
    }
    pub fn help(self) -> &'static str {
        match self {
            Claude => "https://code.claude.com/docs/en/setup",
            Codex => "https://github.com/openai/codex#installing-and-running-codex-cli",
            Ollama => "https://ollama.com/download/mac",
            Media => "https://docs.astral.sh/uv/getting-started/installation/",
        }
    }
    pub fn installed(self) -> bool {
        find(self.tool()).is_some()
    }
    pub fn install(self, stop: &AtomicBool) -> Result<()> {
        if self.installed() {
            return Ok(());
        }
        if std::env::var_os("ONZY_OFFLINE").is_some() {
            return Err("Instalace vyžaduje internet.".into());
        }
        if self == Ollama {
            return install_ollama(stop);
        }
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("install.sh");
        run(
            Command::new("/usr/bin/curl")
                .args([
                    "-q",
                    "--proto",
                    "=https",
                    "--proto-redir",
                    "=https",
                    "--fail",
                    "--silent",
                    "--show-error",
                    "--location",
                    "--max-time",
                    "90",
                    "--max-filesize",
                    "2097152",
                    "--output",
                ])
                .arg(&file)
                .arg(self.url()),
            dir.path(),
            "",
            stop,
        )?;
        validate_script(&std::fs::read(&file)?)?;
        let shell = if self == Claude {
            "/bin/bash"
        } else {
            "/bin/sh"
        };
        let mut cmd = Command::new(shell);
        if self == Codex {
            cmd.env("CODEX_NON_INTERACTIVE", "1");
        }
        run(cmd.arg(&file), dir.path(), "", stop)?;
        if !self.installed() {
            return Err(format!(
                "Po instalaci nebyl nalezen nástroj {}. Zkontrolujte umístění podle návodu.",
                self.tool()
            )
            .into());
        }
        Ok(())
    }
}
fn install_ollama(stop: &AtomicBool) -> Result<()> {
    use std::{ffi::CString, os::unix::ffi::OsStrExt, path::PathBuf};
    let root = PathBuf::from(std::env::var("HOME")?).join("Applications");
    std::fs::create_dir_all(&root)?;
    let dest = root.join("Ollama.app");
    if dest.try_exists()? {
        return Err("Ollama.app již existuje. Zkontrolujte ji ve Finderu.".into());
    }
    let dir = tempfile::tempdir_in(&root)?;
    let cwd = dir.path();
    run(
        Command::new("/usr/bin/curl").args([
            "-q",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "-fsSL",
            "--max-time",
            "1100",
            "-o",
            "Ollama.zip",
            Ollama.url(),
        ]),
        cwd,
        "",
        stop,
    )?;
    run(
        Command::new("/usr/bin/ditto").args(["-x", "-k", "Ollama.zip", "."]),
        cwd,
        "",
        stop,
    )?;
    let app = cwd.join("Ollama.app");
    if app.is_symlink() || !app.join("Contents/Resources/ollama").is_file() {
        return Err("Neplatný balíček Ollamy.".into());
    }
    run(
        Command::new("/usr/bin/codesign")
            .args(["--verify", "--deep", "--strict"])
            .arg(&app),
        cwd,
        "",
        stop,
    )?;
    run(
        Command::new("/usr/sbin/spctl")
            .args(["--assess", "--type", "execute"])
            .arg(&app),
        cwd,
        "",
        stop,
    )?;
    let from = CString::new(app.as_os_str().as_bytes())?;
    let to = CString::new(dest.as_os_str().as_bytes())?;
    // SAFETY: both C strings live through the call. Never replace an existing app.
    if unsafe { libc::renamex_np(from.as_ptr(), to.as_ptr(), libc::RENAME_EXCL) } != 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    Ok(())
}
fn validate_script(bytes: &[u8]) -> Result<()> {
    let line = bytes.split(|b| *b == b'\n').next().unwrap_or_default();
    if !matches!(
        line,
        b"#!/bin/bash" | b"#!/bin/sh" | b"#!/usr/bin/env bash" | b"#!/usr/bin/env sh"
    ) || bytes.contains(&0)
    {
        return Err("Neočekávaný formát instalátoru. Nic se nespustilo.".into());
    }
    Ok(())
}
pub fn ollama_running() -> bool {
    std::net::TcpStream::connect_timeout(
        &([127, 0, 0, 1], 11434).into(),
        Duration::from_millis(100),
    )
    .is_ok()
}
pub fn start_ollama(stop: &AtomicBool) -> Result<()> {
    if !ollama_running() {
        let dir = tempfile::tempdir()?;
        let mut cmd = Command::new("/usr/bin/open");
        let app = std::path::PathBuf::from(std::env::var("HOME")?).join("Applications/Ollama.app");
        if app.is_dir() {
            cmd.arg(app);
        } else {
            cmd.args(["-a", "Ollama"]);
        }
        run(&mut cmd, dir.path(), "", stop)
            .map_err(|_| "Otevřete aplikaci Ollama nebo spusťte ollama serve v Terminálu.")?;
        for _ in 0..100 {
            if stop.load(Ordering::Relaxed) {
                return Err("Zastaveno".into());
            }
            if ollama_running() {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(250));
        }
        return Err("Ollama zatím neodpovídá. Dokončete její spuštění a zkuste to znovu.".into());
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn installer_format() {
        for bad in ["", "<html>login</html>", "#!/bin/sh\n\0"] {
            assert!(validate_script(bad.as_bytes()).is_err())
        }
        assert!(validate_script(b"#!/usr/bin/env bash\ntrue").is_ok());
        for c in ALL {
            assert!(
                c.url().starts_with("https://")
                    && (c == Ollama || c.url().ends_with("/install.sh"))
            )
        }
    }
}
