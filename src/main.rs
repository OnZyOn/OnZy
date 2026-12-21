#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
mod bookmarks;
#[cfg_attr(windows, path = "win_browser.rs")]
mod browser;
mod connector_panel;
#[cfg(unix)]
mod vault;
#[cfg_attr(windows, path = "win_voice.rs")]
mod voice;
#[cfg(windows)]
mod win;
use onzy::{engine::Job, provider::*, store::*, *};
use std::sync::atomic::AtomicBool;
mod gui;
mod panels;
mod phone;
mod platform;

fn main() {
    #[cfg(windows)]
    unsafe {
        windows_sys::Win32::System::Console::AttachConsole(
            windows_sys::Win32::System::Console::ATTACH_PARENT_PROCESS,
        );
    }
    if let Err(e) = start() {
        eprintln!("OnZy · {e}");
        std::process::exit(1)
    }
}
fn start() -> Result<()> {
    let mut args = std::env::args()
        .skip(1)
        .collect::<Vec<_>>()
        .into_iter()
        .peekable();
    let cli = std::env::args()
        .next()
        .is_some_and(|p| p.ends_with("onzy-cli") || p.ends_with("onzy-cli.exe"));
    if args.peek().is_some_and(|x| x == "--help") {
        println!(
            "onzy [--compact] [--phone-check lan|zerotier] [--status] [--catalog] [--local KATEGORIE] [--input SOUBOR] [--download ID] [--all-models] [--allow HOST] [--folder CESTA] [--skill agent|grilling|domainModeling|graphify|playwright|graphify+playwright] [--multi | --parallel] [--effort Free|Medium|High|Custom] [--photo SOUBOR] [zadání]"
        );
        return Ok(());
    }
    if args.peek().is_some_and(|x| x == "--phone-check") {
        args.next();
        return match args.next().as_deref() {
            Some("lan") => phone::diagnose(false),
            Some("zerotier") => phone::diagnose(true),
            _ => Err("Use --phone-check lan|zerotier".into()),
        };
    }
    let db = Store::open()?;
    if !cli
        && args
            .peek()
            .is_none_or(|a| a.starts_with("-psn_") || a == "--compact")
    {
        return gui::launch(db);
    }
    let mut job = Job {
        settings: db.load("settings.json", json!({}))?,
        ..Default::default()
    };
    job.settings["applyAgentChanges"] = json!(false);
    let mut task = vec![];
    let mut mode = None;
    let mut all_models = false;
    let mut file = None;
    let stop = AtomicBool::new(false);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--folder" => {
                let dir = std::fs::canonicalize(args.next().ok_or("Chybí cesta")?)?;
                if !dir.is_dir() {
                    return Err("Není složka".into());
                }
                if job.folder.is_none() {
                    job.folder = Some(dir)
                } else if job.folder.as_ref() != Some(&dir) && !job.more.contains(&dir) {
                    job.more.push(dir)
                }
            }
            "--skill" => {
                let skill = args.next().ok_or("Chybí dovednost")?;
                if matches!(skill.as_str(), "graphify" | "playwright") {
                    engine::set_tool(&mut job.skill, &skill, true)
                } else {
                    job.skill = skill
                }
            }
            "--photo" => job.photos.push(args.next().ok_or("Chybí fotka")?.into()),
            "--parallel" => job.settings["parallel"] = json!(true),
            "--multi" => job.settings["multi"] = json!(true),
            "--effort" => {
                let level = args.next().ok_or("Chybí úroveň")?;
                if !matches!(level.as_str(), "Free" | "Medium" | "High" | "Custom") {
                    return Err("Neplatná úroveň".into());
                }
                job.settings["effort"] = json!(level)
            }
            "--allow" => {
                job.settings["allowedSite"] = json!(args.next().ok_or("Chybí povolený web")?)
            }
            "--status" => break,
            "--catalog" => {
                println!("{}", json!(local::inventory(&db)));
                return Ok(());
            }
            "--download" => return local::download(&db, &args.next().ok_or("Chybí model")?, &stop),
            "--local" => mode = Some(args.next().ok_or("Chybí kategorie")?),
            "--input" => file = Some(std::fs::canonicalize(args.next().ok_or("Chybí vstup")?)?),
            "--all-models" => all_models = true,
            "--" => {
                task.extend(args);
                break;
            }
            _ if a.starts_with("--") => return Err(format!("Neznámá volba {a}").into()),
            _ if std::path::Path::new(&a).is_file()
                && ["jpg", "jpeg", "png", "heic"].contains(
                    &a.rsplit('.')
                        .next()
                        .unwrap_or("")
                        .to_ascii_lowercase()
                        .as_str(),
                ) =>
            {
                job.photos.push(a.into())
            }
            _ => task.push(a),
        }
    }
    if all_models {
        let run = engine::check_all(&db, &job.settings, &stop, |m| eprintln!("{m}"))?;
        println!("{}", s(&run["result"]));
        return if run["state"] == "done" {
            Ok(())
        } else {
            Err("Některé zkoušky selhaly.".into())
        };
    }
    if let Some(group) = mode {
        if list(&job.settings["off"]).contains(&json!("local")) {
            return Err("Local je vypnutý".into());
        }
        println!(
            "{}",
            local::generate(&db, &group, &task.join(" "), file.as_deref(), &stop)?
        );
        return Ok(());
    }
    if task.is_empty() && job.photos.is_empty() {
        for (key, label, tool) in SERVICES {
            if list(&job.settings["off"]).contains(&json!(key)) {
                println!("{label} · vypnuto");
                continue;
            }
            if find(tool).is_none() {
                println!("{label} · chybí");
                continue;
            }
            if matches!(key, "claude" | "chatgpt") {
                for n in 0..accounts::count(key) {
                    let status = accounts::status(key, n, &stop).unwrap_or_default();
                    println!(
                        "{label} · účet {} · {}",
                        n + 1,
                        if status.signed {
                            "přihlášeno"
                        } else {
                            "ověřte předplatné"
                        }
                    );
                    for (title, p, reset, family) in status.limits {
                        println!(
                            "  {title} {family} · {} · {}",
                            accounts::percent(p),
                            accounts::countdown(reset, chrono::Utc::now().timestamp())
                        )
                    }
                }
            } else if key == "local" {
                println!("Local · {}", local_models().join(", "))
            } else {
                println!("{label} · nainstalováno")
            }
        }
        return Ok(());
    }
    job.task = task.join(" ");
    if job.folder.is_none() {
        reliability::bind_bible(&mut job.settings, &V::Null, "", false);
    }
    let run = job.execute(&db, &AtomicBool::new(false), |p| eprintln!("{p}"))?;
    if let Some(error) = run["error"].as_str() {
        return Err(error.to_owned().into());
    }
    println!("{}", s(&run["result"]));
    Ok(())
}
