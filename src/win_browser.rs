//! WebView2 child windows share a profile inside the selected OnZy data directory.
use crate::bookmarks::*;
use eframe::egui::*;
use onzy::lang::{tr, trf};
use onzy::{V, json, list, s, store::Store};
use std::sync::mpsc;
use wry::{
    WebContext, WebView, WebViewBuilder,
    dpi::{PhysicalPosition, PhysicalSize},
};

struct Tab {
    view: WebView,
    address: String,
    last: String,
    changes: mpsc::Receiver<String>,
}
#[derive(Default)]
pub struct Browser {
    pub open: bool,
    pub catalog: bool,
    tabs: Vec<Tab>,
    active: usize,
    profile: Option<WebContext>,
    saved: Option<V>,
    library: bool,
    error: String,
}
impl Browser {
    fn add(&mut self, frame: &eframe::Frame, db: &Store, url: &str) {
        let profile = self
            .profile
            .get_or_insert_with(|| WebContext::new(Some(db.0.join("WebView2"))));
        let (tx, rx) = mpsc::channel();
        let result = WebViewBuilder::new_with_web_context(profile)
            .with_visible(false)
            .with_navigation_handler(|url| valid_url(&url))
            .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)
            .with_on_page_load_handler(move |_, url| {
                if valid_url(&url) {
                    let _ = tx.send(url);
                }
            })
            .with_url(url)
            .build_as_child(frame);
        match result {
            Ok(view) => {
                self.active = self.tabs.len();
                self.tabs.push(Tab {
                    view,
                    address: url.into(),
                    last: url.into(),
                    changes: rx,
                });
                self.library = false;
                self.error.clear();
            }
            Err(e) => self.error = trf("WebView2 nelze spustit. {}", &[&(e)]),
        }
    }
    pub fn panel(
        &mut self,
        frame: &eframe::Frame,
        ctx: &Context,
        covered: bool,
        preview: &mut Option<mpsc::Receiver<String>>,
        db: &Store,
    ) {
        if self.open && std::mem::take(&mut self.catalog) {
            self.add(frame, db, "https://claude.ai/connectors")
        }
        if self.open && self.tabs.is_empty() && self.error.is_empty() {
            self.add(frame, db, "https://www.google.com/")
        }
        let mut bounds = None;
        if self.open {
            self.saved
                .get_or_insert_with(|| db.load(BOOKMARKS, json!([])).unwrap_or_else(|_| json!([])));

            SidePanel::right("webview2")
                .default_width(490.)
                .width_range(400.0..=(ctx.available_rect().width() - 400.).max(400.))
                .show(ctx, |ui| {
                    crate::gui::control_spacing(ui);
                    ui.horizontal(|ui| {
                        if ui.button("+").on_hover_text(tr("Nový panel")).clicked() {
                            self.add(frame, db, "https://www.google.com/")
                        }
                        if ui.selectable_label(self.library, tr("Záložky")).clicked() {
                            self.library = !self.library
                        }
                        if ui.button(tr("Zavřít panel")).clicked() && !self.tabs.is_empty() {
                            self.tabs.remove(self.active);
                            self.active = self.active.saturating_sub(1);
                            self.open = !self.tabs.is_empty();
                        }
                        if ui.button(tr("Skrýt")).clicked() {
                            self.open = false;
                        }
                    });
                    if !self.error.is_empty() {
                        ui.label(&self.error);
                        if self.tabs.is_empty() {
                            ui.hyperlink_to(
                                tr("Nainstalovat WebView2 Runtime"),
                                "https://developer.microsoft.com/microsoft-edge/webview2/",
                            );
                        }
                        if ui.button(tr("Zkusit znovu")).clicked() {
                            self.error.clear()
                        }
                    }
                    ScrollArea::horizontal().show(ui, |ui| {
                        ui.horizontal(|ui| {
                            for (i, t) in self.tabs.iter().enumerate() {
                                let name = url::Url::parse(&t.last)
                                    .ok()
                                    .and_then(|u| u.host_str().map(str::to_owned))
                                    .unwrap_or_else(|| tr("Web").to_owned());
                                if ui.selectable_label(self.active == i, name).clicked() {
                                    self.active = i;
                                    self.library = false;
                                }
                            }
                        })
                    });
                    let Some(tab) = self.tabs.get_mut(self.active) else {
                        return;
                    };
                    for url in tab.changes.try_iter() {
                        if tab.address == tab.last {
                            tab.address = url.clone();
                        }
                        tab.last = url
                    }
                    let saved = self.saved.as_mut().unwrap();
                    let mut edit = None;
                    ui.horizontal(|ui| {
                        for (label, script) in [("←", "history.back()"), ("→", "history.forward()")]
                        {
                            if ui.button(label).clicked() {
                                let _ = tab.view.evaluate_script(script);
                            }
                        }
                        if ui.button("↻").clicked() {
                            let _ = tab.view.reload();
                        }
                        let field = ui.add(
                            TextEdit::singleline(&mut tab.address)
                                .desired_width((ui.available_width() - 100.).max(90.)),
                        );
                        if (field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)))
                            || ui.button(tr("Přejít")).clicked()
                        {
                            if let Some(url) = address(&tab.address) {
                                tab.address = url.to_string();
                                tab.last = tab.address.clone();
                                if let Err(e) = tab.view.load_url(url.as_str()) {
                                    self.error = e.to_string()
                                }
                                self.library = false;
                            } else {
                                self.error = tr("Neplatná webová adresa").into()
                            }
                        }
                        let marked = list(saved).iter().any(|b| b["url"] == tab.last);
                        if ui
                            .selectable_label(marked, "★")
                            .on_hover_text(tr("Přidat nebo odstranit záložku"))
                            .clicked()
                        {
                            edit = Some((tab.last.clone(), !marked))
                        }
                    });
                    if self.library {
                        ScrollArea::vertical().show(ui, |ui| {
                            for item in list(saved) {
                                let url = s(&item["url"]);
                                ui.horizontal(|ui| {
                                    if ui.button("×").clicked() {
                                        edit = Some((url.to_owned(), false))
                                    }
                                    if ui.link(s(&item["title"])).clicked() && valid_url(url) {
                                        let _ = tab.view.load_url(url);
                                        tab.address = url.into();
                                        tab.last = url.into();
                                        self.library = false;
                                    }
                                });
                            }
                        });
                    } else {
                        if ui.button(tr("Náhled textu stránky")).clicked() {
                            let (tx, rx) = mpsc::channel();
                            let repaint = ctx.clone();
                            match tab.view.evaluate_script_with_callback(
                                "document.body.innerText.slice(0,32000)",
                                move |json| {
                                    let _ = tx.send(
                                        serde_json::from_str::<String>(&json).unwrap_or_default(),
                                    );
                                    repaint.request_repaint();
                                },
                            ) {
                                Ok(()) => *preview = Some(rx),
                                Err(e) => self.error = e.to_string(),
                            }
                        }
                        bounds = Some(ui.available_rect_before_wrap());
                    }
                    if let Some((url, add)) = edit {
                        match update(db, &url, add.then_some(&url)) {
                            Ok(v) => *saved = v,
                            Err(e) => self.error = e.to_string(),
                        }
                    }
                });
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }
        for (i, t) in self.tabs.iter().enumerate() {
            let visible = self.open
                && !covered
                && !self.library
                && i == self.active
                && bounds.is_some_and(|r| r.height() > 10.);
            if visible && let Some(r) = bounds {
                let scale = ctx.pixels_per_point();
                let _ = t.view.set_bounds(wry::Rect {
                    position: PhysicalPosition::new(
                        (r.left() * scale) as i32,
                        (r.top() * scale) as i32,
                    )
                    .into(),
                    size: PhysicalSize::new(
                        (r.width() * scale) as u32,
                        (r.height() * scale) as u32,
                    )
                    .into(),
                });
            }
            let _ = t.view.set_visible(visible);
        }
    }
}
