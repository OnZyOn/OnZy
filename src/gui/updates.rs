#[cfg_attr(windows, path = "updates/windows.rs")]
#[cfg_attr(target_os = "macos", path = "updates/macos.rs")]
mod install;
use super::*;
#[cfg(target_os = "macos")]
pub(crate) use install::repair_bundle;
use onzy::lang::{tr, trf};
use semver::Version;
use std::time::{Duration, Instant};

const LATEST: &str = "https://api.github.com/repos/OnZyOn/OnZy/releases/latest";
const RELEASES: &str = "https://github.com/OnZyOn/OnZy/releases";
const VERSION: &str = env!("CARGO_PKG_VERSION");
const CREDIT: &str = "Vytvořil: Ondřej Zýka · © 2026 Všechna práva vyhrazena";
const EMAIL: &str = "Ondras.Z@email.cz";
const DAY: Duration = Duration::from_secs(86400);

type Check = std::result::Result<Option<String>, &'static str>;

fn newer(data: &V, current: &str) -> Check {
    if data["draft"] == true || data["prerelease"] == true {
        return Ok(None);
    }
    let tag = data["tag_name"]
        .as_str()
        .ok_or(tr("Vydání nemá značku verze."))?;
    let raw = tag.strip_prefix(['v', 'V']).unwrap_or(tag);
    let version = if raw.matches('.').count() == 1 {
        format!("{raw}.0")
    } else {
        raw.to_owned()
    };
    let remote = Version::parse(&version).map_err(|_| tr("Neznámý formát verze na GitHubu."))?;
    let local = Version::parse(current).map_err(|_| tr("Neplatná místní verze."))?;
    Ok((remote.pre.is_empty() && remote.cmp_precedence(&local).is_gt()).then(|| tag.to_owned()))
}

type Release = std::result::Result<(Option<String>, Option<transfer::Package>), &'static str>;
enum Delivery {
    Manual(PathBuf),
    Restart(install::Prepared),
}
type Download = std::result::Result<Delivery, String>;
fn check() -> Release {
    let output = onzy::system::curl_command()
        .args([
            "-q",
            "--silent",
            "--max-time",
            "12",
            "--connect-timeout",
            "5",
            "--max-filesize",
            "2097152",
            "--user-agent",
            concat!("OnZy/", env!("CARGO_PKG_VERSION")),
            "--header",
            "Accept: application/vnd.github+json",
            "--write-out",
            "\n%{http_code}",
            LATEST,
        ])
        .output()
        .map_err(|_| tr("Kontrolu nelze spustit."))?;
    if !output.status.success() {
        return Err(tr("GitHub je nedostupný. Zkontrolujte připojení."));
    }
    response(&output.stdout)
}

fn response(raw: &[u8]) -> Release {
    let mut parts = raw.rsplitn(2, |b| *b == b'\n');
    let status = parts.next().unwrap_or_default();
    let body = parts.next().ok_or(tr("Chybí odpověď GitHubu."))?;
    match status {
        b"200" => {
            let data: V =
                serde_json::from_slice(body).map_err(|_| tr("Neplatná odpověď GitHubu."))?;
            let next = newer(&data, VERSION)?;
            let package = next
                .as_deref()
                .and_then(|tag| transfer::Package::from_release(&data, tag));
            Ok((next, package))
        }
        b"404" => Err(tr(
            "Repozitář nebo stabilní vydání zatím není veřejně dostupné.",
        )),
        b"403" | b"429" => Err(tr("GitHub omezuje požadavky. Zkuste to později.")),
        _ => Err(tr("Vydání se nepodařilo ověřit.")),
    }
}

#[derive(Default)]
pub(super) struct Updates {
    pending: Option<mpsc::Receiver<Release>>,
    package: Option<transfer::Package>,
    progress: transfer::Progress,
    transfer: Option<mpsc::Receiver<Download>>,
    stop: Arc<AtomicBool>,
    downloaded: Option<Download>,
    auto_restart: bool,
    shutdown: Option<mpsc::Sender<install::Prepared>>,
    pub(super) restarting: bool,
    next: Option<Instant>,
    outcome: Option<Check>,
    offer: bool,
    contact: bool,
    mail_failed: bool,
}

