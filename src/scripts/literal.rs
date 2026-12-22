//! Static reduction of straight-line Python string expressions. Nothing in
//! the input is executed. Unknown syntax, aliases and large values fall back.
use std::collections::BTreeMap;

const LIMIT: usize = 4096;
enum Value {
    Text(String),
    Items(Vec<String>),
    Number(i64),
    Boolean(bool),
}

fn identifier(s: &str) -> bool {
    const RESERVED: &str = concat!(
        "False None True and as assert async await break class continue def del elif else ",
        "except finally for from global if import in is lambda nonlocal not or pass raise ",
        "return try while with yield __debug__ list len"
    );
    s.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
        && !RESERVED.split_whitespace().any(|k| k == s)
}

// A bounded grammar: literal strings, flat lists, names, one builtin call
// and method chains. No attribute lookup or user-provided function calls.
struct Parser<'a> {
    rest: &'a str,
    vars: &'a BTreeMap<String, Value>,
}
impl<'a> Parser<'a> {
    fn take(&mut self, prefix: &str) -> bool {
        self.rest = self.rest.trim_start_matches(' ');
        if let Some(tail) = self.rest.strip_prefix(prefix) {
            self.rest = tail;
            true
        } else {
            false
        }
    }
    fn name(&mut self) -> Option<&'a str> {
        self.take("");
        let n = self
            .rest
            .bytes()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == b'_')
            .count();
        let (word, rest) = self.rest.split_at(n);
        self.rest = rest;
        (!word.is_empty()).then_some(word)
    }
    fn text(&mut self) -> Option<String> {
        self.take("");
        if let Some(quote @ ('\'' | '"')) = self.rest.chars().next() {
            let (s, rest) = self.rest[1..].split_once(quote)?;
            self.rest = rest;
            return Some(s.to_owned());
        }
        let Value::Text(value) = self.vars.get(self.name()?)? else {
            return None;
        };
        Some(value.clone())
    }
    fn atom(&mut self) -> Option<Value> {
        if self.take("[") {
            let mut items = vec![];
            let mut remaining = LIMIT;
            if !self.take("]") {
                loop {
                    let item = self.text()?;
                    remaining = remaining.checked_sub(item.len())?;
                    items.push(item);
                    if self.take("]") {
                        break;
                    }
                    if !self.take(",") {
                        return None;
                    }
                }
            }
            return Some(Value::Items(items));
        }
        self.text().map(Value::Text)
    }
    fn expression(&mut self, depth: usize) -> Option<Value> {
        if depth > 4 {
            return None;
        }
        let mut v = if self.take("list(") {
            let Value::Text(t) = self.expression(depth + 1)? else {
                return None;
            };
            if !self.take(")") {
                return None;
            }
            Value::Items(t.chars().map(|c| c.to_string()).collect())
        } else if self.take("len(") {
            let len = match self.expression(depth + 1)? {
                Value::Text(t) => t.len(),
                Value::Items(items) => items.len(),
                _ => return None,
            };
            if !self.take(")") {
                return None;
            }
            Value::Number(len as i64)
        } else {
            self.atom()?
        };
        while self.take(".") {
            let Value::Text(s) = v else { return None };
            let method = self.name()?;
            if !self.take("(") {
                return None;
            }
            v = match method {
                "lower" => Value::Text(s.to_ascii_lowercase()),
                "upper" => Value::Text(s.to_ascii_uppercase()),
                "strip" => Value::Text(s.trim().to_owned()),
                "find" => Value::Number(s.find(&self.text()?).map_or(-1, |n| n as i64)),
                "count" => Value::Number(s.matches(&self.text()?).count() as i64),
                "startswith" => Value::Boolean(s.starts_with(&self.text()?)),
                "endswith" => Value::Boolean(s.ends_with(&self.text()?)),
                "replace" => {
                    let old = self.text()?;
                    if !self.take(",") {
                        return None;
                    }
                    let new = self.text()?;
                    if s.len() + s.matches(&old).count() * new.len() > LIMIT {
                        return None;
                    }
                    Value::Text(s.replace(&old, &new))
                }
                "join" => {
                    let items;
                    let values = if self.rest.trim_start().starts_with('[') {
                        let Value::Items(literal) = self.atom()? else {
                            return None;
                        };
                        items = literal;
                        &items
                    } else {
                        let key = self.name()?;
                        let Value::Items(v) = self.vars.get(key)? else {
                            return None;
                        };
                        v
                    };
                    if values.len().saturating_sub(1) * s.len()
                        + values.iter().map(String::len).sum::<usize>()
                        > LIMIT
                    {
                        return None;
                    }
                    Value::Text(values.join(&s))
                }
                _ => return None,
            };
            if !self.take(")") {
                return None;
            }
        }
        Some(v)
    }
}

