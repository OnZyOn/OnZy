use super::*;
use onzy::scripts::{self as catalog, OPS, Script};

#[derive(Default)]
pub(super) struct Panel {
    pub(super) offer: Option<Offer>,
    search: String,
    editor: Option<Editor>,
    message: String,
    loaded: Option<usize>,
    custom: Vec<Script>,
    extensions: catalog::Extensions,
    extended_only: bool,
}

pub(super) struct Offer {
    pub task: String,
    pub docs: Vec<PathBuf>,
    pub plan: catalog::suggest::Proposal,
    pub model: V,
}

impl Offer {
    pub fn show(&self, ui: &mut Ui) -> Option<bool> {
        ui.label(tr(
            "Mám vytvořit a spustit skript? U větších dat tím můžeme ušetřit tokeny.",
        ));
        ui.label(self.plan.description());
        ui.weak(trf("Model {} dostane ke kontrole ukázky vstupu a výsledku. Skript uložím až po úspěšné kontrole.",
            &[&format!("{} · {}",s(&self.model["provider"]),s(&self.model["model"]))]));
        ui.horizontal_wrapped(|ui| {
            if ui.button(tr("Ano, vytvořit a spustit")).clicked() {
                Some(true)
            } else if ui.button(tr("Ne, vrátit zadání")).clicked() {
                Some(false)
            } else {
                None
            }
        })
        .inner
    }
}

pub(super) fn confirmation(input: &str) -> Option<bool> {
    match input
        .trim()
        .trim_end_matches(['.', '!'])
        .trim()
        .to_lowercase()
        .as_str()
    {
        "ano"
        | "jo"
        | "ano, vytvořit a spustit"
        | "spusť"
        | "spust"
        | "yes"
        | "ok"
        | "ja"
        | "sí"
        | "si"
        | "oui" => Some(true),
        "ne" | "no" | "nein" | "non" | "zrušit" | "zrusit" | "cancel" => Some(false),
        _ => None,
    }
}

struct Editor {
    old: Option<String>,
    draft: Script,
    test: String,
    remove: bool,
    filter: String,
}

impl Editor {
    fn show(
        &mut self,
        ui: &mut Ui,
        db: &Store,
        extensions: &catalog::Extensions,
    ) -> onzy::Result<bool> {
        ui.strong(tr("Vlastní skript"));
        ui.label(tr("Název příkazu"));
        ui.add(
            TextEdit::singleline(&mut self.draft.name)
                .hint_text("clean-list")
                .char_limit(64)
                .desired_width(f32::INFINITY),
        );
        ui.label(tr("Kontext pro řídící model"));
        ui.add(
            TextEdit::singleline(&mut self.draft.context)
                .char_limit(320)
                .desired_width(f32::INFINITY),
        );
        ui.add_space(6.);
        let steps = &mut self.draft.steps;
        let mut delete = None;
        let mut up = None;
        for (i, key) in steps.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.monospace(format!("{}. /{key}", i + 1));
                if i > 0 && ui.small_button("↑").clicked() {
                    up = Some(i)
                }
                if ui.small_button("×").clicked() {
                    delete = Some(i)
                }
            });
        }
        if let Some(i) = delete {
            steps.remove(i);
        }
        if let Some(i) = up {
            steps.swap(i, i - 1)
        }
        if steps.len() < catalog::MAX_STEPS {
            ComboBox::from_id_salt("add_operation")
                .selected_text(tr("Přidat krok"))
                .show_ui(ui, |ui| {
                    ui.set_max_width(228.);
                    ui.add(TextEdit::singleline(&mut self.filter).hint_text(tr("Hledat skript")));
                    let query = self.filter.trim().trim_start_matches('/').to_lowercase();
                    for op in OPS.iter().filter(|op| {
                        op.key.contains(&query) || tr(op.context).to_lowercase().contains(&query)
                    }) {
                        if ui
                            .add(
                                Button::new(format!("/{} · {}", op.key, tr(op.context)))
                                    .wrap()
                                    .frame(false),
                            )
                            .clicked()
                        {
                            steps.push(op.key.to_owned());
                            self.filter.clear();
                            ui.close();
                        }
                    }
                });
        }
        ui.separator();
        ui.label(tr("Zkušební vstup"));
        ui.add(
            TextEdit::multiline(&mut self.test)
                .desired_rows(3)
                .desired_width(f32::INFINITY)
                .char_limit(2048),
        );
        if !self.test.is_empty() && !steps.is_empty() {
            match extensions.preview(steps, &self.test) {
                Ok(result) => {
                    ui.add(
                        Label::new(if result.is_empty() {
                            tr("Prázdný výsledek.").to_owned()
                        } else {
                            result
                        })
                        .selectable(true)
                        .wrap(),
                    );
                }
                Err(e) => {
                    ui.colored_label(ui.visuals().warn_fg_color, e.to_string());
                }
            }
        }
        ui.separator();
        let mut done = false;
        ui.horizontal_wrapped(|ui| -> onzy::Result<()> {
            if ui.button(tr("Uložit")).clicked() {
                let item = Script::new(
                    &self.draft.name,
                    &self.draft.context,
                    self.draft.steps.clone(),
                );
                catalog::update(db, self.old.as_deref(), Some(item))?;
                done = true;
            }
            if ui.button(tr("Zrušit")).clicked() {
                done = true
            }
            if self.old.is_some() && ui.button(tr("Smazat")).clicked() {
                self.remove = true;
            }
            Ok(())
        })
        .inner?;
        if self.remove && !done && ui.button(tr("Potvrdit smazání")).clicked() {
            catalog::update(db, self.old.as_deref(), None)?;
            done = true;
        }
        Ok(done)
    }
}

