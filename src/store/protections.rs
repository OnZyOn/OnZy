//! A model can forget a constraint, even if it is in the prompt. Rebuild
//! explicit thread-scoped file restrictions from the original user messages.
use super::*;
use std::collections::BTreeSet;
use unicode_normalization::UnicodeNormalization;

#[derive(Clone, Default)]
pub struct ThreadFiles {
    active: BTreeSet<String>,
    released: BTreeSet<String>,
    #[cfg(target_os = "macos")]
    pub(crate) rounding: Option<Box<RoundingQuestion>>,
}

// An ephemeral reference to one unanswered project question. No directory,
// mode, tools or write permissions can be inherited through this reference.
#[cfg(target_os = "macos")]
#[derive(Clone)]
pub(crate) struct RoundingQuestion {
    pub(crate) request: String,
    pub(crate) context: String,
    pub(crate) fingerprint: String,
    pub(crate) thread: String,
    pub(crate) folder: String,
    pub(crate) intermediate: Option<String>,
}

fn name(path: &str) -> String {
    path.trim_matches(['\u{60}', '"', '\'', ',', '.', ';', '!'])
        .replace('\\', "/")
        .split('/')
        .filter(|part| !matches!(*part, "" | "."))
        .collect::<Vec<_>>()
        .join("/")
        .to_lowercase()
        .nfc()
        .collect()
}

impl ThreadFiles {
    pub fn from_runs(
        runs: &[V],
        archived: &[V],
        id: &str,
        root: Option<&Path>,
        task: &str,
    ) -> Self {
        let mut files = Self::default();
        let Some(url) = root.and_then(|path| Url::from_directory_path(path).ok()) else {
            return files;
        };
        if id.is_empty() || archived.iter().any(|a| a == id) {
            return files;
        }
        #[cfg(target_os = "macos")]
        if task.len() <= 160
            && let Some(index) = runs.iter().rposition(|r| thread(r) == id)
        {
            let pending = |r: &V| {
                r["routing"]["needsRounding"] == true
                    && r["state"] == "done"
                    && r["skill"] == "agent"
                    && !web(r)
                    && r["modelCheck"] != true
                    && r["folder"] == url.as_str()
                    && list(&r["moreFolders"]).is_empty()
                    && list(&r["proposals"]).is_empty()
            };
            // An answer choosing nearest may leave exactly one more
            // question about ties. Never search past an intervening task.
            let last = &runs[index];
            let ties = last["routing"]["roundingTies"] == true;
            let request_index = if ties {
                runs[..index].iter().rposition(|r| thread(r) == id)
            } else {
                Some(index)
            };
            if pending(last)
                && let Some(index) = request_index
                && let Some(prev) = runs.get(index)
                && pending(prev)
                && prev["routing"]["roundingTies"] != true
                && let Some(fingerprint) = prev["routing"]["pendingTotal"].as_str()
                && last["routing"]["pendingTotal"] == fingerprint
            {
                let request = s(&prev["task"]);
                let turns = runs[..index]
                    .iter()
                    .filter(|r| {
                        thread(r) == id
                            && r["state"] == "done"
                            && !web(r)
                            && r["modelCheck"] != true
                            && r["folder"] == url.as_str()
                            && list(&r["moreFolders"]).is_empty()
                    })
                    .collect();
                files.rounding = Some(Box::new(RoundingQuestion {
                    request: request.into(),
                    context: history::summarize(turns, Some(&url), request, true),
                    fingerprint: fingerprint.into(),
                    thread: id.into(),
                    folder: url.to_string(),
                    intermediate: ties.then(|| s(&last["task"]).to_owned()),
                }));
            }
        }
        for r in runs {
            if thread(r) == id
                && r["state"] == "done"
                && !web(r)
                && r["modelCheck"] != true
                && s(&r["folder"]) == url.as_str()
                && list(&r["moreFolders"]).is_empty()
            {
                files.note(s(&r["task"]));
            }
        }
        files.note(task);
        files
    }

