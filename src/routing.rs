//! Offline preflight. Only models already selected and eligible can be ranked.
use crate::{V, engine::Job, json, list, s};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Difficulty {
    Simple,
    Complex,
    Hard,
}

#[derive(Clone, Copy, Debug)]
pub struct Profile {
    pub difficulty: Difficulty,
    pub role: &'static str,
    pub ordered: bool,
    pub json: bool,
    pub project_action: bool,
}

fn contains(text: &str, needles: &[&str]) -> bool {
    needles.iter().any(|needle| text.contains(needle))
}

/// A direct creation command needs a destination and actual file changes.
/// Keep this narrower than project_action, which also includes code discussions.
pub fn creates_project(task: &str) -> bool {
    let start = task
        .trim()
        .chars()
        .take(180)
        .collect::<String>()
        .to_lowercase();
    let mut words = start
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty());
    let verb = words.find(|w| !matches!(*w, "prosím" | "prosim" | "please" | "bitte"));
    if !matches!(
        verb,
        Some(
            "založ"
                | "zaloz"
                | "vytvoř"
                | "vytvor"
                | "create"
                | "scaffold"
                | "erstelle"
                | "crea"
                | "crée"
        )
    ) {
        return false;
    }
    for word in words.by_ref().take(9) {
        match word {
            "project" => {
                return !matches!(
                    words.next(),
                    Some(
                        "plan"
                            | "proposal"
                            | "brief"
                            | "outline"
                            | "description"
                            | "summary"
                            | "name"
                            | "logo"
                            | "report"
                            | "idea"
                    )
                );
            }
            "projekt" | "proyecto" | "projet" => return true,
            "návrh" | "plán" | "návod" | "popis" | "ukázku" | "prompt" | "plan" | "guide"
            | "example" | "outline" | "description" | "proposal" | "specification" | "logo"
            | "name" | "text" | "summary" | "report" => return false,
            _ => {}
        }
    }
    false
}

/// A direct file command also needs a workspace, including in Custom effort.
pub fn requests_files(task: &str) -> bool {
    if creates_project(task) {
        return true;
    }
    let start = task
        .trim()
        .chars()
        .take(180)
        .collect::<String>()
        .to_lowercase();
    let mut words = start
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty());
    let Some(verb) = words.find(|w| !matches!(*w, "prosím" | "prosim" | "please" | "bitte"))
    else {
        return false;
    };
    if !matches!(
        verb,
        "vytvoř"
            | "vytvor"
            | "založ"
            | "zaloz"
            | "ulož"
            | "uloz"
            | "uprav"
            | "create"
            | "save"
            | "edit"
            | "erstelle"
            | "speichere"
            | "crea"
            | "guarda"
            | "crée"
            | "enregistre"
    ) {
        return false;
    }
    for word in words.take(8) {
        match word {
            "soubor" | "soubory" | "souboru" | "file" | "files" | "datei" | "dateien"
            | "archivo" | "archivos" | "fichier" | "fichiers" => return true,
            "návod" | "příklad" | "popis" | "plán" | "návrh" | "guide" | "plan" | "example"
            | "description" | "proposal" => return false,
            _ => {}
        }
    }
    false
}

#[test]
fn project_creation_requires_a_direct_instruction() {
    for task in [
        "Založ v připojené složce nový projekt.",
        "Prosím, vytvoř projekt v Rustu.",
        "Create a Rust project in the attached folder.",
        "Erstelle ein neues Projekt",
        "Crea un proyecto",
        "Crée un projet",
    ] {
        assert!(creates_project(task), "{task}");
        assert!(Profile::classify(task).project_action);
    }
    for task in [
        "Jak založit projekt?",
        "Vytvoř návrh pro projekt",
        "Přelož: založ projekt",
        "Create a plan for the project",
        "Create a project plan",
        "Create a logo for my project",
        "Vytvoř text o přírodě",
    ] {
        assert!(!creates_project(task), "{task}");
    }
}

#[test]
fn common_tasks_are_routed_by_request_language_not_ui_language() {
    for (writing, reasoning, hard, code, sequence, json) in [
        (
            "Translate this sentence",
            "Compare A and B",
            "Find the critical path",
            "Write code",
            "After that, check",
            "Return only JSON",
        ),
        (
            "Přelož větu",
            "Porovnej A a B",
            "Najdi kritickou cestu",
            "Napiš kód",
            "Potom ověř",
            "Vrať pouze JSON",
        ),
        (
            "Übersetze diesen Satz",
            "Vergleiche A und B",
            "Finde den kritischen Pfad",
            "Schreibe Code",
            "Danach prüfen",
            "Gib nur JSON zurück",
        ),
        (
            "Traduce la frase",
            "Compara A y B",
            "Calcula la ruta crítica",
            "Escribe código",
            "A continuación verifica",
            "Devuelve solo JSON",
        ),
        (
            "Traduis cette phrase",
            "Compare A et B",
            "Calcule le chemin critique",
            "Écris du code",
            "Ensuite vérifie",
            "Réponds uniquement en JSON",
        ),
    ] {
        assert_eq!(Profile::classify(writing).role, "writing", "{writing}");
        assert_eq!(Profile::classify(reasoning).role, "analysis", "{reasoning}");
        assert_eq!(
            Profile::classify(hard).difficulty,
            Difficulty::Hard,
            "{hard}"
        );
        assert_eq!(Profile::classify(code).role, "coding", "{code}");
        assert!(Profile::classify(sequence).ordered, "{sequence}");
        assert!(Profile::classify(json).json, "{json}");
    }
}

