use super::*;
use network::Endpoint;
use sha2::{Digest, Sha256};
use std::net::IpAddr;
use std::sync::Mutex;
use std::sync::atomic::AtomicUsize;

const LINK: &str = "phone-link.json";
const PORT: u16 = 47304;
const TTL: i64 = 30 * 24 * 3600;
const PAIR_SECONDS: u64 = 300;
fn timestamp() -> i64 {
    chrono::Utc::now().timestamp()
}
fn digest(key: &str) -> String {
    format!("{:x}", Sha256::digest(key.as_bytes()))
}

struct Session {
    endpoint: Endpoint,
    hash: String,
    until: i64,
    peer: String,
}
impl Session {
    fn load(db: &Store) -> Option<Self> {
        let v = db.load(LINK, json!({})).ok()?;
        let ip = s(&v["ip"]).parse::<std::net::Ipv4Addr>().ok()?;
        let prefix = u32::try_from(v["prefix"].as_u64()?).ok()?;
        let network = s(&v["network"]).to_string();
        let hash = s(&v["hash"]).to_owned();
        let until = v["until"].as_i64()?;
        let peer = s(&v["peer"]).to_owned();
        if !ip.is_private()
            || !(1..=32).contains(&prefix)
            || network.len() != 16
            || hash.len() != 64
            || !hash.bytes().all(|c| c.is_ascii_hexdigit())
            || until <= timestamp()
            || until > timestamp() + TTL
        {
            return None;
        }
        let endpoint = Endpoint {
            network,
            ip,
            prefix,
        };
        if !endpoint.allows(peer.parse().ok()?) {
            return None;
        }
        Some(Self {
            endpoint,
            hash,
            until,
            peer,
        })
    }
    fn persist(&self, db: &Store) -> onzy::Result<()> {
        db.save(
            LINK,
            &json!({"ip":self.endpoint.ip.to_string(),"prefix":self.endpoint.prefix,
            "network":self.endpoint.network,"hash":self.hash,"until":self.until,"peer":self.peer}),
        )
    }
}

#[derive(Default)]
struct Status {
    address: String,
    message: &'static str,
    qr: Option<qrcode::QrCode>,
    code: String,
    started: Option<Instant>,
    session: Option<Session>,
    last_seen: Option<Instant>,
    no_wake: bool,
    stopped: bool,
    generation: u64,
    probe: Option<bool>,
    testing: bool,
}

