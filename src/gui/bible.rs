//! One rule per line in the existing project memory. Uncommitted text, undo
//! and widget IDs are scoped to the OnZy folder, never to the chat or its name.
use super::*;
use onzy::lang::{tr, trf};
use onzy::reliability::{self, RULES_LIMIT};
use onzy::store::{ContextPoint, context_points};

// Unlike the editor above it, this is a read-only, per-chat preview. Keep
// a single selection in memory, never copy it to rules, settings or disk.
pub(super) struct Preview {
    key: Id,
    groups: [Vec<ContextPoint>; 2],
    expanded: Option<usize>,
}

fn brief(text: &str, limit: usize) -> String {
    let mut line = String::new();
    let mut space = false;
    for (i, c) in text.trim().chars().enumerate() {
        if i >= limit {
            line.push('…');
            break;
        }
        if c.is_whitespace() {
            space = true;
        } else {
            if space {
                line.push(' ');
            }
            line.push(c);
            space = false;
        }
    }
    line
}

impl Preview {
    fn show(&mut self, ui: &mut Ui, chat: Id) {
        let [shared, active] = &self.groups;
        let count = shared.len() + active.len();
        if count == 0 {
            ui.weak(tr("Zatím bez kontextu."));
            return;
        }
        let height = ui.available_height().max(32.);
        ScrollArea::vertical()
            .id_salt(("bible-context", chat))
            .stick_to_bottom(true)
            .auto_shrink([false, false])
            .min_scrolled_height(32.)
            .show(ui, |ui| {
                let width = (ui.available_width() - 6.).max(40.);
                let mut total = 0.;
                let rows = shared
                    .iter()
                    .chain(active)
                    .enumerate()
                    .map(|(i, point)| {
                        let mut job = text::LayoutJob::default();
                        job.wrap.max_width = width;
                        let small = TextFormat::simple(
                            FontId::proportional(11.5),
                            ui.visuals().weak_text_color(),
                        );
                        let blue = TextFormat::simple(bold(12.), ui.visuals().hyperlink_color);
                        let plain = TextFormat::simple(
                            FontId::proportional(13.),
                            ui.visuals().text_color(),
                        );
                        job.append("•  ", 0., blue);
                        if i < shared.len() {
                            job.append(tr("Jiný chat"), 0., small.clone());
                            job.append(" · ", 0., small.clone());
                        }
                        let open = self.expanded == Some(i);
                        let question = if open {
                            point.task.clone()
                        } else {
                            brief(&point.task, 130)
                        };
                        let answer = if open {
                            point.answer.clone()
                        } else {
                            brief(&point.answer, 100)
                        };
                        job.append(&question, 0., plain);
                        if !answer.is_empty() {
                            job.append("\n", 0., small.clone());
                            job.append(&answer, 12., small);
                        }
                        let galley = ui.painter().layout_job(job);
                        total += galley.size().y + 8.;
                        galley
                    })
                    .collect::<Vec<_>>();
                // Short histories rest on the bottom edge too. Once the list
                // fills, stick_to_bottom respects manual scrolling upwards.
                ui.spacing_mut().item_spacing.y = 0.;
                ui.add_space((height - total).max(0.));
                for (i, line) in rows.into_iter().enumerate() {
                    let entry = ui
                        .add(Label::new(line).sense(Sense::click()))
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_text(tr("Rozbalit nebo sbalit bod"));
                    if entry.clicked() {
                        self.expanded = (self.expanded != Some(i)).then_some(i);
                        entry.scroll_to_me(Some(Align::Min));
                    }
                    ui.add_space(8.);
                }
            });
    }
}

#[derive(Default)]
pub(super) struct Editor {
    text: String,
    editing: Option<usize>,
    undo: Option<String>,
    error: String,
    focus: bool,
    generation: usize,
}

enum Action {
    Save,
    Remove(usize),
    Move(usize, usize),
    Undo,
}

fn points(text: &str) -> Vec<&str> {
    text.lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect()
}

impl Editor {
    pub(super) fn has_draft(&self) -> bool {
        !self.text.is_empty()
    }

    fn updated(&self, before: &str, action: &Action) -> String {
        let mut items = points(before);
        match *action {
            Action::Save => {
                let fresh = points(&self.text);
                if let Some(i) = self.editing {
                    items.splice(i..=i, fresh);
                } else {
                    items.extend(fresh);
                }
            }
            Action::Remove(i) => {
                items.remove(i);
            }
            Action::Move(i, to) => items.swap(i, to),
            Action::Undo => return self.undo.clone().unwrap_or_else(|| before.to_owned()),
        }
        items.join("\n")
    }

    fn reset(&mut self) {
        self.text.clear();
        self.editing = None;
        self.error.clear();
        self.focus = false;
        self.generation += 1;
    }