#[test]
fn json_documents_with_articles_are_returned_without_markdown() {
    for request in [
        "Return only a JSON object with the keys \"city\" and \"count\".",
        "Return only a JSON array.",
        "Vrať pouze objekt JSON.",
        "Gib nur ein JSON-Objekt zurück.",
        "Devuelve únicamente un objeto JSON.",
        "Renvoie uniquement un objet JSON.",
    ] {
        assert!(Profile::classify(request).json, "{request}");
    }
    for text in [
        "Explain what a JSON object is.",
        "Return only a JSON object’s keys in plain text.",
        "Return only a JSONL file.",
        "Renvoie uniquement un objet JSONL.",
    ] {
        assert!(!Profile::classify(text).json, "{text}");
    }
    assert_eq!(
        json_reply("```json\n{\"city\":\"Plzeň\",\"count\":12}\n```"),
        Some(r#"{"city":"Plzeň","count":12}"#)
    );
}

pub(crate) fn ordered(text: &str) -> bool {
    contains(
        text,
        &[
            "předchoz",
            "potom",
            "následně",
            "na základě",
            "z toho",
            "pak ",
            "až po ",
            "výstup kroku",
            "výsledek kroku",
            "z bodu",
            "podle bodu",
            "v kroku ",
            "z kroku ",
            "z prvního",
            "z druhého",
            "použij jeho",
            "použij ji",
            "použij výsledek",
            "navazuj",
            "výsledkem prvního",
            "use the result",
            "using the output",
            "from item ",
            "from the first",
            "postupně",
            "nejprve",
            "závisí",
            "podle času",
            "previous",
            "based on",
            "then ",
            "after that",
            "depends on",
            "from step",
            "anschließend",
            "im nächsten schritt",
            "danach ",
            "a continuación",
            "después de",
            "del paso anterior",
            "ensuite ",
            "à partir du résultat",
            "étape précédente",
        ],
    )
}

impl Profile {
    pub fn classify(task: &str) -> Self {
        let lower = task.trim().to_lowercase();
        let text = lower.as_str();
        let words = text.split_whitespace().count();
        let lines = text.lines().filter(|l| !l.trim().is_empty()).count();
        let has = |terms: &[&str]| contains(text, terms);
        let token = |terms: &[&str]| {
            text.split(|c: char| !c.is_alphanumeric())
                .any(|w| terms.contains(&w))
        };
        let code = token(&[
            "rust",
            "rustu",
            "rustem",
            "pythonem",
            "pythonovské",
            "csharp",
            "php",
            "bash",
            "powershell",
            "dockerfile",
            "regex",
            "postgresql",
            "mysql",
            "cargo",
            "clippy",
            "python",
            "pythonu",
            "sql",
            "javascript",
            "typescript",
            "swift",
            "html",
            "css",
            "java",
            "golang",
            "kotlin",
            "sqlite",
            "react",
            "programování",
            "kompilace",
            "debug",
            "refactor",
            "kompilátor",
            "stacktrace",
            "api",
            "fn",
        ]) || has(&[
            "\x60\x60\x60",
            "src/",
            "kódování",
            "oprav chybu v aplikaci",
            "chyba kompilace",
            "kód v ",
            "napis kod",
            "oprav kod",
            "zkompiluj",
            "unit tests",
            "implement a function",
            "zdrojový kód",
            "oprava kódu",
            "oprav kód",
            "napiš kód",
            "write code",
            "schreibe code",
            "implementiere eine funktion",
            "escribe código",
            "implementa una función",
            "écris du code",
            "implémente une fonction",
            "code review",
            "fix the code",
            "c++",
            "c#",
            "import ",
            "def ",
            "funkci ",
            "funkce v ",
            "naprogram",
            "implementuj",
            "refaktor",
            "oprav bug",
            "unit test",
            "traceback",
            "pull request",
        ]);
        let project_action = creates_project(text)
            || has(&[
                "v projektu",
                "v repozitáři",
                "v souboru",
                "do souboru",
                "soubory",
                "vytvoř aplikaci",
                "vytvoř projekt",
                "oprav aplikaci",
                "implementuj",
                "refaktor",
                "spusť test",
                "přidej do aplikace",
                "uprav aplikaci",
                "in the repo",
                "in the project",
                "edit the file",
                "run tests",
            ]);
        let writing = has(&[
            "přelož",
            "vytvoř text",
            "překlad",
            "napiš",
            "uprav text",
            "formuluj",
            "gramatik",
            "shrň",
            "translate",
            "rewrite",
            "summarize",
            "summarise",
            "übersetze",
            "fasse zusammen",
            "schreibe einen text",
            "traduce ",
            "resume el texto",
            "redacta ",
            "traduis ",
            "résume ",
            "rédige ",
            "draft ",
        ]);
        let ordered = ordered(text);
        let json = [
            "vrať pouze json",
            "vrať jen json",
            "vrať pouze objekt json",
            "vrať pouze pole json",
            "return only json",
            "return only a json object",
            "return only a json array",
            "respond only with a json object",
            "respond only with a json array",
            "odpověz pouze ve formátu json",
            "odpověz pouze jako json",
            "return json only",
            "gib nur json zurück",
            "gib nur ein json-objekt",
            "gib nur ein json-array",
            "devuelve solo json",
            "devuelve solo un objeto json",
            "devuelve únicamente un objeto json",
            "devuelve únicamente json",
            "réponds uniquement en json",
            "renvoie uniquement un objet json",
            "renvoie uniquement du json",
        ]
        .iter()
        .any(|prefix| {
            text.match_indices(prefix).any(|(index, matched)| {
                let left = &text[..index];
                let right = &text[index + matched.len()..];
                (left.is_empty() || left.ends_with(char::is_whitespace))
                    && (right.is_empty() || right.starts_with([' ', ',', '\t', '.', ':', '\n']))
            })
        });
        let reasoning = json
            || ordered
            || has(&[
                "analyz",
                "porovnej",
                "vypočítej",
                "výpočet",
                "ověř",
                "zkontroluj",
                "vyhodnoť",
                "optimaliz",
                "závislost",
                "compare ",
                "analyze ",
                "calculate ",
                "verify ",
                "vergleiche ",
                "berechne ",
                "überprüfe ",
                "compara ",
                "calcula ",
                "verifica ",
                "calcule ",
                "vérifie ",
                "plán ",
                "navrhni",
                "rozděl",
                "procent",
                "%",
            ]);
        let hard = has(&[
            "architektur",
            "migrac",
            "migruj",
            "souběh",
            "souběžn",
            "databázov",
            "celou aplikaci",
            "deadlock",
            "race condition",
            "rozsáhl",
            "hloubkov",
            "dokaž ",
            "matematický důkaz",
            "kritická cesta",
            "kritickou cestu",
            "kritické cesty",
            "critical path",
            "kritischen pfad",
            "ruta crítica",
            "chemin critique",
            "software architecture",
            "arquitectura de software",
            "architecture logicielle",
            "rekurence",
            "neomezenými pracovníky",
            "asymptotick",
            "regresní",
            "rollback",
            "duplicit",
            "transactional",
            "distributed system",
            "complexity proof",
        ]);
        let difficulty = if hard
            || words > 350
            || lines > 24
            || text.len() > 3500
            || (ordered && (code || lines > 2 || words > 55))
        {
            Difficulty::Hard
        } else if code || reasoning || project_action || words > 30 || lines > 1 || text.len() > 250
        {
            Difficulty::Complex
        } else {
            Difficulty::Simple
        };
        let role = if code {
            "coding"
        } else if writing && !reasoning {
            "writing"
        } else if difficulty != Difficulty::Simple {
            "analysis"
        } else {
            "quick"
        };
        Self {
            difficulty,
            role,
            ordered,
            json,
            project_action,
        }
    }

    pub(crate) fn job(job: &Job) -> Self {
        let mut p = Self::classify(&job.task);
        if job.folder.is_some()
            || !job.skill.is_empty()
            || !job.photos.is_empty()
            || !job.context.is_empty()
            || !crate::s(&job.settings["_rules"]).is_empty()
        {
            p.difficulty = p.difficulty.max(Difficulty::Complex);
        }
        if job.whole_mac || !job.more.is_empty() || job.context.len() > 12000 {
            p.difficulty = Difficulty::Hard;
        }
        if job.skill == "agent" {
            p.role = "coding";
        }
        if p.role == "quick" && p.difficulty != Difficulty::Simple {
            p.role = "analysis";
        }
        p
    }

    pub fn label(self) -> &'static str {
        match self.difficulty {
            Difficulty::Simple => "Jednoduché",
            Difficulty::Complex => "Složité",
            Difficulty::Hard => "Velmi náročné",
        }
    }

    pub(crate) fn bucket(self) -> &'static str {
        if self.role == "coding" {
            "coding"
        } else if self.difficulty == Difficulty::Hard {
            "hard"
        } else if self.difficulty == Difficulty::Simple {
            "simple"
        } else if self.role == "writing" {
            "writing"
        } else {
            "analysis"
        }
    }

    pub(crate) fn width(self, job: &Job) -> usize {
        // Workspace agents have a separate, single writer. These slots only
        // run independent read-only analyses before the writer starts.
        if !self.ordered
            && job.skill == "agent"
            && job.folder.is_some()
            && !job.whole_mac
            && job.photos.is_empty()
        {
            return 3;
        }
        if self.ordered
            || job.folder.is_some()
            || !job.photos.is_empty()
            || !job.skill.is_empty()
            || job.whole_mac
        {
            return 1;
        }
        if job.settings["parallel"] == true
            || job.settings["multi"] == true
            || (job.context.is_empty() && crate::parallel::parts(&job.task).is_some())
        {
            3
        } else {
            1
        }
    }
}

