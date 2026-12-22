use super::*;
use onzy::lang::{tr, trf};
mod activity;
mod bible;
mod checks;
pub(crate) mod classic;
mod counter;
mod features;
mod free;
mod language;
mod mobile;
mod orbit;
mod preferences;
#[cfg(target_os = "macos")]
pub(crate) mod repair;
mod script_tab;
mod updates;
const UI_GLYPHS: &str = "ÁČĎÉĚÍŇÓŘŠŤÚŮÝŽáčďéěíňóřšťúůýž„“–…ÄÖÜäöüßÑñ¡¿ÀÂÇÈÊËÎÏÔÙÛàâçèêëîïôùûœ’";
fn czech_fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let proportional = fonts.families[&FontFamily::Proportional].clone();
    let mono = fonts.families[&FontFamily::Monospace].clone();
    let helvetica = std::fs::read("/System/Library/Fonts/HelveticaNeue.ttc").unwrap_or_default();
    let menlo = std::fs::read("/System/Library/Fonts/Menlo.ttc").unwrap_or_default();
    for (family, name, collection, fallback) in [
        (
            FontFamily::Proportional,
            "HelveticaNeue",
            &helvetica,
            "Arial",
        ),
        (
            FontFamily::Name("Bold".into()),
            "HelveticaNeue-Bold",
            &helvetica,
            "Arial Bold",
        ),
        (
            FontFamily::Monospace,
            "Menlo-Regular",
            &menlo,
            "Courier New",
        ),
    ] {
        let mut order = if family == FontFamily::Monospace {
            mono.clone()
        } else {
            proportional.clone()
        };
        let index = (0..ttf_parser::fonts_in_collection(collection).unwrap_or(0)).find(|&index| {
            ttf_parser::Face::parse(collection, index).is_ok_and(|face| {
                face.names().into_iter().any(|n| {
                    n.name_id == ttf_parser::name_id::POST_SCRIPT_NAME
                        && n.to_string().as_deref() == Some(name)
                }) && UI_GLYPHS.chars().all(|c| face.glyph_index(c).is_some())
            })
        });
        let data = if let Some(index) = index {
            let mut data = FontData::from_owned(collection.clone());
            data.index = index;
            Some(data)
        } else {
            #[cfg(unix)]
            let file = PathBuf::from(format!("/System/Library/Fonts/Supplemental/{fallback}.ttf"));
            #[cfg(windows)]
            let file = crate::win::font(match fallback {
                "Arial" => "segoeui.ttf",
                "Arial Bold" => "segoeuib.ttf",
                _ => "consola.ttf",
            });
            std::fs::read(file).ok().map(FontData::from_owned)
        };
        if let Some(data) = data {
            let key = format!("OnZy {name}");
            fonts.font_data.insert(key.clone(), data.into());
            order.insert(0, key);
        }
        fonts.families.insert(family, order);
    }
    #[cfg(windows)]
    if let Ok(data) = std::fs::read(crate::win::font("segmdl2.ttf")) {
        fonts
            .font_data
            .insert("Symbols".into(), FontData::from_owned(data).into());
        fonts
            .families
            .insert(FontFamily::Name("Symbols".into()), vec!["Symbols".into()]);
    }
    fonts
}

#[test]
fn czech_in_every_text_style() {
    let fonts = czech_fonts();
    for family in [
        FontFamily::Proportional,
        FontFamily::Name("Bold".into()),
        FontFamily::Monospace,
    ] {
        let data = &fonts.font_data[&fonts.families[&family][0]];
        let face = ttf_parser::Face::parse(&data.font, data.index).unwrap();
        for ch in UI_GLYPHS.chars() {
            assert!(face.glyph_index(ch).is_some(), "Chybí {ch} v {family:?}");
        }
    }
}

pub(crate) fn control_spacing(ui: &mut Ui) {
    let spacing = ui.spacing_mut();
    spacing.interact_size.y = 26.;
    spacing.button_padding = vec2(8., 4.);
    spacing.item_spacing.x = 8.;
}

/// Keep the dismiss action outside scrollable and disabled content.
pub(crate) fn modal_heading(ui: &mut Ui, title: &str) -> bool {
    ui.horizontal_top(|ui| {
        let width = (ui.available_width() - ui.spacing().item_spacing.x - 30.).max(1.);
        ui.allocate_ui_with_layout(
            vec2(width, 30.),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.set_width(width);
                ui.add(Label::new(RichText::new(title).heading()).wrap());
            },
        );
        ui.add_sized(
            [30., 30.],
            Button::new(RichText::new("×").size(22.)).frame(false),
        )
        .on_hover_text(tr("Zavřít (Esc)"))
        .clicked()
    })
    .inner
}

pub(crate) fn surface(ui: &mut Ui, body: impl FnOnce(&mut Ui)) {
    let dark = ui.visuals().dark_mode;
    Frame::new()
        .fill(color(dark, 0xffffff, 0x2f2f2b))
        .stroke(Stroke::new(1_f32, color(dark, 0xe0e0da, 0x41413c)))
        .corner_radius(10)
        .inner_margin(13)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 9.;
            body(ui)
        });
}

use classic::*;
use eframe::egui::*;
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::PathBuf,
    sync::{Arc, atomic::Ordering, mpsc},
};
pub fn launch(db: Store) -> onzy::Result<()> {
    let mut app = App::new(db)?;
    let after_exit = app.updates.after_exit();
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../Resources/OnZy-logo.png"))?;
    let logo =
        ColorImage::from_rgba_unmultiplied([icon.width as usize, icon.height as usize], &icon.rgba);
    let opts = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_icon(icon)
            .with_inner_size(
                if std::env::var_os("ONZY_SMOKE").is_some()
                    && std::env::var_os("ONZY_NARROW_TEST").is_some()
                {
                    [1040., 640.]
                } else {
                    [1240., 780.]
                },
            )
            .with_min_inner_size([1040., 640.]),
        ..Default::default()
    };
    eframe::run_native(
        concat!("OnZy ", env!("CARGO_PKG_VERSION")),
        opts,
        Box::new(move |cc| {
            app.classic.logo = Some(cc.egui_ctx.load_texture(
                "OnZy",
                logo,
                TextureOptions {
                    mipmap_mode: Some(TextureFilter::Linear),
                    ..TextureOptions::LINEAR
                },
            ));
            if std::env::var_os("ONZY_LIGHT").is_some() {
                cc.egui_ctx.set_theme(Theme::Light);
            }
            cc.egui_ctx.set_fonts(czech_fonts());
            cc.egui_ctx.all_styles_mut(|st| {
                st.spacing.item_spacing = vec2(7., 7.);
                st.spacing.button_padding = vec2(7., 4.);
                st.text_styles
                    .insert(TextStyle::Body, FontId::proportional(13.));
                st.text_styles
                    .insert(TextStyle::Button, FontId::proportional(13.));
                st.visuals.override_text_color = Some(if st.visuals.dark_mode {
                    Color32::from_rgb(241, 241, 236)
                } else {
                    Color32::from_rgb(31, 31, 28)
                });
                st.text_styles.insert(TextStyle::Heading, bold(18.));
                st.text_styles
                    .insert(TextStyle::Small, FontId::proportional(11.5));
                let dark = st.visuals.dark_mode;
                let v = &mut st.visuals;
                v.window_corner_radius = 14.into();
                v.window_fill = color(dark, 0xf5f5f2, 0x22221f);
                v.window_stroke = Stroke::new(1_f32, color(dark, 0xdededa, 0x474742));
                v.widgets.noninteractive.bg_stroke =
                    Stroke::new(1_f32, color(dark, 0xe0e0da, 0x3b3b36));
                v.widgets.inactive.weak_bg_fill = color(dark, 0xe8e8e4, 0x3a3a35);
                v.widgets.hovered.weak_bg_fill = color(dark, 0xdededa, 0x464640);
                v.widgets.inactive.corner_radius = 7.into();
                v.widgets.hovered.corner_radius = 7.into();
                v.widgets.active.corner_radius = 7.into();
                st.spacing.window_margin = 14.into();
                st.visuals.selection.bg_fill = Color32::from_rgb(50, 130, 240).gamma_multiply(0.35);
                st.visuals.panel_fill = if st.visuals.dark_mode {
                    Color32::from_rgb(34, 34, 31)
                } else {
                    Color32::WHITE
                };
            });
            Ok(Box::new(app))
        }),
    )
    .map_err(|e| e.to_string())?;
    after_exit();
    Ok(())
}
enum Event {
    Edited(V, String),
    Progress(String),
    Checked(String, bool, String),
    Login(String),
    Deferred(String, Vec<PathBuf>, Vec<PathBuf>, bool),
    Done(std::result::Result<V, String>),
}
struct App {
    first_language: bool,
    features: features::Features,
    pasted: Vec<tempfile::NamedTempFile>,
    whole_mac: bool,
    approvals: Option<mpsc::Receiver<interactive::Approval>>,
    pending: Option<interactive::Approval>,
    more: Vec<PathBuf>,
    classic: Classic,
    updates: updates::Updates,
    #[cfg(target_os = "macos")]
    repair: repair::Panel,
    free_catalog: free::Catalog,

    db: Store,
    runs: Vec<V>,
    folders: V,
    prompts: V,
    settings: V,
    usage_revision: u64,
    totals: BTreeMap<String, [u64; 2]>,
    thread: String,
    folder: String,
    site: String,
    playwright: Option<connectors::playwright::Plugin>,
    new_folder: String,
    filter: String,
    input: String,
    skill: String,
    project: Option<PathBuf>,
    photos: Vec<PathBuf>,
    delay: u64,
    wake: Option<platform::Wake>,
    tools: platform::Tools,
    phone: Option<phone::Phone>,
    phone_preferences: phone::Preferences,
    phone_initialized: bool,
    mobile: mobile::Mobile,
    remote: Option<V>,
    panels: panels::Panels,
    prefs: bool,
    library: bool,
    info: String,
    outgoing: Option<String>,
    answer_preview: AnswerPreview,
    align_turn: bool,
    rx: Option<mpsc::Receiver<Event>>,
    stop: Arc<AtomicBool>,
}
impl App {
    fn restart_blocked(&self) -> bool {
        self.rx.is_some()
            || self.features.scripts.offer.is_some()
            || self.panels.busy()
            || self.pending.is_some()
            || self.tools.voice.is_some()
            || self.tools.text.is_some()
            || !self.input.is_empty()
            || !self.photos.is_empty()
            || !self.features.docs.is_empty()
            || self.features.bibles.values().any(bible::Editor::has_draft)
            || self.free_catalog.pending_change()
    }

