//! Shared desktop tools with platform-specific implementations.
#[cfg(windows)]
pub use crate::win::{device, pasted_photo, recognize};
use eframe::egui::*;
#[cfg(unix)]
use objc2::AnyThread;
use onzy::lang::tr;
#[cfg(unix)]
use onzy::lang::trf;

#[cfg(unix)]
use objc2_foundation::{NSArray, NSDictionary, NSString, NSURL};
#[cfg(unix)]
use objc2_vision::{VNImageRequestHandler, VNRecognizeTextRequest};

use onzy::{V, json, reliability, s, store::Store};
use std::sync::mpsc;

#[cfg(unix)]
pub fn recognize(path: &std::path::Path) -> onzy::Result<String> {
    let url = NSURL::fileURLWithPath(&NSString::from_str(
        path.to_str().ok_or(tr("Neplatná cesta"))?,
    ));
    let req = VNRecognizeTextRequest::new();
    // SAFETY: empty options, input is a user-selected image.
    let handler = unsafe {
        VNImageRequestHandler::initWithURL_options(
            VNImageRequestHandler::alloc(),
            &url,
            &NSDictionary::new(),
        )
    };
    handler
        .performRequests_error(&NSArray::<objc2_vision::VNRequest>::from_slice(&[&req]))
        .map_err(|e| e.to_string())?;
    let mut lines = Vec::new();
    if let Some(results) = req.results() {
        for obs in results.iter() {
            if let Some(first) = obs.topCandidates(1).firstObject() {
                lines.push(first.string().to_string())
            }
        }
    }
    // SAFETY: the handler and both requests stay on this worker until
    // Vision finishes. Classification and codes are optional on older systems.
    unsafe {
        let categories = objc2_vision::VNClassifyImageRequest::new();
        let codes = objc2_vision::VNDetectBarcodesRequest::new();
        if handler
            .performRequests_error(&NSArray::<objc2_vision::VNRequest>::from_slice(&[
                &categories,
                &codes,
            ]))
            .is_ok()
        {
            if let Some(obs) = codes.results() {
                for item in obs.iter().take(6) {
                    if let Some(value) = item.payloadStringValue() {
                        lines.push(trf("Kód · {}", &[&(value)]))
                    }
                }
            }
            if let Some(obs) = categories.results() {
                for item in obs.iter().take(4) {
                    if item.confidence() > 0.18 {
                        lines.push(trf("Odhad obrazu · {}", &[&(item.identifier())]))
                    }
                }
            }
        }
    }
    Ok(lines.join("\n"))
}
#[derive(Default)]
pub struct Tools {
    pub(crate) connectors: crate::connector_panel::Panel,
    pub open: bool,
    query: String,
    preview: String,
    pub browser: crate::browser::Browser,
    pub voice: Option<crate::voice::Voice>,
    pub note: String,
    pub draft: V,
    pub dictionary: String,
    pub editing_draft: bool,
    pub text: Option<mpsc::Receiver<String>>,
}
impl Tools {
    pub fn dictionary_ui(&mut self, ui: &mut Ui, db: &Store) {
        ui.collapsing(tr("Slovník diktování"), |ui| {
            ui.weak(tr("Jedna náhrada na řádek, například onzy = OnZy"));
            ui.add(
                TextEdit::multiline(&mut self.dictionary)
                    .desired_rows(4)
                    .char_limit(4096),
            );
            if ui.button(tr("Uložit slovník")).clicked() {
                self.note = match db.save("dictionary.json", &json!({"rules":self.dictionary})) {
                    Ok(()) => tr("Slovník uložen.").into(),
                    Err(e) => e.to_string(),
                };
            }
        });
    }
    pub fn dictate(&mut self) {
        if self.voice.as_ref().is_some_and(|v| v.online_consent) {
            return;
        }
        self.confirm_dictation()
    }
    pub fn confirm_dictation(&mut self) {
        self.note.clear();
        if let Some(v) = &mut self.voice {
            if let Err(e) = v.finish() {
                self.note = e.to_string();
                self.voice = None;
            }
        } else {
            match crate::voice::Voice::start() {
                Ok(v) => self.voice = Some(v),
                Err(e) => self.note = e.to_string(),
            }
        }
    }
    pub fn sent_dictation(&mut self, db: &Store) {
        if self.editing_draft {
            if let Err(e) = reliability::save_transcript(db, "", "", "") {
                self.note = e.to_string();
                return;
            }
            self.draft = json!({});
            self.editing_draft = false;
        }
    }
    pub fn show(
        &mut self,
        ctx: &Context,
        input: &mut String,
        db: &Store,
        thread: &str,
        folder: &str,
    ) {
        if let Some(v) = &mut self.voice {
            match v.poll(ctx) {
                Ok(Some(t)) => {
                    reliability::append_transcript(input, &t, &self.dictionary);
                    self.editing_draft = true;
                    if !v.continuing {
                        self.voice = None
                    }
                }
                Ok(None) => {}
                Err(e) => {
                    self.note = e.to_string();
                    self.voice = None;
                }
            }
        }
        if self.editing_draft && s(&self.draft["input"]) != input.as_str() {
            match reliability::save_transcript(db, input, thread, folder) {
                Ok(()) => {
                    self.draft = json!({"input":input,"thread":thread,"folder":folder});
                    if input.is_empty() {
                        self.editing_draft = false;
                    }
                }
                Err(e) => {
                    self.note = e.to_string();
                    self.editing_draft = false;
                }
            }
        }
        if let Some(rx) = &self.text
            && let Ok(text) = rx.try_recv()
        {
            self.preview = text;
            self.open = true;
            self.text = None;
        }
        self.connectors.poll(ctx, &mut self.preview, &mut self.open);
        let mut open = self.open;
        Window::new(tr("Web, hlas a konektory"))
            .fade_in(false)
            .collapsible(false)
            .default_pos(ctx.content_rect().center() - vec2(285., 225.))
            .open(&mut open)
            .min_width(420.)
            .default_width(580.)
            .default_height(420.)
            .vscroll(true)
            .show(ctx, |ui| {
                crate::gui::control_spacing(ui);
                if self.connectors.confirming() {
                    crate::gui::surface(ui, |ui| self.connectors.ui(ui, db));
                    return;
                }
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.connectors.show, false, tr("Počítač a web"));
                    ui.selectable_value(&mut self.connectors.show, true, tr("Konektory a pluginy"));
                });
                if !self.preview.is_empty() {
                    ui.label(tr("Náhled před vložením"));
                    ui.add(
                        TextEdit::multiline(&mut self.preview)
                            .desired_rows(5)
                            .desired_width(f32::INFINITY),
                    );
                    ui.horizontal(|ui| {
                        if ui.button(tr("Vložit do zadání")).clicked() {
                            if !input.is_empty() {
                                input.push('\n');
                            }
                            input.push_str(&std::mem::take(&mut self.preview));
                        }
                        if ui.button(tr("Zahodit")).clicked() {
                            self.preview.clear()
                        }
                    });
                }
                if self.connectors.show {
                    crate::gui::surface(ui, |ui| self.connectors.ui(ui, db));
                    return;
                }
                crate::gui::surface(ui, |ui| {
                    ui.heading(tr("Načíst z počítače"));
                    ui.weak(tr("Vybrané údaje se nejprve zobrazí v náhledu."));
                    ui.horizontal_wrapped(|ui| {
                        #[cfg(unix)]
                        let sources = [
                            "Aplikace",
                            "Obrazovka",
                            "Kalendář",
                            "Připomínky",
                            "Poznámky",
                            "Pošta",
                        ];
                        #[cfg(windows)]
                        let sources = ["Aplikace", "Obrázek ze schránky"];
                        for kind in sources {
                            if ui
                                .add_enabled(self.text.is_none(), Button::new(tr(kind)))
                                .clicked()
                            {
                                let (tx, rx) = mpsc::channel();
                                self.text = Some(rx);
                                let ctx = ctx.clone();
                                std::thread::spawn(move || {
                                    let _ = tx.send(device(kind).unwrap_or_else(|e| e.to_string()));
                                    ctx.request_repaint();
                                });
                            }
                        }
                    });
                });
                crate::gui::surface(ui, |ui| {
                    ui.heading(tr("Hlas"));
                    ui.weak(if cfg!(windows) {
                        tr("Používá rozpoznávání řeči Windows. Zvuk může zpracovat Microsoft.")
                    } else {
                        tr("Pokud není dostupný místní přepis, zvuk zpracuje služba Apple.")
                    });
                    self.dictionary_ui(ui, db);
                    if ui.button(tr("Diktování")).clicked() {
                        self.dictate();
                    }
                });
                ui.heading("Stack Overflow");
                ui.horizontal(|ui| {
                    ui.add(
                        TextEdit::singleline(&mut self.query)
                            .desired_width((ui.available_width() - 145.).max(80.))
                            .hint_text(tr("Dotaz na Stack Overflow")),
                    );
                    if ui.button(tr("Vyhledat odkazy")).clicked() && !self.query.trim().is_empty() {
                        let (tx, rx) = mpsc::channel();
                        self.text = Some(rx);
                        let ctx = ctx.clone();
                        let query = self.query.clone();
                        std::thread::spawn(move || {
                            let value = onzy::web::search(
                                &query,
                                &std::sync::atomic::AtomicBool::new(false),
                            )
                            .unwrap_or_else(|e| e.to_string());
                            let _ = tx.send(value);
                            ctx.request_repaint();
                        });
                    }
                });
                if ui.button(tr("Rozpoznat text na počítači")).clicked()
                    && let Some(file) = rfd::FileDialog::new()
                        .add_filter(tr("Obrázky"), &["png", "jpg", "jpeg", "heic"])
                        .pick_file()
                {
                    let (tx, rx) = mpsc::channel();
                    self.text = Some(rx);
                    let ctx = ctx.clone();
                    std::thread::spawn(move || {
                        let value = recognize(&file).unwrap_or_else(|e| e.to_string());
                        let _ = tx.send(value);
                        ctx.request_repaint();
                    });
                }
            });
        if self.connectors.catalog {
            self.connectors.catalog = false;
            self.browser.open = true;
            self.browser.catalog = true;
            open = false;
        }
        if !open {
            self.connectors.closed();
        }
        self.open = open;
    }
}

