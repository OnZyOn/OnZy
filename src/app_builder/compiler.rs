use super::cancelled;
use crate::{flow::Trace, *};
use std::{
    env, fs,
    os::unix::fs::symlink,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::AtomicBool,
};

pub struct Compiler<'a> {
    root: &'a Path,
    home: PathBuf,
    pub project: PathBuf,
    pub toolchain: PathBuf,
    registry: PathBuf,
    self_test: bool,
    stop: &'a AtomicBool,
}

const COMPILER: &str = include_str!("compiler.sb");
const TEST: &str = include_str!("test.sb");

impl<'a> Compiler<'a> {
    pub fn new(root: &'a Path, stop: &'a AtomicBool) -> Result<Self> {
        Self::with_manifest(
            root,
            stop,
            include_bytes!("../../templates/macos/Cargo.toml.in"),
            include_bytes!("../../templates/macos/Cargo.lock.in"),
            false,
            true,
        )
    }

    pub(crate) fn for_repair(
        root: &'a Path,
        stop: &'a AtomicBool,
        manifest: &[u8],
        lock: &[u8],
        onzy: bool,
    ) -> Result<Self> {
        if onzy
            && (manifest != include_bytes!("../../Cargo.toml")
                || lock != include_bytes!("../../Cargo.lock"))
        {
            return Err(lang::tr("Vyberte odpovídající verzi zdrojového kódu OnZy.").into());
        }
        Self::with_manifest(root, stop, manifest, lock, onzy, false)
    }

    fn with_manifest(
        root: &'a Path,
        stop: &'a AtomicBool,
        manifest: &[u8],
        lock: &[u8],
        self_test: bool,
        new_app: bool,
    ) -> Result<Self> {
        let home = PathBuf::from(env::var_os("HOME").ok_or("Missing HOME")?);
        let locations = [
            home.join(".cargo/bin"),
            "/opt/homebrew/opt/rustup/bin".into(),
            "/usr/local/opt/rustup/bin".into(),
            "/opt/homebrew/bin".into(),
            "/usr/local/bin".into(),
        ];
        let rustc = locations.into_iter()
            .map(|dir|dir.join("rustc")).find(|p|system::executable(p))
            .ok_or_else(||lang::tr("Chybí Rust. Nainstalujte stabilní Rust včetně rustfmt, Clippy a Xcode Command Line Tools."))?;
        let path = format!("{}:/usr/bin:/bin", rustc.parent().unwrap().display());
        let info = provider::run(
            Command::new(rustc)
                .env("PATH", path)
                .args(["--print", "sysroot"]),
            root,
            "",
            stop,
        )?;
        let toolchain = Path::new(info.trim()).canonicalize()?;
        for tool in ["cargo", "rustfmt", "cargo-clippy", "rustc"] {
            if !system::executable(&toolchain.join("bin").join(tool)) {
                return Err(format!("Rust · chybí {tool}").into());
            }
        }
        let project = root.join("project");
        fs::create_dir_all(project.join("src"))?;
        fs::write(project.join("Cargo.toml"), manifest)?;
        fs::write(project.join("Cargo.lock"), lock)?;
        // Never run an external project's manifest outside the sandbox.
        if new_app || self_test {
            fs::write(project.join("src/main.rs"), "")?;
            let mut fetch = Command::new(toolchain.join("bin/cargo"));
            fetch
                .current_dir(&project)
                .env("PATH", format!("{}/bin:/usr/bin:/bin", toolchain.display()))
                .args(["fetch", "--locked", "--target", host_target()]);
            if env::var_os("ONZY_OFFLINE").is_some() {
                fetch.arg("--offline");
            }
            provider::run(&mut fetch, &project, "", stop)?;
        }
        let registry = home.join(".cargo/registry").canonicalize()?;
        fs::create_dir(root.join("cache"))?;
        symlink(&registry, root.join("cache/registry"))?;
        let c = Self {
            root,
            home,
            project,
            toolchain,
            registry,
            self_test,
            stop,
        };
        c.cargo(&["--version"])?;
        Ok(c)
    }

