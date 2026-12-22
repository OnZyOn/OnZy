//! Narrow projections for a paired phone. Never serialize the profile, stored
//! provider configs, filesystem paths, pending approvals or workspace handles.
use super::*;
use onzy::flow::{Phase, Status};
use phone::Operation;
use std::collections::VecDeque;

type Reply = (u16, V);
fn error(code: u16, msg: &str) -> Reply {
    (code, json!({"error":tr(msg)}))
}

#[derive(Default)]
pub(super) struct Mobile {
    // Bounded replay protection for responses lost while roaming between networks.
    accepted: VecDeque<(String, String)>,
}

fn palette(provider: &str, name: &str) -> String {
    let group = match provider {
        "claude" => 0,
        "chatgpt" => 1,
        "local" => 3,
        _ => 2,
    };
    let c = orbit::color_for(group, name, true);
    format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b())
}
fn trace(view: flow::Snapshot) -> V {
    let events = view
        .steps
        .iter()
        .map(|step| {
            let model = step.model.as_ref();
            let kind = match step.phase {
                _ if step.script.is_some()=>"script",
                Phase::Plan => "plan",
                Phase::Review => "review",
                Phase::Work(..) => "work",
                Phase::Tool(..) => "tool",
                Phase::Independent => "independent",
                Phase::Approval(..) | Phase::Delay => "waiting",
                _ => "answer",
            };
            let status = match step.status {
                Status::Done => "done",
                Status::Stopped => "cancelled",
                Status::Failed => "failed",
                Status::Running => "running",
                Status::Skipped => "skipped",
                Status::Pending => "waiting",
            };
            json!({"id":step.id,"state":status,"kind":kind,"title":step.phase.label(),
            "name":step.script.as_deref().or_else(||model.map(|m|classic::model_label(&m.name,false,||&m.name))),
            "color":if step.script.is_some(){Some("#ffd633".to_owned())}else{model.map(|m|palette(&m.provider,&m.name))},
            "batch":step.batch,"after":step.after,"number":step.phase.number(),
            "start":step.start.as_millis(),"end":step.end.map(|d|d.as_millis())})
        })
        .collect::<Vec<_>>();
    json!({"leader":view.leader.as_ref().map(|m|classic::model_label(&m.name,false,||&m.name)),
        "color":view.leader.as_ref().map(|m|palette(&m.provider,&m.name)),
        "seconds":view.elapsed().as_secs(),"events":events,"running":view.status==Status::Running})
}

impl App {
    fn mobile_models(&self, cfg: &V) -> Vec<V> {
        let local = self
            .panels
            .models
            .iter()
            .filter(|m| {
                m["installed"] == true
                    && m["ready"] == true
                    && m["engine"] == "Ollama"
                    && engine::permitted(cfg, "local")
            })
            .map(|m| s(&m["source"]).to_owned())
            .collect::<Vec<_>>();
        let leader = engine::reviewer(cfg, false, false, &local);
        let live = live_models();
        let mut rows = vec![];
        let mut add = |provider: &str, name: &str| {
            let totals = self.totals.get(name).copied().unwrap_or_default();
            let pending = live.tokens.get(name).copied().unwrap_or(0);
            let label = classic::model_label(name, provider == "local", || {
                self.panels
                    .models
                    .iter()
                    .find(|m| m["source"] == name)
                    .map_or(name, |m| s(&m["name"]))
            });
            let specialty =
                (provider == "claude").then(|| tr(routing::model_specialty(provider, name)));
            rows.push(json!({"provider":provider,"id":name,"label":label,"color":palette(provider,name),"specialty":specialty,
                "leader":leader.as_ref().is_some_and(|m|m["provider"]==provider&&m["model"]==name),
                "selected":engine::selected(cfg,provider,name),"held":cfg["_held"][provider][name],
                "active":live.active.contains(name),"tokens":totals[0].saturating_add(pending),"estimate":pending>0,
                "monthly":totals[1].saturating_add(pending)}));
        };
        for (key, _) in engine::MODEL_GROUPS {
            if key == "gemini" {
                for m in online::selected(cfg) {
                    add("groq", m.id)
                }
            }
            for name in engine::names_for(cfg, key) {
                add(key, name)
            }
        }
        for name in &local {
            add("local", name)
        }
        rows
    }