    fn controls(&mut self, ui: &mut Ui, current: &str, folder: &str) -> Option<Action> {
        let mut action = None;
        let mut entered = false;
        ui.horizontal(|ui| {
            let title = self.editing.map_or_else(
                || tr("Nový bod").into(),
                |i| trf("Upravit bod {}", &[&(i + 1)]),
            );
            ui.label(RichText::new(title).font(bold(13.)));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let used = self.updated(current, &Action::Save).chars().count();
                let mut count = RichText::new(format!("{used} / {RULES_LIMIT}"))
                    .size(11.5)
                    .weak();
                if used > RULES_LIMIT {
                    count = count.color(ui.visuals().error_fg_color)
                }
                ui.label(count)
                    .on_hover_text(tr("Počet znaků v celé Bibli po uložení."));
            });
        });
        let id = ui.make_persistent_id(("bible-input", folder, self.generation));
        if ui.memory(|m| m.has_focus(id)) {
            entered = ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
            if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
                self.reset();
                ui.memory_mut(|m| m.surrender_focus(id));
            }
        }
        ScrollArea::vertical()
            .id_salt(("bible-input-scroll", id))
            .max_height(88.)
            .min_scrolled_height(44.)
            .show(ui, |ui| {
                let editor = ui.add(
                    TextEdit::multiline(&mut self.text)
                        .id(id)
                        .hint_text(tr("Např. Odpovídej stručně a česky."))
                        .desired_rows(3)
                        .desired_width(f32::INFINITY),
                );
                if editor.changed() {
                    self.error.clear();
                }
                if std::mem::take(&mut self.focus) {
                    editor.request_focus()
                }
            });
        ui.horizontal(|ui| {
            let enabled = !self.text.trim().is_empty();
            let label = if self.editing.is_some() {
                tr("Uložit")
            } else {
                tr("Přidat")
            };
            if ui.add_enabled(enabled, Button::new(label)).clicked() || (entered && enabled) {
                action = Some(Action::Save);
            }
            if self.editing.is_some() || !self.text.is_empty() {
                if ui.button(tr("Zrušit")).clicked() {
                    self.reset();
                }
            } else if self.undo.is_some() {
                ui.weak(tr("Uloženo"));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .small_button(tr("Vrátit"))
                        .on_hover_text(tr("Vrátit poslední změnu v této Bibli"))
                        .clicked()
                    {
                        action = Some(Action::Undo);
                    }
                });
            }
        });
        if !self.error.is_empty() {
            ui.colored_label(ui.visuals().error_fg_color, tr(&self.error));
        }
        ui.small(tr("Enter uloží. Shift + Enter přidá další řádek."));
        action
    }

    fn point(&mut self, ui: &mut Ui, index: usize, text: &str, count: usize) -> Option<Action> {
        let selected = self.editing == Some(index);
        let ink = ui.visuals().hyperlink_color;
        let border = if selected {
            Stroke::new(1_f32, ink)
        } else {
            Stroke::NONE
        };
        let mut action = None;
        let card = Frame::new()
            .fill(raised(ui))
            .corner_radius(8)
            .inner_margin(9)
            .stroke(border)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.x = 5.;
                ui.horizontal_top(|ui| {
                    ui.label(
                        RichText::new(format!("{}.", index + 1))
                            .font(bold(13.))
                            .color(ink),
                    );
                    let w = (ui.available_width() - 34.).max(40.);
                    let can_modify = self.editing.is_none() && self.text.is_empty();
                    let label = ui
                        .allocate_ui_with_layout(vec2(w, 18.), Layout::top_down(Align::Min), |ui| {
                            ui.set_width(w);
                            ui.add(Label::new(text).wrap().sense(Sense::click()))
                        })
                        .inner;
                    let content_click = can_modify
                        && label
                            .on_hover_text(tr("Upravit bod"))
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .clicked();
                    let mut edit = false;
                    ui.add_enabled_ui(can_modify, |ui| {
                        ui.menu_button("•••", |ui| {
                            if ui.button(tr("Upravit")).clicked() {
                                edit = true;
                                ui.close();
                            }
                            if index > 0 && ui.button(tr("Přesunout výš")).clicked() {
                                action = Some(Action::Move(index, index - 1));
                                ui.close();
                            }
                            if index + 1 < count && ui.button(tr("Přesunout níž")).clicked() {
                                action = Some(Action::Move(index, index + 1));
                                ui.close();
                            }
                            if ui.button(tr("Odebrat")).clicked() {
                                action = Some(Action::Remove(index));
                                ui.close();
                            }
                        })
                        .response
                        .on_hover_text(tr("Možnosti bodu"));
                    });
                    if edit || content_click {
                        self.editing = Some(index);
                        self.text = text.to_owned();
                        self.focus = true;
                        self.generation += 1;
                    }
                });
            });
        if self.focus && self.editing == Some(index) {
            card.response.scroll_to_me(None);
        }
        action
    }

    fn show(&mut self, ui: &mut Ui, title: &str, current: &str, folder: &str) -> Option<Action> {
        let items = points(current);
        let mut action = None;
        ui.add(Label::new(RichText::new(title).font(bold(16.))).truncate())
            .on_hover_text(title);
        ui.weak(if folder.is_empty() {
            tr("Platí pro všechny chaty mimo složky OnZy.")
        } else {
            tr("Platí pro všechny chaty v této složce.")
        });
        ui.add_space(3.);
        let available = ui.available_height();
        let footer = if self.error.is_empty() { 197. } else { 231. };
        let list_height = (available - footer).max(73.);
        ScrollArea::vertical().id_salt(("bible-list",folder))
            .auto_shrink([false,false]).max_height(list_height).min_scrolled_height(50.)
            .show(ui, |ui| {
                if items.is_empty() {
                    ui.add_space(10.);
                    ui.strong(tr("Zatím bez pravidel"));
                    ui.weak(tr("Každý požadavek napište na vlastní řádek. Můžete vložit i více bodů najednou."));
                }
                for (i, &text) in items.iter().enumerate() {
                    if let Some(selected) = ui.push_id(i, |ui| self.point(ui, i, text, items.len())).inner {
                        action = Some(selected);
                    }
                    ui.add_space(3.);
                }
            });
        ui.separator();
        let action = self.controls(ui, current, folder).or(action);
        ui.small(tr(
            "Body dostávají i zapojené online modely. Neuvádějte hesla ani přístupové klíče.",
        ));
        action
    }
}

