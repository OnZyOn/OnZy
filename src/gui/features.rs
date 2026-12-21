use super::*;
use onzy::reliability;
#[derive(Default)]
pub(super) struct Features {
    pub docs: Vec<PathBuf>,
    pub all_pages: bool,
    pub editing: Option<(String, String)>,
    pub skip_rules: bool,
    pub report: Option<String>,
    pub last_report: String,
}
impl App {
    pub(super) fn project_rules(&self) -> String {
        if self.features.skip_rules {
            String::new()
        } else {
            reliability::rules(&self.folders, &self.folder)
        }
    }
    pub(super) fn feature_windows(&mut self, ctx: &Context) {
        if let Some((id, draft)) = &mut self.features.editing {
            let mut open = true;
            let mut save = false;
            Window::new("Paměť projektu").collapsible(false).open(&mut open).default_width(430.).show(ctx,|ui|{
                ui.label("Vaše pravidla pro všechny modely v této složce. Vymazáním textu a uložením pravidla odstraníte.");
                ui.add(TextEdit::multiline(draft).desired_rows(7).desired_width(f32::INFINITY).char_limit(4096));
                save=ui.button("Uložit pravidla").clicked();
            });
            if save
                && let Some(f) = self
                    .folders
                    .as_array_mut()
                    .and_then(|a| a.iter_mut().find(|f| f["id"] == *id))
            {
                f["rules"] = json!(draft.trim());
                self.save("slozky.json");
                self.features.skip_rules = false;
                open = false;
            }
            if !open {
                self.features.editing = None
            }
        }
        if let Some(text) = &self.features.report {
            let mut open = true;
            Window::new("Test modelů a funkcí")
                .open(&mut open)
                .default_width(510.)
                .collapsible(false)
                .show(ctx, |ui| {
                    ScrollArea::vertical().max_height(430.).show(ui, |ui| {
                        ui.add(Label::new(text.as_str()).wrap().selectable(true));
                    });
                });
            if !open {
                self.features.report = None
            }
        }
    }
    pub(super) fn resume_run(&mut self, ctx: &Context, index: usize, until: i64) {
        let run = self.runs[index].clone();
        let mut settings = self.runtime_settings();
        settings["_folderId"] = json!(self.folder);
        settings["_rules"] = json!(reliability::rules(&self.folders, &self.folder));
        let db = self.db.clone();
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        self.stop = Arc::default();
        let stop = self.stop.clone();
        let ctx = ctx.clone();
        let trace = self.classic.flow.start();
        self.info = "Obnovuji dokončené kroky…".into();
        std::thread::spawn(move || {
            let wait = (chrono::Utc::now().timestamp() < until)
                .then(|| trace.begin(flow::Phase::Delay, &V::Null));
            let mut last = -1;
            while chrono::Utc::now().timestamp() < until {
                if stop.load(Ordering::Relaxed) {
                    let _ = tx.send(Event::Done(Err("Čekání zrušeno.".into())));
                    ctx.request_repaint();
                    return;
                }
                let now = chrono::Utc::now().timestamp();
                if now != last {
                    last = now;
                    let _ = tx.send(Event::Progress(format!(
                        "Obnova limitu · {}",
                        accounts::countdown(until, now)
                    )));
                    ctx.request_repaint();
                }
                std::thread::sleep(std::time::Duration::from_millis(250));
            }
            if let Some(wait) = wait {
                wait.finish(true)
            }
            let result = Job::resume_traced(
                &db,
                &run,
                settings,
                &stop,
                |message| {
                    let _ = tx.send(Event::Progress(message));
                    ctx.request_repaint();
                },
                trace,
            );
            let _ = tx.send(Event::Done(result.map_err(|e| e.to_string())));
            ctx.request_repaint();
        });
    }
}

#[test]
fn deferred_document_and_dictation_survive_reopening() -> onzy::Result<()> {
    let t = tempfile::tempdir()?;
    let db = Store::init(t.path().into(), None)?;
    reliability::save_transcript(&db, "Příliš žluťoučký kůň", "", "")?;
    let mut app = App::new(db.clone())?;
    assert_eq!(app.tools.draft["input"], "Příliš žluťoučký kůň");
    let (tx, rx) = mpsc::channel();
    app.rx = Some(rx);
    tx.send(Event::Deferred(
        "úkol".into(),
        vec![],
        vec!["snímek.pptx".into()],
        true,
    ))
    .unwrap();
    app.poll();
    assert!(app.features.all_pages);
    assert_eq!(app.features.docs, vec![PathBuf::from("snímek.pptx")]);
    app.tools.editing_draft = true;
    app.tools.sent_dictation(&db);
    assert_eq!(App::new(db)?.tools.draft, json!({}));
    Ok(())
}
