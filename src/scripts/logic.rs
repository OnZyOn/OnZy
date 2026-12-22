//! Closed Boolean grammar. Only literals, parentheses, NOT, AND and OR.
//! Parse both operands even for short-circuiting operators to reject extra text.
struct Expr<'a>(&'a str);
impl Expr<'_> {
    fn take(&mut self, word: &str) -> bool {
        self.0 = self.0.trim_start();
        if let Some(tail) = self.0.strip_prefix(word)
            && !(word.ends_with(char::is_alphabetic) && tail.starts_with(char::is_alphanumeric))
        {
            self.0 = tail;
            true
        } else {
            false
        }
    }
    fn value(&mut self, depth: u8) -> Option<bool> {
        if depth > 24 {
            return None;
        }
        if self.take("not") {
            return Some(!self.value(depth + 1)?);
        }
        if self.take("(") {
            let v = self.or(depth + 1)?;
            return self.take(")").then_some(v);
        }
        if self.take("true") {
            return Some(true);
        }
        self.take("false").then_some(false)
    }
    fn and(&mut self, depth: u8) -> Option<bool> {
        let mut v = self.value(depth)?;
        while self.take("and") {
            v &= self.value(depth)?;
        }
        Some(v)
    }
    fn or(&mut self, depth: u8) -> Option<bool> {
        let mut v = self.and(depth)?;
        while self.take("or") {
            v |= self.and(depth)?;
        }
        Some(v)
    }
}
pub(super) fn answer(input: &str) -> Option<&'static str> {
    if input.len() > 512 || !input.is_ascii() {
        return None;
    }
    let lower = input.trim().to_ascii_lowercase();
    let mut expr = lower.as_str();
    for suffix in [
        "answer only true or false.",
        "return only true or false.",
        "answer only true or false",
        "return only true or false",
    ] {
        if let Some(s) = expr.strip_suffix(suffix) {
            expr = s.trim_end();
            break;
        }
    }
    let expr = expr
        .strip_suffix(" is")
        .or_else(|| expr.strip_suffix('='))
        .or_else(|| expr.strip_suffix('?'))
        .unwrap_or(expr);
    if !["and", "or", "not"].iter().any(|op| expr.contains(op)) {
        return None;
    }
    let mut parser = Expr(expr);
    let value = parser.or(0)?;
    parser
        .0
        .trim()
        .is_empty()
        .then_some(if value { "True" } else { "False" })
}

#[test]
fn validates_all_tokens_and_precedence() {
    assert_eq!(answer("True or false and false ="), Some("True"));
    assert_eq!(
        answer("not (True or False) and true is\nAnswer only True or False."),
        Some("False")
    );
    assert_eq!(answer("not not false"), Some("False"));
    for input in [
        "false and x",
        "true or run()",
        "true or false. Explain.",
        "TRUE orFalse",
        "notfalse",
        "True",
        "true or (false",
    ] {
        assert_eq!(answer(input), None, "{input}");
    }
    assert_eq!(answer(&format!("{}true", "not ".repeat(50))), None);
}
