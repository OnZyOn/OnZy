use super::*;

fn frame(app: &mut App, ctx: &Context, events: Vec<eframe::egui::Event>) -> FullOutput {
    ctx.run(
        RawInput {
            events,
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(286., 628.))),
            ..Default::default()
        },
        |ctx| {
            CentralPanel::default().show(ctx, |ui| {
                app.classic.flow.show(
                    ui,
                    &app.tools.connectors.trace,
                    &app.panels.trace,
                    &app.settings,
                    &app.stop,
                );
            });
        },
    )
}

#[test]
#[ignore = "Live isolated Ollama run. Requires installed text models"]
fn live_local_flow() -> onzy::Result<()> {
    let language = std::env::var("ONZY_TEST_LANGUAGE")
        .ok()
        .and_then(|code| onzy::lang::Language::from_code(&code))
        .unwrap_or(onzy::lang::Language::Czech);
    onzy::lang::select(language);
    let tmp = tempfile::tempdir()?;
    let db = Store::init(tmp.path().to_owned(), None)?;
    let mut app = App::new(db)?;
    let ctx = Context::default();
    ctx.set_fonts(czech_fonts());
    app.panels.setup = false;
    app.panels.models = local::inventory(&app.db);
    app.settings = json!({"off":["claude","chatgpt","gemini","groq","copilot"], "effort":"Custom","whip":false,"multi":true,"autoStack":false,"effortModels":{"Custom":{"local":{}}}});
    app.settings["language"] = json!(language.code());
    let tags: Vec<_> = app
        .panels
        .models
        .iter()
        .filter(|m| m["engine"] == "Ollama" && m["installed"] == true)
        .map(|m| s(&m["source"]).to_owned())
        .collect();
    let selection = std::env::var("ONZY_TEST_LOCAL").unwrap_or_else(|_| tags.join(","));
    for tag in selection.split(',') {
        assert!(tags.iter().any(|m| m == tag), "Missing Ollama model {tag}");
        app.settings["effortModels"]["Custom"]["local"][tag] = json!(true);
    }
    app.input = std::env::var("ONZY_TEST_QUERY")
        .unwrap_or_else(|_| "Napiš dvě věty o jarním počasí. Bez komentáře.".into());
    app.classic.tab = Tab::Flow;
    app.send(&ctx);
    assert!(app.rx.is_some(), "{}", app.info);
    let mut last = Vec::new();
    let start = Instant::now();
    loop {
        app.poll();
        let view = app.classic.flow.trace.snapshot().expect("No trace");
        let models = view
            .steps
            .iter()
            .filter(|e| e.status == Status::Running)
            .filter_map(|e| e.model.as_ref())
            .collect::<Vec<_>>();
        assert!(models.len() <= 1 && models.iter().all(|m| m.provider == "local"));
        let states = view
            .steps
            .iter()
            .map(|e| (e.phase, e.status))
            .collect::<Vec<_>>();
        if states != last {
            eprintln!(
                "{:.2}s {:?} {:?}",
                start.elapsed().as_secs_f32(),
                states,
                models
            );
            last = states;
        }
        let output = frame(&mut app, &ctx, vec![]);
        assert!(!output.shapes.is_empty());
        if app.rx.is_none() {
            assert_eq!(view.status, Status::Done, "{}", app.info);
            assert!(view.steps.iter().all(|e| e.end.is_some()));
            assert_eq!(app.runs.len(), 1);
            let run = &app.runs[0];
            assert_eq!(run["state"], "done");
            assert!(!s(&run["result"]).trim().is_empty());
            for step in list(&run["steps"]) {
                assert_eq!(step["model"]["provider"], "local");
                assert!(view.steps.iter().any(|e| {
                    e.model
                        .as_ref()
                        .is_some_and(|m| m.name == step["model"]["model"])
                }));
            }
            eprintln!("RESULT {}", run["result"]);
            break;
        }
        if start.elapsed().as_secs() > 650 {
            app.stop.store(true, Ordering::Relaxed);
            return Err("Model neodpověděl včas".into());
        }
        std::thread::sleep(Duration::from_millis(170));
    }
    Ok(())
}