    fn new(db: Store) -> onzy::Result<Self> {
        let mut settings = db.load("settings.json", json!({}))?;
        let setup_done = db.load("setup.json", json!(false))? == true;
        let (locale, mut first_language) = language::initial(&db, &settings, setup_done);
        if std::env::var_os("ONZY_SMOKE").is_some() {
            first_language = std::env::var_os("ONZY_LANGUAGE_TEST").is_some();
        }
        if !settings["language"].is_string() {
            settings["language"] = json!(locale.code());
        }
        if !settings["effort"].is_string() {
            settings["effort"] = json!(match s(&settings["profile"]) {
                "Kvalita" => "High",
                "Úsporný" => "Free",
                _ => "Medium",
            })
        }
        if !settings["priority"].is_string() {
            settings["priority"] = json!(if settings["preferChatGPT"] == false {
                "claude"
            } else {
                "chatgpt"
            })
        }
        let mut panels = panels::Panels::default();
        panels.setup = if std::env::var_os("ONZY_SMOKE").is_some() {
            std::env::var_os("ONZY_SETUP_TEST").is_some()
        } else {
            !setup_done
        };
        let mut tools = platform::Tools::default();
        tools.draft = db
            .load(reliability::DICTATION, json!({}))
            .unwrap_or_default();
        tools.dictionary =
            s(&db.load("dictionary.json", json!({})).unwrap_or_default()["rules"]).to_owned();
        Ok(Self {
            first_language,
            updates: Default::default(),
            features: Default::default(),
            free_catalog: Default::default(),
            pasted: vec![],
            whole_mac: false,
            approvals: None,
            pending: None,
            classic: Classic {
                focus: true,
                ..Default::default()
            },
            more: vec![],
            runs: db.runs()?,
            folders: db.load("slozky.json", json!([]))?,
            prompts: db.load("prompts.json", json!([]))?,
            usage_revision: usage_revision(),
            totals: db.totals(),
            settings,
            db,
            #[cfg(target_os = "macos")]
            repair: Default::default(),
            thread: String::new(),
            folder: String::new(),
            site: String::new(),
            playwright: None,
            new_folder: String::new(),
            filter: String::new(),
            input: String::new(),
            skill: String::new(),
            project: None,
            photos: vec![],
            delay: 0,
            wake: None,
            tools,
            phone: None,
            phone_preferences: Default::default(),
            phone_initialized: false,
            mobile: Default::default(),
            remote: None,
            panels,
            prefs: false,
            library: true,
            info: String::new(),
            outgoing: None,
            answer_preview: AnswerPreview::default(),
            align_turn: false,
            rx: None,
            stop: Arc::default(),
        })
    }
    fn save(&mut self, name: &str) {
        let data = match name {
            "settings.json" => &self.settings,
            "prompts.json" => &self.prompts,
            "slozky.json" => &self.folders,
            _ => return,
        };
        if let Err(e) = self.db.save(name, data) {
            self.info = e.to_string()
        }
    }
    fn runtime_settings(&self) -> V {
        engine::runtime_settings(&self.settings, &self.panels.profiles)
    }
    fn building_app(&self) -> bool {
        cfg!(target_os = "macos")
            && (self.skill == "agent"
                || (self.skill.is_empty() && self.settings["autoAgent"] != false))
            && !self.whole_mac
            && self.settings["propose"] != true
            && self.more.is_empty()
            && self.photos.is_empty()
            && self.features.docs.is_empty()
            && !(self.classic.parallel && self.can_parallel())
            && routing::creates_mac_app(&self.input)
    }
    fn candidates(&self) -> Vec<V> {
        let local = self
            .panels
            .models
            .iter()
            .filter(|m| m["installed"] == true && m["engine"] == "Ollama")
            .map(|m| s(&m["source"]).to_owned())
            .collect::<Vec<_>>();
        let candidates = engine::pool(
            &self.runtime_settings(),
            "quick",
            (!self.building_app() && (self.project.is_some() || self.skill == "agent"))
                || engine::uses_web(&self.skill)
                || engine::uses_graph(&self.skill),
            !self.photos.is_empty() && !self.classic.vision,
            &local,
        );
        if candidates.is_empty()
            && self.project.is_some()
            && !self.whole_mac
            && matches!(self.skill.as_str(), "" | "agent")
            && self.photos.is_empty()
        {
            return engine::local_project_models(&self.runtime_settings(), &local);
        }
        candidates
    }
    fn can_parallel(&self) -> bool {
        self.project.is_none()
            && self.more.is_empty()
            && self.photos.is_empty()
            && self.skill.is_empty()
    }
    fn script_input(&self) -> bool {
        (self.features.docs.is_empty()
            || (self.features.docs.len() == 1
                && onzy::scripts::file_supported(&self.features.docs[0])))
            && self.skill.is_empty()
            && self.photos.is_empty()
            && self.more.is_empty()
    }

    fn needs_destination(&self) -> bool {
        self.project.is_none()
            && !self.building_app()
            && matches!(self.skill.as_str(), "" | "agent")
            && !(self.skill == "agent" && self.whole_mac)
            && routing::requests_files(&self.input)
    }

