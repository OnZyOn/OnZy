//! Opt-in local network UI. Pairing is single-use, held in memory until disconnected.
use eframe::egui::*;
use onzy::{
    store::{thread, web},
    *,
};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};
use tiny_http::{Header, Method, Request, Response, Server};
pub enum Operation {
    State(String),
    Effort(String),
    Send(String, String),
    Stop(String),
}
pub struct Incoming {
    pub operation: Operation,
    pub reply: mpsc::Sender<(u16, V)>,
}
pub struct Phone {
    rx: mpsc::Receiver<Incoming>,
    stop: Arc<AtomicBool>,
    connected: Arc<AtomicBool>,
    url: String,
    qr: qrcode::QrCode,
    start: Instant,
}
impl Drop for Phone {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}
fn header(name: &str, value: &str) -> Header {
    Header::from_bytes(name.as_bytes(), value.as_bytes()).expect("valid HTTP header")
}
fn respond(r: Request, status: u16, result: V, cookie: Option<&str>) {
    let mut reply = Response::from_string(result.to_string())
        .with_status_code(status)
        .with_header(header("Content-Type", "application/json; charset=utf-8"))
        .with_header(header("Cache-Control", "no-store"));
    if let Some(key) = cookie {
        reply.add_header(header(
            "Set-Cookie",
            &format!("onzy={key}; HttpOnly; SameSite=Strict; Path=/"),
        ));
    }
    let _ = r.respond(reply);
}
fn value<'a>(r: &'a Request, name: &'static str) -> &'a str {
    r.headers()
        .iter()
        .find(|h| h.field.equiv(name))
        .map_or("", |h| h.value.as_str())
}
impl Phone {
    pub fn start(ctx: &Context) -> onzy::Result<Self> {
        #[cfg(windows)]
        let addr = {
            let socket = std::net::UdpSocket::bind("0.0.0.0:0")?;
            // Select the default interface without sending a datagram.
            socket.connect("192.0.2.1:9")?;
            match socket.local_addr()?.ip() {
                std::net::IpAddr::V4(ip) if ip.is_private() => Some(ip),
                _ => None,
            }
        };
        #[cfg(unix)]
        let mut addr = None;
        #[cfg(unix)]
        for iface in ["en0", "en1"] {
            let out = std::process::Command::new("/usr/sbin/ipconfig")
                .args(["getifaddr", iface])
                .output()?;
            if let Ok(ip) = String::from_utf8_lossy(&out.stdout)
                .trim()
                .parse::<std::net::Ipv4Addr>()
                && ip.is_private()
            {
                addr = Some(ip);
                break;
            }
        }
        let host = format!(
            "{}:47304",
            addr.ok_or("Připojte počítač k soukromé Wi-Fi.")?
        );
        let server = Server::http(&host)?;
        let code = id();
        let key = id();
        let start = Instant::now();
        let url = format!("http://{host}/#{code}");
        let qr =
            qrcode::QrCode::new(url.as_bytes()).map_err(|_| "QR kód se nepodařilo vytvořit")?;
        let (tx, rx) = mpsc::channel();
        let app = Self {
            rx,
            stop: Arc::default(),
            connected: Arc::default(),
            url,
            qr,
            start,
        };
        let stop = app.stop.clone();
        let connected = app.connected.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                let Ok(Some(mut r)) = server.recv_timeout(Duration::from_millis(250)) else {
                    continue;
                };
                if value(&r, "Host") != host {
                    respond(r, 403, V::Null, None);
                    continue;
                }
                if r.method() == &Method::Get && r.url() == "/" {
                    let _ = r.respond(
                        Response::from_string(include_str!("../Resources/phone.html"))
                            .with_header(header("Content-Type", "text/html; charset=utf-8"))
                            .with_header(header("Referrer-Policy", "no-referrer"))
                            .with_header(header("X-Frame-Options", "DENY")),
                    );
                    continue;
                }
                if r.method() == &Method::Get && r.url() == "/logo.png" {
                    let _ = r.respond(
                        Response::from_data(include_bytes!("../Resources/OnZy-logo.png").to_vec())
                            .with_header(header("Content-Type", "image/png")),
                    );
                    continue;
                }
                if value(&r, "X-OnZy") != "1"
                    || (!value(&r, "Origin").is_empty()
                        && value(&r, "Origin") != format!("http://{host}"))
                {
                    respond(r, 403, V::Null, None);
                    continue;
                }
                let post = r.method() == &Method::Post;
                let data = if post {
                    if r.body_length().is_none_or(|n| n > 64000) {
                        respond(r, 413, V::Null, None);
                        continue;
                    }
                    serde_json::from_reader(r.as_reader()).unwrap_or(V::Null)
                } else {
                    V::Null
                };
                if post && r.url() == "/pair" {
                    if !connected.load(Ordering::Relaxed)
                        && start.elapsed().as_secs() < 300
                        && data["code"] == code
                    {
                        connected.store(true, Ordering::Relaxed);
                        ctx.request_repaint();
                        respond(r, 200, json!({"ok":true}), Some(&key));
                    } else {
                        respond(
                            r,
                            403,
                            json!({"error":"Obnovte párování na počítači."}),
                            None,
                        )
                    }
                    continue;
                }
                if !connected.load(Ordering::Relaxed)
                    || !value(&r, "Cookie")
                        .split(';')
                        .any(|p| p.trim().strip_prefix("onzy=") == Some(&key))
                {
                    respond(r, 401, V::Null, None);
                    continue;
                }
                let op = match (r.method(), r.url().split('?').next().unwrap_or("")) {
                    (&Method::Get, "/state") => Operation::State(
                        r.url()
                            .split_once("?thread=")
                            .map_or("", |p| p.1)
                            .to_owned(),
                    ),
                    (&Method::Post, "/effort") => Operation::Effort(s(&data["effort"]).to_owned()),
                    (&Method::Post, "/send") => {
                        Operation::Send(s(&data["thread"]).into(), s(&data["text"]).trim().into())
                    }
                    (&Method::Post, "/stop") => Operation::Stop(s(&data["run"]).into()),
                    _ => {
                        respond(r, 404, V::Null, None);
                        continue;
                    }
                };
                let (reply, answer) = mpsc::channel();
                if tx
                    .send(Incoming {
                        operation: op,
                        reply,
                    })
                    .is_err()
                {
                    break;
                }
                ctx.request_repaint();
                let (status, body) = answer
                    .recv_timeout(Duration::from_secs(8))
                    .unwrap_or((503, V::Null));
                respond(r, status, body, None);
            }
        });
        Ok(app)
    }
    pub fn next(&self) -> Option<Incoming> {
        self.rx.try_recv().ok()
    }
    pub fn draw(&self, ui: &mut Ui) {
        if self.connected.load(Ordering::Relaxed) {
            ui.label("Telefon je připojený.");
            return;
        }
        if self.start.elapsed().as_secs() >= 300 {
            ui.label("Kód vypršel. Vypněte a zapněte spojení.");
            return;
        }
        let width = self.qr.width();
        let size = (width + 8) as f32 * 4.;
        let (rect, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
        ui.painter().rect_filled(rect, 0., Color32::WHITE);
        for y in 0..width {
            for x in 0..width {
                if self.qr[(x, y)] == qrcode::Color::Dark {
                    ui.painter().rect_filled(
                        Rect::from_min_size(
                            rect.min + vec2((x + 4) as f32 * 4., (y + 4) as f32 * 4.),
                            vec2(4., 4.),
                        ),
                        0.,
                        Color32::BLACK,
                    );
                }
            }
        }
        if ui.button("Kopírovat párovací odkaz").clicked() {
            ui.ctx().copy_text(self.url.clone())
        }
    }
}
pub fn state(runs: &[V], selected: &str, active: Option<&V>, settings: &V, busy: bool) -> V {
    let mut seen = std::collections::HashSet::new();
    let mut threads = vec![];
    let mut history = vec![];
    for r in active
        .into_iter()
        .chain(runs.iter().rev())
        .filter(|r| !web(r) && !list(&settings["archived"]).iter().any(|a| a == thread(r)))
    {
        let id = thread(r);
        if threads.len() < 40 && seen.insert(id) {
            threads.push(json!({"id":id,"title":s(&r["task"]).chars().take(100).collect::<String>(),"running":r["state"]=="running"}))
        }
        if id == selected && history.len() < 20 {
            let steps = list(&r["steps"])
                .iter()
                .map(|x| json!({"state":x["state"],"model":x["model"]["model"],"title":x["title"]}))
                .collect::<Vec<_>>();
            history.push(json!({"id":r["id"],"task":r["task"],"result":s(&r["result"]).chars().take(60000).collect::<String>(),"error":r["error"],"steps":steps,"state":r["state"]}));
        }
    }
    let mut state = json!({"threads":threads,"model":settings["effort"]});
    if settings["effort"] == "Free" {
        state["paid"] = json!(
            onzy::engine::pool(settings, "quick", false, false, &[])
                .iter()
                .any(|m| matches!(s(&m["provider"]), "chatgpt" | "claude" | "copilot"))
        );
    }
    if busy {
        state["obstacle"] = json!("Na počítači běží úkol.")
    }
    if !history.is_empty() {
        history.reverse();
        state["title"] = history[0]["task"].clone();
        state["runs"] = json!(history);
    }
    state
}