    fn mobile_state(&self, selected: &str) -> V {
        let cfg = self.runtime_settings();
        let mut data = phone::state(
            &self.runs,
            selected,
            self.remote.as_ref(),
            &cfg,
            self.rx.is_some() || self.panels.busy(),
        );
        for t in data["threads"].as_array_mut().into_iter().flatten() {
            t["folder"] = json!(group(&self.folders, s(&t["id"])));
        }
        data["folder"] = json!(group(&self.folders, selected));
        data["folders"] = json!(
            list(&self.folders)
                .iter()
                .map(|f| json!({"id":f["id"],"name":f["name"]}))
                .collect::<Vec<_>>()
        );
        data["models"] = json!(self.mobile_models(&cfg));
        data["priority"] = cfg["priority"].clone();
        data["motion"] = json!(cfg["reduceMotion"] != true);
        data["limits"]=json!(self.panels.profiles.iter()
            .filter(|(k,_,v)|v.signed&&engine::permitted(&cfg,k)&&!v.limits.is_empty())
            .map(|(key,n,profile)|json!({"provider":key,"index":n,"plan":profile.plan,
                "windows":profile.limits.iter().map(|(window,used,reset,family)|json!({"label":tr(window),"used":used,"reset":reset,"family":family})).collect::<Vec<_>>() })).collect::<Vec<_>>());
        if let Some(view) = self.classic.flow.trace.snapshot() {
            data["flow"] = trace(view);
        }
        data
    }

    fn mobile_prompts(&self) -> V {
        static TEMPLATES: std::sync::OnceLock<V> = std::sync::OnceLock::new();
        let templates = TEMPLATES.get_or_init(|| {
            serde_json::from_str(include_str!("../templates.json")).expect("templates")
        });
        let mut prompts = vec![];
        for p in list(&self.prompts) {
            let text = s(&p["text"]);
            prompts.push(json!({"group":tr("Moje"),"title":text.lines().next().unwrap_or_default().chars().take(80).collect::<String>(),"text":text}));
        }
        for group in ["Psaní", "Kód", "Rozhodování"] {
            for p in list(&templates[group]) {
                prompts.push(json!({"group":tr(group),"title":tr(s(&p["title"])),"text":tr(s(&p["text"])),"hint":tr(s(&p["hint"]))}));
            }
        }
        let custom = onzy::scripts::load(&self.db).unwrap_or_default();
        let scripts = custom
            .iter()
            .rev()
            .map(|p| (&*p.name, &*p.context))
            .chain(onzy::scripts::OPS.iter().map(|op| (op.key, tr(op.context))))
            .map(|(key, hint)| json!({"title":format!("/{key}"),"hint":hint}))
            .collect::<Vec<_>>();
        json!({"prompts":prompts,"scripts":scripts})
    }

    fn mobile_options(&mut self, data: V) -> Reply {
        let mut next = self.settings.clone();
        if matches!(s(&data["priority"]), "claude" | "chatgpt") {
            next["priority"] = data["priority"].clone();
        } else {
            let provider = s(&data["provider"]);
            let name = s(&data["id"]);
            let Some(desired) = data["selected"].as_bool() else {
                return error(400, "Úloha není dostupná.");
            };
            let cfg = self.runtime_settings();
            if data["effort"] != cfg["effort"]
                || !self
                    .mobile_models(&cfg)
                    .iter()
                    .any(|m| m["provider"] == provider && m["id"] == name)
            {
                return error(409, "Výběr se změnil na počítači. Zkuste to znovu.");
            }
            if desired
                && matches!(provider, "claude" | "chatgpt" | "copilot")
                && data["confirm"] != true
            {
                return error(409, "Tento model může čerpat předplatné.");
            }
            if engine::selected(&next, provider, name) != desired {
                engine::toggle_model(&mut next, provider, name);
            }
        }
        if self.db.save("settings.json", &next).is_err() {
            return error(500, "Režim se nepodařilo uložit.");
        }
        self.settings = next;
        self.classic.confirm_model = None;
        (200, json!({"ok":true}))
    }

