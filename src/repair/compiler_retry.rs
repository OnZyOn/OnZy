//! Retry an existing-file patch in memory. An agent may correct the newly
//! written lines rustc rejected, not choose different files or rewrite tests.
use super::*;
use std::ops::Range;

struct Line {
    key: String,
    edit: usize,
    range: Range<usize>,
    message: String,
    argument: Option<Argument>,
    slice_borrow: Option<String>,
}

struct Argument {
    range: Range<usize>,
    choices: Vec<String>,
}

// E0277 points to the binding in "let part = data[lo..hi]". Preserve
// the bounds and the data source. Collecting another vector can silently
// select different elements, even if the new code compiles.
fn borrow_slice(text: &str, column: usize, diagnostic: &str) -> Option<String> {
    use syn::{Expr, Pat, Stmt, spanned::Spanned};
    let ty = diagnostic
        .strip_prefix("error[E0277]: the size for values of type `")?
        .split_once("` cannot be known at compilation time")?
        .0;
    syn::parse_str::<syn::TypeSlice>(ty).ok()?;
    let Stmt::Local(binding) = syn::parse_str(text).ok()? else {
        return None;
    };
    let Pat::Ident(name) = binding.pat else {
        return None;
    };
    let init = binding.init?;
    let Expr::Index(index) = *init.expr else {
        return None;
    };
    if name.ident.span().byte_range().start != text.char_indices().nth(column.checked_sub(1)?)?.0
        || name.by_ref.is_some()
        || name.subpat.is_some()
        || !binding.attrs.is_empty()
        || init.diverge.is_some()
        || !index.attrs.is_empty()
        || !matches!(&*index.expr, Expr::Path(p) if p.path.get_ident().is_some())
        || !matches!(*index.index, Expr::Range(_))
    {
        return None;
    }
    let mut fixed = text.to_owned();
    fixed.insert(index.span().byte_range().start, '&');
    Some(fixed)
}

// Use syntax positions rather than guessing which occurrence of an
// identifier the diagnostic refers to. Only offer ordinary reference
// adjustments for a simple expression, never patterns, fields or literals.
fn reference_choices(
    file: &syn::File,
    text: &str,
    offset: usize,
    column: usize,
    error: &str,
) -> Option<Argument> {
    use syn::{spanned::Spanned, visit::Visit};
    if !(error.contains("Borrow<") || error.starts_with("error[E0308]") && error.contains('&')) {
        return None;
    }
    struct Find {
        start: usize,
        range: Option<Range<usize>>,
    }
    impl<'ast> Visit<'ast> for Find {
        fn visit_expr(&mut self, expr: &'ast syn::Expr) {
            let span = expr.span().byte_range();
            if self.range.is_none()
                && span.start == self.start
                && matches!(
                    expr,
                    syn::Expr::Path(_) | syn::Expr::Reference(_) | syn::Expr::Unary(_)
                )
            {
                self.range = Some(span);
            } else {
                syn::visit::visit_expr(self, expr);
            }
        }
    }
    let mut find = Find {
        start: offset + text.char_indices().nth(column.checked_sub(1)?)?.0,
        range: None,
    };
    find.visit_file(file);
    let range = find.range?;
    let range = range.start - offset..range.end - offset;
    let old = text.get(range.clone())?;
    let name = old.trim_start_matches(['&', '*']);
    syn::parse_str::<syn::Ident>(name).ok()?;
    let choices = ["", "*", "&", "**", "&*"]
        .iter()
        .map(|prefix| format!("{prefix}{name}"))
        .filter(|s| s != old)
        .collect();
    Some(Argument { range, choices })
}

pub(crate) struct CompilerRetry {
    target: target::Target,
    edits: V,
    lines: Vec<Line>,
    pub(crate) round: usize,
}

impl CompilerRetry {
    pub(crate) fn locate(changes: &[V], edits: &V, report: &str, round: usize) -> Option<Self> {
        let [change] = changes else { return None };
        let file = change["path"].as_str()?;
        let before = change["before"].as_str()?;
        let source = change["text"].as_str()?;
        if !file.starts_with("src/")
            || !file.ends_with(".rs")
            || source.len() > 32000
            || edits
                .as_array()?
                .iter()
                .any(|e| e["path"] != file || e["before"] == "")
        {
            return None;
        }
        let mut errors = BTreeMap::new();
        for line in report.lines() {
            let Some(location) = line.strip_prefix(file).and_then(|v| v.strip_prefix(':')) else {
                continue;
            };
            let mut fields = location.splitn(3, ':');
            let row = fields.next()?.parse::<usize>().ok()?;
            let column = fields.next()?.parse::<usize>().ok()?;
            let error = fields.next()?.trim();
            if !error.starts_with("error[E") || !target::safe_text(error) {
                return None;
            }
            errors.entry(row).or_insert((column, error, line));
            if errors.len() > 4 {
                return None;
            }
        }
        let first = errors.first_key_value()?.1.2;
        let inputs = Inputs::from([(file.to_owned(), source.as_bytes().to_vec())]);
        let target = target::locate(&inputs, first, false)?;
        let parsed = syn::parse_file(source).ok()?;
        let mut lines = vec![];
        for (row, (column, error, _)) in errors {
            let text = source.lines().nth(row.checked_sub(1)?)?;
            if text.trim().is_empty()
                || text.len() > 600
                || before.contains(text)
                || source.matches(text).take(2).count() != 1
                || column == 0
                || column > text.chars().count() + 1
            {
                return None;
            }
            let start = source.find(text)?;
            if start < target.block.start || start + text.len() > target.block.end {
                return None;
            }
            let mut matches = list(edits)
                .iter()
                .enumerate()
                .filter(|(_, edit)| s(&edit["after"]).contains(text));
            let (edit, entry) = matches.next()?;
            if matches.next().is_some() || s(&entry["after"]).matches(text).count() != 1 {
                return None;
            }
            lines.push(Line {
                key: format!("line_{row}"),
                range: start..start + text.len(),
                edit,
                message: format!("Column {column}: {}", store::excerpt(error, 400)),
                argument: reference_choices(&parsed, text, start, column, error),
                slice_borrow: borrow_slice(text, column, error),
            });
        }
        Some(Self {
            target,
            edits: edits.clone(),
            lines,
            round,
        })
    }

