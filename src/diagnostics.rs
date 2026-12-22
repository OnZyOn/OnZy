//! Reproducible, isolated exercises behind the Test button. These run without
//! real credentials, a microphone, model inference, or writing to the user's store.
use crate::{engine::Job, provider::Reply, store::Store, *};
use std::sync::{
    Mutex,
    atomic::{AtomicBool, Ordering},
};

fn require(value: bool, message: &str) -> Result<()> {
    if value {
        Ok(())
    } else {
        Err(message.to_owned().into())
    }
}
fn sample() -> Job {
    Job {
        settings: json!({"effort":"High","priority":"claude","off":["local","gemini","groq","copilot"],"_available":{"claude":["opus"],"chatgpt":["gpt-6.3-astra","gpt-6.2-sol"]}}),
        task: "Analyzuj data a vysvětli závěry.".into(),
        context: "podklad ".repeat(1600),
        ..Default::default()
    }
}
fn start(job: &Job) -> V {
    let mut run = json!({"id":id(),"task":job.task,"state":"running","steps":[]});
    reliability::init(job, &mut run);
    run
}
fn reply(text: &str) -> Result<Reply> {
    Ok(Reply {
        text: text.into(),
        usage: json!({"input":12,"output":6,"cached":0}),
    })
}
fn plan(n: usize) -> String {
    json!({"steps":(1..=n).map(|i|json!({"worker":1,"kind":"analysis","instructions":format!("Úsek {i}"),"dependsOn":if i>1{vec![i-1]}else{vec![]}})).collect::<Vec<_>>()}).to_string()
}
fn recovery(db: &Store) -> Result<()> {
    let job = sample();
    let mut run = start(&job);
    let interrupted = job.work_using(
        db,
        &AtomicBool::new(false),
        &|_| {},
        &mut run,
        Some(&|_, q| {
            if q.contains("Rozděl úkol jako koordinátor") {
                reply(&plan(5))
            } else if q.contains("Proveď tento krok: Úsek 5") {
                Err("Výpadek sítě".into())
            } else {
                reply("hotový podklad")
            }
        }),
    );
    require(interrupted.is_err(), "Výpadek nezastavil běh")?;
    let mut saved = db
        .runs()?
        .into_iter()
        .find(|r| r["id"] == run["id"])
        .ok_or("Chybí uložený úkol")?;
    require(
        reliability::finished(&saved, "3").is_some()
            && reliability::finished(&saved, "4").is_none(),
        "Neúplný bod obnovy",
    )?;
    let next = reliability::restore(&saved, job.settings.clone())?;
    let calls = Mutex::new(Vec::new());
    let result = next.work_using(
        db,
        &AtomicBool::new(false),
        &|_| {},
        &mut saved,
        Some(&|_, q| {
            calls.lock().unwrap().push(q.to_owned());
            reply("obnoveno")
        }),
    )?;
    let calls = calls.into_inner().unwrap();
    require(
        result == "obnoveno"
            && calls.len() == 3
            && calls[0].contains("Proveď tento krok: Úsek 5")
            && calls[0].contains("hotový podklad"),
        "Zopakovaly se hotové kroky nebo chybí podklady",
    )?;
    // The disk copy is the actual snapshot written immediately before final review.
    let mut pending = db
        .runs()?
        .into_iter()
        .find(|r| r["id"] == run["id"])
        .ok_or("Chybí závěrečný bod obnovy")?;
    let review = reliability::restore(&pending, job.settings.clone())?;
    let count = std::sync::atomic::AtomicUsize::new(0);
    review.work_using(
        db,
        &AtomicBool::new(false),
        &|_| {},
        &mut pending,
        Some(&|_, q| {
            count.fetch_add(1, Ordering::Relaxed);
            require(
                q.contains("Zkontroluj celé původní") && q.contains("hotový podklad"),
                "Chybná obnova závěrečné kontroly",
            )?;
            reply("dokončeno")
        }),
    )?;
    require(
        count.load(Ordering::Relaxed) == 1,
        "Kontrola zopakovala podklady",
    )?;
    saved["skill"] = json!("agent");
    require(
        !reliability::can_resume(&saved),
        "Akce agenta se nesmí opakovat",
    )
}
fn quotas(db: &Store) -> Result<()> {
    let now = chrono::Utc::now().timestamp();
    let mut status = accounts::Status {
        signed: true,
        limits: vec![
            ("5 h".into(), 82., now + 3600, String::new()),
            ("Týden".into(), 31., now + 7200, String::new()),
        ],
        ..Default::default()
    };
    let cfg = |st: accounts::Status| {
        engine::runtime_settings(&json!({"effort":"High"}), &[("claude", 0, st)])
    };
    let leader = json!({"provider":"claude","model":"opus"});
    let local = json!({"provider":"local","model":"test"});
    let mut workers = vec![leader.clone(), local.clone()];
    reliability::learn(db, "test", &json!({"input":50,"output":25}));
    let note = reliability::budget(db, "test", &cfg(status.clone()), &leader, &mut workers);
    require(
        workers == [local.clone()] && note.contains("75"),
        "Chybí rezerva pro kontrolu",
    )?;
    for i in [0, 1] {
        let mut st = status.clone();
        st.limits[i].1 = 100.;
        let run = json!({"recovery":{"allowed":[leader]}});
        require(
            reliability::next_reset(&run, &cfg(st.clone()), now) == Some(st.limits[i].2),
            "Nesprávný odklad po vyčerpání",
        )?;
        require(
            engine::reviewer(&cfg(st), false, false, &[]).is_none(),
            "Nerespektován limit",
        )?;
    }
    status.limits.clear();
    require(
        reliability::budget(db, "test", &cfg(status), &leader, &mut workers)
            .contains(crate::lang::tr("kvóta neznámá")),
        "Neznámá kvóta",
    )?;
    let paid = json!({"provider":"chatgpt","model":"test"});
    let free = json!({"provider":"gemini","model":"test"});
    let mut group = vec![paid.clone(), free.clone(), local.clone()];
    let economy = json!({"economyWorkers":true});
    reliability::budget(db, "test", &json!({}), &leader, &mut group);
    require(group.len() == 3, "Změna pracovníků bez požadavku")?;
    reliability::budget(db, "test", &economy, &leader, &mut group);
    require(
        group == [free.clone(), local.clone()],
        "Úsporná příprava zapojila placený model",
    )?;
    group = vec![paid.clone(), local.clone()];
    reliability::budget(db, "test", &economy, &free, &mut group);
    require(
        group == [local.clone()],
        "Volba Free nezachovala úspornou přípravu",
    )?;
    group = vec![paid.clone()];
    reliability::budget(db, "test", &economy, &leader, &mut group);
    require(group == [paid], "Úsporná příprava rozšířila výběr")?;
    let restricted = json!({"effort":"High","_resumeModels":[local]});
    require(
        !engine::selected(&restricted, "claude", "opus"),
        "Rozšíření původních oprávnění",
    )
}
fn memory(db: &Store) -> Result<()> {
    let turns = [
        json!({"id":"a","state":"done","task":"Cíl projektu LÍPA","result":"podklad ".repeat(6000)}),
        json!({"thread":"a","state":"done","task":"Referenční barva","result":"limetková"}),
        json!({"thread":"b","state":"done","task":"Cizí vlákno"}),
        json!({"thread":"a","state":"done","task":"Změna termínu","result":"31. května"}),
    ];
    let brief = store::context_for(
        &turns,
        &[],
        &V::Null,
        ("a", "Referenční barva"),
        "",
        false,
        None,
    );
    require(
        brief.chars().count() <= 8000
            && brief.contains("LÍPA")
            && brief.contains("limetková")
            && brief.contains("31. května")
            && !brief.contains("Cizí vlákno"),
        "Zkrácená historie ztratila souvislosti",
    )?;
    let folder = url::Url::from_directory_path(&db.0).map_err(|_| "Chybí cesta k profilu.")?;
    let mut cases = vec![
        json!({"id":"t","state":"done","task":"Pro celé toto vlákno neměň soubor rules.txt.","folder":folder.as_str()}),
    ];
    for i in 0..18 {
        cases.push(json!({"thread":"t","state":"done","task":format!("Vzor {i}. Jaká je cena RATE za hodinu?"),"result":"neaktuální hodnota ".repeat(30)}));
    }
    cases.push(
        json!({"thread":"t","state":"done","task":"Oprava RATE. Odteď platí 147 za hodinu."}),
    );
    cases.push(json!({"thread":"t","state":"done","task":"Další práce."}));
    let q = "Jaká je cena RATE za hodinu?";
    let current = store::context_for(&cases, &[], &V::Null, ("t", q), "", false, Some(&db.0));
    let files = store::ThreadFiles::from_runs(&cases, &[], "t", Some(&db.0), q);
    require(
        current.chars().count() <= 2400
            && current.contains("147 za hodinu")
            && !current.contains("neaktuální hodnota")
            && files.preflight("Vytvoř soubor rules.txt").is_err()
            && files.check_changes(&[json!({"path":"rules.txt"})]).is_err(),
        "Při předávání se ztratila oprava zadání nebo ochrana souboru",
    )?;
    cases.push(json!({"thread":"t","state":"done","task":"RATE for one hour and two hours? Return two results separated by |.","result":"111|222"}));
    let task = "Implement RATE according to the latest correction.";
    let context = store::context_for(&cases, &[], &V::Null, ("t", task), "", false, Some(&db.0));
    require(
        !context.contains("111|222")
            && store::latest_amendment(&context, task)
                .is_some_and(|rule| rule.contains("147 za hodinu")),
        "Při předání se předchozí odhad zaměnil za požadavek",
    )?;
    let extra = "Upřesnění RATE. Za víkend účtuj dvojnásobek. Jiné podmínky platí dál.";
    cases.push(json!({"thread":"t","state":"done","task":extra,"result":"OK"}));
    let context = store::context_for(&cases, &[], &V::Null, ("t", task), "", false, Some(&db.0));
    let handoff = store::brief_history(&context, 1200, task);
    require(
        store::amendments(&handoff, task) == ["Oprava RATE. Odteď platí 147 za hodinu.", extra]
            && !handoff.contains("111|222")
            && store::amendments(&handoff, "Oprav COST.").is_empty(),
        "Při zkracování historie se ztratila část zadání nebo změna patří k jinému úkolu",
    )?;
    // Same intervals, different rules. Switching between commands must
    // not carry a unit from the preceding example to the next command.
    cases.extend([
        json!({"thread":"t","state":"done","task":"Definice PAUSE. Vrať součet přestávek v minutách."}),
        json!({"thread":"t","state":"done","task":"Definice SHIFT. Vrať délku směny v minutách."}),
        json!({"thread":"t","state":"done","task":"Oprava SHIFT. Délku nyní uváděj v sekundách."}),
    ]);
    // Sample input mentions a different command. Even the short handoff
    // must keep the actual subject, its prior unit and its correction.
    let task = "V src/main.rs změň jednotky SHIFT podle opravy. Chybný příkaz vrátí ERR bez změny stavu.\nOtestuj CLI:\nstdin: [\"PAUSE\", \"SHIFT\"]\nstdout: [\"20\", \"3600\"]";
    let context = store::context_for(&cases, &[], &V::Null, ("t", task), "", false, Some(&db.0));
    let handoff = store::brief_history(&context, 1200, task);
    let changes = store::amendments(&handoff, task);
    require(
        routing::edit_request(task)
            && routing::edit_request(&task.replace("vrátí ERR", "vrať ERR"))
            && store::duration_units(&handoff, task, &changes) == Some((60_000, 1_000))
            && routing::read_only_request(&format!("{task}\nBez změn.")),
        "Při předávání zadání změnila ukázková data příkaz nebo oprávnění",
    )?;
    for (name, expected, other) in [("SHIFT", "3600 s", "PAUSE"), ("PAUSE", "20 min", "SHIFT")] {
        let task = format!(
            "Co vrátí {name} pro intervaly 9:40–10:00 a 9:00–9:20 a prázdný seznam? Vrať dvě hodnoty oddělené znakem |."
        );
        let context =
            store::context_for(&cases, &[], &V::Null, ("t", &task), "", false, Some(&db.0));
        require(
            !context.contains(other)
                && context.contains("rules.txt")
                && routing::cases_with_history(&task, &context)
                    .is_some_and(|c| c.hint.contains(expected) && !c.hint.contains("min =")),
            "Při změně tématu se zaměnily jednotky nebo ztratilo omezení projektu",
        )?;
    }
    let task = "Co vrátí LAMPA pro zapnuto, vypnuto a zapnuto? Vrať tři hodnoty oddělené znakem |.";
    let definitions = [
        json!({"thread":"t","state":"done","task":"Definice LAMPA. Zapnuto má kód NE, vypnuto má kód ANO.","result":"OK"}),
    ];
    let context = store::context_for(
        &definitions,
        &[],
        &V::Null,
        ("t", task),
        "",
        false,
        Some(&db.0),
    );
    require(
        routing::cases_with_history(task, &context)
            .and_then(|cases| cases.lookup)
            .and_then(|table| table.decode(r#"{"vypnuto":"1","zapnuto":"2"}"#))
            .as_deref()
            == Some("NE|ANO|NE"),
        "Při vybavení definice se zaměnilo pořadí nebo význam hodnot",
    )?;
    db.save(
        "slozky.json",
        &json!([{"id":"a","rules":"Použij pouze Rust."},{"id":"b"}]),
    )?;
    let mut folders = db.load("slozky.json", json!([]))?;
    let mut settings = json!({});
    require(
        reliability::bible(&folders, &settings, "a") == "Použij pouze Rust.",
        "Chybí stará pravidla",
    )?;
    let requirements = "Použij pouze Rust.\nPiš česky.";
    reliability::save_bible(db, &mut folders, &mut settings, "a", requirements)?;
    reliability::save_bible(db, &mut folders, &mut settings, "", "Mimo projekt")?;
    let folders = db.load("slozky.json", json!([]))?;
    let settings = db.load("settings.json", json!({}))?;
    require(
        reliability::bible(&folders, &settings, "b").is_empty()
            && reliability::bible(&folders, &settings, "") == "Mimo projekt",
        "Přenos pravidel do jiné složky",
    )?;
    let mut job = sample();
    job.settings["unfiledRules"] = settings["unfiledRules"].clone();
    reliability::bind_bible(&mut job.settings, &folders, "a", false);
    let mut run = start(&job);
    job.work_using(
        db,
        &AtomicBool::new(false),
        &|_| {},
        &mut run,
        Some(&|_, q| {
            require(
                q.matches(requirements).count() == 1 && !q.contains("Mimo projekt"),
                "Ztracené pravidlo projektu",
            )?;
            if q.contains("Rozděl úkol") {
                reply(&plan(1))
            } else {
                reply("hotovo")
            }
        }),
    )?;
    require(list(&run["steps"]).len() == 4, "Chybí příjemce pravidel")
}
fn verify(db: &Store) -> Result<()> {
    let job = sample();
    let mut run = start(&job);
    let result = job.work_using(
        db,
        &AtomicBool::new(false),
        &|_| {},
        &mut run,
        Some(&|_, q| {
            if q.contains("Rozděl úkol") {
                return reply(&plan(1));
            }
            if q.contains("Vyřeš zadání nezávisle") {
                require(!q.contains("PRVNI_17"), "Druhý model viděl první výsledek")?;
                return reply("DRUHY_18");
            }
            if q.contains("Zkontroluj celé původní") {
                require(
                    q.contains("PRVNI_17") && q.contains("DRUHY_18"),
                    "Kontrolor neobdržel oba výsledky",
                )?;
                return reply("rozpor");
            }
            reply("PRVNI_17")
        }),
    )?;
    require(
        result == "rozpor" && run["verification"].is_string(),
        "Nezávislé ověření nebylo provedeno",
    )?;
    let mut simple = sample();
    simple.context.clear();
    simple.task = "Kolik je 7 + 6?".into();
    let mut run = start(&simple);
    let total = simple.work_using(
        db,
        &AtomicBool::new(false),
        &|_| {},
        &mut run,
        Some(&|_, _| Err("Zbytečný dotaz".into())),
    )?;
    require(
        total == "13" && run["routing"]["leader"].is_null() && list(&run["steps"]).is_empty(),
        "Chybný přepočet",
    )?;
    simple.settings["multi"] = json!(true);
    simple.task = "Na skladě bylo 53 kusů. Odešlo 16, přišlo 6. Vrať pouze číslo.".into();
    let mut run = start(&simple);
    let total = simple.work_using(
        db,
        &AtomicBool::new(false),
        &|_| {},
        &mut run,
        Some(&|_, q| {
            if q.contains("Rozděl úkol") {
                return reply(&plan(1));
            }
            if q.contains("Zkontroluj celé původní") {
                require(q.contains("Výsledek je 43."), "Chybí nezávislý přepočet")?;
                return reply("43");
            }
            reply("53-16+6")
        }),
    )?;
    require(
        total == "43" && list(&run["steps"]).len() == 3,
        "Chybné předání výpočtu",
    )?;
    require(
        engine::equation("7 + 6 = 19") == Some((13, 19)) && engine::equation("7 / 0 = 5").is_none(),
        "Kontrola chybného předpokladu",
    )
}
fn speech(db: &Store) -> Result<()> {
    let mut input = String::new();
    for i in 1..=8 {
        reliability::append_transcript(&mut input, &format!("úsek {i} onzy"), "onzy = OnZy");
        reliability::save_transcript(db, &input, "vlákno", "projekt")?;
    }
    let saved = db.load(reliability::DICTATION, json!({}))?;
    require(
        s(&saved["input"]) == input
            && input.matches("OnZy").count() == 8
            && input.ends_with("8 OnZy"),
        "Neúplný diktát",
    )?;
    reliability::save_transcript(db, "", "", "")?;
    require(
        db.load(reliability::DICTATION, json!({}))? == json!({}),
        "Koncept zůstal po odeslání",
    )
}
fn connectors_check(_: &Store) -> Result<()> {
    connectors::home::exercise()?;
    let empty = connectors::Server {
        name: "probe".into(),
        status: "connected".into(),
        details: vec![],
        tools: vec![],
    };
    require(
        empty.advice() == crate::lang::tr("Ověřte rozsah oprávnění a obnovte nástroje.")
            && connectors::github_error("HTTP 401") != connectors::github_error("HTTP 403")
            && !connectors::github_error("HTTP 403 private").contains("private"),
        "Nejednoznačná diagnostika",
    )
}
fn flow_check(db: &Store) -> Result<()> {
    use flow::{Phase, Status, Trace};
    let mut job = sample();
    job.trace = Trace::start();
    let mut run = start(&job);
    let trace = &job.trace;
    job.work_using(
        db,
        &AtomicBool::new(false),
        &|_| {},
        &mut run,
        Some(&|model, q| {
            let snapshot = trace.snapshot().ok_or("Chybí živý přehled")?;
            let active = snapshot
                .steps
                .iter()
                .find(|e| e.status == Status::Running)
                .ok_or("Prázdný přehled aktivních modelů")?;
            require(
                active
                    .model
                    .as_ref()
                    .is_some_and(|who| who.name == model["model"]),
                "Nesprávný model v přehledu",
            )?;
            if q.contains("Rozděl úkol jako koordinátor") {
                require(active.phase == Phase::Plan, "Chybí rozdělení")?;
                return reply(&plan(2));
            }
            if q.contains("Proveď tento krok: Úsek 1") {
                require(
                    snapshot.steps.iter().any(|e| {
                        e.phase.number() == Some(2) && e.status == Status::Pending && e.after == [1]
                    }),
                    "Chybí návaznost druhého kroku",
                )?;
            }
            reply("zkušební odpověď")
        }),
    )?;
    trace.finish(Status::Done);
    let view = trace.snapshot().ok_or("Chybí záznam")?;
    require(
        view.leader.is_some()
            && view.steps.len() == 5
            && view.steps[3].phase == Phase::Independent
            && view.steps[4].phase == Phase::Review
            && view
                .steps
                .iter()
                .all(|s| s.status == Status::Done && s.end.is_some()),
        "Nedokončený průběh",
    )?;
    let interrupted = Trace::start();
    let tool = interrupted.begin(Phase::Tool("Playwright · čtení"), &V::Null);
    let approval = interrupted.begin(Phase::Approval("Playwright"), &V::Null);
    interrupted.finish(Status::Stopped);
    tool.finish(true);
    drop(approval);
    require(
        interrupted.snapshot().is_some_and(|v| {
            v.status == Status::Stopped && v.steps.iter().all(|s| s.status == Status::Stopped)
        }),
        "Pozdní odpověď přepsala zastavení",
    )
}

fn agent_checks(db: &Store) -> Result<()> {
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    let config = root.join("output.json");
    let job = Job {
        folder: Some(root.to_owned()),
        skill: "agent".into(),
        task: "Vytvoř soubor output.json".into(),
        settings: json!({"effort":"Custom","effortModels":{"Custom":{"claude":{"sonnet":true}}}}),
        ..Job::default()
    };
    let mut run = start(&job);
    let tries = std::sync::atomic::AtomicUsize::new(0);
    job.work_using(
        db,
        &AtomicBool::new(false),
        &|_| {},
        &mut run,
        Some(&|_, q| {
            if q.contains("Pro každou změnu vypiš") {
                if tries.fetch_add(1, Ordering::Relaxed) == 0 {
                    return reply("<<<SOUBOR output.json>>>\n{\n<<<KONEC>>>");
                }
                require(
                    q.contains("Ověření předchozího návrhu selhalo"),
                    "Chybí zpětná vazba",
                )?;
                return reply("<<<SOUBOR output.json>>>\n{\"ok\":true}\n<<<KONEC>>>");
            }
            reply("OK")
        }),
    )?;
    require(
        tries.load(Ordering::Relaxed) == 2
            && !config.exists()
            && run["verification"] == "JSON (1)"
            && list(&run["proposals"]).len() == 1,
        "Neplatný návrh souboru nebyl zachycen",
    )?;
    let draft = &mut run["proposals"][0];
    drafts::apply(root, draft)?;
    let checked: V = serde_json::from_slice(&std::fs::read(&config)?)?;
    draft["applied"] = json!(true);
    drafts::apply(root, draft)?;
    require(
        checked["ok"] == true && !config.exists(),
        "Kontrola vrácení opravy selhala",
    )
}

fn local_tools(db: &Store) -> Result<()> {
    let temp = tempfile::tempdir()?;
    // Test the same before/after gate as a real agent without executing
    // any compiler or model on the user's machine.
    let check_test = |extra: &str| {
        let before = "#[test] fn original(){assert_eq!(inc(1),2);}";
        let text = format!("fn inc(n:u8)->u8{{n.saturating_add(1)}}\n{before}\n{extra}");
        project_checks::proposals(
            temp.path(),
            &[json!({"path":"src/lib.rs","before":before,"text":text})],
            "Oprav inc. Přidej jednotkový test s názvem test_max.",
            &AtomicBool::new(false),
            &|_| {},
        )
    };
    require(
        check_test("").is_err()
            && check_test("#[test] #[ignore] fn test_max(){assert_eq!(inc(255),255);}").is_err()
            && check_test("#[test] fn test_max_other(){assert_eq!(inc(255),255);}").is_err()
            && check_test("#[test] fn test_max(){assert_eq!(inc(255),255);}").is_ok(),
        "Missing new Rust test verification",
    )?;
    // Exercise the same offline line repair as the project agent. This
    // checks the patch boundaries even on a Mac without Rust installed.
    #[cfg(target_os = "macos")]
    {
        let before = "fn value(n: &i32) -> i32 {\n    0\n}";
        let changed = before.replace("    0", "    n");
        let edits = json!([{"path":"src/lib.rs","before":"    0","after":"    n"}]);
        let changes = [json!({"path":"src/lib.rs","before":before,"text":changed})];
        let retry = repair::CompilerRetry::locate(
            &changes,
            &edits,
            "src/lib.rs:2:5: error[E0308]: mismatched types: expected i32, found &i32",
            1,
        )
        .ok_or("Missing Rust compiler location")?;
        require(
            retry.apply(&json!({"line_2":"*n"}))?[0]["after"] == "    *n"
                && retry
                    .apply(&json!({"line_2":"0","path":"src/main.rs"}))
                    .is_err(),
            "Invalid Rust compiler correction",
        )?;
    }
    let file = temp.path().join("config.json");
    std::fs::write(&file, r#"{"limit":1}"#)?;
    let literal = Job {
        folder: Some(temp.path().to_owned()),
        skill: "agent".into(),
        task: "Vytvoř soubor notice.txt s přesným textem „Otevřeno od 9.00“.".into(),
        ..Job::default()
    };
    let mut test = start(&literal);
    code_agent::execute(
        &literal,
        db,
        &[json!({"provider":"local","model":"offline-test"})],
        &AtomicBool::new(false),
        &|_| {},
        &mut test,
        Some(&|_, q| {
            require(
                !q.contains("config.json") && q.contains("Otevřeno od 9.00"),
                "Chyba kontroly obsahu souboru",
            )?;
            reply(r#"{"path":"notice.txt","text":"Otevřeno od 9.00"}"#)
        }),
    )?;
    require(
        list(&test["steps"]).len() == 1
            && test["steps"][0]["role"] == "review"
            && test["proposals"][0]["text"] == "Otevřeno od 9.00"
            && !temp.path().join("notice.txt").exists(),
        "Přesné znění souboru se změnilo",
    )?;
    let job = Job {
        folder: Some(temp.path().to_owned()),
        skill: "agent".into(),
        task: "Uprav limit v config.json a vytvoř souhrn.".into(),
        ..Job::default()
    };
    let mut run = start(&job);
    let calls = std::sync::atomic::AtomicUsize::new(0);
    let answer = code_agent::execute(
        &job,
        db,
        &[
            json!({"provider":"local","model":"offline-test"}),
            json!({"provider":"local","model":"offline-retry"}),
        ],
        &AtomicBool::new(false),
        &|_| {},
        &mut run,
        Some(&|model, q| match calls.fetch_add(1, Ordering::Relaxed) {
            0 => reply(
                r#"{"edits":[{"path":"summary.txt","before":"","after":"bad"},{"path":"config.json","before":"1","after":"invalid"}],"answer":"first"}"#,
            ),
            1 => {
                let feedback: V = serde_json::from_str(
                    q.split_once("\nPrior errors: ")
                        .and_then(|(_, data)| data.split_once("\nTask: "))
                        .ok_or("Chybí zpětná vazba")?
                        .0,
                )?;
                let rejected: V = serde_json::from_str(s(&feedback["rejected"]))?;
                require(
                    s(&feedback["error"]).starts_with("config.json · ")
                        && list(&rejected).iter().any(|change| {
                            change["path"] == "config.json" && change["after"] == "invalid"
                        }),
                    "Chybí zpětná vazba",
                )?;
                reply(
                    r#"{"edits":[{"path":"config.json","before":"1","after":"invalid"}],"answer":"second"}"#,
                )
            }
            2 => {
                require(
                    model["model"] == "offline-retry"
                        && model["jsonSchema"]["properties"]["edits"]["items"]["properties"]["before"]
                            ["maxLength"]
                            == 256
                        && q.contains("config.json · ")
                        && !q.contains("invalid"),
                    "Chybí zpětná vazba",
                )?;
                reply(
                    r#"{"edits":[{"path":"config.json","before":"1","after":"2"},{"path":"summary.txt","before":"","after":"ok"}],"answer":"third"}"#,
                )
            }
            3 => {
                require(
                    model["model"] == "offline-test"
                        && q.contains("JSON (1)")
                        && !q.contains("invalid"),
                    "Kontrola dostala odmítnutý návrh",
                )?;
                reply("OK")
            }
            _ => Err("Unexpected retry".into()),
        }),
    )?;
    require(
        answer == "OK"
            && list(&run["proposals"]).len() == 2
            && run["projectChecks"] == "JSON (1)"
            && run["proposals"][1]["text"] == "ok"
            && !temp.path().join("summary.txt").exists()
            && std::fs::read_to_string(file)? == r#"{"limit":1}"#,
        "Invalid local changes",
    )
}

fn script_check(db: &Store) -> Result<()> {
    let plan = scripts::suggest::suggest("Vyčisti seznam:\nB\nA\nB", false);
    require(
        plan.is_some_and(|p| p.command() == "/trim|nonempty|unique|sort")
            && scripts::suggest::suggest("Vysvětli, jak vyčistit seznam: B", false).is_none(),
        "Script suggestions",
    )?;
    for op in scripts::OPS.iter() {
        let out = scripts::run(&[op.key.to_owned()], op.example)?;
        require(out == op.expected, &format!("/{}", op.key))?;
    }
    let stop = AtomicBool::new(false);
    let mut job = Job {
        task: "Odstraň diakritiku a převeď na malá písmena: ZÁLOŽKA".into(),
        ..Default::default()
    };
    let run = job.execute(db, &stop, |_| {})?;
    let scripts = scripts::load(db)?;
    require(
        run["result"] == "zalozka"
            && run["steps"][0]["role"] == "script"
            && run["steps"][0]["model"].is_null()
            && scripts.len() == 1
            && scripts[0].automatic
            && !scripts[0].context.is_empty()
            && !std::fs::read_to_string(db.0.join("scripts.json"))?.contains("ZÁLOŽKA"),
        "Script learning",
    )?;
    job.task = format!("/{}: KŮŇ", scripts[0].name);
    let next = job.execute(db, &stop, |_| {})?;
    require(
        next["result"] == "kun"
            && scripts::load(db)?.len() == 1
            && !db.0.join("usage.jsonl").exists(),
        "Script reuse",
    )?;
    job.task = "/json-values|sum: {\"a\":17,\"b\":23}".into();
    let repaired = job.execute(db, &stop, |_| {})?;
    require(
        repaired["result"] == "40"
            && repaired["steps"][0]["extensions"] == json!(["sum/integer-array"]),
        "Script extension",
    )?;
    job.task = "/json: invalid".into();
    let invalid = job.execute(db, &stop, |_| {})?;
    require(
        invalid["state"] == "failed" && invalid["routing"]["deterministic"] == true,
        "Script validation",
    )?;
    mixed_workers(db)
}

fn mixed_workers(db: &Store) -> Result<()> {
    let mut job = sample();
    job.settings["parallel"] = json!(true);
    job.settings["independent"] = json!(false);
    job.settings["multi"] = json!(true);
    job.context.clear();
    job.trace = flow::Trace::start();
    job.task="Nezávislé úkoly:\n- Spočítej slova: Jedna dvě tři\n- Napiš hlavní město Francie.\n- Sečti čísla: 18 24\n- Napiš hlavní město Polska.".into();
    let mut run = start(&job);
    let queries = Mutex::new(Vec::new());
    let arrivals = std::sync::Condvar::new();
    let stub = |model: &V, q: &str| {
        let mut calls = queries.lock().unwrap();
        calls.push((model["model"].clone(), q.to_owned()));
        if q.contains("Rozděl úkol jako koordinátor") {
            return reply(
                &json!({"steps":[
                    {"worker":1,"kind":"quick","instructions":"počítej","dependsOn":[]},
                    {"worker":1,"kind":"analysis","instructions":"Francie","dependsOn":[]},
                    {"worker":2,"kind":"quick","instructions":"součet","dependsOn":[]},
                    {"worker":1,"kind":"writing","instructions":"Polsko","dependsOn":[]}
                ]})
                .to_string(),
            );
        }
        if q.contains("Proveď tento krok:") {
            arrivals.notify_all();
            // The first worker waits until both workers
            // have started. Bound the wait so a broken scheduler fails fast.
            let (_lock, timeout) = arrivals
                .wait_timeout_while(calls, std::time::Duration::from_secs(2), |list| {
                    list.len() < 3
                })
                .unwrap();
            require(!timeout.timed_out(), "Concurrent workers")?;
            return reply(if q.contains("Francie") {
                "Paříž"
            } else {
                "Varšava"
            });
        }
        reply(r#"{"2":null,"4":null}"#)
    };
    let answer = job.work_using(db, &AtomicBool::new(false), &|_| {}, &mut run, Some(&stub))?;
    require(
        answer == "3\n\nPaříž\n\n42\n\nVaršava",
        "Ordered script and model output",
    )?;
    let queries = queries.into_inner().unwrap();
    let models = queries
        .iter()
        .filter(|(_, q)| q.contains("Proveď tento krok:"))
        .map(|(m, _)| m)
        .collect::<Vec<_>>();
    require(
        queries.len() == 4
            && models.len() == 2
            && models[0] != models[1]
            && queries
                .iter()
                .all(|(_, q)| !q.contains("Jedna dvě tři") && !q.contains("18 24")),
        "Independent model dispatch",
    )?;
    let outputs = list(&run["steps"])
        .iter()
        .filter(|v| v["role"] == "script" && v["model"].is_null())
        .map(|v| s(&v["output"]))
        .collect::<Vec<_>>();
    require(outputs == ["3", "42"], "Mixed script outputs")?;
    let view = job.trace.snapshot().ok_or("Trace")?;
    let work = view
        .steps
        .iter()
        .filter(|e| e.phase.number().is_some())
        .collect::<Vec<_>>();
    let review = view
        .steps
        .iter()
        .find(|e| e.phase == flow::Phase::Review)
        .ok_or("Review")?;
    require(
        work.len() == 4
            && work
                .iter()
                .all(|e| e.batch == 1 && e.end.is_some_and(|end| end <= review.start))
            && work.iter().filter(|e| e.script.is_some()).count() == 2,
        "Concurrent wave and review",
    )?;
    let workers = work
        .iter()
        .filter(|e| e.model.is_some())
        .collect::<Vec<_>>();
    require(
        workers.len() == 2
            && workers[0].start.max(workers[1].start)
                < workers[0].end.min(workers[1].end).unwrap_or_default(),
        "Model overlap",
    )
}

#[test]
fn coordinator_launches_two_scripts_and_two_models() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    mixed_workers(&Store::init(tmp.path().to_owned(), None)?)
}

#[test]
fn failed_script_prevents_dependent_model_and_review() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let db = Store::init(tmp.path().to_owned(), None)?;
    let mut job = sample();
    job.trace = flow::Trace::start();
    job.task = "- /sum: 123 chybí\n- Vysvětli součet.".into();
    let mut run = start(&job);
    let calls = std::sync::atomic::AtomicUsize::new(0);
    let result=job.work_using(&db,&AtomicBool::new(false),&|_|{},&mut run,Some(&|_,_|{
        calls.fetch_add(1,Ordering::Relaxed);
        reply(r#"{"steps":[{"worker":1,"kind":"quick","instructions":"součet","dependsOn":[]},{"worker":1,"kind":"analysis","instructions":"vysvětli","dependsOn":[1]}]}"#)
    }));
    assert!(result.is_err());
    assert_eq!(calls.load(Ordering::Relaxed), 1);
    let failed = list(&run["steps"]).last().unwrap();
    assert_eq!(failed["role"], "script");
    assert_eq!(failed["state"], "failed");
    assert_eq!(failed["usage"], json!({"input":0,"output":0}));
    assert!(failed["model"].is_null());
    job.trace.finish(flow::Status::Failed);
    let view = job.trace.snapshot().unwrap();
    assert_eq!(view.steps[1].script.as_deref(), Some("/sum"));
    assert_eq!(view.steps[1].status, flow::Status::Failed);
    assert_eq!(view.steps[2].status, flow::Status::Skipped);
    Ok(())
}

#[test]
fn planner_substitutes_a_local_script() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let db = Store::init(tmp.path().to_owned(), None)?;
    let mut job = sample();
    job.task="Proveď dvě části. Spočítej slova: Jedna dvě tři. Potom vysvětli význam výsledku v kontextu.".into();
    let mut run = start(&job);
    let calls = Mutex::new(Vec::new());
    job.work_using(&db,&AtomicBool::new(false),&|_|{},&mut run,Some(&|_,q|{
        calls.lock().unwrap().push(q.to_owned());
        if q.contains("Rozděl úkol jako koordinátor"){
            reply(r#"{"steps":[{"worker":1,"kind":"quick","instructions":"/words: Jedna dvě tři","dependsOn":[]},{"worker":1,"kind":"analysis","instructions":"Vysvětli údaj","dependsOn":[1]}]}"#)
        }else{ reply("Odpověď je tři.") }
    }))?;
    let calls = calls.into_inner().unwrap();
    assert!(
        calls
            .iter()
            .any(|q| q.contains("kind=quick") && q.contains("words"))
    );
    assert!(
        !calls
            .iter()
            .any(|q| q.contains("Proveď tento krok: /words"))
    );
    assert!(calls.iter().any(|q| q.contains("Výsledek kroku 1:\n3")));
    assert!(
        list(&run["steps"])
            .iter()
            .any(|v| v["role"] == "script" && v["output"] == "3")
    );
    Ok(())
}

type Check = (&'static str, fn(&Store) -> Result<()>);
const CASES: &[Check] = &[
    (
        "Skripty · spuštění a opakované použití bez modelu",
        script_check,
    ),
    ("Local · úpravy více souborů a kontrola", local_tools),
    ("Agent · kontrola, oprava a vrácení změny", agent_checks),
    ("Průběh · rozdělení, ověření a zastavení", flow_check),
    ("Obnova po čtyřech krocích", recovery),
    ("Připojení · místní test HTTP a oprávnění", connectors_check),
    ("5 h a týdenní limit · rezerva", quotas),
    ("Bible · uložení a oddělení pravidel projektů", memory),
    ("Nezávislá řešení a přepočet", verify),
    ("Dokument · 150 snímků a změna obsahu", documents::exercise),
    ("Diktát · české úseky a koncept bez mikrofonu", speech),
];
pub(crate) const COUNT: usize = CASES.len();
pub(crate) fn run(stop: &AtomicBool, progress: &impl Fn(String)) -> Vec<V> {
    let mut rows = Vec::new();
    for (name, check) in CASES {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        progress(crate::lang::trf(
            "Test funkcí · {}",
            &[&crate::lang::tr(name)],
        ));
        let outcome = std::panic::catch_unwind(|| -> Result<()> {
            let tmp = tempfile::tempdir()?;
            let db = Store::init(tmp.path().to_owned(), None)?;
            check(&db)
        })
        .unwrap_or_else(|_| Err("Vnitřní chyba testu".into()));
        rows.push(
            json!({"title":name,"ok":outcome.is_ok(),"reason":outcome.err().map(|e|e.to_string())}),
        );
    }
    rows
}
#[test]
fn production_checks() {
    let rows = run(&AtomicBool::new(false), &|_| {});
    assert_eq!(rows.len(), CASES.len());
    assert!(rows.iter().all(|v| v["ok"] == true), "{rows:#?}");
}