impl App {
    pub(super) fn bible_tab(&mut self, ui: &mut Ui) {
        let h = ui.available_height();
        let reserve = (h * 0.36).min((h - 380.).max(88.)).clamp(76., 360.);
        ui.allocate_ui_with_layout(
            vec2(ui.available_width(), (h - reserve).max(52.)),
            Layout::top_down(Align::Min),
            |ui| {
                self.bible_panel(ui, &self.folder.clone());
            },
        );
        ui.separator();
        ui.label(RichText::new(tr("Kontext chatu")).font(bold(13.)))
            .on_hover_text(tr(
                "Výběr z historie pro další zprávu. Pravidla projektu tím nezměníte.",
            ));
        let parallel =
            self.features.docs.is_empty() && self.classic.parallel && self.can_parallel();
        if parallel || engine::uses_web(&self.skill) || self.building_app() {
            self.features.context = None;
            ui.weak(tr("V tomto režimu se historie nepředává."));
            return;
        }
        let task = self.outgoing.as_deref().unwrap_or(&self.input);
        let archived = list(&self.settings["archived"]);
        let share = self.settings["acrossFolders"] == true;
        let chat = Id::new((&self.folder, &self.thread));
        let project =
            if !self.whole_mac && (self.skill == "agent" || self.automatic_agent(true, false)) {
                self.project.as_deref()
            } else {
                None
            };
        let key = chat.with((
            task,
            self.runs.len(),
            archived,
            &self.folders,
            share,
            project,
        ));
        if self
            .features
            .context
            .as_ref()
            .is_none_or(|preview| preview.key != key)
        {
            self.features.context = Some(Preview {
                key,
                groups: context_points(
                    &self.runs,
                    archived,
                    &self.folders,
                    (&self.thread, task),
                    &self.folder,
                    share,
                    project,
                ),
                expanded: None,
            });
        }
        if let Some(preview) = &mut self.features.context {
            preview.show(ui, chat);
        }
    }

    pub(super) fn bible_panel(&mut self, ui: &mut Ui, folder: &str) {
        let title = if folder.is_empty() {
            tr("Mimo složky")
        } else if let Some(f) = list(&self.folders).iter().find(|f| f["id"] == folder) {
            s(&f["name"])
        } else {
            ui.weak(tr("Složka už neexistuje."));
            return;
        };
        let current = reliability::bible(&self.folders, &self.settings, folder);
        let editor = self.features.bibles.entry(folder.to_owned()).or_default();
        let action = ScrollArea::vertical()
            .id_salt(("bible-panel", folder))
            .auto_shrink([false, false])
            .show(ui, |ui| editor.show(ui, title, current, folder))
            .inner;
        if let Some(action) = action {
            let updated = editor.updated(current, &action);
            let previous = current.to_owned();
            match reliability::save_bible(
                &self.db,
                &mut self.folders,
                &mut self.settings,
                folder,
                &updated,
            ) {
                Ok(()) => {
                    let add = matches!(action, Action::Save) && editor.editing.is_none();
                    editor.reset();
                    editor.focus = add;
                    editor.undo = (!matches!(action, Action::Undo)).then_some(previous);
                    if self.folder == folder {
                        self.features.skip_rules = false;
                    }
                }
                Err(e) => editor.error = e.to_string(),
            }
            ui.ctx().request_repaint();
        }
    }
}

#[cfg(test)]
mod tests;