    pub(crate) fn count(&self) -> usize {
        self.lines.len()
    }

    // Rust can infer Borrow<&Q> instead of Borrow<Q> when matching on a
    // slice of references. Try removing exactly the reported excess layers.
    // This is a proposal only. It still consumes a round and must pass all
    // the same checks as a model response, including the complete test suite.
    pub(crate) fn borrow_adjustment(&self) -> Option<V> {
        let mut answer = json!({});
        for line in &self.lines {
            if let Some(borrowed) = &line.slice_borrow {
                answer[&line.key] = json!(borrowed);
                continue;
            }
            let arg = line.argument.as_ref()?;
            let (_, diagnostic) = line.message.split_once("error[E0277]")?;
            let ty = diagnostic.split_once("Borrow<")?.1.split_once('>')?.0;
            let layers = ty.len() - ty.trim_start_matches('&').len();
            if !(1..=2).contains(&layers) {
                return None;
            }
            let mut value = self.target.original[line.range.clone()]
                .get(arg.range.clone())?
                .to_owned();
            for _ in 0..layers {
                value = match value.strip_prefix('&') {
                    Some(inner) => inner.to_owned(),
                    None => format!("*{value}"),
                };
            }
            if !arg.choices.contains(&value) {
                return None;
            }
            answer[&line.key] = json!(value);
        }
        Some(answer)
    }

    pub(crate) fn request(&self) -> (String, V) {
        let mut schema = json!({"type":"object","properties":{},"required":[],
            "additionalProperties":false});
        let mut instructions = String::from(
            "Repair only the listed compiler errors in an unsaved draft. Return JSON with one correction for each key below. No markdown or line numbers. All other code and tests are retained by the host.",
        );
        for line in &self.lines {
            schema["properties"][&line.key] = json!({"type":"string"});
            let original = &self.target.original[line.range.clone()];
            let instruction = if let Some(arg) = &line.argument {
                schema["properties"][&line.key]["enum"] = json!(arg.choices);
                format!(
                    "Choose only the corrected expression for {} from {:?}. A slice pattern may bind an extra reference. Borrow<&T> instead of Borrow<T> can mean a lookup argument needs one fewer reference.",
                    &original[arg.range.clone()],
                    arg.choices
                )
            } else {
                "Return the entire corrected single line with its delimiters.".to_string()
            };
            schema["required"]
                .as_array_mut()
                .unwrap()
                .push(json!(line.key));
            instructions.push_str(&format!(
                "\n{}: {}\n{}\n{}",
                line.key,
                original.trim(),
                line.message,
                instruction
            ));
        }
        (self.target.instructions("", &instructions), schema)
    }

    pub(crate) fn apply(&self, answer: &V) -> Result<V> {
        if answer.as_object().map(|o| o.len()) != Some(self.count()) {
            return Err("Expected exactly the requested Rust lines".into());
        }
        let mut edits = self.edits.clone();
        let mut updated = self.target.original.clone();
        for line in self.lines.iter().rev() {
            let old = &self.target.original[line.range.clone()];
            let new = answer[&line.key].as_str().ok_or("Missing Rust line")?;
            if new.len() > 1200
                || new.contains(['\r', '\n', '\0'])
                || new.trim().is_empty()
                || new.trim() == old.trim()
            {
                return Err("Expected one changed line per compiler error".into());
            }
            let replacement = if let Some(arg) = &line.argument {
                if !arg.choices.iter().any(|a| a == new) {
                    return Err("Invalid reference correction".into());
                }
                let mut fixed = old.to_owned();
                fixed.replace_range(arg.range.clone(), new);
                fixed
            } else {
                format!(
                    "{}{}",
                    &old[..old.len() - old.trim_start().len()],
                    new.trim()
                )
            };
            let after = s(&edits[line.edit]["after"]);
            if after.matches(old).count() != 1 {
                return Err("Ambiguous corrected line".into());
            }
            edits[line.edit]["after"] = json!(after.replacen(old, &replacement, 1));
            updated.replace_range(line.range.clone(), &replacement);
        }
        // The same scope, syntax and prohibited operation checks as repair.
        // The caller must still replay the edits and run all project checks.
        self.target.formatted(&updated)?;
        Ok(edits)
    }
}
