use crate::*;
use std::{
    env, fs,
    io::{Read, Seek, Write},
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};
// Family keys stay stable for effort preferences, quotas, live counters and routing.
// Only the CLI boundary uses the pinned Claude Code model ID.
pub struct ClaudeModel<'a> {
    pub id: &'a str,
    pub label: &'a str,
}

pub fn claude_model(family: &str) -> ClaudeModel<'_> {
    let (id, label) = match family {
        "opus" => ("claude-opus-5-6", "Opus 5.6"),
        "sonnet" => ("claude-sonnet-5-6", "Sonnet 5.6"),
        "haiku" => ("haiku", "Haiku"),
        _ => (family, family),
    };
    ClaudeModel { id, label }
}

pub const SERVICES: [(&str, &str, &str); 5] = [
    ("chatgpt", "ChatGPT", "codex"),
    ("claude", "Claude", "claude"),
    ("gemini", "Gemini", "agy"),
    ("copilot", "Copilot", "copilot"),
    ("local", "Ollama", "ollama"),
];
#[cfg(windows)]
pub(crate) fn paths() -> String {
    let mut dirs = Vec::new();
    for (key, suffix) in [
        ("USERPROFILE", ".local/bin"),
        ("USERPROFILE", ".codex/bin"),
        ("LOCALAPPDATA", "Programs/Ollama"),
        ("LOCALAPPDATA", "Microsoft/WinGet/Links"),
        ("LOCALAPPDATA", "Microsoft/WindowsApps"),
        ("APPDATA", "npm"),
        ("ProgramFiles", "Git/cmd"),
    ] {
        if let Some(base) = env::var_os(key) {
            dirs.push(PathBuf::from(base).join(suffix));
        }
    }
    if let Some(path) = env::var_os("PATH") {
        dirs.extend(env::split_paths(&path).filter(|p| p.is_absolute()));
    }
    env::join_paths(dirs)
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}
#[cfg(unix)]
pub(crate) fn paths() -> String {
    let h = env::var("HOME").unwrap_or_default();
    format!(
        "{h}/.local/bin:/opt/homebrew/bin:/usr/local/bin:{h}/.npm-global/bin:{h}/.codex/bin:/Applications/Codex.app/Contents/Resources:{h}/Applications/Codex.app/Contents/Resources:/Applications/Ollama.app/Contents/Resources:{h}/Applications/Ollama.app/Contents/Resources:/usr/bin:/bin:/usr/sbin:/sbin"
    )
}
pub fn find(name: &str) -> Option<PathBuf> {
    if env::var_os("ONZY_SMOKE").is_some()
        && env::var_os("ONZY_OFFLINE").is_some()
        && env::var_os("ONZY_SETUP_TEST").is_some()
    {
        return None;
    }
    #[cfg(windows)]
    let name = if name.to_lowercase().ends_with(".exe") {
        name.to_owned()
    } else {
        format!("{name}.exe")
    };
    #[cfg(windows)]
    let name = name.as_str();
    env::split_paths(&paths())
        .map(|p| p.join(name))
        .find(|p| system::executable(p))
}
pub(crate) fn run(cmd: &mut Command, dir: &Path, input: &str, stop: &AtomicBool) -> Result<String> {
    run_counted(cmd, dir, input, stop, None)
}
struct Activity {
    changed: Instant,
    paused: bool,
    model: String,
    tokens: Option<u64>,
}
static LIVE: std::sync::Mutex<std::collections::BTreeMap<u64, Activity>> =
    std::sync::Mutex::new(std::collections::BTreeMap::new());
#[derive(Default)]
pub struct LiveModels {
    pub changed: std::collections::BTreeMap<String, Instant>,
    pub tokens: std::collections::BTreeMap<String, u64>,
    pub active: std::collections::BTreeSet<String>,
}
pub fn live_models() -> LiveModels {
    let mut snapshot = LiveModels::default();
    if let Ok(rows) = LIVE.lock() {
        for activity in rows.values() {
            if !activity.paused {
                snapshot.active.insert(activity.model.clone());
                snapshot
                    .changed
                    .entry(activity.model.clone())
                    .and_modify(|t| *t = (*t).max(activity.changed))
                    .or_insert(activity.changed);
            }
            if let Some(n) = activity.tokens {
                *snapshot.tokens.entry(activity.model.clone()).or_default() += n;
            }
        }
    }
    snapshot
}
pub fn live_tokens() -> std::collections::BTreeMap<String, u64> {
    live_models().tokens
}
pub(crate) struct Live(u64);
impl Live {
    pub(crate) fn update(&self, tokens: u64, paused: bool) {
        if let Ok(mut rows) = LIVE.lock()
            && let Some(activity) = rows.get_mut(&self.0)
        {
            if activity.tokens != Some(tokens) {
                activity.changed = Instant::now();
            }
            activity.tokens = Some(tokens);
            activity.paused = paused;
        }
    }
    pub(crate) fn start(model: &str) -> Self {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        if let Ok(mut rows) = LIVE.lock() {
            rows.insert(
                id,
                Activity {
                    changed: Instant::now(),
                    model: model.to_owned(),
                    tokens: None,
                    paused: false,
                },
            );
        }
        Self(id)
    }
}
#[test]
fn activity_lifetime() {
    let key = "test-activity";
    let a = Live::start(key);
    let b = Live::start(key);
    drop(a);
    assert!(live_models().active.contains(key));
    assert!(!live_tokens().contains_key(key));
    drop(b);
    assert!(!live_models().active.contains(key));
}
impl Drop for Live {
    fn drop(&mut self) {
        if let Ok(mut rows) = LIVE.lock() {
            rows.remove(&self.0);
        }
    }
}
fn run_counted(
    cmd: &mut Command,
    dir: &Path,
    input: &str,
    stop: &AtomicBool,
    model: Option<(&str, &str, &str, Option<&AnswerPreview>)>,
) -> Result<String> {
    run_observed(cmd, dir, input, stop, model, |_, _| {})
}

