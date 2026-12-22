use super::*;
#[cfg(unix)]
use eframe::egui::emath::GuiRounding;
use onzy::lang::{tr, trf};
use std::time::{Duration, Instant};
#[derive(Default, Copy, Clone, PartialEq, Eq)]
pub(super) enum Tab {
    #[default]
    Models,
    Prompts,
    Flow,
    Bible,
    Scripts,
}
#[derive(Default)]
pub(super) struct Classic {
    pub focus: bool,
    pub parallel: bool,
    pub checks: checks::Checks,
    pub logo: Option<TextureHandle>,

    pub vision: bool,
    pub naming: Option<String>,
    pub monthly: bool,
    pub tab: Tab,
    pub flow: activity::Panel,
    pub preview_thinking: bool,
    pub orbit: orbit::Orbit,
    pub(super) confirm_model: Option<(&'static str, String, String)>,
    pub model_filter: Option<usize>,
    pub section: usize,
    pub history: HashMap<PathBuf, TextureHandle>,
    pub thumbs: HashMap<PathBuf, TextureHandle>,
    pub refresh: Option<Instant>,
    pub template: bool,
}
pub(super) fn model_label<'a>(
    id: &'a str,
    local: bool,
    local_name: impl FnOnce() -> &'a str,
) -> &'a str {
    match id {
        "auto" => "Copilot",
        "gpt-6.3-astra" => "GPT-6.3 Astra",
        "gpt-6.2-sol" => "GPT-6.2 Sol",
        "gpt-6.1-terra" => "GPT-6.1 Terra",
        "gpt-6-luna" => "GPT-6 Luna",
        "gpt-5.6-luna" => "GPT-5.6 Luna",
        "gpt-6-astra" => "GPT-6 Astra",
        "gpt-6-sol" => "GPT-6 Sol",
        "gpt-6.1-sol" => "GPT-6.1 Sol",
        "gpt-6.2-astra" => "GPT-6.2 Astra",
        "gemini-4-hydrogen-medium" => "Gemini 4 Hydrogen",
        "gemini-helium-medium" => "Gemini Helium",
        "opus" | "sonnet" | "haiku" if !local => claude_model(id).label,
        _ if local => local_name(),
        _ => online::lookup(id).map_or(id, |m| m.name),
    }
}
// Keep the same click and confirmation path as the model name and star.
fn claude_control(ui: &mut Ui, family: &str, selected: bool, reduce_motion: bool) -> Response {
    let model = claude_model(family);
    let role = tr(routing::model_specialty("claude", family));
    let dark = ui.visuals().dark_mode;
    let width = ui.available_width();
    let text = ui.painter().layout(
        role.into(),
        FontId::proportional(11.5),
        ui.visuals().weak_text_color(),
        (width - 56.).max(1.),
    );
    let (row, response) =
        ui.allocate_exact_size(vec2(width, (text.size().y + 4.).max(22.)), Sense::click());
    response.widget_info(|| {
        WidgetInfo::selected(WidgetType::Checkbox, ui.is_enabled(), selected, model.label)
    });
    let t = if reduce_motion {
        if selected { 1. } else { 0. }
    } else {
        ui.ctx().animate_bool(response.id.with(family), selected)
    };
    let track = Rect::from_center_size(row.right_center() - vec2(15., 0.), vec2(30., 17.));
    let fill = if selected {
        orbit::color_for(0, family, dark)
    } else {
        color(dark, 0xb9b9b5, 0x60605e)
    };
    ui.painter().rect_filled(track, 9, fill);
    ui.painter().circle_filled(
        track.left_center() + vec2(8.5 + 13. * t, 0.),
        6.5,
        Color32::WHITE,
    );
    if response.has_focus() || response.hovered() {
        ui.painter().rect_stroke(
            track.expand(1.5),
            10,
            Stroke::new(1_f32, ui.visuals().text_color()),
            StrokeKind::Outside,
        );
    }
    let indent = 11. + ui.spacing().item_spacing.x;
    ui.painter().galley(
        row.left_center() + vec2(indent, -text.size().y * 0.5),
        text,
        ui.visuals().weak_text_color(),
    );
    response
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(model.id)
}