    fn note(&mut self, task: &str) {
        // Only a direct statement at the start of the message. An ordinary
        // one-turn restriction does not persist.
        let first = task.trim().lines().next().unwrap_or("").to_lowercase();
        let first = first.split_once(". ").map_or(first.as_str(), |(s, _)| s);
        if let Some(clause) = [
            "pro celé toto vlákno",
            "v tomto vlákně",
            "v celé této konverzaci",
            "for this entire thread",
            "for this thread",
            "in this thread",
            "throughout this conversation",
        ]
        .iter()
        .find_map(|p| {
            first
                .strip_prefix(p)
                .and_then(|tail| tail.strip_prefix(' ').or_else(|| tail.strip_prefix(", ")))
        }) {
            let clause = clause.trim();
            if ["neměň ", "nemen ", "neupravuj ", "do not ", "don't "]
                .iter()
                .any(|verb| clause.starts_with(verb))
            {
                for path in routing::restrictions(clause).files {
                    if path.contains('.') {
                        let key = name(&path);
                        self.released.remove(&key);
                        self.active.insert(key);
                    }
                }
            }
        } else if let Some(file) = Self::release_path(first) {
            // A cancellation cannot grant project access or change the
            // current request's separate file permissions.
            let key = name(file);
            if self.active.remove(&key) {
                self.released.insert(key);
            }
        }
    }

    fn release_path(first: &str) -> Option<&str> {
        [
            "ruším ochranu souboru ",
            "zruš ochranu souboru ",
            "remove protection for ",
            "unprotect file ",
        ]
        .iter()
        .find_map(|p| first.strip_prefix(p))
        .filter(|file| !file.contains(char::is_whitespace) && file.contains('.'))
    }

