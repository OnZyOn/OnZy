//! User-initiated Czech dictation. Keep an individual private recording only
//! until Speech finishes. Never send a transcript as a chat message.
use eframe::egui::Context;
use objc2::{
    class, msg_send,
    rc::Retained,
    runtime::{AnyObject, Bool},
};
use objc2_foundation::{NSError, NSString, NSURL};
use std::{
    sync::mpsc,
    time::{Duration, Instant},
};
#[link(name = "AVFAudio", kind = "framework")]
unsafe extern "C" {}
#[link(name = "Speech", kind = "framework")]
unsafe extern "C" {}
enum Event {
    Access(bool),
    Speech(bool),
    Text(String),
}
pub struct Voice {
    tx: mpsc::Sender<Event>,
    rx: mpsc::Receiver<Event>,
    recorder: Option<Retained<AnyObject>>,
    task: Option<Retained<AnyObject>>,
    _tmp: tempfile::TempDir,
    url: Retained<NSURL>,
    last: Instant,
    start: Instant,
    heard: bool,
    pub online_consent: bool,
    pub level: f32,
    pub caption: String,
}
impl Voice {
    pub fn start() -> onzy::Result<Self> {
        let dir = tempfile::tempdir()?;
        let url = NSURL::fileURLWithPath(&NSString::from_str(
            dir.path()
                .join("voice.caf")
                .to_str()
                .ok_or("Neplatná cesta")?,
        ));
        let (tx, rx) = mpsc::channel();
        let send = tx.clone();
        let block = block2::RcBlock::new(move |allowed: Bool| {
            let _ = send.send(Event::Access(allowed.as_bool()));
        });
        // SAFETY: AVAudioApplication copies the block, which owns only a thread-safe sender.
        unsafe {
            let _: () = msg_send![class!(AVAudioApplication),requestRecordPermissionWithCompletionHandler:&*block];
        }
        Ok(Self {
            tx,
            rx,
            recorder: None,
            task: None,
            _tmp: dir,
            url,
            last: Instant::now(),
            start: Instant::now(),
            heard: false,
            online_consent: false,
            level: 0.,
            caption: "Připravuji diktování…".into(),
        })
    }
    fn record(&mut self) -> onzy::Result<()> {
        // SAFETY: AVAudioRecorder and its format are initialized on the main thread.
        unsafe {
            let format: Option<Retained<AnyObject>> = msg_send![msg_send![class!(AVAudioFormat),alloc],initStandardFormatWithSampleRate:16000_f64,channels:1u32];
            let format = format.ok_or("Nepodporovaný formát zvuku")?;
            let recorder: Option<Retained<AnyObject>> = msg_send![msg_send![class!(AVAudioRecorder),alloc],initWithURL:&*self.url,format:&*format,error:std::ptr::null_mut::<*mut NSError>()];
            let rec = recorder.ok_or("Mikrofon není dostupný")?;
            let _: () = msg_send![&*rec,setMeteringEnabled:true];
            let ok: bool = msg_send![&*rec,recordForDuration:55_f64];
            if !ok {
                return Err("Nahrávání se nespustilo".into());
            }
            self.recorder = Some(rec);
        }
        self.caption = "Poslouchám…".into();
        self.start = Instant::now();
        Ok(())
    }
    pub fn finish(&mut self) -> onzy::Result<()> {
        let consent = self.online_consent;
        if !consent && self.recorder.is_none() {
            return Err("Diktování zrušeno".into());
        }
        self.online_consent = false;
        self.level = 0.;
        // SAFETY: use Apple's documented Objective-C interfaces. Results live for
        // the duration of the callback and are copied before crossing threads.
        unsafe {
            if let Some(rec) = self.recorder.take() {
                let _: () = msg_send![&*rec, stop];
            }
            let locale: Retained<AnyObject> = msg_send![class!(NSLocale),localeWithLocaleIdentifier:&*NSString::from_str("cs-CZ")];
            let recognizer: Option<Retained<AnyObject>> =
                msg_send![msg_send![class!(SFSpeechRecognizer),alloc],initWithLocale:&*locale];
            let recognizer = recognizer.ok_or("Český přepis není k dispozici")?;
            let local: bool = msg_send![&*recognizer, supportsOnDeviceRecognition];
            if !local && !consent {
                self.caption = "Místní čeština není dostupná.".into();
                self.online_consent = true;
                self.start = Instant::now();
                return Ok(());
            }
            self.caption = if local {
                "Přepisuji v Macu…"
            } else {
                "Přepisuji přes službu Apple… "
            }
            .into();
            let req: Retained<AnyObject> = msg_send![msg_send![class!(SFSpeechURLRecognitionRequest),alloc],initWithURL:&*self.url];
            let _: () = msg_send![&*req,setRequiresOnDeviceRecognition:local];
            let _: () = msg_send![&*req,setShouldReportPartialResults:false];
            let tx = self.tx.clone();
            let block = block2::RcBlock::new(move |result: *mut AnyObject, error: *mut NSError| {
                if let Some(result) = result.as_ref() {
                    let done: bool = msg_send![result, isFinal];
                    if done {
                        let best: Retained<AnyObject> = msg_send![result, bestTranscription];
                        let text: Retained<NSString> = msg_send![&*best, formattedString];
                        let _ = tx.send(Event::Text(text.to_string()));
                        return;
                    }
                }
                if !error.is_null() {
                    let _ = tx.send(Event::Text(String::new()));
                }
            });
            let task: Retained<AnyObject> =
                msg_send![&*recognizer,recognitionTaskWithRequest:&*req,resultHandler:&*block];
            self.task = Some(task);
            self.start = Instant::now();
        }
        Ok(())
    }
    pub fn poll(&mut self, ctx: &Context) -> onzy::Result<Option<String>> {
        ctx.request_repaint_after(Duration::from_millis(55));
        if self.start.elapsed().as_secs() > 65 {
            return Err("Diktování vypršelo".into());
        }
        while let Ok(event) = self.rx.try_recv() {
            match event {
                Event::Access(false) | Event::Speech(false) => {
                    return Err("Povolte mikrofon a rozpoznávání řeči v Nastavení systému.".into());
                }
                Event::Access(true) => {
                    let tx = self.tx.clone();
                    let block = block2::RcBlock::new(move |status: isize| {
                        let _ = tx.send(Event::Speech(status == 3));
                    });
                    // SAFETY: the authorization callback only sends the enum result.
                    unsafe {
                        let _: () =
                            msg_send![class!(SFSpeechRecognizer),requestAuthorization:&*block];
                    }
                }
                Event::Speech(true) => self.record()?,
                Event::Text(text) => {
                    self.task = None;
                    if text.is_empty() {
                        return Err("Řeč se nepodařilo rozpoznat".into());
                    }
                    return Ok(Some(text));
                }
            }
        }
        if let Some(rec) = &self.recorder {
            // SAFETY: the recording format has exactly one channel.
            let db: f32 = unsafe {
                let _: () = msg_send![&**rec, updateMeters];
                msg_send![&**rec,averagePowerForChannel:0usize]
            };
            self.level = ((db + 55.) / 45.).clamp(0., 1.);
            if db > -39. {
                self.heard = true;
                self.last = Instant::now();
            }
            if self.start.elapsed().as_secs() >= 54
                || self.heard && self.last.elapsed() > Duration::from_millis(1600)
            {
                self.finish()?
            }
        }
        Ok(None)
    }
}
impl Drop for Voice {
    fn drop(&mut self) {
        // SAFETY: objects are retained until stop/cancel returns.
        unsafe {
            if let Some(rec) = self.recorder.take() {
                let _: () = msg_send![&*rec, stop];
            }
            if let Some(task) = self.task.take() {
                let _: () = msg_send![&*task, cancel];
            }
        }
    }
}

#[test]
fn speech_frameworks_link_without_requesting_permissions() {
    for name in [
        "AVAudioRecorder",
        "AVAudioFormat",
        "AVAudioApplication",
        "SFSpeechRecognizer",
        "SFSpeechURLRecognitionRequest",
        "LAContext",
    ] {
        let name = std::ffi::CString::new(name).unwrap();
        assert!(objc2::runtime::AnyClass::get(&name).is_some(), "{name:?}");
    }
}