pub(super) fn local_path(v: &V) -> Option<PathBuf> {
    url::Url::parse(s(v)).ok()?.to_file_path().ok()
}
pub(super) fn color(dark: bool, light: u32, night: u32) -> Color32 {
    let n = if dark { night } else { light };
    Color32::from_rgb((n >> 16) as u8, (n >> 8) as u8, n as u8)
}
pub(super) fn raised(ui: &Ui) -> Color32 {
    color(ui.visuals().dark_mode, 0xf0f0ec, 0x2f2f2b)
}
#[cfg(windows)]
pub(super) use crate::win::symbol;
#[cfg(unix)]
pub(super) fn symbol(ui: &Ui, name: &str, center: Pos2, size: f32, c: Color32) {
    let pixels = (size * ui.ctx().pixels_per_point()).round().max(1.) as u32;
    let id = Id::new(("symbol", name, pixels));
    let tex = ui
        .ctx()
        .data(|d| d.get_temp::<TextureHandle>(id))
        .or_else(|| {
            let tex =
                ui.ctx()
                    .load_texture(name, platform::symbol(name, pixels)?, Default::default());
            ui.ctx().data_mut(|d| d.insert_temp(id, tex.clone()));
            Some(tex)
        });
    if let Some(t) = tex {
        let dims = t.size_vec2() / ui.ctx().pixels_per_point();
        ui.painter().image(
            t.id(),
            Rect::from_min_size(
                (center - dims * 0.5).round_to_pixels(ui.ctx().pixels_per_point()),
                dims,
            ),
            Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
            c,
        );
    } else {
        ui.painter().text(
            center,
            Align2::CENTER_CENTER,
            "+",
            FontId::proportional(size),
            c,
        );
    }
}
pub(super) fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("Bold".into()))
}
fn section_label(ui: &mut Ui, title: &str) {
    ui.add_space(11.);
    ui.horizontal(|ui| {
        ui.add_space(7.);
        ui.label(RichText::new(title).font(bold(12.)).weak());
    });
    ui.add_space(3.);
}
pub(super) fn row(ui: &mut Ui, image: &str, title: &str, hint: &str, selected: bool) -> Response {
    let h = if hint.is_empty() { 33. } else { 43. };
    let (r, res) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click());
    res.widget_info(|| {
        WidgetInfo::selected(
            WidgetType::SelectableLabel,
            ui.is_enabled(),
            selected,
            title,
        )
    });
    if ui.is_rect_visible(r) {
        let dark = ui.visuals().dark_mode;
        if selected || res.hovered() || res.has_focus() {
            ui.painter().rect_filled(
                r,
                8,
                if selected {
                    color(dark, 0xe0e0db, 0x3e3e39)
                } else {
                    raised(ui)
                },
            );
        }
        let muted = color(dark, 0x686863, 0xb2b2aa);
        let y = r.center().y - if hint.is_empty() { 0. } else { 7.5 };
        symbol(
            ui,
            image,
            pos2(r.left() + 16., r.center().y),
            15.,
            if selected {
                ui.visuals().hyperlink_color
            } else {
                muted
            },
        );
        let left = r.left() + 34.;
        let text = title
            .chars()
            .take(140)
            .collect::<String>()
            .replace(['\n', '\r'], " ");
        let mut job = eframe::egui::text::LayoutJob::simple_singleline(
            text,
            FontId::proportional(13.5),
            ui.visuals().text_color(),
        );
        job.wrap = eframe::egui::text::TextWrapping::truncate_at_width((r.width() - 40.).max(1.));
        let label = ui.painter().layout_job(job);
        ui.painter().galley(
            pos2(left, y - label.size().y * 0.5),
            label,
            ui.visuals().text_color(),
        );
        if !hint.is_empty() {
            let mut line = eframe::egui::text::LayoutJob::simple_singleline(
                hint.to_owned(),
                FontId::proportional(11.5),
                muted,
            );
            line.wrap =
                eframe::egui::text::TextWrapping::truncate_at_width((r.width() - 40.).max(1.));
            let detail = ui.painter().layout_job(line);
            ui.painter()
                .galley(pos2(left, y + 15. - detail.size().y * 0.5), detail, muted);
        }
    }
    res.on_hover_cursor(CursorIcon::PointingHand)
}
pub(crate) fn icon(ui: &mut Ui, name: &str, hint: &str, on: bool) -> bool {
    icon_button(ui, name, hint, on, 27., 16.)
}
fn toolbar_icon(ui: &mut Ui, name: &str, hint: &str, on: bool) -> bool {
    icon_button(ui, name, hint, on, 35., 22.)
}
fn icon_button(ui: &mut Ui, name: &str, hint: &str, on: bool, width: f32, size: f32) -> bool {
    let (r, response) = ui.allocate_exact_size(vec2(width, width.max(28.)), Sense::click());
    if response.hovered() || on {
        ui.painter().rect_filled(r, 7, ui.visuals().faint_bg_color);
    }
    symbol(
        ui,
        name,
        r.center(),
        size,
        if on {
            ui.visuals().hyperlink_color
        } else {
            ui.visuals().text_color()
        },
    );
    response
        .on_hover_text(hint)
        .on_hover_cursor(CursorIcon::PointingHand)
        .clicked()
}
pub(super) fn segment(ui: &mut Ui, value: &mut V, choices: &[(&str, &str)]) {
    sized_segment(ui, value, choices, 62.);
}
fn sized_segment(ui: &mut Ui, value: &mut V, choices: &[(&str, &str)], button_width: f32) {
    Frame::new()
        .fill(color(ui.visuals().dark_mode, 0xdfdfdc, 0x444440))
        .corner_radius(6)
        .inner_margin(1)
        .show(ui, |ui| {
            ui.spacing_mut().interact_size.y = 20.;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.;
                for &(key, title) in choices {
                    let (r, response) =
                        ui.allocate_exact_size(vec2(button_width, 20.), Sense::click());
                    if response.clicked() {
                        *value = json!(key)
                    }
                    if value == key {
                        ui.painter().rect_filled(
                            r,
                            5,
                            color(ui.visuals().dark_mode, 0xffffff, 0x72726e),
                        );
                    }
                    ui.painter().text(
                        r.center(),
                        Align2::CENTER_CENTER,
                        title,
                        FontId::proportional(12.),
                        ui.visuals().text_color(),
                    );
                }
            });
        });
}
pub(super) fn answer(ui: &mut Ui, text: &str) {
    let mut block = None;
    for line in text.lines() {
        if line.trim_start().starts_with("\x60\x60\x60") {
            if let Some(code) = block.take() {
                code_block(ui, code)
            } else {
                block = Some(String::new())
            }
        } else if let Some(code) = &mut block {
            code.push_str(line);
            code.push('\n');
        } else if line.starts_with('#') {
            ui.add(
                Label::new(
                    RichText::new(line.trim_start_matches('#').trim())
                        .size(18.)
                        .strong(),
                )
                .wrap(),
            );
        } else if line.is_empty() {
            ui.add_space(4.);
        } else {
            let mut job = text::LayoutJob::default();
            let line = line
                .strip_prefix("- ")
                .map(|s| format!("•  {s}"))
                .unwrap_or_else(|| line.to_owned());
            for (i, p) in line.split("**").enumerate() {
                job.append(
                    p,
                    0.,
                    TextFormat {
                        font_id: FontId::proportional(if i % 2 == 0 { 15. } else { 16. }),
                        color: if i % 2 == 0 {
                            ui.visuals().text_color()
                        } else {
                            ui.visuals().strong_text_color()
                        },
                        ..Default::default()
                    },
                )
            }
            ui.add(Label::new(job).wrap());
        }
    }
    if let Some(code) = block {
        code_block(ui, code)
    }
}
fn code_block(ui: &mut Ui, code: String) {
    Frame::new()
        .fill(raised(ui))
        .corner_radius(10)
        .inner_margin(10)
        .show(ui, |ui| {
            if ui.small_button(tr("Kopírovat kód")).clicked() {
                ui.ctx().copy_text(code.clone())
            }
            ui.add(Label::new(RichText::new(code.trim_end()).monospace()).wrap());
        });
}
fn quota_row(ui: &mut Ui, label: &str, used: f64, reset: i64, now: i64) {
    let label = tr(label);
    let (r, response) = ui.allocate_exact_size(vec2(ui.available_width(), 17.), Sense::hover());
    let fg = ui.visuals().text_color();
    let accent = if used >= 90. {
        ui.visuals().warn_fg_color
    } else {
        ui.visuals().hyperlink_color
    };
    let p = ui.painter();
    let label_rect = p.text(
        r.left_center(),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(11.),
        fg,
    );
    let track_left = (label_rect.right() + 5.).max(r.left() + 42.);
    let track = Rect::from_min_max(
        pos2(track_left, r.center().y - 2.),
        pos2(r.left() + 88., r.center().y + 2.),
    );
    p.rect_filled(track, 2, color(ui.visuals().dark_mode, 0xdededa, 0x444442));
    if used > 0. {
        p.rect_filled(
            Rect::from_min_size(
                track.min,
                vec2(track.width() * (used as f32 / 100.).clamp(0., 1.), 4.),
            ),
            2,
            accent,
        );
    }
    p.text(
        r.left_center() + vec2(140., 0.),
        Align2::RIGHT_CENTER,
        accounts::percent(used),
        FontId::proportional(11.),
        fg,
    );
    p.text(
        r.right_center(),
        Align2::RIGHT_CENTER,
        accounts::countdown(reset, now),
        FontId::proportional(11.),
        fg,
    );
    if let Some(time) = chrono::DateTime::from_timestamp(reset, 0) {
        response.on_hover_text(trf(
            "Vyčerpáno {} · obnova {}",
            &[
                &(accounts::percent(used)),
                &(time
                    .with_timezone(&chrono::Local)
                    .format(onzy::lang::current().date_time())),
            ],
        ));
    }
}

pub(super) fn token_count(saved: u64, live: Option<u64>) -> String {
    match live {
        Some(n) => format!("≈{}", onzy::lang::integer(saved.saturating_add(n))),
        None => onzy::lang::integer(saved),
    }
}

impl App {
    fn set_tool(&mut self, key: &str, enabled: bool) {
        engine::set_tool(&mut self.skill, key, enabled);
        if !engine::uses_web(&self.skill) {
            self.playwright = None;
        } else if key == "playwright" && enabled {
            self.playwright = Some(connectors::playwright::Plugin::start());
        }
    }