#[cfg(unix)]
fn device(kind: &str) -> onzy::Result<String> {
    use std::process::Command;
    if kind == "Obrazovka" {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("capture.png");
        let done = Command::new("/usr/sbin/screencapture")
            .args(["-i", "-x"])
            .arg(&path)
            .status()?;
        if !done.success() || !path.exists() {
            return Err(tr("Snímek nebyl pořízen.").into());
        }
        return recognize(&path);
    }
    // Static Apple Events only. User and model input never becomes a script.
    let command = match kind {
        "Aplikace" => {
            r#"tell application "System Events" to get name of every application process whose background only is false"#
        }
        "Poznámky" => r#"tell application "Notes" to get name of every note"#,
        "Připomínky" => {
            r#"tell application "Reminders" to get name of every reminder whose completed is false"#
        }
        "Kalendář" => {
            r#"tell application "Calendar" to get summary of (every event of every calendar whose start date ≥ (current date) and start date < ((current date) + 7 * days))"#
        }
        "Pošta" => {
            r#"tell application "Mail"
set n to count messages of inbox
if n is 0 then return ""
if n > 20 then set n to 20
return subject of messages 1 thru n of inbox
end tell"#
        }
        _ => return Err(tr("Neznámý konektor").into()),
    };
    let out = Command::new("/usr/bin/osascript")
        .args(["-e", command])
        .output()?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).into_owned().into());
    }
    Ok(String::from_utf8_lossy(&out.stdout)
        .chars()
        .take(32000)
        .collect())
}

