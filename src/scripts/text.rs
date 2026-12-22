use super::*;

use icu_segmenter::GraphemeClusterSegmenter;
use unicode_segmentation::UnicodeSegmentation;

fn grapheme_count(text: &str) -> usize {
    GraphemeClusterSegmenter::new()
        .segment_str(text)
        .skip(1)
        .count()
}

// Use the same forward boundaries for counting and reversal. A linker alone
// cannot join the next consonant (UAX #29, GB9c).
fn reverse_graphemes(text: &str) -> Result<String> {
    let mut reversed = vec![0; text.len()];
    let mut start = 0;
    for end in GraphemeClusterSegmenter::new().segment_str(text).skip(1) {
        reversed[text.len() - end..text.len() - start]
            .copy_from_slice(&text.as_bytes()[start..end]);
        start = end;
    }
    Ok(String::from_utf8(reversed)?)
}

#[test]
fn reverse_and_count_share_grapheme_boundaries() {
    for clusters in [
        vec!["a\u{94d}", "त"],
        vec!["\u{94d}\u{308}", "क"],
        vec!["क्त", "e\u{301}", "🇨🇿", "👩‍💻", "\r\n"],
        vec![],
    ] {
        let text = clusters.concat();
        assert_eq!(grapheme_count(&text), clusters.len());
        assert_eq!(
            reverse_graphemes(&text).unwrap(),
            clusters.into_iter().rev().collect::<String>()
        );
    }
}

fn capital(word: &str) -> String {
    let mut chars = word.chars();
    let mut s = String::new();
    if let Some(first) = chars.next() {
        s.extend(first.to_uppercase())
    }
    s.push_str(chars.as_str());
    s
}
fn parts(s: &str) -> impl Iterator<Item = &str> {
    s.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
}
fn frequency(x: &str) -> String {
    let mut counts = std::collections::BTreeMap::new();
    for word in x.unicode_words() {
        *counts.entry(word.to_lowercase()).or_insert(0usize) += 1;
    }
    let mut counts: Vec<_> = counts.into_iter().collect();
    counts.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    counts
        .into_iter()
        .map(|(w, n)| format!("{w}\t{n}"))
        .collect::<Vec<_>>()
        .join("\n")
}