#[cfg(target_os = "macos")]
pub(super) fn migrate(db: &Store) {
    if std::env::var_os("ONZY_SMOKE").is_none()
        && std::env::var_os("ONZY_DATA").is_none()
        && let Err(error) = install::migrate(db)
    {
        rfd::MessageDialog::new()
            .set_title(tr("Starší verze OnZy"))
            .set_description(error.to_string())
            .set_level(rfd::MessageLevel::Warning)
            .show();
    }
}

impl Updates {
    /// The receiver lives outside eframe so App and its resources have already
    /// been dropped when we switch bundles or launch the Windows installer.
    pub(super) fn after_exit(&mut self) -> impl FnOnce() + use<> {
        let (tx, rx) = mpsc::channel::<install::Prepared>();
        self.shutdown = Some(tx);
        move || {
            if let Ok(install) = rx.try_recv()
                && let Err(error) = install.install()
            {
                rfd::MessageDialog::new()
                    .set_title(tr("Aktualizace OnZy"))
                    .set_description(format!(
                        "{}\n{error}",
                        tr("Aktualizaci se nepodařilo dokončit.")
                    ))
                    .set_level(rfd::MessageLevel::Error)
                    .show();
            }
        }
    }

    fn download(&mut self, ctx: &Context, restart: bool) {
        let Some(package) = self.package.clone() else {
            return;
        };
        let (tx, rx) = mpsc::channel();
        self.auto_restart = restart;
        self.downloaded = None;
        self.transfer = Some(rx);
        self.stop = Default::default();
        self.progress = Default::default();
        self.progress.stage(tr("Připravuji stahování"));
        let stop = self.stop.clone();
        let ctx = ctx.clone();
        let progress = self.progress.clone();
        std::thread::spawn(move || {
            let result = if restart {
                install::prepare(&package, &progress, &stop).map(Delivery::Restart)
            } else {
                package.download(&progress, &stop).map(Delivery::Manual)
            };
            let _ = tx.send(result.map_err(|e| e.to_string()));
            ctx.request_repaint();
        });
    }

    fn restart_if_ready(&mut self, ctx: &Context, busy: bool) {
        if busy || !self.offer || self.stop.load(Ordering::Relaxed) {
            self.auto_restart = false;
        }
        if self.auto_restart
            && matches!(self.downloaded, Some(Ok(Delivery::Restart(_))))
            && let Some(sender) = self.shutdown.take()
            && let Some(Ok(Delivery::Restart(install))) = self.downloaded.take()
            && sender.send(install).is_ok()
        {
            self.restarting = true;
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
    }

    fn start(&mut self, ctx: &Context) {
        if self.pending.is_some() || self.transfer.is_some() {
            return;
        }
        self.next = Some(Instant::now() + DAY);
        if std::env::var_os("ONZY_OFFLINE").is_some() || std::env::var_os("ONZY_SMOKE").is_some() {
            self.outcome = Some(Err(tr("Kontrola je v offline režimu vypnutá.")));
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(check());
            ctx.request_repaint();
        });
    }

    pub fn tick(&mut self, ctx: &Context) {
        if let Some(rx) = &self.transfer {
            ctx.request_repaint_after(Duration::from_millis(250));
            let result = match rx.try_recv() {
                Ok(result) => result,
                Err(mpsc::TryRecvError::Empty) => return,
                Err(_) => Err(tr("Stahování bylo přerušeno.").into()),
            };
            self.transfer = None;
            if !self.offer || self.stop.load(Ordering::Relaxed) {
                self.auto_restart = false;
            }
            self.downloaded = if self.stop.load(Ordering::Relaxed) {
                None
            } else {
                Some(result)
            };
            self.offer = true;
            return;
        }
        if self.next.is_none_or(|t| Instant::now() >= t) {
            self.start(ctx);
        }
        if let Some(rx) = &self.pending {
            let result = match rx.try_recv() {
                Ok(value) => value,
                Err(mpsc::TryRecvError::Empty) => return,
                Err(mpsc::TryRecvError::Disconnected) => Err(tr("Kontrola byla přerušena.")),
            };
            self.pending = None;
            self.package = None;
            self.downloaded = None;
            let result = result.map(|(version, pkg)| {
                self.package = pkg;
                version
            });
            if result.is_err() {
                self.next = Some(Instant::now() + Duration::from_secs(3600));
            }
            self.offer = matches!(result, Ok(Some(_)));
            self.outcome = Some(result);
        }
    }

