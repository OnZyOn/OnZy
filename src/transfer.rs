//! One progress snapshot per job. Never enqueue one GUI message per chunk.
use crate::{Result, V, provider::run_observed, system};
use std::{
    fs::{self, File},
    path::Path,
    sync::{Arc, Mutex, atomic::AtomicBool},
    time::{Duration, Instant},
};

#[derive(Default, Clone)]
pub struct Progress(Arc<Mutex<State>>);
#[derive(Default)]
struct State {
    stage: String,
    done: u64,
    total: u64,
    sample: Option<(Instant, u64)>,
    speed: f64,
}
impl Progress {
    pub fn stage(&self, name: &str) {
        *self.0.lock().unwrap() = State {
            stage: name.into(),
            ..Default::default()
        };
    }
    pub fn bytes(&self, done: u64, total: u64) {
        self.0.lock().unwrap().record(Instant::now(), done, total);
    }
    pub fn text(&self) -> String {
        self.0.lock().unwrap().label(Instant::now())
    }
}
fn size(n: f64) -> String {
    let mut value = n;
    for unit in ["B", "kB", "MB", "GB", "TB"] {
        if value < 1000. || unit == "TB" {
            return format!("{value:.1} {unit}");
        }
        value /= 1000.;
    }
    unreachable!()
}
impl State {
    fn record(&mut self, now: Instant, done: u64, total: u64) {
        // Do not charge DNS, redirects or connection setup to the first data sample.
        if (self.done == 0 && done > 0)
            || done < self.done
            || (self.total != 0 && total != self.total)
        {
            self.speed = 0.;
            self.sample = None;
        }
        let (start, base) = *self.sample.get_or_insert((now, done));
        let elapsed = now.duration_since(start).as_secs_f64();
        if elapsed >= 0.5 && done > base {
            let speed = (done - base) as f64 / elapsed;
            self.speed = if self.speed == 0. {
                speed
            } else {
                self.speed * 0.65 + speed * 0.35
            };
            self.sample = Some((now, done));
        }
        self.done = done;
        self.total = total;
    }
    fn label(&self, now: Instant) -> String {
        let mut line = self.stage.clone();
        if self.total > 0 {
            let pct = (100_u128 * self.done.min(self.total) as u128 / self.total as u128) as u64;
            line += &format!(
                " · {pct} % · {} / {}",
                size(self.done as f64),
                size(self.total as f64)
            );
        } else if self.done > 0 {
            line += &format!(" · {}", size(self.done as f64));
        }
        let stalled = self
            .sample
            .is_some_and(|(t, _)| now.duration_since(t) > Duration::from_secs(5));
        if stalled && self.done != self.total {
            line += " · Čekám na data…";
        } else if self.speed > 0. && self.done != self.total {
            line += &format!(" · {}/s", size(self.speed));
            if self.total > self.done {
                let left = ((self.total - self.done) as f64 / self.speed).ceil() as u64;
                line += &format!(" · zbývá asi {}:{:02} min", left / 60, left % 60);
            }
        }
        line
    }
}

// Read only newly completed lines. A split JSON record stays in the file
// until the next sample. The subprocess writes independently.
#[derive(Default)]
pub(crate) struct Lines(u64);
impl Lines {
    pub fn poll(&mut self, file: &File, mut handle: impl FnMut(&V)) {
        let len = file.metadata().map_or(0, |m| m.len());
        while self.0 < len {
            let mut buf = vec![0; (len - self.0).min(65536) as usize];
            let Ok(n) = system::read_at(file, &mut buf, self.0) else {
                break;
            };
            let Some(end) = buf[..n].iter().rposition(|b| *b == b'\n') else {
                if n == 65536 {
                    self.0 += n as u64;
                }
                break;
            };
            for raw in buf[..end].split(|b| *b == b'\n') {
                if let Ok(v) = serde_json::from_slice(raw) {
                    handle(&v);
                }
            }
            self.0 += end as u64 + 1;
        }
    }
}