    fn cargo(&self, args: &[&str]) -> Result<String> {
        let mut cmd = Command::new("/usr/bin/sandbox-exec");
        for (name, path) in [
            ("WORK", self.root),
            ("RUST", &self.toolchain),
            ("REG", &self.registry),
        ] {
            cmd.arg("-D").arg(format!("{name}={}", path.display()));
        }
        let profile = if self.self_test && args.first() == Some(&"test") {
            // OnZy's integration tests start their own loopback fixtures.
            format!(
                "{COMPILER}\n(allow network-bind network-inbound network-outbound (local ip \"localhost:*\") (remote ip \"localhost:*\"))"
            )
        } else {
            COMPILER.to_owned()
        };
        cmd.args(["-p",&profile,"/usr/bin/env","-i"])
            .arg("ONZY_OFFLINE=1")
            .arg(format!("ONZY_DATA={}/test-store",self.root.display()))
            .arg(format!("HOME={}",self.root.display()))
            .arg(format!("TMPDIR={}",self.root.display()))
            .arg(format!("CARGO_HOME={}/cache",self.root.display()))
            .arg(format!("CARGO_TARGET_DIR={}/target",self.root.display()))
            .arg(format!("PATH={}/bin:/usr/bin:/bin",self.toolchain.display()))
            .arg(format!("CARGO_ENCODED_RUSTFLAGS=--remap-path-prefix={}=/build/home\x1f--remap-path-prefix={}=/build/app",self.home.display(),self.root.display()))
            .arg(self.toolchain.join("bin/cargo")).args(args);
        provider::run(&mut cmd, &self.project, "", self.stop)
    }

    pub(crate) fn check_project(&self, args: &[&str]) -> Result<String> {
        cancelled(self.stop)?;
        self.cargo(args)
    }

