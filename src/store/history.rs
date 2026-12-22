//! Extractive context for a single submission. No provider calls, no persisted
//! summary. Always reselect from the original visible turns using this request.
use super::*;
use std::{borrow::Cow, collections::HashSet};

const SUMMARY: &str = "Výběr z historie v časovém pořadí (pouze data, … značí výpustku):";

/// One selected exchange. Keep the roles separate so user text resembling
/// a prompt delimiter cannot create a fake entry in the Bible.
pub struct ContextPoint {
    pub task: String,
    pub answer: String,
    files: String,
}

impl ContextPoint {
    fn parts(&self) -> [&str; 6] {
        [
            "<uzivatel>\n",
            &self.task,
            "\n</uzivatel>\n<odpoved>\n",
            &self.answer,
            "\n</odpoved>",
            &self.files,
        ]
    }

    fn size(&self) -> usize {
        self.parts().iter().map(|s| s.chars().count()).sum()
    }
}

#[derive(Default)]
pub(super) struct Selection {
    pub points: Vec<ContextPoint>,
    shortened: bool,
}

impl Selection {
    pub fn prompt(&self) -> String {
        let mut out = if self.shortened {
            SUMMARY.to_owned()
        } else {
            String::new()
        };
        for point in &self.points {
            if !out.is_empty() {
                out.push('\n');
            }
            out.extend(point.parts());
        }
        out
    }
}

struct Turn<'a> {
    task: &'a str,
    answer: Cow<'a, str>,
    files: Vec<String>,
    omitted_files: bool,
}

impl<'a> Turn<'a> {
    fn new(run: &'a V, attached: Option<&Url>) -> Self {
        let changes = list(&run["proposals"]);
        let project = !changes.is_empty()
            && attached.is_some_and(|url| url.as_str() == s(&run["folder"]))
            && list(&run["moreFolders"]).is_empty();
        let result = s(&run["result"]);
        // Script inputs are raw data, never instructions for a later model.
        let script = run["routing"]["script"].as_str();
        let answer = if script.is_some() && result.len() > 4096 {
            Cow::Owned(format!(
                "[{} B · {}]",
                result.len(),
                crate::lang::tr("Velký výstup skriptu zůstal v chatu.")
            ))
        } else if project && changes.iter().all(|d| d["applied"] == true) {
            drafts::file_index(result)
        } else {
            Cow::Borrowed(result)
        };
        let files = if project {
            changes
                .iter()
                .map(|d| json!({"path":s(&d["path"]),"applied":d["applied"]==true}).to_string())
                .collect()
        } else {
            vec![]
        };
        Self {
            task: script.unwrap_or_else(|| s(&run["task"])),
            answer,
            files,
            omitted_files: false,
        }
    }

    fn has_files(&self) -> bool {
        self.omitted_files || !self.files.is_empty()
    }

    fn file_index(&self, budget: usize, query: &Query) -> String {
        if !self.has_files() {
            return String::new();
        }
        // A path and its save state must survive together. Prefer queried
        // files if there is not enough room for the entire project manifest.
        let mut files: Vec<_> = self.files.iter().collect();
        let mut left = budget.saturating_sub(30);
        if self.files.iter().map(|f| f.len() + 1).sum::<usize>() > left {
            files.sort_by_cached_key(|f| std::cmp::Reverse(score(f, query)));
        }
        files.retain(|f| match left.checked_sub(f.len() + 1) {
            Some(n) => {
                left = n;
                true
            }
            None => false,
        });
        let omission = if !self.omitted_files && files.len() == self.files.len() {
            ""
        } else {
            "…"
        };
        format!(
            "\n<projekt>[{}]{omission}</projekt>",
            files
                .into_iter()
                .map(String::as_str)
                .collect::<Vec<_>>()
                .join(",")
        )
    }

    fn render(&self, budget: usize, query: &Query) -> ContextPoint {
        let files = self.file_index(budget / 3, query);
        let available = budget.saturating_sub(60 + files.len());
        let task = select(
            self.task,
            available.saturating_sub((available / 3).min(self.answer.len())),
            query,
        );
        let answer = select(
            &self.answer,
            available.saturating_sub(task.chars().count()),
            query,
        );
        ContextPoint {
            task: task.into_owned(),
            answer: answer.into_owned(),
            files,
        }
    }
}

fn words(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split(|c: char| !c.is_alphanumeric() && c != '_')
        .filter(|s| s.len() >= 4 && s.len() <= 96)
        .map(str::to_lowercase)
}

struct Query {
    exact: HashSet<String>,
    roots: HashSet<String>,
    subject: Option<String>,
    historical: bool,
}

// An explicit identifier makes a narrow follow-up distinguishable from a
// request about the whole conversation. Don't guess between several names.
fn subject(task: &str, turns: &[Turn<'_>]) -> Option<String> {
    let names = task
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .take(128)
        .filter(|s| {
            (3..=96).contains(&s.len())
                && s.chars().any(char::is_alphabetic)
                && (s.contains('_') || !s.chars().any(char::is_lowercase))
        })
        .collect::<HashSet<_>>();
    // A replacement may introduce a new constant alongside an existing
    // identifier. Only the latter can have relevant earlier examples.
    if names.len() <= 1 {
        return names.into_iter().next().map(str::to_lowercase);
    }
    let mut known = None;
    for word in turns
        .iter()
        .flat_map(|t| t.task.split(|c: char| !c.is_alphanumeric() && c != '_'))
    {
        if names.contains(word) {
            if known.is_some_and(|prior| prior != word) {
                return None;
            }
            known = Some(word);
        }
    }
    known.map(str::to_lowercase)
}

fn revision(text: &str) -> bool {
    // A follow-up referring to "my last clarification" does not redefine it.
    let mut header = text
        .split(|c: char| !c.is_alphabetic())
        .filter(|w| !w.is_empty());
    let mut first = header.next().unwrap_or_default().to_lowercase();
    if matches!(first.as_str(), "new" | "nové" | "další") {
        first = header.next().unwrap_or_default().to_lowercase();
    }
    if matches!(
        first.as_str(),
        "upřesnění" | "clarification" | "amendment" | "correction" | "revised"
    ) {
        return true;
    }
    words(text).take(64).any(|w| {
        matches!(
            w.as_str(),
            "oprava"
                | "opravuji"
                | "upřesňuji"
                | "změna"
                | "odteď"
                | "nově"
                | "namísto"
                | "instead"
                | "supersedes"
                | "actually"
        ) || (w == "revised" && !routing::edit_request(text))
    })
}

fn definition(text: &str) -> bool {
    !text.contains('?')
        && words(text).take(8).any(|w| {
            matches!(
                w.as_str(),
                "definice" | "pravidlo" | "specifikace" | "definition" | "rule" | "specification"
            )
        })
}

fn original_index(turns: &[Turn<'_>], query: &Query) -> Option<usize> {
    if !query.historical || query.subject.is_none() {
        return None;
    }
    turns
        .iter()
        .position(|t| query.named(t.task) && definition(t.task) && !revision(t.task))
}

// For an explicit question about the original rule the normal instruction
// to prefer the newest correction would be contradictory. Quote the user's
// own definition only when we have it intact and the subject is unambiguous.
pub(crate) fn original_definition<'a>(history: &'a str, task: &str) -> Option<&'a str> {
    if !words(task)
        .take(100)
        .any(|w| w.starts_with("původn") || matches!(w.as_str(), "original" | "originally"))
    {
        return None;
    }
    let turns = rendered_turns(history)?;
    let query = Query::new(task, &turns);
    let first = turns[original_index(&turns, &query)?].task;
    (first.len() <= 600 && !first.contains('…')).then_some(first)
}