pub(super) fn answer(task: &str) -> Option<String> {
    if task.len() > LIMIT {
        return None;
    }
    let (heading, code) = task.trim().split_once('\n')?;
    let heading = heading.trim().to_lowercase();
    let stem = heading
        .split_once(". ")
        .map_or(heading.as_str(), |(stem, _)| stem);
    if !matches!(
        stem.trim_end_matches(['?', '.']),
        "co vrátí tato funkce v pythonu"
            | "co vrátí tato funkce"
            | "predict the return value in python 3"
            | "what does this python function return"
            | "what does this function return"
    ) || (heading != stem
        && !matches!(
            heading.strip_prefix(stem)?,
            ". return only its python literal, including quotes for strings."
                | ". return only the python literal."
                | ". vrať pouze pythonový literál."
        ))
    {
        return None;
    }
    if code
        .bytes()
        .any(|c| c != b'\n' && (!(32..=126).contains(&c) || c == b'\\'))
    {
        return None;
    }
    let mut lines = code.lines().filter(|s| !s.trim().is_empty());
    let (name, params) = lines
        .next()?
        .strip_prefix("def ")?
        .strip_suffix("):")?
        .split_once('(')?;
    if !identifier(name) {
        return None;
    }
    let invocation = lines
        .next_back()?
        .strip_prefix(name)?
        .strip_prefix('(')?
        .strip_suffix(')')?;
    let mut vars = BTreeMap::new();
    let empty = BTreeMap::new();
    let mut args = Parser {
        rest: invocation,
        vars: &empty,
    };
    for (i, key) in params.split(',').map(str::trim).enumerate() {
        if !identifier(key)
            || i >= 8
            || (i > 0 && !args.take(","))
            || vars.insert(key.to_owned(), args.atom()?).is_some()
        {
            return None;
        }
    }
    if !args.rest.trim().is_empty() {
        return None;
    }
    let body: Vec<_> = lines.collect();
    if body.len() > 12 {
        return None;
    }
    let (last, steps) = body.split_last()?;
    let indent = last.len() - last.trim_start().len();
    if indent == 0 {
        return None;
    }
    for line in steps {
        let text = line.trim();
        if line.len() - line.trim_start().len() != indent {
            return None;
        }
        if let Some((key, rhs)) = text.split_once('=').filter(|(k, _)| identifier(k.trim())) {
            let mut p = Parser {
                rest: rhs,
                vars: &vars,
            };
            let result = p.expression(0)?;
            if !p.rest.trim().is_empty() {
                return None;
            }
            vars.insert(key.trim().to_owned(), result);
        } else {
            let (key, method) = text.split_once('.')?;
            let arg = match method {
                "reverse()" => None,
                _ => {
                    let rest = method.strip_prefix("append(")?.strip_suffix(')')?;
                    let mut p = Parser { rest, vars: &vars };
                    let value = p.text()?;
                    if !p.rest.trim().is_empty() {
                        return None;
                    }
                    Some(value)
                }
            };
            let Value::Items(items) = vars.get_mut(key)? else {
                return None;
            };
            if let Some(value) = arg {
                items.push(value)
            } else {
                items.reverse()
            }
        }
    }
    let mut p = Parser {
        rest: last.trim().strip_prefix("return ")?,
        vars: &vars,
    };
    let result = p.expression(0)?;
    if !p.rest.trim().is_empty() {
        return None;
    }
    match result {
        Value::Text(t) => serde_json::to_string(&t).ok(),
        Value::Boolean(b) => Some(if b { "True" } else { "False" }.into()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_text_expressions() {
        for (expr, value) in [
            ("s.strip().upper()", "\"A B\""),
            ("len(s)", "5"),
            ("s.find('B')", "3"),
            ("s.replace(' ', '-').lower()", "\"-a-b-\""),
            ("s.endswith('B')", "False"),
            ("s.count(' ')", "3"),
        ] {
            let task = format!(
                "What does this Python function return?\ndef process(s):\n  return {expr}\nprocess(' a B ')"
            );
            assert_eq!(answer(&task).as_deref(), Some(value), "{expr}");
        }
        assert_eq!(answer("Co vrátí tato funkce?\ndef x(v):\n  a = list(v)\n  a.append('!')\n  a.reverse()\n  return '-'.join(a)\nx('ab')").as_deref(),Some("\"!-b-a\""));
    }
    #[test]
    fn unknown_python_is_never_run() {
        for expr in [
            "input()",
            "s.__class__",
            "len(s) + 1",
            "s.lower() or s",
            "s; print(0)",
            "s.split()",
            "s.lower(2)",
            "'a' 'b'",
            "s[2]",
            "'\\x61'",
            "missing",
            "s.replace('','1234567890').replace('','1234567890').replace('','1234567890').replace('','1234567890')",
        ] {
            let task = format!(
                "What does this Python function return?\ndef func(s):\n    return {expr}\nfunc('abc')"
            );
            assert!(answer(&task).is_none(), "{expr}");
        }
    }
}
