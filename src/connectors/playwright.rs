//! Playwright from anthropics/claude-plugins-official/external_plugins/playwright.
//! The catalog entry is a stdio MCP server. Never read a launch command from a project.
use super::*;
use std::sync::{Arc, Mutex, OnceLock};

#[derive(Clone)]
pub struct Plugin(Arc<Launch>);

struct Launch {
    cancel: Arc<AtomicBool>,
    ready: OnceLock<std::result::Result<Mutex<Option<Browser>>, String>>,
}
impl Drop for Launch {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

impl Plugin {
    /// Warm up on selection, without opening a website or using a model.
    pub fn start() -> Self {
        let cancel = Arc::new(AtomicBool::new(false));
        let launch = Arc::new(Launch {
            cancel: cancel.clone(),
            ready: OnceLock::new(),
        });
        let weak = Arc::downgrade(&launch);
        std::thread::spawn(move || {
            let result = Browser::open(&cancel)
                .map(|browser| Mutex::new(Some(browser)))
                .map_err(|e| e.to_string());
            if let Some(launch) = weak.upgrade() {
                let _ = launch.ready.set(result);
            }
        });
        Self(launch)
    }

    pub fn status(&self) -> Option<std::result::Result<(), &str>> {
        self.0
            .ready
            .get()
            .map(|r| r.as_ref().map(|_| ()).map_err(String::as_str))
    }

