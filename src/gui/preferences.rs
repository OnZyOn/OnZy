use super::*;
use onzy::lang::{tr, trf};
const SECTIONS: [(&str, &str); 9] = [
    ("gearshape", "Obecné"),
    ("cpu", "Modely a effort"),
    ("gauge", "Limity a spotřeba"),
    ("person.crop.circle", "Agent a MCP"),
    ("puzzlepiece", "Konektory a hlas"),
    ("iphone", "Telefon"),
    ("wand.and.stars", "Prompty a dovednosti"),
    ("hand.raised", "Historie a soukromí"),
    ("internaldrive", "Místní modely"),
];

fn group(ui: &mut Ui, title: &str, body: impl FnOnce(&mut Ui)) {
    ui.add_space(4.);
    ui.label(RichText::new(title).font(bold(13.)));
    surface(ui, body);
}

fn action(ui: &mut Ui, label: &str) -> Response {
    ui.add(Button::new(label).min_size(vec2(224., 26.)))
}
fn toggle(ui: &mut Ui, settings: &mut V, key: &str, label: &str) {
    let mut on = settings[key].as_bool().unwrap_or(matches!(
        key,
        "whip" | "spread" | "autoAgent" | "independent"
    ));
    if switch(ui, &mut on, label) {
        settings[key] = json!(on)
    }
}
fn switch(ui: &mut Ui, value: &mut bool, label: &str) -> bool {
    let galley = ui.painter().layout(
        label.to_owned(),
        FontId::proportional(13.5),
        ui.visuals().text_color(),
        (ui.available_width() - 45.).max(1.),
    );
    let (rect, response) = ui.allocate_exact_size(
        vec2(ui.available_width(), (galley.size().y + 6.).max(25.)),
        Sense::click(),
    );
    if response.clicked() {
        *value = !*value;
    }
    let on = *value;
    response.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, ui.is_enabled(), on, label));
    let t = ui.ctx().animate_bool(response.id, on);
    let right = rect.right_center();
    let track = Rect::from_center_size(right - vec2(17., 0.), vec2(34., 20.));
    let fill = if on {
        color(ui.visuals().dark_mode, 0x147bf3, 0x258cf9)
    } else {
        color(ui.visuals().dark_mode, 0xcacac6, 0x636360)
    };
    ui.painter().galley(
        rect.left_center() - vec2(0., galley.size().y * 0.5),
        galley,
        ui.visuals().text_color(),
    );
    ui.painter().rect_filled(track, 10, fill);
    ui.painter().circle_filled(
        track.left_center() + vec2(10. + 14. * t, 0.),
        8.,
        Color32::WHITE,
    );
    if response.has_focus() {
        ui.painter().rect_stroke(
            track.expand(2.),
            12,
            Stroke::new(1_f32, ui.visuals().hyperlink_color),
            StrokeKind::Outside,
        );
    }
    response.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

#[derive(Default)]
struct Pending {
    login: Option<&'static str>,
    check: bool,