#[test]
fn phone_omits_web_and_archived_projects() {
    let runs = vec![
        json!({"id":"web","skill":"playwright","task":"web-only"}),
        json!({"id":"archive","task":"archived-only"}),
        json!({"id":"visible","task":"visible-only"}),
    ];
    for t in ["web", "archive", "visible"] {
        let v = state(&runs, t, None, &json!({"archived":["archive"]}), false);
        assert_eq!(list(&v["threads"]).len(), 1);
        assert_eq!(v["threads"][0]["id"], "visible");
        assert_eq!(v["runs"].is_array(), t == "visible");
    }
}

pub fn set_effort(db: &onzy::store::Store, settings: &mut V, level: &str) -> (u16, V) {
    if !matches!(level, "Free" | "Medium" | "High" | "Custom") {
        return (400, json!({"error":"Neplatný režim Effort."}));
    }
    let mut next = settings.clone();
    next["effort"] = json!(level);
    if db.save("settings.json", &next).is_err() {
        return (500, json!({"error":"Režim se nepodařilo uložit."}));
    }
    *settings = next;
    (200, json!({"model":level}))
}
#[test]
fn phone_effort_changes_preserve_choices() -> onzy::Result<()> {
    let dir = tempfile::tempdir()?;
    let db = onzy::store::Store::init(dir.path().into(), None)?;
    let mut cfg = json!({"effort":"Medium","effortModels":{"Free":{"claude":{"opus":true}}}});
    for level in ["Custom", "High", "Medium", "Free"] {
        assert_eq!(set_effort(&db, &mut cfg, level).0, 200);
        assert_eq!(db.load("settings.json", json!({}))?["effort"], level);
    }
    assert_eq!(set_effort(&db, &mut cfg, "other").0, 400);
    assert_eq!(cfg["effort"], "Free");
    assert_eq!(state(&[], "", None, &cfg, false)["paid"], true);
    Ok(())
}