    fn automatic_agent(&self, project_capable: bool, parallel: bool) -> bool {
        if !self.skill.is_empty()
            || parallel
            || !project_capable
            || !self.photos.is_empty()
            || !self.features.docs.is_empty()
            || self.settings["autoAgent"] == false
            || self.settings["propose"] == true
        {
            return false;
        }
        // A project conversation can switch between questions and edit requests.
        if self.project.is_some()
            && (routing::requests_files(&self.input)
                || routing::edit_request(&self.input)
                || project_checks::requested(&self.input))
        {
            return true;
        }
        self.project.is_none()
            && matches!(s(&self.settings["effort"]), "Medium" | "High")
            && self.settings["multi"] != true
            && routing::Profile::classify(&self.input).project_action
    }
    fn new_chat(&mut self) {
        let folder = self.folder.clone();
        self.select(String::new());
        if list(&self.folders).iter().any(|f| f["id"] == folder) {
            self.folder = folder;
        }
    }
    fn select(&mut self, t: String) {
        self.features.scripts.offer = None;
        self.playwright = None;
        self.classic.parallel = false;
        self.folder = group(&self.folders, &t).to_string();
        if self.folder.is_empty()
            && let Some(r) = self
                .runs
                .iter()
                .find(|r| thread(r) == t && reliability::can_resume(r))
            && list(&self.folders)
                .iter()
                .any(|f| f["id"] == r["originFolder"])
        {
            self.folder = s(&r["originFolder"]).to_owned();
        }
        self.thread = t;
        self.align_turn = !self.thread.is_empty();
        self.project = None;
        self.more.clear();
        self.classic.history.clear();
        self.tools.voice = None;
        self.tools.editing_draft = false;

        self.classic.focus = true;
        self.photos.clear();
        self.features.docs.clear();
        self.features.all_pages = false;
        self.features.skip_rules = false;
        self.pasted.clear();
        self.skill.clear();
        self.input.clear();
        self.delay = 0;
        self.info.clear();
        if let Some(r) = self.runs.iter().rev().find(|r| thread(r) == self.thread) {
            self.project = url::Url::parse(s(&r["folder"]))
                .ok()
                .and_then(|u| u.to_file_path().ok())
                .filter(|p| p.is_dir());
            self.more = list(&r["moreFolders"])
                .iter()
                .filter_map(local_path)
                .filter(|p| p.is_dir())
                .collect();
            self.skill = if r["autoAgent"] == true {
                String::new()
            } else {
                s(&r["skill"]).to_owned()
            }
        }
    }
    fn assign(&mut self) {
        if self.thread.is_empty() {
            return;
        }
        for f in self.folders.as_array_mut().into_iter().flatten() {
            if !f["threads"].is_array() {
                f["threads"] = json!([])
            }
            let selected = f["id"] == self.folder;
            if let Some(a) = f["threads"].as_array_mut() {
                a.retain(|v| *v != self.thread);
                if selected {
                    a.push(json!(self.thread))
                }
            }
        }
        self.save("slozky.json")
    }
    fn send(&mut self, ctx: &Context) {
        if self.rx.is_none() && self.features.scripts.offer.is_some() {
            if let Some(ok) = script_tab::confirmation(&self.input) {
                self.respond_script(ctx, ok);
                return;
            }
            if !self.input.trim().is_empty() {
                self.features.scripts.offer = None;
            }
        }
        self.submit(ctx, None)
    }
    fn respond_script(&mut self, ctx: &Context, accepted: bool) {
        let Some(offer) = self.features.scripts.offer.take() else {
            return;
        };
        self.input = offer.task;
        self.classic.focus = true;
        if !accepted {
            self.info = tr("Skript jsem nevytvořil. Zadání můžete upravit.").into();
            return;
        }
        if self.features.docs != offer.docs
            || self.project.is_some()
            || !self.script_input()
            || !self.candidates().contains(&offer.model)
            || self.classic.parallel
            || !(self.features.skip_rules
                || reliability::bible(&self.folders, &self.settings, &self.folder).is_empty())
        {
            self.info = tr("Výběr se změnil na počítači. Zkuste to znovu.").into();
            return;
        }
        self.submit(ctx, Some((offer.plan, offer.model)))
    }
    fn submit(&mut self, ctx: &Context, confirmed: Option<(onzy::scripts::suggest::Proposal, V)>) {
        if self.tools.voice.is_some() {
            return;
        }
        if self.panels.busy() && self.panels.accounts {
            self.info = tr("Počkejte na dokončení změny účtu.").into();
            return;
        }
        if self.input.trim().is_empty() && self.photos.is_empty() || self.rx.is_some() {
            return;
        }
        let input = self.input.trim();
        if !self.script_input() && onzy::scripts::accepts(input, false) {
            self.info = tr(onzy::scripts::TEXT_ONLY).into();
            return;
        }
        if engine::uses_web(&self.skill) {
            if (!engine::uses_graph(&self.skill) && self.project.is_some())
                || !self.more.is_empty()
                || !self.photos.is_empty()
            {
                self.info=tr("Playwright vyžaduje úlohu bez fotek. Jednu složku lze připojit společně s Graphify.").into();
                return;
            }
            if self.site.trim().is_empty()
                || !input
                    .split_whitespace()
                    .any(|word| word.starts_with("https://") || word.starts_with("http://"))
            {
                self.info =
                    tr("Vyplňte povolenou doménu a vložte do zadání úplnou adresu webu.").into();
                return;
            }
        }
        if input
            .split_whitespace()
            .next()
            .is_some_and(|x| x.eq_ignore_ascii_case("/local"))
        {
            self.panels.prompt = input[6..].trim().to_string();
            self.input.clear();
            self.panels.local(false, ctx, &self.db);
            return;
        }
        if self.skill == "agent" && !self.photos.is_empty() {
            self.info = tr("Pro odeslání fotek nejprve vypněte agenta.").into();
            return;
        }
        let has_docs = !self.features.docs.is_empty();
        if has_docs && (!self.skill.is_empty() || self.project.is_some() || !self.photos.is_empty())
        {
            self.info = tr(
                "Dokumenty přiložte k textovému dotazu bez fotek, nástrojů a propojeného adresáře.",
            )
            .into();
            return;
        }
        let natural = self.features.skip_rules
            || reliability::bible(&self.folders, &self.settings, &self.folder).is_empty();
        let suggestion = (confirmed.is_none()
            && natural
            && self.script_input()
            && self.project.is_none()
            && !self.classic.parallel)
            .then(|| onzy::scripts::suggest::suggest(&self.input, has_docs))
            .flatten();
        let reuse = suggestion
            .as_ref()
            .and_then(|p| p.saved(&self.db))
            .is_some();
        if let Some(plan) = suggestion
            && !reuse
        {
            let Some(model) =
                self.candidates()
                    .into_iter()
                    .min_by_key(|m| match s(&m["provider"]) {
                        "local" => 0,
                        "gemini" | "groq" | "copilot" => 1,
                        _ => 2,
                    })
            else {
                self.info = tr("Pro kontrolu skriptu vyberte model.").into();
                self.library = true;
                self.classic.tab = Tab::Models;
                return;
            };
            self.features.scripts.offer = Some(script_tab::Offer {
                task: std::mem::take(&mut self.input),
                docs: self.features.docs.clone(),
                plan,
                model,
            });
            self.align_turn = true;
            self.classic.focus = true;
            self.info.clear();
            ctx.request_repaint();
            return;
        }
        let scripted = reuse
            || confirmed.is_some()
            || self.script_input()
                && if has_docs {
                    onzy::scripts::accepts_file(input, natural)
                } else {
                    onzy::scripts::accepts(&self.input, natural)
                        || natural
                            && self.project.is_none()
                            && onzy::scripts::accepts_batch(&self.db, &self.input)
                };
        let parallel = !scripted && !has_docs && self.classic.parallel && self.can_parallel();
        if !scripted && self.needs_destination() {
            self.info =
                tr("Pro vytvoření projektu připojte cílovou složku a odešlete zadání znovu.")
                    .into();
            return;
        }
        if engine::uses_graph(&self.skill) && self.project.is_none() {
            self.info = tr("Pro Graphify vyberte složku projektu.").into();
            return;
        }
        let candidates = if scripted { vec![] } else { self.candidates() };
        if !scripted && candidates.is_empty() {
            if self.panels.busy() && self.panels.profiles.is_empty() {
                self.info = self.panels.notice.clone();
                return;
            }
            if self.panels.profiles.iter().all(|(_, _, st)| !st.signed)
                && !self
                    .panels
                    .models
                    .iter()
                    .any(|m| m["installed"] == true && m["ready"] == true)
            {
                self.panels.setup = true;
                self.panels.notice =
                    tr("Vyberte službu, přihlaste účet nebo stáhněte model z katalogu.").into();
                return;
            }
            self.library = true;
            self.classic.tab = Tab::Models;
            self.classic.model_filter = None;
            self.info = engine::no_model_message(
                &self.runtime_settings(),
                !self.photos.is_empty() && !self.classic.vision,
            );
            return;
        }
        let project_capable = candidates.iter().all(|m| {
            matches!(s(&m["provider"]), "chatgpt" | "claude")
                || (self.project.is_some() && m["provider"] == "local")
        });
        if !scripted
            && !candidates.iter().any(|m| {
                m["provider"] == "groq"
                    || SERVICES.iter().any(|&(key, _, tool)| {
                        m["provider"] == key
                            && (find(tool).is_some() || key == "local" && setup::ollama_running())
                    })
            })
        {
            self.panels.notice =
                tr("Nainstalujte službu pro vybrané modely nebo změňte výběr vpravo.").into();
            self.panels.setup = true;
            return;
        }
        let build_app = !scripted && self.building_app();
        let automatic = !scripted
            && ((build_app && self.skill.is_empty())
                || self.automatic_agent(project_capable, parallel));
        if !scripted
            && self.skill.is_empty()
            && !automatic
            && self.settings["propose"] != true
            && routing::requests_files(input)
        {
            self.info =
                tr("Pro vytvoření souborů zvolte Agent · pracovní kopie bez příloh.").into();
            return;
        }
        if (automatic || self.skill == "agent") && self.project.is_none() {
            let name = list(&self.folders)
                .iter()
                .find(|f| f["id"] == self.folder)
                .and_then(|f| uuid::Uuid::parse_str(s(&f["workspace"])).ok())
                .map(|v| v.to_string())
                .unwrap_or_else(id);
            let dir = self.db.0.join("Projekty").join(name);
            if let Err(e) = std::fs::create_dir_all(&dir) {
                self.info = e.to_string();
                return;
            }
            self.project = Some(dir);
        }
        let archived = list(&self.settings["archived"]);
        let (sender, receiver) = mpsc::channel();
        self.approvals = Some(receiver);
        let full = self.whole_mac && self.skill == "agent" && self.photos.is_empty();
        self.answer_preview = AnswerPreview::start();
        let task = std::mem::take(&mut self.input);
        let mut job = Job {
            preview: self.answer_preview.clone(),
            build_app,
            retry_app: if build_app {
                self.runs
                    .iter()
                    .rev()
                    .find(|r| thread(r) == self.thread)
                    .filter(|r| {
                        r["appDraft"].is_object()
                            && r["state"] == "failed"
                            && s(&r["task"]) == task
                            && local_path(&r["folder"]) == self.project
                    })
                    .and_then(|r| uuid::Uuid::parse_str(s(&r["id"])).ok())
            } else {
                None
            },
            trace: self.classic.flow.start(),
            playwright: engine::uses_web(&self.skill).then(|| {
                self.playwright
                    .take()
                    .unwrap_or_else(connectors::playwright::Plugin::start)
            }),
            whole_mac: full,
            approval: (full || engine::uses_web(&self.skill)).then_some(sender),
            settings: {
                let mut cfg = self.runtime_settings();
                reliability::bind_bible(
                    &mut cfg,
                    &self.folders,
                    &self.folder,
                    self.features.skip_rules,
                );
                cfg["_documents"] = json!(std::mem::take(&mut self.features.docs));
                cfg["_allPages"] = json!(std::mem::take(&mut self.features.all_pages));
                cfg["parallel"] = json!(parallel);
                cfg["_reuseScript"] = json!(reuse);
                cfg["allowedSite"] = json!(self.site);
                cfg["localVision"] = json!(self.classic.vision);
                cfg["stackResult"] = V::Null;
                cfg["automaticTask"] = json!(automatic);
                cfg["applyAgentChanges"] = json!(
                    !full
                        && (automatic || self.skill == "agent")
                        && self.project.is_some()
                        && self.settings["propose"] != true
                );

                cfg
            },
            thread: if engine::uses_web(&self.skill) {
                String::new()
            } else {
                self.thread.clone()
            },
            folder: self.project.clone(),
            more: self.more.clone(),
            photos: std::mem::take(&mut self.photos),
            skill: if automatic {
                "agent".into()
            } else {
                self.skill.clone()
            },
            thread_files: if !full
                && !build_app
                && self.more.is_empty()
                && (automatic || self.skill == "agent")
            {
                onzy::store::ThreadFiles::from_runs(
                    &self.runs,
                    archived,
                    &self.thread,
                    self.project.as_deref(),
                    &task,
                )
            } else {
                Default::default()
            },
            context: if scripted || build_app || parallel || engine::uses_web(&self.skill) {
                String::new()
            } else {
                onzy::store::context_for(
                    &self.runs,
                    archived,
                    &self.folders,
                    (&self.thread, &task),
                    &self.folder,
                    self.settings["acrossFolders"] == true,
                    if !full && (automatic || self.skill == "agent") {
                        self.project.as_deref()
                    } else {
                        None
                    },
                )
            },
            task,
        };
        self.classic.parallel = false;
        self.features.skip_rules = false;
        self.tools.sent_dictation(&self.db);
        self.outgoing = Some(job.task.clone());
        self.align_turn = true;
        self.info = tr("Zpracovávám požadavek…").into();
        ctx.request_repaint();
        #[cfg(windows)]
        if self.settings["whip"] != false {
            crate::win::sound();
        }
        #[cfg(unix)]
        if self.settings["whip"] != false
            && let Ok(exe) = std::env::current_exe()
            && let Some(base) = exe.parent().and_then(|p| p.parent())
        {
            let sound = base.join("Resources/bic.wav");
            if sound.is_file() {
                std::thread::spawn(move || {
                    let _ = std::process::Command::new("/usr/bin/afplay")
                        .arg(sound)
                        .status();
                });
            }
        }
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        self.stop = Arc::default();
        let stop = self.stop.clone();
        let delay = std::mem::take(&mut self.delay);
        let delay = if scripted && delay >= 13 { 0 } else { delay };
        let db = self.db.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let waiting = (delay > 0).then(|| job.trace.begin(flow::Phase::Delay, &V::Null));
            if delay >= 13 {
                let _ = tx.send(Event::Progress(
                    if delay == 13 {
                        tr("Čekám na pokles obou limitů pod 10 %")
                    } else {
                        tr("Čekám na pětihodinový limit pod 10 %")
                    }
                    .into(),
                ));
                ctx.request_repaint();
                while !accounts::ready_for_delay(&job.settings, delay == 14, &stop) {
                    for _ in 0..240 {
                        if stop.load(Ordering::Relaxed) {
                            let _ = tx.send(Event::Deferred(
                                job.task,
                                job.photos,
                                list(&job.settings["_documents"])
                                    .iter()
                                    .map(|p| PathBuf::from(s(p)))
                                    .collect(),
                                job.settings["_allPages"] == true,
                            ));
                            ctx.request_repaint();
                            return;
                        }
                        std::thread::sleep(std::time::Duration::from_millis(250));
                    }
                }
            } else if delay > 0 {
                let until = chrono::Local::now() + chrono::Duration::hours(delay as i64);
                let _ = tx.send(Event::Progress(trf(
                    "Odloženo do {}",
                    &[&(until.format(onzy::lang::current().date_time()))],
                )));
                ctx.request_repaint();
                let mut last = -1;
                while chrono::Local::now() < until {
                    let remaining = (until - chrono::Local::now()).num_seconds();
                    if last != remaining {
                        last = remaining;
                        let _ = tx.send(Event::Progress(trf(
                            "Odloženo · {}:{}:{}",
                            &[
                                &(format_args!("{:02}", remaining / 3600)),
                                &(format_args!("{:02}", remaining / 60 % 60)),
                                &(format_args!("{:02}", remaining % 60)),
                            ],
                        )));
                        ctx.request_repaint();
                    }

                    if stop.load(Ordering::Relaxed) {
                        let _ = tx.send(Event::Deferred(
                            job.task,
                            job.photos,
                            list(&job.settings["_documents"])
                                .iter()
                                .map(|p| PathBuf::from(s(p)))
                                .collect(),
                            job.settings["_allPages"] == true,
                        ));
                        ctx.request_repaint();
                        return;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(250));
                }
            }
            if let Some(wait) = waiting {
                wait.finish(true)
            }
            if !scripted
                && !job.whole_mac
                && !job.build_app
                && !parallel
                && !candidates.iter().all(|m| m["provider"] == "local")
                && job.settings["autoStack"] == true
                && matches!(job.skill.as_str(), "" | "agent")
                && std::env::var_os("ONZY_OFFLINE").is_none()
            {
                let terms = answers::topics(&job.task);
                if terms.split_whitespace().count() >= 2 {
                    let _ = tx.send(Event::Progress("Stack Overflow · ".to_owned() + &terms));
                    ctx.request_repaint();
                    if let Ok(refs) = job
                        .trace
                        .tool("Stack Overflow", || answers::search(&terms, &stop))
                    {
                        job.settings["stackResult"] = json!(refs);
                    }
                }
            }
            if !job.photos.is_empty() {
                let _ = tx.send(Event::Progress(tr("Čtu fotky v počítači…").into()));
                ctx.request_repaint();
                for (i, p) in job.photos.iter().enumerate() {
                    if stop.load(Ordering::Relaxed) {
                        break;
                    }
                    if let Ok(data) = job.trace.tool(tr("Čtení fotky"), || platform::recognize(p))
                    {
                        job.context.push_str(&format!(
                            "\n<fotka_{}>{}</fotka_{}>",
                            i + 1,
                            data.chars().take(8000).collect::<String>(),
                            i + 1
                        ))
                    }
                }
            }
            let progress = |p| {
                let _ = tx.send(Event::Progress(p));
                ctx.request_repaint();
            };
            let result = if let Some((proposal, model)) = confirmed {
                proposal.execute(&job, &db, &model, &stop, progress)
            } else {
                job.execute(&db, &stop, progress)
            };
            let _ = tx.send(Event::Done(result.map_err(|e| e.to_string())));
            ctx.request_repaint();
        });
    }
    fn poll(&mut self) {
        if self.outgoing.is_none() {
            self.answer_preview = AnswerPreview::default();
        }
        while let Some(rx) = &self.rx {
            match rx.try_recv() {
                Ok(Event::Deferred(task, photos, mut docs, all)) => {
                    self.outgoing = None;
                    self.align_turn = false;
                    self.classic.flow.trace.finish(flow::Status::Stopped);
                    if !docs.is_empty() {
                        docs.append(&mut self.features.docs);
                        self.features.docs = docs;
                        self.features.all_pages = all;
                    }
                    if self.input.is_empty() {
                        self.input = task
                    } else {
                        self.input = format!("{task}\n\n{}", self.input)
                    }
                    let mut restored = photos;
                    restored.append(&mut self.photos);
                    restored.truncate(6);
                    self.photos = restored;
                    self.rx = None;
                    self.info.clear()
                }
                Ok(Event::Edited(run, msg)) => {
                    self.features.context = None;
                    self.rx = None;
                    self.info = msg;
                    if let Some(old) = self.runs.iter_mut().find(|r| r["id"] == run["id"]) {
                        *old = run
                    }
                }
                Ok(Event::Checked(model, ok, reason)) => {
                    self.classic.checks.record(model, ok, reason)
                }
                Ok(Event::Progress(p)) => self.info = p,
                Ok(Event::Login(msg)) => {
                    self.classic.refresh = None;
                    self.rx = None;
                    self.info = msg
                }
                Ok(Event::Done(result)) => {
                    let status = match result.as_ref().map(|r| s(&r["state"])) {
                        Ok("done") => flow::Status::Done,
                        Ok("cancelled") => flow::Status::Stopped,
                        _ if self.stop.load(Ordering::Relaxed) => flow::Status::Stopped,
                        _ => flow::Status::Failed,
                    };
                    self.classic.flow.trace.finish(status);
                    self.classic.checks.finish(std::time::Instant::now());
                    let remote = self.remote.take().is_some();
                    self.rx = None;
                    self.info.clear();
                    match result {
                        Ok(r) if r["modelCheck"] == true => {
                            self.features.last_report = s(&r["result"]).to_owned();
                            self.features.report = Some(self.features.last_report.clone());
                            self.info = s(&r["result"]).lines().next().unwrap_or_default().into();
                        }
                        Ok(r) => {
                            if !remote {
                                if self.outgoing.take().is_some() && self.thread != thread(&r) {
                                    self.align_turn = true;
                                }
                                if (self.project.is_none() || r["builtApp"].is_object())
                                    && r["skill"] == "agent"
                                {
                                    self.project = local_path(&r["folder"]);
                                }
                                self.thread = thread(&r).to_string();
                            }
                            if !remote {
                                let group_id = group(&self.folders, &self.thread);
                                self.folder = if group_id.is_empty() {
                                    s(&r["originFolder"]).to_owned()
                                } else {
                                    group_id.to_owned()
                                };
                            }
                            self.features.context = None;
                            if let Some(old) = self.runs.iter_mut().find(|v| v["id"] == r["id"]) {
                                *old = r
                            } else {
                                self.runs.push(r);
                            }
                            if !remote && group(&self.folders, &self.thread) != self.folder {
                                self.assign();
                            }
                        }
                        Err(e) => {
                            self.restore_outgoing();
                            self.info = tr(&e).to_owned();
                        }
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.restore_outgoing();
                    self.classic.flow.trace.finish(flow::Status::Failed);
                    self.classic.checks.finish(std::time::Instant::now());
                    self.rx = None;
                    self.remote = None;
                    self.info = tr("Úloha byla přerušena").into()
                }
                Err(_) => break,
            }
        }
    }
    fn restore_outgoing(&mut self) {
        if let Some(task) = self.outgoing.take() {
            self.input = if self.input.is_empty() {
                task
            } else {
                format!("{task}\n\n{}", self.input)
            };
            self.align_turn = false;
        }
    }

    fn side(&mut self, ui: &mut Ui) {
        self.history_header(ui);
        let mut selected = None;
        let mut archive = None;
        let mut trash = None;
        let archived = list(&self.settings["archived"])
            .iter()
            .filter_map(V::as_str)
            .collect::<HashSet<_>>();
        let mut restore = None;
        if !archived.is_empty() {
            ui.menu_button(trf("Archiv · {}", &[&(archived.len())]), |ui| {
                for t in &archived {
                    if let Some(run) = self.runs.iter().rev().find(|r| thread(r) == *t)
                        && ui
                            .button(trf(
                                "Obnovit · {}",
                                &[&(s(&run["task"]).chars().take(35).collect::<String>())],
                            ))
                            .clicked()
                    {
                        restore = Some(t.to_string());
                        ui.close();
                    }
                }
            });
        }
        let mut placement = HashMap::new();
        for folder in list(&self.folders) {
            for thread in list(&folder["threads"]) {
                placement.insert(s(thread), s(&folder["id"]));
            }
        }
        let mut groups = HashMap::<&str, Vec<&V>>::new();
        let mut seen = HashSet::new();
        let needle = self.filter.to_lowercase();
        for run in self.runs.iter().rev() {
            let t = thread(run);
            if archived.contains(t)
                || seen.contains(t)
                || (!needle.is_empty()
                    && !s(&run["task"]).to_lowercase().contains(&needle)
                    && !s(&run["result"]).to_lowercase().contains(&needle))
            {
                continue;
            }
            seen.insert(t);
            groups
                .entry(placement.get(t).copied().unwrap_or_default())
                .or_default()
                .push(run);
        }
        let mut remove_folder = None;
        let mut toggle = None;
        let mut moved = None;
        ScrollArea::vertical()
            .id_salt("history")
            .max_height((ui.available_height() - 48.).max(100.))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for f in list(&self.folders).iter().chain(std::iter::once(&V::Null)) {
                    let folder = s(&f["id"]);
                    let closed = f["collapsed"] == true && needle.is_empty();
                    if !folder.is_empty() || !list(&self.folders).is_empty() {
                        let title = if folder.is_empty() {
                            tr("Mimo složky").to_owned()
                        } else {
                            format!(
                                "     {}  ·  {}",
                                s(&f["name"]),
                                groups.get(folder).map_or(0, Vec::len)
                            )
                        };
                        let row = ui.horizontal(|ui| {
                            let h = ui.add(Button::new(title).frame(false).truncate());
                            if !folder.is_empty() {
                                let center = h.rect.left_center() + vec2(10., 0.);
                                let d = if closed { Vec2::X } else { Vec2::Y };
                                let base = center - 2. * d;
                                ui.painter().add(Shape::convex_polygon(
                                    vec![
                                        base + 4. * d.rot90(),
                                        base - 4. * d.rot90(),
                                        center + 4. * d,
                                    ],
                                    ui.visuals().weak_text_color(),
                                    Stroke::NONE,
                                ));
                                if h.clicked() {
                                    toggle = Some(folder.to_owned())
                                }
                                h.context_menu(|ui| {
                                    if ui.button(tr("Bible projektu")).clicked() {
                                        if folder == self.folder {
                                            self.library = true;
                                            self.classic.tab = Tab::Bible;
                                        } else {
                                            self.features.editing = Some(folder.to_owned());
                                        }
                                        ui.close()
                                    }
                                    if ui.button(tr("Přejmenovat složku")).clicked() {
                                        self.classic.naming = Some(folder.to_owned());
                                        self.new_folder = s(&f["name"]).to_owned();
                                        ui.close()
                                    }
                                    if ui.button(tr("Zrušit složku a ponechat úkoly")).clicked()
                                    {
                                        remove_folder = Some(folder.to_owned());
                                        ui.close()
                                    }
                                });
                            }
                            if ui
                                .small_button("+")
                                .on_hover_text(tr("Nový úkol ve složce"))
                                .clicked()
                            {
                                selected = Some((String::new(), folder.to_owned()))
                            }
                        });
                        if let Some(t) = row.response.dnd_release_payload::<String>() {
                            moved = Some(((*t).clone(), folder.to_owned()))
                        }
                    }
                    if closed {
                        continue;
                    }
                    let mut previous = "";
                    for r in groups.get(folder).into_iter().flatten() {
                        if folder.is_empty() {
                            let age = chrono::DateTime::from_timestamp(
                                (r["createdAt"].as_f64().unwrap_or_default() + 978307200.) as i64,
                                0,
                            )
                            .map(|d| {
                                (chrono::Local::now().date_naive()
                                    - d.with_timezone(&chrono::Local).date_naive())
                                .num_days()
                            })
                            .unwrap_or(2);
                            let heading = match age {
                                0 => tr("Dnes"),
                                1 => tr("Včera"),
                                _ => tr("Starší"),
                            };
                            if previous != heading {
                                ui.weak(heading);
                                previous = heading;
                            }
                        }
                        let t = thread(r);
                        let row = ui
                            .add(
                                Button::selectable(
                                    t == self.thread,
                                    s(&r["task"]).lines().next().unwrap_or(tr("Úkol")),
                                )
                                .sense(Sense::click_and_drag())
                                .truncate(),
                            )
                            .on_hover_text(s(&r["task"]));
                        row.dnd_set_drag_payload(t.to_owned());
                        row.context_menu(|ui| {
                            ui.menu_button(tr("Přesunout do složky"), |ui| {
                                for target in
                                    list(&self.folders).iter().chain(std::iter::once(&V::Null))
                                {
                                    if target["id"] != f["id"]
                                        && ui
                                            .button(
                                                target["name"]
                                                    .as_str()
                                                    .unwrap_or(tr("Mimo složky")),
                                            )
                                            .clicked()
                                    {
                                        moved = Some((t.to_owned(), s(&target["id"]).to_owned()));
                                        ui.close()
                                    }
                                }
                            });
                            if ui.button(tr("Přesunout do koše")).clicked() {
                                trash = Some(t.to_owned());
                                ui.close();
                            }
                            if ui.button(tr("Archivovat konverzaci")).clicked() {
                                archive = Some(t.to_owned());
                                ui.close();
                            }
                        });
                        if row.clicked() {
                            selected = Some((t.to_owned(), folder.to_owned()))
                        }
                    }
                }
            });
        if let Some(t) = trash {
            let mut removed = HashSet::new();
            for r in self.runs.iter().filter(|r| thread(r) == t) {
                let uid = s(&r["id"]);
                if uuid::Uuid::parse_str(uid).is_err() {
                    continue;
                }
                let path = self.db.0.join("runs").join(format!("{uid}.json"));
                #[cfg(unix)]
                {
                    let file = objc2_foundation::NSURL::fileURLWithPath(
                        &objc2_foundation::NSString::from_str(&path.to_string_lossy()),
                    );
                    if let Err(e) = objc2_foundation::NSFileManager::defaultManager()
                        .trashItemAtURL_resultingItemURL_error(&file, None)
                    {
                        self.info = e.to_string();
                        break;
                    }
                }
                #[cfg(windows)]
                if let Err(e) = crate::win::trash(&path) {
                    self.info = e.to_string();
                    break;
                }
                removed.insert(uid.to_owned());
            }
            self.runs.retain(|r| !removed.contains(s(&r["id"])));
            self.features.context = None;
            if !self.runs.iter().any(|r| thread(r) == t) {
                for f in self.folders.as_array_mut().into_iter().flatten() {
                    if let Some(ts) = f["threads"].as_array_mut() {
                        ts.retain(|v| v != &t)
                    }
                }
                self.save("slozky.json");
                if self.thread == t {
                    self.select(String::new())
                }
            }
        }
        if let Some(uid) = toggle
            && let Some(f) = self
                .folders
                .as_array_mut()
                .and_then(|fs| fs.iter_mut().find(|f| f["id"] == uid))
        {
            f["collapsed"] = json!(f["collapsed"] != true);
            self.save("slozky.json")
        }
        if let Some((t, to)) = moved {
            for f in self.folders.as_array_mut().into_iter().flatten() {
                let dest = f["id"] == to;
                if let Some(arr) = f["threads"].as_array_mut() {
                    arr.retain(|v| v != &t);
                    if dest {
                        arr.push(json!(t))
                    }
                }
            }
            if self.thread == t {
                self.features.skip_rules = false;
                self.folder = to
            }
            self.save("slozky.json");
        }
        if archive.is_some() || restore.is_some() {
            let mut ids = list(&self.settings["archived"]).to_vec();
            if let Some(t) = restore {
                ids.retain(|v| v != &t);
            }
            if let Some(t) = archive {
                ids.push(json!(t));
                if self.thread == t {
                    self.select(String::new());
                }
            }
            self.settings["archived"] = json!(ids);
            self.save("settings.json");
        }
        if let Some(removed) = remove_folder
            && let Some(a) = self.folders.as_array_mut()
        {
            a.retain(|f| f["id"] != removed);
            self.features.bibles.remove(&removed);
            if self.features.editing.as_ref() == Some(&removed) {
                self.features.editing = None;
            }
            if self.folder == removed {
                self.features.skip_rules = false;
                self.folder.clear()
            }
            self.save("slozky.json")
        }
        if let Some((t, f)) = selected {
            self.select(t);
            if !f.is_empty() || self.thread.is_empty() {
                self.folder = f
            }
        }
        ui.separator();
        control_spacing(ui);
        ui.horizontal(|ui| {
            if ui.button(tr("Nastavení")).clicked() {
                self.prefs = true;
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button(tr("Účty")).clicked() {
                    self.panels.accounts = true;
                }
            });
        });
    }
    fn conversation(&mut self, ui: &mut Ui) {
        let mut script_choice = None;
        let mut retry_project = None;
        let mut action = None;
        let mut restore = None;
        let mut batch = None;

        let mut finish = None;
        let mut resume = None;
        let height = ui.available_height();
        let align_turn = std::mem::take(&mut self.align_turn);
        ScrollArea::vertical()
            .id_salt(("chat", &self.thread))
            .animated(false)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                if self.thread.is_empty() && self.outgoing.is_none() && self.features.scripts.offer.is_none() {
                    self.welcome(ui);
                    return;
                }
                let mut last_turn = None;
                for (i, r) in self
                    .runs
                    .iter()
                    .enumerate()
                    .filter(|(_, r)| thread(r) == self.thread)
                {
                    last_turn = Some(chat_task(ui, s(&r["task"])));
                    let proposals = list(&r["proposals"]);
                    let project = local_path(&r["folder"]).filter(|_| !web(r));
                    let mut show_changes = false;
                    if let Some(dir) = &project {
                        ui.small(dir.display().to_string());
                        if r["builtApp"].is_object() && r["state"]=="done" {
                            ui.horizontal_wrapped(|ui|{
                                if ui.button(tr("Ukázat aplikaci")).clicked() && dir.join("dist").is_dir() {
                                    let _=platform::open(dir.join("dist"));
                                }
                                if ui.button(tr("Ukázat projekt")).clicked() && dir.is_dir(){
                                    let _=platform::open(dir);
                                }
                            });
                        }
                        if !proposals.is_empty() {
                            let saved = proposals.iter().filter(|d| d["applied"] == true).count();
                            let total = proposals.len();
                            ui.horizontal_wrapped(|ui| {
                                let status = trf("Uloženo souborů · {}/{}", &[&saved, &total]);
                                if saved < total {
                                    ui.colored_label(ui.visuals().warn_fg_color, status);
                                    if ui.add_enabled(self.rx.is_none(), Button::new(tr("Uložit všechny návrhy"))).clicked() {
                                        batch = Some((i, false));
                                    }
                                    show_changes = ui.link(trf("Návrhy ke schválení · {}", &[&(total-saved)])).clicked();
                                } else {
                                    ui.strong(status);
                                }
                                if ui.button(tr("Ukázat projekt")).clicked() {
                                    let _ = platform::open(dir);
                                }
                            });
                        }
                    }
                    if let Some(err) = r["error"].as_str() {
                        ui.colored_label(ui.visuals().error_fg_color, tr(err));
                    } else if r["state"] == "cancelled" {
                        ui.weak(tr("Přerušeno"));
                    }
                    if r["folder"].is_null() && s(&r["skill"]).is_empty()
                        && routing::requests_files(s(&r["task"]))
                    {
                        ui.weak(tr("Bez připojené složky se soubory nevytvořily."));
                        if self.input.is_empty() && self.project.is_none() && self.skill.is_empty()
                            && self.photos.is_empty() && self.features.docs.is_empty()
                            && ui.add_enabled(self.rx.is_none(), Button::new(tr("Připojit složku a načíst zadání"))).clicked()
                        {
                            retry_project = Some(i);
                        }
                    }
                    for p in list(&r["photos"]).iter().chain(list(&r["shots"])) {
                        if let Ok(url) = url::Url::parse(s(p))
                            && let Ok(file) = url.to_file_path()
                            && file.starts_with(&self.db.0)
                            && file.is_file()
                            && !file.is_symlink()
                            && file.extension().is_some_and(|x| {
                                matches!(x.to_str(), Some("jpg" | "jpeg" | "png" | "heic"))
                            })
                        {
                            if !self.classic.history.contains_key(&file)
                                && let Ok(im) = image::open(&file)
                            {
                                let im = im.thumbnail(260, 260).into_rgba8();
                                self.classic.history.insert(
                                    file.clone(),
                                    ui.ctx().load_texture(
                                        "attachment",
                                        ColorImage::from_rgba_unmultiplied(
                                            [im.width() as usize, im.height() as usize],
                                            im.as_raw(),
                                        ),
                                        Default::default(),
                                    ),
                                );
                            }
                            let clicked = if let Some(t) = self.classic.history.get(&file) {
                                ui.add(
                                    Image::new((t.id(), t.size_vec2() * 0.5))
                                        .corner_radius(10)
                                        .sense(Sense::click()),
                                )
                                .on_hover_text(tr("Otevřít fotku"))
                                .clicked()
                            } else {
                                ui.link(file.file_name().unwrap_or_default().to_string_lossy())
                                    .clicked()
                            };
                            if clicked {
                                let _ = platform::open(file);
                            }
                        }
                    }
                    if !list(&r["sources"]).is_empty(){
                        ui.push_id(i,|ui|ui.collapsing(tr("Zdroje v přílohách"),|ui|{for source in list(&r["sources"]){ui.label(s(source));}}));
                    }
                    if let Some(refs) = r["stack"].as_str() {
                        ui.collapsing(tr("Zdroje · Stack Overflow"), |ui| {
                            for line in refs.lines() {
                                if line.starts_with("https://stackoverflow.com/a/") {
                                    ui.hyperlink(line);
                                } else {
                                    ui.label(line);
                                }
                            }
                        });
                    }
                    let answer_text = s(&r["result"]);
                    answer(ui, answer_text.trim_end().trim_end_matches("<<<HOTOVO>>>"));
                    if r["scriptReview"]["confirmed"]==true && r["state"]=="done" {
                        ui.weak(trf("Skript /{} · kontrol modelu {} · oprav {}", &[&s(&r["routing"]["script"]),&r["scriptReview"]["checks"],&r["scriptReview"]["repairs"]]));
                    }
                    if let Some(note) = r["verification"].as_str() {
                        ui.weak(tr(note));
                    }
                    if r["skill"] == "grilling"
                        && answer_text.trim_end().ends_with("<<<HOTOVO>>>")
                        && ui.button(tr("Potvrdit zadání a pokračovat")).clicked()
                    {
                        finish = Some(
                            answer_text
                                .trim_end()
                                .trim_end_matches("<<<HOTOVO>>>")
                                .trim()
                                .to_owned(),
                        );
                    }

                    if let Ok(url) = url::Url::parse(s(&r["map"]))
                        && let Ok(path) = url.to_file_path()
                        && path.starts_with(self.db.0.join("grafy"))
                        && path.is_file()
                        && ui.link(tr("Mapa projektu")).clicked()
                    {
                        let _ = platform::open(path);
                    }
                    if let Some(dir) = project {
                        if r["snapshot"].is_string() {
                            CollapsingHeader::new(trf("Záloha · {} změn", &[&(list(&r["changes"]).len())]))
                            .id_salt(("snapshot", s(&r["id"])))
                            .show(ui, |ui| {
                                for item in list(&r["changes"]) {
                                    ui.monospace(s(item));
                                }
                                if ui
                                    .add_enabled(
                                        self.rx.is_none(),
                                        Button::new(tr("Obnovit ze zálohy")),
                                    )
                                    .clicked()
                                {
                                    restore = Some(i)
                                }
                            });
                        }
                        let ds = proposals;
                        if !ds.is_empty() {
                            if show_changes {
                                ui.scroll_to_cursor(Some(Align::Min));
                            }
                            ui.add_enabled_ui(self.rx.is_none(), |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    if ds.iter().any(|d| d["applied"] != true)
                                        && ui.button(tr("Uložit všechny návrhy")).clicked()
                                    {
                                        batch = Some((i, false))
                                    }
                                    if ds.iter().any(|d| d["applied"] == true)
                                        && ui.button(tr("Vrátit změny úkolu")).clicked()
                                    {
                                        batch = Some((i, true))
                                    }
                                    if ui.button(tr("Ukázat projekt")).clicked() {
                                        let _ = platform::open(&dir);
                                    }
                                });
                            });
                        }
                        for (j, draft) in ds.iter().enumerate() {
                            let dir = match draft["projectIndex"].as_u64().unwrap_or_default() {
                                0 => dir.clone(),
                                n => {
                                    let Some(p) = list(&r["moreFolders"])
                                        .get(n as usize - 1)
                                        .and_then(local_path)
                                    else {
                                        continue;
                                    };
                                    p
                                }
                            };
                            ui.push_id((i, j), |ui| {
                                let file = dir.join(s(&draft["path"]));
                                let title = if draft["applied"] == true {
                                    file.display().to_string()
                                } else {
                                    trf("Návrh · {}", &[&file.display()])
                                };
                                chat_header(ui, &title).id_salt(("proposal", s(&r["id"]), j)).show(ui, |ui| {
                                        ui.strong(tr("Původní obsah"));
                                        ui.code(
                                            draft["before"].as_str().unwrap_or(tr("(nový soubor)")),
                                        );
                                        ui.strong(tr("Nový obsah"));
                                        ui.code(s(&draft["text"]));
                                        if ui
                                            .add_enabled(self.rx.is_none(),Button::new(if draft["applied"] == true {
                                                tr("Vrátit změnu")
                                            } else {
                                                tr("Schválit a uložit soubor")
                                            }))
                                            .clicked()
                                        {
                                            action = Some((i, j, dir.clone()));
                                        }
                                }).header_response.on_hover_text(&title);
                            });
                        }
                    }
                    if reliability::can_resume(r){
                        let count=r["recovery"]["finished"].as_object().map_or(0,|m|m.len());
                        ui.weak(trf("Uložené kroky · {}", &[&(count)]));
                        let button=if r["recovery"]["ready"]==true{tr("Zopakovat jen závěrečnou kontrolu")}else{tr("Pokračovat od posledního hotového kroku")};
                        if ui.add_enabled(self.rx.is_none(),Button::new(button)).on_hover_text(tr("Použijí se jen původně i nyní zapnuté modely. Při změně dokumentu se obnoví dotčené podklady.")).clicked(){resume=Some((i,0))}
                        let now=chrono::Utc::now().timestamp();
                        if let Some(t)=reliability::next_reset(r,&self.runtime_settings(),now)
                            && ui.add_enabled(self.rx.is_none(),Button::new(trf("Pokračovat po obnově · {}", &[&(accounts::countdown(t,now))]))).clicked(){
                            resume=Some((i,t))
                        }
                    }else if r["state"]!="done" && (web(r)||r["skill"]=="agent"){
                        ui.weak(tr("Před opakováním ověřte, zda se změny již provedly. OnZy je automaticky nezopakuje."));
                    }
                }
                if let Some(offer)=&self.features.scripts.offer{
                    last_turn=Some(chat_task(ui,&offer.task));
                    script_choice=offer.show(ui);
                }
                if let Some(task) = &self.outgoing {
                    last_turn = Some(chat_task(ui, task));
                    if !self.stop.load(Ordering::Relaxed) && let Some(partial) = self.answer_preview.text() {
                        classic::answer(ui, &partial);
                    }
                    self.classic.flow.chat_progress(ui, self.stop.load(Ordering::Relaxed));
                }
                if let Some(top) = last_turn {
                    // Keep enough space beneath a short turn for its prompt to
                    // reach the top. Only jump once; respect scrolling later.
                    ui.expand_to_include_rect(Rect::from_min_size(top, vec2(0., height)));
                    if align_turn {
                        ui.scroll_to_rect(Rect::from_min_size(top, Vec2::ZERO), Some(Align::Min));
                        ui.ctx().request_discard("Align the latest chat turn");
                    }
                }
            });
        if let Some(yes) = script_choice {
            self.respond_script(ui.ctx(), yes);
        }
        if let Some(i) = retry_project
            && let Some(path) = rfd::FileDialog::new().pick_folder()
        {
            self.attach(path);
            self.input = s(&self.runs[i]["task"]).to_owned();
            self.classic.focus = true;
            self.classic.parallel = false;
            self.info.clear();
        }
        if let Some((i, until)) = resume {
            self.resume_run(ui.ctx(), i, until)
        }
        if let Some(text) = finish {
            self.skill.clear();
            self.input = trf("Proveď toto potvrzené zadání.\n{}", &[&(text)]);
            self.classic.focus = true;
        }
        if let Some(i) = restore
            .or_else(|| batch.map(|v| v.0))
            .or_else(|| action.as_ref().map(|v| v.0))
        {
            let mut run = self.runs[i].clone();
            let db = self.db.clone();
            let (tx, rx) = mpsc::channel();
            self.rx = Some(rx);
            self.stop = Arc::default();
            let stop = self.stop.clone();
            let ctx = ui.ctx().clone();
            self.info = tr("Kontroluji soubory projektu…").into();
            std::thread::spawn(move || {
                let result = if restore.is_some() {
                    backup::restore(&db, &mut run)
                } else {
                    backup::edit(
                        &db,
                        &mut run,
                        &stop,
                        action.map(|(_, j, dir)| (j, dir)),
                        batch.is_some_and(|v| v.1),
                    )
                };
                let mut msg = match result {
                    Ok(n) => trf("Změněno souborů · {}", &[&(n)]),
                    Err(e) => e.to_string(),
                };
                if let Err(e) = db.save(&format!("runs/{}.json", s(&run["id"])), &run) {
                    msg.push_str(&trf(" · Stav nelze uložit · {}", &[&(e)]))
                }
                let _ = tx.send(Event::Edited(run, msg));
                ctx.request_repaint();
            });
        }
    }
}
fn chat_task(ui: &mut Ui, task: &str) -> Pos2 {
    let top = ui.next_widget_position();
    ui.add_space(14.);
    ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
        Frame::new()
            .fill(raised(ui))
            .corner_radius(18)
            .inner_margin(Margin::symmetric(16, 11))
            .show(ui, |ui| {
                ui.set_max_width((ui.available_width() - 65.).max(120.));
                ui.add(
                    Label::new(RichText::new(task).size(14.))
                        .wrap()
                        .halign(Align::Min),
                );
            });
    });
    top
}