fn length(headers: &str) -> u64 {
    headers
        .lines()
        .rev()
        .take_while(|line| !line.starts_with("HTTP/"))
        .filter_map(|line| line.split_once(':'))
        .find(|(k, _)| k.eq_ignore_ascii_case("content-length"))
        .and_then(|(_, v)| v.trim().parse().ok())
        .unwrap_or_default()
}

/// Only for HTTPS URLs supplied by the built-in catalog and release checker.
/// Caller provides a fresh path in a private staging directory.
pub(crate) fn fetch(
    url: &str,
    dest: &Path,
    limit: u64,
    expected: Option<u64>,
    stop: &AtomicBool,
    p: &Progress,
) -> Result<()> {
    if std::env::var_os("ONZY_OFFLINE").is_some() {
        return Err("Stahování vyžaduje internet.".into());
    }
    let dir = dest.parent().ok_or("Chybí složka pro stahování.")?;
    let headers = dir.join("response.headers");
    let mut cmd = system::curl_command();
    cmd.args([
        "-q",
        "--proto",
        "=https",
        "--proto-redir",
        "=https",
        "-fsSL",
        "--connect-timeout",
        "12",
        "--max-time",
        "1100",
        "--speed-limit",
        "256",
        "--speed-time",
        "60",
        "--retry",
        "2",
        "--max-filesize",
        &limit.to_string(),
        "-D",
    ])
    .arg(&headers)
    .arg("-o")
    .arg(dest)
    .arg(url);
    let mut total = expected.unwrap_or_default();
    p.bytes(0, total);
    run_observed(&mut cmd, dir, "", stop, None, |_, _| {
        if let Ok(meta) = fs::metadata(dest) {
            if total == 0
                && let Ok(raw) = fs::read_to_string(&headers)
            {
                total = length(&raw);
            }
            p.bytes(meta.len(), total);
        }
    })?;
    let n = fs::metadata(dest)?.len();
    if n == 0 || n > limit || (total > 0 && n != total) {
        return Err("Stažený soubor nemá očekávanou velikost.".into());
    }
    Ok(())
}

