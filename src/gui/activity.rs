//! Right sidebar. Timings are real. Replay steps through the recorded events,
//! never rerunning a job, spending quota or reopening a tool.
use super::*;
use onzy::flow::{Model, Phase, Snapshot, Status, Step, Trace};
use onzy::lang::{tr, trf};
use std::time::{Duration, Instant};
mod beams;
mod demo;
use demo::Scene;
mod overview;
use beams::Mode;

#[derive(Default)]
pub(super) struct Panel {
    pub trace: Trace,
    animation: beams::Animation,
    details: bool,
    demo: Option<Scene>,
    chosen: Option<Instant>,
    viewed: Option<Instant>,
    selected: Option<u64>,
    advance: Option<f64>,
    preview: Option<Snapshot>,
}
fn clock(d: Duration) -> String {
    let s = d.as_secs();
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{:02}:{:02}", s / 60, s % 60)
    }
}
fn tint(model: &Model, dark: bool) -> Color32 {
    let service = match model.provider.as_str() {
        "claude" => 0,
        "chatgpt" => 1,
        "local" => 3,
        _ => 2,
    };
    orbit::color_for(service, &model.name, dark)
}
fn name(m: &Model) -> &str {
    model_label(&m.name, m.provider == "local", || {
        local::catalog()
            .iter()
            .find(|row| row["source"] == m.name)
            .map(|row| s(&row["name"]))
            .unwrap_or(&m.name)
    })
}
fn step_color(row: &Step, dark: bool) -> Color32 {
    if row.script.is_some() {
        return color(dark, 0x927000, 0xffd633);
    }
    if let Some(model) = &row.model {
        return tint(model, dark);
    }
    match row.phase {
        Phase::Approval(_) | Phase::Delay => color(dark, 0xa65e08, 0xffbd59),
        _ => color(dark, 0x7650cd, 0xb99afa),
    }
}
fn playback_state(e: &Step, selected: Option<&Step>) -> Status {
    let Some(event) = selected else {
        return e.status;
    };
    if e.id == event.id {
        return Status::Running;
    }
    if e.start > event.start || e.status == Status::Skipped {
        return Status::Pending;
    }
    if e.end.is_some_and(|t| t <= event.start) {
        e.status
    } else {
        Status::Running
    }
}

fn active(view: &Snapshot, selected: Option<u64>) -> Vec<&Step> {
    let seek = view.steps.iter().find(|e| Some(e.id) == selected);
    view.steps
        .iter()
        .filter(|e| playback_state(e, seek) == Status::Running)
        .collect()
}
fn mode(status: Status, running: &[&Step]) -> Mode {
    if running
        .iter()
        .any(|e| matches!(e.phase, Phase::Approval(_) | Phase::Delay))
    {
        return Mode::Wait;
    }
    let Some(top) = running.iter().max_by_key(|s| s.start) else {
        return match status {
            Status::Done => Mode::Done,
            Status::Stopped => Mode::Stopped,
            Status::Failed => Mode::Failed,
            _ => Mode::Idle,
        };
    };
    match top.phase {
        Phase::Plan => Mode::Plan,
        Phase::Work(_, kind)
            if running.len() > 1
                && running.iter().all(|s| {
                    matches!(s.phase,Phase::Work(_,k) if k==kind) && s.after == top.after
                }) =>
        {
            Mode::Parallel
        }
        Phase::Work(..) => Mode::Branch,
        Phase::Independent => Mode::Verify,
        Phase::Review => Mode::Merge,
        Phase::Tool(_) => Mode::Request,
        _ => Mode::Single,
    }
}
fn dependencies(e: &Step) -> String {
    e.after
        .iter()
        .map(|n| format!("#{n}"))
        .collect::<Vec<_>>()
        .join(", ")
}
fn heading(mode: Mode, running: &[&Step]) -> &'static str {
    match mode {
        Mode::Idle => tr("Příprava"),
        Mode::Plan => tr("Rozdělení úkolu"),
        Mode::Branch if running.len() > 1 => tr("Rozdělená práce"),
        Mode::Branch => tr("Dílčí úkol"),
        Mode::Parallel => tr("Souběžná práce"),
        Mode::Verify => tr("Nezávislé řešení"),
        Mode::Merge => tr("Závěrečná kontrola"),
        Mode::Wait if running.iter().any(|s| s.phase == Phase::Delay) => tr("Odložený start"),
        Mode::Wait => tr("Čeká na schválení"),
        Mode::Done => tr("Dokončeno"),
        Mode::Stopped => tr("Zastaveno"),
        Mode::Failed => tr("Chyba"),
        _ => running
            .iter()
            .max_by_key(|e| e.start)
            .map_or(tr("Příprava"), |e| e.phase.label()),
    }
}
fn status_name(state: Status) -> &'static str {
    match state {
        Status::Pending => tr("Čeká"),
        Status::Running => tr("Probíhá"),
        Status::Done => tr("Hotovo"),
        Status::Failed => tr("Chyba"),
        Status::Stopped => tr("Zastaveno"),
        Status::Skipped => tr("Vynecháno"),
    }
}