// egui's CollapsingHeader normally lays out its text with Extend, even inside
// a vertical ScrollArea. One long file path then widens the entire chat.
fn chat_header(ui: &Ui, title: &str) -> CollapsingHeader {
    let width = ui.available_width() - ui.spacing().indent - ui.spacing().button_padding.x;
    let text = WidgetText::from(title).into_galley(
        ui,
        Some(TextWrapMode::Truncate),
        width.max(1.),
        TextStyle::Button,
    );
    CollapsingHeader::new(text)
}

fn preview_snapshot(ctx: &Context) {
    if std::env::var_os("ONZY_SMOKE").is_none() {
        return;
    }
    if let Some(path) = std::env::var_os("ONZY_PREVIEW")
        && std::env::var_os("ONZY_OFFLINE").is_some()
    {
        if ctx.cumulative_frame_nr() == 3 {
            ctx.send_viewport_cmd(ViewportCommand::Screenshot(Default::default()));
        }
        for event in ctx.input(|i| i.events.clone()) {
            if let eframe::egui::Event::Screenshot { image, .. } = event {
                let rgba: Vec<u8> = image.pixels.iter().flat_map(|p| p.to_array()).collect();
                let _ = image::save_buffer(
                    &path,
                    &rgba,
                    image.width() as u32,
                    image.height() as u32,
                    image::ColorType::Rgba8,
                );
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        }
    }
    if ctx.cumulative_frame_nr() > 30
        || ctx.cumulative_frame_nr() > 3 && std::env::var_os("ONZY_PREVIEW").is_none()
    {
        ctx.send_viewport_cmd(ViewportCommand::Close);
    }
    ctx.request_repaint();
}

impl eframe::App for App {
    fn update(&mut self, ctx: &Context, frame: &mut eframe::Frame) {
        if self.updates.restarting {
            ctx.send_viewport_cmd(ViewportCommand::Close);
            return;
        }
        let selected = self.preferred_language();
        if selected != onzy::lang::current() {
            onzy::lang::select(selected);
        }
        if self.first_language {
            self.choose_language(ctx);
            preview_snapshot(ctx);
            return;
        }
        if !self.phone_initialized {
            self.phone_initialized = true;
            #[cfg(target_os = "macos")]
            updates::migrate(&self.db);
            self.phone = phone::Phone::resume(ctx, &self.db);
        }
        self.poll();
        self.updates.tick(ctx);
        self.classic.checks.show(ctx);
        self.feature_windows(ctx);
        let revision = usage_revision();
        if self.usage_revision != revision {
            self.usage_revision = revision;
            self.classic.refresh = None;
            self.totals = self.db.totals();
        }
        if self.rx.is_none() {
            self.approvals = None;
            self.pending = None
        }
        if let Some(rx) = &self.approvals {
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
            if self.pending.is_none() {
                self.pending = rx.try_recv().ok()
            }
        }
        if let Some(req) = &self.pending {
            let mut choice = None;
            let mut open = true;
            Window::new(tr("Povolit akci?"))
                .open(&mut open)
                .collapsible(false)
                .resizable(true)
                .default_width(430.)
                .show(ctx, |ui| {
                    ui.label(
                        tr("Zkontrolujte cíl a celý obsah. Akce může změnit data nebo je předat modelu."),
                    );
                    ScrollArea::vertical().max_height(240.).show(ui, |ui| {
                        ui.monospace(&req.message);
                    });
                    ui.horizontal(|ui| {
                        if ui.button(tr("Zamítnout")).clicked() {
                            choice = Some(false)
                        }
                        if ui.button(tr("Povolit jednou")).clicked() {
                            choice = Some(true)
                        }
                    });
                });
            if !open {
                choice = Some(false);
            }
            if let Some(yes) = choice {
                let _ = req.reply.send(yes);
                self.pending = None
            }
        }

        if self.rx.is_none()
            && self.photos.len() < 6
            && ctx.memory(|m| m.has_focus(Id::new("compose")))
            && ctx.input(|i| i.key_pressed(Key::V) && (i.modifiers.command || i.modifiers.ctrl))
        {
            self.pasted
                .retain(|f| self.photos.iter().any(|p| p == f.path()));
            match platform::pasted_photo() {
                Ok(Some(file)) => {
                    self.photos.push(file.path().to_owned());
                    self.pasted.push(file)
                }
                Err(e) => self.info = e.to_string(),
                _ => {}
            }
        }
        self.receive_phone(ctx);
        self.tools
            .show(ctx, &mut self.input, &self.db, &self.thread, &self.folder);
        if std::mem::take(&mut self.tools.connectors.setup) {
            self.panels.setup = true;
        }
        if self.tools.browser.catalog {
            self.library = false
        }
        if std::env::var_os("ONZY_SMOKE").is_some() {
            if ctx.cumulative_frame_nr() == 0 {
                if std::env::var_os("ONZY_GRAPH_WEB_TEST").is_some() {
                    self.skill = engine::GRAPH_WEB.into();
                    self.project = Some(self.db.0.join("Český projekt"));
                    self.site = "example.org".into();
                    self.input = "Porovnej mapu projektu se stránkou https://example.org/".into();
                }
                if std::env::var_os("ONZY_FREE_LOGIN_TEST").is_some() {
                    self.free_catalog.preview_login();
                }
                if std::env::var_os("ONZY_FREE_TEST").is_some() {
                    self.free_catalog.open = true;
                }
                if std::env::var_os("ONZY_CONTACT_TEST").is_some() {
                    self.updates.preview(true);
                }
                if std::env::var_os("ONZY_UPDATE_TEST").is_some() {
                    self.updates.preview(false);
                }
                self.tools.browser.open = std::env::var_os("ONZY_WEB_TEST").is_some();
                if std::env::var_os("ONZY_TOOLS_TEST").is_some() {
                    self.tools.open = true;
                }
                if std::env::var_os("ONZY_CONNECTORS_TEST").is_some() {
                    self.tools.open = true;
                    self.tools.connectors.show = true;
                }
                if std::env::var_os("ONZY_LOCAL_TEST").is_some() {
                    self.panels.local(true, ctx, &self.db);
                }
                if std::env::var_os("ONZY_ACCOUNTS_TEST").is_some() {
                    self.panels.accounts = true;
                }
                if std::env::var_os("ONZY_PROMPT_TEST").is_some() {
                    self.classic.tab = Tab::Prompts;
                }
                if std::env::var_os("ONZY_OFFLINE").is_some()
                    && let Ok(folder) = std::env::var("ONZY_BIBLE_TEST")
                {
                    self.classic.tab = Tab::Bible;
                    self.folder = folder;
                }
                if std::env::var_os("ONZY_OFFLINE").is_some()
                    && let Ok(mode) = std::env::var("ONZY_FLOW_TEST")
                {
                    self.classic.tab = Tab::Flow;
                    self.classic.flow.preview(&mode);
                }
                self.library = !self.tools.browser.open;
                if std::env::var_os("ONZY_USAGE_TEST").is_some()
                    && std::env::var_os("ONZY_OFFLINE").is_some()
                {
                    self.totals.insert("opus".into(), [14, 1234567]);
                    self.totals
                        .insert("gemini-4-hydrogen-medium".into(), [12345, 45678]);
                }
                if std::env::var_os("ONZY_LIMITS_TEST").is_some()
                    && std::env::var_os("ONZY_OFFLINE").is_some()
                {
                    let now = chrono::Utc::now().timestamp();
                    for (key, plan, p) in [
                        ("claude", "Max", 43.),
                        ("chatgpt", "Plus", 22.),
                        ("gemini", "Free", 67.),
                    ] {
                        let mut st = accounts::Status {
                            signed: true,
                            plan: Some(plan.into()),
                            // Offline preview profiles need their own model inventory.
                            models: match key {
                                "chatgpt" => vec!["gpt-6.3-astra".into(), "gpt-6.2-sol".into()],
                                "gemini" => vec!["gemini-4-hydrogen-medium".into()],
                                _ => Vec::new(),
                            },
                            ..Default::default()
                        };
                        if key != "gemini" {
                            st.limits.push(("5 h".into(), p, now + 8240, String::new()));
                        }
                        st.limits
                            .push(("Týden".into(), p + 19., now + 207300, String::new()));
                        self.panels.profiles.push((key, 0, st));
                    }
                }
                if std::env::var_os("ONZY_CHECK_TEST").is_some() {
                    self.classic.checks.preview();
                }
                if std::env::var_os("ONZY_PARALLEL_TEST").is_some() {
                    self.classic.parallel = true;
                    self.input = "Pro novou kavárnu v Brně napiš:
- Krátký slogan
- Pozvánku na otevření
- Popisek na Instagram"
                        .into();
                }
                if std::env::var_os("ONZY_THINK_TEST").is_some() {
                    self.classic.preview_thinking = true;
                    self.classic.orbit.preview(ctx.input(|i| i.time));
                }
                if let Ok(section) = std::env::var("ONZY_PREFS_TEST") {
                    self.prefs = true;
                    self.classic.section = section.parse().unwrap_or_default();
                }
            }
            preview_snapshot(ctx);
        }
        if self
            .panels
            .show(ctx, &self.db, &self.settings, self.rx.is_some())
        {
            self.totals = self.db.totals();
        }
        if ctx.input(|i| i.viewport().close_requested())
            && (self.updates.stop_for_exit() || self.panels.busy())
        {
            self.panels.cancel();
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
        }
        if self.panels.setup {
            self.tools.browser.open = false;
            self.tools
                .browser
                .panel(frame, ctx, true, &mut self.tools.text, &self.db);
            if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Period)) {
                self.panels.cancel()
            }
            CentralPanel::default().show(ctx, |_| {});
            return;
        }
        if self.rx.is_none() && ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::N)) {
            self.new_chat();
            ctx.memory_mut(|m| m.request_focus(Id::new("compose")));
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Period)) {
            self.stop.store(true, Ordering::Relaxed);
            self.panels.cancel()
        }

        if self.rx.is_some() && ctx.input(|i| i.viewport().close_requested()) {
            self.stop.store(true, Ordering::Relaxed);
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
        }
        if self.rx.is_none() {
            for path in ctx.input(|i| {
                i.raw
                    .dropped_files
                    .iter()
                    .filter_map(|file| file.path.clone())
                    .collect::<Vec<_>>()
            }) {
                if path.is_dir() {
                    self.attach(path)
                } else if documents::supported(&path) && self.features.docs.len() < 6 {
                    self.features.docs.push(path);
                } else if path.extension().is_some_and(|ext| {
                    matches!(
                        ext.to_string_lossy().to_lowercase().as_str(),
                        "png" | "jpeg" | "jpg" | "heic"
                    )
                }) && self.photos.len() < 6
                {
                    self.photos.push(path)
                }
            }
        }
        if std::mem::take(&mut self.panels.free_catalog) {
            self.panels.accounts = false;
            self.free_catalog.open = true;
        }
        self.free_catalog
            .show(ctx, &mut self.settings, &self.db, self.rx.is_some());
        if std::mem::take(&mut self.free_catalog.changed) {
            self.classic.refresh = None;
        }
        self.options(ctx);
        self.layout(ctx, frame);
        if !engine::uses_web(&self.skill) {
            self.playwright = None;
        }
        if !self.panels.setup && self.pending.is_none() {
            self.updates.dialogs(ctx, self.restart_blocked());
        }
    }
}
impl Drop for App {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed)
    }
}