struct Link {
    ctx: Context,
    db: Store,
    zt: bool,
    remember: bool,
    shared: Mutex<Status>,
    tx: mpsc::SyncSender<Incoming>,
    stop: AtomicBool,
    requests: AtomicUsize,
}
impl Link {
    fn status(&self) -> std::sync::MutexGuard<'_, Status> {
        self.shared.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn update(&self, text: &'static str, stopped: bool) {
        let mut st = self.status();
        if st.message == text && st.stopped == stopped {
            return;
        }
        st.message = text;
        st.stopped = stopped;
        st.generation += 1;
        st.qr = None;
        st.address.clear();
        st.code.clear();
        self.ctx.request_repaint();
    }
    fn disconnect(&self) -> onzy::Result<()> {
        let mut st = self.status();
        if self.remember && st.session.is_some() {
            match std::fs::remove_file(self.db.0.join(LINK)) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
                _ => {}
            }
        }
        st.session = None;
        st.stopped = true;
        st.code.clear();
        st.qr = None;
        st.message = "Odpojeno";
        self.stop.store(true, Ordering::Release);
        self.ctx.request_repaint();
        Ok(())
    }
    fn run(self: Arc<Self>) {
        // A separate thread owns its own idle-sleep guard, including on Windows.
        let _awake = if self.remember {
            let guard = crate::platform::stay_awake().ok();
            self.status().no_wake = guard.is_none();
            guard
        } else {
            None
        };
        let mut endpoint = self.status().session.as_ref().map(|s| s.endpoint.clone());
        while !self.stop.load(Ordering::Acquire) {
            if self.expired() {
                break;
            }
            let Some(addr) = network::resolve(self.zt, endpoint.as_ref()) else {
                self.update(
                    if self.zt {
                        "Čekám na jednu soukromou síť ZeroTier s vlastní adresou IPv4."
                    } else {
                        "Připojte počítač k soukromé Wi-Fi."
                    },
                    false,
                );
                self.retry();
                continue;
            };
            let Ok(server) = Server::http((addr.ip, PORT)) else {
                self.update("Nelze otevřít port 47304. Spojení zkusím obnovit.", false);
                self.retry();
                continue;
            };
            endpoint = Some(addr.clone());
            self.serve(server, addr);
        }
    }
    fn retry(&self) {
        for _ in 0..40 {
            if self.stop.load(Ordering::Acquire) {
                return;
            }
            std::thread::sleep(Duration::from_millis(250))
        }
    }
    fn expired(&self) -> bool {
        let (expired, timeout) = {
            let st = self.status();
            (
                st.session.as_ref().is_some_and(|s| timestamp() >= s.until),
                st.session.is_none()
                    && st
                        .started
                        .is_some_and(|t| t.elapsed().as_secs() >= PAIR_SECONDS),
            )
        };
        if expired || timeout {
            self.update(
                if expired {
                    "Obnovte párování na počítači."
                } else {
                    "Kód vypršel. Vypněte a zapněte spojení."
                },
                true,
            );
            return true;
        }
        false
    }
    fn serve(self: &Arc<Self>, server: Server, addr: Endpoint) {
        let host = server.server_addr().to_ip().unwrap().to_string();
        let generation = {
            let mut st = self.status();
            if self.stop.load(Ordering::Acquire) {
                return;
            }
            st.address = format!("http://{host}/");
            st.probe = None;
            st.testing = false;
            st.message = "";
            st.generation += 1;
            if st.session.is_none() {
                st.code = id();
                let url = format!("{}#{}", st.address, st.code);
                st.qr = qrcode::QrCode::new(url.as_bytes()).ok();
            }
            st.generation
        };
        self.ctx.request_repaint();
        let mut check = Instant::now();
        while !self.stop.load(Ordering::Acquire) && !self.expired() {
            if !addr.ip.is_loopback() && check.elapsed() >= Duration::from_secs(30) {
                if network::resolve(self.zt, Some(&addr)).is_none() {
                    self.update("Obnovuji připojení…", false);
                    break;
                }
                check = Instant::now();
            }
            let r = match server.recv_timeout(Duration::from_millis(250)) {
                Ok(Some(r)) => r,
                Ok(None) => continue,
                Err(_) => {
                    self.update("Obnovuji připojení…", false);
                    break;
                }
            };
            let Some(IpAddr::V4(peer)) = r.remote_addr().map(|p| p.ip()) else {
                continue;
            };
            if !addr.allows(peer)
                || value(&r, "Host") != host
                || (!value(&r, "Origin").is_empty()
                    && value(&r, "Origin") != format!("http://{host}"))
            {
                respond(r, 403, V::Null, None);
                continue;
            }
            // Limit in-flight requests so one interrupted upload cannot block all reconnects.
            if self.requests.load(Ordering::Acquire) >= 6 {
                respond(r, 503, V::Null, None);
                continue;
            }
            self.requests.fetch_add(1, Ordering::Release);
            let session = self.clone();
            let addr = addr.clone();
            std::thread::spawn(move || {
                session.request(r, addr, generation, peer.to_string());
                session.requests.fetch_sub(1, Ordering::Release);
            });
        }
    }
    fn request(&self, mut r: Request, endpoint: Endpoint, generation: u64, peer: String) {
        if r.method() == &Method::Get && r.url() == "/health" {
            let _ =
                r.respond(Response::empty(204).with_header(header("Cache-Control", "no-store")));
            return;
        }
        if r.method() == &Method::Get && r.url() == "/" {
            let _=r.respond(Response::from_string(phone_page())
                .with_header(header("Content-Type","text/html; charset=utf-8"))
                .with_header(header("Referrer-Policy","no-referrer"))
                .with_header(header("Cache-Control","no-store"))
                .with_header(header("Content-Security-Policy","default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; connect-src 'self'; img-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'"))
                .with_header(header("X-Frame-Options","DENY")));
            return;
        }
        if r.method() == &Method::Get && r.url() == "/logo.png" {
            let _ = r.respond(
                Response::from_data(include_bytes!("../../Resources/OnZy-logo.png").to_vec())
                    .with_header(header("Content-Type", "image/png")),
            );
            return;
        }
        if value(&r, "X-OnZy") != "1" {
            respond(r, 403, V::Null, None);
            return;
        }
        let post = r.method() == &Method::Post;
        let pair = post && r.url() == "/pair";
        let authorized = |st: &Status, r: &Request| {
            st.session.as_ref().is_some_and(|session| {
                session.until > timestamp()
                    && (!self.zt || peer == session.peer)
                    && value(r, "Cookie")
                        .split(';')
                        .filter_map(|p| p.trim().strip_prefix("onzy="))
                        .any(|token| token.len() == 36 && digest(token) == session.hash)
            })
        };
        if !pair && !authorized(&self.status(), &r) {
            respond(r, 401, V::Null, None);
            return;
        }
        let data = if post {
            if r.body_length().is_none_or(|n| n > 64000) {
                respond(r, 413, V::Null, None);
                return;
            }
            let Ok(obj) = serde_json::from_reader::<_, V>(r.as_reader()) else {
                respond(r, 400, V::Null, None);
                return;
            };
            obj
        } else {
            V::Null
        };
        {
            let mut st = self.status();
            if self.stop.load(Ordering::Acquire) || st.stopped {
                drop(st);
                respond(r, 401, V::Null, None);
                return;
            }
            if st.generation != generation {
                drop(st);
                respond(r, 503, V::Null, None);
                return;
            }
            if pair {
                if st.session.is_some()
                    || st.code.is_empty()
                    || data["code"] != st.code
                    || st
                        .started
                        .is_none_or(|t| t.elapsed().as_secs() >= PAIR_SECONDS)
                {
                    drop(st);
                    respond(
                        r,
                        403,
                        json!({"error":tr("Obnovte párování na počítači.")}),
                        None,
                    );
                    return;
                }
                let key = id();
                let session = Session {
                    endpoint,
                    hash: digest(&key),
                    until: timestamp() + TTL,
                    peer: peer.clone(),
                };
                if self.remember && session.persist(&self.db).is_err() {
                    drop(st);
                    respond(
                        r,
                        500,
                        json!({"error":tr("Párování se nepodařilo uložit.")}),
                        None,
                    );
                    return;
                }
                st.session = Some(session);
                st.code.clear();
                st.qr = None;
                st.last_seen = Some(Instant::now());
                drop(st);
                let cookie = if self.remember {
                    format!("{key}; Max-Age={TTL}")
                } else {
                    key
                };
                self.ctx.request_repaint();
                respond(r, 200, json!({"ok":true}), Some(&cookie));
                return;
            }
            if !authorized(&st, &r) {
                drop(st);
                respond(r, 401, V::Null, None);
                return;
            }
            st.last_seen = Some(Instant::now());
        }
        let op = match (r.method(), r.url().split('?').next().unwrap_or("")) {
            (&Method::Get, "/state") => {
                Operation::State(r.url().split_once("?thread=").map_or("", |p| p.1).into())
            }
            (&Method::Get, "/prompts") => Operation::Prompts,
            (&Method::Post, "/effort") => Operation::Effort(s(&data["effort"]).into()),
            (&Method::Post, "/options") => Operation::Options(data),
            (&Method::Post, "/bible") => Operation::Bible(data),
            (&Method::Post, "/send") => Operation::Send(data),
            (&Method::Post, "/stop") => Operation::Stop(s(&data["run"]).into()),
            (&Method::Post, "/logout") => {
                if self.disconnect().is_ok() {
                    respond(r, 200, json!({"ok":true}), Some("; Max-Age=0"))
                } else {
                    respond(r, 500, V::Null, None)
                }
                return;
            }
            _ => {
                respond(r, 404, V::Null, None);
                return;
            }
        };
        let (reply, answer) = mpsc::channel();
        if self
            .tx
            .try_send(Incoming {
                operation: op,
                reply,
                deadline: Instant::now() + Duration::from_secs(7),
                generation,
            })
            .is_err()
        {
            respond(r, 503, V::Null, None);
            return;
        }
        self.ctx.request_repaint();
        let (status, mut body) = answer
            .recv_timeout(Duration::from_secs(8))
            .unwrap_or((503, V::Null));
        if self.stop.load(Ordering::Acquire) {
            respond(r, 401, V::Null, None);
            return;
        }
        // A network change is transient. A 401 would clear the phone's drafts
        // and permanently stop its reconnect loop for a still valid session.
        if self.status().generation != generation {
            respond(r, 503, V::Null, None);
            return;
        }
        if body.is_object() && r.url().starts_with("/state") {
            body["network"] = json!(if self.zt { "ZeroTier" } else { "Wi-Fi" });
            // An unchanged chat can contain many pages. A heartbeat should not
            // resend its entire contents over mobile data.
            if status == 200 {
                let bytes = body.to_string();
                let tag = format!("\"{}\"", digest(&bytes));
                if value(&r, "If-None-Match") == tag {
                    let _ = r.respond(Response::empty(304).with_header(header("ETag", &tag)));
                } else {
                    let _ = r.respond(
                        Response::from_string(bytes)
                            .with_header(header("Content-Type", "application/json; charset=utf-8"))
                            .with_header(header("Cache-Control", "no-store"))
                            .with_header(header("ETag", &tag)),
                    );
                }
                return;
            }
        }
        respond(r, status, body, None);
    }
}