// The shipped sample contains aggregate grades for synthetic tasks only.
// A successful team is evidence for that pairing, not for each model in isolation.
fn evidence(bucket: &str, leader: &V, worker: &V) -> (i64, i64) {
    static DATA: std::sync::LazyLock<V> = std::sync::LazyLock::new(|| {
        serde_json::from_str(include_str!("routing_evidence.json")).expect("routing evidence")
    });
    let key = |model: &V| format!("{}/{}", s(&model["provider"]), s(&model["model"]));
    let entry = &DATA[bucket][key(leader)][key(worker)];
    let total = entry["n"].as_i64().unwrap_or(0);
    let pass = entry["pass"].as_i64().unwrap_or(0);
    (total, pass)
}

// Avoid switching local models for a pairing with repeated failures in this
// specific task class. Respect explicit role assignments and requests for teamwork.
pub(crate) fn skip_local_helper(job: &Job, p: Profile, leader: &V, worker: &V) -> bool {
    if leader["provider"] != "local"
        || worker["provider"] != "local"
        || p.width(job) > 1
        || job.settings["multi"] == true
        || job.settings["parallel"] == true
        || !list(&job.settings["routing"][p.role]).is_empty()
    {
        return false;
    }
    let (n, pass) = evidence(p.bucket(), leader, worker);
    n >= 3 && pass == 0 && rating(p, worker) < rating(p, leader)
}

