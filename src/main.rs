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
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let cli = std::env::args()
        .next()
        .is_some_and(|p| p.ends_with("onzy-cli") || p.ends_with("onzy-cli.exe"));
    if args.first().is_some_and(|x| x == "--help") {
        println!(
            "onzy --learn-procedures (Claude + ChatGPT, uses tokens)\nonzy --script-only [--input FILE] -- TASK\nonzy [--compact] [--phone-check lan|zerotier] [--status] [--catalog] [--local KATEGORIE] [--input SOUBOR] [--download ID] [--all-models] [--allow HOST] [--folder CESTA] [--thread UUID] [--build-app | --retry-app UUID] [--skill agent|grilling|domainModeling|graphify|playwright|graphify+playwright] [--apply] [--multi | --parallel] [--effort Free|Medium|High|Custom] [--photo SOUBOR] [zadání]"
        );
        #[cfg(target_os = "macos")]
        println!(
            "onzy-cli --self-repair|--repair-project --folder PATH [--apply]\nonzy-cli --verify-project --folder PATH"
        );
        return Ok(());
    }
    // Validate before dispatching any options that could launch a provider.
    let end = args.iter().position(|a| a == "--").unwrap_or(args.len());
    let options = &args[..end];
    let script_only = options.iter().any(|a| a == "--script-only");
    if script_only {
        let valid = match options {
            [flag] => flag == "--script-only",
            [flag, input, path] => {
                flag == "--script-only" && input == "--input" && !path.starts_with("--")
            }
            _ => false,
        };
        if !valid || args.len() < end + 2 {
            return Err("onzy --script-only [--input FILE] -- TASK".into());
        }
    }
    let mut args = args.into_iter().skip(usize::from(script_only)).peekable();
    if args.peek().is_some_and(|x| x == "--phone-check") {
        args.next();
        return match args.next().as_deref() {
            Some("lan") => phone::diagnose(false),
            Some("zerotier") => phone::diagnose(true),
            _ => Err("Use --phone-check lan|zerotier".into()),
        };
    }
    #[cfg(target_os = "macos")]
    if args.peek().is_some_and(|s| s == "--verify-project") {
        args.next();
        if args.next().as_deref() != Some("--folder") || args.len() != 1 {
            return Err("--verify-project --folder PATH".into());
        }
        let dir = std::fs::canonicalize(args.next().unwrap())?;
        let report =
            project_checks::check_project(&dir, &AtomicBool::new(false), &|s| eprintln!("{s}"))?;
        println!("{report}");
        return Ok(());
    }
    let db = Store::open()?;
    if args.peek().is_some_and(|s| s == "--learn-procedures") {
        if args.len() != 1 {
            return Err("onzy --learn-procedures".into());
        }
        let pack = scripts::teachers::learn(&db, &AtomicBool::new(false))?;
        println!("{}", serde_json::to_string_pretty(&pack)?);
        return Ok(());
    }
    #[cfg(target_os = "macos")]
    if args
        .peek()
        .is_some_and(|s| matches!(s.as_str(), "--self-repair" | "--repair-project"))
    {
        return gui::repair::cli(&db, args.collect());
    }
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
    if let Some(lang) = lang::Language::from_code(s(&job.settings["language"])) {
        lang::select(lang);
    }
    job.settings["applyAgentChanges"] = json!(false);
    job.settings["_scriptOnly"] = json!(script_only);
    let mut task = vec![];
    let mut mode = None;
    let mut all_models = false;
    let mut apply = false;
    let mut file = None;
    let stop = AtomicBool::new(false);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--thread" => {
                job.thread = uuid::Uuid::parse_str(&args.next().ok_or("Missing thread ID")?)?
                    .to_string()
                    .to_uppercase()
            }
            "--apply" => apply = true,
            "--build-app" => job.build_app = true,
            "--retry-app" => {
                job.build_app = true;
                job.retry_app = Some(uuid::Uuid::parse_str(
                    &args.next().ok_or("Missing run ID")?,
                )?);
            }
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
    if apply {
        if job.skill != "agent"
            || job.folder.is_none()
            || task.is_empty()
            || job.build_app
            || mode.is_some()
            || all_models
            || job.settings["propose"] == true
        {
            return Err("onzy-cli --skill agent --folder PATH --apply -- TASK".into());
        }
        job.settings["applyAgentChanges"] = json!(true);
    }
    if job.build_app {
        if !cfg!(target_os = "macos")
            || task.is_empty()
            || job.folder.is_none()
            || !job.skill.is_empty()
            || all_models
            || mode.is_some()
            || file.is_some()
        {
            return Err("macOS: onzy-cli --build-app --folder CESTA -- ZADÁNÍ".into());
        }
        job.skill = "agent".into();
        job.settings["applyAgentChanges"] = json!(true);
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
    if let Some(path) = file {
        if !onzy::scripts::file_supported(&path) || !onzy::scripts::accepts_file(&job.task, true) {
            return Err(onzy::lang::tr(onzy::scripts::TEXT_ONLY).into());
        }
        // --input is for local scripts only. A conflicting tool or project
        // rule must not send an attachment to a provider instead.
        job.settings["_scriptOnly"] = json!(true);
        job.settings["_documents"] = json!([path]);
    }
    if !job.thread.is_empty() {
        if job.build_app || engine::uses_web(&job.skill) || job.settings["parallel"] == true {
            return Err("Incompatible mode for --thread".into());
        }
        let runs = db.runs()?;
        let archived = list(&job.settings["archived"]);
        if archived.iter().any(|id| id == &job.thread)
            || !runs
                .iter()
                .any(|r| thread(r) == job.thread && !web(r) && r["state"] == "done")
        {
            return Err("Unknown or archived conversation".into());
        }
        let folders = db.load("slozky.json", json!([]))?;
        let group = group(&folders, &job.thread);
        // A thread ID grants context only. Never inherit a filesystem path or permissions.
        if job.more.is_empty() {
            job.thread_files = ThreadFiles::from_runs(
                &runs,
                archived,
                &job.thread,
                job.folder.as_deref(),
                &job.task,
            );
        }
        job.context = context_for(
            &runs,
            archived,
            &V::Null,
            (&job.thread, &job.task),
            "",
            false,
            job.folder.as_deref(),
        );
        reliability::bind_bible(&mut job.settings, &folders, group, false);
    } else if job.folder.is_none() {
        reliability::bind_bible(&mut job.settings, &V::Null, "", false);
    }
    let run = job.execute(&db, &AtomicBool::new(false), |p| eprintln!("{p}"))?;
    if let Some(error) = run["error"].as_str() {
        return Err(error.to_owned().into());
    }
    if !web(&run) {
        eprintln!("OnZy · --thread {}", thread(&run));
    }
    println!("{}", s(&run["result"]));
    Ok(())
}