    pub fn stop_for_exit(&self) -> bool {
        if self.transfer.is_some() {
            self.stop.store(true, std::sync::atomic::Ordering::Relaxed);
            return true;
        }
        false
    }
    pub fn dialog_open(&self) -> bool {
        self.contact || self.offer
    }

    pub fn preview(&mut self, contact: bool) {
        if contact {
            self.contact = true;
        } else {
            let version = Version::parse(VERSION).unwrap();
            let next = format!("v{}.{}.{}", version.major, version.minor, version.patch + 1);
            self.outcome = Some(Ok(Some(next)));
            self.offer = true;
        }
    }

    pub fn settings(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(format!("OnZy {VERSION}"));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .add_enabled(
                        self.pending.is_none() && self.transfer.is_none(),
                        Button::new(tr("Zkontrolovat aktualizace")),
                    )
                    .clicked()
                {
                    self.start(ui.ctx());
                }
            });
        });
        if self.transfer.is_some() {
            ui.weak(self.progress.text());
            if ui.button(tr("Zobrazit průběh")).clicked() {
                self.offer = true;
            }
        } else if self.pending.is_some() {
            ui.weak(tr("Kontroluji vydání na GitHubu…"));
        } else {
            match &self.outcome {
                Some(Ok(Some(tag))) => {
                    if ui.button(trf("Zobrazit vydání {}", &[&(tag)])).clicked() {
                        self.offer = true;
                    }
                }
                Some(Ok(None)) => {
                    ui.weak(tr("Používáte aktuální verzi."));
                }
                Some(Err(message)) => {
                    ui.weak(*message);
                }
                None => {}
            }
        }
    }

    pub fn footer(&mut self, ctx: &Context) {
        TopBottomPanel::bottom("credits")
            .exact_height(24.)
            .frame(
                Frame::new()
                    .fill(ctx.style().visuals.panel_fill)
                    .inner_margin(Margin::symmetric(14, 0)),
            )
            .show(ctx, |ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let response = ui.add(
                        Label::new(RichText::new(tr(CREDIT)).size(11.5).weak())
                            .sense(Sense::click()),
                    );
                    if response
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_text(tr("Kontakt na autora"))
                        .clicked()
                    {
                        self.contact = true;
                        self.mail_failed = false;
                    }
                });
            });
    }

    pub fn dialogs(&mut self, ctx: &Context, busy: bool) {
        if self.contact {
            Window::new(tr("Kontakt na autora"))
                .open(&mut self.contact)
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::RIGHT_BOTTOM, [-14., -30.])
                .show(ctx, |ui| {
                    control_spacing(ui);
                    ui.strong("Ondřej Zýka");
                    ui.horizontal(|ui| {
                        if ui.link(EMAIL).on_hover_text(tr("Napsat e-mail")).clicked() {
                            self.mail_failed = !platform::open(format!("mailto:{EMAIL}"));
                        }
                        if ui.button(tr("Kopírovat")).clicked() {
                            ctx.copy_text(EMAIL.to_owned());
                        }
                    });
                    if self.mail_failed {
                        ui.weak(tr("E-mailovou aplikaci nelze otevřít. Zkopírujte adresu."));
                    }
                });
        }
        if self.offer
            && let Some(Ok(Some(tag))) = &self.outcome
        {
            let mut close = false;
            let mut start = None;
            Window::new(tr("Aktualizace OnZy"))
                .open(&mut self.offer)
                .collapsible(false)
                .resizable(false)
                .default_width(370.)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    control_spacing(ui);
                    ui.heading(trf("Je dostupná verze {}", &[&(tag)]));
                    if self.package.is_some() || std::env::var_os("ONZY_SMOKE").is_some() {
                        ui.label(trf(
                            "Používáte verzi {}. Aktualizace nahradí tuto aplikaci a znovu ji spustí.",
                            &[&VERSION],
                        ));
                    }
                    if self.transfer.is_some() {
                        ui.label(self.progress.text());
                        if ui.button(tr("Zastavit stahování")).clicked() {
                            self.stop.store(true, std::sync::atomic::Ordering::Relaxed);
                        }
                        return;
                    }
                    if let Some(Ok(Delivery::Manual(path))) = &self.downloaded {
                        ui.label(tr("Balíček je stažený a SHA-256 souhlasí."));
                        ui.label(path.display().to_string());
                        if ui.button(tr("Otevřít složku s aktualizací")).clicked()
                            && let Some(parent) = path.parent()
                        {
                            platform::open(parent);
                        }
                    } else if self.package.is_some() || std::env::var_os("ONZY_SMOKE").is_some() {
                        if let Some(Err(message)) = &self.downloaded {
                            ui.label(tr(message));
                        }
                        if busy {
                            ui.weak(tr(
                                "Před restartem dokončete práci a uložte rozepsané změny.",
                            ));
                        }
                        let ready = matches!(self.downloaded, Some(Ok(Delivery::Restart(_))));
                        ui.horizontal_wrapped(|ui| {
                            if ui
                                .add_enabled(
                                    !busy && self.pending.is_none(),
                                    Button::new(tr("Aktualizovat a restartovat")),
                                )
                                .clicked()
                            {
                                if ready {
                                    self.auto_restart = true;
                                } else {
                                    start = Some(true);
                                }
                            }
                            if !ready
                                && ui
                                    .add_enabled(
                                        self.pending.is_none(),
                                        Button::new(tr("Pouze stáhnout a ověřit")),
                                    )
                                    .clicked()
                            {
                                start = Some(false);
                            }
                        });
                    }
                    ui.horizontal_wrapped(|ui| {
                        if ui.button(tr("Později")).clicked() {
                            close = true;
                        }
                        if ui.button(tr("Otevřít vydání na GitHubu")).clicked() {
                            ctx.open_url(OpenUrl::new_tab(format!("{RELEASES}/tag/{tag}")));
                            close = true;
                        }
                    });
                });
            if close {
                self.offer = false;
            }
            if let Some(restart) = start {
                self.download(ctx, restart);
            }
        }
        self.restart_if_ready(ctx, busy);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn restart_deferred_on_draft_busy_close_or_cancel() -> onzy::Result<()> {
        let dir = tempfile::tempdir()?;
        let mut app = App::new(Store::init(dir.path().into(), None)?)?;
        assert!(!app.restart_blocked());
        app.input = "rozepsáno".into();
        assert!(app.restart_blocked());
        app.input.clear();
        let (_tx, rx) = mpsc::channel();
        app.rx = Some(rx);
        assert!(app.restart_blocked());
        let ctx = Context::default();
        for (busy, offer, stop) in [
            (true, true, false),
            (false, false, false),
            (false, true, true),
        ] {
            let mut u = Updates {
                auto_restart: true,
                offer,
                ..Default::default()
            };
            u.stop.store(stop, Ordering::Relaxed);
            u.restart_if_ready(&ctx, busy);
            assert!(!u.auto_restart && !u.restarting);
        }
        Ok(())
    }

    #[test]
    fn release_with_package_digest() {
        let name = if cfg!(windows) {
            "OnZy-999.0.0-Windows-x64-Setup.exe"
        } else {
            "OnZy-999.0.0.zip"
        };
        let data = json!({"tag_name":"v999.0.0","assets":[{"name":name,"size":99,"digest":format!("sha256:{}","a".repeat(64))}]});
        let (version, package) = response(format!("{data}\n200").as_bytes()).unwrap();
        assert_eq!(version.as_deref(), Some("v999.0.0"));
        assert!(package.is_some());
    }

    #[test]
    fn github_status_and_response() {
        assert_eq!(
            response(b"{\"tag_name\":\"v999.0.0\",\"draft\":false,\"prerelease\":false}\n200")
                .map(|v| v.0),
            Ok(Some("v999.0.0".into()))
        );
        for raw in [
            b"{}\n404".as_slice(),
            b"{}\n403",
            b"{}\n429",
            b"broken\n200",
            b"",
        ] {
            assert!(response(raw).is_err());
        }
    }
    #[test]
    fn only_new_stable_releases() {
        for tag in ["v0.4.0", "0.3.9", "v0.4.0+build", "0.5.0-rc.1", "v0.4"] {
            assert_eq!(newer(&json!({"tag_name":tag}), "0.4.0"), Ok(None));
        }
        for tag in ["v0.4.1", "0.5", "v0.10.0"] {
            assert_eq!(
                newer(&json!({"tag_name":tag}), "0.4.0"),
                Ok(Some(tag.into()))
            );
        }
        for flag in ["draft", "prerelease"] {
            assert_eq!(
                newer(&json!({"tag_name":"v1.0.0",(flag):true}), "0.4.0"),
                Ok(None)
            );
        }
        assert!(newer(&json!({"tag_name":"../foo"}), "0.4.0").is_err());
    }
}
