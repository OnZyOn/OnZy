use eframe::egui::*;
use onzy::Result;
use onzy::lang::tr;
use std::{
    ffi::OsStr,
    os::windows::ffi::OsStrExt,
    path::{Path, PathBuf},
};
use windows::Win32::System::WinRT::*;
use windows_sys::Win32::UI::Shell::*;

pub struct Apartment;
impl Apartment {
    pub fn start() -> Result<Self> {
        // Every background operation initializes its own WinRT apartment.
        unsafe { RoInitialize(RO_INIT_MULTITHREADED)? };
        Ok(Self)
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { RoUninitialize() }
    }
}

pub fn recognize(path: &Path) -> Result<String> {
    use windows::{
        Graphics::Imaging::BitmapDecoder,
        Media::Ocr::OcrEngine,
        Storage::{FileAccessMode, StorageFile},
    };
    let _apt = Apartment::start()?;
    let file = StorageFile::GetFileFromPathAsync(&windows::core::HSTRING::from(path.as_os_str()))?
        .get()?;
    let stream = file.OpenAsync(FileAccessMode::Read)?.get()?;
    let bitmap = BitmapDecoder::CreateAsync(&stream)?
        .get()?
        .GetSoftwareBitmapAsync()?
        .get()?;
    let engine = OcrEngine::TryCreateFromUserProfileLanguages()
        .map_err(|_| tr("Nainstalujte podporu rozpoznávání textu pro jazyk Windows."))?;
    Ok(engine.RecognizeAsync(&bitmap)?.get()?.Text()?.to_string())
}
pub fn pasted_photo() -> Result<Option<tempfile::NamedTempFile>> {
    let mut cb = arboard::Clipboard::new()?;
    let img = match cb.get_image() {
        Ok(i) => i,
        Err(arboard::Error::ContentNotAvailable) => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    let f = tempfile::Builder::new().suffix(".png").tempfile()?;
    image::save_buffer(
        f.path(),
        &img.bytes,
        img.width as u32,
        img.height as u32,
        image::ColorType::Rgba8,
    )?;
    Ok(Some(f))
}
pub fn device(kind: &str) -> Result<String> {
    if kind == "Obrázek ze schránky" {
        let file = pasted_photo()?.ok_or(tr("Pořiďte snímek přes Win + Shift + S."))?;
        return recognize(file.path());
    }
    if kind != "Aplikace" {
        return Err(tr("Neznámý zdroj").into());
    }
    use std::os::windows::process::CommandExt;
    let result=std::process::Command::new(onzy::system::system_dir().join("WindowsPowerShell/v1.0/powershell.exe"))
        .args(["-NoProfile","-NonInteractive","-Command","[Console]::OutputEncoding=[Text.Encoding]::UTF8; Get-Process | Where-Object MainWindowHandle -ne 0 | Select-Object -ExpandProperty ProcessName -Unique"])
        .creation_flags(0x08000000).output()?;
    if !result.status.success() {
        return Err(tr("Nelze načíst seznam aplikací.").into());
    }
    Ok(String::from_utf8_lossy(&result.stdout).into_owned())
}
pub fn trash(path: &Path) -> Result<()> {
    let name: Vec<u16> = path.as_os_str().encode_wide().chain([0, 0]).collect();
    let mut op = SHFILEOPSTRUCTW {
        wFunc: FO_DELETE,
        pFrom: name.as_ptr(),
        fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION) as u16,
        ..Default::default()
    };
    if unsafe { SHFileOperationW(&mut op) } != 0 || op.fAnyOperationsAborted != 0 {
        return Err(tr("Přesunutí konverzace do koše selhalo").into());
    }
    Ok(())
}
pub fn open(target: &OsStr) -> bool {
    let value: Vec<u16> = target.encode_wide().chain([0]).collect();
    use std::ptr::{null, null_mut};
    unsafe { ShellExecuteW(null_mut(), null(), value.as_ptr(), null(), null(), 1) as isize > 32 }
}
pub fn sound() {
    use windows_sys::Win32::Media::Audio::*;
    static WAV: &[u8] = include_bytes!("../Resources/bic.wav");
    unsafe {
        PlaySoundW(
            WAV.as_ptr().cast(),
            std::ptr::null_mut(),
            SND_MEMORY | SND_ASYNC | SND_NODEFAULT,
        );
    }
}
pub fn font(name: &str) -> PathBuf {
    PathBuf::from(std::env::var_os("WINDIR").unwrap_or_else(|| r"C:\Windows".into()))
        .join("Fonts")
        .join(name)
}
pub fn symbol(ui: &Ui, name: &str, center: Pos2, size: f32, c: Color32) {
    let glyph = match name {
        "cup.and.saucer" => 0xe706,
        "globe" => 0xe774,
        "puzzlepiece.extension" => 0xe943,
        "iphone" => 0xe8ea,
        "sidebar.right" => 0xe8a0,
        "sidebar.left" => 0xe700,
        "folder" => 0xe8b7,
        "folder.badge.plus" => 0xe8f4,
        "chevron.right" => 0xe76c,
        "chevron.down" => 0xe70d,
        "photo" => 0xeb9f,
        "xmark" => 0xe711,
        "square.and.pencil" => 0xe70f,
        "mic" | "mic.fill" => 0xe720,
        "arrow.up" => 0xe74a,
        "wand.and.stars" => 0xe790,
        "gear" | "gearshape" => 0xe713,
        "hammer" | "hammer.fill" => 0xe90f,
        "plus" => 0xe710,
        "stop.fill" => 0xe71a,
        "trash" => 0xe74d,
        "person.crop.circle" => 0xe77b,
        "questionmark.bubble" => 0xe897,
        "character.book.closed" => 0xe736,
        _ => 0xe8a5,
    };
    let family = FontFamily::Name("Symbols".into());
    let (font, text) = if ui.fonts(|f| f.families().contains(&family)) {
        (
            FontId::new(size, family),
            char::from_u32(glyph).unwrap().to_string(),
        )
    } else {
        (
            FontId::proportional(size),
            name.chars().next().unwrap_or('+').to_string(),
        )
    };
    ui.painter()
        .text(center, Align2::CENTER_CENTER, text, font, c);
}