fn click(app: &mut App, ctx: &Context, label: &str) {
    let output = frame(app, ctx, vec![]);
    let pos = output
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            Shape::Text(t) if t.galley.text() == label => Some(t.pos + t.galley.size() / 2.),
            _ => None,
        })
        .unwrap_or_else(|| panic!("missing {label}"));
    for pressed in [true, false] {
        frame(
            app,
            ctx,
            vec![
                eframe::egui::Event::PointerMoved(pos),
                eframe::egui::Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ],
        );
    }
}
#[test]
fn demo_replay_timeline_pause_and_stop() -> onzy::Result<()> {
    for &language in onzy::lang::LANGUAGES {
        language.scoped(|| -> onzy::Result<()> {
            let tmp = tempfile::tempdir()?;
            let mut app = App::new(Store::init(tmp.path().to_owned(), None)?)?;
            let ctx = Context::default();
            ctx.set_fonts(czech_fonts());
            click(&mut app, &ctx, tr("Přehrát ukázku"));
            assert!(app.classic.flow.demo.is_some());
            assert_eq!(app.classic.flow.selected, Some(1));
            click(&mut app, &ctx, tr("Pauza"));
            assert!(app.classic.flow.advance.is_none());
            click(&mut app, &ctx, &trf("Kroky · {}", &[&8]));
            assert!(app.classic.flow.details);
            click(&mut app, &ctx, tr("Zpět"));
            assert!(app.classic.flow.selected.is_none());
            click(&mut app, &ctx, tr("Přehrát"));
            assert!(app.classic.flow.advance.is_some());
            click(&mut app, &ctx, tr("Zavřít"));
            assert!(app.classic.flow.demo.is_none());
            assert!(app.rx.is_none());
            assert!(app.db.runs()?.is_empty());
            assert!(app.db.totals().is_empty());
            let trace = app.classic.flow.start();
            let _step = trace.begin(Phase::Answer, &json!({"model":"opus","provider":"claude"}));
            click(&mut app, &ctx, tr("Zastavit"));
            assert!(app.stop.load(Ordering::Relaxed));
            Ok(())
        })?;
    }
    Ok(())
}
#[test]
fn replay_shows_parallel_starts_once_and_preserves_the_timeline() -> onzy::Result<()> {
    let tmp = tempfile::tempdir()?;
    let mut app = App::new(Store::init(tmp.path().to_owned(), None)?)?;
    let ctx = Context::default();
    ctx.set_fonts(czech_fonts());
    app.classic.flow.preview("demo");
    click(&mut app, &ctx, "Přehrát");
    app.classic.flow.details = true;
    for (id, stamp, summary) in [
        (Some(2), "00:04", "Hotovo 1/8"),
        (Some(7), "00:11", "Hotovo 6/8"),
        (Some(8), "00:14", "Hotovo 7/8"),
        (None, "00:17", "Hotovo 8/8"),
    ] {
        app.classic.flow.advance = Some(0.);
        let out = frame(&mut app, &ctx, vec![]);
        assert_eq!(app.classic.flow.selected, id);
        for label in [stamp, summary] {
            assert!(
                out.shapes
                    .iter()
                    .any(|s| matches!(&s.shape,Shape::Text(t) if t.galley.text()==label)),
                "missing {label}"
            );
        }
        if id == Some(2) {
            let active = out
                .shapes
                .iter()
                .filter(
                    |s| matches!(&s.shape,Shape::Text(t) if t.galley.text().contains("Probíhá")),
                )
                .count();
            assert_eq!(active, 5);
        }
    }
    assert!(app.rx.is_none() && app.db.runs()?.is_empty() && app.db.totals().is_empty());
    Ok(())
}
#[test]
fn delay_and_confirmation_take_priority_and_freeze_timers() {
    let trace = Trace::start();
    let tool = trace.begin(Phase::Tool("Playwright"), &V::Null);
    let approval = trace.begin(Phase::Approval("Playwright"), &V::Null);
    let view = trace.snapshot().unwrap();
    assert_eq!(mode(view.status, &active(&view, None)), Mode::Wait);
    approval.finish(true);
    let view = trace.snapshot().unwrap();
    assert_eq!(mode(view.status, &active(&view, None)), Mode::Request);
    tool.finish(true);
    trace.finish(Status::Done);
    let view = trace.snapshot().unwrap();
    assert_eq!(mode(view.status, &active(&view, None)), Mode::Done);
    assert_eq!(view.elapsed(), view.end.unwrap());
    assert_eq!(clock(Duration::from_secs(90061)), "25:01:01");
}
#[test]
fn model_trace_stops_on_channel_disconnect() -> onzy::Result<()> {
    let tmp = tempfile::tempdir()?;
    let mut app = App::new(Store::init(tmp.path().to_owned(), None)?)?;
    let trace = app.classic.flow.start();
    let step = trace.begin(Phase::Plan, &V::Null);
    let (tx, rx) = mpsc::channel();
    app.rx = Some(rx);
    drop(tx);
    app.poll();
    step.finish(true);
    let view = trace.snapshot().unwrap();
    assert_eq!(view.status, Status::Failed);
    assert_eq!(view.steps[0].status, Status::Failed);
    assert!(app.rx.is_none());
    Ok(())
}