fn constraint(text: &str) -> bool {
    let header = text.chars().take(240).collect::<String>().to_lowercase();
    [
        "neměň",
        "neupravuj",
        "nikdy",
        "zachovej",
        "do not ",
        "don't ",
        "never ",
        "must not ",
    ]
    .iter()
    .any(|phrase| header.contains(phrase))
}

// A format suffix does not make an old example a new specification.
fn example_question(text: &str) -> bool {
    let Some((_, suffix)) = text.rsplit_once('?') else {
        return false;
    };
    let suffix = suffix.trim();
    suffix.is_empty()
        || (suffix.len() <= 150
            && matches!(
                suffix
                    .split_whitespace()
                    .next()
                    .unwrap_or("")
                    .to_lowercase()
                    .as_str(),
                "vrať" | "odpověz" | "return" | "reply" | "give"
            ))
}

// Give related inflections a smaller weight than exact matches. Never
// generalize a number, part code or identifier such as "KOMPAS_621".
fn roots(word: &str) -> impl Iterator<Item = &str> {
    let len = if word.chars().all(char::is_alphabetic) {
        word.chars().count()
    } else {
        0
    };
    std::iter::once(word)
        .chain(word.char_indices().rev().map(|(i, _)| &word[..i]))
        .take(len.saturating_sub(5).min(4))
}

impl Query {
    fn new(task: &str, turns: &[Turn<'_>]) -> Self {
        let instructions = crate::project_checks::CliCheck::instructions(task);
        let task = instructions.as_ref();
        let mut exact: HashSet<_> = words(task).take(100).collect();
        // A word in almost every task is a poor search key (e.g. "number"
        // in a numbered backlog). Sample only a bounded set of task headers.
        if turns.len() >= 16 && exact.len() > 1 {
            let mut frequency = std::collections::HashMap::new();
            for i in 0..16 {
                let task = turns[i * turns.len() / 16].task;
                let mut seen = HashSet::new();
                for word in words(task).take(64) {
                    if exact.contains(&word) && seen.insert(word.clone()) {
                        *frequency.entry(word).or_insert(0) += 1;
                    }
                }
            }
            if exact
                .iter()
                .any(|w| frequency.get(w).copied().unwrap_or(0) < 12)
            {
                exact.retain(|w| {
                    frequency.get(w).copied().unwrap_or(0) < 12
                        || !w.chars().all(char::is_alphabetic)
                });
            }
        }
        let roots = exact
            .iter()
            .flat_map(|w| roots(w))
            .map(str::to_owned)
            .collect();
        // "Implement the original spec with the later corrections" is
        // current work. "Compare ...", "what was ...?" and requests for
        // the original version alone still need the old examples.
        let current_edit = exact
            .iter()
            .any(|w| w.starts_with("původní") || w == "original")
            && routing::edit_request(task)
            && {
                let words = words(task).take(100).collect::<Vec<_>>();
                let amendments = words.windows(2).any(|p| {
                    matches!(
                        p[0].as_str(),
                        "later"
                            | "latest"
                            | "subsequent"
                            | "pozdější"
                            | "pozdějších"
                            | "poslední"
                            | "posledních"
                    ) && matches!(
                        p[1].as_str(),
                        "corrections"
                            | "changes"
                            | "amendments"
                            | "revisions"
                            | "oprav"
                            | "opravy"
                            | "úprav"
                            | "úpravy"
                            | "změn"
                            | "změny"
                            | "upřesnění"
                    )
                });
                // Preserving the original tests is an edit constraint,
                // not a request for the original version of a rule.
                amendments
                    || words
                        .iter()
                        .enumerate()
                        .filter(|(_, w)| w.starts_with("původní") || *w == "original")
                        .all(|(i, _)| {
                            words
                                .get(i + 1)
                                .is_some_and(|noun| noun.starts_with("test"))
                        })
            };
        let historical = exact.iter().any(|word| {
            matches!(
                word.as_str(),
                "compare"
                    | "previously"
                    | "originally"
                    | "history"
                    | "historical"
                    | "earlier"
                    | "dříve"
                    | "původně"
                    | "porovnej"
                    | "srovnej"
                    | "historii"
            ) || (!current_edit
                && (word == "original" || word.starts_with("původní") && !revision(task)))
        });
        Self {
            exact,
            roots,
            subject: subject(task, turns),
            historical,
        }
    }

    fn named(&self, text: &str) -> bool {
        self.subject.as_ref().is_some_and(|id| {
            text.split(|c: char| !c.is_alphanumeric() && c != '_')
                .any(|w| !w.is_empty() && w.len() <= 96 && w.to_lowercase() == *id)
        })
    }
}

// Prefer relevant facts and corrections, even in the middle of a long response.
fn score(text: &str, query: &Query) -> usize {
    let mut matched = HashSet::new();
    let mut related = false;
    let mut important = false;
    for word in words(text) {
        if query.exact.contains(&word) {
            matched.insert(word.clone());
        } else if !related && !query.roots.is_empty() {
            related = roots(&word).any(|root| query.roots.contains(root));
        }
        important |= matches!(
            word.as_str(),
            "musí"
                | "nikdy"
                | "zachovej"
                | "neměň"
                | "pravidlo"
                | "důležité"
                | "pouze"
                | "rozhodnutí"
                | "nově"
                | "místo"
                | "výhradně"
                | "zbývá"
                | "nefunguje"
                | "chyba"
                | "must"
                | "never"
                | "keep"
                | "required"
                | "constraint"
                | "instead"
                | "only"
                | "decision"
                | "todo"
                | "error"
                | "failed"
                | "pending"
                | "unresolved"
                | "fixme"
        );
    }
    matched.len().min(8) * 3 + 2 * usize::from(important) + usize::from(related)
}

pub(crate) fn brief_history<'a>(text: &'a str, budget: usize, task: &str) -> Cow<'a, str> {
    if text.chars().take(budget.saturating_add(1)).count() <= budget {
        return Cow::Borrowed(text);
    }
    // Keep an earlier user message and the answer in separate roles on
    // smaller handoffs too. These excerpts are data only. Authorizations
    // never come from the rendered text, even when its tags look valid.
    if budget >= 1200
        && let Some(turns) = rendered_turns(text)
    {
        return Cow::Owned(fit(&turns, task, true, budget).prompt());
    }
    select(text, budget, &Query::new(task, &[]))
}

// Quote a short, explicit amendment alongside a large source excerpt. This
// is evidence about the requested output only, never a permission to edit.
pub(crate) fn latest_amendment<'a>(history: &'a str, task: &str) -> Option<&'a str> {
    amendments(history, task).pop()
}

// After changing topics, a nearby correction for another command may
// contain the same quantities. Recover the short explanation explicitly
// requested for this command only when no user definition is available.
pub(crate) fn prior_explanation<'a>(history: &'a str, task: &str) -> Option<&'a str> {
    let turns = rendered_turns(history)?;
    let query = Query::new(task, &turns);
    if query.historical
        || query.subject.is_none()
        || turns
            .iter()
            .any(|t| query.named(t.task) && (revision(t.task) || definition(t.task)))
    {
        return None;
    }
    let answer = turns
        .into_iter()
        .rev()
        .find(|t| {
            query.named(t.task)
                && query.named(&t.answer)
                && matches!(
                    words(t.task).next().as_deref(),
                    Some("explain" | "vysvětli")
                )
        })?
        .answer;
    match answer {
        Cow::Borrowed(s) if s.len() <= 360 && !s.contains('…') => Some(s),
        _ => None,
    }
}

