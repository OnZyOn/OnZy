use crate::{
    provider::*,
    store::Store,
    transfer::{Lines, Progress},
    *,
};
use std::{
    fs,
    path::{Component, Path, PathBuf},
    process::Command,
    sync::{OnceLock, atomic::AtomicBool},
};

pub fn catalog() -> &'static [V] {
    static DATA: OnceLock<Vec<V>> = OnceLock::new();
    DATA.get_or_init(|| {
        let mut items: Vec<V> =
            serde_json::from_str(include_str!("catalog.json")).expect("catalog.json");
        for m in &mut items {
            let ram = m["ram"].as_u64().expect("RAM");
            if cfg!(windows) {
                m["mac"] = json!("Windows x64");
                match s(&m["engine"]) {
                    "Ollama" => m["gpu"] = json!("CPU nebo podporovaná GPU"),
                    "Diffusers" => m["gpu"] = json!("NVIDIA CUDA · experimentálně"),
                    "MLX Audio" => {
                        m["gpu"] = json!("Vyžaduje Apple Silicon");
                        m["unsupported"] = json!(true);
                    }
                    _ => m["gpu"] = json!("Vyžaduje kompatibilní adaptér pro Windows"),
                }
                continue;
            }
            let chips = match ram {
                0..=16 => "M1–M5",
                17..=24 => "M2–M5 nebo M1 Pro/Max s dostatkem RAM",
                25..=32 => "např. M1 Pro 32 GB nebo M4/M5 32 GB",
                33..=48 => "např. M1 Max 64 GB nebo M3 Max 48 GB",
                49..=64 => "např. M1 Max 64 GB nebo M3 Max 64 GB",
                _ => "Apple Silicon s odpovídající pamětí",
            };
            let (gpu, mac) = match s(&m["engine"]) {
                "Ollama" => (
                    "Bez samostatné GPU · Metal nebo CPU",
                    format!("Mac {chips}"),
                ),
                "MLX Audio" => (
                    "Integrovaná GPU Apple · MLX",
                    format!("Mac {chips} · experimentálně"),
                ),
                "Diffusers" => (
                    "Integrovaná GPU Apple · Metal / MPS",
                    format!("Mac {chips} · experimentálně"),
                ),
                _ => continue,
            };
            m["gpu"] = json!(gpu);
            m["mac"] = json!(mac);
        }
        items.sort_by_key(|m| m["ram"].as_u64().unwrap_or(u64::MAX));
        items
    })
}
#[cfg(windows)]
pub fn chip() -> &'static str {
    "Windows x64"
}
#[cfg(windows)]
pub fn memory() -> u64 {
    use windows_sys::Win32::System::SystemInformation::*;
    let mut status = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    if unsafe { GlobalMemoryStatusEx(&mut status) } == 0 {
        0
    } else {
        (status.ullTotalPhys + (1 << 29)) >> 30
    }
}
#[cfg(unix)]
pub fn chip() -> &'static str {
    static CHIP: OnceLock<String> = OnceLock::new();
    CHIP.get_or_init(|| {
        Command::new("/usr/sbin/sysctl")
            .args(["-n", "machdep.cpu.brand_string"])
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| "Tento Mac".into())
    })
}
#[cfg(unix)]
pub fn memory() -> u64 {
    static MEM: OnceLock<u64> = OnceLock::new();
    *MEM.get_or_init(|| {
        Command::new("/usr/sbin/sysctl")
            .args(["-n", "hw.memsize"])
            .output()
            .ok()
            .and_then(|o| {
                String::from_utf8_lossy(&o.stdout)
                    .trim()
                    .parse::<u64>()
                    .ok()
            })
            .unwrap_or_default()
            >> 30
    })
}
pub fn slug(m: &V) -> String {
    s(&m["source"]).replace('/', "--")
}
fn folder(root: &Path, m: &V) -> PathBuf {
    root.join("Models").join(slug(m))
}
fn interpreter(root: &Path, m: &V) -> PathBuf {
    root.join("Envs")
        .join(s(&m["engine"]))
        .join(if cfg!(windows) {
            "Scripts/python.exe"
        } else {
            "bin/python"
        })
}
fn executable(path: &Path) -> bool {
    system::executable(path)
}
fn adapter(root: &Path, m: &V) -> PathBuf {
    let name = slug(m);
    #[cfg(windows)]
    let name = format!("{name}.exe");
    root.join("Runners").join(name)
}
fn complete(dir: &Path) -> bool {
    let manifest = dir.join(".onzy.json");
    if dir.is_symlink() || !manifest.symlink_metadata().is_ok_and(|m| m.is_file()) {
        return false;
    }
    let Some(V::Object(files)) = fs::read(manifest)
        .ok()
        .and_then(|d| serde_json::from_slice(&d).ok())
    else {
        return false;
    };
    let mut weights = false;
    for (name, size) in files {
        let p = Path::new(&name);
        if p.components().any(|c| !matches!(c, Component::Normal(_))) {
            return false;
        }
        let Ok(meta) = dir.join(p).symlink_metadata() else {
            return false;
        };
        if !meta.is_file() || Some(meta.len()) != size.as_u64() {
            return false;
        }
        weights |= meta.len() > 0
            && matches!(
                p.extension().and_then(|e| e.to_str()),
                Some("safetensors" | "bin" | "pt" | "pth" | "ckpt" | "nemo" | "gguf" | "onnx")
            );
    }
    weights
}
pub fn inventory(db: &Store) -> Vec<V> {
    let root = db.0.join("Local");
    let tags = local_models();
    let mut items = catalog().to_vec();
    for m in &mut items {
        let text = m["engine"] == "Ollama";
        m["installed"] = json!(if text {
            tags.iter().any(|t| t == s(&m["source"]))
        } else {
            complete(&folder(&root, m))
        });
        m["ready"] = json!(if m["engine"] == "Adaptér" {
            executable(&adapter(&root, m))
                || (m["name"] == "Stable Fast 3D"
                    && executable(&root.join(if cfg!(windows) {
                        "Envs/SF3D/Scripts/python.exe"
                    } else {
                        "Envs/SF3D/bin/python"
                    })))
        } else {
            m["unsupported"] != true && (text || executable(&interpreter(&root, m)))
        });
    }
    for t in tags {
        if !items.iter().any(|m| m["source"] == t) {
            items.push(json!({"source":t,"name":t,"engine":"Ollama","group":"Text","installed":true,"ready":true,"ram":0,"extra":true}))
        }
    }
    items
}
pub fn select<'a>(
    items: &'a [V],
    group: &str,
    prompt: &str,
    input: bool,
    ram: u64,
) -> Option<&'a V> {
    let prompt = prompt.to_lowercase();
    items
        .iter()
        .filter(|m| {
            m["group"] == group
                && m["installed"] == true
                && m["ready"] == true
                && (input || m["name"] != "FramePack")
                && (group != "Video" || !input || m["engine"] == "Adaptér")
        })
        .min_by_key(|m| {
            let size = m["ram"].as_u64().unwrap_or_default();
            let name = s(&m["name"]);
            let suited = match name {
                "Inkling 2 Mini" => ["kód", "program", "rust", "code"]
                    .iter()
                    .any(|w| prompt.contains(w)),
                "gpt-oss-20b" => prompt.contains("analý") || prompt.contains("analyz"),
                "Qwen4-35B-A3B" => prompt.chars().count() > 5000,
                "FramePack" => input,
                _ => false,
            };
            (
                size > ram,
                !prompt.contains(&name.to_lowercase()),
                !suited,
                size == 0,
                size,
            )
        })
}
// A gated repository and a network interruption have different recovery
// paths. Match errors from the download worker only, not generation errors.
fn download_problem(source: &str, detail: &str) -> Option<String> {
    let msg = detail.to_ascii_lowercase();
    let has = |items: &[&str]| items.iter().any(|needle| msg.contains(needle));
    if has(&[
        "gatedrepoerror",
        "gated repo",
        "401 client error",
        "403 client error",
        "repositorynotfounderror: 401",
    ]) {
        return Some(format!(
            "Hugging Face nepovolil přístup. Ověřte přihlášení pomocí hf auth login a podmínky modelu na https://huggingface.co/{source}. Potom stahování zopakujte."
        ));
    }
    let hint = if has(&[
        "no space left on device",
        "not enough space on the disk",
        "disk full",
        "winerror 112",
    ]) {
        "Na disku není dost místa. Uvolněte prostor a zopakujte stahování."
    } else if has(&[
        "readtimeout",
        "connecttimeout",
        "connection reset",
        "network is unreachable",
        "temporary failure in name resolution",
        "incomplete download",
    ]) {
        "Přenos se přerušil. Ověřte připojení a znovu zvolte Stáhnout. Dokončené soubory zůstanou uložené."
    } else {
        return None;
    };
    Some(hint.to_owned())
}