fn quiet_time(
    view: &Snapshot,
    running: &[&Step],
    live: &LiveModels,
    elapsed: Duration,
) -> Duration {
    running
        .iter()
        .filter(|e| !matches!(e.phase, Phase::Delay | Phase::Approval(_)))
        .map(|e| {
            let changed = e
                .model
                .as_ref()
                .and_then(|m| live.changed.get(&m.name))
                .map_or(e.start, |t| {
                    t.saturating_duration_since(view.born).max(e.start)
                });
            elapsed.saturating_sub(changed)
        })
        .min()
        .unwrap_or_default()
}

fn waiting_notice(ui: &mut Ui, quiet: Duration) {
    let dark = ui.visuals().dark_mode;
    ui.add(
        Label::new(
            RichText::new(trf("Bez nových údajů {} · stále čekám", &[&(clock(quiet))]))
                .size(12.)
                .color(color(dark, 0x9d5a0e, 0xffbd59)),
        )
        .wrap(),
    )
    .on_hover_text(tr(
        "Model zatím neposlal další údaje. Některé služby je posílají až po dokončení.",
    ));
}

fn task_description(phase: Phase) -> &'static str {
    match phase {
        Phase::Plan => tr("Rozděluji zadání mezi modely."),
        Phase::Answer => tr("Připravuji odpověď."),
        Phase::Work(_, "Programování") => tr("Připravuji kód."),
        Phase::Work(_, "Psaní") => tr("Píšu text."),
        Phase::Work(_, "Analýza") => tr("Analyzuji zadání a podklady."),
        Phase::Review => tr("Kontroluji výsledek podle původního zadání."),
        Phase::Independent => tr("Ověřuji řešení nezávisle."),
        Phase::Tool("Projektový agent") => tr("Připravuji změny souborů v pracovní kopii."),
        Phase::Tool("Úpravy projektu") => tr("Ukládám změny projektu"),
        Phase::Approval(_) => tr("Čeká na schválení"),
        _ => phase.label(),
    }
}

impl Panel {
    // The conversation only shows live, structured events from its own job.
    // Sidebar demos, provider output and planner instructions stay out of chat.
    pub(super) fn chat_progress(&self, ui: &mut Ui, stopping: bool) {
        ui.vertical_centered(|ui| {
            ui.spinner();
            if stopping {
                ui.weak(tr("Zastavuji…"));
                return;
            }
            let Some(view) = self.trace.snapshot() else {
                ui.weak(tr("Připravuji…"));
                return;
            };
            let running = active(&view, None);
            let elapsed = view.elapsed();
            let stage = mode(view.status, &running);
            if running.len() != 1 {
                ui.label(heading(stage, &running));
            } else {
                ui.add(
                    Label::new(task_description(running[0].phase))
                        .wrap()
                        .halign(Align::Center),
                );
            }
            for step in &running {
                let caption = match (&step.model, step.phase) {
                    _ if step.script.is_some() => step.script.clone().unwrap_or_default(),
                    (Some(m), Phase::Work(n, _)) => {
                        format!("{} · {} {n}", name(m), step.phase.label())
                    }
                    (Some(m), _) if running.len() > 1 => {
                        format!("{} · {}", name(m), step.phase.label())
                    }
                    (Some(m), _) => name(m).to_owned(),
                    (_, Phase::Approval(tool)) => tr(tool).to_owned(),
                    _ if running.len() > 1 => step.phase.label().to_owned(),
                    _ => continue,
                };
                ui.add(
                    Label::new(
                        RichText::new(caption)
                            .size(13.)
                            .color(step_color(step, ui.visuals().dark_mode)),
                    )
                    .wrap()
                    .halign(Align::Center),
                );
            }
            let finished = view
                .steps
                .iter()
                .filter(|s| s.status == Status::Done)
                .count();
            let mut line = clock(elapsed);
            if view.steps.len() > 1 {
                line.push_str(" · ");
                line.push_str(&trf("Hotovo {}/{}", &[&finished, &view.steps.len()]));
            }
            ui.small(line);
            if stage != Mode::Wait && elapsed.as_secs() >= 45 {
                let quiet = quiet_time(&view, &running, &live_models(), elapsed);
                if quiet.as_secs() >= 45 {
                    waiting_notice(ui, quiet);
                }
            }
        });
    }

