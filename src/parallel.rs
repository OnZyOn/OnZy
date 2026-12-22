use crate::*;

fn bullet(line: &str) -> Option<&str> {
    let (_, text) = line.split_once(char::is_whitespace).filter(|(prefix, _)| {
        matches!(*prefix, "-" | "*" | "•")
            || prefix
                .strip_suffix(['.', ')'])
                .is_some_and(|n| n.parse::<u8>().is_ok_and(|i| (1..=6).contains(&i)))
    })?;
    Some(text.trim()).filter(|t| !t.is_empty())
}

// Only flat lists of standalone requests may be distributed without shared context.
pub fn parts(task: &str) -> Option<Vec<V>> {
    let lower = routing::instruction_lower(task);
    let independent = lower.contains("nezávislé") || lower.contains("independent");
    if routing::ordered(&lower)
        || (!independent
            && [
                "výsled",
                "porovnej",
                "spoj ",
                "shrň ",
                "seřaď",
                "dohromady",
                "combine ",
                "compare ",
                "summarize ",
            ]
            .iter()
            .any(|word| lower.contains(word)))
        || lower.contains('`')
    {
        return None;
    }
    let mut lines = task
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .peekable();
    let heading = if bullet(lines.peek()?).is_none() {
        lines.next()?.strip_suffix(':')?
    } else {
        ""
    };
    let mut steps = vec![];
    for line in lines {
        let text = bullet(line)?;
        let instructions = if heading.is_empty() {
            text.to_owned()
        } else {
            format!("{heading}:\n{text}")
        };
        steps.push(json!({"kind":"quick","instructions":instructions,"dependsOn":[]}));
        if steps.len() > 6 {
            return None;
        }
    }
    (steps.len() > 1).then_some(steps)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn separate_only_independent_bullets() {
        let items = parts("Přelož:\n1. Ahoj\n2) Svět").unwrap();
        assert_eq!(items[0]["instructions"], "Přelož:\nAhoj");
        assert_eq!(items[1]["instructions"], "Přelož:\nSvět");
        for t in [
            "- jeden",
            "- napiš článek\n- potom ho přelož",
            "Porovnej:\n- A\n- B",
            "- bod\nvýjimka\n- bod",
            "- 1\n- 2\n- 3\n- 4\n- 5\n- 6\n- 7",
        ] {
            assert!(parts(t).is_none());
        }
    }
}