    leave: bool,
}
impl App {
    fn settings_body(&mut self, ui: &mut Ui, current: usize, ctx: &Context, pending: &mut Pending) {
        match current {
            0 => {
                group(ui, tr("Chování aplikace"), |ui| {
                    self.language_setting(ui);
                    toggle(
                        ui,
                        &mut self.settings,
                        "whip",
                        tr("Zvuk při odeslání zadání"),
                    );
                    toggle(
                        ui,
                        &mut self.settings,
                        "reduceMotion",
                        tr("Omezit pohyb paprsků, kruhů a počítadel"),
                    );
                    let mut awake = self.wake.is_some();
                    if switch(ui, &mut awake, tr("Neuspávat počítač při nečinnosti")) {
                        if awake {
                            match platform::stay_awake() {
                                Ok(child) => self.wake = Some(child),
                                Err(e) => self.info = e.to_string(),
                            }
                        } else {
                            self.wake = None;
                        }
                    }
                });
                group(ui, tr("Aktualizace"), |ui| self.updates.settings(ui));
                group(ui, tr("Služby"), |ui| {
                    ui.weak(tr("Při chybě převezme úkol další povolená služba."));
                    let mut off = list(&self.settings["off"]).to_vec();
                    for (key, label, tool) in SERVICES {
                        let mut enabled = !off.contains(&json!(key));
                        let installed = find(tool).is_some();
                        ui.horizontal(|ui| {
                            ui.allocate_ui_with_layout(
                                vec2(100., 26.),
                                Layout::left_to_right(Align::Center),
                                |ui| {
                                    ui.set_width(100.);
                                    ui.label(RichText::new(label).font(bold(13.)));
                                },
                            );
                            ui.weak(if installed {
                                tr("Nainstalováno")
                            } else {
                                tr("Nenainstalováno")
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.allocate_ui_with_layout(
                                    vec2(36., 25.),
                                    Layout::left_to_right(Align::Center),
                                    |ui| {
                                        if switch(ui, &mut enabled, "") {
                                            off.retain(|v| v != key);
                                            if !enabled {
                                                off.push(json!(key))
                                            }
                                        }
                                    },
                                )
                                .response
                                .on_hover_text(trf("Povolit {}", &[&(label)]));
                                if matches!(key, "gemini" | "copilot")
                                    && self.rx.is_none()
                                    && installed
                                    && ui.button(tr("Přihlásit")).clicked()
                                {
                                    pending.login = Some(key)
                                }
                            });
                        });
                    }
                    if action(ui, tr("Katalog Free · Groq")).clicked() {
                        self.free_catalog.open = true;
                        pending.leave = true;
                    }
                    if list(&self.settings["off"]) != off {
                        self.settings["off"] = json!(off);
                    }

                    ui.separator();
                    if action(ui, tr("Nastavit a nainstalovat služby")).clicked() {
                        self.panels.setup = true;
                        pending.leave = true;
                    }
                    if action(ui, tr("Účty, odhlášení a limity")).clicked() {
                        self.panels.accounts = true;
                        pending.leave = true;
                    }
                });
            }
            1 => {
                group(ui, tr("Zpracování úloh"), |ui| {
                    for (label, key, items) in [
                        (
                            tr("Plán a kontrola"),
                            "priority",
                            &[("claude", "Claude"), ("chatgpt", "ChatGPT")][..],
                        ),
                        (
                            "Effort",
                            "effort",
                            &[
                                ("Free", "Free"),
                                ("Medium", "Medium"),
                                ("High", "High"),
                                ("Custom", "Custom"),
                            ][..],
                        ),
                    ] {
                        ui.horizontal(|ui| {
                            ui.label(label);
                            let w = items.len() as f32 * 62. + 2.;
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.allocate_ui_with_layout(
                                    vec2(w, 22.),
                                    Layout::left_to_right(Align::Center),
                                    |ui| segment(ui, &mut self.settings[key], items),
                                );
                            });
                        });
                    }
                    ui.weak(match s(&self.settings["effort"]) {
                        "Free" => tr("Ve výchozím stavu zdarma. Předplatné lze zapnout ručně."),
                        "Custom" => tr("Vlastní výběr v panelu Modely. Začíná prázdný."),
                        "High" => tr("Nejvýkonnější placené modely pro náročné úlohy."),
                        _ => tr("Placené modely s nižší spotřebou tokenů."),
                    });
                    ui.separator();
                    toggle(
                        ui,
                        &mut self.settings,
                        "spread",
                        tr("Upřednostnit méně využité modely a střídat je"),
                    );
                    toggle(
                        ui,
                        &mut self.settings,
                        "multi",
                        tr("Zpracovat nezávislé kroky souběžně"),
                    );
                    toggle(
                        ui,
                        &mut self.settings,
                        "economyWorkers",
                        tr("Pro dílčí kroky přednostně používat Local a Free"),
                    );
                    if self.settings["economyWorkers"] == true {
                        ui.weak(tr("U krátkých dotazů omezí počet dílčích kroků. Bez vhodného pomocníka zůstává původní výběr. Řízení, kontrola, agent i Test mohou čerpat předplatné."));
                    }
                    toggle(
                        ui,
                        &mut self.settings,
                        "independent",
                        tr("Druhé řešení u velmi náročných dotazů"),
                    );
                });
                group(ui, tr("Volba modelů"), |ui| {
                    ui.weak(tr("Test zahrne všechny modely povolených služeb bez ohledu na Effort a výběr pro úlohy. Čerpá i placené kvóty. Místní modely se zkoušejí postupně."));
                    if ui
                        .add_enabled(
                            self.rx.is_none() && !self.panels.generating,
                            Button::new(tr("Vyzkoušet všechny modely · čerpá limity")),
                        )
                        .clicked()
                    {
                        pending.check = true;
                    }
                    ui.weak(tr("Model s hvězdou rozdělí práci a zkontroluje výsledky. Přednost má nejvýše umístěný zapnutý model zvolené služby Claude nebo ChatGPT."));
                    ui.collapsing(tr("Výběr modelů podle činnosti"), |ui| {
                        for (role, title) in [
                            ("planning", tr("Plánování")),
                            ("quick", tr("Rychlá práce")),
                            ("coding", tr("Kód")),
                            ("writing", tr("Psaní")),
                            ("analysis", tr("Analýza")),
                        ] {
                            ui.collapsing(title, |ui| {
                                let mut chosen = list(&self.settings["routing"][role]).to_vec();
                                let local = self
                                    .panels
                                    .models
                                    .iter()
                                    .filter(|v| v["installed"] == true && v["engine"] == "Ollama")
                                    .map(|v| s(&v["source"]).to_owned())
                                    .collect::<Vec<_>>();
                                for m in engine::pool(
                                    &self.runtime_settings(),
                                    role,
                                    false,
                                    false,
                                    &local,
                                ) {
                                    let mut on = chosen.contains(&m);
                                    let id = s(&m["model"]);
                                    let label = online::lookup(id).map_or(id, |entry| entry.name);
                                    if ui.checkbox(&mut on, label).changed() {
                                        chosen.retain(|v| v != &m);
                                        if on {
                                            chosen.push(m)
                                        }
                                        self.settings["routing"][role] = json!(chosen)
                                    }
                                }
                            });
                        }
                    });
                });
            }
            2 => {
                group(ui, tr("Účty a limity"), |ui| {
                    ui.weak(tr(
                        "Přihlášení, další účty a přehled pětihodinových a týdenních limitů.",
                    ));
                    if ui.button(tr("Spravovat účty a limity")).clicked() {
                        self.panels.accounts = true;
                        pending.leave = true;
                    }
                });
                group(ui, tr("Spotřeba tokenů"), |ui| {
                    let live = live_tokens();
                    if self.totals.is_empty() && live.is_empty() {
                        ui.weak(tr("Zatím nebyla zaznamenána žádná spotřeba."));
                    } else {
                        let mut rows = self.totals.clone();
                        for name in live.keys() {
                            rows.entry(name.clone()).or_default();
                        }
                        let columns = |ui: &mut Ui,
                                       model: &str,
                                       day: String,
                                       month: String,
                                       header: bool| {
                            ui.horizontal(|ui| {
                                let text = |s: &str| {
                                    if header {
                                        RichText::new(s).strong()
                                    } else {
                                        RichText::new(s)
                                    }
                                };
                                for (value, width, right) in [
                                    (
                                        model,
                                        ui.available_width()
                                            - 240.
                                            - 2. * ui.spacing().item_spacing.x,
                                        false,
                                    ),
                                    (day.as_str(), 120., true),
                                    (month.as_str(), 120., true),
                                ] {
                                    let layout = if right {
                                        Layout::right_to_left(Align::Center)
                                    } else {
                                        Layout::left_to_right(Align::Center)
                                    };
                                    ui.allocate_ui_with_layout(vec2(width, 22.), layout, |ui| {
                                        ui.set_width(width);
                                        ui.add(Label::new(text(value)).truncate())
                                            .on_hover_text(value);
                                    });
                                }
                            });
                        };
                        columns(
                            ui,
                            tr("Model"),
                            tr("Dnes").into(),
                            tr("Tento měsíc").into(),
                            true,
                        );
                        ui.separator();
                        for (name, row) in &rows {
                            let extra = live.get(name).copied();
                            columns(
                                ui,
                                name,
                                token_count(row[0], extra),
                                token_count(row[1], extra),
                                false,
                            );
                        }
                    }
                });
            }
            3 => {
                group(ui, tr("Práce s projekty"), |ui| {
                    toggle(
                        ui,
                        &mut self.settings,
                        "autoAgent",
                        tr("Automaticky zapnout agenta v Medium, High nebo s projektem"),
                    );
                    toggle(
                        ui,
                        &mut self.settings,
                        "propose",
                        tr("Navrhovat změny souborů ke schválení"),
                    );
                });
                group(ui, tr("Oprávnění a externí nástroje"), |ui| {
                    ui.add_enabled_ui(self.rx.is_none(), |ui| {
                        switch(
                            ui,
                            &mut self.whole_mac,
                            tr("Agent · celý počítač jen do ukončení aplikace"),
                        );
                    });
                    ui.weak(tr("Pouze ručně vybraný Agent bez fotek. Každý úkol a přístup potvrzujete. Výstupy se předají modelu. Mimo projekty nelze vracet změny."));
                    if cfg!(unix)
                        && self.whole_mac
                        && ui
                            .button(tr("Otevřít nastavení přístupu k disku"))
                            .clicked()
                    {
                        let _=std::process::Command::new("/usr/bin/open").arg("x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles").spawn();
                    }

                    let mut enabled = self.settings["rustMcp"] == true;
                    ui.separator();
                    if switch(ui, &mut enabled, tr("Povolit MCP pro agenta ChatGPT")) {
                        self.settings["rustMcp"] = json!(enabled);
                    }
                    if enabled {
                        let mut url = s(&self.settings["mcpURL"]).to_string();
                        if ui
                            .add(TextEdit::singleline(&mut url).hint_text("https://…"))
                            .changed()
                        {
                            self.settings["mcpURL"] = json!(url);
                        }
                    }
                });
            }
            4 => {
                group(ui, tr("Data z počítače"), |ui| {
                    ui.weak(tr(
                        "Vyberte zdroj dat. Před vložením do zadání uvidíte náhled.",
                    ));
                    if ui.button(tr("Otevřít konektory")).clicked() {
                        self.tools.connectors.show = true;
                        self.tools.open = true;
                        pending.leave = true;
                    }
                });
                group(ui, tr("Hlas"), |ui| {
                    self.tools.dictionary_ui(ui, &self.db);
                    ui.weak(if cfg!(windows){tr("Přepis používá nastavení řeči ve Windows. Zvuk může zpracovat Microsoft.")}else{tr("Při nedostupnosti místního přepisu si OnZy vyžádá souhlas se zpracováním přes Apple.")});
                    if ui
                        .add_enabled(
                            self.tools.voice.is_none() && self.rx.is_none(),
                            Button::new(tr("Spustit diktování")),
                        )
                        .clicked()
                    {
                        self.tools.dictate();
                        pending.leave = true;
                    }
                });
                group(ui, "Stack Overflow", |ui| {
                    toggle(
                        ui,
                        &mut self.settings,
                        "autoStack",
                        tr("Hledat veřejně podle názvů technologií"),
                    )
                });
            }
            5 => group(ui, tr("Párování telefonu"), |ui| {
                ui.weak(tr("Pouze na důvěryhodné Wi-Fi. HTTP není šifrované. Spárovaný telefon může číst konverzace a spouštět textové úlohy."));
                if let Some(phone) = &self.phone {
                    phone.draw(ui);
                    if ui.button(tr("Odpojit telefon a vypnout server")).clicked() {
                        self.phone = None;
                    }
                } else if ui.button(tr("Spárovat telefon na 5 minut")).clicked() {
                    match phone::Phone::start(ctx) {
                        Ok(p) => self.phone = Some(p),
                        Err(e) => self.info = e.to_string(),
                    }
                }
            }),
            6 => group(ui, tr("Knihovna promptů"), |ui| {
                ui.label(trf(
                    "9 šablon   ·   5 dovedností   ·   {} vlastních promptů",
                    &[&(list(&self.prompts).len())],
                ));
                ui.weak(tr("Kliknutím na šablonu ji vložíte do zadání. Vlastní prompt odeberete pravým tlačítkem."));
                if ui.button(tr("Otevřít prompty")).clicked() {
                    self.library = true;
                    self.classic.tab = Tab::Prompts;
                    self.tools.browser.open = false;
                    pending.leave = true;
                }
            }),
            7 => group(ui, tr("Kontext konverzací"), |ui| {
                toggle(
                    ui,
                    &mut self.settings,
                    "acrossFolders",
                    tr("Sdílet kontext mezi složkami"),
                );
                ui.weak(tr("Po zapnutí může OnZy při sestavování zadání použít také konverzace z jiných složek."));
                ui.separator();
                ui.label(trf(
                    "Archivované konverzace · {}",
                    &[&(list(&self.settings["archived"]).len())],
                ));
                ui.weak(tr(
                    "Archivované konverzace obnovíte v levém panelu historie.",
                ));
            }),
            _ => group(ui, "Local", |ui| {
                ui.label(format!(
                    "{}   ·   {} GB RAM",
                    local::chip(),
                    local::memory()
                ));
                ui.weak(tr("Katalog je seřazený podle doporučené paměti. V Local najdete nainstalované modely."));
                ui.horizontal(|ui| {
                    for (catalog, title) in [
                        (false, tr("Stažené modely")),
                        (true, tr("Katalog ke stažení")),
                    ] {
                        if ui
                            .add(Button::new(title).min_size(vec2(154., 26.)))
                            .clicked()
                        {
                            self.panels.local(catalog, ctx, &self.db);
                            pending.leave = true;
                        }
                    }
                });
            }),
        }
    }

    pub(super) fn options(&mut self, ctx: &Context) {
        if !self.prefs {
            return;
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            self.prefs = false;
            return;
        }
        let old = self.settings.clone();
        let mut pending = Pending::default();
        let mut open = true;

        let height = (ctx.content_rect().height() - 105.).clamp(420., 550.);

        Window::new(tr("Nastavení"))
            .id(Id::new("settings_window"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_pos(ctx.content_rect().center() - vec2(415., (height + 68.) * 0.5))
            .show(ctx, |ui| {
                control_spacing(ui);
                ui.horizontal_top(|ui| {
                    ui.allocate_ui_with_layout(
                        vec2(202., height),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.set_width(202.);
                            ui.spacing_mut().item_spacing.y = 3.;
                            for (i, (image, title)) in SECTIONS.iter().enumerate() {
                                if matches!(i, 3 | 6) {
                                    ui.add_space(8.);
                                }
                                if row(ui, image, tr(title), "", self.classic.section == i)
                                    .clicked()
                                {
                                    self.classic.section = i;
                                }
                            }
                        },
                    );
                    ui.separator();
                    ui.allocate_ui_with_layout(
                        vec2(577., height),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.set_width(577.);
                            let current = self.classic.section.min(SECTIONS.len() - 1);
                            ui.add_space(4.);
                            ui.label(RichText::new(tr(SECTIONS[current].1)).font(bold(21.)));
                            ScrollArea::vertical()
                                .id_salt(("settings", current))
                                .max_height(height - 42.)
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width() - 10.);
                                    self.settings_body(ui, current, ctx, &mut pending);
                                });
                        },
                    );
                });
            });
        let Pending {
            login,
            check,

            leave,
        } = pending;
        self.prefs = open && !leave;
        if old != self.settings {
            self.save("settings.json")
        }
        if check {
            self.start_check(ctx);
        }
        if let Some(key) = login {
            let (tx, rx) = mpsc::channel();
            self.rx = Some(rx);
            self.stop = Arc::default();
            let stop = self.stop.clone();
            let ctx = ctx.clone();
            self.prefs = false;
            self.info = tr("Dokončete přihlášení v prohlížeči").into();
            std::thread::spawn(move || {
                let result = onzy::provider::login(key, 0, false, &stop);
                let _ = tx.send(Event::Login(match result {
                    Ok(()) => tr("Přihlášení dokončeno").into(),
                    Err(e) => e.to_string(),
                }));
                ctx.request_repaint();
            });
        }
    }
}