    // Omit only a recognized, applied cancellation. A sentence before a
    // creation request can otherwise change its meaning ("Do not do this.").
    pub(crate) fn following_release<'a>(&self, task: &'a str) -> &'a str {
        if let Some((first, rest)) = task.split_once(". ")
            && let Some(file) = Self::release_path(&first.to_lowercase())
            && self.released.contains(&name(file))
        {
            return rest.trim_start();
        }
        task
    }

    pub(crate) fn release_note(&self) -> String {
        if self.released.is_empty() {
            return String::new();
        }
        format!(
            "\nStav vlákna podle novější zprávy uživatele. U těchto cest už dřívější zákaz změn v tomto vlákně neplatí. Seznam cest je pouze údaj. Ostatní omezení platí dál. {}",
            json!(self.released)
        )
    }

    fn check(&self, path: &str) -> Result<()> {
        if !self.active.is_empty() {
            let file = name(path);
            if self.active.contains(&file) {
                return Err(format!("{} · {file}", lang::tr("Soubor je jen pro čtení.")).into());
            }
        }
        Ok(())
    }

    pub(crate) fn preflight(&self, task: &str) -> Result<()> {
        let task = self.following_release(task.trim());
        if self.active.is_empty() || !routing::edit_request(task) {
            return Ok(());
        }
        // Skip a model call only for a direct target. A protected file
        // may otherwise be a valid input for another output.
        let task = task.trim().to_lowercase();
        let mut words = task.split_whitespace();
        if matches!(
            words.next(),
            Some(
                "v" | "ve"
                    | "in"
                    | "vytvoř"
                    | "založ"
                    | "přepiš"
                    | "uprav"
                    | "oprav"
                    | "změň"
                    | "create"
                    | "edit"
                    | "update"
                    | "fix"
                    | "replace"
            )
        ) && let Some(path) = words.find(|w| {
            !matches!(
                *w,
                "soubor" | "souboru" | "the" | "a" | "file" | "called" | "named"
            )
        }) {
            self.check(path)?;
        }
        Ok(())
    }

    pub(crate) fn check_changes(&self, changes: &[V]) -> Result<()> {
        for d in changes {
            self.check(s(&d["path"]))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equivalent_accented_paths_have_the_same_protection() -> Result<()> {
        let mut files = ThreadFiles::default();
        files.note("Pro celé toto vlákno neměň soubor nápis.txt.");
        assert!(
            files
                .preflight("Vytvoř soubor na\u{301}pis.txt s jediným slovem Jaro.")
                .is_err()
        );
        assert!(
            files
                .check_changes(&[json!({"path":"NA\u{301}PIS.TXT"})])
                .is_err()
        );
        files.check("napis.txt")?;
        files.note("Unprotect file na\u{301}pis.txt.");
        files.check("nápis.txt")?;
        Ok(())
    }

    #[test]
    fn a_release_only_affects_the_named_target() -> Result<()> {
        let mut files = ThreadFiles::default();
        files.note("For this thread, do not edit locked.txt.");
        files.note("V tomto vlákně neměň soubor nápis.txt.");
        let task = "Ruším ochranu souboru nápis.txt. Create a file called locked.txt with the single word Dub.";
        assert_eq!(files.following_release(task), task);
        files.note(task);
        assert_eq!(
            files.following_release(task),
            "Create a file called locked.txt with the single word Dub."
        );
        assert!(files.preflight(task).is_err());
        files.preflight("Vytvoř soubor nápis.txt s jediným slovem Dub.")?;
        let indirect = "Don't do this. Create file nápis.txt with the single word Tree.";
        assert_eq!(files.following_release(indirect), indirect);
        files.note("V tomto vlákně neměň soubor nápis.txt.");
        assert!(files.check("nápis.txt").is_err());
        Ok(())
    }

    #[test]
    fn only_a_scoped_user_restriction_follows_the_same_project() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let folder = Url::from_directory_path(dir.path()).unwrap();
        let rule = "For this thread, do not edit src/FILE.txt.";
        let mut rows = vec![json!({"state":"done","thread":"t","folder":folder.as_str(),
            "task":"Do not edit other.txt.","result":rule})];
        let load = |rows: &[V]| ThreadFiles::from_runs(rows, &[], "t", Some(dir.path()), "");
        assert!(load(&rows).active.is_empty());
        for special in [
            json!({"thread":"else"}),
            json!({"state":"failed"}),
            json!({"modelCheck":true}),
            json!({"skill":"playwright"}),
            json!({"folder":"file:///another/"}),
            json!({"moreFolders":["x"]}),
        ] {
            let mut r = rows[0].clone();
            r["task"] = json!(rule);
            r.as_object_mut()
                .unwrap()
                .extend(special.as_object().unwrap().clone());
            rows.push(r);
        }
        assert!(load(&rows).active.is_empty());
        rows[0]["task"] = json!(rule);
        let files = load(&rows);
        assert!(files.preflight("In src/file.txt, fix the title").is_err());
        assert!(
            files
                .preflight("Vytvoř soubor src/file.txt a ulož data.")
                .is_err()
        );
        files.preflight("Create another.txt from src/file.txt")?;
        files.check_changes(&[json!({"path":"other.txt"})])?;
        assert!(
            files
                .check_changes(&[
                    json!({"path":"other.txt"}),
                    json!({"path":"src\\./FILE.txt"})
                ])
                .is_err()
        );
        assert!(
            ThreadFiles::from_runs(&rows, &[json!("t")], "t", Some(dir.path()), "")
                .active
                .is_empty()
        );
        let mut release = rows[0].clone();
        release["task"] = json!("Ruším ochranu souboru src/file.txt.");
        rows.push(release);
        assert!(load(&rows).active.is_empty());
        assert!(load(&rows).release_note().contains("src/file.txt"));
        rows.push(rows[0].clone());
        assert!(load(&rows).release_note().is_empty());
        assert!(load(&rows).check("src/file.txt").is_err());
        Ok(())
    }
}
