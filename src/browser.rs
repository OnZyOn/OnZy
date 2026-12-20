//! Native WebKit panels. The chat has no access to the page unless the user
//! takes an explicit text preview and inserts it.
use eframe::egui::*;
use objc2::{MainThreadOnly, rc::Retained, runtime::AnyObject};
use objc2_app_kit::{NSApplication, NSView};
use objc2_foundation::{
    MainThreadMarker, NSError, NSPoint, NSRect, NSSize, NSString, NSURL, NSURLRequest,
};
use objc2_web_kit::{WKWebView, WKWebViewConfiguration, WKWebsiteDataStore};
use std::sync::mpsc;

#[derive(Default)]
pub struct Browser {
    pub open: bool,
    pub catalog: bool,
    host: Option<Retained<NSView>>,
    tabs: Vec<Tab>,
    active: usize,
    saved: Option<V>,
    library: bool,
    search: String,
    edit: Option<(String, String)>,
    focus: bool,
    error: String,
}
struct Tab {
    vault: crate::vault::Vault,
    show_login: bool,
    search_page: bool,
    query: String,
    found: Option<mpsc::Receiver<bool>>,
    miss: bool,
    view: Retained<WKWebView>,
    address: String,
    last: String,
}
fn address(raw: &str) -> Option<url::Url> {
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    let url = if raw.contains("://") {
        url::Url::parse(raw).ok()?
    } else if raw.contains('.') && !raw.contains(char::is_whitespace) {
        url::Url::parse(&format!("https://{raw}")).ok()?
    } else {
        let mut u = url::Url::parse("https://www.google.com/search").ok()?;
        u.query_pairs_mut().append_pair("q", raw);
        u
    };
    (matches!(url.scheme(), "http" | "https")
        && url.host().is_some()
        && url.username().is_empty()
        && url.password().is_none())
    .then_some(url)
}

