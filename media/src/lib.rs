//! Optional Rust extension hosted by the selected model's isolated interpreter.
use pyo3::{
    exceptions::PyValueError,
    prelude::*,
    types::{PyDict, PyList},
};
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, path::Path};
fn invalid(msg: &str) -> PyErr {
    PyValueError::new_err(msg.to_owned())
}

fn snapshot(
    py: Python<'_>,
    source: &str,
    path: &str,
    encoder: bool,
    files: &mut BTreeMap<String, u64>,
) -> PyResult<()> {
    let hf = py.import("huggingface_hub")?;
    let kwargs = PyDict::new(py);
    kwargs.set_item("files_metadata", true)?;
    let info = hf
        .getattr("HfApi")?
        .call0()?
        .call_method("model_info", (source,), Some(&kwargs))?;
    let sha: String = info.getattr("sha")?.extract()?;
    let mut count = 0;
    for entry in info.getattr("siblings")?.try_iter()? {
        let f = entry?;
        let name: String = f.getattr("rfilename")?.extract()?;
        if encoder && !name.starts_with("text_encoder/") {
            continue;
        }
        if Path::new(&name)
            .components()
            .any(|c| !matches!(c, std::path::Component::Normal(_)))
            || name.starts_with(".onzy")
        {
            return Err(invalid("Neplatná cesta souboru"));
        }
        files.insert(name, f.getattr("size")?.extract()?);
        count += 1;
    }
    if count == 0 || sha.is_empty() {
        return Err(invalid("Chybí metadata modelu"));
    }
    let args = PyDict::new(py);
    args.set_item("revision", sha)?;
    args.set_item("local_dir", path)?;
    args.set_item("max_workers", 3)?;
    if encoder {
        args.set_item("allow_patterns", ["text_encoder/*"])?;
    }
    // Count only files declared in the pinned snapshot, including resumable
    // partial downloads. Do not follow links or walk unrelated directories.
    let root = Path::new(path);
    let total = files
        .values()
        .try_fold(0u64, |sum, n| sum.checked_add(*n))
        .ok_or_else(|| invalid("Neplatná velikost modelu"))?;
    let (tx, rx) = std::sync::mpsc::channel::<()>();
    std::thread::scope(|scope| {
        let manifest = &*files;
        scope.spawn(move || {
            loop {
                let mut done = 0;
                let mut missing = BTreeMap::<_, u64>::new();
                for (file, size) in manifest {
                    let found = root
                        .join(file)
                        .symlink_metadata()
                        .ok()
                        .filter(|m| m.is_file() && m.len() == *size)
                        .is_some();
                    if found {
                        done += size;
                    } else if let Some(parent) = Path::new(file).parent() {
                        *missing.entry(parent).or_default() += size;
                    }
                }
                for (parent, limit) in missing {
                    let dir = root.join(".cache/huggingface/download").join(parent);
                    let mut bytes = 0u64;
                    for item in fs::read_dir(dir).into_iter().flatten().flatten() {
                        if item.path().extension().is_some_and(|x| x == "incomplete")
                            && let Ok(m) = item.metadata()
                            && m.is_file()
                        {
                            bytes = bytes.saturating_add(m.len());
                        }
                    }
                    done += bytes.min(limit.saturating_sub(1));
                }
                println!("{}", json!({"done":done,"total":total}));
                if !matches!(
                    rx.recv_timeout(std::time::Duration::from_secs(1)),
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout)
                ) {
                    break;
                }
            }
        });
        let result = hf
            .getattr("snapshot_download")
            .and_then(|f| f.call((source,), Some(&args)));
        drop(tx);
        result.map(|_| ())
    })?;
    Ok(())
}