#[test]
fn long_map_follows_latest_step_then_replays_from_top() -> onzy::Result<()> {
    let tmp = tempfile::tempdir()?;
    let mut app = App::new(Store::init(tmp.path().to_owned(), None)?)?;
    let ctx = Context::default();
    ctx.set_fonts(czech_fonts());
    app.settings["reduceMotion"] = json!(true);
    let trace = app.classic.flow.start();
    for i in 0..30 {
        trace
            .begin(Phase::Test, &json!({"model":format!("Model {i}")}))
            .finish(true);
    }
    let last = trace.begin(Phase::Test, &json!({"model":"Poslední"}));
    let in_view = |app: &mut App, label: &str| {
        for _ in 0..4 {
            let out = frame(app, &ctx, vec![]);
            if out.shapes.iter().any(|s| {
                matches!(&s.shape, Shape::Text(t)
                if t.galley.text() == label && s.clip_rect.contains(t.pos))
            }) {
                return true;
            }
        }
        false
    };
    assert!(in_view(&mut app, "Poslední"));
    last.finish(true);
    trace.finish(Status::Done);
    assert!(in_view(&mut app, "Dokončeno"));
    click(&mut app, &ctx, "Přehrát");
    assert!(in_view(&mut app, "Model 0"));
    app.panels.trace = Trace::start();
    app.panels
        .trace
        .begin(Phase::Tool("Stažení modelu"), &V::Null)
        .finish(true);
    app.panels.trace.finish(Status::Done);
    assert!(in_view(&mut app, "Stažení modelu"));
    assert!(app.classic.flow.selected.is_none());
    assert!(app.classic.flow.advance.is_none());
    Ok(())
}

#[test]
fn many_frames_different_widths_and_phases() -> onzy::Result<()> {
    for &language in onzy::lang::LANGUAGES {
        language.scoped(check_layout)?;
    }
    Ok(())
}

fn check_layout() -> onzy::Result<()> {
    let tmp = tempfile::tempdir()?;
    let mut app = App::new(Store::init(tmp.path().to_owned(), None)?)?;
    let ctx = Context::default();
    ctx.set_fonts(czech_fonts());
    let mut frames = 0;
    for dark in [true, false] {
        ctx.set_theme(if dark { Theme::Dark } else { Theme::Light });
        for w in [252., 270., 314.] {
            for mode in [
                "plan", "branch", "parallel", "verify", "review", "wait", "tool", "quiet", "done",
                "error", "demo",
            ] {
                app.classic.flow.preview(mode);
                for i in 0..6 {
                    app.classic.flow.details = i >= 4;
                    app.settings["reduceMotion"] = json!(i % 2 == 1);
                    let size = vec2(w, if i % 3 == 0 { 437. } else { 704. });
                    let out = ctx.run(
                        RawInput {
                            time: Some(frames as f64 / 55.),
                            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                            focused: true,
                            ..Default::default()
                        },
                        |ctx| {
                            CentralPanel::default().show(ctx, |ui| {
                                app.classic.flow.show(
                                    ui,
                                    &app.tools.connectors.trace,
                                    &app.panels.trace,
                                    &app.settings,
                                    &app.stop,
                                );
                            });
                        },
                    );
                    frames += 1;
                    for item in &out.shapes {
                        if let Shape::Text(t) = &item.shape {
                            assert!(
                                t.pos.x >= -1. && t.pos.x + t.galley.size().x <= size.x + 1.,
                                "{mode} {:?} {:?} {}",
                                onzy::lang::current(),
                                t.pos,
                                t.galley.text()
                            );
                        }
                    }
                    let meshes = ctx.tessellate(out.shapes, out.pixels_per_point);
                    assert!(!meshes.is_empty());
                    for item in meshes {
                        if let eframe::egui::epaint::Primitive::Mesh(mesh) = item.primitive {
                            assert!(mesh.is_valid());
                            assert!(mesh.vertices.iter().all(|v| v.pos.is_finite()));
                        }
                    }
                }
            }
        }
    }
    assert_eq!(frames, 396);
    Ok(())
}