use crate::gui::classic::icon;
use onzy::{V, json, list, s, store::Store};
const BOOKMARKS: &str = "bookmarks.json";
fn valid_url(raw: &str) -> bool {
    url::Url::parse(raw).is_ok_and(|v| {
        matches!(v.scheme(), "https" | "http")
            && v.host().is_some()
            && v.username().is_empty()
            && v.password().is_none()
    })
}
fn update(db: &Store, url: &str, title: Option<&str>) -> onzy::Result<V> {
    if !valid_url(url) {
        return Err("Uložit lze pouze adresu HTTP nebo HTTPS bez přihlašovacích údajů.".into());
    }
    let mut data = db.load(BOOKMARKS, json!([]))?;
    let rows = data.as_array_mut().ok_or("Neplatné záložky")?;
    if let Some(title) = title {
        let title = title.trim();
        let title = if title.is_empty() { url } else { title };
        let item = json!({"url":url,"title":title});
        if let Some(row) = rows.iter_mut().find(|r| r["url"] == url) {
            *row = item
        } else {
            rows.insert(0, item)
        }
    } else {
        rows.retain(|r| r["url"] != url)
    }
    db.save(BOOKMARKS, &data)?;
    Ok(data)
}
fn navigate(tab: &mut Tab, raw: &str) -> bool {
    let Some(url) = address(raw) else {
        return false;
    };
    let Some(ns) = NSURL::URLWithString(&NSString::from_str(url.as_str())) else {
        return false;
    };
    tab.address = url.to_string();
    tab.show_login = false;
    tab.vault = Default::default();
    // SAFETY: all navigation is dispatched from the main AppKit thread.
    unsafe {
        tab.view.loadRequest(&NSURLRequest::requestWithURL(&ns));
    }
    true
}
impl Browser {
    fn save_bookmark(&mut self, db: &Store, url: &str, title: Option<&str>) {
        match update(db, url, title) {
            Ok(data) => {
                self.saved = Some(data);
                self.edit = None;
                self.error.clear()
            }
            Err(e) => self.error = e.to_string(),
        }
    }
    fn bookmarks(&mut self, ui: &mut Ui, db: &Store, mtm: MainThreadMarker) {
        ui.horizontal(|ui| {
            ui.heading("Záložky");
            if !self.tabs[self.active].last.is_empty() && ui.button("Zpět na stránku").clicked() {
                self.library = false
            }
        });
        ui.add(
            TextEdit::singleline(&mut self.search)
                .hint_text("Hledat název nebo adresu")
                .desired_width(f32::INFINITY),
        );
        let filter = self.search.trim().to_lowercase();
        let mut visit = None;
        let mut change = None;
        ScrollArea::vertical()
            .id_salt("saved-pages")
            .show(ui, |ui| {
                let mut count = 0;
                for b in self.saved.as_ref().map(list).unwrap_or_default() {
                    let url = s(&b["url"]);
                    let title = s(&b["title"]);
                    if !valid_url(url)
                        || !filter.is_empty()
                            && !title.to_lowercase().contains(&filter)
                            && !url.to_lowercase().contains(&filter)
                    {
                        continue;
                    }
                    count += 1;
                    ui.push_id(url, |ui| {
                        if let Some((key, value)) = &mut self.edit
                            && key == url
                        {
                            let mut cancel = false;
                            ui.horizontal(|ui| {
                                let r = ui.add(
                                    TextEdit::singleline(value)
                                        .desired_width((ui.available_width() - 150.).max(60.)),
                                );
                                if ui.button("Uložit").clicked()
                                    || r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))
                                {
                                    change = Some((url.to_string(), Some(value.clone())))
                                }
                                if ui.button("Zrušit").clicked() {
                                    cancel = true
                                }
                            });
                            if cancel {
                                self.edit = None;
                            }
                        } else {
                            ui.horizontal(|ui| {
                                let w = (ui.available_width() - 116.).max(70.);
                                ui.allocate_ui_with_layout(
                                    vec2(w, 42.),
                                    Layout::top_down(Align::Min),
                                    |ui| {
                                        ui.spacing_mut().item_spacing.y = 2.;
                                        if ui
                                            .add(
                                                Button::new(RichText::new(title).strong())
                                                    .frame(false)
                                                    .truncate(),
                                            )
                                            .on_hover_text(url)
                                            .clicked()
                                        {
                                            visit = Some((url.to_string(), false))
                                        }
                                        ui.add(
                                            Label::new(RichText::new(url).small().weak())
                                                .truncate(),
                                        )
                                        .on_hover_text(url);
                                    },
                                );
                                if icon(ui, "plus.square", "Otevřít v novém panelu", false) {
                                    visit = Some((url.to_string(), true))
                                }
                                if icon(ui, "pencil", "Přejmenovat", false) {
                                    self.edit = Some((url.into(), title.into()))
                                }
                                if icon(ui, "trash", "Odebrat záložku", false) {
                                    change = Some((url.into(), None))
                                }
                            });
                        }
                        ui.separator();
                    });
                }
                if count == 0 {
                    ui.weak(if filter.is_empty() {
                        "Zadejte adresu nebo hledaný výraz. Hvězdičkou uložíte otevřenou stránku."
                    } else {
                        "Žádná odpovídající záložka."
                    });
                }
            });
        if let Some((url, title)) = change {
            self.save_bookmark(db, &url, title.as_deref())
        }
        if let Some((url, new)) = visit {
            if new {
                self.add(mtm)
            }
            self.library = false;
            self.focus = false;
            navigate(&mut self.tabs[self.active], &url);
        }
    }

    fn add(&mut self, mtm: MainThreadMarker) {
        // SAFETY: created and used exclusively by the AppKit event loop.
        unsafe {
            let cfg = WKWebViewConfiguration::new(mtm);
            cfg.setWebsiteDataStore(&WKWebsiteDataStore::nonPersistentDataStore(mtm));
            let view = WKWebView::initWithFrame_configuration(
                WKWebView::alloc(mtm),
                NSRect::new(NSPoint::new(0., 0.), NSSize::new(400., 400.)),
                &cfg,
            );
            view.setAllowsBackForwardNavigationGestures(true);
            view.setHidden(true);
            if let Some(host) = &self.host {
                host.addSubview(&view)
            }
            self.focus = true;
            self.active = self.tabs.len();
            self.tabs.push(Tab {
                vault: Default::default(),
                show_login: false,
                search_page: false,
                query: String::new(),
                found: None,
                miss: false,
                view,
                address: String::new(),
                last: String::new(),
            });
        }
    }
    pub fn panel(
        &mut self,
        ctx: &Context,
        covered: bool,
        preview: &mut Option<mpsc::Receiver<String>>,
        db: &Store,
    ) {
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        if self.host.is_none() {
            self.host = NSApplication::sharedApplication(mtm)
                .mainWindow()
                .and_then(|w| w.contentView());
        }
        if !self.open || self.host.is_none() {
            for tab in &self.tabs {
                tab.view.setHidden(true)
            }
            return;
        }
        if self.catalog {
            self.catalog = false;
            self.add(mtm);
            self.focus = false;
            self.library = false;
            navigate(&mut self.tabs[self.active], "https://claude.ai/connectors");
        } else if self.tabs.is_empty() {
            self.add(mtm)
        }
        if self.saved.is_none() {
            self.saved = Some(db.load(BOOKMARKS, json!([])).unwrap_or_else(|e| {
                self.error = e.to_string();
                json!([])
            }));
        }
        let shortcut = |key| !covered && ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, key));
        let max_width = (ctx.available_rect().width() - 400.).max(400.);
        SidePanel::right("webkit")
            .default_width(490.)
            .width_range(400.0..=max_width)
            .resizable(true)
            .show(ctx, |ui| {
                crate::gui::control_spacing(ui);
                ui.spacing_mut().item_spacing = vec2(4., 5.);
                let mut close = None;
                ui.horizontal(|ui| {
                    if icon(ui, "plus", "Nový panel  ⌘T", false) || shortcut(Key::T) {
                        self.add(mtm);
                        self.library = false
                    }
                    if icon(ui, "books.vertical", "Záložky", self.library) {
                        self.library = !self.library;
                        self.search.clear();
                        self.edit = None
                    }
                    if icon(ui, "sidebar.right", "Skrýt prohlížeč", false) {
                        self.open = false;
                    }
                    ScrollArea::horizontal().id_salt("tabs").show(ui, |ui| {
                        ui.horizontal(|ui| {
                            for (i, t) in self.tabs.iter().enumerate() {
                                // SAFETY: read on the main thread.
                                let label = unsafe { t.view.title() }
                                    .map(|v| v.to_string())
                                    .filter(|v| !v.is_empty())
                                    .unwrap_or_else(|| {
                                        if t.address.is_empty() {
                                            "Nový panel".into()
                                        } else {
                                            t.address.clone()
                                        }
                                    });
                                let r = ui
                                    .selectable_label(
                                        i == self.active,
                                        label.chars().take(17).collect::<String>(),
                                    )
                                    .on_hover_text(&label);
                                if r.clicked() {
                                    self.active = i;
                                    self.library = false;
                                    self.focus = false
                                }
                                if r.middle_clicked()
                                    || ui.small_button("×").on_hover_text("Zavřít panel").clicked()
                                {
                                    close = Some(i)
                                }
                                if self.focus && i == self.active {
                                    r.scroll_to_me(None)
                                }
                            }
                        });
                    });
                });
                if shortcut(Key::W) {
                    close = Some(self.active)
                }
                if let Some(i) = close {
                    let t = self.tabs.remove(i);
                    // SAFETY: view belongs to this window on the main thread.
                    unsafe {
                        t.view.stopLoading();
                    }
                    t.view.removeFromSuperview();
                    if self.tabs.is_empty() {
                        self.open = false;
                        self.active = 0;
                        return;
                    }
                    if i < self.active || self.active >= self.tabs.len() {
                        self.active = self.active.saturating_sub(1)
                    }
                    self.library = false;
                    self.focus = false;
                }
                for (i, t) in self.tabs.iter().enumerate() {
                    if i != self.active || covered || !self.open {
                        t.view.setHidden(true)
                    }
                }
                if !self.open {
                    return;
                }
                let mut change = None;
                let tab = &mut self.tabs[self.active];
                // SAFETY: All WebKit calls are made on the main thread and URLs are checked before navigation.
                unsafe {
                    let web = tab.view.clone();
                    let here = web
                        .URL()
                        .and_then(|u| u.absoluteString())
                        .map(|v| v.to_string())
                        .unwrap_or_default();
                    let id = Id::new(("address", self.active));
                    if here != tab.last {
                        tab.last = here.clone();
                        tab.show_login = false;
                        tab.vault = Default::default();
                        if !ui.memory(|m| m.has_focus(id)) {
                            tab.address = here.clone();
                        }
                    }
                    let valid = valid_url(&here);
                    let bookmarked = self
                        .saved
                        .as_ref()
                        .is_some_and(|v| list(v).iter().any(|b| b["url"] == here));
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled_ui(web.canGoBack(), |ui| {
                                icon(ui, "chevron.left", "Zpět", false)
                            })
                            .inner
                        {
                            web.goBack();
                            self.library = false;
                        }
                        if ui
                            .add_enabled_ui(web.canGoForward(), |ui| {
                                icon(ui, "chevron.right", "Vpřed", false)
                            })
                            .inner
                        {
                            web.goForward();
                            self.library = false;
                        }
                        if web.isLoading() {
                            if icon(ui, "xmark", "Zastavit načítání", false) {
                                web.stopLoading()
                            }
                        } else if icon(ui, "arrow.clockwise", "Obnovit  ⌘R", false)
                            || shortcut(Key::R)
                        {
                            web.reload();
                            self.library = false
                        }
                        let mut r = TextEdit::singleline(&mut tab.address)
                            .id(id)
                            .hint_text("Adresa nebo hledání")
                            .desired_width((ui.available_width() - 85.).max(85.))
                            .show(ui);
                        if !covered && (self.focus || shortcut(Key::L)) {
                            self.focus = false;
                            r.response.request_focus();
                            r.state.cursor.set_char_range(Some(text::CCursorRange::two(
                                text::CCursor::new(0),
                                text::CCursor::new(tab.address.chars().count()),
                            )));
                            r.state.store(ctx, id);
                        }
                        if icon(ui, "arrow.right.circle", "Přejít", false)
                            || r.response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))
                        {
                            let input = tab.address.clone();
                            if navigate(tab, &input) {
                                self.library = false;
                                self.error.clear();
                            } else {
                                self.error = "Neplatná webová adresa".into()
                            }
                        }
                        if ui
                            .add_enabled_ui(valid, |ui| {
                                icon(
                                    ui,
                                    if bookmarked { "star.fill" } else { "star" },
                                    if bookmarked {
                                        "Odebrat záložku  ⌘D"
                                    } else {
                                        "Přidat záložku  ⌘D"
                                    },
                                    bookmarked,
                                )
                            })
                            .inner
                            || valid && shortcut(Key::D)
                        {
                            change = Some((
                                here.clone(),
                                (!bookmarked).then(|| {
                                    web.title().map(|t| t.to_string()).unwrap_or_default()
                                }),
                            ));
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        if icon(ui, "key", "Klíčenka", tab.show_login) {
                            tab.show_login = !tab.show_login;
                            self.library = false;
                            tab.vault = Default::default()
                        }
                        if icon(ui, "lock.rectangle", "Hesla macOS", false) {
                            let _ = std::process::Command::new("/usr/bin/open")
                                .args(["-b", "com.apple.Passwords"])
                                .spawn();
                        }
                        ui.add_enabled_ui(valid, |ui| {
                            if icon(ui, "doc.on.doc", "Kopírovat adresu", false) {
                                ctx.copy_text(here.clone())
                            }
                            if icon(ui, "safari", "Otevřít ve výchozím prohlížeči", false) {
                                ctx.open_url(OpenUrl::new_tab(&here))
                            }
                        });
                        let find = icon(
                            ui,
                            "magnifyingglass",
                            "Najít na stránce  ⌘F",
                            tab.search_page,
                        ) || shortcut(Key::F);
                        if find {
                            self.library = false;
                            tab.search_page = !tab.search_page;
                            tab.miss = false;
                            if tab.search_page {
                                ui.memory_mut(|m| m.request_focus(id.with("find")));
                            }
                        }
                        if icon(ui, "minus.magnifyingglass", "Oddálit", false) {
                            web.setPageZoom((web.pageZoom() - 0.1).max(0.5))
                        }
                        if ui
                            .small_button(format!("{:.0} %", web.pageZoom() * 100.))
                            .on_hover_text("Původní velikost")
                            .clicked()
                        {
                            web.setPageZoom(1.)
                        }
                        if icon(ui, "plus.magnifyingglass", "Přiblížit", false) {
                            web.setPageZoom((web.pageZoom() + 0.1).min(3.))
                        }
                        if ui
                            .add_enabled(
                                valid && !self.library && preview.is_none(),
                                Button::new("Náhled textu").small(),
                            )
                            .clicked()
                        {
                            let (tx, rx) = mpsc::channel();
                            *preview = Some(rx);
                            let ctx = ctx.clone();
                            let block = block2::RcBlock::new(
                                move |result: *mut AnyObject, _: *mut NSError| {
                                    let value = result
                                        .as_ref()
                                        .and_then(|o| o.downcast_ref::<NSString>())
                                        .map(|s| s.to_string())
                                        .unwrap_or_default();
                                    let _ = tx.send(value);
                                    ctx.request_repaint();
                                },
                            );
                            web.evaluateJavaScript_completionHandler(
                                &NSString::from_str("document.body.innerText.slice(0,32000)"),
                                Some(&block),
                            );
                        }
                    });
                    if tab.search_page && !self.library {
                        if let Some(rx) = &tab.found
                            && let Ok(found) = rx.try_recv()
                        {
                            tab.miss = !found;
                            tab.found = None;
                        }
                        ui.horizontal(|ui| {
                            let r = ui.add(
                                TextEdit::singleline(&mut tab.query)
                                    .id(id.with("find"))
                                    .desired_width((ui.available_width() - 174.).max(60.))
                                    .hint_text("Najít na stránce"),
                            );
                            let prev = icon(ui, "chevron.up", "Předchozí výskyt", false);
                            let next = icon(ui, "chevron.down", "Další výskyt", false);
                            if (prev
                                || next
                                || r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)))
                                && !tab.query.is_empty()
                            {
                                let cfg = objc2_web_kit::WKFindConfiguration::new(mtm);
                                cfg.setBackwards(prev);
                                cfg.setWraps(true);
                                cfg.setCaseSensitive(false);
                                let (tx, rx) = mpsc::channel();
                                tab.found = Some(rx);
                                let block = block2::RcBlock::new(
                                    move |result: std::ptr::NonNull<
                                        objc2_web_kit::WKFindResult,
                                    >| {
                                        let _ = tx.send(result.as_ref().matchFound());
                                    },
                                );
                                web.findString_withConfiguration_completionHandler(
                                    &NSString::from_str(&tab.query),
                                    Some(&cfg),
                                    &block,
                                );
                                r.request_focus();
                            }
                            if tab.miss {
                                ui.small("Nenalezeno");
                            }
                            if icon(ui, "xmark", "Zavřít hledání", false)
                                || ui.input(|i| i.key_pressed(Key::Escape))
                            {
                                tab.search_page = false;
                            }
                        });
                    }
                    if web.isLoading() {
                        ui.add(ProgressBar::new(web.estimatedProgress() as f32).desired_height(3.));
                    }
                    if let Some((url, title)) = change {
                        self.save_bookmark(db, &url, title.as_deref())
                    }
                    if !self.error.is_empty() {
                        ui.colored_label(ui.visuals().error_fg_color, &self.error);
                    }
                    if self.library || here.is_empty() && !web.isLoading() {
                        web.setHidden(true);
                        self.bookmarks(ui, db, mtm);
                        return;
                    }
                    let tab = &mut self.tabs[self.active];
                    if tab.show_login {
                        tab.vault.show(ui, &web, mtm);
                    }
                    let r = ui.available_rect_before_wrap();
                    web.setHidden(covered || r.height() < 10.);
                    if r.height() >= 10.
                        && let Some(host) = &self.host
                    {
                        let y = if host.isFlipped() {
                            r.top() as f64
                        } else {
                            host.bounds().size.height - r.bottom() as f64
                        };
                        web.setFrame(NSRect::new(
                            NSPoint::new(r.left() as f64, y),
                            NSSize::new(r.width() as f64, r.height() as f64),
                        ));
                    }
                }
            });
        ctx.request_repaint_after(std::time::Duration::from_millis(250));
    }
}
#[test]
fn web_address() {
    assert_eq!(address("example.org").unwrap().scheme(), "https");
    assert!(address("file:///tmp/x").is_none());
    assert!(address("https://user@example.com").is_none());
    assert!(address("dvě slova").unwrap().query().is_some());
}

#[test]
fn bookmarks_persist_and_validate() -> onzy::Result<()> {
    let temp = tempfile::tempdir()?;
    let db = Store(temp.path().to_owned());
    let link = "https://example.org/a?x=1#test";
    update(&db, link, Some("One"))?;
    update(&db, "https://other.example/", Some("Other"))?;
    update(&db, link, Some("Two"))?;
    assert!(update(&db, "file:///tmp/test", Some("invalid")).is_err());
    assert!(update(&db, "https://user@example.com", Some("invalid")).is_err());
    let data = db.load(BOOKMARKS, json!([]))?;
    assert_eq!(list(&data).len(), 2);
    assert_eq!(data[1]["title"], "Two");
    assert_eq!(list(&update(&db, link, None)?).len(), 1);
    Ok(())
}
