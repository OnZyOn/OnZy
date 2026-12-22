use super::{cancelled, compiler::Compiler};
use crate::*;
use image::{Rgba, RgbaImage};
use std::{
    ffi::CString,
    fs, io,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::AtomicBool,
};

struct Rect {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    r: f32,
    color: Rgba<u8>,
}
pub struct Design {
    pub name: String,
    shapes: Vec<Rect>,
}

impl Design {
    pub fn parse(meta: &V) -> Result<Self> {
        let name = s(&meta["name"]).trim();
        if !(1..=32).contains(&name.chars().count())
            || !name.starts_with(char::is_alphanumeric)
            || !name
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-'))
        {
            return Err("Invalid app name".into());
        }
        let rows = list(&meta["icon"]);
        if !(3..=32).contains(&rows.len()) {
            return Err("Use 3 to 32 rectangles in icon".into());
        }
        let mut shapes = Vec::new();
        for row in rows {
            let coord = |i: usize| {
                row[i]
                    .as_u64()
                    .filter(|v| *v <= 100)
                    .map(|v| v as f32)
                    .ok_or("Invalid icon coordinate")
            };
            let (x, y, w, h, r) = (coord(0)?, coord(1)?, coord(2)?, coord(3)?, coord(4)?);
            let hex = s(&row[5]).trim_start_matches('#');
            if x + w > 100.
                || y + h > 100.
                || w == 0.
                || h == 0.
                || hex.len() != 6
                || !hex.bytes().all(|b| b.is_ascii_hexdigit())
            {
                return Err("Invalid icon bounds or hex color".into());
            }
            let rgb = u32::from_str_radix(hex, 16)?;
            let color = Rgba([(rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8, 255]);
            shapes.push(Rect {
                x,
                y,
                w,
                h,
                r: r.min(w.min(h) / 2.),
                color,
            });
        }
        Ok(Self {
            name: name.into(),
            shapes,
        })
    }

    fn icon(&self, dir: &Path) -> Result<()> {
        fs::create_dir(dir)?;
        let mut img = RgbaImage::new(1024, 1024);
        for rect in &self.shapes {
            for j in (rect.y * 10.24) as u32..((rect.y + rect.h) * 10.24).round() as u32 {
                for i in (rect.x * 10.24) as u32..((rect.x + rect.w) * 10.24).round() as u32 {
                    let dist = |v: u32, start: f32, len: f32| {
                        ((v as f32 + 0.5) / 10.24 - start - len * 0.5).abs() - len * 0.5 + rect.r
                    };
                    let a = dist(i, rect.x, rect.w).max(0.);
                    let b = dist(j, rect.y, rect.h).max(0.);
                    if a * a + b * b <= rect.r * rect.r {
                        img.put_pixel(i, j, rect.color)
                    }
                }
            }
        }
        for size in [16, 32, 128, 256, 512] {
            for scale in [1, 2] {
                let suffix = if scale == 1 { "" } else { "@2x" };
                let n = size * scale;
                image::imageops::resize(&img, n, n, image::imageops::FilterType::Lanczos3)
                    .save(dir.join(format!("icon_{size}x{size}{suffix}.png")))?;
            }
        }
        Ok(())
    }

    pub fn package(&self, c: &Compiler, dest: &Path, stop: &AtomicBool) -> Result<PathBuf> {
        cancelled(stop)?;
        let stage = tempfile::Builder::new().prefix(".onzy-").tempdir_in(dest)?;
        let dir = stage.path();
        let tools = tempfile::tempdir()?;
        let command = |cmd: &mut Command| provider::run(cmd, tools.path(), "", stop);
        let name = &self.name;
        // File providers can tag a bundle as soon as it appears in Documents.
        // Sign clean files outside the destination, then extract the sealed archive.
        let app = tools.path().join(format!("{name}.app"));
        let contents = app.join("Contents");
        let resources = contents.join("Resources");
        fs::create_dir_all(contents.join("MacOS"))?;
        fs::create_dir(&resources)?;
        fs::create_dir(dir.join("src"))?;
        for file in ["Cargo.toml", "Cargo.lock", "src/main.rs"] {
            fs::copy(c.project.join(file), dir.join(file))?;
        }
        // Apple ld may leave OSO symbols with absolute toolchain paths even
        // with Cargo's release stripping. Remove them before signing.
        command(
            Command::new("/usr/bin/strip")
                .args(["-S", "-x", "-o"])
                .arg(contents.join("MacOS/DesktopApp"))
                .arg(c.binary()),
        )?;
        fs::write(
            resources.join("LICENCE.txt"),
            include_bytes!("../../templates/macos/LICENCE.txt"),
        )?;
        let notice = c.toolchain.join("share/doc/rust/COPYRIGHT-library.html");
        if notice.is_file() {
            command(
                Command::new("/bin/cp")
                    .arg("-X")
                    .arg(notice)
                    .arg(resources.join("COPYRIGHT-library.html")),
            )?;
        }
        let icons = tools.path().join("App.iconset");
        self.icon(&icons)?;
        command(
            Command::new("/usr/bin/iconutil")
                .arg("-c")
                .arg("icns")
                .arg(icons)
                .arg("-o")
                .arg(resources.join("App.icns")),
        )?;
        let plist = contents.join("Info.plist");
        let uid = id();
        fs::write(
            &plist,
            format!(
                r#"<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleName</key><string>{name}</string>
<key>CFBundleDisplayName</key><string>{name}</string>
<key>CFBundleExecutable</key><string>DesktopApp</string>
<key>CFBundleIdentifier</key><string>local.onzy.app.{uid}</string>
<key>CFBundleIconFile</key><string>App.icns</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>1.0.0</string>
<key>CFBundleVersion</key><string>1</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>"#
            ),
        )?;
        command(Command::new("/usr/bin/plutil").arg("-lint").arg(plist))?;
        command(
            Command::new("/usr/bin/codesign")
                .args(["--force", "--sign", "-"])
                .arg(&app),
        )?;
        let verify = |path: &Path| {
            command(
                Command::new("/usr/bin/codesign")
                    .args(["--verify", "--deep", "--strict"])
                    .arg(path),
            )
        };
        verify(&app)?;
        let archive = tools.path().join(format!("{name}-Mac.zip"));
        command(
            Command::new("/usr/bin/ditto")
                .args(["-c", "-k", "--norsrc", "--keepParent"])
                .arg(&app)
                .arg(&archive),
        )?;
        let check = tools.path().join("unpacked");
        command(
            Command::new("/usr/bin/ditto")
                .args(["-x", "-k", "--norsrc"])
                .arg(&archive)
                .arg(&check),
        )?;
        let unpacked = check.join(format!("{name}.app"));
        verify(&unpacked)?;
        let dist = dir.join("dist");
        fs::create_dir(&dist)?;
        let copy = dist.join(format!("{name}.app"));
        command(
            Command::new("/usr/bin/ditto")
                .arg("--norsrc")
                .arg(&unpacked)
                .arg(&copy),
        )?;
        // iCloud attaches FinderInfo to the outer .app as soon as it syncs.
        // Check the installed signature and sealed contents here. Strict resource
        // checks above apply to both the original and the extracted ZIP.
        command(
            Command::new("/usr/bin/codesign")
                .args(["--verify", "--deep"])
                .arg(&copy),
        )?;
        fs::copy(archive, dist.join(format!("{name}-Mac.zip")))?;
        fs::write(dir.join(".gitignore"), "/target\n/dist\n.DS_Store\n")?;
        cancelled(stop)?;
        publish(dir, dest, name)
    }
}

// Commit the entire directory atomically, never replacing a previous build.
fn publish(dir: &Path, dest: &Path, name: &str) -> Result<PathBuf> {
    let src = CString::new(dir.as_os_str().as_bytes())?;
    for n in 1..=1000 {
        let path = if n == 1 {
            dest.join(name)
        } else {
            dest.join(format!("{name} {n}"))
        };
        let dst = CString::new(path.as_os_str().as_bytes())?;
        // SAFETY: both NUL-terminated paths live across this synchronous call.
        if unsafe { libc::renamex_np(src.as_ptr(), dst.as_ptr(), libc::RENAME_EXCL) } == 0 {
            return Ok(path);
        }
        let e = io::Error::last_os_error();
        if e.kind() != io::ErrorKind::AlreadyExists {
            return Err(e.into());
        }
    }
    Err("No available directory name".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validates_metadata_and_rejects_paths() {
        let mut v = json!({"name":"Moje okno","icon":[[1,2,70,80,10,"ff0044"],[3,5,10,5,3,"ffffff"],[4,10,7,9,0,"ffff00"]]});
        assert!(Design::parse(&v).is_ok());
        for name in [
            "../other", "a/b", "a&b", "--sign", "name.app", "", "One\ntwo",
        ] {
            v["name"] = json!(name);
            assert!(Design::parse(&v).is_err(), "{name}");
        }
        v["name"] = json!("A");
        v["icon"][0][2] = json!(1000);
        assert!(Design::parse(&v).is_err());
    }
    #[test]
    fn commit_never_overwrites_or_follows_links() -> Result<()> {
        let dest = tempfile::tempdir()?;
        let base = dest.path();
        fs::create_dir(base.join("A"))?;
        std::os::unix::fs::symlink(base.join("A"), base.join("A 2"))?;
        let stage = tempfile::tempdir_in(base)?;
        fs::write(stage.path().join("source"), "new")?;
        let path = publish(stage.path(), base, "A")?;
        assert_eq!(path, base.join("A 3"));
        assert!(base.join("A").read_dir()?.next().is_none());
        assert_eq!(fs::read_to_string(path.join("source"))?, "new");
        Ok(())
    }
}