    pub fn start(&mut self) -> Trace {
        self.trace = Trace::start();
        self.chosen = None;
        self.selected = None;
        self.advance = None;
        self.preview = None;
        self.demo = None;
        self.trace.clone()
    }
    pub fn show(
        &mut self,
        ui: &mut Ui,
        connections: &Trace,
        local: &Trace,
        settings: &V,
        stop: &AtomicBool,
    ) {
        let dark = ui.visuals().dark_mode;
        let reduced = settings["reduceMotion"] == true;
        let mut views = [
            (
                "Úloha",
                self.preview.clone().or_else(|| self.trace.snapshot()),
            ),
            (tr("Konektory"), connections.snapshot()),
            ("Local", local.snapshot()),
        ]
        .into_iter()
        .filter_map(|(label, snapshot)| snapshot.map(|snap| (label, snap)))
        .collect::<Vec<_>>();
        views.sort_by_key(|(_, s)| std::cmp::Reverse((s.end.is_none(), s.born)));
        if views.is_empty() {
            ui.add_space(ui.available_height() * 0.31);
            ui.vertical_centered(|ui| {
                ui.label(RichText::new(tr("Zatím žádná úloha")).font(bold(15.)));
                ui.add_space(4.);
                ui.weak(tr(
                    "Po odeslání zadání tu uvidíte, jak si modely rozdělí práci.",
                ));
                ui.add_space(10.);
                if ui.button(tr("Přehrát ukázku")).clicked() {
                    self.play_demo(Scene::Split, ui.input(|i| i.time));
                    ui.ctx().request_repaint();
                }
                ui.small(tr("Bez volání modelů a spotřeby tokenů."));
            });
            return;
        }
        if let Some(scene) = self.demo {
            if self.picker(ui, scene, views.iter().any(|(_, v)| v.end.is_none())) {
                return;
            }
            views.retain(|(source, _)| *source == "Úloha");
        }
        if views.len() > 1 {
            ui.horizontal(|ui| {
                for (title, v) in &views {
                    let title = tr(title);
                    let caption = if v.end.is_none() {
                        format!("• {title}")
                    } else {
                        title.to_string()
                    };
                    let on = self.chosen.unwrap_or(views[0].1.born) == v.born;
                    if ui
                        .selectable_label(on, RichText::new(caption).size(12.))
                        .clicked()
                    {
                        self.chosen = Some(v.born);
                        self.selected = None;
                        self.advance = None;
                    }
                }
            });
        }
        let (source, view) = views
            .iter()
            .find(|(_, s)| self.chosen == Some(s.born))
            .unwrap_or(&views[0]);
        if self.demo.is_none() && self.chosen.is_some_and(|id| id != view.born) {
            self.chosen = None;
        }
        // Step numbers start at one in every trace. An automatic source
        // switch must never transfer a replay position to a different run.
        if self.viewed.replace(view.born) != Some(view.born) {
            self.selected = None;
            self.advance = None;
        }
        let time = ui.input(|i| i.time);
        let mut rows: Vec<_> = view.steps.iter().collect();
        rows.sort_by_key(|s| (s.start, s.id));
        let replayable = |e: &Step| !matches!(e.status, Status::Skipped | Status::Pending);
        if view.end.is_none() {
            self.advance = None;
            self.selected = None;
        }
        if let Some(until) = self.advance {
            if time >= until {
                let current = rows
                    .iter()
                    .find(|step| Some(step.id) == self.selected)
                    .map(|step| step.start);
                self.selected = rows
                    .iter()
                    // Simultaneous starts are already shown side by side.
                    .find(|e| replayable(e) && Some(e.start) > current)
                    .map(|e| e.id);
                self.advance = self.selected.map(|_| time + 1.55);
            }
            ui.ctx().request_repaint_after(Duration::from_millis(100));
        }
        let running = active(view, self.selected);
        let stage = mode(view.status, &running);
        let is_main = *source == "Úloha";
        let stopping = is_main && view.end.is_none() && stop.load(Ordering::Relaxed);
        let muted = color(dark, 0x575958, 0xbdbdb7);
        let title = if stopping {
            tr("Zastavuji…")
        } else if self.demo == Some(Scene::Pair) && stage == Mode::Branch {
            tr("Vzájemná kontrola")
        } else if running.iter().any(|e| {
            e.phase.number().is_some()
                && view.steps.iter().any(|prev| {
                    prev.phase.number() == e.phase.number()
                        && prev.status == Status::Failed
                        && prev.start < e.start
                        && prev.model != e.model
                })
        }) {
            tr("Převzetí úkolu")
        } else {
            heading(stage, &running)
        };
        let live = if view.end.is_none() {
            live_models()
        } else {
            LiveModels::default()
        };
        if view.end.is_none() {
            ui.ctx().request_repaint_after(Duration::from_millis(250));
        }
        let seek = rows
            .iter()
            .copied()
            .find(|step| Some(step.id) == self.selected);
        let elapsed = seek.map_or_else(|| view.elapsed(), |step| step.start);
        ui.add_space(4.);
        let (header, response) =
            ui.allocate_exact_size(vec2(ui.available_width(), 21.), Sense::hover());
        let p = ui.painter_at(header);
        let stamp = p.text(
            header.right_center(),
            Align2::RIGHT_CENTER,
            clock(elapsed),
            FontId::proportional(12.5),
            muted,
        );
        let mut line = text::LayoutJob::simple_singleline(
            title.to_owned(),
            bold(15.),
            ui.visuals().text_color(),
        );
        line.wrap =
            text::TextWrapping::truncate_at_width((stamp.left() - header.left() - 8.).max(1.));
        let g = p.layout_job(line);
        p.galley(
            header.left_center() - vec2(0., g.size().y * 0.5),
            g,
            ui.visuals().text_color(),
        );
        response.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, title));
        let wait = stage == Mode::Wait;
        let quiet = quiet_time(view, &running, &live, elapsed);
        if view.end.is_none() && !wait && !stopping && quiet.as_secs() >= 45 {
            waiting_notice(ui, quiet);
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.;
            if ui
                .selectable_label(!self.details, RichText::new(tr("Mapa")).size(12.))
                .clicked()
            {
                self.details = false;
            }
            if ui
                .selectable_label(
                    self.details,
                    RichText::new(trf("Kroky · {}", &[&(rows.len())])).size(12.),
                )
                .clicked()
            {
                self.details = true;
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if view.end.is_some() && rows.iter().any(|e| replayable(e)) {
                    if self.selected.is_some() {
                        if ui.small_button(tr("Zpět")).clicked() {
                            self.selected = None;
                            self.advance = None;
                        } else if self.advance.is_some() {
                            if ui.small_button(tr("Pauza")).clicked() {
                                self.advance = None;
                            }
                        } else if ui.small_button(tr("Dál")).clicked() {
                            self.advance = Some(time);
                        }
                    } else {
                        if ui
                            .small_button(tr("Přehrát"))
                            .on_hover_text(tr("Pouze přehraje kroky bez volání modelů."))
                            .clicked()
                        {
                            self.selected = rows.iter().find(|e| replayable(e)).map(|s| s.id);
                            self.advance = Some(time + 1.55);
                        }
                        if self.demo.is_none()
                            && views.iter().all(|(_, v)| v.end.is_some())
                            && ui.small_button(tr("Ukázka"))
                                .on_hover_text(tr("Pět ukázek bez volání modelů. Vlastní záznam zůstane zachovaný."))
                                .clicked()
                        {
                            self.play_demo(Scene::Split, time);
                            ui.ctx().request_repaint();
                        }
                    }
                } else if view.end.is_none()
                    && is_main
                    && !stopping
                    && self.preview.is_none()
                    && ui.small_button(tr("Zastavit")).clicked()
                {
                    stop.store(true, Ordering::Relaxed);
                }
            });
        });
        overview::draw(ui, &rows, seek);
        if self.selected.is_some() && self.demo.is_none() {
            ui.small(tr("Záznam · bez nových dotazů"));
        }
        if !self.details {
            if let Some(id) = self.animation.draw(
                ui,
                view,
                self.selected,
                reduced || stopping || self.selected.is_some() && self.advance.is_none(),
            ) {
                self.selected = (self.selected != Some(id)).then_some(id);
                self.advance = None;
            }
            return;
        }
        if view.dropped > 0 {
            ui.small(trf("Zobrazeno posledních {} kroků", &[&(rows.len())]));
        }
        if view.end.is_none() {
            rows.sort_by_key(|e| {
                (
                    match e.status {
                        Status::Running if matches!(e.phase, Phase::Approval(_)) => 0,
                        Status::Running => 1,
                        Status::Pending => 2,
                        _ => 3,
                    },
                    if e.end.is_some() {
                        Duration::MAX - e.start
                    } else {
                        e.start
                    },
                )
            });
        }
        ScrollArea::vertical()
            .id_salt(("flow-timeline", view.born))
            .auto_shrink([false, false])
            .show_rows(ui, 43., rows.len(), |ui, range| {
                for index in range {
                    let step = rows[index];
                    let playable = view.end.is_some() && replayable(step);
                    if row(
                        ui,
                        step,
                        elapsed,
                        seek,
                        playable,
                        live.tokens
                            .get(step.model.as_ref().map_or("", |m| m.name.as_str()))
                            .copied(),
                    ) {
                        self.selected = (self.selected != Some(step.id)).then_some(step.id);
                        self.advance = None;
                    }
                }
            });
    }
}
fn row(
    ui: &mut Ui,
    s: &Step,
    elapsed: Duration,
    seek: Option<&Step>,
    playable: bool,
    tokens: Option<u64>,
) -> bool {
    let (r, response) = ui.allocate_exact_size(
        vec2(ui.available_width(), 43.),
        if playable {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let p = ui.painter_at(r);
    let dark = ui.visuals().dark_mode;
    let accent = step_color(s, dark);
    let muted = color(dark, 0x575958, 0xbdbdb7);
    let fg = ui.visuals().text_color();
    let state = playback_state(s, seek);
    let active = state == Status::Running;
    if active || (response.hovered() && playable) {
        p.rect_filled(
            r,
            7,
            if active {
                accent.gamma_multiply(if dark { 0.12 } else { 0.09 })
            } else {
                raised(ui)
            },
        );
    }
    let dot = r.left_center() + vec2(12., 0.);
    let col = match state {
        Status::Failed => color(dark, 0xc3362c, 0xff6863),
        Status::Stopped | Status::Skipped => muted,
        _ => accent,
    };
    p.circle_stroke(dot, 5., Stroke::new(1.3_f32, col));
    if active || state == Status::Done {
        p.circle_filled(dot, if active { 3.4 } else { 2.1 }, col);
    }
    if matches!(state, Status::Failed | Status::Stopped | Status::Skipped) {
        p.line_segment(
            [dot - vec2(2.4, 0.), dot + vec2(2.4, 0.)],
            Stroke::new(1.4_f32, col),
        );
    }
    let left = r.left() + 25.;
    let right = r.right() - 7.;
    let title = s
        .script
        .as_deref()
        .unwrap_or_else(|| s.model.as_ref().map_or(s.phase.label(), name));
    let kind = match s.phase {
        Phase::Delay => tr("Časovač"),
        Phase::Approval(_) => tr("Schválení"),
        Phase::Tool(_) if s.model.is_none() => tr("Nástroj"),
        _ => s.phase.label(),
    };
    let state_label = if matches!(s.phase, Phase::Approval(_)) && active {
        tr("Čeká na povolení")
    } else {
        status_name(state)
    };
    let after = if s.after.is_empty() {
        String::new()
    } else {
        format!(" · po {}", dependencies(s))
    };
    let label = if let Some(n) = s.phase.number() {
        format!("#{n} {kind}{after} · {state_label}")
    } else {
        format!("{kind} · {state_label}")
    };
    let d = s
        .end
        .unwrap_or(elapsed)
        .min(elapsed)
        .saturating_sub(s.start);
    let value = if matches!(state, Status::Pending | Status::Skipped) {
        "—".to_string()
    } else if d.as_secs() == 0 && !active {
        "< 1 s".into()
    } else {
        clock(d)
    };
    let stamp = p.text(
        pos2(right, r.top() + 13.),
        Align2::RIGHT_CENTER,
        value,
        FontId::monospace(11.5),
        muted,
    );
    let put = |text: &str, font: FontId, y, ink, width: f32| {
        let mut line = text::LayoutJob::simple_singleline(text.to_owned(), font, ink);
        line.wrap = text::TextWrapping::truncate_at_width(width.max(1.));
        let g = p.layout_job(line);
        p.galley(pos2(left, r.top() + y - g.size().y * 0.5), g, ink);
    };
    put(
        title,
        bold(13.),
        13.,
        if state == Status::Pending { muted } else { fg },
        stamp.left() - left - 4.,
    );
    let mut width = right - left;
    if active && let Some(n) = tokens {
        let b = p.text(
            pos2(right, r.top() + 30.),
            Align2::RIGHT_CENTER,
            format!("≈{n} tok."),
            FontId::proportional(11.),
            muted,
        );
        width = b.left() - left - 4.;
    }
    put(
        &label,
        FontId::proportional(11.5),
        30.,
        if state == Status::Failed { col } else { muted },
        width,
    );
    let response = response.on_hover_text(trf(
        "{}\n{}\nZačátek +{}",
        &[&(title), &(label), &(clock(s.start))],
    ));
    playable && response.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

impl Panel {
    // Self-contained example for the empty state and offline screenshot tests.
    pub fn preview(&mut self, mode: &str) {
        if mode == "demo" {
            self.preview = Some(Scene::Split.snapshot());
            return;
        }
        if mode == "idle" {
            return;
        }
        let mut view = Trace::start().snapshot().unwrap();
        let m = |provider: &str, name: &str| Model {
            provider: provider.into(),
            name: name.into(),
        };
        let leader = m("claude", "opus");
        view.leader = Some(leader.clone());
        let mut steps = Vec::new();
        let mut add = |phase, model, start, end: Option<u64>, status| {
            steps.push(Step {
                script: None,
                id: steps.len() as u64 + 1,
                phase,
                model,
                start: Duration::from_secs(start),
                end: end.map(Duration::from_secs),
                status,
                after: vec![],
                batch: usize::from(phase.number().is_some()),
            });
        };
        let open = mode == "plan";
        add(
            Phase::Plan,
            Some(leader.clone()),
            0,
            (!open).then_some(4),
            if open { Status::Running } else { Status::Done },
        );
        if !open {
            let working = matches!(mode, "branch" | "parallel" | "quiet");
            for (i, model) in [
                m("chatgpt", "gpt-6.2-sol"),
                m("gemini", "gemini-helium-medium"),
                m("local", "gpt-oss:20b"),
            ]
            .into_iter()
            .enumerate()
            {
                let kind = if mode == "branch" {
                    ["Programování", "Analýza", "Psaní"][i]
                } else {
                    "Analýza"
                };
                add(
                    Phase::Work(i + 1, kind),
                    Some(model),
                    4,
                    (!working).then_some(8 + i as u64),
                    if working {
                        Status::Running
                    } else {
                        Status::Done
                    },
                );
            }
            if mode == "branch" {
                add(
                    Phase::Work(4, "Kontrola"),
                    Some(m("local", "ministral-3:3b")),
                    4,
                    None,
                    Status::Pending,
                );
            }
            if matches!(mode, "verify" | "review" | "done" | "error") {
                add(
                    Phase::Independent,
                    Some(m("claude", "sonnet")),
                    11,
                    (mode != "verify").then_some(14),
                    if mode == "verify" {
                        Status::Running
                    } else {
                        Status::Done
                    },
                );
            }
            if matches!(mode, "review" | "done" | "error") {
                let end = mode != "review";
                view.status = if mode == "error" {
                    Status::Failed
                } else if end {
                    Status::Done
                } else {
                    Status::Running
                };
                add(
                    Phase::Review,
                    Some(leader),
                    14,
                    end.then_some(17),
                    view.status,
                );
                view.end = end.then_some(Duration::from_secs(17));
            }
            if mode == "tool" {
                add(
                    Phase::Tool("Playwright · čtení"),
                    None,
                    12,
                    None,
                    Status::Running,
                );
            }
            if mode == "wait" {
                add(
                    Phase::Approval("Playwright"),
                    None,
                    12,
                    None,
                    Status::Running,
                );
            }
        }
        if mode == "branch" {
            steps[4].after = vec![1, 2];
            steps[4].batch = 2;
        }
        view.steps = Arc::new(steps);
        view.born -= Duration::from_secs(match mode {
            "plan" => 3,
            "quiet" => 65,
            "verify" => 13,
            _ => 17,
        });
        self.preview = Some(view);
    }
}

#[cfg(test)]
mod tests;