    fn known_folder(&self, folder: &str) -> bool {
        folder.is_empty() || list(&self.folders).iter().any(|f| f["id"] == folder)
    }
    fn mobile_bible(&mut self, data: V) -> Reply {
        let Some(folder) = data["folder"].as_str() else {
            return error(400, "Úloha není dostupná.");
        };
        if !self.known_folder(folder) {
            return error(404, "Složka už neexistuje.");
        }
        let before = reliability::bible(&self.folders, &self.settings, folder);
        if let Some(text) = data["text"].as_str() {
            if data["before"] != before {
                return error(409, "Pravidla se mezitím změnila. Načtěte je znovu.");
            }
            let rules = text
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .collect::<Vec<_>>()
                .join("\n");
            if let Err(e) = reliability::save_bible(
                &self.db,
                &mut self.folders,
                &mut self.settings,
                folder,
                &rules,
            ) {
                return error(400, &e.to_string());
            }
        }
        let mut reply = json!({"text":reliability::bible(&self.folders,&self.settings,folder),"limit":reliability::RULES_LIMIT});
        let selected = s(&data["thread"]);
        if !selected.is_empty()
            && folder == group(&self.folders, selected)
            && data.get("text").is_none()
        {
            reply["context"] =
                phone::context(&self.runs, selected, self.remote.as_ref(), &self.settings);
        }
        (200, reply)
    }

