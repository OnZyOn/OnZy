use super::*;
use onzy::lang::{LANGUAGES, Language};

/// The saved value is a language code, not the localized menu label. Retain
/// the Czech interface when upgrading a profile created before localization.
pub(super) fn initial(db: &Store, settings: &V, setup_done: bool) -> (Language, bool) {
    if let Some(code) = settings["language"].as_str() {
        return (
            Language::from_code(code).unwrap_or(Language::English),
            false,
        );
    }
    let existing = setup_done
        || [
            "settings.json",
            "prompts.json",
            "slozky.json",
            ".imported-v03",
        ]
        .iter()
        .any(|name| db.0.join(name).is_file())
        || db.0.join("runs").read_dir().is_ok_and(|mut dir| {
            dir.any(|file| {
                file.is_ok_and(|f| f.path().extension().is_some_and(|ext| ext == "json"))
            })
        });
    if existing {
        (Language::Czech, false)
    } else {
        (Language::English, true)
    }
}

impl App {
    pub(super) fn preferred_language(&self) -> Language {
        Language::from_code(s(&self.settings["language"])).unwrap_or(Language::English)
    }

    pub(super) fn language_setting(&mut self, ui: &mut Ui) {
        let active = self.preferred_language();
        ui.horizontal_wrapped(|ui| {
            ui.label(tr("Jazyk aplikace"));
            ComboBox::from_id_salt("ui_language")
                .selected_text(active.name())
                .width(176.)
                .show_ui(ui, |ui| {
                    for &lang in LANGUAGES {
                        if ui.selectable_label(active == lang, lang.name()).clicked() {
                            self.settings["language"] = json!(lang.code());
                            ui.ctx().request_repaint();
                        }
                    }
                });
        });
    }

