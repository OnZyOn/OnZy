use eframe::egui::*;
use onzy::lang::{tr, trf};
use onzy::{
    accounts,
    connectors::{self, Action, Client, Extension, Server, Update},
    flow::{Phase, Span, Status, Trace},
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
    pub trace: Trace,
    waiting: Option<Span>,
    pub show: bool,
    pub setup: bool,
    pub catalog: bool,
    profile: usize,
    client: Client,
    extensions: Vec<Extension>,
    tab: usize,
    name: String,
    endpoint: String,
    web: bool,
    plugin: String,
    repo: String,
    ha: Option<String>,
    ha_token: String,
    ha_filter: String,
    tool: usize,
    intent: String,
    refresh: bool,
    loaded: bool,
    updated: Option<std::time::Instant>,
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
    fn start(&mut self, db: &Store, ctx: &Context, action: Action) {
        let db = db.clone();
        let ctx = ctx.clone();
        let profile = self.profile;
        let client = self.client;
        let tool = match &action {
            Action::Home(..) | Action::TestHome(..) => Some("Home Assistant"),
            Action::Github(..) => Some("GitHub"),
            Action::Call(..) => Some(tr("MCP · volání nástroje")),
            Action::Prepare(..) => Some(tr("MCP · příprava")),
            Action::Ask(..) => Some(tr("MCP · dotaz")),
            Action::Discover | Action::Apps | Action::Plugins | Action::Skills => None,
            Action::Plugin(..) | Action::TogglePlugin(..) => Some(tr("Plugin")),
            Action::Skill(..) => Some(tr("Dovednost")),
            _ => Some(tr("Konektor")),
        };
        let trace = if tool.is_some() {
            self.trace = Trace::start();
            self.trace.clone()
        } else {
            Trace::default()
        };
        self.notice = match action {
            Action::Ask(..) | Action::Call(..) | Action::Prepare(..) | Action::Github(..) => {
                tr("Zpracovávám požadavek…")
            }
            Action::Discover | Action::Apps | Action::Plugins | Action::Skills => {
                tr("Obnovuji seznam z nativního účtu…")
            }
            _ => tr("Čekám na potvrzení nebo přihlášení v prohlížeči…"),
        }
        .into();
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        self.stop = Arc::default();
        let stop = self.stop.clone();
        std::thread::spawn(move || {
            let request = tool.map(|name| trace.begin(Phase::Tool(name), &onzy::V::Null));
            let update = connectors::execute(client, profile, action, &db, &tx, &stop)
                .unwrap_or_else(|e| Update::Error(e.to_string()));
            let success = !matches!(update, Update::Error(_));
            if let Some(request) = request {
                if stop.load(Ordering::Relaxed) {
                    trace.finish(Status::Stopped);
                } else {
                    request.finish(success);
                    trace.finish(if success {
                        Status::Done
                    } else {
                        Status::Failed
                    });
                }
            }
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
                Err(_) => Update::Error(tr("Spojení bylo ukončeno.").into()),
            };
            self.confirmation = None;
            self.waiting = None;
            match update {
                Update::Confirm(req) => {
                    self.waiting = Some(
                        self.trace
                            .begin(Phase::Approval(tr("Konektor")), &onzy::V::Null),
                    );
                    self.confirmation = Some(req);
                    self.show = true;
                    *open = true;
                    return;
                }
                Update::Prepared(args) => {
                    self.task = args;
                    self.notice =
                        tr("Parametry jsou připravené. Před spuštěním je zkontrolujte.").into();
                }
                Update::Changed(message) => {
                    self.notice = message;
                    self.reset_selection();
                    self.refresh = true;
                }
                Update::Extensions(mut rows) => {
                    rows.sort_by_key(|r| (!r.enabled, r.name.to_lowercase()));
                    self.notice = trf(
                        "Dostupné {} z {}",
                        &[&(rows.iter().filter(|r| r.enabled).count()), &(rows.len())],
                    );
                    self.extensions = rows;
                    self.loaded = true;
                    self.updated = Some(std::time::Instant::now());
                }
                Update::Servers(mut servers) => {
                    self.loaded = true;
                    self.updated = Some(std::time::Instant::now());
                    servers.sort_by_key(|s| (s.status != "connected", s.name.to_lowercase()));
                    self.notice = if servers.is_empty() {
                        tr("Klient nevrátil žádné konektory. Ověřte přihlášení a připojení služeb.")
                            .into()
                    } else {
                        trf(
                            "Připojeno {} z {}",
                            &[
                                &(servers.iter().filter(|s| s.status == "connected").count()),
                                &(servers.len()),
                            ],
                        )
                    };
                    if self.client == Client::Codex && !self.selected.is_empty() {
                        let previous = self
                            .servers
                            .iter()
                            .find(|m| m.name == self.selected)
                            .and_then(|m| m.details.get(self.tool));
                        let current = servers
                            .iter()
                            .find(|m| m.name == self.selected)
                            .and_then(|m| m.details.get(self.tool));
                        if previous != current {
                            self.selected.clear();
                            self.task.clear();
                            self.intent.clear();
                        }
                    }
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
                Update::Error(text) => {
                    self.trace.finish(Status::Failed);
                    self.loaded = false;
                    self.notice = text;
                }
            }
            self.rx = None;
        }
    }
    pub fn confirming(&self) -> bool {
        self.confirmation.is_some()
    }
    pub fn closed(&mut self) {
        self.trace.finish(Status::Stopped);
        self.waiting = None;
        self.confirmation = None;
        self.stop.store(true, Ordering::Relaxed);
        self.rx = None;
        self.ha_token.clear();
        if self.loaded {
            self.refresh = true;
        }
    }
    fn reset_selection(&mut self) {
        self.selected.clear();
        self.task.clear();
        self.tool = 0;
        self.intent.clear();
        self.extensions.clear();
        self.servers.clear();
        self.updated = None;
        self.loaded = false;
    }
    fn reload(&mut self, db: &Store, ctx: &Context) {
        let act = match self.tab {
            1 => Action::Plugins,
            2 => Action::Skills,
            3 => Action::Apps,
            _ => Action::Discover,
        };
        self.refresh = false;
        self.start(db, ctx, act);
    }
    pub fn ui(&mut self, ui: &mut Ui, db: &Store) {
        if let Some(req) = &self.confirmation {
            ui.heading(tr("Povolit akci konektoru?"));
            ui.label(tr("Zkontrolujte službu, nástroj i předávané údaje. Akce může změnit data nebo odeslat zprávu."));
            ScrollArea::vertical()
                .id_salt("mcp-confirm")
                .max_height(280.)
                .show(ui, |ui| {
                    ui.monospace(&req.message);
                });
            let mut choice = None;
            ui.horizontal(|ui| {
                if ui.button(tr("Zamítnout a zastavit")).clicked() {
                    choice = Some(false)
                }
                if ui.button(tr("Povolit jednou")).clicked() {
                    choice = Some(true)
                }
            });
            if let Some(ok) = choice {
                if let Some(wait) = self.waiting.take() {
                    wait.finish(ok);
                }
                let _ = req.reply.send(ok);
                self.confirmation = None;
            }
            return;
        }
        let busy = self.running();
        let old = (self.client, self.profile, self.tab);
        ui.add_enabled_ui(!busy, |ui| {
            ui.horizontal_wrapped(|ui| {
                for client in [Client::Claude, Client::Codex] {
                    if ui
                        .selectable_value(&mut self.client, client, client.label())
                        .changed()
                    {
                        self.profile = 0;
                        self.tab = 0;
                    }
                }
                ComboBox::from_id_salt("connector-account")
                    .selected_text(trf("Účet {}", &[&(self.profile + 1)]))
                    .show_ui(ui, |ui| {
                        for i in 0..accounts::count(self.client.service()) {
                            ui.selectable_value(&mut self.profile, i, trf("Účet {}", &[&(i + 1)]));
                        }
                    });
            });
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(&mut self.tab, 0, tr("Konektory"));
                ui.selectable_value(&mut self.tab, 1, tr("Pluginy"));
                ui.selectable_value(&mut self.tab, 2, tr("Módy a dovednosti"));
                if self.client == Client::Codex {
                    ui.selectable_value(&mut self.tab, 3, "Aplikace");
                }
            });
        });
        if old != (self.client, self.profile, self.tab) {
            self.reset_selection();
            self.search.clear();
            self.notice.clear();
            self.refresh = false;
            self.name.clear();
            self.endpoint.clear();
            self.plugin.clear();
            self.web = false;
        }
        let claude = self.client == Client::Claude;
        ui.horizontal_wrapped(|ui| {
            if claude {
                if ui
                    .add_enabled(!busy, Button::new(tr("Katalog v OnZy")))
                    .clicked()
                {
                    self.catalog = true;
                }
                ui.hyperlink_to(
                    tr("Správa Claude ↗"),
                    "https://claude.ai/customize/connectors",
                );
            } else {
                ui.hyperlink_to(
                    tr("Správa aplikací ChatGPT ↗"),
                    "https://chatgpt.com/#settings/Connectors",
                );
                ui.hyperlink_to(tr("Katalog ↗"), "https://chatgpt.com/apps");
            }
        });
        if self.tab == 0 {
            if self.ha.is_none() {
                self.ha = Some(connectors::home::address(db));
            }
            ui.collapsing(tr("Home Assistant · místní síť"),|ui|{
                ui.add_enabled_ui(!self.running(),|ui|{
                    let url=self.ha.get_or_insert_default();
                    if ui.add(TextEdit::singleline(url).hint_text(tr("Základní adresa HA")).desired_width(f32::INFINITY)).changed(){
                        self.ha_token.clear();
                    }
                    if ui.button(tr("Uložit adresu a připravit MCP")).clicked(){
                        match connectors::home::save(db,url){
                            Ok(value)=>{
                                self.endpoint=format!("{value}/api/mcp");
                                self.name="homeassistant".into();
                                self.web=false;
                                self.notice=tr("Adresa uložena. V části Přidat a spravovat MCP zvolte Přidat.").into();
                            }
                            Err(e)=>self.notice=e.to_string()
                        }
                    }
                    ui.weak(tr("Přímé čtení je volitelné. Token z profilu HA se neukládá. Po zavření okna ho zadejte znovu."));
                    if url.starts_with("http://"){ui.label(tr("HTTP není šifrované. Použijte jen důvěryhodnou místní síť nebo HTTPS."));}
                    ui.add(TextEdit::singleline(&mut self.ha_token).password(true).hint_text(tr("Přístupový token HA")).desired_width(f32::INFINITY));
                    ui.add(TextEdit::singleline(&mut self.ha_filter).hint_text(tr("Filtr názvu nebo entity")).desired_width(f32::INFINITY));
                    if ui.add_enabled(!self.ha_token.is_empty(),Button::new(tr("Otestovat připojení"))).clicked(){
                        let action=Action::TestHome(url.clone(),self.ha_token.clone());
                        self.start(db,ui.ctx(),action);
                    }else if ui.add_enabled(!self.ha_token.is_empty(),Button::new(tr("Načíst stavy do náhledu"))).clicked(){
                        let action=Action::Home(url.clone(),self.ha_token.clone(),self.ha_filter.clone());
                        self.start(db,ui.ctx(),action);
                    }
                });
            });
            ui.collapsing(tr("GitHub CLI · přímé čtení"), |ui|{
                use connectors::Github;
                ui.weak(tr("Použije aktivní účet GitHub CLI v tomto počítači nezávisle na účtu asistenta. Výsledky se zobrazí jen v náhledu."));
                if onzy::provider::find("gh").is_none(){
                    ui.hyperlink_to(tr("Nainstalovat GitHub CLI ↗"),"https://cli.github.com/");
                }else{
                    ui.add_enabled_ui(!self.running(),|ui|{
                        ui.add(TextEdit::singleline(&mut self.repo).hint_text(tr("vlastník/repozitář")));
                        ui.horizontal_wrapped(|ui|{
                            for (label,kind) in [(tr("Otestovat připojení"),Github::Test),(tr("Moje repozitáře"),Github::Repositories),(tr("Otevřené issues"),Github::Issues),(tr("Pull requesty"),Github::PullRequests)]{
                                if ui.button(label).clicked(){self.start(db,ui.ctx(),Action::Github(kind,self.repo.clone()));}
                            }
                        });
                    });
                }
            });
        }
        use onzy::setup::Component;
        let component = if claude {
            Component::Claude
        } else {
            Component::Codex
        };
        if !component.installed() && !busy {
            ui.label(&self.notice);
            if ui.button(tr("Nastavit služby")).clicked() {
                self.setup = true;
            }
            return;
        }
        ui.weak(tr("Používá se vybraný nativní profil. Načtení může spustit jeho místní servery a pluginy. Webové služby se zobrazí podle oprávnění klienta."));

        ui.horizontal_wrapped(|ui| {
            if self.running() {
                ui.spinner();
                if ui.button(tr("Zastavit")).clicked() {
                    self.closed()
                }
            } else if ui
                .button(if self.loaded {
                    tr("Obnovit")
                } else {
                    tr("Načíst z účtu")
                })
                .clicked()
                || self.refresh
                || (self.loaded
                    && self.tab != 3
                    && self.selected.is_empty()
                    && self.updated.is_some_and(|t| t.elapsed().as_secs() >= 120))
            {
                self.reload(db, ui.ctx());
            }
            if self.tab == 0
                && !self.running()
                && ui.button(tr("Otestovat připojení MCP")).clicked()
            {
                self.reload(db, ui.ctx());
            }
            ui.label(&self.notice);
        });
        if self.loaded && self.tab != 3 && self.selected.is_empty() {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_secs(120));
        }
        let mut action = None;
        ui.add_enabled_ui(!self.running(), |ui| {
            action = self.controls(ui, claude);
        });
        if let Some(action) = action {
            self.start(db, ui.ctx(), action);
        }
    }

    fn controls(&mut self, ui: &mut Ui, claude: bool) -> Option<Action> {
        let mut action = None;
        if self.tab == 0 {
            ui.collapsing(tr("Přidat a spravovat MCP"),|ui|{
                    ui.horizontal_wrapped(|ui|{
                        if ui.button("Home Assistant").clicked(){
                            self.name="homeassistant".into();
                            self.endpoint=format!("{}/api/mcp",self.ha.as_deref().unwrap_or_default().trim_end_matches('/').trim_end_matches("/api/mcp"));
                            self.web=false;
                        }
                        if ui.button("GitHub").clicked(){
                            self.name="github".into();
                            self.endpoint="https://api.githubcopilot.com/mcp/".into();
                        }
                        ui.hyperlink_to(tr("Nastavení HA ↗"),"https://www.home-assistant.io/integrations/mcp_server/");
                    });
                    ui.add(TextEdit::singleline(&mut self.name).hint_text(tr("ID serveru MCP")).desired_width(f32::INFINITY));
                    ui.add(TextEdit::singleline(&mut self.endpoint).hint_text(tr("URL serveru bez tokenu")).desired_width(f32::INFINITY));
                    if claude{ ui.checkbox(&mut self.web,tr("Přidat jako webový konektor Claude.ai (veřejné HTTPS)")); }
                    ui.weak(tr("Pro domácí síť upravte adresu HA. Přihlášení probíhá přes klienta. Odebrání se týká místní konfigurace profilu, webové služby spravujte na webu."));
                    ui.horizontal_wrapped(|ui|{
                        let name=self.name.trim().to_owned();
                        if ui.button(tr("Přidat")).clicked(){action=Some(Action::Add(name.clone(),self.endpoint.trim().into(),self.web));}
                        if ui.button(tr("Přihlásit")).clicked(){action=Some(Action::Login(name.clone(),true));}
                        if ui.button(tr("Odhlásit")).clicked(){action=Some(Action::Login(name.clone(),false));}
                        if ui.button(tr("Odebrat")).clicked(){action=Some(Action::Remove(name));}
                    });
                });
        } else if self.tab == 1 {
            ui.horizontal_wrapped(|ui| {
                ui.add(TextEdit::singleline(&mut self.plugin).hint_text("plugin@marketplace"));
                if ui.button(tr("Nainstalovat")).clicked() {
                    action = Some(Action::Plugin(self.plugin.trim().into(), true));
                }
            });
        } else if self.tab == 2 {
            ui.weak(if claude {tr("Příkazy dostupné v Claude Code. Jejich dostupnost řídí profil a nainstalované pluginy.")}else{tr("Zapnutí nebo vypnutí dovednosti změní nastavení profilu Codex.")});
        } else {
            ui.weak(tr("Připojení spravujte v ChatGPT. Nástroje zpřístupněné pro Codex najdete na kartě Konektory."));
        }
        if self.servers.is_empty() && self.extensions.is_empty() {
            return action;
        }
        ui.add(
            TextEdit::singleline(&mut self.search)
                .hint_text(tr("Hledat službu, nástroj nebo plugin"))
                .desired_width(f32::INFINITY),
        );
        let filter = self.search.trim().to_lowercase();
        ScrollArea::vertical()
            .max_height(190.)
            .id_salt("connector-list")
            .show(ui, |ui| {
                if self.tab == 3 {
                    let visible = self
                        .extensions
                        .iter()
                        .filter(|item| {
                            filter.is_empty() || item.name.to_lowercase().contains(&filter)
                        })
                        .collect::<Vec<_>>();
                    ScrollArea::vertical()
                        .id_salt("app-rows")
                        .max_height(180.)
                        .show_rows(
                            ui,
                            ui.text_style_height(&TextStyle::Body),
                            visible.len(),
                            |ui, range| {
                                for &item in &visible[range] {
                                    ui.horizontal(|ui| {
                                        ui.weak(if item.enabled {
                                            tr("Aktivní")
                                        } else {
                                            tr("Katalog")
                                        });
                                        ui.add(Label::new(&item.name).truncate());
                                    });
                                }
                            },
                        );
                    return;
                }
                for item in &self.extensions {
                    if !filter.is_empty() && !item.name.to_lowercase().contains(&filter) {
                        continue;
                    }
                    ui.horizontal_wrapped(|ui| {
                        ui.label(&item.name);
                        ui.weak(if item.enabled {
                            tr("Aktivní")
                        } else {
                            tr("Neaktivní")
                        });
                        if claude
                            && item.kind == "Plugin"
                            && ui
                                .small_button(if item.enabled {
                                    tr("Vypnout")
                                } else {
                                    tr("Zapnout")
                                })
                                .clicked()
                        {
                            action = Some(Action::TogglePlugin(item.name.clone(), !item.enabled));
                        }
                        if item.kind == "Plugin" && ui.small_button(tr("Odebrat")).clicked() {
                            action = Some(Action::Plugin(item.name.clone(), false));
                        }
                        if let Some(path) = &item.path
                            && ui
                                .small_button(if item.enabled {
                                    tr("Vypnout")
                                } else {
                                    tr("Zapnout")
                                })
                                .clicked()
                        {
                            action = Some(Action::Skill(path.clone(), !item.enabled));
                        }
                    });
                }
                for server in &self.servers {
                    if !server.name.to_lowercase().contains(&filter)
                        && !server
                            .tools
                            .iter()
                            .any(|t| t.to_lowercase().contains(&filter))
                    {
                        continue;
                    }
                    let connected = server.status == "connected" && !server.tools.is_empty();
                    let state = match server.status.as_str() {
                        "connected" if connected => trf("{} nástrojů", &[&(server.tools.len())]),
                        "connected" => tr("Bez nástrojů").into(),
                        "disabled" => tr("Vypnuto").into(),
                        "needs-auth" => tr("Vyžaduje přihlášení").into(),
                        "pending" => tr("Připojuje se").into(),
                        _ => tr("Nedostupné").into(),
                    };
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .add_enabled(
                                connected,
                                Button::selectable(self.selected == server.name, &server.name),
                            )
                            .clicked()
                        {
                            if self.selected == server.name {
                                self.selected.clear()
                            } else {
                                self.selected = server.name.clone()
                            }
                            self.tool = 0;
                            self.intent.clear();
                            self.task = if claude { String::new() } else { "{}".into() };
                        }
                        ui.weak(state);
                        if !connected {
                            ui.weak(server.advice());
                        }
                        if ui
                            .small_button("ID")
                            .on_hover_text(tr("Vyplnit ID ve správě MCP"))
                            .clicked()
                        {
                            self.name = server
                                .details
                                .first()
                                .map_or_else(|| server.name.clone(), |t| t.server.clone());
                        }
                    });
                }
            });
        if let Some(server) = self
            .servers
            .iter()
            .find(|m| m.name == self.selected && m.status == "connected")
        {
            ui.separator();
            if claude {
                ui.collapsing(trf("{} · nástroje", &[&(server.name)]), |ui| {
                    ui.label(server.tools.join(" · "));
                });
                ui.add(
                    TextEdit::multiline(&mut self.task)
                        .desired_rows(3)
                        .desired_width(f32::INFINITY)
                        .hint_text(tr("Co má Claude v této službě udělat?")),
                );
                ui.weak(tr(
                    "Claude Sonnet obdrží zadání a výsledky. Každou akci služby potvrzujete.",
                ));
                if ui
                    .add_enabled(
                        !self.task.trim().is_empty(),
                        Button::new(tr("Spustit přes Claude")),
                    )
                    .clicked()
                {
                    action = Some(Action::Ask(self.selected.clone(), self.task.clone()));
                }
            } else {
                ui.label(&server.name);
                if !server.details.is_empty() {
                    self.tool = self.tool.min(server.details.len() - 1);
                    let old = self.tool;
                    ComboBox::from_id_salt("mcp-tool")
                        .selected_text(&server.details[self.tool].id)
                        .show_ui(ui, |ui| {
                            for (i, t) in server.details.iter().enumerate() {
                                ui.selectable_value(&mut self.tool, i, &t.id);
                            }
                        });
                    if old != self.tool {
                        self.task = "{}".into();
                        self.intent.clear();
                    }
                    let tool = &server.details[self.tool];
                    ui.collapsing(tr("Popis a parametry nástroje"), |ui| {
                        ui.label(&tool.description);
                        ui.monospace(format!("{:#}", tool.schema));
                    });
                    ui.add(
                        TextEdit::multiline(&mut self.intent)
                            .desired_rows(2)
                            .desired_width(f32::INFINITY)
                            .hint_text(tr("Popište, co má nástroj udělat")),
                    );
                    if ui
                        .add_enabled(
                            !self.intent.trim().is_empty(),
                            Button::new(tr("Připravit parametry přes ChatGPT")),
                        )
                        .on_hover_text(tr(
                            "Odešle zadání a popis nástroje vybranému účtu. Čerpá limit.",
                        ))
                        .clicked()
                    {
                        action = Some(Action::Prepare(tool.clone(), self.intent.clone()));
                    }
                    ui.label(tr("Parametry JSON · přímé volání přes Codex"));
                    ui.add(
                        TextEdit::multiline(&mut self.task)
                            .desired_rows(3)
                            .desired_width(f32::INFINITY),
                    );
                    if ui.button(tr("Zkontrolovat a spustit")).clicked() {
                        match serde_json::from_str::<onzy::V>(&self.task) {
                            Ok(args) if args.is_object() => {
                                action = Some(Action::Call(tool.clone(), args))
                            }
                            _ => self.notice = tr("Zadejte platný objekt JSON.").into(),
                        }
                    }
                }
            }
        }
        action
    }
}