    pub(super) fn attach(&mut self, path: PathBuf) {
        if self.project.is_none() {
            self.project = Some(path)
        } else if !self
            .project
            .iter()
            .chain(&self.more)
            .any(|p| path.starts_with(p) || p.starts_with(&path))
            && self.more.len() < 11
        {
            self.more.push(path)
        }
    }
    fn choose(&mut self) {
        if let Some(paths) = rfd::FileDialog::new().pick_folders() {
            for p in paths {
                self.attach(p)
            }
        }
    }
    pub(super) fn welcome(&mut self, ui: &mut Ui) {
        let height = 220.;
        ui.add_space(((ui.available_height() - height) / 2.).max(0.));
        ui.vertical_centered(|ui| {
            if let Some(logo) = &self.classic.logo {
                ui.image((logo.id(), Vec2::splat(56.)));
                ui.add_space(5.);
            }
            ui.label(
                RichText::new(tr("Co dnes uděláme?"))
                    .font(bold(30.))
                    .strong(),
            );
            ui.add_space(11.);
            for (i, (name, title, col)) in [
                (
                    "folder.badge.gearshape",
                    tr("Zkontrolovat projekt"),
                    0x198bff,
                ),
                (
                    "bubble.left.and.bubble.right",
                    tr("Upřesnit zadání"),
                    0xb54bd9,
                ),
            ]
            .into_iter()
            .enumerate()
            {
                let (r, res) = ui.allocate_exact_size(
                    vec2(310_f32.min(ui.available_width()), 40.),
                    Sense::click(),
                );
                ui.painter().rect_filled(
                    r,
                    13,
                    if res.hovered() {
                        ui.visuals().widgets.hovered.bg_fill
                    } else {
                        raised(ui)
                    },
                );
                symbol(
                    ui,
                    name,
                    r.left_center() + vec2(23., 0.),
                    18.,
                    color(false, col, 0),
                );
                ui.painter().text(
                    r.left_center() + vec2(46., 0.),
                    Align2::LEFT_CENTER,
                    title,
                    FontId::proportional(14.),
                    ui.visuals().text_color(),
                );
                symbol(
                    ui,
                    "chevron.right",
                    r.right_center() - vec2(16., 0.),
                    10.,
                    ui.visuals().weak_text_color(),
                );
                if res.clicked() && self.rx.is_none() {
                    match i {
                        0 => {
                            self.choose();
                            if self.project.is_some() {
                                self.input =
                                    tr("Projdi projekt a doporuč konkrétní zlepšení.").into();
                            }
                        }
                        _ => self.skill = "grilling".into(),
                    }
                    self.classic.focus = true;
                }
            }
        });
    }
    pub(super) fn history_header(&mut self, ui: &mut Ui) {
        ui.add(
            TextEdit::singleline(&mut self.filter)
                .hint_text(tr("Hledat v historii"))
                .margin(Margin::symmetric(8, 5))
                .desired_width(f32::INFINITY),
        );
        ui.horizontal(|ui| {
            let (r, res) =
                ui.allocate_exact_size(vec2(ui.available_width() - 36., 33.), Sense::click());
            if self.thread.is_empty() || res.hovered() {
                ui.painter().rect_filled(r, 8, raised(ui));
            }
            symbol(
                ui,
                "square.and.pencil",
                r.left_center() + vec2(18., 0.),
                15.,
                ui.visuals().text_color(),
            );
            ui.painter().text(
                r.left_center() + vec2(35., 0.),
                Align2::LEFT_CENTER,
                tr("Nový úkol"),
                FontId::proportional(14.),
                ui.visuals().text_color(),
            );
            if res.clicked() {
                self.new_chat()
            }
            if icon(ui, "folder.badge.plus", tr("Nová složka"), false) {
                self.classic.naming = Some(String::new());
                self.new_folder.clear()
            }
        });
        ui.weak(tr("Složky"));
        if list(&self.folders).is_empty()
            && ui
                .add(Button::new(tr("+   Vytvořit první složku")).frame(false))
                .clicked()
        {
            self.classic.naming = Some(String::new());
            self.new_folder.clear()
        }
        if let Some(uid) = self.classic.naming.clone() {
            ui.horizontal(|ui|{
 let resp=ui.add(TextEdit::singleline(&mut self.new_folder).hint_text(tr("Název složky")).desired_width(ui.available_width()-78.));
 if (ui.small_button(tr("Uložit")).clicked()||resp.lost_focus()&&ui.input(|i|i.key_pressed(Key::Enter)))&&!self.new_folder.trim().is_empty(){
 let name=self.new_folder.trim().to_owned();
 if uid.is_empty(){let uid=id();if let Some(a)=self.folders.as_array_mut(){a.push(json!({"id":uid,"name":name,"workspace":uid,"threads":[],"collapsed":false}));}
 self.select(String::new());self.folder=uid;
 }else if let Some(f)=self.folders.as_array_mut().and_then(|fs|fs.iter_mut().find(|f|f["id"]==uid)){f["name"]=json!(name)}
 self.classic.naming=None;self.save("slozky.json")
 }
 if ui.small_button("×").clicked(){self.classic.naming=None}
 });
        }
    }
    pub(super) fn library_panel(&mut self, ui: &mut Ui) {
        ui.allocate_ui_with_layout(
            vec2(ui.available_width(), 32.),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.spacing_mut().item_spacing.x = 3.;
                let w = (ui.available_width() - 42.) / 5.;
                for (tab, label) in [
                    (Tab::Models, tr("Modely")),
                    (Tab::Prompts, tr("Prompty")),
                    (Tab::Flow, tr("Průběh")),
                    (Tab::Bible, tr("Bible")),
                    (Tab::Scripts, tr("Skripty")),
                ] {
                    let (r, response) = ui.allocate_exact_size(vec2(w, 32.), Sense::click());
                    if response.clicked() {
                        self.classic.tab = tab;
                    }
                    let selected = self.classic.tab == tab;
                    if selected || response.hovered() {
                        ui.painter().rect_filled(
                            r,
                            8,
                            if selected {
                                color(ui.visuals().dark_mode, 0xffffff, 0x42423f)
                            } else {
                                raised(ui)
                            },
                        );
                    }
                    ui.painter().text(
                        r.center(),
                        Align2::CENTER_CENTER,
                        label,
                        {
                            let width = ui
                                .painter()
                                .layout_no_wrap(
                                    label.to_owned(),
                                    bold(13.),
                                    ui.visuals().text_color(),
                                )
                                .size()
                                .x;
                            bold((13. * (w - 4.) / width).clamp(8., 13.))
                        },
                        if selected {
                            ui.visuals().text_color()
                        } else {
                            ui.visuals().weak_text_color()
                        },
                    );
                    response.widget_info(|| {
                        WidgetInfo::selected(WidgetType::SelectableLabel, true, selected, label)
                    });
                    response.on_hover_cursor(CursorIcon::PointingHand);
                }
                if icon(ui, "xmark", tr("Skrýt postranní panel"), false) {
                    self.library = false
                }
            },
        );
        ui.add_space(6.);
        match self.classic.tab {
            Tab::Prompts => {
                ui.add_enabled_ui(self.rx.is_none(), |ui| self.prompts(ui));
            }
            Tab::Models => self.usage(ui),
            Tab::Bible => self.bible_tab(ui),
            Tab::Scripts => self.scripts_tab(ui),
            Tab::Flow => self.classic.flow.show(
                ui,
                &self.tools.connectors.trace,
                &self.panels.trace,
                &self.settings,
                &self.stop,
            ),
        }
    }
    fn usage(&mut self, ui: &mut Ui) {
        const SERVICES: [&str; 4] = ["Claude", "ChatGPT", "Free", "Local"];
        let filter = &mut self.classic.model_filter;
        let mut start = false;
        let height = 26.;
        let gap = 6.;
        let test_width = 46.;
        let width = ui.available_width();
        // ComboBox::width is a minimum. A translated test button or date
        // can grow, so reserve the measured date and give services the rest.
        let period_width = [tr("Dnes"), tr("Měsíc")]
            .into_iter()
            .map(|text| {
                let style = TextStyle::Button.resolve(ui.style());
                let size = ui
                    .painter()
                    .layout_no_wrap(text.into(), style, ui.visuals().text_color())
                    .size();
                size.x.ceil()
                    + ui.spacing().button_padding.x * 2.
                    + ui.spacing().icon_width
                    + ui.spacing().icon_spacing
                    + 1.
            })
            .fold(78., f32::max);
        ui.allocate_ui_with_layout(vec2(width,height),Layout::left_to_right(Align::Center),|ui|{
            ui.spacing_mut().item_spacing.x=gap;
            ui.spacing_mut().interact_size.y=height;
            let test=Button::new(RichText::new(tr("Test")).strong()).min_size(vec2(test_width,height));
            start=ui.add_enabled(self.rx.is_none() && !self.panels.busy(),test)
                .on_hover_text(tr("Ověří i funkce aplikace včetně průběhu úloh na zkušebních datech. Otestuje všechny modely povolených služeb bez ohledu na Effort. Čerpá i placené kvóty. U médií ověří instalaci."))
                .clicked();
            let service_width = (ui.available_width() - period_width - gap).max(1.);
            ComboBox::from_id_salt("model_filter")
                .width(service_width)
                .truncate()
                .selected_text(filter.map_or(tr("Všechny služby"), |i| SERVICES[i]))
                .show_ui(ui, |ui| {
                    ui.selectable_value(filter, None, tr("Všechny služby"));
                    for (i, name) in SERVICES.iter().enumerate() {
                        ui.selectable_value(filter, Some(i), *name);
                    }
                });
            ComboBox::from_id_salt("period")
                .width(period_width)
                .selected_text(if self.classic.monthly {tr("Měsíc")} else {tr("Dnes")})
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.classic.monthly, false, tr("Dnes"));
                    ui.selectable_value(&mut self.classic.monthly, true, tr("Tento měsíc"));
                });
        });
        ui.add_space(5.);
        if !self.features.last_report.is_empty()
            && ui.small_button(tr("Výsledky posledního testu")).clicked()
        {
            self.features.report = Some(self.features.last_report.clone());
        }
        if start {
            self.start_check(ui.ctx());
        }
        ui.horizontal(|ui| {
            for (key, label, hint) in [
                (
                    "graphify",
                    "Graphify",
                    tr("Vyžaduje složku projektu. Vytvoří mapu kódu."),
                ),
                (
                    "playwright",
                    "Playwright",
                    tr("Vyžaduje schválenou doménu. S Graphify lze připojit projekt."),
                ),
            ] {
                let mut checked = if key == "graphify" {
                    engine::uses_graph(&self.skill)
                } else {
                    engine::uses_web(&self.skill)
                };
                if ui
                    .checkbox(&mut checked, label)
                    .on_hover_text(hint)
                    .changed()
                {
                    self.set_tool(key, checked);
                }
            }
        });
        let filter = self.classic.model_filter;
        let period = usize::from(self.classic.monthly);
        let mut rows = [vec![], vec![], vec![], vec![]];
        let cfg = self.runtime_settings();
        for (i, (key, _)) in engine::MODEL_GROUPS.into_iter().enumerate() {
            rows[i.min(2)].extend(
                engine::names_for(&cfg, key)
                    .into_iter()
                    .map(|name| (name, 0)),
            );
        }
        rows[2].splice(..0, online::selected(&cfg).map(|m| (m.id, 0)));
        let LiveModels {
            tokens: mut live,
            mut active,
            ..
        } = live_models();
        if self.classic.preview_thinking {
            live.insert("sonnet".into(), 1238);
            live.insert("gpt-6.2-sol".into(), 854);
            active.insert("sonnet".into());
            active.insert("gpt-6.2-sol".into());
        }
        if self.rx.is_some() {
            ui.ctx().request_repaint_after(Duration::from_millis(350));
        }
        for m in &self.panels.models {
            if m["installed"] == true && m["ready"] == true && engine::permitted(&cfg, "local") {
                rows[3].push((s(&m["source"]), 0))
            }
        }
        let mut historical = [0u64; 4];
        for (name, tot) in &self.totals {
            let i = if name.ends_with(":free") || online::lookup(name).is_some() {
                2
            } else if rows[3].iter().any(|(key, _)| key == name) {
                3
            } else if ["claude", "opus", "sonnet", "haiku"]
                .iter()
                .any(|k| name.contains(k))
            {
                0
            } else if name.starts_with("gpt-") {
                if name.contains("oss") { 3 } else { 1 }
            } else if name.contains("gemini") || name.contains("copilot") || name == "auto" {
                2
            } else {
                3
            };
            if let Some(row) = rows[i]
                .iter_mut()
                .find(|(k, _)| k == name || i == 0 && name.split('-').any(|p| p == *k))
            {
                row.1 += tot[period]
            } else if i != 3 {
                historical[i] += tot[period];
            }
        }
        let mut rings = Vec::new();
        let dark = ui.visuals().dark_mode;
        for (service, group) in rows.iter().enumerate() {
            for &(name, _) in group {
                if !rings.iter().any(|r: &orbit::Ring| r.name == name) {
                    rings.push(orbit::Ring::new(
                        name,
                        active.contains(name),
                        orbit::color_for(service, name, dark),
                    ));
                }
            }
        }
        let now = chrono::Utc::now().timestamp();
        let candidates = self.candidates();
        let mut change = None;
        let local_ids = rows[3]
            .iter()
            .map(|(id, _)| id.to_string())
            .collect::<Vec<_>>();
        let top = engine::lead_model(&cfg, &candidates, &local_ids);
        let mode = s(&self.settings["effort"]);
        let heading = if self.panels.busy() && rows.iter().all(Vec::is_empty) {
            self.panels.notice.clone()
        } else if candidates.is_empty() {
            trf("{} · Vyberte model", &[&(mode)])
        } else {
            trf(
                "{} · Zapnuto {}  ·  ★ Plán a kontrola",
                &[&(mode), &(candidates.len())],
            )
        };
        ui.add(Label::new(RichText::new(heading).size(12.).strong()).truncate()).on_hover_text(tr("Kliknutím na název změníte výběr pro tento režim. Hvězdu má první zapnutý model vybrané služby Claude nebo ChatGPT. Pokud žádný není zapnutý, rozhoduje pořadí nabídky a u místních modelů vhodnost pro kontrolu. Filtr služeb nemění pořadí."));
        let mut open_local = None;
        ScrollArea::vertical()
            .id_salt(("models", filter))
            .max_height((ui.available_height() - 186.).max(70.))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width(ui.available_width()-8.);
                ui.spacing_mut().item_spacing.y = 3.;
                for (i, name) in SERVICES.into_iter().enumerate() {
                    if filter.is_some_and(|index| index != i) {
                        continue;
                    }
                    ui.horizontal(|ui| {
                        if ui
                            .add(Button::new(RichText::new(name).font(bold(13.))).frame(false))
                            .clicked()
                        {
                            match i {
                                3 => open_local = Some(false),
                                2 => self.free_catalog.open=true,
                                _ => self.panels.accounts = true,
                            }
                        }
                        if i==2 && ui.small_button(tr("Katalog")).clicked(){self.free_catalog.open=true;}
                        if i == 3 && ui.small_button(tr("Katalog")).clicked() {
                            open_local = Some(true)
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let total=historical[i]+rows[i].iter().map(|(key,n)| n+live.get(*key).copied().unwrap_or_default()).sum::<u64>();
                            let response=counter::draw(ui,("service",period,i),total,bold(12.), self.settings["reduceMotion"]==true);
                            if rows[i].iter().any(|(key,_)|live.contains_key(*key)){
                                response.on_hover_text(tr("Spotřeba zahrnuje průběžný odhad."));
                            }
                        });
                    });
                    if historical[i]>0{
                        ui.weak(trf("Dřívější modely · {} tokenů", &[&onzy::lang::integer(historical[i])])).on_hover_text(tr("Spotřeba modelů mimo aktuální nabídku je započtená v součtu služby."));
                    }
                    if i < 2 {
                        let profiles = || {
                            self.panels
                                .profiles
                                .iter()
                                .filter(|(k, _, v)| k.eq_ignore_ascii_case(name) && v.signed)
                        };
                        let count = profiles().count();
                        for (_, index, st) in profiles() {
                            let plan = st.plan.as_deref().unwrap_or(tr("Tarif neuveden"));
                            let prefix = if count > 1 {
                                trf("Účet {} · ", &[&(index + 1)])
                            } else {
                                String::new()
                            };
                            ui.label(RichText::new(format!("{prefix}{plan}")).font(bold(11.5)))
                                .on_hover_text(&st.label);
                            for label in ["5 h", "Týden"] {
                                if let Some((_, used, reset, _)) =
                                    st.limits.iter().find(|l| l.3.is_empty() && l.0 == label)
                                {
                                    quota_row(ui, label, *used, *reset, now);
                                } else {
                                    ui.small(trf("{} · limit neuveden", &[&tr(label)]));
                                }
                            }
                        }
                    }
                    if i == 2 {
                        for (key, label) in [("gemini", "Gemini"), ("copilot", "Copilot")] {
                            if let Some((_, _, st)) =
                                self.panels.profiles.iter().find(|(k, _, _)| *k == key)
                            {
                                if st.limits.is_empty() {
                                    ui.small(trf("{} · kvóta nedostupná", &[&(label)]));
                                } else {
                                    ui.small(label);
                                    for (title, p, reset, _) in &st.limits {
                                        quota_row(ui, title, *p, *reset, now);
                                    }
                                }
                            }
                        }
                    }
                    if i == 3 && rows[i].is_empty() {
                        ui.weak(tr("Žádné stažené modely"));
                    }
                    for (model, n) in &rows[i] {
                        let service=engine::service_for(i,model);
                        let selected=engine::selected(&self.settings,service,model);
                        ui.horizontal(|ui| {
                            let running = active.contains(*model);
                            let text_model=i!=3||self.panels.models.iter().any(|m|m["source"]==*model && m["engine"]=="Ollama");
                            let enabled=candidates.iter().any(|m|m["provider"]==service&&m["model"]==*model);
                            let can_toggle=text_model;
                            let review=top.as_ref().is_some_and(|m|m["provider"]==service&&m["model"]==*model);
                            let (mark, mark_response) = ui.allocate_exact_size(
                                vec2(11., 16.),
                                if can_toggle{Sense::click()}else{Sense::hover()},
                            );
                            let accent=orbit::color_for(i,model,dark);
                            let intensity=orbit::highlight(ui,mark,ui.make_persistent_id(("model-active",i,*model)),running,accent,self.settings["reduceMotion"]==true);
                            if review{
                                ui.painter().text(mark.center(),Align2::CENTER_CENTER,"★",FontId::proportional(14.+intensity),accent);
                            }else{
                                ui.painter().rect_filled(Rect::from_center_size(mark.center(),vec2(11.,3.+2.*intensity)),2.,if enabled {accent}else{accent.gamma_multiply(0.35+0.65*intensity)});
                            }
                            if can_toggle && mark_response.clicked(){change=Some((service,model.to_string()));}
                            let local_name = || {
                                self.panels
                                    .models
                                    .iter()
                                    .find(|item| item["source"] == *model)
                                    .map(|item| s(&item["name"]))
                                    .unwrap_or(model)
                            };
                            let label = model_label(model, i==3, local_name);
                            ui.allocate_ui_with_layout(
                                vec2((ui.available_width()-78.).max(60.),16.),
                                Layout::left_to_right(Align::Center),
                                |ui| {
                                    self.classic.checks.mark(ui,model,label);
                                    let text=RichText::new(label).size(12.);
                                    let text=if enabled || running{text.strong().color(ui.visuals().strong_text_color())}else{text.weak()};
                                    let mut tip=if !text_model{tr("Mediální model se používá v nástroji Local.")}else if !engine::permitted(&self.settings,service){tr("Kliknutím povolíte službu a vyberete model.")}else if !selected && self.settings["effort"]=="Free" && matches!(service,"claude"|"chatgpt"|"copilot"){tr("Zapnutí může čerpat předplatné.")}else if selected&&!enabled{tr("Zapnuto, ale model nepodporuje aktuální typ úlohy. Kliknutím vypnete.")}else if review{tr("Plánování a závěrečná kontrola · kliknutím vypnete")}else if enabled{tr("Kliknutím vypnete model")}else{tr("Kliknutím zapnete model")};
                                    let pause=if i==2 {availability::paused(model)} else {None};
                                    if let Some(reason)=pause.as_deref(){tip=reason;}
                                    let request_id = if service == "claude" { claude_model(model).id } else { model };
                                    let response=ui.add(Label::new(text).truncate().sense(if can_toggle{Sense::click()}else{Sense::hover()})).on_hover_text(format!("{request_id}\n{tip}"));
                                    if can_toggle&&response.on_hover_cursor(CursorIcon::PointingHand).clicked(){change=Some((service,model.to_string()));}
                                },
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let extra = live.get(*model).copied();
                                let response = counter::draw(
                                    ui,
                                    ("model", period, i, *model),
                                    *n + extra.unwrap_or_default(),
                                    if running {
                                        bold(11.5)
                                    } else {
                                        FontId::proportional(11.5)
                                    }, self.settings["reduceMotion"]==true,
                                );
                                if extra.is_some(){
                                    response.on_hover_text(tr("Průběžný odhad spotřeby. Po dokončení se zobrazí údaj služby."));
                                }
                            });
                        });
                        if service == "claude" && claude_control(ui,model,selected,self.settings["reduceMotion"]==true).clicked() {
                            change=Some((service,model.to_string()));
                        }
                    }
                }
            });
        ui.separator();
        let busy = self.rx.is_some()
            || self.tools.connectors.running()
            || self.panels.generating
            || self.classic.preview_thinking;
        if self.classic.orbit.draw(
            ui,
            &rings,
            busy,
            self.tools.voice.is_some(),
            self.settings["reduceMotion"] == true,
        ) && !busy
        {
            self.tools.dictate()
        }
        if let Some((service, model)) = change {
            let paid = mode == "Free"
                && matches!(service, "claude" | "chatgpt" | "copilot")
                && !engine::selected(&self.settings, service, &model);
            if paid || !engine::permitted(&self.settings, service) {
                self.classic.confirm_model = Some((service, model, mode.to_string()));
            } else {
                engine::toggle_model(&mut self.settings, service, &model);
                self.save("settings.json");
            }
        }
        if let Some((service, model, mode)) = self.classic.confirm_model.clone() {
            let result = Modal::new(Id::new("enable_effort_model")).show(ui.ctx(), |ui| {
                ui.set_width(330.);
                let label = model_label(&model, service == "local", || &model);
                if modal_heading(ui, &trf("Zapnout {} v režimu {}?", &[&label, &mode])) {
                    ui.close();
                    return;
                }
                if !engine::permitted(&self.settings, service) {
                    ui.label(trf(
                        "Tím také povolíte službu {} v nastavení aplikace pro všechny režimy.",
                        &[&(service)],
                    ));
                }
                if matches!(service, "claude" | "chatgpt" | "copilot") {
                    ui.label(tr(
                        "Úlohy i testy mohou čerpat předplatné nebo placenou kvótu.",
                    ));
                }
                ui.horizontal(|ui| {
                    if ui.button(tr("Zapnout")).clicked() && self.settings["effort"] == mode {
                        if let Some(off) = self.settings["off"].as_array_mut() {
                            off.retain(|v| v != service);
                        }
                        if !engine::selected(&self.settings, service, &model) {
                            engine::toggle_model(&mut self.settings, service, &model);
                        }
                        self.save("settings.json");
                        self.classic.confirm_model = None;
                    }
                    if ui.button(tr("Zrušit")).clicked() {
                        self.classic.confirm_model = None;
                    }
                });
            });
            if result.should_close() {
                self.classic.confirm_model = None;
            }
        }
        if let Some(catalog) = open_local {
            self.panels.local(catalog, ui.ctx(), &self.db);
        }
    }

    fn toolbar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            if let Some(logo) = &self.classic.logo {
                let (frame, _) = ui.allocate_exact_size(vec2(24., 35.), Sense::hover());
                ui.painter().image(
                    logo.id(),
                    Rect::from_center_size(frame.center(), Vec2::splat(24.)),
                    Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                    Color32::WHITE,
                );
            }
            let title = self
                .runs
                .iter()
                .find(|r| thread(r) == self.thread)
                .map(|r| s(&r["task"]))
                .unwrap_or(concat!("OnZy ", env!("CARGO_PKG_VERSION")));
            let center = ui.ctx().content_rect().center().x;
            let left = ui.cursor().left();
            let right = ui.max_rect().right() - 5. * (35. + ui.spacing().item_spacing.x);
            let half = (center - left).min(right - center).max(0.);
            ui.add_space((center - half - left).max(0.));
            ui.add_sized(
                [2. * half, 35.],
                Label::new(RichText::new(title).strong())
                    .truncate()
                    .halign(Align::Center),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if toolbar_icon(
                    ui,
                    "sidebar.right",
                    tr("Modely, prompty, průběh, Bible a skripty"),
                    self.library,
                ) {
                    self.library = !self.library;
                    self.tools.browser.open = false
                }
                if toolbar_icon(ui, "globe", tr("Prohlížeč"), self.tools.browser.open) {
                    self.tools.browser.open = !self.tools.browser.open;
                    self.library = false;
                }
                if toolbar_icon(
                    ui,
                    "puzzlepiece.extension",
                    tr("Konektory, diktování a Stack Overflow"),
                    self.tools.open,
                ) {
                    self.tools.open = !self.tools.open
                }
                if toolbar_icon(ui, "iphone", tr("Telefon"), self.phone.is_some()) {
                    self.classic.section = 5;
                    self.prefs = true
                }
                if toolbar_icon(
                    ui,
                    "cup.and.saucer",
                    tr("Neuspávat počítač"),
                    self.wake.is_some(),
                ) && self.wake.take().is_none()
                {
                    match platform::stay_awake() {
                        Ok(c) => self.wake = Some(c),
                        Err(e) => self.info = e.to_string(),
                    }
                }
            });
        });
    }
    fn prompts(&mut self, ui: &mut Ui) {
        ScrollArea::vertical()
            .id_salt("templates")
            .max_height((ui.available_height() - 62.).max(60.))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.;
                section_label(ui, tr("Dovednosti"));
                for ((key, label), (image, hint)) in SKILLS.iter().skip(1).zip([
                    ("person.crop.circle", tr("Úpravy projektu v pracovní kopii")),
                    ("questionmark.bubble", tr("Otázky, dokud záměr není jasný")),
                    ("character.book.closed", tr("Slovník pojmů a rozhodnutí")),
                ]) {
                    let selected = self.skill == *key;
                    if row(
                        ui,
                        if selected { "checkmark" } else { image },
                        if *key == "agent" {
                            tr("Agent")
                        } else {
                            tr(label)
                        },
                        hint,
                        selected,
                    )
                    .clicked()
                    {
                        self.skill = if selected {
                            String::new()
                        } else {
                            key.to_string()
                        };
                        self.classic.focus = true;
                    }
                }
                let mut remove = None;
                let mut insert = None;
                if !list(&self.prompts).is_empty() {
                    section_label(ui, tr("Moje"));
                    for (i, p) in list(&self.prompts).iter().enumerate() {
                        let text = s(&p["text"]);
                        let response = row(ui, "bookmark", text, "", false).on_hover_text(text);
                        if response.clicked() {
                            insert = Some(text.to_owned())
                        }
                        response.context_menu(|ui| {
                            if ui.button(tr("Odebrat")).clicked() {
                                remove = Some(i);
                                ui.close()
                            }
                        });
                    }
                }
                if let Some(text) = insert {
                    self.insert(&text)
                }
                if let Some(i) = remove
                    && let Some(a) = self.prompts.as_array_mut()
                {
                    a.remove(i);
                    self.save("prompts.json")
                }
                static TEMPLATES: std::sync::OnceLock<V> = std::sync::OnceLock::new();
                let templates = TEMPLATES.get_or_init(|| {
                    serde_json::from_str(include_str!("../templates.json")).expect("šablony")
                });
                for group in ["Psaní", "Kód", "Rozhodování"] {
                    section_label(ui, tr(group));
                    for p in list(&templates[group]) {
                        if row(
                            ui,
                            s(&p["icon"]),
                            tr(s(&p["title"])),
                            tr(s(&p["hint"])),
                            false,
                        )
                        .on_hover_text(tr(s(&p["text"])))
                        .clicked()
                        {
                            self.insert(tr(s(&p["text"])))
                        }
                    }
                }
            });
        ui.separator();
        ui.add_enabled_ui(!self.input.trim().is_empty(), |ui| {
            if row(ui, "bookmark", tr("Uložit zadání jako prompt"), "", false).clicked()
                && let Some(a) = self.prompts.as_array_mut()
            {
                a.push(json!({"id":id(),"text":self.input}));
                self.save("prompts.json")
            }
        });
    }
    fn insert(&mut self, text: &str) {
        if !self.input.is_empty() {
            self.input.push('\n')
        }
        self.input.push_str(text);
        self.classic.focus = true;
        self.classic.template = true;
    }
    fn composer(&mut self, ui: &mut Ui) {
        if !self.tools.editing_draft
            && !s(&self.tools.draft["input"]).is_empty()
            && self.tools.draft["thread"] == self.thread
            && self.tools.draft["folder"] == self.folder
        {
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(self.input.is_empty(), Button::new(tr("Obnovit diktát")))
                    .clicked()
                {
                    self.input = s(&self.tools.draft["input"]).to_owned();
                    self.tools.editing_draft = true;
                }
                if ui.small_button(tr("Zahodit diktát")).clicked() {
                    self.tools.editing_draft = true;
                    self.tools.sent_dictation(&self.db);
                }
            });
        }
        if let Some(v) = &self.tools.voice {
            let caption = v.caption.clone();
            let online = v.online_consent;
            ui.horizontal(|ui| {
                ui.label(caption);
                if ui
                    .small_button(if online {
                        if cfg!(windows) {
                            tr("Povolit přepis přes Windows")
                        } else {
                            tr("Povolit přepis přes Apple")
                        }
                    } else {
                        tr("Dokončit")
                    })
                    .clicked()
                {
                    self.tools.confirm_dictation()
                }
                if ui.small_button(tr("Zrušit")).clicked() {
                    self.tools.voice = None;
                }
            });
        } else if !self.tools.note.is_empty() {
            ui.label(&self.tools.note);
        }

        if self.outgoing.is_none() && !self.info.is_empty() {
            ui.horizontal(|ui| {
                if self.rx.is_some() {
                    ui.spinner();
                }
                if self.rx.is_none()
                    && self.needs_destination()
                    && ui.button(tr("Přidat složky")).clicked()
                    && let Some(path) = rfd::FileDialog::new().pick_folder()
                {
                    self.attach(path);
                    self.info.clear();
                }
                ui.add(Label::new(&self.info).truncate())
                    .on_hover_text(&self.info);
            });
        }
        if self.runs.iter().any(|r| thread(r) == self.thread && web(r)) {
            ui.label(tr("Historie z prohlížeče je pouze pro čtení."));
            return;
        }
        if !self.folder.is_empty()
            && let Some(f) = list(&self.folders)
                .iter()
                .find(|f| f["id"] == self.folder)
                .cloned()
        {
            ui.horizontal_wrapped(|ui| {
                ui.label(trf("Složka · {}", &[&(s(&f["name"]))]));
                if ui.small_button(tr("Bible")).clicked() {
                    self.library = true;
                    self.classic.tab = Tab::Bible;
                }
                if !s(&f["rules"]).is_empty() {
                    ui.checkbox(&mut self.features.skip_rules, tr("Vynechat jednou"))
                        .on_hover_text(s(&f["rules"]));
                }
                if ui.small_button("×").clicked() {
                    self.folder.clear();
                    self.features.skip_rules = false;
                    self.assign();
                }
            });
        }
        if self.whole_mac {
            ui.horizontal(|ui| {
                ui.colored_label(Color32::ORANGE, tr("Ruční Agent · celý počítač"));
                if ui
                    .add_enabled(self.rx.is_none(), Button::new(tr("Vypnout")))
                    .clicked()
                {
                    self.whole_mac = false
                }
            });
        }
        let old = (
            self.settings["priority"].clone(),
            self.settings["effort"].clone(),
        );
        let width = ui.available_width();
        let single_row = width >= 470.;
        let button_width = if single_row {
            ((width - 128.) / 6.).clamp(56., 62.)
        } else {
            62.
        };
        let effort = |ui: &mut Ui, settings: &mut V| {
            sized_segment(
                ui,
                &mut settings["effort"],
                &[
                    ("Free", "Free"),
                    ("Medium", "Medium"),
                    ("High", "High"),
                    ("Custom", "Custom"),
                ],
                button_width,
            );
        };

        ui.allocate_ui_with_layout(
            vec2(width, 22.),
            Layout::left_to_right(Align::Center),
            |ui| {
                sized_segment(
                    ui,
                    &mut self.settings["priority"],
                    &[("claude", "Claude"), ("chatgpt", "ChatGPT")],
                    button_width,
                );
                if single_row {
                    if width >= 535. {
                        ui.small("Effort");
                    }
                    effort(ui, &mut self.settings);
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().interact_size.y = 22.;
                    ui.spacing_mut().button_padding.y = 3.;
                    ui.allocate_ui_with_layout(
                        vec2(100., 22.),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            ComboBox::from_id_salt("delay")
                                .width(100.)
                                .selected_text(match self.delay {
                                    0 => tr("Hned").into(),
                                    13 => tr("Oba < 10 %").into(),
                                    14 => tr("5 h < 10 %").into(),
                                    t => trf("Za {} h", &[&t]),
                                })
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(&mut self.delay, 0, tr("Hned"));
                                    ui.selectable_value(
                                        &mut self.delay,
                                        13,
                                        tr("Až oba limity klesnou pod 10 %"),
                                    );
                                    ui.selectable_value(
                                        &mut self.delay,
                                        14,
                                        tr("Až jeden 5h limit klesne pod 10 %"),
                                    );
                                    for i in 1..=12 {
                                        ui.selectable_value(
                                            &mut self.delay,
                                            i,
                                            trf("Za {} h", &[&i]),
                                        );
                                    }
                                });
                        },
                    );
                });
            },
        );
        if !single_row {
            ui.allocate_ui_with_layout(
                vec2(width, 22.),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.small("Effort");
                    effort(ui, &mut self.settings);
                },
            );
        }
        if old.1 != self.settings["effort"] && self.settings["effort"] == "Custom" {
            self.library = true;
            self.classic.tab = Tab::Models;
            self.classic.model_filter = None;
        }
        if old.0 != self.settings["priority"] || old.1 != self.settings["effort"] {
            self.save("settings.json")
        }
        if engine::uses_web(&self.skill) {
            if let Some(plugin) = &self.playwright {
                let source = "playwright · anthropics/claude-plugins-official";
                match plugin.status() {
                    None => {
                        ui.small(tr("Playwright · Připravuji…"))
                            .on_hover_text(source);
                        ui.ctx().request_repaint_after(Duration::from_millis(150));
                    }
                    Some(Ok(())) => {
                        ui.small(tr("Playwright · Připraveno"))
                            .on_hover_text(source);
                    }
                    Some(Err(message)) => {
                        let error = message.to_owned();
                        ui.horizontal_wrapped(|ui| {
                            ui.colored_label(ui.visuals().error_fg_color, &error)
                                .on_hover_text(source);
                            if ui.small_button(tr("Zkusit znovu")).clicked() {
                                self.set_tool("playwright", true);
                            }
                        });
                    }
                }
            }
            ui.horizontal(|ui| {
                if self.skill == engine::GRAPH_WEB
                    && ui
                        .small_button("Graphify + Playwright ×")
                        .on_hover_text(tr("Vypnout oba nástroje"))
                        .clicked()
                {
                    self.skill.clear();
                }
                ui.add(
                    TextEdit::singleline(&mut self.site)
                        .desired_width(ui.available_width())
                        .hint_text(tr("Povolit web · example.org")),
                );
            });
        }
        if self.settings["effort"] == "Free" {
            if self
                .candidates()
                .iter()
                .any(|m| matches!(s(&m["provider"]), "chatgpt" | "claude" | "copilot"))
            {
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    tr("Free · Výběr zahrnuje i služby s předplatným."),
                );
            } else {
                ui.small(tr("Free · Pouze bezplatné modely a Local."));
            }
        }
        if !self.features.docs.is_empty() {
            ui.horizontal_wrapped(|ui|{
                self.features.docs.retain(|p| !ui.small_button(format!("{} ×",p.file_name().unwrap_or_default().to_string_lossy())).on_hover_text(tr("Odebrat dokument")).clicked());
                ui.checkbox(&mut self.features.all_pages,tr("Celý dokument")).on_hover_text(tr("Jinak použiji až osm nejrelevantnějších částí. Celá kontrola může vyžadovat více dotazů."));
            });
        }
        if !self.photos.is_empty() {
            ui.checkbox(
                &mut self.classic.vision,
                tr("Modelu předat jen rozpoznaný text, kódy a popis z počítače"),
            );
            ui.horizontal_wrapped(|ui| {
                self.classic.thumbs.retain(|p, _| self.photos.contains(p));
                self.photos.retain(|p| {
                    if !self.classic.thumbs.contains_key(p)
                        && let Ok(im) = image::open(p)
                    {
                        let im = im.thumbnail(128, 128).into_rgba8();
                        self.classic.thumbs.insert(
                            p.clone(),
                            ui.ctx().load_texture(
                                "foto",
                                ColorImage::from_rgba_unmultiplied(
                                    [im.width() as usize, im.height() as usize],
                                    im.as_raw(),
                                ),
                                Default::default(),
                            ),
                        );
                    }
                    if let Some(t) = self.classic.thumbs.get(p) {
                        ui.image((t.id(), t.size_vec2() * 64. / t.size_vec2().max_elem()));
                    } else {
                        ui.small(p.file_name().unwrap_or_default().to_string_lossy());
                    }
                    !ui.small_button("×")
                        .on_hover_text(tr("Odebrat fotku"))
                        .clicked()
                });
            });
        }
        if !self.can_parallel() {
            self.classic.parallel = false;
        }
        if self.classic.parallel {
            ui.small(tr("Souběžně · Jen tato zpráva bez historie"));
        }
        let id = Id::new("compose");
        let enter = ui.memory(|m| m.has_focus(id))
            && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
        let hint = if self.skill == "grilling" {
            tr("Jaký nápad chcete upřesnit?")
        } else if self.thread.is_empty() {
            tr("Napište, co potřebujete")
        } else {
            tr("Navažte další zprávou")
        };
        ScrollArea::vertical()
            .id_salt("draft")
            .min_scrolled_height(190.)
            .max_height(190.)
            .show(ui, |ui| {
                let mut out = TextEdit::multiline(&mut self.input)
                    .font(FontId::proportional(15.))
                    .id(id)
                    .frame(false)
                    .desired_width(f32::INFINITY)
                    .desired_rows(1)
                    .hint_text(hint)
                    .show(ui);
                if self.classic.focus {
                    out.response.request_focus();
                    self.classic.focus = false;
                    if self.classic.template
                        && let Some(start) = self.input.find('[')
                        && let Some(end) = self.input[start..].find(']')
                    {
                        let a = self.input[..start].chars().count();
                        let b = self.input[..start + end + 1].chars().count();
                        out.state
                            .cursor
                            .set_char_range(Some(text::CCursorRange::two(
                                text::CCursor::new(a),
                                text::CCursor::new(b),
                            )));
                        out.state.store(ui.ctx(), id);
                    }
                    self.classic.template = false;
                }
            });
        ui.allocate_ui_with_layout(vec2(ui.available_width(),32.),Layout::left_to_right(Align::Center),|ui| {
            if ui.small_button(tr("+ Dokument")).on_hover_text("PDF, DOCX, PPTX, TXT, CSV, MD").clicked()
                && let Some(files)=rfd::FileDialog::new().add_filter(tr("Dokumenty"),&["pdf","docx","pptx","txt","csv","md","tsv","json","jsonl"]).pick_files(){
                    self.features.docs.extend(files);self.features.docs.truncate(6);
                }
            if icon(ui, "photo", tr("Fotografie pro ChatGPT"), false)
                && let Some(files) = rfd::FileDialog::new()
                    .add_filter(tr("Fotky"), &["jpg", "jpeg", "png", "heic"])
                    .pick_files()
            {
                self.photos.extend(files);
                self.photos.truncate(6)
            }
            {
                if icon(ui, "folder", tr("Přidat složky"), false) {
                    self.choose()
                }
                let (r, res) = ui.allocate_exact_size(vec2(26., 26.), Sense::click());
                symbol(
                    ui,
                    "wand.and.stars",
                    r.center(),
                    17.,
                    ui.visuals().text_color(),
                );
                Popup::menu(&res).show(|ui| {
                    for (key, label) in SKILLS {
                        if ui
                            .selectable_value(&mut self.skill, key.into(), tr(label))
                            .clicked()
                        {
                            ui.close()
                        }
                    }
                });
                res.on_hover_text(tr("Dovednosti"));
                if icon(
                    ui,
                    "globe",
                    tr("Playwright pro schválený web"),
                    engine::uses_web(&self.skill),
                ) {
                    let enabled=!engine::uses_web(&self.skill);
                    self.set_tool("playwright",enabled);
                }
                if self.can_parallel() && self.rx.is_none() && ui.selectable_label(self.classic.parallel,tr("Souběžně"))
                    .on_hover_text(tr("Rozdělí zadání mezi dostupné modely podle režimu. Pro rychlé zpracování napište samostatné body na řádky s odrážkou (Shift+Enter).")).clicked(){
                    self.classic.parallel = !self.classic.parallel;
                    self.classic.focus=true;
                }
                if !self.skill.is_empty() && self.skill!=engine::GRAPH_WEB && ui.small_button(format!("{} ×", self.skill)).clicked()
                {
                    self.skill.clear()
                }
                if let Some(p) = &self.project {
                    let label = if self.more.is_empty() {
                        p.file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .chars()
                            .take(16)
                            .collect()
                    } else {
                        trf("Složky · {}", &[&(1 + self.more.len())])
                    };
                    let mut remove = None;
                    ui.menu_button(label, |ui| {
                        for (i, p) in self.project.iter().chain(&self.more).enumerate() {
                            if ui.button(format!("×  {}", p.display())).clicked() {
                                remove = Some(i);
                                ui.close()
                            }
                        }
                    });
                    if let Some(i) = remove {
                        if i == 0 {
                            self.project = if self.more.is_empty() {
                                None
                            } else {
                                Some(self.more.remove(0))
                            }
                        } else {
                            self.more.remove(i - 1);
                        }
                    }
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if self.rx.is_some() {
                    if ui.button(tr("Zastavit")).clicked() {
                        self.stop.store(true, Ordering::Relaxed)
                    }
                } else {
                    let enabled = !self.input.trim().is_empty() || !self.photos.is_empty();
                    let (r, res) = ui.allocate_exact_size(Vec2::splat(32.), Sense::click());
                    let c = ui.visuals().text_color();
                    ui.painter().circle_filled(
                        r.center(),
                        16.,
                        if enabled { c } else { c.gamma_multiply(0.24) },
                    );
                    symbol(ui, "arrow.up", r.center(), 16., ui.visuals().panel_fill);
                    if enabled && (res.on_hover_text(tr("Odeslat")).clicked() || enter) {
                        self.send(ui.ctx())
                    }
                    if icon(
                        ui,
                        "mic",
                        tr("Diktovat bez odeslání"),
                        self.tools.voice.is_some(),
                    ) {
                        self.tools.dictate()
                    }
                }
            });
        });
    }
    pub(super) fn layout(&mut self, ctx: &Context, frame: &eframe::Frame) {
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Comma)) {
            self.prefs = !self.prefs
        }
        let now = chrono::Utc::now().timestamp();
        let quota_elapsed = self
            .panels
            .profiles
            .iter()
            .any(|(_, _, st)| st.limits.iter().any(|l| l.2 <= now));
        if self.rx.is_none()
            && !self.panels.busy()
            && ((!self.tools.browser.open
                && ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::R)))
                || self.classic.refresh.is_none_or(|t| {
                    t.elapsed() > Duration::from_secs(if quota_elapsed { 60 } else { 300 })
                }))
        {
            self.classic.refresh = Some(Instant::now());
            self.panels.refresh(ctx, &self.db);
        }
        ctx.request_repaint_after(Duration::from_secs(60));
        let dark = ctx.style().visuals.dark_mode;
        let line = color(dark, 0xe0e0da, 0x3b3b36);
        self.updates.footer(ctx);
        SidePanel::left("side")
            .default_width(276.)
            .width_range(230.0..=340.)
            .frame(
                Frame::new()
                    .fill(color(dark, 0xf5f5f2, 0x1a1a18))
                    .inner_margin(Margin::symmetric(12, 9))
                    .stroke(Stroke::new(1_f32, line)),
            )
            .show(ctx, |ui| {
                ui.add_enabled_ui(self.rx.is_none(), |ui| self.side(ui));
            });
        TopBottomPanel::top("top")
            .frame(
                Frame::new()
                    .fill(ctx.style().visuals.panel_fill)
                    .inner_margin(Margin::symmetric(14, 3)),
            )
            .show(ctx, |ui| self.toolbar(ui));
        self.tools.browser.panel(
            frame,
            ctx,
            self.pending.is_some()
                || self.free_catalog.open
                || self.updates.dialog_open()
                || self.prefs
                || self.tools.open
                || self.panels.accounts
                || self.panels.open,
            &mut self.tools.text,
            &self.db,
        );
        if self.library {
            SidePanel::right("library")
                .exact_width(294.)
                .frame(
                    Frame::new()
                        .fill(color(dark, 0xf5f5f2, 0x1a1a18))
                        .inner_margin(12)
                        .stroke(Stroke::new(1_f32, line)),
                )
                .show(ctx, |ui| {
                    self.library_panel(ui);
                });
        }
        TopBottomPanel::bottom("bottom")
            .frame(
                Frame::new()
                    .fill(ctx.style().visuals.panel_fill)
                    .inner_margin(Margin {
                        left: 12,
                        right: 12,
                        top: 8,
                        bottom: 6,
                    }),
            )
            .show(ctx, |ui| {
                ui.vertical_centered(|ui|{
                    ui.add(Label::new(RichText::new(tr("Aplikace i modely mohou dělat chyby. Důležité informace si ověřte.")).size(11.5).weak()).wrap().halign(Align::Center));
                });
                let w = ui.available_width().min(752.);
                ui.vertical_centered(|ui| {
                    ui.allocate_ui_with_layout(vec2(w, 0.), Layout::top_down(Align::Min), |ui| {
                        let focus = ui.memory(|m| m.has_focus(Id::new("compose")));
                        Frame::new()
                            .fill(raised(ui))
                            .stroke(Stroke::new(
                                1_f32,
                                if focus {
                                    Color32::from_rgb(125, 170, 245)
                                } else {
                                    line
                                },
                            ))
                            .corner_radius(22)
                            .inner_margin(Margin {
                                left: 16,
                                right: 10,
                                top: 14,
                                bottom: 10,
                            })
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                self.composer(ui)
                            });
                    });
                });
            });
        CentralPanel::default().show(ctx, |ui| {
            let w = (ui.available_width() - 32.).min(720.);
            ui.vertical_centered(|ui| {
                ui.allocate_ui_with_layout(
                    vec2(w, ui.available_height()),
                    Layout::top_down(Align::Min),
                    |ui| self.conversation(ui),
                );
            });
        });
    }
}
const SKILLS: [(&str, &str); 4] = [
    ("", "Bez dovednosti"),
    ("agent", "Agent · pracovní kopie"),
    ("grilling", "Grilling"),
    ("domainModeling", "Domain Modeling"),
];

