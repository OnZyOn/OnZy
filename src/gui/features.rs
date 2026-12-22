use super::*;
use onzy::lang::{tr, trf};
use onzy::reliability;
#[derive(Default)]
pub(super) struct Features {
    pub docs: Vec<PathBuf>,
    pub all_pages: bool,
    pub editing: Option<String>,
    pub bibles: HashMap<String, bible::Editor>,
    pub context: Option<bible::Preview>,
    pub scripts: script_tab::Panel,
    pub skip_rules: bool,
    pub report: Option<String>,
    pub last_report: String,
}
impl App {
    pub(super) fn feature_windows(&mut self, ctx: &Context) {
        if let Some(id) = self.features.editing.clone() {
            let mut open = true;
            Window::new(tr("Bible projektu"))
                .collapsible(false)
                .open(&mut open)
                .default_width(345.)
                .show(ctx, |ui| {
                    ui.set_height(ui.available_height().clamp(345., 470.));
                    self.bible_panel(ui, &id);
                });
            if !open {
                self.features.editing = None;
            }
        }
        if let Some(text) = &self.features.report {
            let mut open = true;
            Window::new(tr("Test modelů a funkcí"))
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
        reliability::bind_bible(&mut settings, &self.folders, &self.folder, false);
        let db = self.db.clone();
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        self.stop = Arc::default();
        let stop = self.stop.clone();
        let ctx = ctx.clone();
        let trace = self.classic.flow.start();
        self.info = tr("Obnovuji dokončené kroky…").into();
        std::thread::spawn(move || {
            let wait = (chrono::Utc::now().timestamp() < until)
                .then(|| trace.begin(flow::Phase::Delay, &V::Null));
            let mut last = -1;
            while chrono::Utc::now().timestamp() < until {
                if stop.load(Ordering::Relaxed) {
                    let _ = tx.send(Event::Done(Err(tr("Čekání zrušeno.").into())));
                    ctx.request_repaint();
                    return;
                }
                let now = chrono::Utc::now().timestamp();
                if now != last {
                    last = now;
                    let _ = tx.send(Event::Progress(trf(
                        "Obnova limitu · {}",
                        &[&(accounts::countdown(until, now))],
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