pub struct Phone {
    link: Arc<Link>,
    rx: mpsc::Receiver<Incoming>,
}
impl Drop for Phone {
    fn drop(&mut self) {
        self.link.stop.store(true, Ordering::Release)
    }
}
impl Phone {
    pub fn revoked(&self) -> bool {
        self.link.stop.load(Ordering::Acquire)
    }
    fn create(
        ctx: &Context,
        db: &Store,
        zt: bool,
        remember: bool,
        session: Option<Session>,
    ) -> Self {
        let (tx, rx) = mpsc::sync_channel(6);
        let link = Arc::new(Link {
            ctx: ctx.clone(),
            db: db.clone(),
            zt,
            remember: zt && remember,
            shared: Mutex::new(Status {
                message: "Připravuji…",
                // Also bound the wait for an interface or a busy port.
                started: session.is_none().then(Instant::now),
                session,
                ..Default::default()
            }),
            tx,
            stop: AtomicBool::new(false),
            requests: AtomicUsize::new(0),
        });
        Self { link, rx }
    }
    fn start(
        ctx: &Context,
        db: &Store,
        zt: bool,
        remember: bool,
        session: Option<Session>,
    ) -> Self {
        let phone = Self::create(ctx, db, zt, remember, session);
        let worker = phone.link.clone();
        std::thread::spawn(move || worker.run());
        phone
    }
    pub fn resume(ctx: &Context, db: &Store) -> Option<Self> {
        if std::env::var_os("ONZY_OFFLINE").is_some() || std::env::var_os("ONZY_SMOKE").is_some() {
            return None;
        }
        Some(Self::start(ctx, db, true, true, Some(Session::load(db)?)))
    }
    pub fn next(&self) -> Option<Incoming> {
        while let Ok(req) = self.rx.try_recv() {
            if !self.link.stop.load(Ordering::Acquire)
                && self.link.status().generation == req.generation
                && req.deadline > Instant::now()
            {
                return Some(req);
            }
        }
        None
    }
    fn draw(&self, ui: &mut Ui) {
        ui.ctx().request_repaint_after(Duration::from_secs(1));
        let mut st = self.link.status();
        ui.strong(if self.link.zt { "ZeroTier" } else { "Wi-Fi" });
        if !st.message.is_empty() {
            ui.label(tr(st.message));
        }
        if !st.address.is_empty() && !st.stopped {
            ui.label(&st.address);
            if ui
                .add_enabled(!st.testing, Button::new(tr("Otestovat spojení")))
                .clicked()
            {
                st.testing = true;
                st.probe = None;
                let link = self.link.clone();
                let generation = st.generation;
                let host = st
                    .address
                    .trim_start_matches("http://")
                    .trim_end_matches('/')
                    .to_owned();
                std::thread::spawn(move || {
                    let ok = probe(&host).is_ok();
                    let mut view = link.status();
                    if generation == view.generation {
                        view.probe = Some(ok);
                        view.testing = false;
                        drop(view);
                        link.ctx.request_repaint();
                    }
                });
            }
            if st.testing {
                ui.spinner();
            }
            if let Some(ok) = st.probe {
                ui.weak(tr(if ok {
                    "Server na této adrese odpovídá. Přístup z telefonu ověříte párováním."
                } else {
                    "Server neodpovídá. Povolte příchozí spojení pro OnZy a zkontrolujte síť."
                }));
            }
        }
        if st.no_wake {
            ui.weak(tr("Nepodařilo se zabránit uspání počítače."));
        }
        if let Some(session) = &st.session
            && !st.stopped
        {
            if st.last_seen.is_some_and(|t| t.elapsed().as_secs() < 30) && st.message.is_empty() {
                ui.label(tr("Telefon je připojený."));
            } else {
                ui.label(tr("Spárováno · čekám na telefon"));
            }
            if self.link.remember {
                let left = (session.until - timestamp()).max(0);
                ui.label(onzy::lang::trf(
                    "Přístup 24/7 · {} d do vypršení",
                    &[&((left + 86399) / 86400)],
                ));
            }
        }
        if let (Some(qr), Some(start)) = (&st.qr, st.started) {
            ui.label(onzy::lang::trf(
                "Platnost kódu · {} s",
                &[&PAIR_SECONDS.saturating_sub(start.elapsed().as_secs())],
            ));
            let width = qr.width();
            let size = (width + 8) as f32 * 4.;
            let (rect, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
            ui.painter().rect_filled(rect, 0., Color32::WHITE);
            for y in 0..width {
                for x in 0..width {
                    if qr[(x, y)] == qrcode::Color::Dark {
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
            if ui.button(tr("Kopírovat párovací odkaz")).clicked() {
                ui.ctx().copy_text(format!("{}#{}", st.address, st.code))
            }
        }
    }
}

#[derive(Default)]
pub struct Preferences {
    zero: bool,
    remember: bool,
}

impl Preferences {
    pub fn show(
        &mut self,
        ui: &mut Ui,
        ctx: &Context,
        db: &Store,
        phone: &mut Option<Phone>,
        info: &mut String,
    ) {
        if let Some(p) = phone {
            p.draw(ui);
            if ui.button(tr("Odpojit telefon a vypnout server")).clicked() {
                if p.link.disconnect().is_ok() {
                    *phone = None
                } else {
                    *info = tr("Párování se nepodařilo smazat.").into()
                }
            }
            return;
        }
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut self.zero, false, "Wi-Fi");
            ui.selectable_value(&mut self.zero, true, "ZeroTier");
        });
        if self.zero {
            ui.weak(tr("Připojte obě zařízení ke stejné soukromé síti ZeroTier. Port 47304 neotevírejte do internetu."));
            ui.hyperlink_to(tr("Návod"), "https://docs.zerotier.com/start/");
            ui.checkbox(&mut self.remember, tr("Přístup 24/7 na 30 dní"));
            ui.weak(tr("Po spuštění OnZy obnoví spojení a brání uspání při nečinnosti. Počítač musí zůstat zapnutý a OnZy spuštěné."));
        } else {
            ui.weak(tr("Pouze na důvěryhodné Wi-Fi. HTTP není šifrované. Spárovaný telefon může číst konverzace a spouštět textové úlohy."));
        }
        ui.weak(tr("Telefon uvidí historii, prompty a pravidla. Může upravit Bibli, měnit modely a spouštět placené úlohy."));
        if ui.button(tr("Zobrazit QR kód pro párování")).clicked() {
            *phone = Some(Phone::start(ctx, db, self.zero, self.remember, None))
        }
    }
}

// Keep the probe local to the selected adapter. It never uses a pairing link,
// opens a profile, changes firewall rules, or queries a remote peer.
fn probe(host: &str) -> onzy::Result<()> {
    use std::{
        io::{BufRead, BufReader, Write},
        net::TcpStream,
    };
    let wait = Duration::from_secs(5);
    let mut socket = TcpStream::connect_timeout(&host.parse()?, wait)?;
    socket.set_read_timeout(Some(wait))?;
    socket.set_write_timeout(Some(wait))?;
    write!(
        socket,
        "GET /health HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n"
    )?;
    let mut first = String::new();
    BufReader::new(socket).read_line(&mut first)?;
    if !first.starts_with("HTTP/1.1 204 ") {
        return Err("Missing OnZy health response".into());
    }
    Ok(())
}

pub fn diagnose(overlay: bool) -> onzy::Result<()> {
    let addr = network::resolve(overlay, None).ok_or("Private address unavailable or ambiguous")?;
    let server = Server::http((addr.ip, PORT))?;
    let host = server.server_addr().to_ip().unwrap().to_string();
    let tmp = tempfile::tempdir()?;
    let db = Store::init(tmp.path().to_path_buf(), None)?;
    let phone = Phone::create(&Context::default(), &db, overlay, false, None);
    let link = phone.link.clone();
    let worker = std::thread::spawn(move || link.serve(server, addr));
    let mut result = probe(&host);
    // Allow time to approve a new application in the operating system.
    for _ in 0..8 {
        if result.is_ok() || worker.is_finished() {
            break;
        }
        std::thread::sleep(Duration::from_secs(1));
        result = probe(&host);
    }
    drop(phone);
    let _ = worker.join();
    result?;
    println!(
        "OnZy · {} · local listener OK",
        if overlay { "ZeroTier" } else { "LAN" }
    );
    Ok(())
}

#[cfg(test)]
fn test_listener(db: &Store, overlay: bool, resume: bool) -> onzy::Result<(Phone, String)> {
    let addr = if overlay {
        network::resolve(true, None).ok_or("One private ZeroTier network required")?
    } else {
        Endpoint {
            ip: std::net::Ipv4Addr::LOCALHOST,
            network: String::new(),
            prefix: 0,
        }
    };
    let session = if resume {
        Some(Session::load(db).ok_or("missing session")?)
    } else {
        None
    };
    if let Some(ref session) = session {
        assert_eq!(session.endpoint, addr);
    }
    // The opt-in adapter test must cover the actual OnZy port and origin
    // across restarts. Parallel loopback fixtures use ephemeral ports.
    let server = Server::http((addr.ip, if overlay { PORT } else { 0 }))?;
    let phone = Phone::create(&Context::default(), db, overlay, overlay, session);
    let link = phone.link.clone();
    std::thread::spawn(move || link.serve(server, addr));
    for _ in 0..100 {
        std::thread::sleep(Duration::from_millis(10));
        let url = {
            let st = phone.link.status();
            if st.address.is_empty() {
                continue;
            }
            format!("{}#{}", st.address, st.code)
        };
        return Ok((phone, url));
    }
    Err("Listener timeout".into())
}

#[cfg(test)]
impl Phone {
    pub(crate) fn browser_fixture(db: &Store) -> onzy::Result<(Self, String)> {
        test_listener(db, false, false)
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