#[test]
fn effort_and_limit_text_stays_aligned_at_desktop_scales() {
    let ctx = Context::default();
    ctx.set_fonts(czech_fonts());
    for &language in onzy::lang::LANGUAGES {
        language.scoped(|| {
            for scale in [1., 1.25, 1.5, 2.] {
                ctx.set_pixels_per_point(scale);
                for dark in [true, false] {
                    ctx.set_visuals(if dark {
                        Visuals::dark()
                    } else {
                        Visuals::light()
                    });
                    let out = ctx.run(RawInput::default(), |ctx| {
                        CentralPanel::default().show(ctx, |ui| {
                            ui.set_width(280.);
                            segment(
                                ui,
                                &mut json!("Medium"),
                                &[
                                    ("Free", "Free"),
                                    ("Medium", "Medium"),
                                    ("High", "High"),
                                    ("Custom", "Custom"),
                                ],
                            );
                            ui.set_width(250.);
                            quota_row(ui, "Týden", 99.5, 604740, 0);
                        });
                    });
                    let boxes = out
                        .shapes
                        .iter()
                        .filter_map(|s| match &s.shape {
                            Shape::Text(t) => Some(Rect::from_min_size(t.pos, t.galley.size())),
                            _ => None,
                        })
                        .collect::<Vec<_>>();
                    assert_eq!(boxes.len(), 7);
                    for row in [&boxes[..4], &boxes[4..]] {
                        for pair in row.windows(2) {
                            assert!((pair[0].center().y - pair[1].center().y).abs() <= 1.);
                            assert!(
                                pair[0].max.x < pair[1].min.x,
                                "{language:?} {scale} {pair:?}"
                            );
                        }
                    }
                }
            }
        });
    }
}