#[test]
fn classic_sidebar_restores_attached_folders() -> onzy::Result<()> {
    let temp = tempfile::tempdir()?;
    let mut app = App::new(Store::init(temp.path().join("db"), None)?)?;
    let a = temp.path().join("a");
    let b = temp.path().join("b");
    std::fs::create_dir_all(a.join("nested"))?;
    std::fs::create_dir_all(&b)?;
    app.attach(a.clone());
    app.attach(a.join("nested"));
    app.attach(b.clone());
    assert_eq!(app.more.len(), 1);
    app.runs.push(json!({"id":"test","folder":url::Url::from_directory_path(&a).unwrap().to_string(),"moreFolders":[url::Url::from_directory_path(&b).unwrap().to_string()]}));
    app.select("test".into());
    assert_eq!(app.project.as_ref(), Some(&a));
    assert_eq!(app.more, vec![b]);
    app.folders = json!([{"id":"f","threads":[]}]);
    app.folder = "f".into();
    app.assign();
    assert_eq!(group(&app.db.load("slozky.json", json!([]))?, "test"), "f");
    app.select(String::new());
    assert!(app.project.is_none() && app.more.is_empty());
    Ok(())
}

#[test]
fn setup_only_on_first_launch() -> onzy::Result<()> {
    let temp = tempfile::tempdir()?;
    let db = Store::init(temp.path().join("db"), None)?;
    assert!(App::new(db.clone())?.panels.setup);
    db.save("setup.json", &json!(true))?;
    assert!(!App::new(db)?.panels.setup);
    Ok(())
}