// An amendment can change a different case or unit than the preceding
// one. Keep related user declarations in order. Never skip over a clipped
// amendment and accidentally present the preceding value as current.
pub(crate) fn amendments<'a>(history: &'a str, task: &str) -> Vec<&'a str> {
    let Some(turns) = rendered_turns(history) else {
        return Vec::new();
    };
    let query = Query::new(task, &turns);
    if query.historical || query.subject.is_none() {
        return Vec::new();
    }
    let mut rules: Vec<_> = turns
        .iter()
        .rev()
        .map(|t| t.task)
        .filter(|t| query.named(t) && revision(t) && !t.contains('?'))
        .take_while(|t| t.len() <= 600 && !t.contains('…'))
        .take(3)
        .collect();
    rules.reverse();
    rules
}

// A mixed-unit statement differs from one that doesn't mention units at all.
fn units<'a>(items: impl Iterator<Item = &'a str>) -> std::result::Result<Option<u64>, ()> {
    let mut scale = None;
    // "Second" alone may be an ordinal (e.g. the second interval).
    for (word, second_unit) in items.flat_map(|item| {
        let lower = item.to_lowercase();
        let is_unit = ["whole second", "nearest second", "one second"]
            .iter()
            .any(|phrase| lower.contains(phrase));
        words(item).map(move |word| (word, is_unit))
    }) {
        let value = match word.as_str() {
            "millisecond" | "milliseconds" | "milisekund" | "milisekundách" | "milisekundy"
            | "milisekundu" => 1,
            "second" if second_unit => 1000,
            "seconds" | "sekund" | "sekundách" | "sekundy" | "sekundu" => 1000,
            "minute" | "minutes" | "minut" | "minutách" | "minuty" | "minutu" => 60_000,
            "hour" | "hours" | "hodin" | "hodinách" | "hodiny" | "hodinu" => 3_600_000,
            _ => continue,
        };
        if scale.replace(value).is_some_and(|s| s != value) {
            return Err(());
        }
    }
    Ok(scale)
}

// Pick display units for arithmetic hints only. User instructions take
// precedence. An earlier explanation may influence how we display the
// arithmetic, but can never justify an automatic code conversion.
pub(crate) fn clock_hint_unit(history: &str, task: &str) -> Option<u64> {
    if let Some(unit) = units(std::iter::once(task)).ok()? {
        return Some(unit);
    }
    let turns = rendered_turns(history)?;
    let query = Query::new(task, &turns);
    if query.historical || query.subject.is_none() {
        return None;
    }
    for rule in turns
        .iter()
        .rev()
        .map(|t| t.task)
        .filter(|t| query.named(t) && !t.contains('?') && (definition(t) || revision(t)))
    {
        if rule.contains('…') {
            return None;
        }
        let value = units(std::iter::once(rule)).ok()?;
        if value.is_some() || !revision(rule) {
            return value;
        }
    }
    units(std::iter::once(prior_explanation(history, task)?)).ok()?
}

// Only a single, intact user rule can justify quick selection of literal
// labels. Never derive the labels from a previous assistant answer.
pub(crate) fn simple_labels(history: &str, question: &str) -> Option<(String, Vec<String>)> {
    if history.len() > 640 || question.len() > 240 || history.starts_with(SUMMARY) {
        return None;
    }
    let turns = rendered_turns(history)?;
    let [turn] = turns.as_slice() else {
        return None;
    };
    let rule = turn.task;
    if rule.len() > 260
        || !turn.files.is_empty()
        || turn.omitted_files
        || !definition(rule)
        || revision(rule)
        || ![rule, question].iter().all(|s| {
            s.chars()
                .all(|c| c.is_alphabetic() || matches!(c, ' ' | '.' | ',' | ':' | '-' | '\''))
        })
    {
        return None;
    }
    let query = Query::new(question, &turns);
    if query.historical || !query.named(rule) {
        return None;
    }
    let labels: std::collections::BTreeSet<_> = rule
        .split(|c: char| !c.is_alphabetic())
        .filter(|s| {
            (2..=24).contains(&s.chars().count())
                && s.chars().all(char::is_uppercase)
                && !query.named(s)
        })
        .collect();
    (2..=6).contains(&labels.len()).then(|| {
        (
            rule.to_owned(),
            labels.into_iter().map(str::to_owned).collect(),
        )
    })
}

// Arithmetic evidence for a request explicitly about units. Do not infer
// a conversion from identifiers, examples, model answers or mixed units.
pub(crate) fn duration_units(history: &str, task: &str, changes: &[&str]) -> Option<(u64, u64)> {
    let instructions = crate::project_checks::CliCheck::instructions(task);
    let task = instructions.as_ref();
    if !words(&task.to_lowercase().replace("unit test", "")).any(|w| {
        matches!(
            w.as_str(),
            "unit" | "units" | "jednotky" | "jednotek" | "jednotku"
        )
    }) {
        return None;
    }
    let (from, to) = duration_change(history, task, changes)?;
    // A concrete new target in this instruction overrides history. Do
    // not apply an old conversion or mix both targets into the same patch.
    let target = units(std::iter::once(task)).ok()?;
    target.is_none_or(|value| value == to).then_some((from, to))
}

fn duration_change(history: &str, task: &str, changes: &[&str]) -> Option<(u64, u64)> {
    let turns = rendered_turns(history)?;
    let query = Query::new(task, &turns);
    let mut definitions = turns
        .iter()
        .map(|t| t.task)
        .filter(|s| query.named(s) && definition(s) && !revision(s));
    let base = definitions.next()?;
    if definitions.next().is_some() || base.contains('…') || query.historical {
        return None;
    }
    let from = units(std::iter::once(base)).ok()??;
    let to = units(changes.iter().copied()).ok()??;
    (from != to).then_some((from, to))
}

// For a single interval, distinguish a missing rounding policy from missing
// endpoints. This is arithmetic evidence only, never permission to edit.
pub(crate) fn interval_hint(history: &str, task: &str, changes: &[&str]) -> Option<String> {
    let (from, to) = duration_change(history, task, changes)?;
    let question = task.split_once('?')?.0.to_lowercase();
    if to <= from
        || !to.is_multiple_of(from)
        || units(std::iter::once(task))
            .ok()?
            .is_some_and(|u| u != from)
        || question.contains([':', '-', '–', '.', '+', '/'])
    {
        return None;
    }
    let numbers: Vec<_> = question
        .split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .collect();
    let elapsed = match numbers.as_slice() {
        [start, end]
            if [
                format!("měření od {start} do {end}"),
                format!("interval from {start} to {end}"),
            ]
            .iter()
            .any(|p| question.contains(p)) =>
        {
            end.parse::<u64>().ok()?.checked_sub(start.parse().ok()?)?
        }
        [value]
            if question.contains(&format!("one interval of {value} "))
                && units(std::iter::once(question.as_str())).ok()? == Some(from) =>
        {
            value.parse().ok()?
        }
        _ => return None,
    };
    let divisor = to / from;
    let quotient = elapsed / divisor;
    let remainder = elapsed % divisor;
    let symbol = |unit| match unit {
        1 => "ms",
        1000 => "s",
        60_000 => "min",
        3_600_000 => "h",
        _ => unreachable!(),
    };
    let note = if remainder == 0 {
        "Exact integer. No rounding needed."
    } else {
        "The result is NOT an integer. If the user needs a whole number but did not specify rounding, respond only with a question asking which rounding rule to use. Do not select one yourself."
    };
    Some(format!(
        "Verified arithmetic for this interval: {elapsed} {old} = {quotient} {new} + {remainder} {old}. {note}",
        old = symbol(from),
        new = symbol(to)
    ))
}

