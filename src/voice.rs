//! User-initiated Czech dictation. Keep an individual private recording only
//! until Speech finishes. Never send a transcript as a chat message.
use eframe::egui::Context;
use objc2::{
    class, msg_send,
    rc::Retained,
    runtime::{AnyObject, Bool},
};
use objc2_foundation::{NSError, NSString, NSURL};
use onzy::lang::tr;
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
    consent: bool,
    pub continuing: bool,
    pending_stop: bool,
    processing: Option<Retained<NSURL>>,
    transcribing: Option<Instant>,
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
                .ok_or(tr("Neplatná cesta"))?,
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
            consent: false,
            continuing: true,
            pending_stop: false,
            processing: None,
            transcribing: None,
            online_consent: false,
            level: 0.,
            caption: tr("Připravuji diktování…").into(),
        })
    }
    fn record(&mut self) -> onzy::Result<()> {
        // SAFETY: AVAudioRecorder and its format are initialized on the main thread.
        unsafe {
            let format: Option<Retained<AnyObject>> = msg_send![msg_send![class!(AVAudioFormat),alloc],initStandardFormatWithSampleRate:16000_f64,channels:1u32];
            let format = format.ok_or(tr("Nepodporovaný formát zvuku"))?;
            let recorder: Option<Retained<AnyObject>> = msg_send![msg_send![class!(AVAudioRecorder),alloc],initWithURL:&*self.url,format:&*format,error:std::ptr::null_mut::<*mut NSError>()];
            let rec = recorder.ok_or(tr("Mikrofon není dostupný"))?;
            let _: () = msg_send![&*rec,setMeteringEnabled:true];
            let ok: bool = msg_send![&*rec,recordForDuration:55_f64];
            if !ok {
                return Err(tr("Nahrávání se nespustilo").into());
            }
            self.recorder = Some(rec);
        }
        self.heard = false;
        self.caption = tr("Poslouchám…").into();
        self.start = Instant::now();
        Ok(())
    }
    pub fn finish(&mut self) -> onzy::Result<()> {
        if self.pending_stop || (self.task.is_some() && self.recorder.is_none()) {
            return Ok(());
        }
        if self.online_consent {
            self.consent = true;
        } else {
            self.continuing = false;
        }
        if self.task.is_some() {
            if let Some(rec) = &self.recorder {
                // SAFETY: stop is idempotent on this retained recorder.
                unsafe {
                    let _: () = msg_send![&**rec, stop];
                }
                self.pending_stop = self.heard;
                if !self.heard {
                    self.recorder = None;
                }
                self.caption = tr("Dokončuji přepis…").into();
            }
            return Ok(());
        }
        self.segment()
    }
    fn segment(&mut self) -> onzy::Result<()> {
        if !self.online_consent && self.recorder.is_none() {
            return Err(tr("Diktování zrušeno").into());
        }
        self.online_consent = false;
        self.level = 0.;
        // SAFETY: use Apple's documented Objective-C interfaces. Results live for
        // the duration of the callback and are copied before crossing threads.
        unsafe {
            if let Some(rec) = self.recorder.take() {
                let _: () = msg_send![&*rec, stop];
            }
            let locale: Retained<AnyObject> = msg_send![class!(NSLocale),localeWithLocaleIdentifier:&*NSString::from_str(onzy::lang::current().speech())];
            let recognizer: Option<Retained<AnyObject>> =
                msg_send![msg_send![class!(SFSpeechRecognizer),alloc],initWithLocale:&*locale];
            let recognizer = recognizer.ok_or(tr("Český přepis není k dispozici"))?;
            let local: bool = msg_send![&*recognizer, supportsOnDeviceRecognition];
            if !local && !self.consent {
                self.caption = tr("Místní čeština není dostupná.").into();
                self.online_consent = true;
                self.start = Instant::now();
                return Ok(());
            }
            self.caption = if local {
                tr("Přepisuji v Macu…")
            } else {
                tr("Přepisuji přes službu Apple… ")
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
            self.processing = Some(self.url.clone());
            self.start = Instant::now();
            self.transcribing = Some(self.start);
            if self.continuing {
                self.url = NSURL::fileURLWithPath(&NSString::from_str(
                    self._tmp
                        .path()
                        .join(format!("{}.caf", onzy::id()))
                        .to_str()
                        .ok_or(tr("Neplatná cesta"))?,
                ));
                self.record()?;
            }
        }
        Ok(())
    }
    pub fn poll(&mut self, ctx: &Context) -> onzy::Result<Option<String>> {
        ctx.request_repaint_after(Duration::from_millis(55));
        if self.start.elapsed().as_secs() > 65
            || self
                .transcribing
                .is_some_and(|start| start.elapsed().as_secs() > 48)
        {
            return Err(tr("Diktování vypršelo").into());
        }
        while let Ok(event) = self.rx.try_recv() {
            match event {
                Event::Access(false) | Event::Speech(false) => {
                    return Err(
                        tr("Povolte mikrofon a rozpoznávání řeči v Nastavení systému.").into(),
                    );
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
                    self.transcribing = None;
                    if let Some(url) = self.processing.take()
                        && let Some(path) = url.path()
                    {
                        let _ = std::fs::remove_file(path.to_string());
                    }
                    if self.pending_stop {
                        self.pending_stop = false;
                        self.segment()?;
                        self.continuing = true;
                    } else if self.recorder.is_none() {
                        self.continuing = false;
                    }
                    if text.is_empty() {
                        return Err(tr("Řeč se nepodařilo rozpoznat").into());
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
            if self.task.is_none()
                && (self.start.elapsed().as_secs() >= 32
                    || (self.heard && self.last.elapsed() > Duration::from_millis(1600)))
            {
                if !self.heard {
                    return Err(tr("Diktování ukončeno po delším tichu.").into());
                }
                self.segment()?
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