fn bonus(bucket: &str, leader: &V, worker: &V) -> i32 {
    let (total, pass) = evidence(bucket, leader, worker);
    if total < 2 {
        return 0;
    }
    // Shrink small samples toward neutral. Never override an explicit choice.
    ((2 * pass - total) * 12 / (total + 4)) as i32
}

pub(crate) fn specialty(model: &V) -> &'static str {
    match (s(&model["provider"]), s(&model["model"])) {
        ("claude", "opus") => "analýza, složité souvislosti a kontrola",
        ("claude", "sonnet") => "kód, text a syntéza",
        ("claude", "haiku") => "rychlá práce s textem",
        ("chatgpt", id) if id.contains("astra") => "náročná analýza, kód a kontrola",
        ("chatgpt", id) if id.contains("sol") => "kód a ověření výsledků",
        ("chatgpt", _) => "strukturovaná data a text",
        ("copilot", _) => "kód a krátké samostatné kroky",
        ("local", "gpt-oss:20b") => "lokální analýza a kontrola",
        ("local", id) if id.starts_with("ministral-3:3b") => "krátký text bez výpočtů",
        ("local", _) => "lokální text a extrakce",
        _ => "samostatná práce s textem",
    }
}

fn rating(profile: Profile, model: &V) -> i32 {
    let code = profile.role == "coding";
    let hard = profile.difficulty == Difficulty::Hard;
    let writing = profile.role == "writing";
    match (s(&model["provider"]), s(&model["model"])) {
        ("claude", "opus") if hard => 94,
        ("claude", "sonnet") if writing || code => 91,
        ("claude", "haiku") if !hard && !code && !profile.json => 82,
        ("claude", "haiku") => 57,
        ("claude", _) => 80,
        ("chatgpt", id) if id.contains("astra") && hard => 95,
        ("chatgpt", id) if id.contains("sol") && code => 91,
        ("chatgpt", _) if profile.json => 86,
        ("chatgpt", _) => 79,
        ("gemini" | "groq", _) if writing && !hard => 84,
        ("copilot", _) if code => 86,
        ("copilot", _) if !hard => 76,
        ("local", "gpt-oss:20b") => {
            if hard || code {
                74
            } else {
                65
            }
        }
        ("local", "ministral-3:3b") if !writing => 25,
        ("local", id) if id.starts_with("gemma") && !hard && !code => 73,
        ("local", _) if writing => 74,
        _ => 60,
    }
}

fn score(p: Profile, leader: &V, m: &V, memory: &V) -> i32 {
    rating(p, m)
        + bonus(p.bucket(), leader, m)
        + crate::routing_memory::adjustment(memory, p.bucket(), m)
}

pub(crate) fn rank(workers: &mut [V], cfg: &V, leader: &V, p: Profile, memory: &V) {
    let preferred = list(&cfg["routing"][p.role]);
    workers.sort_by_key(|m| {
        (
            !preferred.contains(m),
            std::cmp::Reverse(score(p, leader, m, memory)),
        )
    });
}

// For a local-only team, avoid having a small model replace a stronger
// worker's calculations. Keep unknown models in their original relative order.
pub(crate) fn local_rank(id: &str) -> u8 {
    match id {
        "gpt-oss:20b" => 0,
        "ministral-3:3b" => 2,
        _ => 1,
    }
}

pub(crate) struct Route {
    pub profile: Profile,
    pub width: usize,
    pub direct: bool,
    pub limit: usize,
    pub parts: Vec<V>,
}
impl Route {
    pub fn new(job: &Job, profile: Profile, workers: &[V], leader: &V, memory: &V) -> Self {
        let width = profile.width(job);
        let direct = profile.difficulty == Difficulty::Simple
            && job.settings["multi"] != true
            && job.settings["parallel"] != true
            && job.settings["stackResult"].is_null()
            && list(&job.settings["routing"][profile.role]).is_empty();
        let limit = if workers.is_empty() || direct {
            0
        } else if job.skill == "agent" && !job.whole_mac && !profile.ordered {
            // No repeated rounds of analysis by the same model.
            workers.len().clamp(1, 3)
        } else if workers.len() == 1 && job.task.len() <= 2048 && job.skill.is_empty() {
            // One coherent request avoids reloading the same local worker for each substep.
            1
        } else if profile.difficulty == Difficulty::Hard || profile.ordered || !job.skill.is_empty()
        {
            6
        } else {
            workers.len().clamp(2, 6)
        };
        // A short request need not reload the same local worker for six
        // fragments. Explicit independent points and ordered plans still win.
        let limit = if job.settings["economyWorkers"] == true
            && job.task.len() <= 2048
            && job.skill.is_empty()
            && !profile.ordered
            && job.folder.is_none()
            && workers
                .iter()
                .all(|m| matches!(s(&m["provider"]), "local" | "groq" | "gemini" | "copilot"))
        {
            limit.min(workers.len().min(3))
        } else {
            limit
        };
        // Preserve the original point and its shared heading if the planner omits it.
        let mut parts = if limit > 1 && width > 1 && job.skill.is_empty() && job.context.is_empty()
        {
            crate::parallel::parts(&job.task).unwrap_or_default()
        } else {
            Vec::new()
        };
        let mut load = vec![0; workers.len()];
        for point in &mut parts {
            let text = s(&point["instructions"]);
            let p = Profile::classify(text.lines().last().unwrap_or(text));
            let preferred = list(&job.settings["routing"][p.role]);
            // Balance independent items, but never schedule two local runners together.
            let index = (0..workers.len())
                .min_by_key(|&i| {
                    (
                        !preferred.contains(&workers[i]),
                        load[i],
                        std::cmp::Reverse(score(p, leader, &workers[i], memory)),
                    )
                })
                .expect("a split requires workers");
            load[index] += 1;
            point["kind"] = json!(p.role);
            point["worker"] = json!(index + 1);
        }
        Self {
            profile,
            width,
            direct,
            limit: limit.max(parts.len()),
            parts,
        }
    }
    pub fn summary(&self, leader: &V, workers: &[V]) -> V {
        json!({"difficulty":self.profile.label(),"role":self.profile.role,"leader":leader,
            "shortlist":if self.direct { &workers[..0] } else {workers},
            "assignments":self.parts.iter().map(|p|json!({"worker":p["worker"],"kind":p["kind"]})).collect::<Vec<_>>(),
            "width":self.width,"ordered":self.profile.ordered,"direct":self.direct})
    }
    pub fn brief(&self) -> String {
        if !self.parts.is_empty() {
            let assignments = self
                .parts
                .iter()
                .enumerate()
                .map(|(i, p)| {
                    format!(
                        "bod {} → pracovník {} ({})",
                        i + 1,
                        p["worker"],
                        s(&p["kind"])
                    )
                })
                .collect::<Vec<_>>()
                .join(", ");
            return format!(
                "Předběžné přiřazení OnZy: {assignments}. Zachovej jeden krok na každý bod v původním pořadí. Přiřazení změň pouze podle schopností a výslovného přání uživatele. Výsledky spojíš až při závěrečné kontrole."
            );
        }
        let dependency = if self.limit == 1 {
            "Pro jediného pracovníka spoj celé zadání do jednoho kroku včetně pořadí operací."
        } else if self.profile.ordered {
            "Kroky na sebe navazují. Zachovej pořadí a předávej mezivýsledky."
        } else if self.width > 1 {
            "Nezávislé body rozděl různým pracovníkům. Závislosti zachovej."
        } else {
            "Další kroky přidávej jen při skutečném přínosu."
        };
        format!(
            "Předběžná volba OnZy: {}, {}. Pracovníci jsou seřazení podle vhodnosti. Preferuj prvního. {dependency}",
            self.profile.label(),
            self.profile.role
        )
    }
}