pub(crate) fn run_observed(
    cmd: &mut Command,
    dir: &Path,
    input: &str,
    stop: &AtomicBool,
    model: Option<(&str, &str, &str, Option<&AnswerPreview>)>,
    mut observe: impl FnMut(&fs::File, &fs::File),
) -> Result<String> {
    if stop.load(Ordering::Relaxed) {
        return Err("Zastaveno".into());
    }
    let mut stdin = tempfile::tempfile()?;
    stdin.write_all(input.as_bytes())?;
    stdin.rewind()?;
    #[cfg(unix)]
    let mut out = tempfile::tempfile()?;
    // seek_read on Windows changes the handle's cursor. A clone shares
    // that cursor, so give the writer a separately opened handle.
    #[cfg(windows)]
    let capture = tempfile::NamedTempFile::new()?;
    #[cfg(windows)]
    let mut out = capture.reopen()?;
    #[cfg(windows)]
    let writer = capture.reopen()?;
    #[cfg(unix)]
    let writer = out.try_clone()?;
    let mut err = tempfile::tempfile()?;
    let overrides = cmd
        .get_envs()
        .filter_map(|(k, v)| v.map(|v| (k.to_owned(), v.to_owned())))
        .collect::<Vec<_>>();
    cmd.env_clear().env("PATH", paths());
    for k in [
        "HOME",
        "USER",
        "TMPDIR",
        "LANG",
        "LOGNAME",
        "CODEX_HOME",
        "CLAUDE_CONFIG_DIR",
    ] {
        if let Some(v) = env::var_os(k) {
            cmd.env(k, v);
        }
    }
    let program = cmd.get_program().to_owned();
    let tool = Path::new(&program)
        .file_name()
        .and_then(|v| v.to_str())
        .unwrap_or_default();
    let tool = tool.strip_suffix(".exe").unwrap_or(tool);
    let quota = (tool == "agy"
        && (cmd.get_args().eq(["usage", "--json"]) || cmd.get_args().eq(["models"])))
        || (tool == "copilot" && cmd.get_args().any(|a| a == "--headless"))
        || (tool == "claude"
            && (cmd.get_args().any(|a| a == "/usage") || cmd.get_args().eq(["auth", "status"])));
    let rpc = tool == "codex" && cmd.get_args().eq(["app-server"]);
    let pull = tool == "curl"
        && cmd
            .get_args()
            .any(|a| a.to_string_lossy().ends_with("/api/pull"));
    let long = tool == "winget" || tool == "uv" || tool == "python" || pull;
    let app_test = tool == "sandbox-exec"
        && cmd
            .get_args()
            .any(|a| a == "--test-threads=1" || a == "--test-reporter=tap" || a == "-I");
    let login_status = tool == "codex" && cmd.get_args().eq(["login", "status"]);
    if tool == "copilot" {
        let home = store::Store::open()?.0.join("copilot");
        fs::create_dir_all(&home)?;
        cmd.env("COPILOT_HOME", home)
            .env("COPILOT_AUTO_UPDATE", "false");
    }
    system::prepare(cmd);
    cmd.envs(overrides);
    if app_test {
        cmd.env_clear();
    }
    let mut child = cmd
        .current_dir(dir)
        .stdin(if rpc {
            std::process::Stdio::piped()
        } else {
            stdin.into()
        })
        .stdout(writer)
        .stderr(if login_status {
            out.try_clone()?
        } else {
            err.try_clone()?
        })
        .spawn()?;
    if rpc
        && let Some(pipe) = child.stdin.as_mut()
        && pipe.write_all(input.as_bytes()).is_err()
    {
        let _ = child.kill();
        let _ = child.wait();
        return Err(crate::lang::tr("Codex neodpověděl").into());
    }
    let mut counter = model.map(|(service, name, prompt, preview)| {
        (
            Live::start(name),
            meter::Meter::new(prompt).preview(preview),
            service,
        )
    });
    let start = Instant::now();
    let status = loop {
        let status = child.try_wait()?;
        observe(&out, &err);
        if let Some(status) = status {
            break status;
        }
        if let Some((counter, meter, service)) = &mut counter {
            meter.poll(&out, service);
            counter.update(meter.total(), false);
        }
        if rpc {
            let mut buf = vec![0; out.metadata()?.len().min(4_000_000) as usize];
            let n = system::read_at(&out, &mut buf, 0)?;
            let raw = String::from_utf8_lossy(&buf[..n]);
            let ids = raw
                .lines()
                .filter_map(|l| serde_json::from_str::<V>(l).ok()?["id"].as_i64())
                .collect::<Vec<_>>();
            if [1, 2, 3].iter().all(|i| ids.contains(i)) || start.elapsed().as_secs() >= 15 {
                let _ = child.kill();
                child.wait()?;
                return Ok(raw.into_owned());
            }
        }
        if stop.load(Ordering::Relaxed)
            || start.elapsed().as_secs()
                > if app_test {
                    30
                } else if quota {
                    15
                } else if long {
                    86400
                } else {
                    1200
                }
        {
            system::stop(&mut child);
            child.wait()?;
            return Err(if stop.load(Ordering::Relaxed) {
                "Zastaveno"
            } else {
                "Vypršel časový limit"
            }
            .into());
        }
        std::thread::sleep(Duration::from_millis(
            if model.is_some() && start.elapsed().as_secs() < 3 {
                25
            } else {
                100
            },
        ))
    };
    let mut buf = Vec::new();
    if !status.success() {
        err.rewind()?;
        if matches!(tool, "test.sh" | "build-app.sh" | "winget" | "sandbox-exec") {
            for file in [&mut out, &mut err] {
                let offset = file.metadata()?.len().saturating_sub(4000);
                file.seek(std::io::SeekFrom::Start(offset))?;
                file.read_to_end(&mut buf)?;
                buf.push(b'\n');
            }
        } else {
            // Python writes the exception after its stack frames and progress.
            if matches!(tool, "python" | "python.exe" | "python3" | "python3.11") {
                let offset = err.metadata()?.len().saturating_sub(1600);
                err.seek(std::io::SeekFrom::Start(offset))?;
                err.take(1600).read_to_end(&mut buf)?;
            } else {
                err.take(600).read_to_end(&mut buf)?;
            }
        }
        if matches!(tool, "codex" | "claude" | "agy" | "copilot") {
            out.rewind()?;
            let mut data = String::new();
            out.take(4_000_000).read_to_string(&mut data)?;
            for line in data.lines().rev() {
                if let Ok(v) = serde_json::from_str::<V>(line) {
                    let msg = if v["is_error"] == true {
                        s(&v["result"])
                    } else {
                        service_error(&v).unwrap_or_default()
                    };
                    if !msg.is_empty() {
                        return Err(msg.to_owned().into());
                    }
                }
            }
        }
        let detail = String::from_utf8_lossy(&buf);
        if tool == "copilot" && detail.contains("No authentication information") {
            return Err(availability::AccountIssue::SignIn(
                crate::lang::tr(
                    "Copilot není přihlášený. Otevřete Účty a u Copilotu zvolte Přihlásit.",
                )
                .into(),
            )
            .into());
        }
        return Err(format!("{status} {detail}").into());
    }
    // Only the terminal NDJSON record determines the result of a pull.
    // Avoid reading hours of layer progress back into RAM.
    let offset = if pull {
        out.metadata()?.len().saturating_sub(65536)
    } else {
        0
    };
    out.seek(std::io::SeekFrom::Start(offset))?;
    out.take(32 * 1024 * 1024).read_to_end(&mut buf)?;
    Ok(String::from_utf8_lossy(&buf).into_owned())
}