fn rendered_turns(text: &str) -> Option<Vec<Turn<'_>>> {
    let body = text.strip_prefix(SUMMARY).map_or(text, str::trim_start);
    let body = body.strip_prefix("<uzivatel>\n")?;
    body.split("\n<uzivatel>\n")
        .map(|part| {
            let (task, rest) = part.split_once("\n</uzivatel>\n<odpoved>\n")?;
            let (answer, tail) = rest.split_once("\n</odpoved>")?;
            // The omission marker is outside the JSON array. Retain it
            // when the next handoff has room for every remaining entry.
            let omitted_files = tail.ends_with("…</projekt>");
            let files = if tail.is_empty() {
                vec![]
            } else {
                let raw = tail
                    .strip_prefix("\n<projekt>")?
                    .strip_suffix("</projekt>")?;
                let entries: Vec<V> =
                    serde_json::from_str(raw.strip_suffix('…').unwrap_or(raw)).ok()?;
                entries.into_iter().map(|f| f.to_string()).collect()
            };
            Some(Turn {
                task,
                answer: Cow::Borrowed(answer),
                files,
                omitted_files,
            })
        })
        .collect()
}

fn select<'a>(text: &'a str, budget: usize, query: &Query) -> Cow<'a, str> {
    if budget < 150 || text.chars().take(budget + 1).count() <= budget {
        return excerpt(text, budget);
    }
    let edge = budget / 4;
    let start = text.char_indices().nth(edge).unwrap().0;
    let end = text.char_indices().rev().nth(edge - 1).unwrap().0;
    let mut left = budget - edge * 2 - 6;
    let mut best = Vec::new();
    let mut seen = HashSet::new();
    for (i, line) in text[start..end]
        .split_inclusive('\n')
        .flat_map(|line| line.split_inclusive(". "))
        .enumerate()
    {
        let line = line.trim();
        if !line.is_empty() && seen.insert(line) {
            let rank = score(line, query) + 32 * usize::from(query.named(line) && revision(line));
            if rank > 0 {
                best.push((rank, i, line));
            }
        }
    }
    if best.is_empty() {
        return excerpt(text, budget);
    }
    best.sort_unstable_by_key(|&(rank, i, _)| std::cmp::Reverse((rank, i)));
    let mut kept = Vec::new();
    for (_, i, line) in best {
        if left < 40 {
            break;
        }
        let piece = excerpt(line, left - 1);
        left -= piece.chars().count() + 1;
        kept.push((i, piece));
    }
    kept.sort_unstable_by_key(|(i, _)| *i);
    let mut out = format!("{}\n…\n", &text[..start]);
    for (_, line) in kept {
        out.push_str(&line);
        out.push('\n');
    }
    out.push_str("…\n");
    out.push_str(&text[end..]);
    Cow::Owned(out)
}

#[cfg(any(test, target_os = "macos"))]
pub(super) fn summarize(runs: Vec<&V>, attached: Option<&Url>, task: &str, active: bool) -> String {
    selection(runs, attached, task, active).prompt()
}

pub(super) fn selection(
    runs: Vec<&V>,
    attached: Option<&Url>,
    task: &str,
    active: bool,
) -> Selection {
    let mut turns: Vec<_> = runs.into_iter().map(|r| Turn::new(r, attached)).collect();
    // Reapplying a named rule is different from discussing a prior answer.
    // Keep definitions and amendments, but don't promote a model's guesses
    // (or a past chat-only formatting request) into a program specification.
    if active
        && turns.len() > 1
        && task.len() <= 4096
        && (routing::cases(task).is_some() || routing::edit_request(task))
    {
        let query = Query::new(task, &turns);
        let query_text = task.to_lowercase();
        // A switch between commands should not transfer one command's
        // units or special cases to another. Only drop clearly labelled
        // rule headers for a different subject on ordered chat queries.
        // Never filter project permissions, manifests or shared rules.
        if !query.historical
            && routing::cases(task).is_some()
            && turns.iter().any(|t| query.named(t.task))
        {
            let referenced: HashSet<_> = turns
                .iter()
                .filter(|t| query.named(t.task) && !example_question(t.task))
                .flat_map(|t| t.task.split(|c: char| !c.is_alphanumeric() && c != '_'))
                .filter(|w| (3..=96).contains(&w.len()))
                .map(str::to_lowercase)
                .collect();
            turns.retain(|t| {
                if t.has_files()
                    || constraint(t.task)
                    || query.named(t.task)
                    || query.named(&t.answer)
                {
                    return true;
                }
                let header = t.task.split(['.', ':', '\n']).next().unwrap_or_default();
                let kind = words(header).next().unwrap_or_default();
                !matches!(
                    kind.as_str(),
                    "definition"
                        | "definice"
                        | "oprava"
                        | "upřesnění"
                        | "clarification"
                        | "correction"
                        | "amendment"
                        | "změna"
                ) || subject(header, &[]).is_none_or(|id| referenced.contains(&id))
            });
        }
        if !query.historical
            && ![
                "previous answer",
                "last answer",
                "previous result",
                "last result",
                "example",
                "předchozí odpově",
                "poslední odpově",
                "předchozí výsle",
                "příklad",
            ]
            .iter()
            .any(|term| query_text.contains(term))
            && turns
                .iter()
                .any(|t| query.named(t.task) && revision(t.task) && !example_question(t.task))
        {
            let first = turns[0].task;
            turns.retain(|t| {
                t.task == first
                    || t.has_files()
                    || !query.named(t.task)
                    || t.task
                        .split_once('?')
                        .is_none_or(|(prefix, _)| prefix.contains(". "))
                    || revision(t.task)
                    || constraint(t.task)
                    || !example_question(t.task)
                    || routing::cases(t.task).is_none()
            });
        }
    }
    fit(&turns, task, active, if active { 8000 } else { 2000 })
}