pub(super) const ITEMS: &[Operation] = &[
    tool!("bytes", "Spočítej bajty UTF-8", "kůň", "5", |s| Ok(s
        .len()
        .to_string())),
    tool!(
        "graphemes",
        "Spočítej viditelné znaky včetně emoji",
        "A🇨🇿",
        "2",
        |s| Ok(grapheme_count(s).to_string())
    ),
    tool!("letters", "Spočítej písmena", "Čau 12!", "3", |s| Ok(s
        .chars()
        .filter(|c| c.is_alphabetic())
        .count()
        .to_string())),
    tool!(
        "sentences",
        "Spočítej věty podle Unicode",
        "Ahoj! Dobrý den.",
        "2",
        |s| Ok(s.unicode_sentences().count().to_string())
    ),
    tool!(
        "read-time",
        "Odhadni minuty čtení při 200 slovech za minutu",
        "Dvě slova",
        "1",
        |s| Ok(s.split_whitespace().count().div_ceil(200).to_string())
    ),
    tool!(
        "word-list",
        "Vypiš slova po řádcích",
        "Čau, světe!",
        "Čau\nsvěte",
        |s| Ok(s.unicode_words().collect::<Vec<_>>().join("\n"))
    ),
    tool!(
        "word-counts",
        "Spočítej výskyty slov",
        "Pes, pes a",
        "pes\t2\na\t1",
        |s| Ok(frequency(s))
    ),
    tool!(
        "distinct-words",
        "Vypiš jedinečná slova bez ohledu na velikost písmen",
        "Pes pes Čáp",
        "Pes\nČáp",
        |s| {
            let mut seen = HashSet::new();
            Ok(s.unicode_words()
                .filter(|w| seen.insert(w.to_lowercase()))
                .collect::<Vec<_>>()
                .join("\n"))
        }
    ),
    tool!(
        "longest-word",
        "Najdi nejdelší slovo",
        "Malá myška.",
        "myška",
        |s| Ok(s
            .unicode_words()
            .max_by_key(|w| grapheme_count(w))
            .unwrap_or_default()
            .into())
    ),
    tool!("initials", "Vytvoř iniciály", "Jan Žižka", "JŽ", |s| {
        Ok(s.unicode_words()
            .filter_map(|w| w.chars().next())
            .flat_map(char::to_uppercase)
            .collect())
    }),
    tool!(
        "capitalize",
        "Zvětši první písmeno",
        "řeka",
        "Řeka",
        |s| Ok(capital(s))
    ),
    tool!(
        "title",
        "Zvětši počáteční písmena slov",
        "malý dům",
        "Malý Dům",
        |s| Ok(s.split_word_bounds().map(capital).collect())
    ),
    tool!(
        "swap-case",
        "Prohoď velká a malá písmena",
        "Ahoj",
        "aHOJ",
        |s| {
            let mut out = String::new();
            for c in s.chars() {
                if c.is_uppercase() {
                    out.extend(c.to_lowercase())
                } else {
                    out.extend(c.to_uppercase())
                }
            }
            Ok(out)
        }
    ),
    tool!(
        "reverse-text",
        "Obrať text po celých znacích",
        "Č🇨🇿au",
        "ua🇨🇿Č",
        reverse_graphemes
    ),
    tool!(
        "reverse-words",
        "Obrať pořadí slov",
        "pes a kočka",
        "kočka a pes",
        |s| Ok(s.split_whitespace().rev().collect::<Vec<_>>().join(" "))
    ),
    tool!(
        "snake",
        "Převeď na snake_case",
        "Moje API-2",
        "moje_api_2",
        |s| Ok(parts(s).collect::<Vec<_>>().join("_").to_lowercase())
    ),
    tool!(
        "camel",
        "Převeď na camelCase",
        "Moje API-2",
        "mojeApi2",
        |s| Ok(parts(s)
            .enumerate()
            .map(|(i, w)| if i == 0 {
                w.to_lowercase()
            } else {
                capital(&w.to_lowercase())
            })
            .collect())
    ),
    tool!(
        "pascal",
        "Převeď na PascalCase",
        "moje API-2",
        "MojeApi2",
        |s| Ok(parts(s).map(|w| capital(&w.to_lowercase())).collect())
    ),
    tool!(
        "constant",
        "Vytvoř název konstanty",
        "max user-count",
        "MAX_USER_COUNT",
        |s| Ok(parts(s).collect::<Vec<_>>().join("_").to_uppercase())
    ),
    tool!(
        "no-spaces",
        "Odstraň všechny bílé znaky",
        "a b\nc",
        "abc",
        |s| Ok(s.split_whitespace().collect())
    ),
    tool!(
        "no-punctuation",
        "Odstraň interpunkci a symboly",
        "Ahoj, lidi!",
        "Ahoj lidi",
        |s| Ok(s
            .chars()
            .filter(|c| c.is_alphanumeric() || c.is_whitespace() || is_combining_mark(*c))
            .collect())
    ),
    tool!(
        "digits",
        "Ponech jen číslice 0–9",
        "+420 123-456",
        "420123456",
        |s| Ok(s.chars().filter(char::is_ascii_digit).collect())
    ),
    tool!("nfc", "Normalizuj Unicode do NFC", "é", "é", |s| Ok(s
        .nfc()
        .collect())),
    tool!(
        "plain-quotes",
        "Nahraď typografické uvozovky rovnými",
        "„OnZy“",
        "\"OnZy\"",
        |s| Ok(s
            .replace(['‘', '’', '‚'], "'")
            .replace(['„', '“', '”', '«', '»'], "\""))
    ),
];