fn service_error(v: &V) -> Option<&str> {
    [
        &v["error"]["message"],
        &v["error"],
        &v["result"]["error"]["message"],
        &v["result"]["error"],
        &v["data"]["error"]["message"],
    ]
    .into_iter()
    .filter_map(V::as_str)
    .find(|msg| !msg.is_empty())
}
pub struct Reply {
    pub text: String,
    pub usage: V,
}
// Some Copilot versions stream answer deltas but put exact usage only in
// the journal for the session identified by the final result. Never scan
// other sessions, and never add these counters to already reported usage.
fn copilot_usage(home: &Path, session: &str) -> Option<V> {
    let uid = uuid::Uuid::parse_str(session).ok()?;
    let mut path = home.to_owned();
    for component in ["session-state", &uid.to_string(), "events.jsonl"] {
        path.push(component);
        if path.symlink_metadata().ok()?.is_symlink() {
            return None;
        }
    }
    let meta = path.metadata().ok()?;
    if !meta.is_file() || meta.len() > 8 * 1024 * 1024 {
        return None;
    }
    let mut data = String::new();
    fs::File::open(path)
        .ok()?
        .take(8 * 1024 * 1024)
        .read_to_string(&mut data)
        .ok()?;
    let (mut input, mut cached, mut output) = (0u64, 0u64, 0u64);
    for line in data.lines().filter(|l| l.contains("session.usage_record")) {
        let event = serde_json::from_str::<V>(line).ok()?;
        if event["type"] != "session.usage_record" {
            continue;
        }
        let usage = &event["data"]["usage"];
        input = input.checked_add(usage["inputTokens"].as_u64()?)?;
        output = output.checked_add(usage["outputTokens"].as_u64()?)?;
        cached = cached.checked_add(usage["cacheReadTokens"].as_u64().unwrap_or_default())?;
    }
    (input > 0 || output > 0).then(|| json!({"input":input,"output":output,"cached":cached}))
}

pub fn parse(service: &str, raw: &str) -> Result<Reply> {
    parse_stream(service, raw, false)
}

fn parse_stream(service: &str, raw: &str, project_tool: bool) -> Result<Reply> {
    let mut truncated = false;
    let mut reported_model = None;
    let mut text = String::new();
    let mut deltas = String::new();
    let mut summary = None;
    let (mut input, mut cached, mut output) = (0, 0, 0);
    let n = |v: &V| v.as_u64().unwrap_or_default();
    for line in raw.lines() {
        let Ok(v) = serde_json::from_str::<V>(line) else {
            continue;
        };
        if matches!(service, "gemini" | "copilot")
            && let Some(message) = service_error(&v)
        {
            return Err(message.to_owned().into());
        }
        let d = &v["data"];
        let mut u = &v["usage"];
        match service {
            "chatgpt" => match s(&v["type"]) {
                "item.completed" if v["item"]["type"] == "agent_message" => {
                    text = s(&v["item"]["text"]).to_owned()
                }
                "turn.completed" => cached = n(&u["cached_input_tokens"]),
                "turn.failed" => return Err(s(&v["error"]["message"]).to_owned().into()),
                _ => continue,
            },
            "claude" => {
                if !v["type"].is_null() && v["type"] != "result" {
                    continue;
                }
                if v["is_error"] == true {
                    return Err(s(&v["result"]).to_owned().into());
                }
                text = s(&v["result"]).to_owned();
                // Record only unambiguous IDs from the final provider event.
                reported_model = v["modelUsage"]
                    .as_object()
                    .filter(|models| models.len() == 1)
                    .and_then(|models| models.keys().next().cloned());
                cached = n(&u["cache_read_input_tokens"]);
                input += cached + n(&u["cache_creation_input_tokens"]);
            }
            "copilot" => {
                match s(&v["type"]) {
                    "assistant.message_delta" => deltas.push_str(s(&d["deltaContent"])),
                    "assistant.message" if !s(&d["content"]).is_empty() => {
                        text = s(&d["content"]).to_owned()
                    }
                    "result" => {
                        if text.is_empty() && deltas.is_empty() {
                            text = s(&v["result"]).to_owned();
                        }
                        summary = Some((n(&u["input_tokens"]), n(&u["output_tokens"])));
                    }
                    "assistant.usage" => {
                        input += n(&d["inputTokens"]);
                        cached += n(&d["cacheReadTokens"]);
                        output += n(&d["outputTokens"]);
                    }
                    _ => {}
                }
                continue;
            }
            "gemini" => {
                if v["result"]["status"] != "SUCCESS" {
                    continue;
                }
                text = s(&v["result"]["response"]).to_owned();
                u = &v["result"]["usage"];
                cached = n(&u["cache_read_tokens"]);
                if let Some(total) = u["total_tokens"].as_u64().filter(|v| *v > 0) {
                    let incoming = n(&u["input_tokens"]);
                    input += incoming;
                    output += total.saturating_sub(incoming);
                    continue;
                }
            }
            "local" => {
                if let Some(err) = v["error"].as_str() {
                    return Err(err.to_owned().into());
                }
                text.push_str(s(&v["response"]));
                truncated |= project_tool && v["done_reason"] == "length";
                input = n(&v["prompt_eval_count"]);
                output = n(&v["eval_count"]);
                continue;
            }
            _ => continue,
        }
        input += n(&u["input_tokens"]);
        output += n(&u["output_tokens"]);
    }
    if input == 0
        && output == 0
        && let Some((i, o)) = summary
    {
        input = i;
        output = o;
    }
    if service == "copilot" && text.is_empty() {
        text = deltas;
    }
    // A structured call may exhaust its budget before emitting a single
    // answer token. Keep the metering, but never execute a partial edit.
    if truncated {
        return Ok(Reply {
            text: String::new(),
            usage: json!({"input":input,"cached":cached,"output":output,"truncated":true}),
        });
    }
    if project_tool && text.trim().is_empty() && output > 0 {
        return Ok(Reply {
            text: String::new(),
            usage: json!({"input":input,"cached":cached,"output":output,"empty":true}),
        });
    }
    if text.trim().is_empty() {
        return Err(crate::lang::tr("Chybí odpověď služby").into());
    }
    let mut usage = json!({"input":input,"cached":cached,"output":output});
    if let Some(id) = reported_model {
        usage["providerModel"] = V::String(id);
    }
    Ok(Reply { text, usage })
}