#[pyfunction]
fn run(py: Python<'_>, raw: &str) -> PyResult<()> {
    let request: Value = serde_json::from_str(raw).map_err(|_| invalid("Neplatné zadání"))?;
    let get = |k: &str| request[k].as_str().unwrap_or("");
    let (path, source, group, input, prompt, output) = (
        get("model"),
        get("source"),
        get("group"),
        get("input"),
        get("prompt"),
        get("output"),
    );
    if get("action") == "download" {
        let mut files = BTreeMap::new();
        snapshot(py, source, path, false, &mut files)?;
        if source == "MiniMaxAI/MiniMax-H3-Image" {
            snapshot(py, "MiniMaxAI/MiniMax-H3", path, true, &mut files)?;
        }
        let root = Path::new(path);
        for (file, size) in &files {
            let info = root.join(file).symlink_metadata()?;
            if !info.is_file() || info.len() != *size {
                return Err(invalid("Neúplný soubor"));
            }
        }
        let tmp = root.join(format!(".onzy-{}", std::process::id()));
        fs::write(&tmp, json!(files).to_string())?;
        fs::rename(tmp, root.join(".onzy.json"))?;
        // A final file can finish between two samples. Report completion only
        // after every size matches and the manifest is in place.
        let total = files
            .values()
            .try_fold(0u64, |sum, n| sum.checked_add(*n))
            .ok_or_else(|| invalid("Neplatná velikost modelu"))?;
        println!("{}", json!({"done":total,"total":total}));
        return Ok(());
    }
    let opts = PyDict::new(py);
    match group {
        "Řeč na text" => {
            let model = py
                .import("mlx_audio.stt.utils")?
                .call_method1("load", (path,))?;
            let text: String = model
                .call_method1("generate", (input,))?
                .getattr("text")?
                .extract()?;
            fs::write(output, text)?;
        }
        "Text na řeč" | "Hudba" => {
            let model = py.import("mlx_audio.tts")?.call_method1("load", (path,))?;
            opts.set_item("text", prompt)?;
            if group == "Hudba" {
                opts.set_item("duration", 30.0)?;
            }
            if source.contains("Qwen3-TTS") {
                opts.set_item("voice", "Vivian")?;
            }
            let np = py.import("numpy")?;
            let chunks = PyList::empty(py);
            let mut rate = 0u32;
            for part in model.call_method("generate", (), Some(&opts))?.try_iter()? {
                let part = part?;
                chunks.append(
                    np.call_method1("asarray", (part.getattr("audio")?, np.getattr("float32")?))?,
                )?;
                rate = part.getattr("sample_rate")?.extract()?;
            }
            if rate == 0 {
                return Err(invalid("Chybí zvuk"));
            }
            let audio = np.call_method1("concatenate", (chunks,))?;
            py.import("soundfile")?
                .call_method1("write", (output, audio, rate))?;
        }
        "Obrázky" | "Video" => {
            let fibo = source == "briaai/Fibo-2.0-dev";
            let video = group == "Video";
            let class = if video {
                "WanPipeline"
            } else if fibo {
                "BriaFibo2Pipeline"
            } else {
                "ZImagePipeline"
            };
            let args = PyDict::new(py);
            args.set_item("torch_dtype", py.import("torch")?.getattr("bfloat16")?)?;
            args.set_item("local_files_only", true)?;
            args.set_item("use_safetensors", true)?;
            #[cfg(windows)]
            let device = if py
                .import("torch")?
                .getattr("cuda")?
                .call_method0("is_available")?
                .is_truthy()?
            {
                "cuda"
            } else {
                return Err(invalid(
                    "Tento model vyžaduje PyTorch s podporou CUDA a grafickou kartu NVIDIA.",
                ));
            };
            #[cfg(not(windows))]
            let device = "mps";
            let pipe = py
                .import("diffusers")?
                .getattr(class)?
                .call_method("from_pretrained", (path,), Some(&args))?
                .call_method1("to", (device,))?;
            let (w, h, steps, scale) = if video {
                (640, 384, 30, 5.)
            } else if fibo {
                (1024, 1024, 50, 5.)
            } else {
                (768, 768, 9, 0.)
            };
            opts.set_item("prompt", prompt)?;
            opts.set_item("height", h)?;
            opts.set_item("width", w)?;
            opts.set_item("guidance_scale", scale)?;
            opts.set_item("num_inference_steps", steps)?;
            if fibo {
                if !prompt.trim_start().starts_with('{') {
                    opts.set_item("prompt", json!({"short_description":prompt}).to_string())?;
                }
                opts.set_item("negative_prompt", r#"{"short_description":""}"#)?;
                opts.set_item(
                    "fonts",
                    [
                        format!("{path}/fonts/Aileron-Regular.otf"),
                        format!("{path}/fonts/DejaVuSans.ttf"),
                    ],
                )?;
            }
            if video {
                pipe.getattr("vae")?.call_method0("enable_tiling")?;
                opts.set_item("num_frames", 33)?;
                let frames = pipe.call((), Some(&opts))?.getattr("frames")?.get_item(0)?;
                py.import("diffusers.utils")?
                    .call_method1("export_to_video", (frames, output, 24))?;
            } else {
                pipe.call((), Some(&opts))?
                    .getattr("images")?
                    .get_item(0)?
                    .call_method1("save", (output,))?;
            }
        }
        "3D" if source == "stabilityai/stable-fast-3d" => {
            let utils = py.import("sf3d.utils")?;
            let image = py
                .import("PIL.Image")?
                .call_method1("open", (input,))?
                .call_method1("convert", ("RGBA",))?;
            if image
                .call_method1("getchannel", ("A",))?
                .call_method0("getextrema")?
                .get_item(0)?
                .extract::<u8>()?
                == 255
            {
                return Err(invalid("Připojte PNG s průhledným pozadím."));
            }
            let image = utils.call_method1("resize_foreground", (image, 0.85))?;
            let args = PyDict::new(py);
            args.set_item("config_name", "config.yaml")?;
            args.set_item("weight_name", "model.safetensors")?;
            py.import("torch")?
                .call_method1("set_grad_enabled", (false,))?;
            let model = py.import("sf3d.system")?.getattr("SF3D")?.call_method(
                "from_pretrained",
                (path,),
                Some(&args),
            )?;
            model.call_method1("to", (utils.call_method0("get_device")?,))?;
            model.call_method0("eval")?;
            opts.set_item("bake_resolution", 1024)?;
            opts.set_item("remesh", "none")?;
            opts.set_item("vertex_count", -1)?;
            let mesh = model
                .call_method("run_image", (PyList::new(py, [image])?,), Some(&opts))?
                .get_item(0)?;
            let mesh = if mesh.is_instance_of::<PyList>() {
                mesh.get_item(0)?
            } else {
                mesh
            };
            mesh.call_method1("export", (output,))?;
        }
        _ => return Err(invalid("Chybí adaptér")),
    }
    Ok(())
}
#[pymodule]
fn onzy_media(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(wrap_pyfunction!(run, m)?)?;
    Ok(())
}