impl App {
    pub(super) fn scripts_tab(&mut self, ui: &mut Ui) {
        let can_use = self.script_input();
        let panel = &mut self.features.scripts;
        if panel.loaded != Some(self.runs.len()) {
            match catalog::load(&self.db) {
                Ok(custom) => panel.custom = custom,
                Err(e) => panel.message = e.to_string(),
            }
            match catalog::Extensions::load(&self.db) {
                Ok(data) => panel.extensions = data,
                Err(e) => panel.message = e.to_string(),
            }
            panel.loaded = Some(self.runs.len());
        }
        const HELP: &str =
            "Vložte příkaz do chatu a doplňte text. Úspěšné kombinace kroků se uloží bez vstupu.";
        ScrollArea::vertical()
            .id_salt(("scripts", panel.editor.is_some()))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                if let Some(edit) = &mut panel.editor {
                    match edit.show(ui, &self.db, &panel.extensions) {
                        Ok(true) => {
                            panel.editor = None;
                            panel.loaded = None;
                            panel.message.clear();
                            panel.search.clear();
                        }
                        Err(e) => panel.message = e.to_string(),
                        _ => {}
                    }
                    if !panel.message.is_empty() {
                        ui.colored_label(ui.visuals().warn_fg_color, &panel.message);
                    }
                    return;
                }
                ui.horizontal_wrapped(|ui| {
                    if ui.button(tr("+ Nový skript")).clicked() {
                        panel.editor = Some(Editor {
                            draft: Script::new("", "", vec![]),
                            old: None,
                            test: String::new(),
                            remove: false,
                            filter: String::new(),
                        });
                        panel.message.clear();
                    }
                    ui.weak(tr("Místně · 0 tokenů"));
                });
                ui.weak(tr(if can_use { HELP } else { catalog::TEXT_ONLY }));
                ui.add(
                    TextEdit::singleline(&mut panel.search)
                        .hint_text(tr("Hledat skript"))
                        .desired_width(f32::INFINITY),
                );
                if !panel.message.is_empty() {
                    ui.colored_label(ui.visuals().warn_fg_color, &panel.message);
                }
                if !panel.extensions.is_empty() {
                    ui.checkbox(&mut panel.extended_only, tr("Pouze rozšířené"));
                }
                let query = panel.search.trim().trim_start_matches('/').to_lowercase();
                let custom = panel
                    .custom
                    .iter()
                    .rev()
                    .map(|p| (p.name.as_str(), p.context.as_str(), Some(p), None));
                let builtins = OPS
                    .iter()
                    .map(|op| (op.key, tr(op.context), None, Some(op.example)));
                for (name, context, item, example) in custom.chain(builtins) {
                    if !name.contains(&query) && !context.to_lowercase().contains(&query) {
                        continue;
                    }
                    let extras = panel.extensions.entries(name);
                    if panel.extended_only && extras.is_empty() {
                        continue;
                    }
                    ui.separator();
                    ui.horizontal_wrapped(|ui| {
                        ui.add(Label::new(RichText::new(format!("/{name}")).strong()).wrap());
                        let button = Button::new(tr("Použít")).small();
                        let response = ui.add_enabled(can_use && self.rx.is_none(), button);
                        if response.clicked() {
                            self.input.insert_str(0, &format!("/{name}: "));
                            self.classic.focus = true;
                        }
                        if let Some(input) = example {
                            response.on_hover_text(format!("/{name}: {input}"));
                        }
                        if let Some(p) = item
                            && ui.small_button(tr("Upravit")).clicked()
                        {
                            panel.editor = Some(Editor {
                                old: Some(p.name.clone()),
                                draft: p.clone(),
                                test: String::new(),
                                remove: false,
                                filter: String::new(),
                            });
                            panel.message.clear();
                        }
                    });
                    ui.add(Label::new(context).wrap());
                    if !extras.is_empty() {
                        ui.weak(tr("Rozšíření od OnZy"));
                        for (label, mut on) in extras {
                            let toggle = ui.checkbox(&mut on, label).on_hover_text(tr(
                                "Vypnutím obnovíte původní chování i ve vlastních skriptech.",
                            ));
                            if toggle.changed()
                                && let Err(e) = panel.extensions.toggle(&self.db, name, label)
                            {
                                panel.message = e.to_string();
                            }
                        }
                    }
                    if let Some(p) = item {
                        let origin = if p.automatic {
                            "OnZy"
                        } else {
                            tr("Vlastní skript")
                        };
                        ui.weak(format!("{origin} · {}", p.steps.join(" → ")));
                    }
                }
            });
    }
}

