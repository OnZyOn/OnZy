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
            return format!("{} {unit}", crate::lang::decimal(&format!("{value:.1}")));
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
        let mut line = crate::lang::tr(&self.stage).to_owned();
        if self.total > 0 {
            let pct = (100_u128 * self.done.min(self.total) as u128 / self.total as u128) as u64;
            line += &format!(
                " · {} · {} / {}",
                crate::lang::percent(&pct.to_string()),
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
            line += crate::lang::tr(" · Čekám na data…");
        } else if self.speed > 0. && self.done != self.total {
            line += &format!(" · {}/s", size(self.speed));
            if self.total > self.done {
                let left = ((self.total - self.done) as f64 / self.speed).ceil() as u64;
                line += &crate::lang::trf(
                    " · zbývá asi {}:{} min",
                    &[&(left / 60), &format_args!("{:02}", left % 60)],
                );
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
    // Redirects, proxy handshakes and interrupted responses are not the
    // payload. Only accept a complete, successful final response.
    if !headers.ends_with("\r\n\r\n") && !headers.ends_with("\n\n") {
        return 0;
    }
    let last = headers.lines().rev();
    let mut size = None;
    for line in last {
        if line.starts_with("HTTP/") {
            return if line.split_whitespace().nth(1) == Some("200") {
                size.unwrap_or(0)
            } else {
                0
            };
        }
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        if key.eq_ignore_ascii_case("transfer-encoding") {
            return 0;
        }
        if key.eq_ignore_ascii_case("content-length") {
            let Ok(bytes) = value.trim().parse::<u64>() else {
                return 0;
            };
            if size.is_some_and(|prev| prev != bytes) {
                return 0;
            }
            size = Some(bytes);
        }
    }
    0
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
    let mut header_len = 0;
    p.bytes(0, total);
    run_observed(&mut cmd, dir, "", stop, None, |_, _| {
        if let Ok(meta) = fs::metadata(dest) {
            if expected.is_none()
                && let Ok(info) = fs::metadata(&headers)
                && info.len() != header_len
                && let Ok(raw) = fs::read_to_string(&headers)
            {
                header_len = info.len();
                total = length(&raw);
            }
            p.bytes(meta.len(), total);
        }
    })?;
    let n = fs::metadata(dest)?.len();
    if expected.is_none()
        && let Ok(raw) = fs::read_to_string(&headers)
    {
        total = length(&raw);
    }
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
    pub fn version(&self) -> &str {
        self.tag.trim_start_matches(['v', 'V'])
    }

    pub fn verify(&self, path: &Path, stop: &AtomicBool) -> Result<()> {
        let meta = fs::symlink_metadata(path)?;
        if !meta.is_file()
            || meta.len() != self.bytes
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
        let (dest, ready) = self.destination(&root, p, stop)?;
        if ready {
            return Ok(dest);
        }
        let dir = tempfile::tempdir_in(&root)?;
        let tmp = dir.path().join("package.part");
        self.fetch_verified(&tmp, p, stop)?;
        self.publish(&tmp, &dest, stop)?;
        Ok(dest)
    }

    pub fn fetch_verified(&self, tmp: &Path, p: &Progress, stop: &AtomicBool) -> Result<()> {
        p.stage("Aktualizace OnZy");
        fetch(
            &format!("{RELEASE_BASE}/{}/{}", self.tag, self.name),
            tmp,
            self.bytes,
            Some(self.bytes),
            stop,
            p,
        )?;
        p.stage("Ověřuji SHA-256");
        self.verify(tmp, stop)?;
        if stop.load(std::sync::atomic::Ordering::Relaxed) {
            return Err("Zastaveno".into());
        }
        Ok(())
    }

    fn destination(
        &self,
        root: &Path,
        p: &Progress,
        stop: &AtomicBool,
    ) -> Result<(std::path::PathBuf, bool)> {
        // Never overwrite an earlier download. If a local file does not
        // match the release, use a separate folder and recheck it next time.
        for n in 0..=8 {
            if stop.load(std::sync::atomic::Ordering::Relaxed) {
                return Err("Zastaveno".into());
            }
            let parent = if n == 0 {
                root.to_owned()
            } else {
                root.join(format!("overeno-{n}"))
            };
            if n > 0 {
                match fs::create_dir(&parent) {
                    Ok(()) => {}
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                        if !fs::symlink_metadata(&parent)?.is_dir() {
                            continue;
                        }
                    }
                    Err(e) => return Err(e.into()),
                }
            }
            let dest = parent.join(&self.name);
            match fs::symlink_metadata(&dest) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok((dest, false)),
                Err(e) => return Err(e.into()),
                Ok(m) if m.is_file() => {
                    p.stage("Kontroluji dříve staženou aktualizaci");
                    if self.verify(&dest, stop).is_ok() {
                        return Ok((dest, true));
                    }
                }
                Ok(_) => continue,
            }
        }
        Err(format!(
            "Nelze uložit ověřený balíček. Zkontrolujte složku {}.",
            root.display()
        )
        .into())
    }

    fn publish(&self, tmp: &Path, dest: &Path, stop: &AtomicBool) -> Result<()> {
        match fs::hard_link(tmp, dest) {
            Ok(()) => Ok(()),
            // Two windows may have finished the same download together.
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => self.verify(dest, stop),
            Err(e) => Err(e.into()),
        }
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
        assert!(text.contains("40 %") && text.contains("1,0 kB/s") && text.contains("0:06"));
        crate::lang::Language::English.scoped(|| {
            let en = s.label(t + Duration::from_secs(1));
            assert!(
                en.contains("40%") && en.contains("1.0 kB/s") && en.contains("about 0:06 min left"),
                "{en}"
            );
        });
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
        for h in [
            "HTTP/1.1 302\nContent-Length: 9\n\n",
            "HTTP/2 200\nContent-Length: 7",
            "HTTP/1.1 503\nContent-Length: 12\n\n",
            "HTTP/1.1 200\nTransfer-Encoding: chunked\nContent-Length: 50\n\n",
        ] {
            assert_eq!(length(h), 0);
        }
        assert_eq!(
            length("HTTP/2 503\nContent-Length: 9\n\nHTTP/2 200\nContent-Length: 44\n\n"),
            44
        );
        assert_eq!(
            length("HTTP/1.1 302\nContent-Length: 9\n\nHTTP/2 200\n\n"),
            0
        );
        assert_eq!(length("HTTP/2 200\r\ncontent-length: 77\r\n\r\n"), 77);
    }
}

#[test]
fn invalid_cached_update_is_preserved_and_valid_copy_is_reused() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let pkg = Package {
        tag: "v1.0".into(),
        name: "OnZy-1.0.zip".into(),
        bytes: 3,
        sha: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad".into(),
    };
    let stop = AtomicBool::new(false);
    let status = Progress::default();
    let dest = dir.path().join(&pkg.name);
    fs::write(&dest, "bad")?;
    let (fresh, ready) = pkg.destination(dir.path(), &status, &stop)?;
    assert!(!ready && fresh != dest);
    let part = dir.path().join("download");
    fs::write(&part, "abc")?;
    pkg.verify(&part, &stop)?;
    pkg.publish(&part, &fresh, &stop)?;
    pkg.publish(&part, &fresh, &stop)?;
    assert!(pkg.publish(&part, &dest, &stop).is_err());
    assert_eq!(pkg.destination(dir.path(), &status, &stop)?, (fresh, true));
    assert_eq!(fs::read(&dest)?, b"bad");
    assert!(
        pkg.destination(dir.path(), &status, &AtomicBool::new(true))
            .is_err()
    );
    Ok(())
}