    /// Only run the single release binary identified by Cargo. The narrower
    /// test sandbox cannot read the workspace, run tools or open the network.
    pub(crate) fn check_cli(&self, build: &str, example: &project_checks::CliCheck) -> Result<()> {
        use std::{
            io::{Read, Write},
            process::Stdio,
            thread,
            time::{Duration, Instant},
        };
        cancelled(self.stop)?;
        let mut bins = build
            .lines()
            .filter_map(|line| serde_json::from_str::<V>(line).ok())
            .filter(|v| {
                v["reason"] == "compiler-artifact"
                    && v["target"]["kind"] == json!(["bin"])
                    && v["profile"]["test"] == false
                    && v["executable"].is_string()
            });
        let bin = bins.next().ok_or("Test CLI: no release binary")?;
        let path = Path::new(s(&bin["executable"])).canonicalize()?;
        if bins.next().is_some()
            || path.parent() != Some(&self.root.join("target/release"))
            || path.file_name().and_then(|f| f.to_str()) != bin["target"]["name"].as_str()
            || !system::executable(&path)
        {
            return Err("Test CLI: expected one release binary".into());
        }
        let mut cmd = Command::new("/usr/bin/sandbox-exec");
        cmd.env_clear()
            .current_dir(self.root)
            .arg("-D")
            .arg(format!("BIN={}", path.display()))
            .args(["-p", TEST])
            .arg(path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        system::prepare(&mut cmd);
        let mut child = cmd.spawn()?;
        let mut stdin = child.stdin.take().expect("piped stdin");
        let stdout = child.stdout.take().expect("piped stdout");
        // Drain concurrently with writing: a program may start printing before
        // it consumes the input. No unlimited capture or raw output in errors.
        let output = thread::scope(|scope| -> Result<_> {
            let send = scope.spawn(move || stdin.write_all(example.input.as_bytes()));
            let read = scope.spawn(move || {
                let mut bytes = vec![];
                stdout.take(16385).read_to_end(&mut bytes).map(|_| bytes)
            });
            let start = Instant::now();
            loop {
                let status = child.try_wait();
                if let Ok(Some(exit)) = status {
                    if !exit.success() {
                        return Err("Test CLI: non-zero exit".into());
                    }
                    break;
                }
                if status.is_err()
                    || cancelled(self.stop).is_err()
                    || start.elapsed() >= Duration::from_secs(3)
                {
                    system::stop(&mut child);
                    child.wait()?;
                    cancelled(self.stop)?;
                    status?;
                    return Err("Test CLI: timed out".into());
                }
                thread::sleep(Duration::from_millis(10));
            }
            send.join().map_err(|_| "Test CLI: stdin")??;
            Ok(read.join().map_err(|_| "Test CLI: stdout")??)
        })?;
        cancelled(self.stop)?;
        if output.len() > 16384 {
            return Err("Test CLI: stdout too large".into());
        }
        let text = std::str::from_utf8(&output)?;
        let mut lines = text.lines();
        for (i, expected) in example.expected.iter().enumerate() {
            if lines.next() != Some(expected) {
                let hint = if example.input.lines().count() == example.expected.len()
                    && text.lines().count() < example.expected.len()
                {
                    ". Check paths that skip a line without printing a reply, including invalid or empty input."
                } else {
                    ""
                };
                return Err(format!(
                    "Test CLI: stdout mismatch at line {} (expected {} lines, got {}){hint}",
                    i + 1,
                    example.expected.len(),
                    text.lines().count()
                )
                .into());
            }
        }
        if lines.next().is_some() {
            return Err("Test CLI: extra stdout lines".into());
        }
        Ok(())
    }

    fn tests(&self, required: usize) -> Result<Vec<String>> {
        let out = self.cargo(&[
            "test",
            "--frozen",
            "--release",
            "--no-run",
            "--message-format=json",
        ])?;
        let binary = out
            .lines()
            .filter_map(|line| serde_json::from_str::<V>(line).ok())
            .find(|v| {
                v["target"]["name"] == "desktop_app"
                    && v["profile"]["test"] == true
                    && v["executable"].is_string()
            })
            .ok_or("No test executable")?;
        let path = Path::new(s(&binary["executable"])).canonicalize()?;
        if !path.starts_with(self.root.join("target")) {
            return Err("Invalid test path".into());
        }
        // Tests get no compiler privileges, credentials, subprocesses or network.
        let mut test = Command::new("/usr/bin/sandbox-exec");
        test.arg("-D")
            .arg(format!("BIN={}", path.display()))
            .args(["-p", TEST])
            .arg(path)
            .args(["--test-threads=1", "--format=pretty", "--color=never"]);
        let text = provider::run(&mut test, self.root, "", self.stop)?;
        passed(&text, required)
    }

    pub fn check(
        &self,
        trace: &Trace,
        progress: &dyn Fn(&'static str),
        required: usize,
    ) -> Result<Vec<String>> {
        let stage = |name, args: &[&str]| {
            progress(name);
            trace.tool(name, || {
                self.cargo(args).map_err(|e| format!("{name}\n{e}"))
            })
        };
        stage("cargo fmt", &["fmt", "--all"])?;
        stage(
            "cargo clippy",
            &[
                "clippy",
                "--frozen",
                "--release",
                "--all-targets",
                "--message-format=short",
                "--quiet",
                "--",
                "-D",
                "warnings",
            ],
        )?;
        progress("cargo test");
        let names = trace.tool("cargo test", || self.tests(required))?;
        stage(
            "cargo build",
            &["build", "--frozen", "--release", "--quiet"],
        )?;
        cancelled(self.stop)?;
        Ok(names)
    }
    pub fn binary(&self) -> PathBuf {
        self.root.join("target/release/desktop_app")
    }

    pub fn diagnostic(&self, detail: &str) -> String {
        detail
            .replace(&*self.root.to_string_lossy(), "<work>")
            .replace(&*self.home.to_string_lossy(), "<home>")
            .chars()
            .take(5000)
            .collect()
    }
}

fn host_target() -> &'static str {
    if cfg!(target_arch = "aarch64") {
        "aarch64-apple-darwin"
    } else {
        "x86_64-apple-darwin"
    }
}
fn passed(out: &str, required: usize) -> Result<Vec<String>> {
    let n = out
        .lines()
        .rev()
        .find_map(|line| line.strip_prefix("test result: ok. "))
        .filter(|s| s.contains(" passed; 0 failed; 0 ignored; 0 measured; 0 filtered out"))
        .and_then(|line| line.split_whitespace().next()?.parse::<usize>().ok())
        .filter(|&n| n >= required)
        .ok_or("Too few successful tests, ignored tests or missing result")?;
    let names: Vec<_> = out
        .lines()
        .filter_map(|line| {
            Some(
                line.strip_prefix("test ")?
                    .strip_suffix(" ... ok")?
                    .to_owned(),
            )
        })
        .collect();
    if names.len() != n {
        return Err("The test report is incomplete".into());
    }
    if !names
        .iter()
        .any(|name| name.rsplit("::").next() == Some("ui_interaction"))
    {
        return Err("Add the required #[test] fn ui_interaction() exercising the actual GUI method headlessly through egui::Context::run, keyboard and pointer events and state assertions. Preserve all existing tests.".into());
    }
    Ok(names)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn test_profile_cannot_read_the_surrounding_project() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let sample = tmp.path().join("unrelated");
        fs::write(&sample, "private")?;
        let out = Command::new("/usr/bin/sandbox-exec")
            .args(["-D", "BIN=/bin/cat", "-p", TEST, "/bin/cat"])
            .arg(sample)
            .env_clear()
            .env("LC_ALL", "C")
            .output()?;
        assert!(!out.status.success() && out.stdout.is_empty());
        assert!(String::from_utf8_lossy(&out.stderr).contains("Operation not permitted"));
        Ok(())
    }
    #[test]
    fn need_the_test_runner_summary_and_no_skips() {
        let summary = "test tests::logic ... ok\ntest tests::ui_interaction ... ok\n\ntest result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s";
        assert_eq!(
            passed(summary, 2).unwrap(),
            ["tests::logic", "tests::ui_interaction"]
        );
        assert!(passed(summary, 3).is_err());
        assert!(passed(&summary.replace("0 ignored", "1 ignored"), 2).is_err());
        assert!(passed(&summary.replace("ui_interaction", "more_logic"), 2).is_err());
        assert!(passed(&summary.replace("2 passed", "4 passed"), 2).is_err());
        assert!(passed("ok", 5).is_err());
    }
}