/// Low-duty-cycle longevity test. Keep one egui context across thousands of
/// new runs, tab switches, viewport changes and pauses. No accounts or network.
#[test]
#[ignore = "Timed soak. ONZY_FLOW_SOAK_SECS sets the runtime, default 60 seconds"]
fn soak_flow_transitions() -> onzy::Result<()> {
    let seconds = std::env::var("ONZY_FLOW_SOAK_SECS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(60)
        .clamp(1, 21600);
    let ctx = Context::default();
    ctx.set_fonts(czech_fonts());
    let tmp = tempfile::tempdir()?;
    let mut app = App::new(Store::init(tmp.path().to_owned(), None)?)?;
    let started = Instant::now();
    let mut frames = 0_u64;
    let mut cycles = 0_u64;
    let mut report = 0;
    let mut peak = 0;
    let mut rnd = 17179u64;
    let order = [
        "plan", "branch", "parallel", "verify", "tool", "wait", "quiet", "review", "error", "done",
        "demo",
    ];
    while started.elapsed().as_secs() < seconds {
        rnd = rnd.wrapping_mul(6364136223846793005).wrapping_add(1);
        let seed = (rnd >> 32) as usize;
        let mode = order[seed % order.len()];
        app.classic.flow.start();
        app.classic.flow.preview(mode);
        app.classic.flow.details = seed % 5 == 1;
        app.settings["reduceMotion"] = json!(seed % 9 == 2);
        let dark = seed & 1 == 1;
        ctx.set_theme(if dark { Theme::Dark } else { Theme::Light });
        let size = vec2(260. + (seed % 90) as f32, 444. + (seed % 492) as f32);
        for j in 0..(2 + seed % 9) {
            if mode == "demo" {
                app.classic.flow.selected = Some(1 + j as u64 % 8);
            }
            if j == 3 {
                app.classic.flow.details = !app.classic.flow.details;
            }
            let languages = onzy::lang::LANGUAGES;
            let language = languages[(frames as usize / 3) % languages.len()];
            app.settings["language"] = json!(language.code());
            let out = language.scoped(|| {
                ctx.run(
                    RawInput {
                        time: Some(started.elapsed().as_secs_f64()),
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                        focused: seed % 7 != 2,
                        ..Default::default()
                    },
                    |ctx| {
                        CentralPanel::default().show(ctx, |ui| {
                            app.classic.flow.show(
                                ui,
                                &app.tools.connectors.trace,
                                &app.panels.trace,
                                &app.settings,
                                &app.stop,
                            );
                        });
                    },
                )
            });
            for item in &out.shapes {
                if let Shape::Text(t) = &item.shape {
                    assert!(
                        t.pos.x >= -1. && t.pos.x + t.galley.size().x <= size.x + 1.,
                        "{language:?} {mode} {size:?} {:?} {}",
                        t.pos,
                        t.galley.text()
                    );
                }
            }
            let meshes = ctx.tessellate(out.shapes, out.pixels_per_point);
            let mut vertices = 0;
            for item in meshes {
                if let eframe::egui::epaint::Primitive::Mesh(mesh) = item.primitive {
                    assert!(mesh.is_valid() && mesh.vertices.iter().all(|v| v.pos.is_finite()));
                    vertices += mesh.vertices.len();
                }
            }
            assert!(
                (1..125000).contains(&vertices),
                "{vertices} vertices in {mode}"
            );
            peak = peak.max(vertices);
            frames += 1;
            std::thread::sleep(Duration::from_millis(170));
        }
        cycles += 1;
        let elapsed = started.elapsed().as_secs();
        if elapsed >= report || elapsed >= seconds {
            eprintln!("t={elapsed} cycles={cycles} frames={frames} max_vertices={peak}");
            report = elapsed + 600;
        }
    }
    assert!(app.db.runs()?.is_empty() && app.db.totals().is_empty());
    assert!(app.rx.is_none());
    Ok(())
}

/// Unlike the viewport soak, keep the same run and change the executing
/// models. Advance the presentation clock at 30 Hz without busy-waiting.
#[test]
#[ignore = "Animation soak. ONZY_TRANSITIONS_SECS sets the runtime, default 60 seconds"]
fn soak_model_changes() {
    let seconds = std::env::var("ONZY_TRANSITIONS_SECS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(60)
        .clamp(1, 21600);
    let ctx = Context::default();
    ctx.set_fonts(czech_fonts());
    let mut panel = Panel::default();
    panel.preview("demo");
    let mut view = panel.preview.take().unwrap();
    let mut animation = beams::Animation::default();
    let start = Instant::now();
    let (mut frames, mut changes, mut max_vertices) = (0u64, 0u64, 0usize);
    let mut report = 0;
    let mut last = None;
    let mut theme = true;
    while start.elapsed().as_secs() < seconds {
        let f = frames % 140;
        if f == 0 {
            theme = !theme;
            ctx.set_theme(if theme { Theme::Dark } else { Theme::Light });
        }
        let choice = match f {
            0..=23 => Some(1),
            24..=53 => Some(2),
            54..=73 => Some(5),
            74..=76 => Some(3),
            77..=79 => Some(5),
            80..=108 => Some(6),
            _ => None,
        };
        if choice != last {
            changes += 1;
            last = choice;
        }
        if f == 33 || f == 50 {
            let model = view.steps[if f == 33 { 0 } else { 2 }].model.clone();
            Arc::make_mut(&mut view.steps)[1].model = model;
            changes += 1;
        }
        let w = if theme { 252. } else { 312. };
        let out = ctx.run(
            RawInput {
                time: Some(frames as f64 / 30.),
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(w, 625.))),
                focused: f != 64,
                ..Default::default()
            },
            |ctx| {
                CentralPanel::default().show(ctx, |ui| {
                    overview::draw(
                        ui,
                        &view.steps.iter().collect::<Vec<_>>(),
                        view.steps.iter().find(|e| Some(e.id) == choice),
                    );
                    animation.draw(ui, &view, choice, (88..92).contains(&f));
                });
            },
        );
        let mut vertices = 0;
        for item in ctx.tessellate(out.shapes, out.pixels_per_point) {
            if let eframe::egui::epaint::Primitive::Mesh(m) = item.primitive {
                assert!(m.is_valid() && m.vertices.iter().all(|v| v.pos.is_finite()));
                vertices += m.vertices.len();
            }
        }
        assert!((1..125000).contains(&vertices));
        frames += 1;
        max_vertices = max_vertices.max(vertices);
        std::thread::sleep(Duration::from_millis(100));
        let elapsed = start.elapsed().as_secs();
        if elapsed >= report || elapsed >= seconds {
            eprintln!("t={elapsed} changes={changes} frames={frames} max_vertices={max_vertices}");
            report = elapsed + 600;
        }
    }
}

