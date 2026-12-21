use super::*;
use eframe::egui::Event;

fn setup() -> onzy::Result<(tempfile::TempDir, App, Context)> {
    let dir = tempfile::tempdir()?;
    let store = Store::init(dir.path().into(), None)?;
    store.save(
        "slozky.json",
        &json!([
            {"id":"a","name":"Projekt","threads":["prvni","druhy"],"rules":"Odpovídej česky."},
            {"id":"b","name":"Projekt","threads":["treti"]}
        ]),
    )?;
    let mut app = App::new(store)?;
    app.select("prvni".to_string());
    app.classic.tab = Tab::Prompts;
    let ctx = Context::default();
    ctx.set_fonts(czech_fonts());
    Ok((dir, app, ctx))
}

fn frame(app: &mut App, ctx: &Context, events: Vec<Event>) -> FullOutput {
    ctx.run(
        RawInput {
            events,
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(286., 628.))),
            focused: true,
            ..Default::default()
        },
        |ctx| {
            CentralPanel::default().show(ctx, |ui| app.library_panel(ui));
        },
    )
}

fn click(app: &mut App, ctx: &Context, name: &str) {
    let out = frame(app, ctx, vec![]);
    let pos = out
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            Shape::Text(t) if t.galley.text() == name => Some(t.pos + t.galley.size() / 2.),
            _ => None,
        })
        .unwrap_or_else(|| panic!("Chybí {name}"));
    for pressed in [true, false] {
        frame(
            app,
            ctx,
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
}

fn bound(app: &App) -> String {
    let mut cfg = app.runtime_settings();
    reliability::bind_bible(&mut cfg, &app.folders, &app.folder, app.features.skip_rules);
    assert!(cfg.get("unfiledRules").is_none());
    s(&cfg["_rules"]).to_owned()
}

#[test]
fn same_folder_new_chat_other_folder_restart_and_undo() -> onzy::Result<()> {
    let (_dir, mut app, ctx) = setup()?;
    click(&mut app, &ctx, "Bible");
    assert!(app.classic.tab == Tab::Bible);
    click(&mut app, &ctx, "Např. Odpovídej stručně a česky.");
    frame(
        &mut app,
        &ctx,
        vec![Event::Paste("Přidej test.\n\nBez úvodu.".into())],
    );
    click(&mut app, &ctx, "Přidat");
    let full = "Odpovídej česky.\nPřidej test.\nBez úvodu.";
    assert_eq!(bound(&app), full);
    assert!(app.input.is_empty());
    app.features.skip_rules = true;
    assert!(bound(&app).is_empty());
    app.new_chat();
    assert!(app.thread.is_empty());
    assert_eq!(bound(&app), full);
    app.select("druhy".into());
    assert_eq!(bound(&app), full);
    click(&mut app, &ctx, "Přidej test.");
    assert_eq!(app.features.bibles["a"].editing, Some(1));
    app.features.bibles.get_mut("a").unwrap().text = "Připoj výsledky.".into();
    click(&mut app, &ctx, "Uložit");
    assert!(bound(&app).contains("Připoj výsledky."));
    click(&mut app, &ctx, "Vrátit");
    assert_eq!(bound(&app), full);
    app.select("treti".into());
    assert!(bound(&app).is_empty());
    frame(&mut app, &ctx, vec![]);
    app.features.bibles.get_mut("b").unwrap().text = "Zůstaň v projektu B.".into();
    click(&mut app, &ctx, "Přidat");
    app.select(String::new());
    assert!(bound(&app).is_empty());
    frame(&mut app, &ctx, vec![]);
    app.features.bibles.get_mut("").unwrap().text = "Bez složky.".into();
    click(&mut app, &ctx, "Přidat");
    let mut reopened = App::new(app.db.clone())?;
    assert_eq!(bound(&reopened), "Bez složky.");
    reopened.select("druhy".into());
    assert_eq!(bound(&reopened), full);
    reopened.select("treti".into());
    assert_eq!(bound(&reopened), "Zůstaň v projektu B.");
    reopened.folder = "a".into();
    reopened.assign();
    reopened.select("treti".into());
    assert_eq!(bound(&reopened), full);
    assert!(reopened.db.runs()?.is_empty());
    Ok(())
}

#[test]
fn points_reorder_delete_and_refuse_invalid_writes() -> onzy::Result<()> {
    let (_dir, mut app, ctx) = setup()?;
    let draft = Editor::default();
    assert_eq!(draft.updated("A\nB", &Action::Move(0, 1)), "B\nA");
    assert_eq!(draft.updated("A\nB", &Action::Remove(1)), "A");
    assert_eq!(draft.updated("A", &Action::Remove(0)), "");
    click(&mut app, &ctx, "Bible");
    frame(&mut app, &ctx, vec![]);
    app.features.bibles.get_mut("a").unwrap().text = "ž".repeat(RULES_LIMIT);
    click(&mut app, &ctx, "Přidat");
    assert!(app.features.bibles["a"].error.contains("4096"));
    assert_eq!(bound(&app), "Odpovídej česky.");
    assert!(
        reliability::save_bible(
            &app.db,
            &mut app.folders,
            &mut app.settings,
            "missing",
            "test"
        )
        .is_err()
    );
    let folders = app.db.load("slozky.json", json!([]))?;
    assert_eq!(folders, app.folders);
    Ok(())
}

#[test]
#[ignore = "Live isolated Ollama check of two new chats and a separate folder"]
fn live_bible() -> onzy::Result<()> {
    let (_dir, mut app, ctx) = setup()?;
    app.panels.setup = false;
    app.panels.models = local::inventory(&app.db);
    let tag = std::env::var("ONZY_TEST_LOCAL").unwrap_or_else(|_| "gpt-oss:20b".to_string());
    app.settings = json!({"off":["claude","chatgpt","gemini","groq","copilot"], "effort":"Custom","whip":false,"multi":true,"autoStack":false,"effortModels":{"Custom":{"local":{}}}});
    app.settings["effortModels"]["Custom"]["local"][&tag] = json!(true);
    for (folder, code) in [("a", "JAVOR"), ("b", "BUK")] {
        reliability::save_bible(
            &app.db,
            &mut app.folders,
            &mut app.settings,
            folder,
            &format!(
                "Kód projektu je {code}.\nPři dotazu na kód odpověz jen samotným kódem velkými písmeny."
            ),
        )?;
    }
    for (folder, code) in [("a", "JAVOR"), ("a", "JAVOR"), ("b", "BUK")] {
        app.folder = folder.to_string();
        let before = app.thread.clone();
        app.new_chat();
        assert_eq!(app.folder, folder);
        app.input = "Jaký je kód projektu?".into();
        app.send(&ctx);
        assert!(app.rx.is_some(), "{}", app.info);
        let start = std::time::Instant::now();
        while app.rx.is_some() {
            app.poll();
            assert!(start.elapsed().as_secs() < 240);
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        let run = app.runs.last().unwrap();
        assert_eq!(run["state"], "done");
        assert_ne!(before, app.thread);
        assert_eq!(group(&app.folders, &app.thread), folder);
        eprintln!(
            "{folder} · {} · {}",
            run["result"],
            list(&run["steps"]).len()
        );
        assert_eq!(s(&run["result"]).trim(), code);
    }
    assert_eq!(app.runs.len(), 3);
    Ok(())
}

#[test]
fn keyboard_add_and_card_menu_actions() -> onzy::Result<()> {
    let (_dir, mut app, ctx) = setup()?;
    click(&mut app, &ctx, "Bible");
    click(&mut app, &ctx, "Např. Odpovídej stručně a česky.");
    frame(&mut app, &ctx, vec![Event::Text("Piš stručně.".into())]);
    frame(
        &mut app,
        &ctx,
        vec![Event::Key {
            key: Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }],
    );
    assert_eq!(bound(&app), "Odpovídej česky.\nPiš stručně.");
    assert!(app.input.is_empty());
    click(&mut app, &ctx, "•••");
    frame(&mut app, &ctx, vec![]);
    click(&mut app, &ctx, "Přesunout níž");
    assert_eq!(bound(&app), "Piš stručně.\nOdpovídej česky.");
    click(&mut app, &ctx, "•••");
    frame(&mut app, &ctx, vec![]);
    click(&mut app, &ctx, "Odebrat");
    assert_eq!(bound(&app), "Odpovídej česky.");
    Ok(())
}