// One wave cannot contain two local models, even with different worker IDs.
pub(crate) fn wave(steps: &[V], results: &[V], workers: &[V], width: usize) -> Vec<usize> {
    ready_steps(steps, results, workers, width, &[])
}

/// Keep unfinished dependencies null and reserve the workers currently in
/// flight. A fast branch may advance before unrelated slower work returns.
pub(crate) fn ready_steps(
    steps: &[V],
    results: &[V],
    workers: &[V],
    width: usize,
    running: &[usize],
) -> Vec<usize> {
    let mut used = std::collections::HashSet::new();
    let mut local = false;
    for &i in running {
        let id = steps[i]["assigned"].as_u64().unwrap_or_default() as usize;
        used.insert(id);
        local |= workers[id]["provider"] == "local";
    }
    steps
        .iter()
        .enumerate()
        .filter(|(i, node)| {
            if !results[*i].is_null()
                || !list(&node["dependsOn"]).iter().all(|n| {
                    n.as_u64()
                        .and_then(|n| results.get(n as usize))
                        .is_some_and(|v| !v.is_null())
                })
            {
                return false;
            }
            let Some(id) = node["assigned"].as_u64().map(|n| n as usize) else {
                return false;
            };
            let Some(worker) = workers.get(id) else {
                return false;
            };
            if worker["provider"] == "local" {
                if local {
                    return false;
                }
                local = true;
            }
            used.insert(id)
        })
        .map(|(i, _)| i)
        .take(width.saturating_sub(running.len()))
        .collect()
}

// Accept a single complete JSON answer. A separate explanation paragraph
// may precede the final document only when it contains no candidate JSON.
fn json_document(raw: &str) -> Option<&str> {
    serde_json::from_str::<V>(raw).ok().map(|_| raw)
}

pub(crate) fn json_reply(raw: &str) -> Option<&str> {
    let raw = raw.trim();
    let inner = if let Some(rest) = raw.strip_prefix("\x60\x60\x60") {
        let (lang, body) = rest.split_once('\n')?;
        if !lang.trim().is_empty() && !lang.trim().eq_ignore_ascii_case("json") {
            return None;
        }
        body.strip_suffix("\x60\x60\x60")?.trim()
    } else {
        raw
    };
    if let Some(full) = json_document(inner) {
        return Some(full);
    }
    if raw != inner {
        return None;
    }
    let (intro, last) = raw
        .rsplit_once("\n\n")
        .or_else(|| raw.rsplit_once("\r\n\r\n"))?;
    let last = last.trim();
    if !last.starts_with(['[', '{'])
        || intro.contains(['{', '}', '[', ']', '`'])
        || intro
            .lines()
            .any(|line| json_document(line.trim()).is_some())
    {
        return None;
    }
    json_document(last)
}