pub fn login(service: &str, index: usize, logout: bool, stop: &AtomicBool) -> Result<()> {
    let tool = SERVICES
        .iter()
        .find(|x| x.0 == service)
        .ok_or("Neznámá služba")?
        .2;
    let mut cmd = Command::new(find(tool).ok_or(crate::lang::tr("Chybí nástroj"))?);
    accounts::profile(&mut cmd, service, index)?;
    let args: &[&str] = if logout {
        match service {
            "claude" => &["auth", "logout"],
            "chatgpt" | "gemini" => &["logout"],
            _ => return Err(crate::lang::tr("Odhlášení není dostupné").into()),
        }
    } else {
        match service {
            "chatgpt" => &["login"],
            "claude" => &["auth", "login", "--claudeai"],
            "gemini" => &["login"],
            "copilot" => &["login", "--web-flow"],
            _ => return Err(crate::lang::tr("Služba nemá přihlášení").into()),
        }
    };
    let dir = tempfile::tempdir()?;
    run(cmd.args(args), dir.path(), "", stop).map_err(|_| {
        if stop.load(Ordering::Relaxed) {
            "Zastaveno"
        } else if logout {
            crate::lang::tr("Odhlášení se nedokončilo. Ověřte stav účtu.")
        } else {
            crate::lang::tr(
                "Přihlášení se nedokončilo. Zkontrolujte potvrzení v prohlížeči a zkuste to znovu.",
            )
        }
    })?;
    availability::account_changed(service);
    Ok(())
}
pub fn subscription(tool: &str, index: usize, stop: &AtomicBool) -> Result<bool> {
    let mut cmd = Command::new(find(tool).ok_or(crate::lang::tr("Chybí nástroj"))?);
    let dir = tempfile::tempdir()?;
    accounts::profile(
        &mut cmd,
        if tool == "claude" {
            "claude"
        } else {
            "chatgpt"
        },
        index,
    )?;
    match tool {
        "codex" => Ok(run(cmd.args(["login", "status"]), dir.path(), "", stop)?
            .to_lowercase()
            .contains("logged in using chatgpt")),
        "claude" => {
            let data = run(cmd.args(["auth", "status"]), dir.path(), "", stop)?;
            let v: V = serde_json::from_str(&data)?;
            Ok(v["loggedIn"] == true && v["authMethod"] == "claude.ai")
        }
        _ => Ok(false),
    }
}
pub fn ask(
    model: &V,
    effort: Effort,
    prompt: &str,
    folder: Option<&Path>,
    images: &[PathBuf],
    stop: &AtomicBool,
) -> Result<Reply> {
    ask_inner(model, effort, prompt, folder, images, stop, Mode::Standard)
}
pub(crate) fn check_model(
    model: &V,
    effort: Effort,
    prompt: &str,
    folder: Option<&Path>,
    images: &[PathBuf],
    stop: &AtomicBool,
) -> Result<Reply> {
    ask_inner(model, effort, prompt, folder, images, stop, Mode::Check)
}
// A task shares short-lived, successful CLI probes between its workers.
// Profiles of different accounts/services do not block each other.
type Probe = std::sync::Arc<std::sync::Mutex<Option<(Instant, accounts::Status)>>>;
#[derive(Default)]
pub(crate) struct TaskCalls {
    probes: std::sync::Mutex<std::collections::BTreeMap<(String, usize), Probe>>,
    pub local: Option<std::sync::Mutex<LocalSession>>,
}

impl TaskCalls {
    fn probe(&self, service: &str, index: usize) -> Probe {
        self.probes
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .entry((service.into(), index))
            .or_default()
            .clone()
    }

    fn status(
        &self,
        service: &str,
        index: usize,
        check: impl FnOnce() -> Result<accounts::Status>,
    ) -> Result<accounts::Status> {
        let lock = self.probe(service, index);
        let mut last = lock.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((at, st)) = &*last
            && at.elapsed() < Duration::from_secs(20)
        {
            return Ok(st.clone());
        }
        let st = check()?;
        if st.signed && st.limits.iter().all(|(_, load, _, _)| *load < 90.) {
            *last = Some((Instant::now(), st.clone()));
        }
        Ok(st)
    }

    fn invalidate(&self, service: &str, index: usize) {
        *self
            .probe(service, index)
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = None;
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Mode<'a> {
    Standard,
    Check,
    Task(&'a TaskCalls, Option<&'a AnswerPreview>),
    Review(&'a TaskCalls, Option<&'a AnswerPreview>),
}

impl Mode<'_> {
    // All workers sharing this local session run under its exclusive guard.
    // Keep the model for the next worker or review, regardless of how many
    // calls preceded this one. Drop still covers cancellation and early exits.
    fn keep_local(self) -> bool {
        matches!(self, Self::Task(..))
    }
}

#[test]
fn shared_local_workers_keep_the_model_until_review() {
    let calls = TaskCalls::default();
    let worker = Mode::Task(&calls, None);
    let review = Mode::Review(&calls, None);
    assert_eq!(
        [worker, worker, worker, review].map(Mode::keep_local),
        [true, true, true, false]
    );
    assert!(!Mode::Check.keep_local());
    assert!(!Mode::Standard.keep_local());
}

