use onzy::Result;
use onzy::lang::tr;
use std::sync::mpsc;
use windows::Media::SpeechRecognition::*;
pub struct Voice {
    pub caption: String,
    pub continuing: bool,
    pub online_consent: bool,
    result: Option<mpsc::Receiver<Result<String>>>,
    command: Option<mpsc::Sender<bool>>,
}
impl Voice {
    pub fn start() -> Result<Self> {
        Ok(Self {
            caption: tr("Přepis může odeslat zvuk společnosti Microsoft.").into(),
            online_consent: true,
            continuing: true,
            result: None,
            command: None,
        })
    }
    pub fn finish(&mut self) -> Result<()> {
        if let Some(tx) = &self.command {
            self.continuing = false;
            let _ = tx.send(true);
            return Ok(());
        }
        self.online_consent = false;
        self.caption = tr("Poslouchám…").into();
        let (tx, rx) = mpsc::channel();
        let (control, commands) = mpsc::channel();
        self.command = Some(control);
        self.result = Some(rx);
        std::thread::spawn(move || {
            loop {
                let mut finished = false;
                let result = listen(&commands, &mut finished);
                let last = finished || result.as_ref().map_or(true, |t| t.is_empty());
                if tx.send(result).is_err() || last {
                    break;
                }
            }
        });
        Ok(())
    }
    pub fn poll(&mut self, ctx: &eframe::egui::Context) -> Result<Option<String>> {
        let Some(rx) = &self.result else {
            return Ok(None);
        };
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
        match rx.try_recv() {
            Ok(v) => v.map(Some),
            Err(mpsc::TryRecvError::Empty) => Ok(None),
            Err(_) => Err(tr("Diktování skončilo.").into()),
        }
    }
}
impl Drop for Voice {
    fn drop(&mut self) {
        if let Some(tx) = &self.command {
            let _ = tx.send(false);
        }
    }
}
fn listen(commands: &mpsc::Receiver<bool>, finished: &mut bool) -> Result<String> {
    let _apt = crate::win::Apartment::start()?;
    let speech = SpeechRecognizer::new()?;
    if speech.CompileConstraintsAsync()?.get()?.Status()? != SpeechRecognitionResultStatus::Success
    {
        return Err(tr("Zkontrolujte jazyk řeči ve Windows.").into());
    }
    if commands.try_recv().is_ok() {
        return Ok(String::new());
    }
    let op = speech.RecognizeAsync()?;
    while op.Status()?.0 == 0 {
        match commands.recv_timeout(std::time::Duration::from_millis(100)) {
            Ok(true) => {
                *finished = true;
                speech.StopRecognitionAsync()?.get()?;
                break;
            }
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            _ => {
                op.Cancel()?;
                return Ok(String::new());
            }
        }
    }
    let result = op.get()?;
    if result.Status()? != SpeechRecognitionResultStatus::Success {
        return Err(
            tr("Řeč se nepodařilo rozpoznat. Zkontrolujte mikrofon a nastavení řeči.").into(),
        );
    }
    Ok(result.Text()?.to_string())
}