// For a requested array of results, remove redundant input labels only if
// every integer input is repeated verbatim (including order and repetitions).
fn ordered_results(task: &str, raw: &str) -> Option<String> {
    let (prefix, key) = task
        .trim()
        .trim_end_matches('.')
        .rsplit_once("JSON s klíčem ")?;
    let key = key.strip_suffix(" a polem výsledků v pořadí vstupů")?;
    if key.is_empty()
        || !key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        || raw.contains('\\')
    {
        return None;
    }
    let lower = prefix.to_lowercase();
    let (_, args) = lower.rsplit_once("pro vstupy ")?;
    let args = args.trim_end().strip_suffix("vrať pouze")?.trim_end();
    let expected: Vec<V> = serde_json::from_str(&format!("[{}]", args.replace(" a ", ","))).ok()?;
    let object = serde_json::from_str::<serde_json::Map<String, V>>(raw).ok()?;
    let (name, value) = object.iter().next()?;
    if object.len() != 1 || ascii_key(name) != key {
        return None;
    }
    let rows = value.as_array()?;
    // Map deserialization collapses duplicate keys. Since our values are
    // restricted to integers, counting separators also rejects duplicates.
    if rows.is_empty()
        || rows.len() != expected.len()
        || raw.matches(':').count() != 1 + 2 * rows.len()
    {
        return None;
    }
    let mut results = Vec::with_capacity(rows.len());
    for (row, input) in rows.iter().zip(expected) {
        let row = row.as_object()?;
        if row.len() != 2
            || row.get("vstup")? != &input
            || !(input.is_i64() || input.as_array().is_some_and(|a| a.iter().all(V::is_i64)))
        {
            return None;
        }
        results.push(
            row.get("výsledek")
                .or_else(|| row.get("vysledek"))?
                .as_i64()?,
        );
    }
    Some(json!({(key):results}).to_string())
}