const RELEASE_BASE: &str = "https://github.com/OnZyOn/OnZy/releases/download";
const MAX_UPDATE: u64 = 512 * 1024 * 1024;
#[derive(Clone, Debug)]
pub struct Package {
    tag: String,
    name: String,
    bytes: u64,
    sha: String,
}
impl Package {
    pub fn from_release(data: &V, tag: &str) -> Option<Self> {
        if data["tag_name"] != tag || data["prerelease"] == true || data["draft"] == true {
            return None;
        }
        let version = tag.strip_prefix(['v', 'V']).unwrap_or(tag);
        if !matches!(version.split('.').count(), 2 | 3)
            || !version
                .split('.')
                .all(|n| !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit()))
        {
            return None;
        }
        let suffix = if cfg!(windows) {
            "-Windows-x64-Setup.exe"
        } else {
            ".zip"
        };
        let name = format!("OnZy-{version}{suffix}");
        let asset = data["assets"]
            .as_array()?
            .iter()
            .find(|a| a["name"] == name)?;
        let bytes = asset["size"].as_u64()?;
        let sha = asset["digest"].as_str()?.strip_prefix("sha256:")?;
        if !(1..=MAX_UPDATE).contains(&bytes)
            || sha.len() != 64
            || !sha.bytes().all(|x| x.is_ascii_hexdigit())
        {
            return None;
        }
        Some(Self {
            tag: tag.into(),
            name,
            bytes,
            sha: sha.into(),
        })
    }
    fn verify(&self, path: &Path, stop: &AtomicBool) -> Result<()> {
        if fs::symlink_metadata(path)?.len() != self.bytes
            || !crate::backup::file_sha256(path, stop)?.eq_ignore_ascii_case(&self.sha)
        {
            return Err("Kontrolní součet nesouhlasí. Balíček nelze použít.".into());
        }
        Ok(())
    }
    pub fn download(&self, p: &Progress, stop: &AtomicBool) -> Result<std::path::PathBuf> {
        let root = crate::store::Store::open()?.0.join("Updates");
        if root.is_symlink() {
            return Err("Složka aktualizací nesmí být odkaz.".into());
        }
        fs::create_dir_all(&root)?;
        let dest = root.join(&self.name);
        if dest.try_exists()? {
            p.stage("Kontroluji dříve staženou aktualizaci");
            if self.verify(&dest, stop).is_ok() {
                return Ok(dest);
            }
            if stop.load(std::sync::atomic::Ordering::Relaxed) {
                return Err("Zastaveno".into());
            }
            return Err(format!(
                "Dříve stažený balíček nelze ověřit. Přesuňte jej ze složky {} a zkuste znovu.",
                root.display()
            )
            .into());
        }
        let dir = tempfile::tempdir_in(&root)?;
        let tmp = dir.path().join("package.part");
        p.stage("Aktualizace OnZy");
        fetch(
            &format!("{RELEASE_BASE}/{}/{}", self.tag, self.name),
            &tmp,
            self.bytes,
            Some(self.bytes),
            stop,
            p,
        )?;
        p.stage("Ověřuji SHA-256");
        self.verify(&tmp, stop)?;
        if stop.load(std::sync::atomic::Ordering::Relaxed) {
            return Err("Zastaveno".into());
        }
        fs::hard_link(&tmp, &dest)?;
        Ok(dest)
    }
}
#[test]
fn packages_require_platform_size_and_digest() -> Result<()> {
    let suffix = if cfg!(windows) {
        "-Windows-x64-Setup.exe"
    } else {
        ".zip"
    };
    let mut release = serde_json::json!({"tag_name":"v9.1","assets":[{"name":format!("OnZy-9.1{suffix}"),"size":3,"digest":"sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"}]});
    let pkg = Package::from_release(&release, "v9.1").unwrap();
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("tmp");
    fs::write(&path, "abc")?;
    pkg.verify(&path, &AtomicBool::new(false))?;
    fs::write(&path, "abd")?;
    assert!(pkg.verify(&path, &AtomicBool::new(false)).is_err());
    release["assets"][0]["digest"] = V::Null;
    assert!(Package::from_release(&release, "v9.1").is_none());
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn split_progress_lines_are_read_once() -> Result<()> {
        use std::io::Write;
        let mut f = tempfile::NamedTempFile::new()?;
        let reader = f.reopen()?;
        let mut parser = Lines::default();
        let mut numbers = Vec::new();
        write!(f, "{{\"done\":3}}\n{{\"done\":")?;
        parser.poll(&reader, |v| numbers.push(v["done"].as_u64().unwrap()));
        writeln!(f, "9}}")?;
        parser.poll(&reader, |v| numbers.push(v["done"].as_u64().unwrap()));
        parser.poll(&reader, |_| panic!("duplicate"));
        assert_eq!(numbers, [3, 9]);
        Ok(())
    }
    #[test]
    fn resumed_bytes_stalls_and_retry() {
        let mut s = State::default();
        let t = Instant::now();
        s.record(t, 3000, 10000);
        s.record(t + Duration::from_secs(1), 4000, 10000);
        let text = s.label(t + Duration::from_secs(1));
        assert!(text.contains("40 %") && text.contains("1.0 kB/s") && text.contains("0:06"));
        assert!(!s.label(t + Duration::from_secs(9)).contains("/s"));
        s.record(t + Duration::from_secs(10), 5, 0);
        assert!(!s.label(t + Duration::from_secs(10)).contains('%'));
    }
    #[test]
    fn setup_time_is_excluded_from_speed() {
        let mut s = State::default();
        let t = Instant::now();
        s.record(t, 0, 5000);
        s.record(t + Duration::from_secs(8), 1000, 5000);
        assert_eq!(s.speed, 0.);
        s.record(t + Duration::from_secs(9), 2000, 5000);
        assert_eq!(s.speed, 1000.);
    }
    #[test]
    fn redirects_do_not_supply_final_size() {
        assert_eq!(
            length("HTTP/1.1 302\nContent-Length: 9\n\nHTTP/2 200\n\n"),
            0
        );
        assert_eq!(length("HTTP/2 200\r\ncontent-length: 77\r\n\r\n"), 77);
    }
}