#[test]
fn desktop_batch_without_models_is_ordered_and_free() -> onzy::Result<()> {
    let dir = tempfile::tempdir()?;
    let mut app = App::new(Store::init(dir.path().join("db"), None)?)?;
    app.settings = json!({"effort":"Custom","whip":false,"autoStack":false});
    app.input="Nezávislé úkoly:\n- Spočítej slova: jedna dvě tři\n- Sečti čísla: 45 -3\n- /slug: Červený Krumlov 2026\n- /lower|trim: PRAHA\n- /upper: Brno\n- /mean: 1 3".into();
    app.send(&Context::default());
    let start = std::time::Instant::now();
    while app.rx.is_some() {
        app.poll();
        assert!(start.elapsed().as_secs() < 5);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_eq!(app.runs.len(), 1, "{}", app.info);
    let r = &app.runs[0];
    assert_eq!(
        r["result"], "3\n\n42\n\ncerveny-krumlov-2026\n\npraha\n\nBRNO\n\n2",
        "{}",
        r["error"]
    );
    assert!(!app.db.0.join("usage.jsonl").exists());
    let view = app.classic.flow.trace.snapshot().unwrap();
    assert_eq!(view.steps.len(), 6);
    assert!(
        view.steps
            .iter()
            .all(|e| e.script.is_some() && e.model.is_none() && e.batch == 1)
    );
    Ok(())
}

#[test]
fn desktop_script_does_not_need_a_model_or_modify_the_workspace() -> onzy::Result<()> {
    let dir = tempfile::tempdir()?;
    let mut app = App::new(Store::init(dir.path().join("db"), None)?)?;
    app.settings = json!({"effort":"Custom","whip":false,"autoStack":true,"unfiledRules":"Test"});
    let workspace = dir.path().join("project");
    std::fs::create_dir(&workspace)?;
    app.attach(workspace.clone());
    app.input = "/lower|unique: VYTVOŘ SOUBOR MAIN.RS\nVytvoř soubor main.rs".into();
    app.delay = 13;
    app.send(&Context::default());
    let start = std::time::Instant::now();
    while app.rx.is_some() {
        app.poll();
        assert!(start.elapsed().as_secs() < 5);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_eq!(app.runs.len(), 1, "{}", app.info);
    assert_eq!(app.runs[0]["result"], "vytvoř soubor main.rs");
    assert_eq!(app.runs[0]["steps"][0]["usage"]["input"], 0);
    assert!(std::fs::read_dir(workspace)?.next().is_none());
    assert_eq!(catalog::load(&app.db)?.len(), 1);
    Ok(())
}

#[test]
fn editor_saves_previews_and_inserts_a_personal_script() -> onzy::Result<()> {
    use eframe::egui::Event;
    let dir = tempfile::tempdir()?;
    let mut app = App::new(Store::init(dir.path().to_owned(), None)?)?;
    let ctx = Context::default();
    let frame = |app: &mut App, events: Vec<Event>| {
        ctx.run(
            RawInput {
                events,
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(286., 670.))),
                ..Default::default()
            },
            |ctx| {
                CentralPanel::default().show(ctx, |ui| {
                    let width = ui.available_width();
                    app.scripts_tab(ui);
                    assert!(ui.min_rect().width() <= width + 1.);
                });
            },
        )
    };
    let click = |app: &mut App, key: &str| -> onzy::Result<()> {
        frame(app, vec![]);
        let pos = frame(app, vec![])
            .shapes
            .into_iter()
            .find_map(|s| {
                if let Shape::Text(t) = s.shape
                    && t.galley.text() == tr(key)
                {
                    Some(t.pos + t.galley.size() / 2.)
                } else {
                    None
                }
            })
            .ok_or_else(|| format!("Missing {key}"))?;
        frame(app, vec![Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            frame(
                app,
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
        Ok(())
    };
    click(&mut app, "+ Nový skript")?;
    let edit = app.features.scripts.editor.as_mut().unwrap();
    edit.draft = Script::new(
        "jmena",
        "Malá písmena bez opakování",
        vec!["lower".into(), "unique".into()],
    );
    edit.test = "KAREL\nKarel".into();
    assert!(
        frame(&mut app, vec![])
            .shapes
            .into_iter()
            .any(|s| matches!(s.shape,Shape::Text(t) if t.galley.text()=="karel"))
    );
    click(&mut app, "Uložit")?;
    assert_eq!(catalog::load(&app.db)?[0].name, "jmena");
    app.input = "JANA".into();
    click(&mut app, "Použít")?;
    assert_eq!(app.input, "/jmena: JANA");
    click(&mut app, "Upravit")?;
    click(&mut app, "Smazat")?;
    assert_eq!(catalog::load(&app.db)?.len(), 1);
    click(&mut app, "Potvrdit smazání")?;
    assert!(catalog::load(&app.db)?.is_empty());
    assert!(app.db.runs()?.is_empty());
    Ok(())
}

#[cfg(test)]
fn test_chat(dir: &std::path::Path, model: &str) -> onzy::Result<App> {
    let mut app = App::new(Store::init(dir.join("db"), None)?)?;
    app.settings = json!({"whip":false,"autoStack":false,"effort":"Custom","off":["claude","chatgpt","gemini","groq","copilot"],"effortModels":{"Custom":{"local":{(model):true}}},"_resumeModels":[{"provider":"local","model":model}]});
    app.panels.models =
        vec![json!({"installed":true,"ready":true,"engine":"Ollama","source":model})];
    Ok(app)
}

#[test]
fn offer_refusal_and_stale_confirmations_do_not_start_jobs() -> onzy::Result<()> {
    let dir = tempfile::tempdir()?;
    let ctx = Context::default();
    let mut app = test_chat(dir.path(), "local-test")?;
    let task = "Vyčisti seznam: Zebra\nHroch\nZebra";
    app.input = task.into();
    app.send(&ctx);
    assert!(app.features.scripts.offer.is_some(), "{}", app.info);
    assert!(app.rx.is_none());
    let _ = ctx.run(Default::default(), |ctx| {
        CentralPanel::default().show(ctx, |ui| app.conversation(ui));
    });
    app.input = "Ne".into();
    app.send(&ctx);
    assert_eq!(app.input, task);
    assert!(app.features.scripts.offer.is_none());
    app.send(&ctx);
    assert!(app.features.scripts.offer.is_some());
    app.panels.models.clear();
    app.input = "Ano".into();
    app.send(&ctx);
    assert!(app.rx.is_none() && app.runs.is_empty() && app.features.scripts.offer.is_none());
    assert!(catalog::load(&app.db)?.is_empty() && !app.db.0.join("usage.jsonl").exists());
    Ok(())
}

#[test]
#[ignore = "real mixed desktop requests, ONZY_TEAM is a comma-separated local model list"]
fn live_mixed_business() -> onzy::Result<()> {
    let names = std::env::var("ONZY_TEAM")?;
    let installed = onzy::provider::local_models();
    let team = names.split(',').collect::<Vec<_>>();
    assert!(team.len() >= 2 && team.iter().all(|n| installed.iter().any(|m| m == n)));
    let dir = tempfile::tempdir()?;
    let mut app = test_chat(dir.path(), team[0])?;
    app.classic.parallel = team.len() > 2;
    app.settings["multi"] = json!(true);
    app.settings["independent"] = json!(false);
    app.settings["_resumeModels"] = json!(
        team.iter()
            .map(|n| json!({"provider":"local","model":n}))
            .collect::<Vec<_>>()
    );
    for model in &team[1..] {
        app.settings["effortModels"]["Custom"]["local"][*model] = json!(true);
        app.panels
            .models
            .push(json!({"installed":true,"ready":true,"engine":"Ollama","source":model}));
    }
    catalog::update(
        &app.db,
        None,
        Some(Script::new(
            "stav-skladu",
            "Zůstatek po příjmech a výdejích v kusech",
            vec!["sum".into()],
        )),
    )?;
    let incident = std::env::var_os("ONZY_INCIDENT").is_some();
    let cold_chain = std::env::var_os("ONZY_COLD_CHAIN").is_some();
    let packing = std::env::var("ONZY_PACKING").ok();
    let (task, expected, labels) = if let Some(case) = &packing {
        let (temp, mass, labels) = match case.as_str() {
            "over" => ("−18", "2001", ["PASS", "HOLD"]),
            "edge" => ("−17", "2000", ["HOLD", "PASS"]),
            "under" => ("−19", "999", ["PASS", "HOLD"]),
            _ => panic!("Unknown packing scenario"),
        };
        (
            format!(
                "Nezávislé úkoly:\n- /min: {}\n- Limit mrazáku je −22 až −18 °C včetně. Naměřeno −22 °C, −20 °C a {temp} °C. Pokud jsou všechny hodnoty v limitu, vrať PASS, jinak HOLD. Vrať pouze kód.\n- /mean: {}\n- Přepravní limit je 1 až 2 kg včetně. Zvážené balíky mají 1 kg a {mass} g. Pokud jsou všechny hodnoty v limitu, vrať PASS, jinak HOLD. Vrať pouze kód.\n- /slug: Expedice Praha 23\n- /max: 1040 1230 1810 1690",
                "-21 -18 -22 -20 ".repeat(2100),
                "1000 2000 1250 1750 ".repeat(1200)
            ),
            ["-22", "1500", "expedice-praha-23", "1810"],
            labels,
        )
    } else if cold_chain {
        (
            format!(
                "Nezávislé úkoly:\n- /range: {}\n- Přepravní limit pro chlazené zboží je 2 až 8 °C včetně. Při překročení limitu zásilku zadrž. Záznam šarže A uvádí 2 °C, 5 °C a 8 °C. Odpověz jediným kódem UVOLNIT nebo ZADRZET.\n- /mean: {}\n- Pokud u šarže B chybí více než 15 minut dat, vrať AUDIT, jinak OK. Měření chybí od 23:52 do 00:11 následujícího dne. Vrať pouze kód.\n- /slug: Chlazené zboží Ostrava / B-28\n- /max: 5 4 3 6 8 4 3 7 11 4",
                "3 5 8 2 7 6 ".repeat(4800),
                "8 2 5 5 ".repeat(3600)
            ),
            ["6", "5", "chlazene-zbozi-ostrava-b-28", "11"],
            ["UVOLNIT", "AUDIT"],
        )
    } else if incident {
        (
            format!(
                "Independent tasks:\n- /sum: {}\n- Classify the incident as P1 for total outage, P2 for degraded service or P3 for cosmetic defects. All checkout servers reject every order. Reply with the code only.\n- /mean: {}\n- Route this ticket to BILLING or NETWORK. The customer was charged twice for one invoice. Reply with only the department code.\n- /slug: Checkout Incident #457\n- /max: 132 202 475 140 118",
                "15 9 -3 ".repeat(1200),
                "20 40 60 80 ".repeat(600)
            ),
            ["25200", "50", "checkout-incident-457", "475"],
            ["P1", "BILLING"],
        )
    } else {
        (
            format!(
                "Nezávislé úkoly:\n- /stav-skladu: 700 {}\n- Vyber způsob přepravy. Pro zásilku nad 30 kg je povinná paleta, jinak balík. Hmotnost je 34 kg. Odpověz jediným kódem PALETA nebo BALIK.\n- /min: 97 102 81 173 116\n- Urči stav zboží. Při poškození obalu vrať HOLD, jinak OK. Karton je roztržený, zboží uvnitř je celé. Vrať pouze kód.\n- /slug: Náhradní díly Brno 2026\n- /mean: {}",
                "32 -12 -8 ".repeat(1500),
                "44 16 24 ".repeat(1200)
            ),
            ["18700", "81", "nahradni-dily-brno-2026", "28"],
            ["PALETA", "HOLD"],
        )
    };
    let (task, labels) =
        if cold_chain && std::env::var("ONZY_COLD_CHAIN").as_deref() == Ok("breach") {
            (
                task.replace("5 °C a 8 °C", "5 °C a 9 °C")
                    .replace("00:11", "00:07"),
                ["ZADRZET", "OK"],
            )
        } else {
            (task, labels)
        };
    let bytes = task.len();
    app.input = task;
    app.send(&Context::default());
    let start = std::time::Instant::now();
    while app.rx.is_some() {
        app.poll();
        assert!(start.elapsed().as_secs() < 240);
        std::thread::sleep(std::time::Duration::from_millis(12));
    }
    assert_eq!(app.runs.len(), 1, "{}", app.info);
    let r = &app.runs[0];
    let calls = std::fs::read_to_string(app.db.0.join("usage.jsonl"))?
        .lines()
        .map(serde_json::from_str::<V>)
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let view = app.classic.flow.trace.snapshot().unwrap();
    let steps = view
        .steps
        .iter()
        .map(|e| {
            json!([
                format!("{:?}", e.phase),
                e.script,
                e.model.as_ref().map(|m| &m.name),
                e.start.as_micros(),
                e.end.map(|d| d.as_micros())
            ])
        })
        .collect::<Vec<_>>();
    let workers = list(&r["steps"])
        .iter()
        .filter(|v| !matches!(s(&v["role"]), "script" | "planning" | "review"))
        .map(|v| &v["output"])
        .collect::<Vec<_>>();
    eprintln!(
        "WORKER_ANSWERS {}\nBUSINESS {}",
        json!(workers),
        json!({"team":team,"incident":incident,"coldChain":cold_chain,"bytes":bytes,"result":r["result"],"error":r["error"],"calls":calls,"steps":steps,"accepted":list(&r["steps"]).last().map(|v|&v["accepted"])})
    );
    assert!(
        calls
            .iter()
            .all(|c| c["model"]["provider"] == "local" && team.contains(&s(&c["model"]["model"])))
    );
    let mut models = calls
        .iter()
        .map(|c| s(&c["model"]["model"]))
        .collect::<Vec<_>>();
    models.sort_unstable();
    models.dedup();
    assert_eq!(models.len(), team.len());
    assert_eq!(
        list(&r["steps"]).last().map(|step| &step["accepted"]),
        Some(&V::Bool(true)),
        "A correct fallback alone does not prove that the reviewer returned a valid verdict"
    );
    let model_steps = view
        .steps
        .iter()
        .filter(|e| e.model.is_some())
        .collect::<Vec<_>>();
    assert!(
        model_steps
            .windows(2)
            .all(|p| p[0].end.unwrap() <= p[1].start)
    );
    let scripts = view
        .steps
        .iter()
        .filter(|e| e.script.is_some())
        .collect::<Vec<_>>();
    assert_eq!(scripts.len(), 4);
    assert!(scripts.iter().any(|script| {
        model_steps
            .iter()
            .any(|m| m.start < script.end.unwrap() && script.start < m.end.unwrap())
    }));
    let outputs = list(&r["steps"])
        .iter()
        .filter(|step| step["role"] == "script")
        .map(|v| s(&v["output"]))
        .collect::<Vec<_>>();
    assert_eq!(outputs, expected);
    assert_eq!(
        list(&r["steps"])
            .iter()
            .filter(|v| v["role"] == "script" && v["crossChecked"] == true)
            .count(),
        3
    );
    let answer = s(&r["result"]).replace("**", "");
    let actual = answer.split("\n\n").map(str::trim).collect::<Vec<_>>();
    assert_eq!(
        actual,
        [
            expected[0],
            labels[0],
            expected[1],
            labels[1],
            expected[2],
            expected[3]
        ]
    );
    Ok(())
}

#[test]
#[ignore = "uses only the selected ONZY_SCRIPT_MODEL via the desktop chat"]
fn live_mixed_script_chat() -> onzy::Result<()> {
    let name = std::env::var("ONZY_SCRIPT_MODEL")?;
    assert!(onzy::provider::local_models().contains(&name));
    let dir = tempfile::tempdir()?;
    let mut app = test_chat(dir.path(), &name)?;
    let ctx = Context::default();
    let large = std::env::var_os("ONZY_MIX_BULK").is_some();
    app.input = if large {
        format!(
            "Nezávislé úkoly:\n- Spočítej slova: {}\n- Napiš jen název hlavního města Kanady.\n- Sečti čísla: {}\n- /slug: Červený Krumlov 2026",
            "balík ".repeat(12000),
            "23 -7 4 ".repeat(2000)
        )
    } else {
        "Nezávislé úkoly:\n- Spočítej slova: červená modrá zelená\n- Napiš jen název hlavního města Francie.\n- Sečti čísla: 18 24".into()
    };
    let bytes = app.input.len();
    app.send(&ctx);
    let start = std::time::Instant::now();
    while app.rx.is_some() {
        app.poll();
        assert!(start.elapsed().as_secs() < 180);
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(app.runs.len(), 1, "{}", app.info);
    let r = app.runs.last().unwrap();
    let view = app.classic.flow.trace.snapshot().unwrap();
    let log = std::fs::read_to_string(app.db.0.join("usage.jsonl"))?;
    let calls = log
        .lines()
        .map(serde_json::from_str::<V>)
        .collect::<std::result::Result<Vec<_>, _>>()?;
    eprintln!(
        "MIX_AUDIT {}",
        json!({"bytes":bytes,"review":list(&r["steps"]).last().map(|v|v["accepted"].clone()),"model":name,"result":r["result"],"error":r["error"],"calls":calls,"steps":view.steps.iter().map(|e|json!([format!("{:?}",e.phase),e.script,e.start.as_micros(),e.end.map(|d| d.as_micros())])).collect::<Vec<_>>()})
    );
    assert!(
        calls
            .iter()
            .all(|c| c["model"]["provider"] == "local" && c["model"]["model"] == name)
    );
    let outputs = list(&r["steps"])
        .iter()
        .filter(|v| v["role"] == "script")
        .map(|v| s(&v["output"]))
        .collect::<Vec<_>>();
    assert_eq!(
        view.steps.iter().filter(|e| e.script.is_some()).count(),
        outputs.len()
    );
    let result = s(&r["result"]).to_lowercase();
    if large {
        assert_eq!(outputs, ["12000", "40000", "cerveny-krumlov-2026"]);
        assert!(
            result.starts_with("12000\n\n")
                && result.contains("ottawa")
                && result.ends_with("\n\n40000\n\ncerveny-krumlov-2026")
        );
        assert!(
            calls
                .iter()
                .all(|c| c["usage"]["input"].as_u64().unwrap() < 3000)
        );
    } else {
        assert_eq!(outputs, ["3", "42"]);
        assert!(
            result.starts_with("3\n\n")
                && result.ends_with("\n\n42")
                && (result.contains("paříž") || result.contains("paris"))
        );
    }
    Ok(())
}

#[test]
#[ignore = "uses only the selected ONZY_SCRIPT_MODEL via the desktop chat"]
fn live_script_chat() -> onzy::Result<()> {
    let name = std::env::var("ONZY_SCRIPT_MODEL")?;
    assert!(onzy::provider::local_models().contains(&name));
    let ctx = Context::default();
    let wait = |app: &mut App| {
        let start = std::time::Instant::now();
        while app.rx.is_some() {
            app.poll();
            assert!(start.elapsed().as_secs() < 180);
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    };
    let mut failures = vec![];
    for (task, expected, again, second) in [
        (
            "Vyčisti seznam:\n  Praha\nBrno\nPraha\n\nPlzeň",
            "Brno\nPlzeň\nPraha",
            "Vyčisti seznam:\n  A\nB\nA",
            "A\nB",
        ),
        (
            "Sečti všechna čísla: 125, 75, -10",
            "190",
            "Sečti všechna čísla: 8, 11",
            "19",
        ),
        (
            "Count unique lines:\nA\nB\nA\nB\nC",
            "3",
            "Count unique lines: Q\nQ",
            "1",
        ),
        (
            "Sečti hodnoty JSON: {\"A\":12,\"B\":23}",
            "35",
            "Sečti hodnoty JSON: {\"C\":90,\"D\":12}",
            "102",
        ),
    ] {
        let dir = tempfile::tempdir()?;
        let mut app = test_chat(dir.path(), &name)?;
        app.input = task.into();
        app.send(&ctx);
        assert!(
            app.features.scripts.offer.is_some() && app.rx.is_none(),
            "{} {}",
            task,
            app.info
        );
        assert!(app.runs.is_empty() && !app.db.0.join("usage.jsonl").exists());
        app.input = "Ano".into();
        app.send(&ctx);
        wait(&mut app);
        let first = app.runs.first().expect("chat result");
        let usage = std::fs::read_to_string(app.db.0.join("usage.jsonl")).unwrap_or_default();
        let log = usage
            .lines()
            .map(serde_json::from_str::<V>)
            .collect::<std::result::Result<Vec<_>, _>>()?;
        assert!(
            log.iter()
                .all(|v| v["model"]["provider"] == "local" && v["model"]["model"] == name)
        );
        eprintln!(
            "CHAT_AUDIT {}",
            json!({"model":name,"task":task,"actual":first["result"],"expected":expected,"error":first["error"],"script":first["routing"]["script"],"review":first["scriptReview"],"calls":log})
        );
        if first["result"] != expected {
            failures.push(task);
            continue;
        }
        assert_eq!(catalog::load(&app.db)?.len(), 1);
        app.input = again.into();
        app.send(&ctx);
        wait(&mut app);
        assert!(app.features.scripts.offer.is_none());
        assert_eq!(app.runs[1]["result"], second);
        assert_eq!(
            std::fs::read_to_string(app.db.0.join("usage.jsonl"))?,
            usage
        );
        eprintln!("REUSE_OK {name} {second:?}");
    }
    assert!(failures.is_empty(), "{failures:?}");
    Ok(())
}

#[test]
#[ignore = "runs real desktop submissions with synthetic attachments and an installed model"]
fn live_chat_files() -> onzy::Result<()> {
    let name = std::env::var("ONZY_SCRIPT_MODEL")?;
    assert!(onzy::provider::local_models().contains(&name));
    let ctx = Context::default();
    let dir = tempfile::tempdir()?;
    let mut app = test_chat(dir.path(), &name)?;
    for (file, task, body, expected) in [
        (
            "export.csv",
            "Potřebuji v přiloženém souboru spočítat součet a průměr posledního sloupce CSV.",
            format!(
                "shop;amount\r\n{}",
                "\"PRIVATE;Brno\";10,50\r\n\"PRIVATE\r\nPraha\";2,00\r\n".repeat(50000)
            ),
            r#"{"count":100000,"max":10.5,"mean":6.25,"min":2,"sum":625000}"#,
        ),
        (
            "events.txt",
            "Could you count distinct lines in the attached file?",
            (0..100_000)
                .map(|id| format!("PRIVATE-{}\n", id % 323))
                .collect(),
            "323",
        ),
    ] {
        let path = dir.path().join(file);
        std::fs::write(&path, &body)?;
        let before = app.runs.len();
        app.features.docs = vec![path.clone()];
        app.input = task.into();
        app.send(&ctx);
        assert!(
            app.features.scripts.offer.is_some() && app.rx.is_none(),
            "{}",
            app.info
        );
        app.input = "ano".into();
        app.send(&ctx);
        let start = std::time::Instant::now();
        while app.rx.is_some() {
            app.poll();
            assert!(start.elapsed().as_secs() < 180);
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(app.runs.len(), before + 1, "{}", app.info);
        let r = app.runs.last().unwrap();
        eprintln!(
            "FILE_CHAT {}",
            json!({"model":name,"task":task,"actual":r["result"],"expected":expected,"error":r["error"],"bytes":body.len(),"review":r["scriptReview"],"calls":r["steps"]})
        );
        assert_eq!(r["result"], expected, "{r}");
        assert_eq!(r["scriptReview"]["checks"], 3);
        assert!(!r.to_string().contains("PRIVATE"));
        assert_eq!(std::fs::read_to_string(&path)?, body);
    }
    Ok(())
}

#[test]
#[ignore = "real local reviewer, late data fault and reopened desktop profile"]
fn live_late_csv() -> onzy::Result<()> {
    let name = std::env::var("ONZY_SCRIPT_MODEL")?;
    assert!(onzy::provider::local_models().contains(&name));
    let ctx = Context::default();
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("receipts.csv");
    let submit = |app: &mut App, amount: &str, review: bool| -> onzy::Result<V> {
        let body = format!(
            "id;CZK\r\n{}PRIVATE;{amount}\r\n",
            "PRIVATE;10,00\r\n".repeat(49_999)
        );
        std::fs::write(&path, &body)?;
        let log = app.db.0.join("usage.jsonl");
        let usage = std::fs::read_to_string(&log).unwrap_or_default();
        let before = app.runs.len();
        app.features.docs = vec![path.clone()];
        app.input = "Prosím, shrň poslední sloupec v CSV.".into();
        app.send(&ctx);
        assert_eq!(app.features.scripts.offer.is_some(), review, "{}", app.info);
        if review {
            assert!(app.rx.is_none());
            assert_eq!(std::fs::read_to_string(&log).unwrap_or_default(), usage);
            app.input = "Ano".into();
            app.send(&ctx);
        }
        let start = std::time::Instant::now();
        while app.rx.is_some() {
            app.poll();
            assert!(start.elapsed().as_secs() < 180);
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(app.runs.len(), before + 1, "{}", app.info);
        let run = app.runs.last().unwrap();
        let current = std::fs::read_to_string(&log)?;
        let calls = current
            .strip_prefix(&usage)
            .unwrap()
            .lines()
            .map(serde_json::from_str::<V>)
            .collect::<std::result::Result<Vec<_>, _>>()?;
        assert!(
            calls
                .iter()
                .all(|c| c["model"]["provider"] == "local" && c["model"]["model"] == name)
        );
        assert_eq!(
            calls.len(),
            run["scriptReview"]["checks"].as_u64().unwrap_or(0) as usize
        );
        assert_eq!(std::fs::read_to_string(&path)?, body);
        assert!(!run.to_string().contains("PRIVATE"));
        eprintln!(
            "LATE_CSV {}",
            json!({"model":name,"input":amount,"bytes":body.len(),"actual":run["result"],"error":run["error"],"review":run["scriptReview"],"calls":calls,"script":run["routing"]["script"]})
        );
        Ok(run.clone())
    };
    let mut app = test_chat(dir.path(), &name)?;
    let bad = submit(&mut app, "12 34,50", true)?;
    assert_eq!(bad["state"], "failed");
    assert!(s(&bad["error"]).contains("#50000"), "{bad}");
    assert_eq!(bad["scriptReview"]["checks"], 2);
    assert_eq!(bad["result"], "");
    assert!(catalog::load(&app.db)?.is_empty());
    let fixed = submit(&mut app, "1 234,50", true)?;
    assert_eq!(fixed["state"], "done", "{fixed}");
    assert_eq!(fixed["scriptReview"]["repairs"], 1);
    assert_eq!(fixed["scriptReview"]["checks"], 5);
    assert_eq!(
        fixed["steps"][0]["inputBytes"],
        fixed["steps"][2]["inputBytes"]
    );
    assert_eq!(
        fixed["steps"][1]["inputBytes"],
        fixed["steps"][3]["inputBytes"]
    );
    let result = serde_json::from_str::<V>(s(&fixed["result"]))?;
    assert_eq!(result["count"], 50000);
    assert_eq!(result["sum"], 501224.5);
    assert_eq!(catalog::load(&app.db)?.len(), 1);
    drop(app);
    let mut reopened = test_chat(dir.path(), &name)?;
    reopened.panels.models.clear();
    let next = submit(&mut reopened, "-2 345,50", false)?;
    assert_eq!(next["routing"]["script"], fixed["routing"]["script"]);
    assert_eq!(
        serde_json::from_str::<V>(s(&next["result"]))?["sum"],
        497644.5
    );
    let invalid = submit(&mut reopened, "3 21,00", false)?;
    assert_eq!(invalid["state"], "failed");
    assert_eq!(invalid["result"], "");
    assert!(s(&invalid["error"]).contains("#50000"));
    Ok(())
}