#[test]
fn ordered_results_require_exact_correspondence() {
    let task =
        "Pro vstupy [1], [] a [1] vrať pouze JSON s klíčem data a polem výsledků v pořadí vstupů.";
    let raw = r#"{"data":[{"vstup":[1],"výsledek":3},{"vstup":[],"výsledek":0},{"vstup":[1],"výsledek":3}]}"#;
    assert_eq!(json_keys(task, raw).as_deref(), Some(r#"{"data":[3,0,3]}"#));
    for bad in [
        raw.replace("[]", "[1]"),
        raw.replace(":3", ":3.1"),
        raw.replace(":0", r#":0,"x":1"#),
        raw.replace(":0", r#":0,"výsledek":0"#),
        raw.replace("data", "jine"),
    ] {
        assert!(json_keys(task, &bad).is_none());
    }
    assert!(json_keys(&task.replace("výsledků", "objektů"), raw).is_none());
}

fn ascii_key(name: &str) -> String {
    name.chars()
        .map(|c| match c {
            'á' => 'a',
            'č' => 'c',
            'ď' => 'd',
            'é' | 'ě' => 'e',
            'í' => 'i',
            'ň' => 'n',
            'ó' => 'o',
            'ř' => 'r',
            'š' => 's',
            'ť' => 't',
            'ú' | 'ů' => 'u',
            'ý' => 'y',
            'ž' => 'z',
            _ => c,
        })
        .collect::<String>()
}

// Fix only an unambiguous spelling change in an explicitly enumerated
// object. Never touch user values, nested keys or a partial field list.
pub(crate) fn json_keys(task: &str, raw: &str) -> Option<String> {
    if task.contains("JSON s klíčem ") {
        return ordered_results(task, raw);
    }
    let (_, fields) = task
        .trim()
        .trim_end_matches('.')
        .rsplit_once("JSON s klíči ")?;
    if fields.len() > 256 || fields.contains(['\n', '\r']) {
        return None;
    }
    let names = fields
        .split(',')
        .flat_map(|part| part.split(" a "))
        .map(str::trim)
        .collect::<Vec<_>>();
    if names.len() < 2
        || names.iter().any(|name| {
            name.is_empty() || !name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
        })
    {
        return None;
    }
    let object = serde_json::from_str::<serde_json::Map<String, V>>(raw).ok()?;
    if names.len() != object.len() || names.iter().all(|name| object.contains_key(*name)) {
        return None;
    }
    // Preserve original values and numeric precision by editing only literal
    // top-level keys, skipping escaped or ambiguous spellings.
    let mut corrected = std::collections::HashSet::new();
    let mut edits = Vec::new();
    for name in object.keys() {
        let ascii = ascii_key(name);
        if !names.contains(&ascii.as_str()) || !corrected.insert(ascii.clone()) {
            return None;
        }
        if name == &ascii {
            continue;
        }
        let quoted = format!("\"{name}\"");
        let mut positions = raw
            .match_indices(&quoted)
            .filter(|(index, part)| raw[index + part.len()..].trim_start().starts_with(':'));
        let (start, _) = positions.next()?;
        if positions.next().is_some() {
            return None;
        }
        edits.push((start + 1, name.len(), ascii));
    }
    edits.sort_unstable_by_key(|item| std::cmp::Reverse(item.0));
    let mut result = raw.to_owned();
    for (start, len, ascii) in edits {
        result.replace_range(start..start + len, &ascii);
    }
    let result_keys = serde_json::from_str::<serde_json::Map<String, V>>(&result).ok()?;
    names
        .iter()
        .all(|n| result_keys.contains_key(*n))
        .then_some(result)
}

#[test]
fn explicit_keys_are_restored_only_for_a_complete_mapping() {
    let task = "Vrať pouze JSON s klíči mezisoucet a vysledek.";
    let raw = r#"{"mezisoučet":32,"výsledek":352}"#;
    assert_eq!(
        json_keys(task, raw).as_deref(),
        Some(r#"{"mezisoucet":32,"vysledek":352}"#)
    );
    assert!(json_keys("Vrať pouze JSON.", raw).is_none());
    assert!(json_keys("Vrať pouze JSON s klíči mezisoučet a výsledek.", raw).is_none());
    assert!(json_keys(task, r#"{"mezisoučet":1,"mezisoucet":2}"#).is_none());
    assert!(json_keys(task, r#"{"mezisoučet":1,"navic":4,"výsledek":2}"#).is_none());
    let repeated = r#"{"mezisoučet":"kůň","výsledek":{"výsledek":42}}"#;
    assert!(json_keys(task, repeated).is_none());
    let nested = r#"{"mezisoučet":"kůň","výsledek":{"uvnitř":42}}"#;
    let v: V = serde_json::from_str(&json_keys(task, nested).unwrap()).unwrap();
    assert_eq!(v, json!({"mezisoucet":"kůň","vysledek":{"uvnitř":42}}));
}

#[cfg(test)]
mod tests {
    use super::*;
    use Difficulty::*;

    #[test]
    fn preflight_distinguishes_work_and_dependencies() {
        for (task, difficulty, role, ordered) in [
            (
                "Přelož do angličtiny větu o počasí.",
                Simple,
                "writing",
                false,
            ),
            ("Kolik je 9 × 6?", Simple, "quick", false),
            (
                "Vypočítej slevu a cenu dopravy.",
                Complex,
                "analysis",
                false,
            ),
            (
                "Navrhni migraci databáze v Rustu včetně rollbacku.",
                Hard,
                "coding",
                false,
            ),
            ("Vysvětli funkci v Pythonu.", Complex, "coding", false),
            (
                "Seřaď záznamy podle času, pak odstraň duplicity.",
                Hard,
                "analysis",
                true,
            ),
            (
                "Audit the distributed system for race conditions.",
                Hard,
                "analysis",
                false,
            ),
            (
                "Napiš program v Rustu a potom přidej unit test.",
                Hard,
                "coding",
                true,
            ),
            ("Vytvoř text k oslavě", Simple, "writing", false),
        ] {
            let p = Profile::classify(task);
            assert_eq!(
                (p.difficulty, p.role, p.ordered),
                (difficulty, role, ordered),
                "{task}"
            );
        }
        assert!(!Profile::classify("Přelož toto slovo.").project_action);
        assert!(Profile::classify("Oprav v projektu načítání konfigurace").project_action);
    }

    #[test]
    fn short_economy_plan_bounds_reloads_without_dropping_points() {
        let mut job = Job {
            task: "Navrhni regresní test časovače.".into(),
            settings: json!({"multi":true}),
            ..Default::default()
        };
        let workers = [
            json!({"provider":"local","model":"tiny"}),
            json!({"provider":"local","model":"larger"}),
        ];
        let main = json!({"provider":"local","model":"main"});
        let route = |j: &Job| Route::new(j, Profile::job(j), &workers, &main, &V::Null);
        assert_eq!(route(&job).limit, 6);
        job.settings["economyWorkers"] = json!(true);
        assert_eq!(route(&job).limit, 2);
        job.task="Pro novou kavárnu v Brně napiš:\n- Krátký slogan\n- Pozvánku na otevření\n- Popisek na Instagram".into();
        assert_eq!(route(&job).parts.len(), 3);
        assert!(route(&job).limit >= 3);
    }
    #[test]
    fn single_call_is_only_for_standalone_text() {
        let job = Job {
            task: "Ahoj".into(),
            ..Default::default()
        };
        let route = |j: &Job| Route::new(j, Profile::job(j), &[], &V::Null, &V::Null);
        assert!(route(&job).direct);
        for j in [
            Job {
                settings: json!({"multi":true}),
                ..Default::default()
            },
            Job {
                settings: json!({"parallel":true}),
                ..Default::default()
            },
            Job {
                context: "history".into(),
                ..Default::default()
            },
            Job {
                photos: vec!["photo".into()],
                ..Default::default()
            },
            Job {
                skill: "agent".into(),
                ..Default::default()
            },
            Job {
                folder: Some("project".into()),
                ..Default::default()
            },
        ] {
            assert!(!route(&j).direct);
        }
    }

    #[test]
    fn waves_serialize_local_and_dependent_results() {
        let workers = [
            json!({"provider":"local"}),
            json!({"provider":"local"}),
            json!({"provider":"chatgpt"}),
            json!({"provider":"claude"}),
        ];
        let steps = [
            json!({"assigned":0}),
            json!({"assigned":1}),
            json!({"assigned":2}),
            json!({"assigned":2}),
            json!({"assigned":3,"dependsOn":[0]}),
        ];
        let mut results = vec![V::Null; 5];
        assert_eq!(wave(&steps, &results, &workers, 3), [0, 2]);
        results[0] = json!(true);
        results[2] = json!(true);
        assert_eq!(wave(&steps, &results, &workers, 3), [1, 3, 4]);
        let job = Job {
            task: "1. Najdi čísla\n2. Pak spočítej průměr".into(),
            settings: json!({"parallel":true}),
            ..Default::default()
        };
        assert_eq!(Profile::job(&job).width(&job), 1);
    }

    #[test]
    fn rank_preserves_opt_ins_and_user_preference() {
        let weak = json!({"provider":"local","model":"ministral-3:3b"});
        let coder = json!({"provider":"chatgpt","model":"gpt-6.2-sol"});
        let leader = json!({"provider":"claude","model":"opus"});
        let p = Profile::classify("Oprav kód v Rustu");
        let mut workers = vec![weak.clone(), coder.clone()];
        rank(&mut workers, &json!({}), &leader, p, &V::Null);
        assert_eq!(workers, [coder.clone(), weak.clone()]);
        rank(
            &mut workers,
            &json!({"routing":{"coding":[weak]}}),
            &leader,
            p,
            &V::Null,
        );
        assert_eq!(workers, [weak, coder]);
    }

    #[test]
    fn embedded_team_history_is_aggregate_and_helps_new_profiles() {
        let data: V = serde_json::from_str(include_str!("routing_evidence.json")).unwrap();
        for (kind, teams) in data.as_object().unwrap() {
            assert!(matches!(
                kind.as_str(),
                "analysis" | "hard" | "simple" | "coding" | "writing"
            ));
            for (leader, workers) in teams.as_object().unwrap() {
                for (worker, row) in workers.as_object().unwrap() {
                    assert_ne!(worker, leader);
                    for key in [leader, worker] {
                        let (provider, id) = key.split_once('/').unwrap();
                        assert!(matches!(
                            provider,
                            "claude" | "chatgpt" | "copilot" | "gemini" | "local" | "groq"
                        ));
                        assert!(
                            id.chars()
                                .all(|c| c.is_ascii_alphanumeric() || ".:-_".contains(c))
                        );
                    }
                    assert_eq!(row.as_object().unwrap().len(), 2);
                    let n = row["n"].as_u64().unwrap();
                    assert!(n > 0 && row["pass"].as_u64().unwrap() <= n);
                }
            }
        }
        let leader = json!({"provider":"chatgpt","model":"gpt-6.3-astra"});
        let sol = json!({"provider":"chatgpt","model":"gpt-6.2-sol"});
        let p = Profile::classify("Oprav kód v Rustu");
        assert!(score(p, &leader, &sol, &V::Null) > rating(p, &sol));
        let other = json!({"provider":"chatgpt","model":"gpt-6-sol"});
        let mut group = [other.clone(), sol.clone()];
        rank(&mut group, &V::Null, &leader, p, &V::Null);
        assert_eq!(group, [sol, other]);
    }

    #[test]
    fn avoid_repeated_local_mismatch_only_in_automatic_mode() {
        let leader = json!({"provider":"local","model":"gemma4:e4b"});
        let worker = json!({"provider":"local","model":"ministral-3:3b"});
        let mut job = Job {
            task: "Proveď hloubkovou analýzu fronty".into(),
            ..Default::default()
        };
        let p = Profile::job(&job);
        assert!(skip_local_helper(&job, p, &leader, &worker));
        assert!(!skip_local_helper(
            &job,
            Profile::classify("Přelož text"),
            &leader,
            &worker
        ));
        job.settings = json!({"multi":true});
        assert!(!skip_local_helper(&job, p, &leader, &worker));
        job.settings = json!({"routing":{"analysis":[worker]}});
        assert!(!skip_local_helper(&job, p, &leader, &worker));
    }

    #[test]
    fn json_requires_one_complete_document() {
        let fence = "\x60\x60\x60";
        let reply = format!("{fence}json\n[7]\n{fence}");
        assert_eq!(json_reply(&reply), Some("[7]"));
        assert_eq!(
            json_reply("Kontrola součtu.\n\n{\"n\":3}"),
            Some("{\"n\":3}")
        );
        for bad in [
            "{}\n\n{}",
            "12\n\n[]",
            "Odpověď []\n\n{}",
            "about {\"x\":1}",
            "{} {}",
            "{",
            "[4,]",
            "",
        ] {
            assert!(json_reply(bad).is_none());
        }
    }

    #[test]
    fn preassign_before_calling_coordinator() {
        let job=Job{
            task:"Zpracuj nezávislé body:\n1. Přelož článek\n2. Oprav kód v Rustu\n3. Vypočítej slevu".into(),
            settings:json!({"routing":{"writing":[{"provider":"claude","model":"sonnet"}]}}),..Default::default()
        };
        let workers = [
            json!({"provider":"chatgpt","model":"gpt-6.2-sol"}),
            json!({"provider":"claude","model":"sonnet"}),
            json!({"provider":"local","model":"gemma4:e4b"}),
        ];
        let r = Route::new(&job, Profile::job(&job), &workers, &V::Null, &V::Null);
        assert_eq!(r.width, 3);
        assert_eq!(r.parts.len(), 3);
        assert_eq!(
            r.parts
                .iter()
                .map(|p| p["worker"].as_u64().unwrap())
                .collect::<Vec<_>>(),
            [2, 1, 3]
        );
        assert_eq!(r.parts[1]["kind"], "coding");
        assert_eq!(
            Route::new(&job, Profile::job(&job), &workers[..1], &V::Null, &V::Null).limit,
            1
        );
        assert_eq!(
            Profile::classify("Záznamy ve tvaru kód, stav, kusy. Vrať pouze JSON.").role,
            "analysis"
        );
    }
    #[test]
    fn projects_do_not_run_parallel_actions() {
        let j = Job {
            skill: "agent".into(),
            task: "- Oprav kód\n- Uprav testy".into(),
            settings: json!({"multi":true}),
            ..Default::default()
        };
        let r = Route::new(
            &j,
            Profile::job(&j),
            &[json!({}), json!({})],
            &V::Null,
            &V::Null,
        );
        assert_eq!(r.width, 1);
        assert!(!r.direct && r.parts.is_empty());
    }
}

#[test]
fn cross_references_override_parallel_even_with_independent_heading() {
    for second in [
        "Použij výsledek v kroku 1",
        "Z prvního odvoď druhý",
        "Using the output from item 1, translate it",
    ] {
        let job = Job {
            task: format!("Nezávislé úkoly:\n1. Zjisti cenu\n2. {second}"),
            settings: json!({"parallel":true}),
            ..Default::default()
        };
        assert_eq!(Profile::job(&job).width(&job), 1);
        assert!(crate::parallel::parts(&job.task).is_none());
    }
    for task in [
        "Uprav Dockerfile",
        "Oprav kod v PHP",
        "Vytvoř regex",
        "Pomoz s Rustem",
        "PostgreSQL dotaz",
    ] {
        assert_eq!(Profile::classify(task).role, "coding", "{task}");
    }
    assert_eq!(
        Profile::classify("Najdi kritickou cestu").difficulty,
        Difficulty::Hard
    );
}