    fn mobile_send(&mut self, ctx: &Context, data: V) -> Reply {
        let t = s(&data["thread"]);
        let raw = s(&data["text"]);
        let text = if raw.trim_start().starts_with('/') {
            raw.trim_start()
        } else {
            raw.trim()
        };
        let request = s(&data["request"]);
        if !request.is_empty() {
            if uuid::Uuid::parse_str(request).is_err() {
                return error(400, "Úloha není dostupná.");
            }
            if let Some((_, thread)) = self.mobile.accepted.iter().find(|(k, _)| k == request) {
                return (200, json!({"thread":thread}));
            }
        }
        if self.rx.is_some() || self.panels.busy() {
            return error(409, "Na počítači běží úkol.");
        }
        if text.is_empty()
            || text.chars().count() > 12000
            || list(&self.settings["archived"]).iter().any(|a| a == t)
            || (!t.is_empty() && !self.runs.iter().any(|r| thread(r) == t && !web(r)))
        {
            return error(409, "Úloha není dostupná.");
        }
        let folder = if t.is_empty() {
            s(&data["folder"])
        } else {
            group(&self.folders, t)
        };
        if !self.known_folder(folder) || data["folder"].as_str().is_some_and(|f| f != folder) {
            return error(409, "Výběr se změnil na počítači. Zkuste to znovu.");
        }
        let mut cfg = self.runtime_settings();
        if data.get("effort").is_some() && data["effort"] != cfg["effort"] {
            return error(409, "Výběr se změnil na počítači. Zkuste to znovu.");
        }
        reliability::bind_bible(&mut cfg, &self.folders, folder, data["skip"] == true);
        let natural = s(&cfg["_rules"]).is_empty();
        let scripted = onzy::scripts::accepts(text, natural)
            || natural && onzy::scripts::accepts_batch(&self.db, text);
        if !scripted && routing::creates_project(text) {
            return error(
                409,
                "Pro vytvoření projektu připojte cílovou složku na počítači.",
            );
        }
        if !scripted
            && !self
                .mobile_models(&cfg)
                .iter()
                .any(|m| m["selected"] == true && m["held"].is_null())
        {
            return error(409, &engine::no_model_message(&cfg, false));
        }
        let thread_id = if t.is_empty() { id() } else { t.to_owned() };
        let parallel = data["parallel"] == true;
        cfg["parallel"] = json!(parallel);
        if t.is_empty() && !folder.is_empty() {
            let mut next = self.folders.clone();
            let Some(f) = next
                .as_array_mut()
                .and_then(|fs| fs.iter_mut().find(|f| f["id"] == folder))
            else {
                return error(409, "Složka už neexistuje.");
            };
            if !f["threads"].is_array() {
                f["threads"] = json!([])
            }
            f["threads"].as_array_mut().unwrap().push(json!(thread_id));
            if self.db.save("slozky.json", &next).is_err() {
                return error(500, "Režim se nepodařilo uložit.");
            }
            self.folders = next;
        }
        let job = Job {
            trace: self.classic.flow.start(),
            thread: thread_id.clone(),
            settings: cfg,
            task: text.to_owned(),
            context: if scripted || parallel {
                String::new()
            } else {
                onzy::store::context_for(
                    &self.runs,
                    list(&self.settings["archived"]),
                    &V::Null,
                    (&thread_id, text),
                    "",
                    false,
                    None,
                )
            },
            ..Default::default()
        };
        if !request.is_empty() {
            self.mobile
                .accepted
                .push_back((request.to_owned(), thread_id.clone()));
            if self.mobile.accepted.len() > 128 {
                self.mobile.accepted.pop_front();
            }
        }
        self.remote = Some(json!({"id":id(),"thread":thread_id,"task":job.task,"state":"running"}));
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        self.stop = Arc::default();
        let stop = self.stop.clone();
        let db = self.db.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = job.execute(&db, &stop, |p| {
                let _ = tx.send(Event::Progress(p));
                ctx.request_repaint();
            });
            let _ = tx.send(Event::Done(result.map_err(|e| e.to_string())));
            ctx.request_repaint();
        });
        (200, json!({"thread":thread_id}))
    }

    pub(super) fn receive_phone(&mut self, ctx: &Context) {
        if self.phone.as_ref().is_some_and(phone::Phone::revoked) {
            self.phone = None;
        }
        while let Some(msg) = self.phone.as_ref().and_then(phone::Phone::next) {
            let response = match msg.operation {
                Operation::State(t) => (200, self.mobile_state(&t)),
                Operation::Effort(level) => {
                    let result = phone::set_effort(&self.db, &mut self.settings, &level);
                    if result.0 == 200 {
                        self.classic.confirm_model = None
                    }
                    result
                }
                Operation::Prompts => (200, self.mobile_prompts()),
                Operation::Options(data) => self.mobile_options(data),
                Operation::Bible(data) => self.mobile_bible(data),
                Operation::Send(data) => self.mobile_send(ctx, data),
                Operation::Stop(run) if self.remote.as_ref().is_some_and(|r| r["id"] == run) => {
                    self.stop.store(true, Ordering::Relaxed);
                    (200, json!({"ok":true}))
                }
                _ => error(409, "Úloha není dostupná."),
            };
            let _ = msg.reply.send(response);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> onzy::Result<(App, tempfile::TempDir)> {
        let d = tempfile::tempdir()?;
        let mut a = App::new(Store::init(d.path().into(), None)?)?;
        a.settings = json!({"effort":"Medium","language":"en","priority":"claude","secret":"private-account","unfiledRules":"private-rule"});
        a.prompts = json!([{"text":"private-prompt"}]);
        a.folders = json!([{"id":"folder1","name":"OnZy","rules":"Přehledně a stručně.","threads":["t1"],"path":"private-folder"}]);
        a.runs = vec![
            json!({"id":"t1","task":"OnZy · návrh aplikace","result":"**OnZy**\n\n- Claude\n- ChatGPT\n- Local","state":"done"}),
            json!({"id":"t2","task":"Preview the new mobile interface","state":"done","result":"Ready."}),
            json!({"id":"web","task":"private-web","skill":"playwright"}),
        ];
        a.panels.profiles = vec![
            (
                "claude",
                1,
                accounts::Status {
                    signed: true,
                    plan: Some("Pro".into()),
                    label: "private-account".into(),
                    limits: vec![(
                        "5 h".into(),
                        24.0,
                        chrono::Utc::now().timestamp() + 3200,
                        String::new(),
                    )],
                    ..Default::default()
                },
            ),
            (
                "chatgpt",
                1,
                accounts::Status {
                    signed: true,
                    models: vec!["gpt-6.3-astra".into()],
                    ..Default::default()
                },
            ),
            (
                "gemini",
                1,
                accounts::Status {
                    signed: true,
                    models: vec!["gemini-4-hydrogen-medium".into()],
                    ..Default::default()
                },
            ),
        ];
        a.panels.models = vec![
            json!({"installed":true,"ready":true,"engine":"Ollama","source":"gemma4:e4b","name":"Gemma 4 E4B"}),
            json!({"installed":false,"engine":"Ollama","source":"not-installed"}),
        ];
        a.totals.insert("opus".into(), [1399, 23454]);
        Ok((a, d))
    }
    #[test]
    fn phone_claude_versions_keep_family_keys_and_effort() -> onzy::Result<()> {
        let (mut app, _d) = fixture()?;
        for (effort, leader) in [("Medium", "sonnet"), ("High", "opus")] {
            app.settings["effort"] = json!(effort);
            let rows = app.mobile_models(&app.runtime_settings());
            for (id, label) in [("opus", "Opus 5.6"), ("sonnet", "Sonnet 5.6")] {
                let row = rows
                    .iter()
                    .find(|r| r["provider"] == "claude" && r["id"] == id)
                    .unwrap();
                assert_eq!(row["label"], label);
                assert_eq!(row["leader"], id == leader);
                assert_eq!(row["selected"], id == "sonnet" || effort == "High");
            }
        }
        Ok(())
    }

    #[test]
    fn phone_bible_points_respect_selected_visible_chat() -> onzy::Result<()> {
        let (mut a, _d) = fixture()?;
        a.settings["acrossFolders"] = json!(true);
        a.runs
            .push(json!({"thread":"t1","state":"done","task":"secret","modelCheck":true}));
        a.runs
            .push(json!({"thread":"t1","state":"failed","task":"failed"}));
        a.runs.push(json!({"thread":"t1","state":"done","task":"last","result":"ok","folder":"private-directory","proposals":[{"path":"private-project-file"}]}));
        let read = json!({"folder":"folder1","thread":"t1"});
        let response = a.mobile_bible(read.clone()).1;
        let items = list(&response["context"]);
        assert_eq!(items.len(), 2);
        assert_eq!(items[1], json!({"task":"last","answer":"ok"}));
        assert!(!response.to_string().contains("private-"));
        assert!(a.mobile_bible(json!({"folder":"","thread":"t1"})).1["context"].is_null());
        a.settings["archived"] = json!(["t1"]);
        assert!(list(&a.mobile_bible(read).1["context"]).is_empty());
        Ok(())
    }

    #[test]
    fn phone_private_fields_and_optimistic_edits() -> onzy::Result<()> {
        let (mut a, _d) = fixture()?;
        let data = a.mobile_state("t1");
        assert!(!data.to_string().contains("private-"));
        assert!(!data.to_string().contains("not-installed"));
        assert_eq!(data["folder"], "folder1");
        assert_eq!(list(&a.mobile_prompts()["prompts"]).len(), 10);
        assert!(a.mobile_prompts().to_string().contains("private-prompt"));
        let old = a.mobile_bible(json!({"folder":"folder1"})).1;
        assert_eq!(
            a.mobile_bible(json!({"folder":"folder1","before":old["text"],"text":" A\n\nB "}))
                .0,
            200
        );
        assert_eq!(
            a.mobile_bible(json!({"folder":"folder1","before":old["text"],"text":"old"}))
                .0,
            409
        );
        assert_eq!(
            a.mobile_bible(json!({"folder":"missing","before":"","text":"new"}))
                .0,
            404
        );
        assert_eq!(
            a.mobile_bible(json!({"folder":"folder1"})).1["text"],
            "A\nB"
        );
        assert_eq!(
            a.mobile_bible(json!({"folder":""})).1["text"],
            "private-rule"
        );
        assert_eq!(a.mobile_options(json!({"priority":"chatgpt"})).0, 200);
        assert_eq!(a.settings["priority"], "chatgpt");
        let mut options =
            json!({"provider":"local","id":"not-installed","effort":"Medium","selected":false});
        assert_eq!(a.mobile_options(options.clone()).0, 409);
        options["id"] = json!("gemma4:e4b");
        assert_eq!(a.mobile_options(options.clone()).0, 200);
        assert_eq!(a.mobile_options(options.clone()).0, 200);
        assert!(!engine::selected(&a.settings, "local", "gemma4:e4b"));
        assert_eq!(phone::set_effort(&a.db, &mut a.settings, "Custom").0, 200);
        assert_eq!(a.mobile_options(options).0, 409);
        let mut paid = json!({"provider":"claude","id":"opus","effort":"Custom","selected":true});
        assert_eq!(a.mobile_options(paid.clone()).0, 409);
        paid["confirm"] = json!(true);
        assert_eq!(a.mobile_options(paid).0, 200);
        assert_eq!(
            a.db.load("settings.json", json!({}))?["effortModels"]["Custom"]["claude"]["opus"],
            true
        );
        let ctx = Context::default();
        for bad in [
            json!({"thread":"web","text":"ignored"}),
            json!({"folder":"missing","text":"ignored"}),
            json!({"thread":"t1","folder":"","text":"ignored"}),
        ] {
            assert_eq!(a.mobile_send(&ctx, bad).0, 409)
        }
        let request = id();
        a.mobile
            .accepted
            .push_back((request.clone(), "t1".to_string()));
        assert_eq!(
            a.mobile_send(&ctx, json!({"request":request,"text":"retry"}))
                .1["thread"],
            "t1"
        );
        assert!(a.rx.is_none());
        Ok(())
    }

    #[test]
    #[ignore = "Browser checks require Node.js and Playwright installed locally"]
    fn phone_browser() -> onzy::Result<()> {
        use std::{
            io::Write,
            process::{Command, Stdio},
            time::{Duration, Instant},
        };
        assert!(std::env::var_os("ONZY_OFFLINE").is_some());
        let (mut a, _d) = fixture()?;
        let lang = std::env::var("ONZY_TEST_LANGUAGE").unwrap_or_else(|_| "en".into());
        onzy::lang::select(onzy::lang::Language::from_code(&lang).unwrap());
        a.prompts[0]["text"] = json!(tr("Shrnout"));
        a.runs[1]["task"] = json!(tr("Napsat e-mail"));
        let (p, url) = phone::Phone::browser_fixture(&a.db)?;
        a.phone = Some(p);
        let trace = a.classic.flow.start();
        trace
            .begin(Phase::Plan, &json!({"provider":"claude","model":"opus"}))
            .finish(true);
        let _spans = [
            ("chatgpt", "gpt-6.3-astra"),
            ("gemini", "gemini-4-hydrogen-medium"),
            ("local", "gemma4:e4b"),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, (key, name))| {
            trace.begin(
                Phase::Work(i + 1, "Analýza"),
                &json!({"provider":key,"model":name}),
            )
        })
        .collect::<Vec<_>>();
        trace.script("words").finish(true);
        let _active_script = trace.script("sum");
        let mut script = Command::new("node")
            .arg("scripts/test-phone.cjs")
            .stdin(Stdio::piped())
            .spawn()?;
        script.stdin.take().unwrap().write_all(url.as_bytes())?;
        let ctx = Context::default();
        let now = Instant::now();
        loop {
            if let Some(result) = script.try_wait()? {
                assert!(result.success());
                break;
            }
            if now.elapsed().as_secs() > 120 {
                let _ = script.kill();
                let _ = script.wait();
                return Err("Browser timeout".into());
            }
            a.receive_phone(&ctx);
            std::thread::sleep(Duration::from_millis(12));
        }
        assert!(a.rx.is_none());
        assert_eq!(a.settings["priority"], "chatgpt");
        assert_eq!(a.settings["effort"], "Custom");
        assert_eq!(
            reliability::bible(&a.folders, &a.settings, "folder1"),
            "A\nB"
        );
        assert!(a.db.runs()?.is_empty());
        Ok(())
    }

    #[test]
    #[ignore = "Uses one installed Ollama text model in a temporary profile"]
    fn phone_live_local() -> onzy::Result<()> {
        let d = tempfile::tempdir()?;
        let mut app = App::new(Store::init(d.path().into(), None)?)?;
        app.panels.setup = false;
        app.panels.models = local::inventory(&app.db);
        app.folders = json!([{"id":"demo","name":"Demo","rules":"Answer in English in a single sentence.","threads":[]}]);
        app.settings = json!({"language":"en","priority":"chatgpt","effort":"Custom","off":["claude","chatgpt","groq","copilot","gemini"],"effortModels":{"Custom":{"local":{"gemma4:e4b":true}}}});
        let ctx = Context::default();
        let data = json!({"request":id(),"folder":"demo","text":"Which planet is known as the red planet?"});
        let (code, reply) = app.mobile_send(&ctx, data.clone());
        assert_eq!(code, 200, "{reply}");
        assert_eq!(app.mobile_send(&ctx, data).1, reply);
        let t = s(&reply["thread"]);
        assert_eq!(group(&app.folders, t), "demo");
        let started = std::time::Instant::now();
        let mut saw_progress = false;
        while app.rx.is_some() {
            if started.elapsed().as_secs() > 180 {
                app.stop.store(true, Ordering::Relaxed);
                return Err("Local timeout".into());
            }
            let status = app.mobile_state(t);
            for item in list(&status["flow"]["events"]) {
                if item["name"].is_string() {
                    assert_eq!(item["name"], "gemma4:e4b");
                    saw_progress = true;
                }
            }
            app.poll();
            std::thread::sleep(std::time::Duration::from_millis(150));
        }
        let history = app.mobile_state(t);
        assert!(saw_progress);
        assert_eq!(list(&history["runs"]).len(), 1);
        assert_eq!(history["runs"][0]["state"], "done");
        assert!(
            s(&history["runs"][0]["result"])
                .to_lowercase()
                .contains("mars")
        );
        assert!(app.thread.is_empty());
        assert_eq!(app.db.runs()?.len(), 1);
        Ok(())
    }
}