#[test]
fn settings_sections_do_not_change_preferences_on_visit() -> onzy::Result<()> {
    let tmp = tempfile::tempdir()?;
    let mut app = App::new(Store::init(tmp.path().join("db"), None)?)?;
    let original = app.settings.clone();
    let ctx = Context::default();
    ctx.set_fonts(czech_fonts());
    for (current, _) in SECTIONS.iter().enumerate() {
        let mut pending = Pending::default();
        let _ = ctx.run(RawInput::default(), |ctx| {
            CentralPanel::default().show(ctx, |ui| {
                ui.set_width(550.);
                app.settings_body(ui, current, ctx, &mut pending);
            });
        });
        assert!(!pending.check && !pending.leave && pending.login.is_none());
        assert_eq!(original, app.settings, "{}", SECTIONS[current].1);
    }
    Ok(())
}

#[test]
fn translated_settings_sections_fit_the_available_column() -> onzy::Result<()> {
    let tmp = tempfile::tempdir()?;
    let mut app = App::new(Store::init(tmp.path().join("db"), None)?)?;
    for &language in onzy::lang::LANGUAGES {
        app.settings["language"] = json!(language.code());
        language.scoped(|| {
            for scale in [1., 1.25, 1.5, 2.] {
                let ctx = Context::default();
                ctx.set_fonts(czech_fonts());
                ctx.set_pixels_per_point(scale);
                for (i, (_, name)) in SECTIONS.iter().enumerate() {
                    let mut width = 0.0;
                    let _ = ctx.run(RawInput::default(), |ctx| {
                        CentralPanel::default().show(ctx, |ui| {
                            control_spacing(ui);
                            ui.set_width(550.);
                            let rect = Rect::from_min_size(ui.cursor().min, vec2(550., 500.));
                            let mut child = ui.new_child(
                                UiBuilder::new()
                                    .max_rect(rect)
                                    .layout(Layout::top_down(Align::Min)),
                            );
                            app.settings_body(&mut child, i, ctx, &mut Pending::default());
                            width = child.min_rect().width();
                        });
                    });
                    assert!(width <= 551., "{language:?} {name} @ {scale} width={width}");
                }
            }
        });
    }
    Ok(())
}
