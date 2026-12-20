use eframe::egui::*;
use onzy::{
    accounts,
    connectors::{self, Server, Update},
    interactive::Approval,
    store::Store,
};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc,
};

#[derive(Default)]
pub struct Panel {
    pub show: bool,
    pub setup: bool,
    pub catalog: bool,
    profile: usize,
    search: String,
    servers: Vec<Server>,
    selected: String,
    task: String,
    rx: Option<mpsc::Receiver<Update>>,
    stop: Arc<AtomicBool>,
    confirmation: Option<Approval>,
    notice: String,
}
impl Drop for Panel {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed)
    }
}
impl Panel {
    pub fn running(&self) -> bool {
        self.rx.is_some()
    }
    fn start(&mut self, db: &Store, ctx: &Context, ask: bool) {
        let db = db.clone();
        let ctx = ctx.clone();
        let profile = self.profile;
        let query = ask.then(|| (self.selected.clone(), self.task.clone()));
        self.notice = if ask {
            "Claude zpracovává zadání…"
        } else {
            "Načítám připojené služby… "
        }
        .into();
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        self.stop = Arc::default();
        let stop = self.stop.clone();
        std::thread::spawn(move || {
            let update = connectors::run(&db, profile, query, &tx, &stop)
                .unwrap_or_else(|e| Update::Error(e.to_string()));
            let _ = tx.send(update);
            ctx.request_repaint();
        });
    }
    pub fn poll(&mut self, ctx: &Context, preview: &mut String, open: &mut bool) {
        if let Some(rx) = &self.rx {
            ctx.request_repaint_after(std::time::Duration::from_millis(150));
            let update = match rx.try_recv() {
                Ok(value) => value,
                Err(mpsc::TryRecvError::Empty) => return,
                Err(_) => Update::Error("Spojení bylo ukončeno.".into()),
            };
            self.confirmation = None;
            match update {
                Update::Confirm(req) => {
                    self.confirmation = Some(req);
                    self.show = true;
                    *open = true;
                    return;
                }
                Update::Servers(mut servers) => {
                    servers.sort_by_key(|s| (s.status != "connected", s.name.to_lowercase()));
                    self.notice = if servers.is_empty() {
                        "Claude Code nevrátil žádné konektory. Zkontrolujte přihlášení a připojení služeb v Claude.".into()
                    } else {
                        format!(
                            "Připojeno {} z {}",
                            servers.iter().filter(|s| s.status == "connected").count(),
                            servers.len()
                        )
                    };
                    self.servers = servers;
                    if !self
                        .servers
                        .iter()
                        .any(|m| m.name == self.selected && m.status == "connected")
                    {
                        self.selected.clear()
                    }
                }
                Update::Answer(text) => {
                    self.notice.clear();
                    if !preview.is_empty() {
                        preview.push_str("\n\n")
                    }
                    preview.push_str(&text);
                    *open = true;
                }
                Update::Error(text) => self.notice = text,
            }
            self.rx = None;
        }
    }
    pub fn confirming(&self) -> bool {
        self.confirmation.is_some()
    }
    pub fn closed(&mut self) {
        self.confirmation = None;
        self.stop.store(true, Ordering::Relaxed)
    }
    pub fn ui(&mut self, ui: &mut Ui, db: &Store) {
        if let Some(req) = &self.confirmation {
            ui.heading("Povolit akci konektoru?");
            ui.label("Zkontrolujte službu, nástroj i předávané údaje. Akce může změnit data nebo odeslat zprávu.");
            ScrollArea::vertical()
                .id_salt("mcp-confirm")
                .max_height(280.)
                .show(ui, |ui| {
                    ui.monospace(&req.message);
                });
            let mut choice = None;
            ui.horizontal(|ui| {
                if ui.button("Zamítnout a zastavit").clicked() {
                    choice = Some(false)
                }
                if ui.button("Povolit jednou").clicked() {
                    choice = Some(true)
                }
            });
            if let Some(ok) = choice {
                let _ = req.reply.send(ok);
                self.confirmation = None;
            }
            return;
        }
        let busy = self.rx.is_some();
        ui.heading("Služby účtu Claude");
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(!busy, Button::new("Procházet katalog v OnZy"))
                .clicked()
            {
                self.catalog = true;
            }
            ui.hyperlink_to("Katalog ↗", "https://claude.ai/connectors");
            ui.hyperlink_to(
                "Připojit a spravovat služby ↗",
                "https://claude.ai/customize/connectors",
            );
        });
        if !onzy::setup::Component::Claude.installed() {
            if ui.button("Nastavit Claude Code").clicked() {
                self.setup = true;
            }
            return;
        }
        ui.weak("Připojte službu ve stejném účtu Claude a poté načtěte seznam. Claude Code použije nastavení účtu včetně jeho automatizací a může spustit místní servery MCP.");
        ui.separator();
        ui.horizontal(|ui| {
            ui.add_enabled_ui(!busy, |ui| {
                let old = self.profile;
                ComboBox::from_id_salt("connector-account")
                    .selected_text(format!("Claude · účet {}", self.profile + 1))
                    .show_ui(ui, |ui| {
                        for n in 0..accounts::count("claude") {
                            ui.selectable_value(
                                &mut self.profile,
                                n,
                                format!("Claude · účet {}", n + 1),
                            );
                        }
                    });
                if self.profile != old {
                    self.servers.clear();
                    self.selected.clear();
                    self.notice.clear();
                    self.task.clear();
                }
                if ui.button("Načíst konektory").clicked() {
                    self.start(db, ui.ctx(), false)
                }
            });
            if self.rx.is_some() {
                ui.spinner();
                if ui.button("Zastavit").clicked() {
                    self.closed()
                }
            }
        });
        if !self.notice.is_empty() {
            ui.label(&self.notice);
        }
        if self.servers.is_empty() {
            return;
        }
        ui.add_enabled_ui(self.rx.is_none(),|ui|{
 ui.add(TextEdit::singleline(&mut self.search).hint_text("Hledat službu nebo nástroj").desired_width(f32::INFINITY));
 let filter=self.search.trim().to_lowercase();
 ScrollArea::vertical().max_height(165.).id_salt("connector-list").show(ui,|ui|{
 for server in &self.servers{
 if !filter.is_empty()&&!server.name.to_lowercase().contains(&filter)&&!server.tools.iter().any(|t|t.to_lowercase().contains(&filter)){continue}
 let connected=server.status=="connected"&&!server.tools.is_empty();
 let state=match server.status.as_str(){
 "connected" if connected=>format!("{} nástrojů",server.tools.len()),
 "connected"=>"Bez nástrojů".into(),"disabled"=>"Vypnuto".into(),"needs-auth"=>"Vyžaduje přihlášení".into(),"pending"=>"Připojuje se".into(),_=>"Nedostupné".into()
 };
 ui.horizontal_wrapped(|ui|{
 if ui.add_enabled(connected,Button::selectable(self.selected==server.name,&server.name)).clicked(){self.selected=server.name.clone()}
 ui.weak(state);
 });
 }
 });
 if let Some(m)=self.servers.iter().find(|m|m.name==self.selected){
 ui.separator();
 ui.collapsing(format!("{} · nástroje",m.name),|ui|{ui.label(m.tools.join(" · "));});
 ui.add(TextEdit::multiline(&mut self.task).desired_rows(3).desired_width(f32::INFINITY).hint_text("Co má Claude v této službě udělat?"));
 ui.weak("Claude Sonnet obdrží zadání a výsledky volání. Každou akci služby potvrzujete. Odpověď se zobrazí v náhledu.");
 if ui.add_enabled(!self.task.trim().is_empty(),Button::new("Spustit přes Claude")).clicked(){self.start(db,ui.ctx(),true)}
 }
 });
    }
}