#[test]
fn preview_scenarios_are_isolated_and_return_to_recording() -> onzy::Result<()> {
    for &language in onzy::lang::LANGUAGES {
        language.scoped(|| -> onzy::Result<()> {
            let tmp = tempfile::tempdir()?;
            let mut app = App::new(Store::init(tmp.path().to_owned(), None)?)?;
            let ctx = Context::default();
            ctx.set_fonts(czech_fonts());
            let saved = app.classic.flow.start();
            saved
                .begin(Phase::Tool("Původní záznam"), &V::Null)
                .finish(true);
            saved.finish(Status::Done);
            click(&mut app, &ctx, tr("Ukázka"));
            assert_eq!(app.classic.flow.demo, Some(Scene::Split));
            for scene in Scene::ALL {
                let old = app.classic.flow.demo.unwrap();
                if old != scene {
                    click(&mut app, &ctx, old.label());
                    click(&mut app, &ctx, scene.label());
                }
                assert_eq!(app.classic.flow.demo, Some(scene));
                let v = app.classic.flow.preview.clone().unwrap();
                let times = v.steps.iter().map(|s| s.start).collect::<HashSet<_>>();
                let mut visited = HashSet::new();
                while let Some(id) = app.classic.flow.selected {
                    let at = v.steps.iter().find(|e| e.id == id).unwrap().start;
                    assert!(visited.insert(at));
                    let running = active(&v, Some(id));
                    assert!(running.iter().filter(|e| e.script.is_none()).count() <= 3);
                    if scene == Scene::Split && at == Duration::from_secs(4) {
                        assert_eq!(running.iter().filter(|e| e.script.is_some()).count(), 2);
                    }
                    assert!(
                        running
                            .iter()
                            .filter(|s| s.model.as_ref().is_some_and(|m| m.provider == "local"))
                            .count()
                            <= 1
                    );
                    app.classic.flow.advance = Some(0.);
                    frame(&mut app, &ctx, vec![]);
                }
                assert_eq!(times, visited);
            }
            click(&mut app, &ctx, tr("Zavřít"));
            assert!(app.classic.flow.demo.is_none() && app.classic.flow.preview.is_none());
            let actual = app.classic.flow.trace.snapshot().unwrap();
            assert_eq!(actual.born, saved.snapshot().unwrap().born);
            assert_eq!(actual.steps.len(), 1);
            assert!(app.rx.is_none() && app.db.runs()?.is_empty() && app.db.totals().is_empty());
            Ok(())
        })?;
    }
    Ok(())
}