#[test]
fn diagnostics_keep_current_thread() -> onzy::Result<()> {
    let dir = tempfile::tempdir()?;
    let mut app = App::new(Store::init(dir.path().to_owned(), None)?)?;
    app.thread = "current".into();
    let (tx, rx) = mpsc::channel();
    app.rx = Some(rx);
    tx.send(Event::Done(Ok(
        json!({"modelCheck":true,"result":"Souhrn\nDetaily"}),
    )))
    .unwrap();
    app.poll();
    assert!(app.runs.is_empty());
    assert_eq!(app.thread, "current");
    assert_eq!(app.info, "Souhrn");
    Ok(())
}

#[test]
#[ignore = "Uses a local Ollama model and a temporary GUI profile"]
fn live_project_chat_and_preview() -> onzy::Result<()> {
    use std::time::{Duration, Instant};
    let tmp = tempfile::tempdir()?;
    let mut app = App::new(Store::init(tmp.path().join("db"), None)?)?;
    let ctx = Context::default();
    app.panels.models = local::inventory(&app.db);
    let model = std::env::var("ONZY_TEST_LOCAL").unwrap_or_else(|_| "gemma4:e4b".into());
    app.settings = json!({"language":"cs","effort":"Custom","whip":false,"off":["chatgpt","claude","groq","copilot","gemini"],"effortModels":{"Custom":{"local":{(model):true}}}});
    let root = tmp.path().join("demo");
    std::fs::create_dir(&root)?;
    let file = root.join("rates.py");
    std::fs::write(&file, "def rate():\n    return 17\n")?;
    app.attach(root.clone());
    let send = |app: &mut App, task: &str| -> onzy::Result<bool> {
        app.input = task.into();
        app.send(&ctx);
        assert!(app.rx.is_some(), "{}", app.info);
        let start = Instant::now();
        let mut streamed = false;
        while app.rx.is_some() {
            app.poll();
            if app.outgoing.is_some()
                && let Some(partial) = app.answer_preview.text()
            {
                assert!(!partial.contains("\"action\"") && !partial.contains("\"edits\""));
                streamed = true;
            }
            assert!(start.elapsed() < Duration::from_secs(180));
            std::thread::sleep(Duration::from_millis(25));
        }
        assert_eq!(app.runs.last().unwrap()["state"], "done", "{}", app.info);
        Ok(streamed)
    };
    assert!(send(
        &mut app,
        "Vysvětli ve třech větách co vrací funkce v souboru rates.py a navrhni dva způsoby jejího použití. Nic neměň."
    )?);
    assert_eq!(
        std::fs::read_to_string(&file)?,
        "def rate():\n    return 17\n"
    );
    let first = app.thread.clone();
    assert!(app.runs[0]["result"].as_str().unwrap_or("").contains("17"));
    send(
        &mut app,
        "Teď uprav tuto funkci tak, aby vracela 23. Zachovej její název.",
    )?;
    assert_eq!(app.thread, first);
    assert_eq!(app.runs.len(), 2);
    assert_eq!(app.runs[1]["proposals"][0]["applied"], true);
    assert!(std::fs::read_to_string(&file)?.contains("return 23"));
    Ok(())
}

