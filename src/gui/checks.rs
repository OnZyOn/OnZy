use super::*;
use onzy::lang::tr;
use std::time::{Duration, Instant};

#[derive(Default)]
pub(super) struct Checks {
    running: bool,
    results: HashMap<String, (bool, String)>,
    until: Option<Instant>,
    detail: Option<(String, String)>,
}

impl Checks {
    pub fn record(&mut self, model: String, ok: bool, reason: String) {
        self.results.insert(model, (ok, reason));
    }
    pub fn finish(&mut self, now: Instant) {
        if self.running {
            self.running = false;
            self.until = Some(now + Duration::from_secs(60));
        }
    }
    fn expire(&mut self, now: Instant) -> Option<Duration> {
        let left = self.until?.saturating_duration_since(now);
        if left.is_zero() {
            self.results.clear();
            self.until = None;
            return None;
        }
        Some(left)
    }
    pub fn show(&mut self, ctx: &Context) {
        if let Some(left) = self.expire(Instant::now()) {
            ctx.request_repaint_after(left);
        }
        if let Some((model, reason)) = &self.detail {
            let mut open = true;
            Window::new(tr("Výsledek testu"))
                .id(Id::new("check_detail"))
                .collapsible(false)
                .open(&mut open)
                .default_width(360.)
                .show(ctx, |ui| {
                    ui.strong(model);
                    ui.separator();
                    ScrollArea::vertical().max_height(240.).show(ui, |ui| {
                        ui.add(Label::new(tr(reason)).wrap().selectable(true));
                        if reason.contains("Copilot CLI · přístup zamítnut")
                            || reason.contains(tr("Copilot CLI · přístup zamítnut"))
                        {
                            ui.hyperlink_to(
                                tr("Nastavení Copilotu na GitHubu"),
                                "https://github.com/settings/copilot",
                            );
                        }
                    });
                });
            if !open {
                self.detail = None;
            }
        }
    }
    pub fn mark(&mut self, ui: &mut Ui, model: &str, label: &str) {
        let Some((ok, reason)) = self.results.get(model) else {
            return;
        };
        let (r, response) = ui.allocate_exact_size(vec2(19., 18.), Sense::click());
        let c = r.center();
        let dark = ui.visuals().dark_mode;
        let tint = if *ok {
            color(dark, 0x128448, 0x43dc89)
        } else {
            color(dark, 0xce3034, 0xff6565)
        };
        let pen = Stroke::new(2_f32, tint);
        if response.hovered() {
            ui.painter().circle_filled(c, 9., tint.gamma_multiply(0.14));
        }
        if *ok {
            ui.painter().add(Shape::line(
                vec![c + vec2(-5., 0.), c + vec2(-1.5, 3.5), c + vec2(5., -4.)],
                pen,
            ));
        } else {
            for y in [-4., 4.] {
                let d = vec2(4., y);
                ui.painter().line_segment([c - d, c + d], pen);
            }
        }
        if response
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(reason.as_str())
            .clicked()
        {
            self.detail = Some((label.into(), reason.clone()));
        }
    }
    pub fn preview(&mut self) {
        self.running = true;
        self.record("opus".into(), false, tr("Vyčerpaný týdenní limit").into());
        self.record("sonnet".into(), true, tr("Test proběhl v pořádku.").into());
        self.finish(Instant::now());
    }
}

impl App {
    pub(super) fn start_check(&mut self, ctx: &Context) {
        if self.rx.is_some() || self.panels.generating {
            return;
        }
        self.prefs = false;
        self.library = true;
        self.tools.browser.open = false;
        self.classic.tab = Tab::Models;
        self.classic.model_filter = None;
        self.features.report = None;
        self.features.last_report.clear();
        self.classic.checks = Checks {
            running: true,
            ..Default::default()
        };
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        self.stop = Arc::default();
        let stop = self.stop.clone();
        let db = self.db.clone();
        let settings = self.runtime_settings();
        let trace = self.classic.flow.start();
        let ctx = ctx.clone();
        let language = onzy::lang::current();
        std::thread::spawn(move || {
            let result = language.scoped(|| {
                engine::check_traced(
                    &db,
                    &settings,
                    &stop,
                    |m| {
                        let _ = tx.send(Event::Progress(m));
                        ctx.request_repaint();
                    },
                    |model, ok, reason| {
                        let _ = tx.send(Event::Checked(model.into(), ok, reason));
                        ctx.request_repaint();
                    },
                    &trace,
                )
            });
            let _ = tx.send(Event::Done(result.map_err(|e| e.to_string())));
            ctx.request_repaint();
        });
    }
}
#[test]
fn results_last_one_minute_after_completion() {
    let mut checks = Checks {
        running: true,
        ..Default::default()
    };
    let start = Instant::now();
    checks.record("opus".into(), false, "limit".into());
    checks.record("auto".into(), true, "OK".into());
    assert_eq!(checks.expire(start), None);
    checks.finish(start);
    assert_eq!(
        checks.expire(start + Duration::from_secs(59)),
        Some(Duration::from_secs(1))
    );
    assert_eq!(checks.results.len(), 2);
    checks.finish(start + Duration::from_secs(59));
    assert_eq!(checks.expire(start + Duration::from_secs(60)), None);
    assert!(checks.results.is_empty());
}