#[test]
fn media_errors_distinguish_access_disk_and_connection() {
    let source = "vendor/model";
    for kind in ["GatedRepoError", "401 Client Error", "403 Client Error"] {
        let text = download_problem(source, kind).unwrap();
        assert!(text.contains(source) && text.contains("hf auth login"));
    }
    for kind in ["[WinError 112]", "No space left on device"] {
        assert!(download_problem(source, kind).unwrap().contains("disku"));
    }
    assert!(
        download_problem(source, "httpx.ReadTimeout")
            .unwrap()
            .contains("připojení")
    );
    for kind in [
        "401 MB transferred",
        "HTTP 500",
        "Zastaveno",
        "404 Client Error",
    ] {
        assert!(download_problem(source, kind).is_none());
    }
}

fn worker(
    python: &Path,
    root: &Path,
    request: &V,
    stop: &AtomicBool,
    progress: Option<&Progress>,
) -> Result<()> {
    let exe = std::env::current_exe()?;
    let module = exe.parent().ok_or("Chybí adresář")?;
    if !module
        .join(if cfg!(windows) {
            "onzy_media.pyd"
        } else {
            "onzy_media.so"
        })
        .is_file()
    {
        return Err("Chybí modul onzy_media. Použijte sestavenou aplikaci.".into());
    }
    let mut cmd = Command::new(python);
    cmd.args(["-I","-X","utf8","-c","import sys;sys.path.insert(0,sys.argv[1]);import onzy_media;onzy_media.run(sys.stdin.read())"]).arg(module);
    if request["action"] != "download" {
        offline(&mut cmd);
    }
    let mut lines = Lines::default();
    run_observed(
        &mut cmd,
        root,
        &request.to_string(),
        stop,
        None,
        |out, _| {
            if let Some(p) = progress {
                lines.poll(out, |v| {
                    if let (Some(done), Some(total)) = (v["done"].as_u64(), v["total"].as_u64()) {
                        p.bytes(done, total)
                    }
                });
            }
        },
    )?;
    Ok(())
}
fn offline(cmd: &mut Command) {
    cmd.env("HF_HUB_OFFLINE", "1")
        .env("TRANSFORMERS_OFFLINE", "1")
        .env("HF_HUB_DISABLE_TELEMETRY", "1")
        .env("PYTORCH_ENABLE_MPS_FALLBACK", "1");
}
fn model_root(db: &Store) -> Result<PathBuf> {
    let root = db.0.join("Local");
    if root.is_symlink() || root.join("Models").is_symlink() {
        return Err("Úložiště modelů nesmí být odkaz.".into());
    }
    fs::create_dir_all(&root)?;
    Ok(root)
}
fn remove_weights(root: &Path, m: &V) -> Result<()> {
    let path = folder(root, m);
    if path.is_symlink() || !complete(&path) {
        return Err("Instalace modelu se změnila. Obnovte seznam.".into());
    }
    // Detach the directory first so other windows never see a partially deleted model.
    let pending = tempfile::tempdir_in(root.join("Models"))?;
    fs::rename(path, pending.path().join("weights"))?;
    pending.close()?;
    Ok(())
}
fn delete_tag(root: &Path, source: &str, port: u16, stop: &AtomicBool) -> Result<()> {
    let mut cmd = crate::system::curl_command();
    cmd.args([
        "-q",
        "--noproxy",
        "*",
        "-fsS",
        "--max-time",
        "120",
        "-X",
        "DELETE",
        "--json",
        "@-",
        &format!("http://127.0.0.1:{port}/api/delete"),
    ]);
    run(&mut cmd, root, &json!({"model":source}).to_string(), stop)?;
    Ok(())
}
pub fn uninstall(db: &Store, source: &str, ollama: bool, stop: &AtomicBool) -> Result<()> {
    let root = model_root(db)?;
    let _change = reserve_local(&root.join("models.lock"), stop)?;
    let _slot = reserve_local(&local_lock_path()?, stop)?;
    if ollama {
        if !local_models().iter().any(|name| name == source) {
            return Err("Ollama model nehlásí. Obnovte seznam.".into());
        }
        wait_for_ollama(stop, false)?;
        delete_tag(&root, source, 11434, stop)?;
        if local_models().iter().any(|name| name == source) {
            return Err("Model je stále v Ollamě.".into());
        }
    } else {
        let m = catalog()
            .iter()
            .find(|m| m["engine"] != "Ollama" && m["source"] == source)
            .ok_or("Neznámý model")?;
        remove_weights(&root, m)?;
    }
    Ok(())
}
pub fn download(db: &Store, source: &str, stop: &AtomicBool) -> Result<()> {
    download_with_progress(db, source, stop, &Progress::default())
}
pub fn download_with_progress(
    db: &Store,
    source: &str,
    stop: &AtomicBool,
    p: &Progress,
) -> Result<()> {
    download_at(db, source, stop, 11434, p)
}
fn download_at(db: &Store, source: &str, stop: &AtomicBool, port: u16, p: &Progress) -> Result<()> {
    if catalog()
        .iter()
        .any(|m| m["source"] == source && m["unsupported"] == true)
    {
        return Err("Model vyžaduje Apple Silicon".into());
    }
    let m = catalog()
        .iter()
        .find(|m| m["source"] == source)
        .ok_or("Neznámý model")?;
    p.stage("Čekám na přístup k modelům");
    let root = model_root(db)?;
    let _change = reserve_local(&root.join("models.lock"), stop)?;
    if m["engine"] == "Ollama" {
        let mut cmd = crate::system::curl_command();
        cmd.args([
            "-q",
            "--noproxy",
            "*",
            "-sS",
            "--no-buffer",
            "--connect-timeout",
            "5",
            "--max-time",
            "86400",
            "-H",
            "Content-Type: application/json",
            "--data-binary",
            "@-",
            &format!("http://127.0.0.1:{port}/api/pull"),
        ]);
        p.stage("Ollama · načítám seznam souborů");
        let mut lines = Lines::default();
        let mut digest = String::new();
        let mut layer = 0;
        let raw = run_observed(
            &mut cmd,
            &root,
            &json!({"model":source,"stream":true}).to_string(),
            stop,
            None,
            |out, _| {
                lines.poll(out, |v| {
                    if let Some(id) = v["digest"].as_str() {
                        if id != digest {
                            layer += 1;
                            digest = id.into();
                            p.stage(&lang::trf("Ollama · vrstva {}", &[&layer]));
                        }
                        p.bytes(
                            v["completed"].as_u64().unwrap_or_default(),
                            v["total"].as_u64().unwrap_or_default(),
                        );
                    } else if s(&v["status"]).starts_with("verifying") {
                        p.stage("Ollama · ověřuji soubory");
                    }
                });
            },
        )
        .map_err(|e| format!("Ollama · {e}"))?;
        let last: V = serde_json::from_str(
            raw.trim_end()
                .lines()
                .next_back()
                .ok_or("Ollama neodpověděla.")?,
        )?;
        if let Some(error) = last["error"].as_str() {
            return Err(format!("Ollama · {error}").into());
        }
        p.stage("Kontroluji instalaci");
        if last["status"] != "success" || !local_models_at(port).iter().any(|t| t == source) {
            return Err("Ollama nepotvrdila stažení.".into());
        }
        return Ok(());
    }
    let dir = folder(&root, m);
    if dir.is_symlink() {
        return Err("Složka modelu nesmí být odkaz.".into());
    }
    fs::create_dir_all(&dir)?;
    p.stage("Připravuji prostředí Python");
    let uv = find("uv").ok_or("Chybí uv. Nainstalujte jej pro modely Hugging Face.")?;
    let python = interpreter(&root, m);
    if !executable(&python) {
        run(
            Command::new(&uv)
                .args(["venv", "--python", "3.11"])
                .arg(root.join("Envs").join(s(&m["engine"]))),
            &root,
            "",
            stop,
        )?;
    }
    let mut install = Command::new(&uv);
    install
        .args(["pip", "install", "--python"])
        .arg(&python)
        .arg("huggingface-hub");
    match s(&m["engine"]) {
        "MLX Audio" => {
            install.args(["mlx-audio[tts,stt]", "soundfile"]);
        }
        "Diffusers" => {
            install.args([
                "diffusers",
                "transformers",
                "accelerate",
                "torch",
                "torchvision",
                "sentencepiece",
                "imageio[ffmpeg]",
                "protobuf",
                "pillow",
            ]);
        }
        _ => {}
    }
    p.stage("Instaluji knihovny modelu");
    run(&mut install, &root, "", stop)?;
    p.stage("Hugging Face · soubory modelu");
    worker(
        &python,
        &root,
        &json!({"action":"download","source":source,"model":dir}),
        stop,
        Some(p),
    )
    .map_err(|err| {
        if stop.load(std::sync::atomic::Ordering::Relaxed) {
            return err;
        }
        match download_problem(source, &err.to_string()) {
            Some(message) => message.into(),
            None => err,
        }
    })?;
    p.stage("Ověřuji soubory modelu");
    if !complete(&dir) {
        return Err("Neúplné váhy modelu".into());
    }
    p.stage("Hugging Face · ověřeno · 100 %");
    Ok(())
}
pub fn generate(
    db: &Store,
    group: &str,
    prompt: &str,
    input: Option<&Path>,
    stop: &AtomicBool,
) -> Result<String> {
    generate_traced(&flow::Trace::default(), db, group, prompt, input, stop)
}
pub fn generate_traced(
    trace: &flow::Trace,
    db: &Store,
    group: &str,
    prompt: &str,
    input: Option<&Path>,
    stop: &AtomicBool,
) -> Result<String> {
    if matches!(group, "3D" | "Řeč na text") && !input.is_some_and(Path::is_file) {
        return Err("Vyberte vstupní soubor".into());
    }
    if !matches!(group, "3D" | "Řeč na text") && prompt.trim().is_empty() {
        return Err("Chybí zadání".into());
    }
    let items = inventory(db);
    let m = select(&items, group, prompt, input.is_some(), memory())
        .ok_or("Chybí stažený model s kompatibilním prostředím.")?;
    let model = json!({"provider":"local","model":m["source"]});
    trace.measure(flow::Phase::Tool("Local · generování"),&model,||{
    if group == "Text" {
        let reply = ask(&model, Effort::Free, prompt, None, &[], stop)?;
        db.record(&model, &reply.usage)?;
        return Ok(reply.text);
    }
    // Use the same lock order as uninstall. A download may update a shared
    // Python environment, and another window may remove weights while we wait.
    let root = model_root(db)?;
    let _change = reserve_local(&root.join("models.lock"), stop)?;
    let _slot = reserve_local(&local_lock_path()?, stop)?;
    if !complete(&folder(&root, m)) {
        return Err("Model už není kompletní. Obnovte seznam a znovu jej stáhněte.".into());
    }
    wait_for_ollama(stop, true)?;
    let ext = match group {
        "Obrázky" => "png",
        "Video" => "mp4",
        "3D" => "glb",
        "Řeč na text" => "txt",
        _ => "wav",
    };
    let dir = root.join("Outputs");
    fs::create_dir_all(&dir)?;
    let output = dir.join(format!("{}.{ext}", id()));
    let request = json!({"model":folder(&root,m),"source":m["source"],"group":group,"input":input.unwrap_or(Path::new("")),"prompt":prompt,"output":output});
    let _active = Live::start(s(&m["source"]));
    let custom = adapter(&root, m);
    if m["engine"] == "Adaptér" && executable(&custom) {
        let mut cmd = Command::new(custom);
        offline(&mut cmd);
        run(&mut cmd, &root, &request.to_string(), stop)?;
    } else {
        let python = if m["name"] == "Stable Fast 3D" {
            root.join(if cfg!(windows) {
                "Envs/SF3D/Scripts/python.exe"
            } else {
                "Envs/SF3D/bin/python"
            })
        } else {
            interpreter(&root, m)
        };
        worker(&python, &root, &request, stop, None)?;
    }
    if !output.is_file() || output.metadata()?.len() == 0 {
        return Err("Chybí výstup modelu".into());
    }
    if ext == "txt" {
        return Ok(fs::read_to_string(output)?);
    }
    Ok(output.display().to_string())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn catalog_and_selection() {
        let mut items = catalog().to_vec();
        assert_eq!(items.len(), 27);
        let groups = [
            "Text",
            "Obrázky",
            "Video",
            "Text na řeč",
            "3D",
            "Řeč na text",
            "Hudba",
        ];
        assert_eq!(
            groups.map(|g| items.iter().filter(|m| m["group"] == g).count()),
            [4, 4, 4, 4, 4, 3, 4]
        );
        assert!(select(&items, "Text", "", false, 32).is_none());
        for m in &mut items {
            m["installed"] = json!(true);
            m["ready"] = json!(true);
        }
        assert_eq!(
            select(&items, "Text", "rust", false, 32).unwrap()["source"],
            "inkling-2-mini:latest"
        );
        assert_eq!(
            select(&items, "Text", "rust", false, 16).unwrap()["source"],
            "gemma4:12b"
        );
    }
    #[cfg(windows)]
    #[test]
    fn windows_catalog_and_executables() {
        let root = Path::new("models");
        let model = catalog()
            .iter()
            .find(|m| m["engine"] == "MLX Audio")
            .unwrap();
        assert_eq!(model["unsupported"], true);
        assert!(interpreter(root, model).ends_with("Scripts/python.exe"));
        assert!(adapter(root, model).to_string_lossy().ends_with(".exe"));
    }
    #[test]
    fn memory_order_and_hardware() {
        let rows = catalog();
        assert!(
            rows.windows(2)
                .all(|p| p[0]["ram"].as_u64() <= p[1]["ram"].as_u64())
        );
        for m in rows {
            assert!(m["ram"].as_u64().unwrap() > 0);
            assert!(!s(&m["gpu"]).is_empty() && !s(&m["mac"]).is_empty());
        }
    }
    #[test]
    fn uninstall_keeps_other_models_and_shared_files() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let db = Store(tmp.path().to_owned());
        let root = model_root(&db)?;
        let mut media = catalog().iter().filter(|m| m["engine"] == "MLX Audio");
        let first = media.next().unwrap();
        let second = media.next().unwrap();
        let a = folder(&root, first);
        let b = folder(&root, second);
        for path in [&a, &b] {
            fs::create_dir_all(path)?;
            fs::write(path.join(".onzy.json"), r#"{"a.bin":2}"#)?;
            fs::write(path.join("a.bin"), "ab")?
        }
        fs::create_dir(root.join("Envs"))?;
        remove_weights(&root, first)?;
        assert!(!a.exists() && complete(&b) && root.join("Envs").exists());
        #[cfg(unix)]
        std::os::unix::fs::symlink(&b, &a)?;
        #[cfg(unix)]
        assert!(remove_weights(&root, first).is_err());
        assert!(complete(&b));
        Ok(())
    }
    #[test]
    fn ollama_removes_exact_tag() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let server = tiny_http::Server::http("127.0.0.1:0")?;
        let port = server.server_addr().to_ip().unwrap().port();
        let handle = std::thread::spawn(move || -> Result<()> {
            let mut req = server
                .recv_timeout(std::time::Duration::from_secs(5))?
                .ok_or("timeout")?;
            let body: V = serde_json::from_reader(req.as_reader())?;
            assert_eq!(req.url(), "/api/delete");
            assert_eq!(req.method(), &tiny_http::Method::Delete);
            assert_eq!(body, json!({"model":"example/test:4b"}));
            req.respond(tiny_http::Response::empty(200))?;
            Ok(())
        });
        delete_tag(tmp.path(), "example/test:4b", port, &AtomicBool::new(false))?;
        handle.join().unwrap()
    }
    #[test]
    fn download_confirms_tag_and_releases_lock() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let db = Store(tmp.path().join("Příliš žluťoučký"));
        let lock = model_root(&db)?.join("models.lock");
        fs::write(&lock, "")?;
        let source = s(&catalog().iter().find(|m| m["engine"] == "Ollama").unwrap()["source"]);
        let server = tiny_http::Server::http("127.0.0.1:0")?;
        let port = server.server_addr().to_ip().unwrap().port();
        let handle = std::thread::spawn(move || -> Result<()> {
            for path in ["/api/pull", "/api/tags"] {
                let mut req = server
                    .recv_timeout(std::time::Duration::from_secs(8))?
                    .ok_or("timeout")?;
                assert_eq!(req.url(), path);
                let body = if path == "/api/pull" {
                    assert_eq!(req.method(), &tiny_http::Method::Post);
                    let body: V = serde_json::from_reader(req.as_reader())?;
                    assert_eq!(body, json!({"model":source,"stream":true}));
                    json!({"status":"success"})
                } else {
                    json!({"models":[{"name":source}]})
                };
                let mut response = body.to_string();
                if path == "/api/pull" {
                    response = format!(
                        "{}\n{}\n",
                        json!({"digest":"sha256:example","completed":100,"total":200}),
                        response
                    )
                }
                req.respond(tiny_http::Response::from_string(response))?;
            }
            Ok(())
        });
        let stop = AtomicBool::new(false);
        download_at(&db, source, &stop, port, &Progress::default())?;
        handle.join().unwrap()?;
        let _guard = reserve_local(&lock, &stop)?;
        Ok(())
    }

    #[test]
    fn each_media_model_can_be_installed_removed_and_repaired() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let root = tmp.path().join("Příliš dlouhá cesta se složkou médií");
        let models = catalog()
            .iter()
            .filter(|m| m["engine"] != "Ollama")
            .collect::<Vec<_>>();
        let mut paths = std::collections::HashSet::new();
        for m in &models {
            let path = folder(&root, m);
            assert!(paths.insert(path.clone()));
            fs::create_dir_all(path.join("část"))?;
            fs::write(
                path.join(".onzy.json"),
                r#"{"část/model.safetensors":3,"config.json":2}"#,
            )?;
            fs::write(path.join("config.json"), b"{}")?;
            fs::write(path.join("část/model.safetensors"), b"ab")?;
            assert!(!complete(&path));
            fs::write(path.join("část/model.safetensors"), b"abc")?;
            assert!(complete(&path));
        }
        let outputs = root.join("Outputs");
        fs::create_dir_all(&outputs)?;
        fs::write(outputs.join("keep.wav"), b"test")?;
        for m in models {
            let path = folder(&root, m);
            remove_weights(&root, m)?;
            assert!(!path.exists() && paths.remove(&path));
            assert!(remove_weights(&root, m).is_err());
            assert!(paths.iter().all(|other| complete(other)));
        }
        assert_eq!(fs::read(outputs.join("keep.wav"))?, b"test");
        Ok(())
    }

    #[test]
    fn partial_download() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let dir = tmp.path();
        fs::write(dir.join(".onzy.json"), r#"{"a.bin":2}"#)?;
        assert!(!complete(dir));
        fs::write(dir.join("a.bin"), "a")?;
        assert!(!complete(dir));
        fs::write(dir.join("a.bin"), "aa")?;
        assert!(complete(dir));
        Ok(())
    }
}