#[test]
fn project_creation_waits_for_a_folder_and_respects_custom_selection() -> onzy::Result<()> {
    let dir = tempfile::tempdir()?;
    let mut app = App::new(Store::init(dir.path().join("db"), None)?)?;
    app.settings = json!({"effort":"Custom","multi":true});
    let task = "Založ v připojené složce nový projekt.";
    app.input = task.into();
    app.send(&Context::default());
    assert_eq!(app.input, task);
    assert!(!app.info.is_empty() && app.rx.is_none() && app.db.runs()?.is_empty());
    assert!(app.project.is_none());
    app.attach(dir.path().to_owned());
    assert!(!app.needs_destination());
    assert!(!app.automatic_agent(false, false));
    assert!(app.automatic_agent(true, false));
    app.settings["autoAgent"] = json!(false);
    assert!(!app.automatic_agent(true, false));
    app.input = "Jak založit projekt?".into();
    app.settings["autoAgent"] = json!(true);
    assert!(!app.automatic_agent(true, false));
    Ok(())
}

#[test]
fn chat_anchors_pending_and_completed_turns_without_internal_details() -> onzy::Result<()> {
    let dir = tempfile::tempdir()?;
    let mut app = App::new(Store::init(dir.path().to_owned(), None)?)?;
    let ctx = Context::default();
    let frame = |app: &mut App, width, bottom| {
        ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 420.))),
                ..Default::default()
            },
            |ctx| {
                CentralPanel::default().show(ctx, |ui| {
                    if bottom {
                        let id = ui.make_persistent_id(Id::new(("chat", &app.thread)));
                        let mut scroll = scroll_area::State::load(ctx, id).unwrap();
                        scroll.offset.y = 100_000.;
                        scroll.store(ctx, id);
                    }
                    app.conversation(ui);
                });
            },
        )
    };
    let task = "Začátek zadání s českými znaky. ".repeat(5);
    let response = "Výsledek bez zkrácení. ".repeat(4);
    for width in [395., 720.] {
        for follow_up in [false, true] {
            app.runs.clear();
            app.thread = if follow_up {
                "existing".into()
            } else {
                String::new()
            };
            if follow_up {
                app.runs.push(
                    json!({"id":"existing","task":"Starší zpráva","result":"text\n".repeat(90)}),
                );
            }
            app.align_turn = true;
            app.outgoing = Some(task.clone());
            app.info = "INTERNAL_PROGRESS".into();
            let (tx, rx) = mpsc::channel();
            app.rx = Some(rx);
            for finished in [false, true] {
                if finished {
                    let result = format!(
                        "{response}\n{}\n{}Konec odpovědi",
                        "a".repeat(250),
                        "další řádek\n".repeat(70)
                    );
                    let thread = if follow_up { "existing" } else { "new" };
                    tx.send(Event::Done(Ok(json!({"id":"new","thread":thread,"state":"done","task":task,"result":result,"budget":"INTERNAL_BUDGET","steps":[{"id":"s","title":"INTERNAL_STEP".repeat(75)}]}))))?;
                    app.poll();
                    assert!(app.outgoing.is_none());
                }
                let _ = frame(&mut app, width, false);
                let out = frame(&mut app, width, false);
                let mut prompts = 0;
                let mut replies = 0;
                for item in out.shapes {
                    let Shape::Text(t) = item.shape else { continue };
                    let text = t.galley.text();
                    assert!(!text.contains("INTERNAL_"));
                    assert!(text != tr("Exportovat výsledek") && text != tr("Kopírovat"));
                    if text == task {
                        prompts += 1;
                        assert!((0.0..65.).contains(&t.pos.y), "prompt at {:?}", t.pos);
                    }
                    if text == response {
                        replies += 1;
                        assert!(t.pos.y > 0. && t.pos.y < 380.);
                    }
                    assert!(
                        t.pos.x >= 0. && t.pos.x + t.galley.size().x <= width + 1.,
                        "text outside {width} at {:?}",
                        t.pos
                    );
                }
                assert_eq!((prompts, replies), (1, usize::from(finished)));
            }
            let _ = frame(&mut app, width, true);
            let bottom = frame(&mut app, width, false);
            assert!(
                bottom
                    .shapes
                    .iter()
                    .any(|item| matches!(&item.shape, Shape::Text(t)
                if t.galley.text() == "Konec odpovědi" && (360.0..420.).contains(&t.pos.y)))
            );
        }
    }
    Ok(())
}