pub(crate) fn ask_inner(
    model: &V,
    effort: Effort,
    prompt: &str,
    folder: Option<&Path>,
    images: &[PathBuf],
    stop: &AtomicBool,
    mode: Mode<'_>,
) -> Result<Reply> {
    let checking = matches!(mode, Mode::Check);
    let (scope, preview) = match mode {
        Mode::Task(scope, p) | Mode::Review(scope, p) => (Some(scope), p),
        _ => (None, None),
    };
    let service = s(&model["provider"]);
    if service == "local"
        && let Some(local) = scope.and_then(|scope| scope.local.as_ref())
    {
        let session = local.lock().unwrap_or_else(|e| e.into_inner());
        return session.generate(model, effort, prompt, stop, preview, mode.keep_local());
    }
    if service == "groq" {
        if folder.is_some() || !images.is_empty() {
            return Err("Groq podporuje jen text bez projektu.".into());
        }
        let id = s(&model["model"]);
        return availability::run(service, id, checking, || {
            online::ask(id, prompt, stop, preview)
        });
    }
    if matches!(service, "gemini" | "copilot") {
        return availability::run(service, s(&model["model"]), checking, || {
            attempt_with((0, preview), model, effort, prompt, folder, images, stop)
        });
    }
    if !matches!(service, "claude" | "chatgpt") {
        return attempt_with((0, preview), model, effort, prompt, folder, images, stop);
    }
    let count = accounts::count(service);
    use crate::lang::{tr, trf};
    use availability::AccountIssue;
    let mut reason = AccountIssue::SignIn(format!(
        "{service} · {}",
        tr("Žádný přihlášený účet. Otevřete Účty a přihlaste se.")
    ));
    let mut last = None;
    for i in 0..count {
        if stop.load(Ordering::Relaxed) {
            return Err("Zastaveno".into());
        }
        let check = || accounts::status(service, i, stop);
        let status = match scope {
            Some(scope) => scope.status(service, i, check),
            None => check(),
        };
        let verified = match status {
            Ok(st) => {
                let name = s(&model["model"]);
                let now = chrono::Utc::now().timestamp();
                if st.signed
                    && let Some((title, _, reset, _)) =
                        st.limits.iter().find(|(_, used, reset, family)| {
                            *used >= 100.
                                && *reset > now
                                && (family.is_empty() || name.contains(family))
                        })
                {
                    let detail = trf(
                        "Účet {} · vyčerpaný limit {} · {}",
                        &[&(i + 1), &tr(title), &accounts::countdown(*reset, now)],
                    );
                    reason = AccountIssue::Limit(format!("{service} · {detail}"));
                }
                // model/list may be partial. Explicit diagnostics ask the CLI for the exact ID.
                if checking {
                    st.has_quota(name, true, now)
                } else {
                    st.available(name, count > 1, now)
                }
            }
            Err(_) => subscription(
                if service == "claude" {
                    "claude"
                } else {
                    "codex"
                },
                i,
                stop,
            )
            .unwrap_or(false),
        };
        if !verified {
            continue;
        }
        let attempt = attempt_with((i, preview), model, effort, prompt, folder, images, stop);
        if attempt.is_err()
            && let Some(scope) = scope
        {
            scope.invalidate(service, i);
        }
        match attempt {
            Err(e) if accounts::exhausted(&e.to_string()) && model["staged"] != true => {
                last = Some(e)
            }
            result => return result,
        }
    }
    if checking {
        return Err(last.unwrap_or_else(|| reason.into()));
    }
    Err(last
        .unwrap_or_else(|| trf("{} · žádný přihlášený účet s volným limitem", &[&service]).into()))
}
pub(crate) fn attempt(
    index: usize,
    model: &V,
    effort: Effort,
    prompt: &str,
    folder: Option<&Path>,
    images: &[PathBuf],
    stop: &AtomicBool,
) -> Result<Reply> {
    attempt_with((index, None), model, effort, prompt, folder, images, stop)
}
fn attempt_with(
    (index, preview): (usize, Option<&AnswerPreview>),
    model: &V,
    effort: Effort,
    prompt: &str,
    folder: Option<&Path>,
    images: &[PathBuf],
    stop: &AtomicBool,
) -> Result<Reply> {
    let service = s(&model["provider"]);
    let name = s(&model["model"]);
    if service == "local" {
        return LocalSession::open(name, stop)?
            .generate(model, effort, prompt, stop, preview, false);
    }
    let tool = SERVICES
        .iter()
        .find(|x| x.0 == service)
        .ok_or("Neznámá služba")?
        .2;
    let temp = tempfile::tempdir()?;
    let mut cmd = Command::new(find(tool).ok_or_else(|| crate::lang::trf("Chybí {}", &[&tool]))?);
    accounts::profile(&mut cmd, service, index)?;
    let mut input = prompt.to_string();
    match service {
        "chatgpt" => {
            cmd.args([
                "exec",
                "--ignore-user-config",
                "--ignore-rules",
                "--no-subagents",
                "--skip-git-repo-check",
                "--ephemeral",
                "--json",
                "-m",
                name,
                "-s",
                if model["staged"] == true {
                    "workspace-write"
                } else {
                    "read-only"
                },
                "-c",
                &format!("model_reasoning_effort=\"{}\"", effort.reasoning()),
            ]);
            if let Some(address) = model["endpoint"].as_str() {
                let url = url::Url::parse(address)?;
                if url.scheme() != "https"
                    || url.host_str().is_none()
                    || !url.username().is_empty()
                    || url.password().is_some()
                    || url.query().is_some()
                    || url.fragment().is_some()
                {
                    return Err(crate::lang::tr(
                        "Neplatná adresa MCP. Použijte HTTPS bez přihlašovacích údajů a parametrů.",
                    )
                    .into());
                }
                cmd.args([
                    "-c",
                    &format!("mcp_servers.onzy.url={}", json!(url.as_str())),
                    "-c",
                    "mcp_servers.onzy.default_tools_approval_mode=\"prompt\"",
                    "-c",
                    "mcp_oauth_credentials_store=\"keyring\"",
                ]);
            }
            for feature in [
                "plugins",
                "apps",
                "hooks",
                "browser_use",
                "computer_use",
                "image_generation",
            ] {
                cmd.args(["-c", &format!("features.{feature}=false")]);
            }
            if folder.is_none() {
                cmd.args([
                    "-c",
                    "features.shell_tool=false",
                    "-c",
                    "features.unified_exec=false",
                    "-c",
                    "features.view_image=false",
                ]);
            }
            for p in images {
                cmd.arg("--image").arg(p);
            }
            cmd.arg("-");
        }
        "claude" => {
            cmd.args([
                "-p",
                "--effort",
                effort.reasoning(),
                "--model",
                claude_model(name).id,
                "--output-format",
                "stream-json",
                "--verbose",
                "--include-partial-messages",
                "--setting-sources",
                "",
                "--strict-mcp-config",
                "--no-session-persistence",
                "--disable-slash-commands",
                "--tools",
                if folder.is_some() {
                    "Read,Glob,Grep"
                } else {
                    ""
                },
            ]);
        }
        "gemini" => {
            cmd.args(["--model",name,"--input-format","stream-json","--output-format","stream-json","--sandbox","--disable-slash-commands","--settings",r#"{"agentMode":"","toolPermission":"request-review","useG1Credits":false,"permissions":{"deny":["read_file(*)","write_file(*)","read_url(*)","execute_url(*)","command(*)","mcp(*)"]}}"#]);
            input = format!("{}\n", json!({"event":"user","message":{"content":prompt}}));
        }
        "copilot" => {
            cmd.args([
                "--model",
                name,
                "--output-format",
                "json",
                "--stream",
                "on",
                "--no-ask-user",
                "--available-tools=",
                "--deny-tool=shell",
                "--deny-tool=write",
                "--deny-tool=url",
                "--disable-builtin-mcps",
                "--no-custom-instructions",
                "--no-auto-update",
            ]);
        }
        _ => return Err("Neznámá služba".into()),
    }
    let raw = run_counted(
        &mut cmd,
        folder.unwrap_or(temp.path()),
        &input,
        stop,
        Some((service, name, prompt, preview)),
    )?;
    let mut reply = parse(service, &raw)?;
    if service == "copilot"
        && reply.usage["input"] == 0
        && reply.usage["output"] == 0
        && let Some(result) = raw
            .lines()
            .rev()
            .filter_map(|line| serde_json::from_str::<V>(line).ok())
            .find(|v| v["type"] == "result")
        && let Ok(db) = store::Store::open()
        && let Some(usage) = copilot_usage(&db.0.join("copilot"), s(&result["sessionId"]))
    {
        reply.usage = usage;
    }
    Ok(reply)
}
// Own the exclusive slot across consecutive tool calls and local handoffs.
// Other requests (including diagnostics) finish with keep_alive=0.
pub(crate) struct LocalSession {
    _guard: LocalGuard,
    name: String,
    dir: tempfile::TempDir,
    warm: std::cell::Cell<bool>,
}

impl LocalSession {
    pub(crate) fn open(name: &str, stop: &AtomicBool) -> Result<Self> {
        let guard = reserve_local(&local_lock_path()?, stop)?;
        if !local_models().iter().any(|m| m == name) {
            return Err("Model není stažený.".into());
        }
        Ok(Self {
            _guard: guard,
            name: name.into(),
            dir: tempfile::tempdir()?,
            warm: std::cell::Cell::new(false),
        })
    }

    pub(crate) fn generate(
        &self,
        model: &V,
        effort: Effort,
        prompt: &str,
        stop: &AtomicBool,
        preview: Option<&AnswerPreview>,
        keep: bool,
    ) -> Result<Reply> {
        let name = s(&model["model"]);
        if model["provider"] != "local" || name != self.name {
            return Err("Neznámá služba".into());
        }
        wait_for_slot(stop, false, self.warm.get().then_some(name))?;
        let mut cmd = crate::system::curl_command();
        cmd.args([
            "-q",
            "--noproxy",
            "*",
            "-fsS",
            "--no-buffer",
            "--json",
            "@-",
            "http://127.0.0.1:11434/api/generate",
        ]);
        let mut request =
            json!({"model":name,"prompt":prompt,"stream":true,"keep_alive":if keep {3} else {0}});
        if model["rawCommand"] == true && model["projectCode"] == true {
            request["options"] = json!({"temperature":0,"num_predict":1024});
        } else if model["jsonOutput"] == true {
            request["format"] = if model["jsonSchema"].is_object() {
                model["jsonSchema"].clone()
            } else {
                json!("json")
            };
            request["options"] = json!({"temperature":0});
            if model["projectTool"] == true {
                request["options"]["num_predict"] = json!(if model["projectCode"] == true
                    && (model["jsonSchema"]["properties"]["edits"]["items"]["properties"]["line"]
                        .is_object()
                        || model["jsonSchema"]["properties"]["implementation"].is_object()
                        || (model["jsonSchema"]["properties"]["match_arm"].is_object()
                            && !model["jsonSchema"]["properties"]["test_function"].is_object())
                        || model["jsonSchema"]["properties"]["formula"].is_object())
                {
                    // A correction of existing numbered lines, not a complete file.
                    1024
                } else if model["projectCode"] == true
                    && (model["jsonSchema"]["properties"]["main_body"].is_object()
                        || model["jsonSchema"]["properties"]["unit_test"].is_object()
                        || model["jsonSchema"]["properties"]["test_function"].is_object())
                {
                    // A single function body or one insertion and a test.
                    2048
                } else if model["projectCode"] == true {
                    4096
                } else {
                    // Selecting ready/search/read only needs a small JSON object.
                    512
                });
            }
        }
        if model["briefWorker"] == true && name.starts_with("gemma4:") {
            request["think"] = json!(false);
            // Bound short binary responses even if structured generation stalls.
            if model["jsonSchema"]["properties"]["label"]["enum"].is_array() {
                request["options"]["num_predict"] = json!(192);
            }
        }
        if model["orderedValues"] == true {
            request["options"]["temperature"] = json!(0);
        }
        if name.starts_with("gpt-oss:") && low_reasoning(model, effort, prompt.len()) {
            request["think"] = json!("low");
        }

        self.warm.set(keep || self.warm.get());
        let reply = parse_stream(
            "local",
            &run_counted(
                &mut cmd,
                self.dir.path(),
                &request.to_string(),
                stop,
                Some(("local", name, prompt, preview)),
            )?,
            model["projectTool"] == true,
        )?;
        self.warm.set(keep);
        Ok(reply)
    }
    pub(crate) fn switch_to(&mut self, name: &str, stop: &AtomicBool) -> Result<()> {
        if stop.load(Ordering::Relaxed) {
            return Err("Zastaveno".into());
        }
        if self.name != name {
            if !local_models().iter().any(|m| m == name) {
                return Err("Model není stažený.".into());
            }
            self.unload();
            // generate() waits for an empty slot before starting the next model.
            self.name = name.to_owned();
        }
        Ok(())
    }

    fn unload(&self) {
        // A cancelled or failed tool loop may never reach the final request.
        // Leave any other resident model alone. The short TTL also bounds
        // residency if Ollama is unreachable or our process exits.
        if self.warm.replace(false)
            && resident_models(false, None).is_ok_and(|names| names == [self.name.as_str()])
        {
            let _ = crate::system::curl_command()
                .args(["-q", "--noproxy", "*", "-fsS", "--max-time", "2", "--json"])
                .arg(json!({"model":self.name,"keep_alive":0}).to_string())
                .arg("http://127.0.0.1:11434/api/generate")
                .output();
        }
    }
}

fn low_reasoning(model: &V, effort: Effort, prompt_bytes: usize) -> bool {
    model["planning"] == true
        || (effort != Effort::High
            && (model["briefProjectReview"] == true
                || model["rawCommand"] == true
                || model["jsonOutput"] == true
                    && (prompt_bytes < 4096 || model["projectCode"] == true)))
}

#[test]
fn short_project_review_does_not_reduce_other_reasoning_modes() {
    let review = json!({"briefProjectReview":true});
    assert!(low_reasoning(&review, Effort::Custom, 2800));
    assert!(!low_reasoning(&review, Effort::High, 2800));
    assert!(!low_reasoning(
        &json!({"briefWorker":true}),
        Effort::Medium,
        500
    ));
    assert!(!low_reasoning(
        &json!({"jsonOutput":true}),
        Effort::Medium,
        4200
    ));
    assert!(low_reasoning(
        &json!({"jsonOutput":true,"projectCode":true}),
        Effort::Medium,
        4200
    ));
}

impl Drop for LocalSession {
    fn drop(&mut self) {
        self.unload();
    }
}

pub fn local_models() -> Vec<String> {
    local_models_at(11434)
}
pub(crate) fn local_models_at(port: u16) -> Vec<String> {
    let Ok(out) = crate::system::curl_command()
        .args([
            "-q",
            "--noproxy",
            "*",
            "-fsS",
            "--max-time",
            "2",
            &format!("http://127.0.0.1:{port}/api/tags"),
        ])
        .output()
    else {
        return vec![];
    };
    let data = serde_json::from_slice::<V>(&out.stdout).unwrap_or_default();
    list(&data["models"])
        .iter()
        .filter(|v| {
            s(&v["remote_host"]).is_empty()
                && s(&v["remote_model"]).is_empty()
                && !s(&v["name"]).ends_with("cloud")
                && v["capabilities"]
                    .as_array()
                    .is_none_or(|a| a.iter().any(|c| c == "completion"))
        })
        .filter_map(|v| v["name"].as_str().map(String::from))
        .collect()
}
pub fn graph(folder: &Path, home: &Path, stop: &AtomicBool) -> Result<String> {
    fs::create_dir_all(home)?;
    let mut cmd = Command::new(find("graphify").ok_or(crate::lang::tr("Chybí graphify"))?);
    cmd.arg("update").arg(folder).arg("--force");
    cmd.env("GRAPHIFY_OUT", home);
    run(&mut cmd, home, "", stop)?;
    Ok(fs::read_to_string(home.join("GRAPH_REPORT.md"))?
        .chars()
        .take(12000)
        .collect())
}

pub(crate) fn local_lock_path() -> Result<PathBuf> {
    let dir = store::data_dir()?;
    fs::create_dir_all(&dir)?;
    Ok(dir.join("local.lock"))
}

pub(crate) struct LocalGuard {
    _file: fs::File,
}
#[cfg(unix)]
impl Drop for LocalGuard {
    fn drop(&mut self) {
        // A concurrently spawned child can briefly retain a duplicate before exec.
        let _ = self._file.unlock();
    }
}

fn try_reserve_local(path: &Path) -> std::io::Result<Option<LocalGuard>> {
    let mut options = fs::OpenOptions::new();
    options.create(true).truncate(false).read(true).write(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Foundation::{ERROR_LOCK_VIOLATION, ERROR_SHARING_VIOLATION};
        // Opening and locking are atomic. Closing the handle releases the reservation
        // even on process exit. Never remove the file while other clients are waiting.
        match options.share_mode(0).open(path) {
            Ok(file) => Ok(Some(LocalGuard { _file: file })),
            Err(e)
                if matches!(
                    e.raw_os_error().map(|n| n as u32),
                    Some(ERROR_SHARING_VIOLATION | ERROR_LOCK_VIOLATION)
                ) =>
            {
                Ok(None)
            }
            Err(e) => Err(e),
        }
    }
    #[cfg(not(windows))]
    {
        let file = options.open(path)?;
        match file.try_lock() {
            Ok(()) => Ok(Some(LocalGuard { _file: file })),
            Err(fs::TryLockError::WouldBlock) => Ok(None),
            Err(fs::TryLockError::Error(e)) => Err(e),
        }
    }
}

pub(crate) fn reserve_local(path: &Path, stop: &AtomicBool) -> Result<LocalGuard> {
    while !stop.load(Ordering::Relaxed) {
        match try_reserve_local(path) {
            Ok(Some(guard)) => return Ok(guard),
            Ok(None) => std::thread::sleep(Duration::from_millis(40)),
            Err(e) => return Err(format!("Nelze zamknout soubor {}. {e}", path.display()).into()),
        }
    }
    Err("Zrušeno".into())
}

// A different client may own a resident model. Never evict it.
pub(crate) fn wait_for_ollama(stop: &AtomicBool, media: bool) -> Result<()> {
    wait_for_slot(stop, media, None)
}

fn resident_models(media: bool, stop: Option<&AtomicBool>) -> Result<Vec<String>> {
    read_residents(media, stop, || {
        let result = crate::system::curl_command()
            .args([
                "-q",
                "--noproxy",
                "*",
                "-fsS",
                "--max-time",
                "3",
                "http://127.0.0.1:11434/api/ps",
            ])
            .output()?;
        Ok((result.status.code(), result.stdout))
    })
}

// Ollama can briefly stop answering /api/ps while unloading. Retry only
// the read-only status check, never generation or the cleanup in Drop.
fn read_residents(
    media: bool,
    stop: Option<&AtomicBool>,
    mut query: impl FnMut() -> Result<(Option<i32>, Vec<u8>)>,
) -> Result<Vec<String>> {
    let mut result = query()?;
    if result.0 == Some(28)
        && let Some(stop) = stop
    {
        if stop.load(Ordering::Relaxed) {
            return Err("Zrušeno".into());
        }
        result = query()?;
    }
    let (code, body) = result;
    if media && code == Some(7) {
        return Ok(Vec::new());
    }
    if code != Some(0) {
        return Err(crate::lang::tr("Nelze ověřit stav Ollamy").into());
    }
    let data: V = serde_json::from_slice(&body)?;
    let invalid = crate::lang::tr("Chybná odpověď Ollamy");
    data["models"]
        .as_array()
        .ok_or(invalid)?
        .iter()
        .map(|m| {
            m["name"]
                .as_str()
                .map(String::from)
                .ok_or_else(|| invalid.into())
        })
        .collect()
}

fn slot_available(names: &[String], own: Option<&str>) -> bool {
    names.is_empty() || matches!(names, [name] if Some(name.as_str()) == own)
}

#[test]
fn retry_a_busy_local_status_check_without_assuming_the_slot_is_free() -> Result<()> {
    let stop = AtomicBool::new(false);
    let mut replies = [
        (Some(28), Vec::new()),
        (Some(0), br#"{"models":[{"name":"busy"}]}"#.to_vec()),
    ]
    .into_iter();
    let names = read_residents(false, Some(&stop), || Ok(replies.next().unwrap()))?;
    assert!(!slot_available(&names, Some("mine")));
    assert!(slot_available(&names, Some("busy")));
    for (code, cancel, cleanup, expected) in [
        (28, false, false, 2),
        (28, true, false, 1),
        (28, false, true, 1),
        (22, false, false, 1),
        (0, false, false, 1),
    ] {
        let mut calls = 0;
        stop.store(cancel, Ordering::Relaxed);
        assert!(
            read_residents(false, (!cleanup).then_some(&stop), || {
                calls += 1;
                Ok((Some(code), Vec::new()))
            })
            .is_err()
        );
        assert_eq!(calls, expected);
    }
    Ok(())
}

#[test]
fn task_probes_are_shared_only_for_healthy_profiles_in_the_same_job() -> Result<()> {
    let calls = TaskCalls::default();
    let healthy = || {
        Ok(accounts::Status {
            signed: true,
            ..Default::default()
        })
    };
    calls.status("claude", 0, healthy)?;
    calls.status("claude", 0, || panic!("duplicate CLI call"))?;
    calls.status("claude", 1, healthy)?;
    calls.status("chatgpt", 0, healthy)?;
    calls.invalidate("claude", 0);
    assert!(calls.status("claude", 0, || Err("offline".into())).is_err());
    calls.status("claude", 1, || panic!("wrong account invalidated"))?;
    calls.status("chatgpt", 0, || panic!("wrong service invalidated"))?;
    calls.status("claude", 0, || {
        let mut st = healthy()?;
        st.limits.push(("5 h".into(), 98., i64::MAX, String::new()));
        Ok(st)
    })?;
    assert!(
        calls
            .status("claude", 0, || Err("rechecked".into()))
            .is_err()
    );
    assert!(
        TaskCalls::default()
            .status("chatgpt", 0, || Err("new task".into()))
            .is_err()
    );
    Ok(())
}

#[test]
fn local_session_reuses_only_its_own_slot() {
    let active = ["a".to_owned()];
    assert!(slot_available(&[], None));
    assert!(slot_available(&active, Some("a")));
    assert!(!slot_available(&active, None));
    assert!(!slot_available(&active, Some("b")));
    assert!(!slot_available(&["a".into(), "b".into()], Some("a")));
}

fn wait_for_slot(stop: &AtomicBool, media: bool, own: Option<&str>) -> Result<()> {
    let start = Instant::now();
    let mut pause = Duration::from_millis(25);
    while start.elapsed() < Duration::from_secs(10) {
        if stop.load(Ordering::Relaxed) {
            return Err("Zrušeno".into());
        }
        if slot_available(&resident_models(media, Some(stop))?, own) {
            return Ok(());
        }
        std::thread::sleep(pause);
        pause = (pause * 2).min(Duration::from_millis(200));
    }
    Err(crate::lang::tr("V Ollamě je stále načtený jiný model.").into())
}

#[test]
fn local_lock_serializes_clients() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("Český profil").join("models.lock");
    fs::create_dir_all(path.parent().unwrap())?;
    let stop = AtomicBool::new(false);
    let lock = reserve_local(&path, &stop)?;
    assert!(try_reserve_local(&path)?.is_none());
    assert!(reserve_local(&path, &AtomicBool::new(true)).is_err());
    drop(lock);
    assert!(path.exists());
    assert!(try_reserve_local(&path)?.is_some());
    let bad = path.join("local.lock");
    let error = reserve_local(&bad, &stop).err().unwrap().to_string();
    assert!(error.contains(&bad.display().to_string()));
    Ok(())
}

#[test]
fn local_code_limit_keeps_usage_and_discards_partial_edits() -> Result<()> {
    let empty = json!({"done":true,"done_reason":"stop","prompt_eval_count":1177,"eval_count":41});
    let measured = parse_stream("local", &empty.to_string(), true)?;
    assert_eq!(measured.usage["empty"], true);
    assert_eq!(measured.usage["output"], 41);
    assert!(parse("local", &empty.to_string()).is_err());
    let event =
        json!({"done":true,"done_reason":"length","prompt_eval_count":52,"eval_count":4096});
    assert!(parse("local", &event.to_string()).is_err());
    for data in [
        event.to_string(),
        format!("{}\n{event}", json!({"response":"partial"})),
    ] {
        let result = parse_stream("local", &data, true)?;
        assert!(result.text.is_empty());
        assert_eq!(
            result.usage,
            json!({"input":52,"cached":0,"output":4096,"truncated":true})
        );
    }
    Ok(())
}

#[test]
fn copilot_usage_is_scoped_and_ignores_non_usage_events() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let session = uuid::Uuid::new_v4().to_string();
    let p = dir.path().join("session-state").join(&session);
    fs::create_dir_all(&p)?;
    let record = json!({"type":"session.usage_record","data":{"usage":{"inputTokens":121,"cacheReadTokens":42,"outputTokens":12}}});
    fs::write(
        p.join("events.jsonl"),
        format!(
            "{record}\n{}\n{record}\n",
            json!({"type":"user.message","data":{"content":"session.usage_record"}})
        ),
    )?;
    assert_eq!(
        copilot_usage(dir.path(), &session),
        Some(json!({"input":242,"cached":84,"output":24}))
    );
    assert_eq!(copilot_usage(dir.path(), "../anything"), None);
    assert_eq!(
        copilot_usage(dir.path(), &uuid::Uuid::new_v4().to_string()),
        None
    );
    Ok(())
}
#[test]
fn claude_pins_families_and_records_only_reported_versions() -> Result<()> {
    for (family, id, label) in [
        ("sonnet", "claude-sonnet-5-6", "Sonnet 5.6"),
        ("opus", "claude-opus-5-6", "Opus 5.6"),
    ] {
        let model = claude_model(family);
        assert_eq!((model.id, model.label), (id, label));
        let event = json!({"type":"result","result":"13","modelUsage":{(id):{}}});
        assert_eq!(
            parse("claude", &event.to_string())?.usage["providerModel"],
            id
        );
    }
    for key in ["haiku", "claude-sonnet-5-5", "other"] {
        assert_eq!(claude_model(key).id, key);
    }
    for models in [V::Null, json!({}), json!({"one":{},"two":{}})] {
        let event = json!({"type":"result","result":"13","modelUsage":models});
        assert!(
            parse("claude", &event.to_string())?
                .usage
                .get("providerModel")
                .is_none()
        );
    }
    Ok(())
}

#[test]
fn streamed_final_usage() -> Result<()> {
    let reply = parse(
        "local",
        r#"{"response":"ah","done":false}
{"response":"oj","done":false}
{"response":"","done":true,"prompt_eval_count":17,"eval_count":2}"#,
    )?;
    assert_eq!(reply.text, "ahoj");
    assert_eq!(reply.usage["input"], 17);
    assert_eq!(reply.usage["output"], 2);
    let reply = parse(
        "claude",
        r#"{"type":"assistant","usage":{"input_tokens":31}}
{"type":"result","result":"ahoj","usage":{"input_tokens":31,"output_tokens":2}}"#,
    )?;
    assert_eq!(reply.usage["input"], 31);
    Ok(())
}

#[cfg(unix)]
#[test]
fn live_estimate_changes_before_process_finishes() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let key = "test-live-progress";
    let stop = AtomicBool::new(false);
    let response = std::thread::scope(|scope| {
        let task = scope.spawn(|| {
            let mut cmd = Command::new("/bin/sh");
            cmd.args([
                "-c",
                r#"echo '{"response":"12345678"}'
while [ ! -f next ]; do sleep 0.02; done
echo '{"response":"abcdefgh"}'
while [ ! -f done ]; do sleep 0.02; done
echo '{"response":"","done":true,"prompt_eval_count":5,"eval_count":9}'"#,
            ]);
            run_counted(
                &mut cmd,
                dir.path(),
                "",
                &stop,
                Some(("local", key, "abcd", None)),
            )
        });
        for (want, file) in [(3, "next"), (5, "done")] {
            let t = Instant::now();
            while live_tokens().get(key) != Some(&want) && t.elapsed() < Duration::from_secs(3) {
                std::thread::sleep(Duration::from_millis(10))
            }
            if live_tokens().get(key) != Some(&want) {
                stop.store(true, Ordering::Relaxed);
                panic!("Missing live update for {want} tokens");
            }
            fs::write(dir.path().join(file), "").unwrap();
        }
        task.join().unwrap()
    })?;
    assert!(!live_tokens().contains_key(key));
    let reply = parse("local", &response)?;
    assert_eq!(reply.text, "12345678abcdefgh");
    assert_eq!(reply.usage["output"], 9);
    Ok(())
}