#[cfg(unix)]
pub fn symbol(name: &str, pixels: u32) -> Option<ColorImage> {
    use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep, NSImage};
    let image = NSImage::imageWithSystemSymbolName_accessibilityDescription(
        &NSString::from_str(name),
        None,
    )?;
    // Render the SF Symbol at high resolution before filtering to the display's pixel grid.
    let config =
        objc2_app_kit::NSImageSymbolConfiguration::configurationWithPointSize_weight(64., 0.12);
    let image = image.imageWithSymbolConfiguration(&config).unwrap_or(image);
    let rep = NSBitmapImageRep::imageRepWithData(&*image.TIFFRepresentation()?)?;
    // SAFETY: AppKit accepts an empty properties dictionary for PNG.
    let png = unsafe {
        rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new())?
    };
    let im = image::load_from_memory(&png.to_vec())
        .ok()?
        .resize(pixels, pixels, image::imageops::FilterType::Lanczos3)
        .into_rgba8();
    Some(ColorImage::new(
        [im.width() as usize, im.height() as usize],
        im.pixels()
            .map(|p| Color32::from_white_alpha(p[3]))
            .collect(),
    ))
}

#[cfg(unix)]
pub fn pasted_photo() -> onzy::Result<Option<tempfile::NamedTempFile>> {
    use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep, NSImage, NSPasteboard};
    let Some(image) =
        NSImage::initWithPasteboard(NSImage::alloc(), &NSPasteboard::generalPasteboard())
    else {
        return Ok(None);
    };
    let Some(tiff) = image.TIFFRepresentation() else {
        return Ok(None);
    };
    let rep = NSBitmapImageRep::imageRepWithData(&tiff).ok_or(tr("Neplatná fotka"))?;
    // SAFETY: default PNG properties.
    let png = unsafe {
        rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new())
    }
    .ok_or(tr("Nelze načíst fotku"))?;
    let file = tempfile::Builder::new().suffix(".png").tempfile()?;
    std::fs::write(file.path(), png.to_vec())?;
    Ok(Some(file))
}
pub struct Wake {
    #[cfg(unix)]
    child: std::process::Child,
}
pub fn stay_awake() -> std::io::Result<Wake> {
    #[cfg(unix)]
    let child = std::process::Command::new("/usr/bin/caffeinate")
        .args(["-i", "-w", &std::process::id().to_string()])
        .spawn()?;
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Power::*;
        if unsafe { SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED) } == 0 {
            return Err(std::io::Error::last_os_error());
        }
    }
    Ok(Wake {
        #[cfg(unix)]
        child,
    })
}
impl Drop for Wake {
    fn drop(&mut self) {
        #[cfg(unix)]
        {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
        #[cfg(windows)]
        unsafe {
            use windows_sys::Win32::System::Power::*;
            SetThreadExecutionState(ES_CONTINUOUS);
        }
    }
}
pub fn open(item: impl AsRef<std::ffi::OsStr>) -> bool {
    #[cfg(unix)]
    {
        std::process::Command::new("/usr/bin/open")
            .arg(item)
            .spawn()
            .is_ok()
    }
    #[cfg(windows)]
    {
        crate::win::open(item.as_ref())
    }
}
