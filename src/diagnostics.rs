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
        reliability::budget(db, "test", &cfg(status), &leader, &mut workers).contains("neznámá"),
        "Neznámá kvóta",
    )?;
    let restricted = json!({"effort":"High","_resumeModels":[local]});
    require(
        !engine::selected(&restricted, "claude", "opus"),
        "Rozšíření původních oprávnění",
    )
}
fn memory(db: &Store) -> Result<()> {
    db.save(
        "slozky.json",
        &json!([{"id":"a","rules":"Použij pouze Rust."},{"id":"b"}]),
    )?;
    let folders = db.load("slozky.json", json!([]))?;
    require(
        reliability::rules(&folders, "b").is_empty(),
        "Přenos pravidel do jiné složky",
    )?;
    let mut job = sample();
    job.settings["_rules"] = json!(reliability::rules(&folders, "a"));
    let mut run = start(&job);
    job.work_using(
        db,
        &AtomicBool::new(false),
        &|_| {},
        &mut run,
        Some(&|_, q| {
            require(
                q.contains("Použij pouze Rust."),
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
    require(total == "13", "Chybný přepočet")?;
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
        empty.advice().contains("oprávnění")
            && connectors::github_error("HTTP 401") != connectors::github_error("HTTP 403")
            && !connectors::github_error("HTTP 403 private").contains("private"),
        "Nejednoznačná diagnostika",
    )
}
type Check = (&'static str, fn(&Store) -> Result<()>);
const CASES: [Check; 7] = [
    ("Obnova po čtyřech krocích", recovery),
    ("Připojení · místní test HTTP a oprávnění", connectors_check),
    ("5 h a týdenní limit · rezerva", quotas),
    ("Izolace a předávání pravidel projektu", memory),
    ("Nezávislá řešení a přepočet", verify),
    ("Dokument · 150 snímků a změna obsahu", documents::exercise),
    ("Diktát · české úseky a koncept bez mikrofonu", speech),
];
pub(crate) fn run(stop: &AtomicBool, progress: &impl Fn(String)) -> Vec<V> {
    let mut rows = Vec::new();
    for (name, check) in CASES {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        progress(format!("Test funkcí · {name}"));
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
fn seven_production_checks() {
    let rows = run(&AtomicBool::new(false), &|_| {});
    assert_eq!(rows.len(), 7);
    assert!(rows.iter().all(|v| v["ok"] == true), "{rows:#?}");
}