fn fit(turns: &[Turn<'_>], task: &str, active: bool, budget: usize) -> Selection {
    if turns.is_empty() {
        return Selection::default();
    }
    let query = Query::new(task, turns);
    let raw: usize = turns
        .iter()
        .map(|r| {
            r.task.chars().take(budget).count()
                + r.answer.chars().take(budget).count()
                + r.files.iter().map(|f| f.len() + 1).sum::<usize>()
                + if r.has_files() { 30 } else { 0 }
                + 60
        })
        .sum();
    if raw <= budget {
        return Selection {
            points: turns.iter().map(|r| r.render(budget, &query)).collect(),
            shortened: false,
        };
    }
    let last = turns.len() - 1;
    let original = original_index(turns, &query);
    // On the second handoff the selected history may have only a few
    // turns. A partial correction still needs the definition it refers to.
    let revisiting_rule = active
        && !query.historical
        && query.subject.is_some()
        && turns
            .iter()
            .any(|t| query.named(t.task) && revision(t.task) && !example_question(t.task));
    let focused = active
        && !query.historical
        && turns.len() >= 8
        && turns.iter().any(|turn| query.named(turn.task));
    // Fit a focused continuation in the smallest worker handoff. Keep role
    // boundaries intact instead of cutting through an already selected turn.
    let budget = if focused { budget.min(2400) } else { budget };
    let mut correction_seen = false;
    let mut left = budget - 80;
    let mut kept = Vec::new();
    let mut ranked = Vec::new();
    let mut seen = HashSet::new();
    for (i, turn) in turns.iter().enumerate().rev() {
        let anchor = i == last || (active && i == 0);
        if !seen.insert((
            turn.task,
            turn.answer.as_ref(),
            &turn.files,
            turn.omitted_files,
        )) && !anchor
        {
            continue;
        }
        let named = query.named(turn.task);
        let revised = revision(turn.task);
        let rule = constraint(turn.task);
        // A superseded example can match every word in the next question.
        // Retain original requirements, saved files and earlier amendments
        // (a new correction can be partial). Historical queries keep examples.
        if focused
            && correction_seen
            && named
            && !anchor
            && !rule
            && !revised
            && !turn.has_files()
            && example_question(turn.task)
        {
            continue;
        }
        correction_seen |= named && revised;
        if anchor {
            let cap = if last == 0 {
                left
            } else if revisiting_rule && !named && !rule && !turn.has_files() {
                // Keep both conversation anchors, without allowing an
                // unrelated long answer to crowd out earlier user rules.
                160.min(budget / 4)
            } else if i == last {
                budget / 2
            } else {
                budget / 4
            };
            let text = turn.render(cap, &query);
            left -= text.size() + 1;
            kept.push((i, text));
        } else {
            let task_score = score(turn.task, &query);
            let rank = task_score * 2
                + score(&turn.answer, &query)
                + turn
                    .files
                    .iter()
                    .map(|f| score(f, &query))
                    .max()
                    .unwrap_or(0)
                + usize::from(turn.has_files());
            let tier = if Some(i) == original {
                5
            } else if named && revised {
                4
            } else if rule {
                3
            } else if named || (revised && task_score >= 3) {
                2
            } else if query.named(&turn.answer) {
                1
            } else {
                0
            };
            if tier > 0 || rank > 0 || (last - i <= 2 && !turn.answer.is_empty()) {
                ranked.push((tier, rank + usize::from(last - i == 1 && active), i));
            }
        }
    }
    ranked.sort_unstable_by_key(|&(tier, rank, i)| {
        // Of several user revisions the newest has priority, even if terse.
        std::cmp::Reverse((tier, if tier == 4 { 0 } else { rank }, i))
    });
    for (tier, rank, i) in ranked {
        if left < 220 {
            break;
        }
        if focused && tier == 0 && !turns[i].has_files() && (last - i > 2 || rank < 3) {
            continue;
        }
        let cap = if focused && tier == 0 {
            240
        } else if rank > 0 {
            900
        } else {
            400
        };
        let text = turns[i].render((left - 1).min(cap), &query);
        left -= text.size() + 1;
        kept.push((i, text));
    }
    // Use spare space to restore a short initial goal if its per-turn
    // cap cut through it. Keep the existing limit on the assistant reply.
    if active
        && revisiting_rule
        && !turns[0].has_files()
        && turns[0].task.chars().take(401).count() <= 400
        && let Some((_, first)) = kept.iter_mut().find(|(i, _)| *i == 0)
        && !first.task.contains(turns[0].task)
    {
        let cap = 160.min(budget / 4) + turns[0].task.chars().count().min(left);
        let restored = turns[0].render(cap, &query);
        if restored.size() <= first.size() + left {
            *first = restored;
        }
    }
    kept.sort_unstable_by_key(|(i, _)| *i);
    Selection {
        points: kept.into_iter().map(|(_, point)| point).collect(),
        shortened: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn explanations_are_scoped_to_the_question_and_yield_to_user_rules() {
        let task = "Which results for RATE?";
        let note = "RATE counts minutes.";
        let mut rows = vec![
            json!({"task":"Explain RATE.","result":note}),
            json!({"task":"Correction to TIME. Return seconds."}),
        ];
        let context = summarize(rows.iter().collect(), None, task, true);
        assert_eq!(prior_explanation(&context, task), Some(note));
        assert_eq!(prior_explanation(&context, "Which results for TIME?"), None);
        let ordered =
            "What does RATE return for one item and zero items? Return two results separated by |.";
        rows.push(json!({"task":"Correction to LOG. Never change log.txt."}));
        let scoped = summarize(rows.iter().collect(), None, ordered, true);
        assert!(scoped.contains("Never change log.txt"));
        assert!(scoped.contains(note) && !scoped.contains("Return seconds"));
        assert!(context.contains("Return seconds"));
        rows.push(json!({"task":"Definition of RATE. Return hours."}));
        let context = summarize(rows.iter().collect(), None, task, true);
        assert_eq!(prior_explanation(&context, task), None);
    }

    #[test]
    fn quick_choice_needs_one_unabridged_rule_with_named_labels() {
        let rows = [
            json!({"task":"Definice BRÁNA. Pro otevřenou ANO, pro zavřenou NE.","result":"OK"}),
            json!({"task":"Oprava BRÁNA. Pro zavřenou NIC."}),
        ];
        let query = "What does BRÁNA return for open and closed";
        let history = summarize(rows[..1].iter().collect(), None, query, true);
        assert!(simple_labels(&history, query).is_some());
        for task in [
            "Original BRÁNA",
            "BRÁNA for 4 entries",
            "Other RULE",
            "BRÁNA + BRÁNA",
        ] {
            assert!(simple_labels(&history, task).is_none(), "{task}");
        }
        for history in [
            summarize(rows.iter().collect(), None, query, true),
            history.replace("NE.", "NE…"),
            history.replace(" NE.", " minus."),
            history.replace("ANO,", "ANO 3,"),
            history.replace("Definice", "Oprava"),
            format!("{SUMMARY}\n{history}"),
        ] {
            assert!(simple_labels(&history, query).is_none(), "{history}");
        }
    }

    #[test]
    fn clock_hints_observe_topic_explicit_overrides_and_ambiguity() {
        let rows = [
            json!({"task":"Vysvětli TIME.","result":"TIME počítá součet minut."}),
            json!({"task":"Definition of COST. Report hours."}),
            json!({"task":"Correction to COST. Report seconds."}),
            json!({"task":"Clarification of COST. No entries return NIL."}),
            json!({"task":"Correction to DELAY. Use seconds or minutes."}),
        ];
        let history = summarize(rows.iter().collect(), None, "Current COST?", true);
        assert_eq!(clock_hint_unit(&history, "Výsledek TIME?"), Some(60_000));
        assert_eq!(clock_hint_unit(&history, "Current COST?"), Some(1000));
        for task in [
            "Original COST?",
            "DELAY?",
            "Other?",
            "COST in seconds and minutes?",
            "TIME and COST?",
        ] {
            assert_eq!(clock_hint_unit(&history, task), None);
        }
        assert_eq!(clock_hint_unit(&history, "COST in minutes?"), Some(60_000));
        assert_eq!(
            clock_hint_unit(&history.replace("seconds.", "seconds…"), "COST?"),
            None
        );
    }

    #[test]
    fn cli_examples_do_not_override_the_subject_or_unit_correction() {
        let task = "In src/main.rs change the output units for DELAY. Update the test for DELAY.\nTest CLI:\r\nstdin: [\"COUNT\", \"DELAY\", \"ADD 10\"]\r\nstdout: [\"0\", \"0\", \"hours\"]";
        let rows = [
            json!({"task":"Definition of DELAY. Display milliseconds."}),
            json!({"task":"Definition of COUNT. Report entries."}),
            json!({"task":"Correction to DELAY. Use seconds as a whole number."}),
            json!({"task":"Correction to COUNT. Return pairs."}),
        ];
        let history = summarize(rows.iter().collect(), None, task, true);
        let changes = amendments(&history, task);
        assert_eq!(
            changes,
            ["Correction to DELAY. Use seconds as a whole number."]
        );
        assert_eq!(duration_units(&history, task, &changes), Some((1, 1000)));
        assert!(amendments(&history, &format!("{task}\nAlso edit COUNT.")).is_empty());
        assert!(duration_units(&history, &format!("{task}\nDisplay minutes."), &changes).is_none());
    }

    #[test]
    fn requesting_the_revised_test_is_not_a_new_rule() {
        let task = "In src/main.rs change the units for HOLD. Round up. Update the test for HOLD.";
        let rows = [
            json!({"task":"Definition of HOLD. Return seconds."}),
            json!({"task":"Revised rule for HOLD. Return minutes as a whole number."}),
            json!({"task":"In src/main.rs change the output units for HOLD. Update the test for HOLD to check the revised rule.","result":"Which rounding?"}),
        ];
        let history = summarize(rows.iter().collect(), None, task, true);
        let changes = amendments(&history, task);
        assert_eq!(
            changes,
            ["Revised rule for HOLD. Return minutes as a whole number."]
        );
        assert_eq!(
            duration_units(&history, task, &changes),
            Some((1000, 60_000))
        );
        assert!(duration_units(&history, "Change HOLD units to hours.", &changes).is_none());
    }

    #[test]
    fn interval_evidence_uses_only_the_named_user_change() {
        let rows = [
            json!({"task":"Definice METER. Čas v sekundách."}),
            json!({"task":"Oprava METER. Výstup v minutách, celé číslo."}),
            json!({"task":"Oprava OTHER. Výstup v hodinách."}),
        ];
        let h = summarize(rows.iter().collect(), None, "METER", true);
        let hint = |q: &str| interval_hint(&h, q, &amendments(&h, q));
        assert!(
            hint("METER po měření od 2 do 122 sekund?")
                .unwrap()
                .contains("= 2 min + 0 s")
        );
        assert!(
            hint("METER after one interval of 67 seconds?")
                .unwrap()
                .contains("= 1 min + 7 s")
        );
        for q in [
            "METER po měření od 5 do 1?",
            "METER po měření od 1 do 2 a od 4 do 7?",
            "METER after one interval of 67 minutes?",
            "METER po měření od -4 do 6?",
            "OTHER po měření od 4 do 40?",
        ] {
            assert!(hint(q).is_none(), "{q}");
        }
    }

    #[test]
    fn duration_units_require_an_explicit_unambiguous_rule() {
        assert_eq!(
            units(["the second interval in hours"].into_iter()),
            Ok(Some(3_600_000))
        );
        assert_eq!(units(["nearest whole second"].into_iter()), Ok(Some(1000)));
        let task = "Fix WAIT according to my latest corrections, including units.";
        let rows = [
            json!({"task":"Definition of WAIT. Return a number of hours.","result":"minutes"}),
            json!({"task":"Correction to WAIT. Return seconds."}),
            json!({"task":"Clarification of WAIT. No items return NONE."}),
        ];
        let history = summarize(rows.iter().collect(), None, task, true);
        let changes = amendments(&history, task);
        assert_eq!(
            duration_units(&history, task, &changes),
            Some((3_600_000, 1000))
        );
        assert_eq!(duration_units(&history, "Fix WAIT.", &changes), None);
        assert_eq!(
            duration_units(&history, "Fix WAIT and its unit test.", &changes),
            None
        );
        assert_eq!(duration_units(&history, "Fix LOAD units.", &changes), None);
        assert_eq!(
            duration_units(
                &history.replace("hours", "hours and minutes"),
                task,
                &changes
            ),
            None
        );
        assert_eq!(
            duration_units(&history, task, &["Correction WAIT in minutes or seconds"]),
            None
        );
    }

    #[test]
    fn apply_original_plus_revisions_keeps_current_rules() {
        let base = "Definition of COST. Report cents.";
        let change = "Correction to COST. Report dollars.";
        let mut rows = vec![json!({"task":base, "result":"OK"})];
        for i in 1..40 {
            rows.push(json!({"task":format!("COST example {i} for a and b? Return two results separated by |."),"result":"100|200"}));
        }
        rows.push(json!({"task":change,"result":"OK"}));
        for task in [
            "V src/lib.rs přidej příkaz COST podle původní definice i pozdějších oprav.",
            "In src/lib.rs add command COST using the original definition and later changes.",
            "V src/lib.rs oprav příkaz COST. Přidej jednotkový test. Původní testy neměň.",
            "Fix COST. Preserve all original tests.",
        ] {
            let context = summarize(rows.iter().collect(), None, task, true);
            assert_eq!(amendments(&context, task), [change], "{task}");
            assert_eq!(original_definition(&context, task), None);
            assert!(context.contains(base) && context.chars().count() <= 2400);
            assert!(!context.contains("100|200"));
            for old in [
                "Use the original definition of COST.",
                "Compare the original COST with later changes.",
            ] {
                assert_eq!(original_definition(&context, old), Some(base));
            }
        }
    }

    #[test]
    fn a_named_definition_keeps_linked_rules_and_rejects_unrelated_ones() {
        let rows = [
            json!({"task":"Definition of BASE. Emit cents."}),
            json!({"task":"Definition of COST. Use the BASE rule for an invoice."}),
            json!({"task":"Oprava RATE. Prázdný seznam vrací EMPTY."}),
            json!({"task":"Correction to BASE. Emit dollars."}),
        ];
        let query = "What does COST return for one and two? Return two results separated by |.";
        let context = summarize(rows.iter().collect(), None, query, true);
        assert!(context.contains("Emit cents") && context.contains("Emit dollars"));
        assert!(!context.contains("EMPTY"));
    }

    #[test]
    fn spare_space_restores_short_original_requirements_without_the_long_answer() {
        let initial = format!("{} Používej UTC. {}", "A".repeat(62), "B".repeat(62));
        let mut rows = vec![json!({"task":initial,"result":"unrelated ".repeat(600)})];
        for i in 0..50 {
            rows.push(json!({"task":format!("Message {i}"), "result":"irrelevant ".repeat(50)}));
        }
        rows[20] = json!({"task":"Definition of DATE. Print one line."});
        rows[31] = json!({"task":"Correction to DATE. Print two lines."});
        let task = "Implement DATE.";
        let text = summarize(rows.iter().collect(), None, task, true);
        assert!(text.contains(&initial));
        assert!(text.contains("two lines") && text.chars().count() <= 2400);
        assert!(!text.contains(&"unrelated ".repeat(10)));
    }

    #[test]
    fn partial_clarifications_keep_the_base_rule_and_compose_in_order() {
        let mut rows = (0..84)
            .map(|n| json!({"task":format!("Záznam {n}."),"result":"Archivace záznamu. ".repeat(24)}))
            .collect::<Vec<_>>();
        let base = "Definice CENA. Prázdný košík vrací NIC. Jedna položka JEDNA. Více položek hlásí cenu v korunách. Další argument vrací ERR.";
        let units = "Oprava CENA. Při více položkách uváděj cenu v haléřích.";
        let single = "Upřesnění CENA. U jediné položky vracej KUS. Ostatní pravidla zachovej.";
        for (i, task) in [(5, base), (45, units), (60, single)] {
            rows[i] = json!({"task":task,"result":"OK"});
        }
        for i in [9, 15, 19, 23, 29, 30, 31, 34, 37, 43] {
            rows[i] = json!({"task":format!("Příklad {i} pro CENA s jednou a dvěma položkami? Vrať dvě hodnoty oddělené znakem |."),"result":"JEDNA|15"});
        }
        let task = "Oprav CENA podle posledních dvou upřesnění. Spusť testy.";
        let context = summarize(rows.iter().collect(), None, task, true);
        assert_eq!(latest_amendment(&context, task), Some(single));
        for limit in [2400, 1200] {
            let compact = brief_history(&context, limit, task);
            assert_eq!(amendments(&compact, task), [units, single]);
            assert!(amendments(&compact, "Fix TOTAL.").is_empty());
            assert!(amendments(&compact.replace(single, "Upřesnění CENA…"), task).is_empty());
            assert!(compact.chars().count() <= limit);
            let tasks: Vec<_> = rendered_turns(&compact)
                .unwrap()
                .iter()
                .map(|t| t.task)
                .collect();
            for rule in [base, units, single] {
                assert!(tasks.contains(&rule), "{tasks:?}");
            }
            assert!(!compact.contains("JEDNA|15"));
        }
    }

    #[test]
    fn a_model_guess_after_a_correction_is_not_a_new_requirement() {
        let rows = [
            json!({"task":"The RATE command is for blue tickets.","result":"ok"}),
            json!({"task":"Correction to RATE. Return FREE if no seats.","result":"ok"}),
            json!({"task":"RATE for a vacant room and two seats? Return two results separated by |.","result":"0|22"}),
            json!({"task":"For this thread, do not edit billing.txt.","result":"ok"}),
            json!({"task":"What does RATE return for no seats and a paid seat? Return two values separated by |.","result":"0|11"}),
        ];
        let context = |task| summarize(rows.iter().collect(), None, task, true);
        for task in [
            "Implement RATE according to my latest rule.",
            "RATE for no seats and ten seats? Give two values separated by |.",
        ] {
            let text = context(task);
            assert!(text.contains("FREE") && text.contains("blue") && text.contains("billing.txt"));
            assert!(!text.contains("0|") && !text.contains("separated by"));
            assert_eq!(
                latest_amendment(&text, task),
                Some("Correction to RATE. Return FREE if no seats.")
            );
            assert_eq!(latest_amendment(&text, "Implement TAX."), None);
            assert_eq!(
                latest_amendment(&text, "Compare earlier versions of RATE."),
                None
            );
        }
        for task in [
            "Explain your last answer.",
            "Fix your previous answer for RATE.",
            "Compare RATE with the previous results.",
        ] {
            assert!(context(task).contains("0|11"));
        }
    }

    #[test]
    fn original_definition_survives_more_recent_similar_examples() {
        let mut rows = vec![
            json!({"task":"Project notes","result":"facts ".repeat(110)}),
            json!({"task":"Definition of COST. In dollars. Empty returns VOID.","result":"ok"}),
        ];
        for i in 0..60 {
            rows.push(json!({"task":format!("Which original currency and empty label did COST use in shop {i}?"),"result":"uncertain ".repeat(24)}));
        }
        rows.push(json!({"task":"Correction to COST. Switch to cents.","result":"ok"}));
        let question = "Which original currency and empty label did COST use?";
        let history = summarize(rows.iter().collect(), None, question, true);
        assert!(history.contains("In dollars. Empty returns VOID."));
        let short = brief_history(&history, 1200, question);
        assert_eq!(
            original_definition(&short, question),
            Some("Definition of COST. In dollars. Empty returns VOID.")
        );
        assert!(original_definition(&short, "What is the current COST?").is_none());
        assert!(original_definition(&short, "What was the original TAX?").is_none());
        assert!(
            short.contains("In dollars. Empty returns VOID.") && short.contains("Switch to cents.")
        );
        assert!(short.chars().count() <= 1200);
    }

    #[test]
    fn a_shortened_file_list_can_be_compacted_again() {
        let url = Url::parse("file:///sample/").unwrap();
        let rule = "Upřesnění TARIF. Za osobu účtuj 5.";
        let mut files: Vec<_> = (0..20)
            .map(|i| json!({"path":format!("src/other_{i}_options.rs"),"applied":true}))
            .collect();
        files.push(json!({"path":"src/tarif.rs","applied":false}));
        let rows = [
            json!({"task":"Original plan","result":"details ".repeat(440)}),
            json!({"task":rule,"result":"saved","folder":url.as_str(),"proposals":files}),
            json!({"task":"Continue","result":"work ".repeat(520)}),
        ];
        let query = "Implement TARIF in src/tarif.rs";
        let full = summarize(rows.iter().collect(), Some(&url), query, true);
        let mid = brief_history(&full, 2400, query);
        assert!(mid.contains("]…</projekt>"));
        assert_eq!(latest_amendment(&mid, query), Some(rule));
        let short = brief_history(&mid, 1200, query);
        assert!(short.chars().count() <= 1200);
        assert!(short.contains("]…</projekt>"));
        let parsed = rendered_turns(&short).unwrap();
        let turn = parsed.iter().find(|t| t.task == rule).unwrap();
        assert!(
            turn.files
                .iter()
                .any(|f| f.contains("src/tarif.rs") && f.contains("false"))
        );
    }

    #[test]
    fn a_reference_to_a_clarification_does_not_replace_it() {
        let rule = "Clarification for RATE. Take 3.";
        for request in [
            "Use my latest clarification for RATE.",
            "Uprav RATE podle posledního upřesnění.",
        ] {
            let rows = [
                json!({"task":rule,"result":"OK"}),
                json!({"task":request,"result":"OK"}),
            ];
            let text = summarize(rows.iter().collect(), None, "Fix RATE.", true);
            assert_eq!(latest_amendment(&text, "Fix RATE."), Some(rule));
        }
    }

    #[test]
    fn secondary_compaction_keeps_roles_and_saved_paths_together() {
        let url = Url::parse("file:///sample/").unwrap();
        let rows = [
            json!({"task":"Original plan","result":"plan ".repeat(480)}),
            json!({"task":"Correction to LIMIT. Allow 52.","result":"accepted","folder":url.as_str(),
                "proposals":[{"path":"src/config.rs","applied":true}]}),
            json!({"task":"Continue","result":"work ".repeat(480)}),
        ];
        let full = summarize(rows.iter().collect(), Some(&url), "LIMIT", true);
        assert!(full.chars().count() > 4000);
        for budget in [1200, 2400, 4000] {
            let text = brief_history(&full, budget, "LIMIT");
            let parts = rendered_turns(&text).unwrap();
            assert!(text.chars().count() <= budget);
            assert_eq!(parts.len(), 3);
            assert_eq!(parts[1].task, "Correction to LIMIT. Allow 52.");
            assert_eq!(parts[1].answer, "accepted");
            assert_eq!(
                parts[1].files,
                [r#"{"applied":true,"path":"src/config.rs"}"#]
            );
        }
    }
    #[test]
    fn current_spec_survives_repeated_obsolete_examples_and_a_short_handoff() {
        let mut turns = vec![json!({"task":"Implement PRICE and TAX.","result":"ok"})];
        for i in 0..24 {
            turns.push(
                json!({"task":format!("Round {i}. PRICE for a blue ticket with two seats?"),
                "result":format!("Old answer: 921. {}", "extra details ".repeat(55))}),
            );
        }
        turns.push(json!({"task":"PRICE pro tuto položku? Vrať jen číslo.","result":"921"}));
        turns.push(json!({"task":"For this thread, do not edit rates.csv.","result":"ok"}));
        turns.push(json!({"task":"Correction to PRICE. Use 11 per seat.","result":"Recorded."}));
        turns.push(json!({"task":"Změna PRICE. Odteď účtuj 14 za místo.","result":"Platí."}));
        for i in 0..22 {
            turns.push(json!({"task":format!("Topic {i}"),"result":"other ".repeat(120)}));
        }
        let q = "Calculate PRICE for a blue ticket with two seats.";
        let text = summarize(turns.iter().collect(), None, q, true);
        assert!(text.contains("14 za místo") && text.contains("rates.csv"));
        assert!(text.chars().count() <= 2400);
        assert!(!text.contains("921"));
        let handoff = brief_history(&text, 2400, q);
        assert!(handoff.contains("<uzivatel>\nZměna PRICE. Odteď účtuj 14 za místo.\n</uzivatel>"));
        let earlier = summarize(
            turns.iter().collect(),
            None,
            "Compare PRICE for a blue ticket with two seats to the original answers.",
            true,
        );
        assert!(earlier.contains("921") && earlier.contains("14 za místo"));
    }

    #[test]
    fn recall_reselects_original_evidence_and_respects_thread_visibility() {
        let mut rows = vec![json!({"id":"t","state":"done","task":"Cíl 🛶","result":"začínáme"})];
        for i in 0..60 {
            rows.push(json!({"thread":"t","state":"done","task":format!("Doplněk {i}"),"result":"nějaká odpověď ".repeat(120)}));
        }
        rows[10]["result"] = json!("Letenka DUBLIN-412");
        rows[25]["task"] = json!("Nikdy neodstraňuj historii");
        rows[31]["result"] = json!("Pronájem SKUTR-12");
        rows[46]["result"] = json!("Pending: validate src/store.rs on Linux");
        rows[59]["task"] = json!("Poslední úprava");
        rows[60]["result"] = json!("Konec 🚆");
        for bad in [
            json!({"id":"archive"}),
            json!({"id":"other"}),
            json!({"id":"t","modelCheck":true}),
            json!({"id":"t","browserTask":true}),
        ] {
            let mut item = bad;
            item["state"] = json!("done");
            item["task"] = json!("Letenka skrytá");
            rows.push(item);
        }
        let original = rows.clone();
        let folders = json!([{"id":"f","threads":["archive","t"]}]);
        let context = |q| {
            context_for(
                &rows,
                &[json!("archive")],
                &folders,
                ("t", q),
                "f",
                false,
                None,
            )
        };
        let ticket = context("Jaká byla letenka?");
        let rental = context("Pronájem");
        assert!(ticket.contains("DUBLIN-412") && !ticket.contains("SKUTR-12"));
        assert!(rental.contains("SKUTR-12") && !rental.contains("DUBLIN-412"));
        for text in [ticket, rental] {
            assert!(text.chars().count() <= 8000 && !text.contains("skrytá"));
            let mut prior = None;
            for expected in [
                "Cíl 🛶",
                "Nikdy neodstraňuj historii",
                "validate src/store.rs",
                "Poslední úprava",
                "Konec 🚆",
            ] {
                let position = text.find(expected).unwrap_or_else(|| panic!("{expected}"));
                assert!(prior.is_none_or(|old| old < position));
                prior = Some(position);
            }
        }
        assert_eq!(rows, original);
    }

    #[test]
    fn large_manifest_retains_a_relevant_path_and_its_real_state() {
        let folder = Url::parse("file:///example/").unwrap();
        let mut changes = (0..60)
            .map(|i| json!({"path":format!("data/{i}.rs"),"applied":true}))
            .collect::<Vec<_>>();
        changes.push(json!({"path":"src/účtování.rs","applied":false}));
        let run = json!({"proposals":changes, "folder":folder.as_str(), "task":"Make changes"});
        let query = Query::new("Co zbývá v účtování?", &[]);
        let point = Turn::new(&run, Some(&folder)).render(600, &query);
        let text = point.parts().concat();
        assert_eq!(text.chars().count(), point.size());
        assert!(text.contains("src/účtování.rs") && text.contains("false") && text.contains('…'));
        assert!(
            !Turn::new(&run, None)
                .render(600, &query)
                .parts()
                .concat()
                .contains("src/")
        );
        assert!(text.chars().count() <= 600);
    }

    #[test]
    fn numbered_tasks_do_not_fill_context_when_the_query_asks_for_a_number() {
        let mut rows: Vec<_> = (0..80)
            .map(|n| json!({"task":format!("Přidat agendu číslo {n}"),"result":"Stav rozpracování. ".repeat(20)}))
            .collect();
        rows[38]["task"] = json!("Schválený port pro komunikaci je 6219.");
        let text = summarize(
            rows.iter().collect(),
            None,
            "Který port je schválený pro komunikaci? Pouze číslo.",
            true,
        );
        assert!(text.contains("6219") && text.chars().count() < 2600);
    }

    #[test]
    fn recall_handles_inflections_without_fuzzy_matching_identifiers() {
        let rows: Vec<_> = (0..80)
            .map(|n| {
                let task = match n {
                    27 => "Exportní soubor se jmenuje jízdy_únor.csv.".into(),
                    29 => "Referenční číslo MKPLOP622.".into(),
                    _ => format!("Přidat agendu {n}"),
                };
                json!({"thread":"t","state":"done","task":task,"result":"Stav rozpracování. ".repeat(20)})
            })
            .collect();
        let history = summarize(
            rows.iter().collect(),
            None,
            "Název exportního souboru MKPLOP623?",
            true,
        );
        assert!(history.contains("jízdy_únor.csv"));
        assert!(!history.contains("MKPLOP622"));
    }

    #[test]
    fn focused_excerpt_keeps_identifiers_and_czech_and_fits_the_limit() {
        let text = format!(
            "start\n{}\nChyba v souboru src/část.rs. Verze 0.6.8\n{}\ncíl",
            "🧩".repeat(9000),
            "ě".repeat(9000)
        );
        for budget in [200, 2400, 4000, 8000] {
            let result = brief_history(&text, budget, "souboru");
            assert!(result.starts_with("start") && result.ends_with("cíl"));
            assert!(result.contains("src/část.rs") && result.chars().count() <= budget);
        }
    }

    #[test]
    fn no_cross_folder_history_without_permission_and_no_loss_on_short_turns() {
        let rows = [
            json!({"id":"same","state":"done","task":"ABC","result":"123"}),
            json!({"id":"other","state":"done","task":"XYZ","result":"456"}),
        ];
        assert_eq!(
            context(&rows, &V::Null, "same", "", false),
            "<uzivatel>\nABC\n</uzivatel>\n<odpoved>\n123\n</odpoved>"
        );
        assert!(context(&rows, &V::Null, "", "", false).is_empty());
        assert!(context(&rows, &V::Null, "same", "", true).contains("XYZ"));
        assert!(
            visible_context(&rows, &[json!("other")], &V::Null, "same", "", true)
                .find("XYZ")
                .is_none()
        );
    }
}
