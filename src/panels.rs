use super::*;
use eframe::egui::*;
use onzy::lang::{tr, trf};
use setup::Component::{self, *};
use std::{
    path::PathBuf,
    sync::{Arc, atomic::Ordering, mpsc},
    time::{Duration, Instant},
};

#[derive(Default)]
pub struct Panels {
    pub trace: flow::Trace,
    pub setup: bool,
    pub generating: bool,
    install: Option<Component>,
    resume: Option<String>,
    progress: transfer::Progress,
    pub open: bool,
    catalog: bool,
    removing: Option<String>,
    group: String,
    pub prompt: String,
    file: Option<PathBuf>,
    pub models: Vec<V>,
    output: String,
    pub accounts: bool,
    pub free_catalog: bool,
    pub profiles: Vec<(&'static str, usize, accounts::Status)>,
    confirm: Option<(&'static str, usize)>,
    pub notice: String,
    rx: Option<mpsc::Receiver<Update>>,
    stop: Arc<AtomicBool>,
    last: Option<Instant>,
}
enum Update {
    Inventory(Vec<V>),
    LocalSnapshot(Vec<V>),
    Profiles(Vec<(&'static str, usize, accounts::Status)>),
    Result(String),
    Message(String),
}
enum Action {
    Install(Component, Option<String>),
    StartOllama,
    Inventory,
    Profiles,
    Login(&'static str, usize, bool, bool),
    Download(String),
    Remove(String, bool),
    Generate(String, String, Option<PathBuf>),
}
impl Panels {
    pub fn refresh(&mut self, ctx: &Context, db: &Store) {
        if !self.busy() && std::env::var_os("ONZY_OFFLINE").is_none() {
            self.start(Action::Profiles, ctx, db)
        }
    }

    pub fn busy(&self) -> bool {
        self.rx.is_some()
    }
    pub fn cancel(&self) {
        self.stop.store(true, Ordering::Relaxed)
    }
    pub fn local(&mut self, catalog: bool, ctx: &Context, db: &Store) {
        self.open = true;
        self.file = None;
        self.removing = None;
        self.catalog = catalog;
        self.group.clear();
        if !self.busy() {
            self.start(Action::Inventory, ctx, db);
        }
    }
    fn start(&mut self, action: Action, ctx: &Context, db: &Store) {
        self.generating = matches!(action, Action::Generate(..));
        let tool = match &action {
            Action::Install(..) => Some(tr("Instalace nástrojů")),
            Action::StartOllama => Some(tr("Spuštění Ollamy")),
            Action::Download(..) => Some(tr("Stažení modelu")),
            Action::Remove(..) => Some(tr("Odinstalace modelu")),
            _ => None,
        };
        let trace = if self.generating || tool.is_some() {
            self.trace = flow::Trace::start();
            self.trace.clone()
        } else {
            flow::Trace::default()
        };
        let status = match &action {
            Action::Install(..) => tr("Stahuji a instaluji vybraný nástroj…"),
            Action::StartOllama => tr("Spouštím Ollamu…"),
            Action::Inventory => tr("Ověřuji místní modely…"),
            Action::Profiles => tr("Ověřuji účty a limity…"),
            Action::Login(_, _, true, _) => tr("Odhlašuji…"),
            Action::Login(..) => tr("Dokončete přihlášení v prohlížeči."),
            Action::Remove(..) => tr("Odinstalovávám model…"),
            Action::Download(_) => tr("Stahuji a ověřuji soubory…"),
            Action::Generate(..) => tr("Zpracovávám místně…"),
        };
        self.notice = status.into();
        self.progress = Default::default();
        let progress = self.progress.clone();
        progress.stage(status);
        let db = db.clone();
        let ctx = ctx.clone();
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        self.stop = Arc::default();
        let stop = self.stop.clone();
        std::thread::spawn(move || {
            let profiles = || {
                let settings = db.load("settings.json", json!({})).unwrap_or_default();
                std::thread::scope(|scope| {
                    let jobs = SERVICES
                        .into_iter()
                        .take(4)
                        .filter(|(service, _, tool)| {
                            (matches!(*service, "chatgpt" | "claude")
                                || engine::permitted(&settings, service))
                                && find(tool).is_some()
                        })
                        .map(|(key, _, _)| {
                            let stop = &stop;
                            scope.spawn(move || {
                                let paid = matches!(key, "claude" | "chatgpt");
                                let n = if paid { accounts::count(key) } else { 1 };
                                (0..n)
                                    .take_while(|_| !stop.load(Ordering::Relaxed))
                                    .map(|i| {
                                        let st = if paid {
                                            accounts::status(key, i, stop)
                                        } else {
                                            accounts::free_status(key, stop)
                                        };
                                        (key, i, st.unwrap_or_default())
                                    })
                                    .collect::<Vec<_>>()
                            })
                        })
                        .collect::<Vec<_>>();
                    let online = scope.spawn(|| online::verified(&settings, &stop));
                    let _ = tx.send(Update::LocalSnapshot(local::inventory(&db)));
                    ctx.request_repaint();
                    let mut rows = jobs
                        .into_iter()
                        .flat_map(|job| job.join().unwrap_or_default())
                        .collect::<Vec<_>>();
                    let groq = online.join().unwrap_or_default();
                    if !groq.is_empty() {
                        rows.push((
                            "groq",
                            0,
                            accounts::Status {
                                signed: true,
                                models: groq,
                                ..Default::default()
                            },
                        ));
                    }
                    Update::Profiles(rows)
                })
            };
            let download = |source: String| -> onzy::Result<Update> {
                if local::catalog()
                    .iter()
                    .any(|m| m["source"] == source && m["engine"] == "Ollama")
                {
                    progress.stage(tr("Spouštím Ollamu"));
                    setup::start_ollama(&stop)?;
                }
                local::download_with_progress(&db, &source, &stop, &progress)?;
                Ok(Update::Inventory(local::inventory(&db)))
            };
            let request = tool.map(|name| trace.begin(flow::Phase::Tool(name), &V::Null));
            let answer = (|| -> onzy::Result<Update> {
                Ok(match action {
                    Action::Install(c, resume) => {
                        c.install_with_progress(&stop, &progress)?;
                        if stop.load(Ordering::Relaxed) {
                            return Err(tr("Zastaveno").into());
                        }
                        if let Some(source) = resume {
                            return download(source);
                        }
                        if c == Ollama {
                            progress.stage(tr("Spouštím Ollamu"));
                            setup::start_ollama(&stop)?;
                        }
                        progress.stage(tr("Ověřuji nainstalované služby"));
                        profiles()
                    }
                    Action::StartOllama => {
                        setup::start_ollama(&stop)?;
                        Update::Inventory(local::inventory(&db))
                    }
                    Action::Inventory => Update::Inventory(local::inventory(&db)),
                    Action::Remove(source, ollama) => {
                        local::uninstall(&db, &source, ollama, &stop)?;
                        Update::Inventory(local::inventory(&db))
                    }
                    Action::Download(source) => download(source)?,
                    Action::Generate(group, prompt, file) => {
                        Update::Result(local::generate_traced(
                            &trace,
                            &db,
                            &group,
                            &prompt,
                            file.as_deref(),
                            &stop,
                        )?)
                    }
                    Action::Login(key, index, out, add) => {
                        let n = if add { accounts::add(key)? } else { index };
                        login(key, n, out, &stop)?;
                        progress.stage(tr("Ověřuji účet a seznam modelů"));
                        profiles()
                    }
                    Action::Profiles => profiles(),
                })
            })();
            let answer = if stop.load(Ordering::Relaxed) {
                trace.finish(flow::Status::Stopped);
                Err(tr("Zastaveno").into())
            } else {
                answer
            };
            if let Some(request) = request {
                request.finish(answer.is_ok());
            }
            trace.finish(if answer.is_ok() {
                flow::Status::Done
            } else {
                flow::Status::Failed
            });
            let _ = tx.send(answer.unwrap_or_else(|e| Update::Message(e.to_string())));
            ctx.request_repaint();
        });
    }
    pub fn show(&mut self, ctx: &Context, db: &Store, settings: &V, job: bool) -> bool {
        let mut done = false;
        if let Some(rx) = &self.rx {
            match rx.try_recv() {
                Ok(Update::LocalSnapshot(items)) => {
                    self.models = items;
                    ctx.request_repaint();
                }
                Ok(update) => {
                    self.notice.clear();
                    self.rx = None;
                    match update {
                        Update::Inventory(items) | Update::LocalSnapshot(items) => {
                            self.models = items
                        }
                        Update::Profiles(rows) => {
                            self.profiles = rows;
                            self.last = Some(Instant::now())
                        }
                        Update::Result(text) => {
                            self.output = text;
                            done = true
                        }
                        Update::Message(msg) => {
                            self.notice = msg;
                            self.last = Some(Instant::now())
                        }
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.trace.finish(flow::Status::Failed);
                    self.generating = false;
                    self.rx = None;
                    self.notice = tr("Úloha přerušena").into()
                }
                _ => {}
            }
        }
        if self.busy() {
            ctx.request_repaint_after(Duration::from_millis(250));
            self.notice = if self.stop.load(Ordering::Relaxed) {
                tr("Zastavuji…").into()
            } else {
                self.progress.text()
            };
        }
        self.generating &= self.busy();
        let busy = self.busy();
        let mut action = None;
        let mut open = self.open;
        Window::new(tr("Místní modely")).collapsible(false).default_pos(ctx.content_rect().center()-vec2(354.,295.)).open(&mut open).min_width(475.).default_width(680.).default_height(530.).show(ctx,|ui|{
            gui::control_spacing(ui);
            ui.horizontal_wrapped(|ui|{
                if ui.selectable_value(&mut self.catalog,false,"Local").changed()|ui.selectable_value(&mut self.catalog,true,tr("Katalog ke stažení")).changed(){self.group.clear();self.file=None;self.removing=None}
                ui.separator();ui.strong(local::chip());if local::memory()>0{ui.label(format!("{} GB RAM",local::memory()));}
                if ui.button(tr("Nastavit nástroje")).clicked(){self.setup=true;}
                if ui.add_enabled(!busy,Button::new(tr("Obnovit"))).clicked(){action=Some(Action::Inventory)}
            });
            if self.catalog{
                ui.weak(tr("Řazeno od nejnižší doporučené RAM. Jde o odhad, VRAM je paměť grafické karty. U Macu rozhoduje i kapacita sdílené paměti. Média vyžadují uv a stahují se celé repozitáře."));
            }else{
                ui.weak(tr("OnZy vybere model pro zvolený výstup. Současně poběží nejvýše jeden místní model."));
            }
            let groups:Vec<_>=["Text","Obrázky","Video","Text na řeč","3D","Řeč na text","Hudba"].into_iter().filter(|g|self.models.iter().any(|m|m["group"]==*g && (self.catalog || m["installed"]==true))).collect();
            if !self.catalog && !groups.contains(&self.group.as_str()){self.group=groups.first().copied().unwrap_or("").into();}
            ui.horizontal_wrapped(|ui|{
                if self.catalog && ui.selectable_value(&mut self.group,String::new(),tr("Vše")).changed(){self.removing=None}
                for g in &groups{
                    if ui.selectable_value(&mut self.group,g.to_string(),tr(g)).changed(){self.file=None;self.removing=None;}
                }
            });
            if !self.catalog && groups.is_empty()&&!busy {ui.label(tr("Žádné stažené modely. Otevřete katalog nebo spusťte Ollamu."));}
            if !self.catalog && !self.group.is_empty(){
                let disabled=list(&settings["off"]).contains(&json!("local"));
                ui.add(TextEdit::multiline(&mut self.prompt).hint_text(tr("Zadání pro Local")).desired_rows(3).desired_width(f32::INFINITY));
                if matches!(self.group.as_str(),"Řeč na text"|"3D"|"Video"){
                    ui.horizontal(|ui|{
                        if ui.button(tr("Vybrat vstup")).clicked(){self.file=rfd::FileDialog::new().pick_file();}
                        if let Some(p)=&self.file && ui.button(format!("{} ×",p.display())).clicked(){self.file=None;}
                    });
                }
                let selected=local::select(&self.models,&self.group,&self.prompt,self.file.is_some(),local::memory());
                ui.horizontal(|ui|{
                    if ui.add_enabled(!disabled&&!busy&&selected.is_some(),Button::new(tr("Zpracovat místně"))).clicked(){
                        self.output.clear();action=Some(Action::Generate(self.group.clone(),self.prompt.clone(),self.file.clone()));
                    }
                    if disabled{ui.label(tr("Zapněte Ollamu v nastavení."));}
                    else if let Some(m)=selected{ui.label(trf("Automaticky · {}", &[&(s(&m["name"]))]));}
                    else{ui.label(tr("Chybí adaptér nebo vhodný model."));}
                });
            }
            if busy{ui.spinner();if ui.button(tr("Zastavit")).clicked(){self.cancel()}}
            if !self.notice.is_empty(){ui.label(tr(&self.notice));}
            ScrollArea::vertical().id_salt(("inventory",self.catalog,&self.group)).show(ui,|ui|{
                if !self.catalog && !self.output.is_empty(){
                    ui.group(|ui|{
                        ui.label(&self.output);
                        if ui.button(tr("Kopírovat výsledek")).clicked(){ctx.copy_text(self.output.clone())}
                        if self.output.starts_with(db.0.join("Local/Outputs").to_string_lossy().as_ref()) && std::path::Path::new(&self.output).is_file() && ui.button(tr("Ukázat ve Finderu")).clicked(){
                            #[cfg(unix)] let _=std::process::Command::new("/usr/bin/open").args(["-R",&self.output]).spawn();
                            #[cfg(windows)] if let Some(dir)=std::path::Path::new(&self.output).parent(){crate::platform::open(dir);}
                        }
                    });
                }
                let all=self.group.is_empty();
                for m in self.models.iter().filter(|m|(all||m["group"]==self.group) && (self.catalog && m["extra"]!=true || !self.catalog && m["installed"]==true)){
                    let source=s(&m["source"]);let name=s(&m["name"]);
                    let ollama=m["engine"]=="Ollama";
                    let installed=m["installed"]==true;
                    let ram=m["ram"].as_u64().unwrap_or_default();
                    ui.push_id(source,|ui|{gui::surface(ui,|ui|{
                        ui.horizontal_top(|ui|{
                            let action_width=110.;
                            let left=ui.available_width()-action_width-ui.spacing().item_spacing.x;
                            ui.allocate_ui_with_layout(vec2(left,26.),Layout::left_to_right(Align::Center).with_main_wrap(true),|ui|{
                            ui.set_width(left);
                            if ram>0{
                                let low=local::memory()>0 && local::memory()<ram;
                                let mut label=RichText::new(format!("{ram} GB RAM")).strong();
                                if low{label=label.color(ui.visuals().warn_fg_color)}
                                ui.allocate_ui_with_layout(vec2(90.,26.),Layout::left_to_right(Align::Center),|ui|{ui.set_width(90.);ui.label(label);});
                            }
                            if m["extra"]==true{ui.strong(name);}else{
                                let base=if ollama{"https://ollama.com/library/"}else{"https://huggingface.co/"};
                                ui.hyperlink_to(name,format!("{base}{source}"));
                            }
                            if all{ui.label(tr(s(&m["group"])));}
                            ui.weak(tr(s(&m["engine"])));
                            if installed && self.catalog{ui.weak(tr("Staženo"));}
                            });
                            if installed{
                                if ui.add_enabled(!busy&&!job,Button::new(tr("Odinstalovat")).min_size(vec2(action_width,26.))).clicked(){self.removing=Some(source.into());}
                            }else if m["unsupported"]==true {ui.weak(tr("Jen macOS"));}else if ui.add_enabled(!busy,Button::new(tr("Stáhnout")).min_size(vec2(action_width,26.))).clicked(){let tool=if ollama{Ollama}else{Media};
                            if !tool.installed() && !(ollama && setup::ollama_running()){
                                self.setup=true;self.install=Some(tool);self.resume=Some(source.into());self.notice.clear();
                            }
                            else{action=Some(Action::Download(source.into()));}}
                        });
                        if self.removing.as_deref()==Some(source) && installed{
                            ui.group(|ui|{
                                ui.strong(trf("Odinstalovat {}?", &[&(name)]));
                                ui.label(if ollama{tr("Model se odstraní z místní Ollamy i pro ostatní aplikace. Sdílené vrstvy zůstanou.")}else{tr("Odstraní se stažená složka tohoto modelu. Prostředí, adaptéry a výsledky zůstanou.")});
                                ui.horizontal(|ui|{
                                    if ui.button(tr("Zrušit")).clicked(){self.removing=None;}
                                    if ui.add_enabled(!busy&&!job,Button::new(tr("Ano, odinstalovat"))).clicked(){
                                        action=Some(Action::Remove(source.into(),ollama));self.removing=None;
                                    }
                                });
                            });
                        }
                        if m["extra"]==true{ui.small(tr("Vlastní model Ollamy · nároky na RAM a GPU nejsou známé"));}
                        else{
                            ui.label(format!("{} · {}",onzy::lang::mac(s(&m["mac"])),tr(s(&m["gpu"]))));
                            if local::memory()>0 && ram>local::memory(){
                                ui.colored_label(ui.visuals().warn_fg_color,trf("Tomuto počítači chybí {} GB do doporučené RAM.", &[&(ram-local::memory())]));
                            }
                            ui.weak(tr(s(&m["use"])));
                        }
                        if m["engine"]=="Adaptér" && m["ready"]!=true{ui.small(trf("Ke spuštění potřebujete Local/Runners/{}{}", &[&(local::slug(m)), &(std::env::consts::EXE_SUFFIX)]));}
                        });
                    });
                }
            });
        });
        if !open {
            self.removing = None;
        }
        self.open = open;
        let mut accounts_open = self.accounts;
        if (accounts_open
            || (self.setup
                && self.install.is_none()
                && self.last.is_none()
                && (Claude.installed() || Codex.installed())))
            && action.is_none()
            && !busy
            && !job
            && self
                .last
                .is_none_or(|t| t.elapsed() > Duration::from_secs(300))
            && std::env::var_os("ONZY_OFFLINE").is_none()
        {
            action = Some(Action::Profiles);
        }
        Window::new(tr("Účty a limity")).collapsible(false).default_pos(ctx.content_rect().center()-vec2(280.,240.)).open(&mut accounts_open).min_width(390.).default_width(530.).vscroll(true).show(ctx,|ui|{
            gui::control_spacing(ui);
            ui.weak(tr("Účet 1 sdílíte s Terminálem. Při vyčerpání 5 hodin nebo týdne dostane práci další dostupný profil stejného modelu."));
            if ui.button(tr("Free · spravovat modely Groq")).clicked(){self.free_catalog=true;}
            if busy{ui.spinner();if ui.button(tr("Zastavit")).clicked(){self.cancel()}}
            if !self.notice.is_empty(){ui.label(tr(&self.notice));}
            ui.add_enabled_ui(!busy&&!job,|ui|{
                if ui.button(tr("Obnovit limity")).clicked(){action=Some(Action::Profiles)}
                for (key,name,tool) in SERVICES.into_iter().take(2){
                    gui::surface(ui,|ui|{ui.heading(name);
                    if find(tool).is_none(){
                        if ui.button(tr("Nastavit službu")).clicked(){self.setup=true;self.install=Some(if key=="claude"{Claude}else{Codex});}
                        return;
                    }
                    let count=self.profiles.iter().filter(|(k,_,_)|*k==key).count().max(1);
                    for n in 0..count{
                        let st=self.profiles.iter().find(|(k,i,_)|*k==key&&*i==n).map(|r|&r.2);
                        ui.horizontal(|ui|{
                            ui.label(trf("Účet {}", &[&(n+1)]));
                            if let Some(st)=st {
                                if st.signed {ui.add(Label::new(RichText::new(st.plan.as_deref().unwrap_or(tr("Tarif neuveden"))).strong()).truncate());}
                                let width=(ui.available_width()-98.).max(20.);
                                ui.allocate_ui_with_layout(vec2(width,26.),Layout::left_to_right(Align::Center),|ui|{
                                    ui.add(Label::new(&st.label).truncate()).on_hover_text(&st.label);
                                });
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center),|ui|{
                                let signed=st.is_some_and(|x|x.signed);
                                if ui.add_sized([88.,26.],Button::new(if signed {tr("Odhlásit")}else{tr("Přihlásit")})).clicked(){
                                    if signed{self.confirm=Some((key,n))}else{action=Some(Action::Login(key,n,false,false))}
                                }
                            });
                        });
                        if let Some(st)=st{
                            for (label,used,reset,family) in &st.limits{let label=tr(label);
                                let time=chrono::DateTime::from_timestamp(*reset,0).map(|d|trf(" · obnova {}", &[&d.with_timezone(&chrono::Local).format(onzy::lang::current().date_time())])).unwrap_or_default();
                                let countdown=accounts::countdown(*reset,chrono::Utc::now().timestamp());
                                ui.add(ProgressBar::new(*used as f32/100.).text(format!("{label} {family} · {} · {countdown}{time}",accounts::percent(*used))));
                            }
                        }
                    }
                    if ui.button(trf("Přidat účet · {}", &[&(name)])).clicked(){action=Some(Action::Login(key,0,false,true))}
 });
                }
                for (key,name,tool) in SERVICES.into_iter().skip(2).take(2){
                    if find(tool).is_none(){continue}
                    gui::surface(ui,|ui|{
                        ui.horizontal(|ui|{
                            ui.heading(name);
                            ui.with_layout(Layout::right_to_left(Align::Center),|ui|{if ui.add_sized([88.,26.],Button::new(tr("Přihlásit"))).clicked(){action=Some(Action::Login(key,0,false,false))}});
                        });
                        let limits=self.profiles.iter().find(|(k,_,_)|*k==key).map(|(_,_,st)|st.limits.as_slice()).unwrap_or_default();
                        if limits.is_empty(){ui.weak(tr("Služba neposkytla stav kvóty."));}
                        for (title,p,reset,_) in limits{let title=tr(title);
                            ui.add(ProgressBar::new(*p as f32/100.).text(format!("{title} · {} · {}",accounts::percent(*p),accounts::countdown(*reset,chrono::Utc::now().timestamp()))));
                        }
                    });
                }
                if ui.button(tr("Odhlásit Gemini")).clicked(){self.confirm=Some(("gemini",0))}
                if let Some((key,n))=self.confirm{
                    ui.separator();ui.label(trf("Odhlásit {} · účet {}?", &[&(key), &(n+1)]));
                    ui.horizontal(|ui|{
                        if ui.button(tr("Ano, odhlásit")).clicked(){action=Some(Action::Login(key,n,true,false));self.confirm=None;}
                        if ui.button(tr("Zrušit")).clicked(){self.confirm=None;}
                    });
                }
            });
        });
        self.accounts = accounts_open;
        if self.setup {
            self.wizard(ctx, db, job, &mut action)
        }
        if !busy && let Some(a) = action {
            self.start(a, ctx, db);
        }
        done
    }

    fn wizard(&mut self, ctx: &Context, db: &Store, job: bool, action: &mut Option<Action>) {
        let busy = self.busy();
        let mut close = false;
        let modal=Modal::new(Id::new("tools_setup")).show(ctx,|ui|{
            gui::control_spacing(ui);
            ui.set_width(510.);
            ui.add_space(6.);
            if gui::modal_heading(ui,&format!("OnZy {}{}",env!("CARGO_PKG_VERSION"),tr(" · Nastavení služeb"))){ui.close(); return;}
            ui.label(tr("Vyberte si jen to, co chcete používat. K průvodci se můžete kdykoli vrátit v nastavení."));
            ui.add_space(6.);
            ScrollArea::vertical().max_height(ctx.content_rect().height()-210.).show(ui,|ui|{
            if let Some(c)=self.install {
                gui::surface(ui,|ui|{
                    ui.strong(trf("Nainstalovat {}?", &[&(tr(c.title()))]));
                    ui.label(if cfg!(windows){tr("OnZy spustí instalaci vybraného nástroje pomocí WinGet.")}else if c==Ollama {tr("OnZy stáhne balíček, ověří ho v macOS a uloží do ~/Applications. Při prvním spuštění můžete ponechat aplikaci v této složce.")}else{tr("OnZy stáhne a spustí oficiální instalační skript s právy vašeho uživatele. Může upravit nastavení Terminálu. Přihlášení je samostatný krok.")});
                    if let Some(source)=&self.resume {ui.label(trf("Po instalaci bude automaticky pokračovat stahování modelu {}.", &[&(source)]));}
                    ui.hyperlink(c.url());
                    ui.horizontal(|ui|{
                        if ui.button(tr("Zpět")).clicked(){self.install=None;self.resume=None;}
                        if ui.add_enabled(!busy&&!job,Button::new(tr("Stáhnout a nainstalovat"))).clicked(){
                            self.install=None;let resume=self.resume.take();if resume.is_some(){close=true;}
                            *action=Some(Action::Install(c,resume));
                        }
                    });
                });
            } else {
                for c in setup::ALL {
                    let installed=c.installed();
                    ui.push_id(c.tool(),|ui|gui::surface(ui,|ui|{
                        ui.horizontal(|ui|{
                            ui.allocate_ui_with_layout(vec2(104.,26.),Layout::left_to_right(Align::Center),|ui|{ui.set_width(104.);ui.strong(tr(c.title()));});
                            ui.weak(if installed{tr("Nainstalováno")}else{tr("Volitelné")});
                            ui.with_layout(Layout::right_to_left(Align::Center),|ui|{
                                ui.add_enabled_ui(!busy&&!job,|ui|{
                                    if !installed {
                                        if ui.button(tr("Nainstalovat…")).clicked(){self.install=Some(c);self.notice.clear();}
                                    }else if matches!(c,Claude|Codex){
                                        let key=if c==Claude{"claude"}else{"chatgpt"};
                                        if self.profiles.iter().any(|(s,_,st)|*s==key&&st.signed){
                                            ui.label(tr("Přihlášeno"));
                                        }else if ui.button(tr("Přihlásit")).clicked(){
                                            *action=Some(Action::Login(key,0,false,false));
                                        }
                                    }else{
                                        if c==Ollama && ui.button(tr("Spustit")).clicked(){*action=Some(Action::StartOllama)}
                                        if ui.button(tr("Katalog")).clicked(){self.open=true;self.catalog=true;self.group.clear();*action=Some(Action::Inventory);close=true;}
                                    }
                                });
                                ui.hyperlink_to(tr("Návod ↗"),c.help());
                            });
                        });
                        ui.weak(tr(c.description()));
                    }));
                    ui.add_space(4.);
                }
            }
            });
            if !self.notice.is_empty(){ui.label(tr(&self.notice));}
            ui.separator();
            ui.horizontal(|ui|{
                if busy{
                    ui.spinner();
                    if ui.button(tr("Zastavit")).clicked(){self.cancel()}
                    ui.with_layout(Layout::right_to_left(Align::Center),|ui|{
                        if ui.button(tr("Pokračovat na pozadí")).clicked(){close=true;}
                    });
                }
                else{
                    ui.weak(tr("Služby můžete doplnit i později."));
                    ui.with_layout(Layout::right_to_left(Align::Center),|ui|{
                        if ui.button(tr("Pokračovat do OnZy")).clicked(){close=true;}
                    });
                }
            });
        });
        if close || modal.should_close() {
            self.setup = false;
            self.install = None;
            self.resume = None;
            if let Err(e) = db.save("setup.json", &json!(true)) {
                self.notice = trf("Nastavení průvodce se nepodařilo uložit. {}", &[&(e)]);
            }
            ctx.request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn frame(
        panels: &mut Panels,
        db: &Store,
        ctx: &Context,
        events: Vec<eframe::egui::Event>,
    ) -> FullOutput {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1040., 640.))),
            events,
            ..Default::default()
        };
        ctx.run(input, |ctx| {
            if panels.setup {
                let mut action = None;
                panels.wizard(ctx, db, false, &mut action);
                assert!(action.is_none());
            }
        })
    }

    #[test]
    fn close_setup_during_download() -> onzy::Result<()> {
        let tmp = tempfile::tempdir()?;
        let db = Store::init(tmp.path().join("db"), None)?;
        let ctx = Context::default();
        let (_tx, rx) = mpsc::channel();
        let mut panels = Panels {
            setup: true,
            open: true,
            rx: Some(rx),
            notice: "Hugging Face · soubory modelu".into(),
            ..Default::default()
        };
        for _ in 0..3 {
            frame(&mut panels, &db, &ctx, vec![]);
        }
        let output = frame(&mut panels, &db, &ctx, vec![]);
        let pos = output
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                Shape::Text(t) if t.galley.text() == "×" => Some(t.pos + t.galley.size() * 0.5),
                _ => None,
            })
            .expect("Chybí zavírací křížek");
        assert!(pos.x > 520. && pos.x < 1040. && pos.y > 0. && pos.y < 320.);
        for pressed in [true, false] {
            frame(
                &mut panels,
                &db,
                &ctx,
                vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ],
            );
        }
        assert!(!panels.setup && panels.open && panels.busy());
        assert!(!panels.stop.load(Ordering::Relaxed));
        assert_eq!(db.load("setup.json", json!(false))?, json!(true));
        Ok(())
    }

    #[test]
    fn escape_dismisses_install_even_if_preferences_cannot_be_saved() -> onzy::Result<()> {
        let tmp = tempfile::tempdir()?;
        let path = tmp.path().join("file");
        std::fs::write(&path, "")?;
        let db = Store(path);
        let ctx = Context::default();
        let mut panels = Panels {
            setup: true,
            install: Some(Media),
            resume: Some("example".into()),
            ..Default::default()
        };
        frame(&mut panels, &db, &ctx, vec![]);
        frame(
            &mut panels,
            &db,
            &ctx,
            vec![Event::Key {
                key: Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
        );
        assert!(!panels.setup && panels.install.is_none() && panels.resume.is_none());
        assert!(!panels.notice.is_empty());
        Ok(())
    }
}