    pub(super) fn choose_language(&mut self, ctx: &Context) {
        let active = self.preferred_language();
        CentralPanel::default().show(ctx, |_| {});
        let mut accept = false;
        Modal::new(Id::new("choose_language")).show(ctx, |ui| {
            control_spacing(ui);
            ui.set_width(374.);
            if modal_heading(ui, tr("Vyberte jazyk")) {
                accept = true;
            }
            ui.add_space(8.);
            ui.vertical(|ui| {
                for &language in LANGUAGES {
                    let chosen = active == language;
                    if ui
                        .add_sized(
                            [ui.available_width(), 34.],
                            Button::new(language.name()).selected(chosen),
                        )
                        .clicked()
                    {
                        self.settings["language"] = json!(language.code());
                        ctx.request_repaint();
                    }
                }
            });
            ui.add_space(6.);
            ui.weak(tr("Jazyk můžete kdykoli změnit v nastavení."));
            if !self.info.is_empty() {
                ui.colored_label(ui.visuals().error_fg_color, &self.info);
            }
            ui.add_space(6.);
            accept |= ui
                .add_sized(
                    [ui.available_width(), 32.],
                    Button::new(RichText::new(tr("Pokračovat")).strong()),
                )
                .clicked();
        });
        if accept || ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            match self.db.save("settings.json", &self.settings) {
                Ok(()) => {
                    self.first_language = false;
                    self.info.clear();
                }
                Err(e) => self.info = format!("{} {e}", tr("Jazyk nelze uložit.")),
            }
            ctx.request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::Event as Input;

    fn frame(app: &mut App, ctx: &Context, events: Vec<Input>) -> FullOutput {
        let first = app.first_language;
        app.preferred_language().scoped(|| {
            ctx.run(
                RawInput {
                    events,
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1040., 640.))),
                    ..Default::default()
                },
                |ctx| {
                    if first {
                        app.choose_language(ctx)
                    } else {
                        app.options(ctx)
                    }
                },
            )
        })
    }
    fn click(app: &mut App, ctx: &Context, text: &str) {
        frame(app, ctx, vec![]);
        let out = frame(app, ctx, vec![]);
        let pos = out
            .shapes
            .iter()
            .rev()
            .find_map(|s| match &s.shape {
                Shape::Text(t) if t.galley.text() == text => Some(t.pos + t.galley.size() / 2.),
                _ => None,
            })
            .unwrap_or_else(|| panic!("Missing {text}"));
        for pressed in [true, false] {
            frame(
                app,
                ctx,
                vec![
                    Input::PointerMoved(pos),
                    Input::PointerButton {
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
    fn first_run_and_settings_remember_each_language() -> onzy::Result<()> {
        for &language in LANGUAGES {
            let tmp = tempfile::tempdir()?;
            let db = Store::init(tmp.path().to_owned(), None)?;
            let ctx = Context::default();
            ctx.set_fonts(czech_fonts());
            let mut app = App::new(db.clone())?;
            assert!(app.first_language && app.panels.setup);
            assert_eq!(app.preferred_language(), Language::English);
            assert!(!db.0.join("settings.json").exists());
            click(&mut app, &ctx, language.name());
            assert_eq!(app.preferred_language(), language);
            click(&mut app, &ctx, language.translate("Pokračovat"));
            assert!(!app.first_language && app.panels.setup);
            let reopened = App::new(db.clone())?;
            assert!(!reopened.first_language);
            assert_eq!(reopened.preferred_language(), language);
            let mut original = reopened.settings.clone();
            original["effort"] = json!("Custom");
            original["unfiledRules"] = json!("Preserve braces {} and diacritics · Žluťoučký");
            original["off"] = json!(["claude", "copilot"]);
            let custom = json!([{"title":"Zastavit","text":"Složky · {demo}"}]);
            db.save("prompts.json", &custom)?;
            for &next in LANGUAGES.iter().filter(|&&other| other != language) {
                db.save("settings.json", &original)?;
                let mut app = App::new(db.clone())?;
                app.prefs = true;
                app.input = "Složky · {demo}".to_owned();
                let ctx = Context::default();
                ctx.set_fonts(czech_fonts());
                click(&mut app, &ctx, language.name());
                click(&mut app, &ctx, next.name());
                assert_eq!(app.preferred_language(), next, "{language:?} to {next:?}");
                assert_eq!(app.input, "Složky · {demo}");
                let after = App::new(db.clone())?;
                assert_eq!(after.prompts, custom);
                let mut expected = original.clone();
                expected["language"] = json!(next.code());
                assert_eq!(after.settings, expected);
            }
            assert!(db.runs()?.is_empty());
        }
        Ok(())
    }

    #[test]
    fn narrow_sidebar_fits_all_five_translated_tabs() -> onzy::Result<()> {
        let tmp = tempfile::tempdir()?;
        let mut app = App::new(Store::init(tmp.path().to_owned(), None)?)?;
        app.classic.flow.preview("parallel");
        for &language in LANGUAGES {
            app.settings["language"] = json!(language.code());
            language.scoped(|| {
                for scale in [1., 1.25, 1.5, 2.] {
                    let ctx = Context::default();
                    ctx.set_fonts(czech_fonts());
                    for tab in [
                        Tab::Models,
                        Tab::Prompts,
                        Tab::Flow,
                        Tab::Bible,
                        Tab::Scripts,
                    ] {
                        app.classic.tab = tab;
                        let mut input = RawInput {
                            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(286., 628.))),
                            ..Default::default()
                        };
                        input
                            .viewports
                            .get_mut(&ViewportId::ROOT)
                            .unwrap()
                            .native_pixels_per_point = Some(scale);
                        let out = ctx.run(input, |ctx| {
                            CentralPanel::default().show(ctx, |ui| {
                                control_spacing(ui);
                                let width = ui.available_width();
                                app.library_panel(ui);
                                assert!(
                                    ui.min_rect().width() <= width + 1.,
                                    "{language:?} @ {scale} width={}",
                                    ui.min_rect().width()
                                );
                            });
                        });
                        let mut titles = out.shapes.iter().filter_map(|s| match &s.shape {
                            Shape::Text(t) => {
                                Some((t.galley.text(), Rect::from_min_size(t.pos, t.galley.size())))
                            }
                            _ => None,
                        });
                        let mut edge = 0.;
                        for key in ["Modely", "Prompty", "Průběh", "Bible", "Skripty"] {
                            let (_, rect) = titles
                                .find(|(label, _)| *label == tr(key))
                                .unwrap_or_else(|| panic!("Missing {language:?} {key}"));
                            assert!(
                                rect.left() >= edge && rect.right() < 256.,
                                "{language:?} {key} @ {scale}: {rect:?} after {edge}"
                            );
                            edge = rect.right() + 1.;
                        }
                    }
                }
            });
        }
        Ok(())
    }

    #[test]
    fn old_profiles_keep_czech_and_private_content() -> onzy::Result<()> {
        let tmp = tempfile::tempdir()?;
        let db = Store::init(tmp.path().to_owned(), None)?;
        db.save("setup.json", &json!(true))?;
        let prompts = json!([{"text":"Kopírovat"}]);
        db.save("prompts.json", &prompts)?;
        let app = App::new(db.clone())?;
        assert_eq!(app.preferred_language(), Language::Czech);
        assert!(!app.first_language);
        assert_eq!(app.prompts, prompts);
        assert!(!db.0.join("settings.json").exists());
        db.save("settings.json", &json!({"language":"unknown"}))?;
        assert_eq!(App::new(db)?.preferred_language(), Language::English);
        Ok(())
    }

    #[test]
    fn each_language_has_all_builtin_prompt_fields() {
        let templates: V = serde_json::from_str(include_str!("../templates.json")).unwrap();
        for &lang in LANGUAGES {
            for group in templates.as_object().unwrap().values() {
                for row in list(group) {
                    for key in ["title", "hint", "text"] {
                        let source = s(&row[key]);
                        let result = lang.translate(source);
                        assert_eq!(
                            source.matches('[').count(),
                            result.matches('[').count(),
                            "{lang:?} {result}"
                        );
                        assert_eq!(
                            source.matches(']').count(),
                            result.matches(']').count(),
                            "{lang:?} {result}"
                        );
                        if lang != Language::Czech {
                            assert_ne!(source, result, "{lang:?}");
                        }
                    }
                }
            }
        }
    }
}