    pub(crate) fn wait(&self, stop: &AtomicBool) -> Result<()> {
        let end = Instant::now() + Duration::from_secs(100);
        loop {
            if stop.load(Ordering::Relaxed) {
                return Err("Zastaveno".into());
            }
            if let Some(result) = self.status() {
                return result.map_err(|msg| msg.to_owned().into());
            }
            if Instant::now() >= end {
                return Err(crate::lang::tr("Služba neodpověděla včas.").into());
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    pub(crate) fn take(&self, stop: &AtomicBool) -> Result<Browser> {
        self.wait(stop)?;
        self.0
            .ready
            .get()
            .and_then(|r| r.as_ref().ok())
            .and_then(|m| m.lock().ok()?.take())
            .ok_or_else(|| crate::lang::tr("Relace Playwrightu již skončila.").into())
    }
}

pub(crate) struct Browser {
    session: Session,
    target: &'static str,
}

fn server() -> Result<Command> {
    let missing = crate::lang::tr("Playwright vyžaduje Node.js s nástrojem npx.");
    #[cfg(unix)]
    let mut cmd = Command::new(provider::find("npx").ok_or(missing)?);
    #[cfg(windows)]
    let mut cmd = {
        let node = provider::find("node").ok_or(missing)?;
        let npx = node
            .parent()
            .ok_or(missing)?
            .join("node_modules/npm/bin/npx-cli.js");
        if !npx.is_file() {
            return Err(missing.into());
        }
        let mut cmd = Command::new(node);
        cmd.arg(npx);
        cmd
    };
    cmd.env_clear().env("PATH", provider::paths());
    #[cfg(unix)]
    for name in ["HOME", "TMPDIR", "LANG"] {
        if let Some(value) = std::env::var_os(name) {
            cmd.env(name, value);
        }
    }
    if std::env::var_os("ONZY_OFFLINE").is_some() {
        cmd.env("npm_config_offline", "true");
    }
    cmd.args([
        "--yes",
        "--ignore-scripts",
        "--prefer-offline",
        "@playwright/mcp@latest",
        "--isolated",
        "--browser",
        if cfg!(windows) { "msedge" } else { "chrome" },
        "--headless",
        "--image-responses",
        "omit",
        "--snapshot-mode",
        "none",
    ]);
    Ok(cmd)
}

impl Browser {
    fn open(stop: &AtomicBool) -> Result<Self> {
        let mut browser = Self {
            session: Session::spawn(server()?)?,
            target: "target",
        };
        browser.request(
            "initialize",
            json!({
                "protocolVersion":"2025-06-18","capabilities":{},
                "clientInfo":{"name":"onzy","version":env!("CARGO_PKG_VERSION")}
            }),
            stop,
        )?;
        browser
            .session
            .send(json!({"jsonrpc":"2.0","method":"notifications/initialized"}))?;
        let tools = browser.request("tools/list", json!({}), stop)?;
        let tools = list(&tools["tools"]);
        for name in [
            "browser_navigate",
            "browser_snapshot",
            "browser_evaluate",
            "browser_click",
        ] {
            let tool = tools
                .iter()
                .find(|t| t["name"] == name)
                .ok_or(crate::lang::tr("Nekompatibilní verze Playwrightu."))?;
            if name == "browser_click" && tool["inputSchema"]["properties"]["ref"].is_object() {
                browser.target = "ref";
            }
        }
        Ok(browser)
    }
    fn request(&mut self, method: &str, params: V, stop: &AtomicBool) -> Result<V> {
        if stop.load(Ordering::Relaxed) {
            return Err("Zastaveno".into());
        }
        let key = id();
        self.session
            .send(json!({"jsonrpc":"2.0","id":key,"method":method,"params":params}))?;
        let end =
            Instant::now() + Duration::from_secs(if method == "initialize" { 75 } else { 40 });
        loop {
            let mut reply = self.session.read(stop, end)?;
            if reply["id"] == key && reply.get("method").is_none() {
                if reply["error"].is_object()
                    || reply["result"].is_null()
                    || reply["result"]["isError"] == true
                {
                    return Err(crate::lang::tr(
                        "Playwright nemohl provést tento krok. Zkontrolujte prohlížeč a stránku.",
                    )
                    .into());
                }
                return Ok(reply["result"].take());
            }
        }
    }

    pub(crate) fn dir(&self) -> &std::path::Path {
        self.session._dir.path()
    }

    // Only the operations accepted by interactive::action can reach this adapter.
    // The URL check is fixed here, never a model-provided JavaScript expression.
    pub(crate) fn command(&mut self, args: &[&str], stop: &AtomicBool) -> Result<String> {
        let target = self.target;
        let (tool, arguments) = match args {
            ["open", ..] => return Ok(String::new()),
            ["goto", url] => ("browser_navigate", json!({"url":url})),
            ["--raw", "eval", "() => location.href"] => (
                "browser_evaluate",
                json!({"function":"() => location.href"}),
            ),
            ["--raw", "snapshot"] => ("browser_snapshot", json!({"filename":"page.yml"})),
            ["click", r] => ("browser_click", json!({(target):r})),
            ["fill", r, "--", value] => ("browser_type", json!({(target):r,"text":value})),
            ["select", r, "--", value] => (
                "browser_select_option",
                json!({(target):r,"values":[value]}),
            ),
            ["press", key] => ("browser_press_key", json!({"key":key})),
            ["go-back"] => ("browser_navigate_back", json!({})),
            ["resize", w, h] => (
                "browser_resize",
                json!({"width":w.parse::<u32>()?,"height":h.parse::<u32>()?}),
            ),
            ["screenshot", "--type=jpeg", "--filename=onzy.jpg"] => (
                "browser_take_screenshot",
                json!({"filename":"onzy.jpg","type":"jpeg","scale":"css"}),
            ),
            ["close"] => ("browser_close", json!({})),
            _ => return Err("Neznámá webová operace".into()),
        };
        let result = self.request(
            "tools/call",
            json!({"name":tool,"arguments":arguments}),
            stop,
        )?;
        match tool {
            "browser_snapshot" => Ok(std::fs::read_to_string(self.dir().join("page.yml"))?),
            "browser_evaluate" => list(&result["content"])
                .iter()
                .flat_map(|v| s(&v["text"]).lines())
                .find_map(|line| serde_json::from_str::<String>(line).ok())
                .ok_or_else(|| crate::lang::tr("Web není schválený pro tuto úlohu.").into()),
            _ => Ok(String::new()),
        }
    }
}
