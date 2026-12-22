use super::*;
use onzy::repair::{Fix, Outcome, inspect};

fn run(
    db: &Store,
    root: &std::path::Path,
    own: bool,
    cfg: &V,
    stop: &AtomicBool,
    progress: impl Fn(String),
) -> onzy::Result<Outcome> {
    let mut result = inspect(root, own, cfg, db, stop, &progress)?;
    if let Outcome::Fixed(fix) = &mut result {
        fix.finish_build(|bin| {
            if own {
                progress(tr("Vytvářím a ověřuji balíček pro Mac").to_owned());
                updates::repair_bundle(bin, db, stop)
            } else {
                Ok(None)
            }
        })?;
    }
    Ok(result)
}

fn summary(outcome: &Outcome) -> String {
    match outcome {
        Outcome::Healthy(n) => trf("Testy prošly ({}). Bez změn.", &[n]),
        Outcome::Fixed(fix) => format!(
            "{} · {} · {} · cargo test ({}) · {}/3",
            tr("Ověřená oprava"),
            fix.path,
            fix.model,
            fix.tests,
            fix.attempts
        ),
    }
}

pub(crate) fn cli(db: &Store, args: Vec<String>) -> onzy::Result<()> {
    let apply = args.last().is_some_and(|a| a == "--apply");
    if args.len() != 3 + usize::from(apply) || args[1] != "--folder" {
        return Err("--self-repair|--repair-project --folder PATH [--apply]".into());
    }
    let cfg = db.load("settings.json", json!({}))?;
    if let Some(lang) = lang::Language::from_code(s(&cfg["language"])) {
        lang::select(lang);
    }
    let stop = AtomicBool::new(false);
    let mut result = run(
        db,
        std::path::Path::new(&args[2]),
        args[0] == "--self-repair",
        &cfg,
        &stop,
        |m| eprintln!("{m}"),
    )?;
    println!("{}", summary(&result));
    if let Outcome::Fixed(fix) = &mut result {
        println!("{}", fix.preview);
        if let Some(path) = &fix.bundle {
            println!("{}", path.display());
        }
        if apply {
            fix.change(db, &stop)?;
            println!("{} · {}", tr("Uloženo"), fix.path);
        }
    }
    Ok(())
}

#[derive(Default)]
pub(super) struct Panel {
    status: String,
    rx: Option<mpsc::Receiver<Message>>,
    stop: Arc<AtomicBool>,
    fix: Option<Box<Fix>>,
}
#[derive(Clone, Copy)]
enum Action {
    Onzy,
    Project,
    Check,
}
enum Message {
    Verified(onzy::Result<String>),
    Progress(String),
    Done(onzy::Result<Outcome>),
}
impl Drop for Panel {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}
impl Panel {
    fn start(&mut self, db: Store, path: PathBuf, action: Action, cfg: V, ctx: Context) {
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        self.stop = Arc::default();
        self.fix = None;
        self.status.clear();
        let stop = self.stop.clone();
        std::thread::spawn(move || {
            let report = |m| {
                let _ = tx.send(Message::Progress(m));
                ctx.request_repaint();
            };
            let message = match action {
                Action::Check => {
                    Message::Verified(project_checks::check_project(&path, &stop, &report))
                }
                _ => Message::Done(run(
                    &db,
                    &path,
                    matches!(action, Action::Onzy),
                    &cfg,
                    &stop,
                    report,
                )),
            };
            let _ = tx.send(message);
            ctx.request_repaint();
        });
    }
    fn poll(&mut self) {
        while let Some(rx) = &self.rx {
            match rx.try_recv() {
                Ok(Message::Progress(msg)) => self.status = msg,
                Err(mpsc::TryRecvError::Empty) => return,
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.status = tr("Zastaveno").into();
                    self.rx = None;
                }
                Ok(Message::Verified(result)) => {
                    self.status = match result {
                        Ok(msg) => format!("{} · {msg}", tr("Ověřeno")),
                        Err(e) => e.to_string(),
                    };
                    self.rx = None;
                }
                Ok(Message::Done(out)) => {
                    self.rx = None;
                    match out {
                        Err(e) => self.status = e.to_string(),
                        Ok(out) => {
                            self.status = summary(&out);
                            if let Outcome::Fixed(fix) = out {
                                self.fix = Some(fix);
                            }
                        }
                    }
                }
            }
        }
    }
}
impl App {
    pub(super) fn repair_tools(&mut self, ui: &mut Ui) {
        self.repair.poll();
        ui.weak(tr("Vyberte důvěryhodnou složku se zdroji. Testy běží bez modelu. Při opravě dostane zvolený model funkci a část testu. Před zápisem uvidíte změnu."));
        if self.repair.rx.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                if ui.button(tr("Zastavit")).clicked() {
                    self.repair.stop.store(true, Ordering::Relaxed);
                }
            });
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(250));
        } else {
            ui.add_enabled_ui(self.rx.is_none(), |ui| {
                ui.horizontal_wrapped(|ui| {
                    for (action, label) in [
                        (Action::Check, "Otestovat projekt"),
                        (Action::Onzy, "Opravit OnZy"),
                        (Action::Project, "Opravit projekt v Rustu"),
                    ] {
                        if ui.button(tr(label)).clicked() {
                            let mut dialog = rfd::FileDialog::new().set_title(tr(label));
                            if let Some(path) = &self.project {
                                dialog = dialog.set_directory(path);
                            }
                            if let Some(root) = dialog.pick_folder() {
                                self.repair.start(
                                    self.db.clone(),
                                    root,
                                    action,
                                    self.runtime_settings(),
                                    ui.ctx().clone(),
                                );
                            }
                        }
                    }
                });
            });
        }
        if !self.repair.status.is_empty() {
            ui.add(Label::new(&self.repair.status).wrap().selectable(true));
        }
        if let Some(fix) = &mut self.repair.fix {
            ui.weak(fix.root.display().to_string());
            ui.collapsing(tr("Změny"), |ui| {
                ScrollArea::both().max_height(240.).show(ui, |ui| {
                    ui.monospace(&fix.preview);
                });
            });
            ui.horizontal_wrapped(|ui| {
                if let Some(path) = fix.bundle.as_ref().and_then(|p| p.parent())
                    && ui.button(tr("Ukázat aplikaci")).clicked()
                {
                    let _ = platform::open(path);
                }
                let label = if fix.applied {
                    "Vrátit opravu"
                } else {
                    "Použít opravu"
                };
                if ui
                    .add_enabled(self.rx.is_none(), Button::new(tr(label)))
                    .clicked()
                {
                    self.repair.status = match fix.change(&self.db, &AtomicBool::new(false)) {
                        Ok(()) => tr("Uloženo").into(),
                        Err(e) => e.to_string(),
                    };
                }
            });
        }
    }
}
