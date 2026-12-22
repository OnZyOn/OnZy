use super::*;

fn render(s: &str, f: impl Fn(usize, &str) -> String) -> String {
    s.lines()
        .enumerate()
        .map(|(i, l)| f(i, l))
        .collect::<Vec<_>>()
        .join("\n")
}
fn numeric_sort(s: &str) -> Result<String> {
    let mut rows = s
        .lines()
        .map(|l| Ok((l.trim().parse::<i128>()?, l)))
        .collect::<Result<Vec<_>>>()?;
    rows.sort_by_key(|r| r.0);
    Ok(rows.into_iter().map(|r| r.1).collect::<Vec<_>>().join("\n"))
}
fn unlist(line: &str) -> &str {
    let l = line.trim_start();
    for marker in ["- [ ] ", "- [x] ", "- [X] ", "- ", "* ", "• ", "+ "] {
        if let Some(value) = l.strip_prefix(marker) {
            return value;
        }
    }
    let rest = l.trim_start_matches(|c: char| c.is_ascii_digit());
    if rest != l
        && let Some(value) = rest.strip_prefix(". ").or_else(|| rest.strip_prefix(") "))
    {
        return value;
    }
    line
}
fn heading(l: &str) -> Option<&str> {
    let line = l.trim();
    let rest = line.trim_start_matches('#');
    if !(1..=6).contains(&(line.len() - rest.len())) {
        return None;
    }
    rest.strip_prefix(' ').map(str::trim)
}

pub(super) const ITEMS: &[Operation] = &[
    tool!("first", "Vrať první řádek", "A\nB", "A", |s| Ok(s
        .lines()
        .next()
        .unwrap_or_default()
        .into())),
    tool!("last", "Vrať poslední řádek", "A\nB", "B", |s| Ok(s
        .lines()
        .next_back()
        .unwrap_or_default()
        .into())),
    tool!(
        "drop-header",
        "Odstraň první řádek",
        "A\nB\nC",
        "B\nC",
        |s| Ok(s.lines().skip(1).collect::<Vec<_>>().join("\n"))
    ),
    tool!(
        "line-lengths",
        "Změř délky řádků ve znacích",
        "Ahoj\nŽé",
        "4\n2",
        |s| Ok(render(s, |_, l| l.chars().count().to_string()))
    ),
    tool!(
        "longest-line",
        "Najdi nejdelší řádek",
        "A\nABC\nB",
        "ABC",
        |s| Ok(s
            .lines()
            .max_by_key(|l| l.chars().count())
            .unwrap_or_default()
            .into())
    ),
    tool!(
        "line-counts",
        "Spočítej výskyty řádků",
        "B\nA\nB",
        "1\tA\n2\tB",
        |s| {
            let mut map = std::collections::BTreeMap::new();
            for l in s.lines() {
                *map.entry(l).or_insert(0usize) += 1
            }
            Ok(map
                .into_iter()
                .map(|(l, n)| format!("{n}\t{l}"))
                .collect::<Vec<_>>()
                .join("\n"))
        }
    ),
    tool!(
        "duplicates",
        "Vypiš duplicitní řádky jednou",
        "A\nB\nA\nA",
        "A",
        |s| {
            let (mut seen, mut reported) = (HashSet::new(), HashSet::new());
            Ok(s.lines()
                .filter(|l| !seen.insert(*l) && reported.insert(*l))
                .collect::<Vec<_>>()
                .join("\n"))
        }
    ),
    tool!(
        "sort-numbers",
        "Seřaď řádky podle celočíselných hodnot",
        "10\n2\n-3",
        "-3\n2\n10",
        numeric_sort
    ),
    tool!(
        "sort-length",
        "Seřaď řádky podle délky",
        "bb\nž\nccc",
        "ž\nbb\nccc",
        |s| {
            let mut rows = s.lines().collect::<Vec<_>>();
            rows.sort_by_cached_key(|l| l.chars().count());
            Ok(rows.join("\n"))
        }
    ),
    tool!(
        "sort-fold",
        "Seřaď řádky bez ohledu na velikost písmen",
        "B\na",
        "a\nB",
        |s| {
            let mut rows = s.lines().collect::<Vec<_>>();
            rows.sort_by_cached_key(|l| l.to_lowercase());
            Ok(rows.join("\n"))
        }
    ),
    tool!("join", "Spoj řádky čárkami", "X\nY", "X, Y", |s| Ok(s
        .lines()
        .collect::<Vec<_>>()
        .join(", "))),
    tool!(
        "split-comma",
        "Rozděl text podle čárek",
        "X, Y",
        "X\nY",
        |s| Ok(s.split(',').map(str::trim).collect::<Vec<_>>().join("\n"))
    ),
    tool!(
        "indent",
        "Odsaď řádky čtyřmi mezerami",
        "A\nB",
        "    A\n    B",
        |s| Ok(render(s, |_, l| format!("    {l}")))
    ),
    tool!(
        "dedent",
        "Odstraň společné odsazení mezerami",
        "  A\n    B",
        "A\n  B",
        |s| {
            let n = s
                .lines()
                .filter(|l| !l.trim().is_empty())
                .map(|l| l.len() - l.trim_start_matches(' ').len())
                .min()
                .unwrap_or(0);
            let prefix = " ".repeat(n);
            Ok(render(s, |_, l| {
                l.strip_prefix(&prefix).unwrap_or(l).to_string()
            }))
        }
    ),
    tool!(
        "tabs",
        "Nahraď tabulátory čtyřmi mezerami",
        "a\tb",
        "a    b",
        |s| Ok(s.replace('\t', "    "))
    ),
    tool!("lf", "Sjednoť konce řádků na LF", "A\nB", "A\nB", |s| {
        Ok(s.replace("\r\n", "\n").replace('\r', "\n"))
    }),
    tool!("number", "Očísluj řádky", "X\nY", "1. X\n2. Y", |s| Ok(
        render(s, |i, l| format!("{}. {l}", i + 1))
    )),
    tool!("bullets", "Vytvoř odrážky", "A\nB", "- A\n- B", |s| Ok(
        render(s, |_, l| format!("- {l}"))
    )),
    tool!(
        "checklist",
        "Vytvoř kontrolní seznam",
        "A\nB",
        "- [ ] A\n- [ ] B",
        |s| Ok(render(s, |_, l| format!("- [ ] {l}")))
    ),
    tool!(
        "unlist",
        "Odstraň odrážky a číslování",
        "- [x] A\n2. B",
        "A\nB",
        |s| Ok(s.lines().map(unlist).collect::<Vec<_>>().join("\n"))
    ),
    tool!(
        "quote",
        "Vytvoř citaci v Markdownu",
        "A\nB",
        "> A\n> B",
        |s| Ok(render(s, |_, l| format!("> {l}")))
    ),
    tool!(
        "headings",
        "Vypiš nadpisy Markdown začínající znakem #",
        "# A\ntext\n## B",
        "A\nB",
        |s| Ok(s.lines().filter_map(heading).collect::<Vec<_>>().join("\n"))
    ),
    tool!(
        "todos",
        "Vypiš nehotové úkoly Markdown",
        "- [x] A\n- [ ] B",
        "B",
        |s| Ok(s
            .lines()
            .filter_map(|l| l.trim().strip_prefix("- [ ] "))
            .collect::<Vec<_>>()
            .join("\n"))
    ),
];