#[cfg(test)]
#[derive(PartialEq, Eq)]
enum TestProfile {
    Offline,
    Local,
    SignedIn,
}
#[cfg(test)]
fn exercise_button(profile: TestProfile) -> onzy::Result<()> {
    let live = profile != TestProfile::Offline;
    let ctx = Context::default();
    let tmp = tempfile::tempdir()?;
    let db = if profile == TestProfile::SignedIn {
        Store::open()?
    } else {
        Store::init(tmp.path().into(), None)?
    };
    let mut app = App::new(db)?;
    ctx.set_fonts(czech_fonts());
    app.panels.setup = false;
    app.settings["effort"] = json!("Custom");
    let history = app.runs.len();
    let start = Instant::now();
    if profile == TestProfile::Local {
        app.settings["off"] = json!(["claude", "chatgpt", "gemini", "groq", "copilot"]);
        app.panels.models = local::inventory(&app.db);
    } else if live {
        assert!(std::env::var_os("ONZY_OFFLINE").is_none());
        app.panels.refresh(&ctx, &app.db);
        while app.panels.busy() {
            let _ = ctx.run(RawInput::default(), |ctx| {
                app.panels.show(ctx, &app.db, &app.settings, false);
            });
            if start.elapsed().as_secs() > 120 {
                return Err("Načtení profilů vypršelo".into());
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    } else {
        app.settings["off"] = json!(["claude", "chatgpt", "local", "gemini", "groq", "copilot"]);
    }
    let frame = |app: &mut App, events: Vec<eframe::egui::Event>| {
        ctx.run(
            RawInput {
                events,
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(318., 770.))),
                ..Default::default()
            },
            |ctx| {
                CentralPanel::default().show(ctx, |ui| app.usage(ui));
            },
        )
    };
    let out = frame(&mut app, vec![]);
    let pos = out
        .shapes
        .iter()
        .find_map(|s| {
            if let Shape::Text(t) = &s.shape
                && t.galley.text() == tr("Test")
            {
                Some(t.pos + t.galley.size() / 2.)
            } else {
                None
            }
        })
        .ok_or("Tlačítko Test nenalezeno")?;
    for pressed in [true, false] {
        frame(
            &mut app,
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
    assert!(app.rx.is_some(), "Tlačítko Test nereagovalo");
    let mut last = String::new();
    let mut active_labels = HashSet::new();
    while app.rx.is_some() {
        app.poll();
        if profile == TestProfile::Local {
            let out = frame(&mut app, vec![]);
            for shape in &out.shapes {
                if let Shape::Text(t) = &shape.shape {
                    let label = t.galley.text();
                    assert!(
                        !label.starts_with("Aktivní modely · "),
                        "Více aktivních místních modelů"
                    );
                    if let Some(name) = label.strip_prefix("Pracuje · ") {
                        active_labels.insert(name.to_owned());
                    }
                }
            }
        }
        if live && last != app.info {
            last = app.info.clone();
            eprintln!("{last}");
        }
        if start.elapsed().as_secs() > 1200 {
            app.stop.store(true, Ordering::Relaxed);
            return Err("Kontrola vypršela".into());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let report = app
        .features
        .report
        .as_deref()
        .ok_or("Chybí výsledek tlačítka Test")?;
    if live {
        eprintln!("{report}")
    }
    let count = engine::FEATURE_CHECK_COUNT;
    assert!(
        report.contains(&format!("{} {count}/{count}", tr("Funkce")))
            && report.contains(tr("Skripty · spuštění a opakované použití bez modelu")),
        "{report}"
    );
    let trace = app
        .classic
        .flow
        .trace
        .snapshot()
        .expect("Chybí průběh testu");
    assert!(trace.end.is_some() && trace.steps.iter().all(|e| e.end.is_some()));
    if profile == TestProfile::Local {
        let model_steps = trace
            .steps
            .iter()
            .filter_map(|e| e.model.as_ref())
            .collect::<Vec<_>>();
        assert!(!model_steps.is_empty());
        assert!(model_steps.iter().all(|m| m.provider == "local"));
        eprintln!("Aktivní modely v panelu {active_labels:?}");
        assert_eq!(
            active_labels,
            model_steps
                .iter()
                .map(|m| model_label(&m.name, true, || app
                    .panels
                    .models
                    .iter()
                    .find(|row| row["source"] == m.name)
                    .map_or(m.name.as_str(), |row| s(&row["name"])))
                .to_owned())
                .collect::<HashSet<_>>()
        );
        assert_eq!(trace.status, flow::Status::Done, "{report}");
    }
    assert_eq!(app.runs.len(), history);
    assert_eq!(app.db.runs()?.len(), history);
    let _ = ctx.run(RawInput::default(), |ctx| app.feature_windows(ctx));
    Ok(())
}
#[test]
fn test_button_checks_features_without_profiles() -> onzy::Result<()> {
    for &language in onzy::lang::LANGUAGES {
        language.scoped(|| exercise_button(TestProfile::Offline))?;
    }
    Ok(())
}
#[test]
#[ignore = "Uses signed-in accounts and live model quotas"]
fn live_test_button() -> onzy::Result<()> {
    exercise_button(TestProfile::SignedIn)
}

#[test]
#[ignore = "Uses only installed local models and a disposable profile"]
fn live_local_test_button() -> onzy::Result<()> {
    exercise_button(TestProfile::Local)
}

#[test]
fn claude_switch_updates_only_current_effort() -> onzy::Result<()> {
    let dir = tempfile::tempdir()?;
    let mut app = App::new(Store::init(dir.path().into(), None)?)?;
    app.settings = json!({"effort":"Custom","priority":"claude","reduceMotion":true});
    app.panels.profiles = vec![(
        "claude",
        0,
        accounts::Status {
            signed: true,
            ..Default::default()
        },
    )];
    let ctx = Context::default();
    ctx.set_fonts(czech_fonts());
    let frame = |app: &mut App, events| {
        ctx.run(
            RawInput {
                events,
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(286., 760.))),
                ..Default::default()
            },
            |ctx| {
                CentralPanel::default().show(ctx, |ui| app.usage(ui));
            },
        )
    };
    for (family, expected) in [("sonnet", "sonnet"), ("opus", "opus"), ("opus", "sonnet")] {
        let out = frame(&mut app, vec![]);
        let role = tr(routing::model_specialty("claude", family));
        let pos = out
            .shapes
            .iter()
            .find_map(|s| {
                if let Shape::Text(t) = &s.shape
                    && t.galley.text() == role
                {
                    assert!(t.pos.x + t.galley.size().x + 32. < s.clip_rect.right());
                    Some(t.pos + t.galley.size() / 2.)
                } else {
                    None
                }
            })
            .expect("Claude switch");
        for pressed in [true, false] {
            frame(
                &mut app,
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
        let saved = app.db.load("settings.json", json!({}))?;
        assert_eq!(
            saved["effortModels"]["Custom"]["claude"][family],
            expected == family
        );
        assert!(saved["effortModels"]["High"].is_null());
        assert_eq!(
            engine::reviewer(&app.runtime_settings(), false, false, &[]).unwrap()["model"],
            expected
        );
    }
    Ok(())
}