#[test]
fn live_chat_shows_only_current_activity_then_project_write_status() -> onzy::Result<()> {
    let dir = tempfile::tempdir()?;
    let mut app = App::new(Store::init(dir.path().join("db"), None)?)?;
    let ctx = Context::default();
    let render = |app: &mut App| {
        let frame = |app: &mut App| {
            ctx.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(385., 480.))),
                    ..Default::default()
                },
                |ctx| {
                    CentralPanel::default().show(ctx, |ui| app.conversation(ui));
                },
            )
        };
        let _ = frame(app);
        frame(app)
            .shapes
            .into_iter()
            .filter_map(|s| {
                let Shape::Text(t) = s.shape else { return None };
                assert!(
                    t.visual_bounding_rect().left() >= 0.
                        && t.visual_bounding_rect().right() <= 386.,
                    "out of bounds {:?}",
                    t.galley.text()
                );
                Some(t.galley.text().to_owned())
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    let task = "Vytvoř soubor pokus.txt";
    app.input = task.into();
    app.settings = json!({"effort":"Custom"});
    assert!(app.needs_destination());
    app.attach(dir.path().to_path_buf());
    assert!(app.automatic_agent(true, false));
    app.outgoing = Some(task.into());
    let trace = app.classic.flow.start();
    let m = json!({"provider":"claude","model":"sonnet","instructions":"SECRET"});
    let plan = trace.begin(flow::Phase::Plan, &m);
    let text = render(&mut app);
    assert!(
        text.contains(tr("Rozděluji zadání mezi modely.")) && text.contains("Sonnet"),
        "{text}"
    );
    assert!(!text.contains("SECRET"));
    plan.finish(true);
    let first = trace.begin(flow::Phase::Work(1, "Programování"), &m);
    let second = trace.begin(
        flow::Phase::Work(2, "Analýza"),
        &json!({"model":"opus","provider":"claude"}),
    );
    let text = render(&mut app);
    assert!(
        text.contains("Sonnet") && text.contains("Opus") && text.contains("1/3"),
        "{text}"
    );
    first.finish(true);
    second.finish(true);
    let wait = trace.begin(flow::Phase::Approval("Playwright"), &V::Null);
    let text = render(&mut app);
    assert!(text.contains("Playwright") && text.contains(tr("Čeká na schválení")));
    wait.finish(true);
    let review = trace.begin(flow::Phase::Review, &m);
    assert!(render(&mut app).contains(tr("Kontroluji výsledek podle původního zadání.")));
    review.finish(true);
    app.outgoing = None;
    app.thread = "turn".into();
    app.runs.push(json!({"id":"turn","task":task,"folder":url::Url::from_directory_path(dir.path()).unwrap().as_str(),"proposals":[{"path":"pokus.txt","applied":false}],"result":"body\n".repeat(90)}));
    let text = render(&mut app);
    assert!(
        text.contains("0/1") && text.contains(tr("Uložit všechny návrhy")),
        "{text}"
    );
    app.runs[0]["proposals"][0]["applied"] = json!(true);
    let text = render(&mut app);
    assert!(
        text.contains("1/1")
            && text.contains(tr("Ukázat projekt"))
            && !text.contains("Sonnet")
            && !text.contains(tr("Uložit všechny návrhy")),
        "{text}"
    );
    Ok(())
}

#[test]
#[cfg(unix)]
fn desktop_send_writes_the_attached_project_without_a_save_click() -> onzy::Result<()> {
    // Use a separate process so the simulated CLI cannot affect other tests or the user profile.
    use std::{
        os::unix::fs::PermissionsExt,
        time::{Duration, Instant},
    };
    const CHILD: &str = "ONZY_TEST_DESKTOP_SAVE_CHILD";
    if std::env::var_os(CHILD).is_none() {
        let home = tempfile::tempdir()?;
        let bin = home.path().join(".local/bin");
        std::fs::create_dir_all(&bin)?;
        let exe = bin.join("codex");
        std::fs::write(
            &exe,
            r#"#!/bin/sh
if [ "$1" = app-server ]; then
 echo '{"id":1,"result":{"account":{"type":"chatgpt"}}}'
 echo '{"id":2,"result":{}}'
 echo '{"id":3,"result":{}}'
 exit 0
fi
case "$*" in
 *workspace-write*) test -f original || exit 3; mkdir -p src; echo 'fn main() {}' > src/main.rs ;;
esac
echo '{"type":"item.completed","item":{"type":"agent_message","text":"ok"}}'
"#,
        )?;
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o700))?;
        let out = std::process::Command::new(std::env::current_exe()?)
            .args([
                "--exact",
                "gui::desktop_send_writes_the_attached_project_without_a_save_click",
                "--nocapture",
            ])
            .env(CHILD, &exe)
            .env("HOME", home.path())
            .env_remove("CODEX_HOME")
            .env("ONZY_DATA", home.path().join("db"))
            .env("ONZY_OFFLINE", "1")
            .output()?;
        assert!(
            out.status.success() && String::from_utf8_lossy(&out.stdout).contains("1 passed"),
            "{out:?}"
        );
        return Ok(());
    }
    assert_eq!(
        find("codex").unwrap(),
        PathBuf::from(std::env::var_os(CHILD).unwrap())
    );
    let root = tempfile::tempdir()?;
    std::fs::write(root.path().join("original"), "test")?;
    let mut app = App::new(Store::open()?)?;
    app.panels.profiles.push((
        "chatgpt",
        0,
        accounts::Status {
            signed: true,
            models: vec!["gpt-6.2-sol".into()],
            ..Default::default()
        },
    ));
    app.settings = json!({"effort":"Custom","effortModels":{"Custom":{"chatgpt":{"gpt-6.2-sol":true}}},"whip":false});
    app.attach(root.path().to_path_buf());
    app.input = "Založ v připojené složce nový projekt v Rustu.".into();
    app.send(&Context::default());
    let start = Instant::now();
    while app.rx.is_some() {
        app.poll();
        assert!(start.elapsed() < Duration::from_secs(30));
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(app.runs.len(), 1, "{}", app.info);
    let r = &app.runs[0];
    assert_eq!(r["state"], "done", "{r}");
    assert!(
        r["autoAgent"] == true && r["proposals"][0]["applied"] == true && r["snapshot"].is_string()
    );
    assert_eq!(
        std::fs::read_to_string(root.path().join("src/main.rs"))?,
        "fn main() {}\n"
    );
    Ok(())
}

#[test]
#[cfg(target_os = "macos")]
fn standalone_rust_app_send_allows_only_the_selected_text_models() -> onzy::Result<()> {
    let dir = tempfile::tempdir()?;
    let mut app = App::new(Store::init(dir.path().join("db"), None)?)?;
    app.settings = json!({"effort":"Custom","effortModels":{"Custom":{"local":{"model-a":true,"model-b":false}}}});
    for name in ["model-a", "model-b"] {
        app.panels
            .models
            .push(json!({"engine":"Ollama","installed":true,"source":name}));
    }
    app.input = "Vytvoř program v Rustu pro Mac".into();
    assert!(app.building_app() && !app.needs_destination());
    app.attach(dir.path().to_path_buf());
    assert_eq!(
        app.candidates(),
        vec![json!({"provider":"local","model":"model-a"})]
    );
    app.settings["autoAgent"] = json!(false);
    assert!(!app.building_app());
    app.skill = "agent".into();
    assert!(app.building_app());
    app.whole_mac = true;
    assert!(!app.building_app());
    app.whole_mac = false;
    app.settings["propose"] = json!(true);
    assert!(!app.building_app());
    app.settings["propose"] = json!(false);
    app.input = "Přečti mi připojený projekt".into();
    assert!(!app.building_app());
    assert_eq!(
        app.candidates(),
        vec![json!({"provider":"local","model":"model-a"})]
    );
    app.whole_mac = true;
    assert!(app.candidates().is_empty());
    Ok(())
}

#[test]
#[cfg(target_os = "macos")]
#[ignore = "Runs an explicitly selected real model and the complete Mac build toolchain"]
fn desktop_builds_a_new_app_with_a_live_model() -> onzy::Result<()> {
    use std::time::{Duration, Instant};
    let destination = std::fs::canonicalize(std::env::var("ONZY_LIVE_APP_DEST")?)?;
    assert!(destination.read_dir()?.next().is_none());
    let mut app = App::new(Store::open()?)?;
    app.settings["whip"] = json!(false);
    app.panels.models = local::inventory(&app.db);
    for service in ["claude", "chatgpt"] {
        if engine::permitted(&app.settings, service) {
            app.panels.profiles.push((
                service,
                0,
                accounts::status(service, 0, &AtomicBool::new(false))?,
            ));
        }
    }
    app.attach(destination);
    app.input = std::env::var("ONZY_LIVE_APP_TASK")?;
    assert!(app.building_app());
    app.send(&Context::default());
    let start = Instant::now();
    let mut old = String::new();
    while app.rx.is_some() {
        app.poll();
        if app.info != old {
            eprintln!("{}", app.info);
            old.clone_from(&app.info);
        }
        assert!(start.elapsed() < Duration::from_secs(1800));
        std::thread::sleep(Duration::from_millis(100));
    }
    let run = app.runs.last().ok_or_else(|| app.info.clone())?;
    assert_eq!(run["state"], "done", "{}", run["error"]);
    let project = app.project.as_ref().ok_or("Missing destination")?;
    let name = s(&run["builtApp"]["name"]);
    assert!(project.join("src/main.rs").is_file());
    assert!(
        project
            .join("dist")
            .join(format!("{name}.app/Contents/MacOS/DesktopApp"))
            .is_file()
    );
    assert!(
        project
            .join("dist")
            .join(format!("{name}-Mac.zip"))
            .is_file()
    );
    eprintln!("{}", run["builtApp"]);
    Ok(())
}
