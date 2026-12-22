//! Stream local attachments through a reduction before constructing any model prompt.
use super::*;
use std::io::{BufRead, BufReader, Read};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
pub(super) const MAX_FILE: u64 = 64 * 1024 * 1024;

pub(super) const ITEMS: &[Operation] = &[
    tool!(
        "csv-stats",
        "Spočítej statistiky posledního číselného sloupce CSV s hlavičkou",
        "name,price\nA,10\nB,20",
        r#"{"count":2,"max":20,"mean":15,"min":10,"sum":30}"#,
        |s| csv_reduce(s.as_bytes(), "csv-stats", &AtomicBool::new(false))
    ),
    tool!(
        "csv-count",
        "Spočítej záznamy CSV bez hlavičky",
        "id,name\n1,\"A,B\"\n2,C",
        "2",
        |s| csv_reduce(s.as_bytes(), "csv-count", &AtomicBool::new(false))
    ),
    tool!(
        "csv-headers",
        "Vypiš názvy sloupců CSV",
        "name,price\nA,10",
        "name\nprice",
        |s| csv_reduce(s.as_bytes(), "csv-headers", &AtomicBool::new(false))
    ),
    tool!(
        "csv-stats-grouped",
        "Spočítej statistiky posledního sloupce CSV s tisíci oddělenými mezerou",
        "id;CZK\nA;1 234,50\nB;-234,50",
        r#"{"count":2,"max":1234.5,"mean":500,"min":-234.5,"sum":1000}"#,
        |s| csv_reduce(s.as_bytes(), "csv-stats-grouped", &AtomicBool::new(false))
    ),
];

// Accept grouped digits only in the numeric cell, never across CSV fields.
// In particular, "12 34" must not silently become 1234.
#[derive(Debug)]
pub(super) struct GroupedAmount(u64);

impl std::fmt::Display for GroupedAmount {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(out, "{} · CSV #{}", tr("Neplatná hodnota."), self.0)
    }
}
impl std::error::Error for GroupedAmount {}

pub(super) fn amount(command: &str, cell: &str) -> Result<f64> {
    let text = cell.trim();
    const SPACES: [char; 3] = [' ', '\u{a0}', '\u{202f}'];
    if command != "csv-stats-grouped" || !text.contains(SPACES) {
        return math::real(text);
    }
    let error = tr("Neplatná hodnota.");
    let unsigned = text.strip_prefix(['+', '-']).unwrap_or(text);
    let whole = if let Some((whole, fraction)) = unsigned.split_once([',', '.']) {
        if fraction.is_empty() || !fraction.bytes().all(|c| c.is_ascii_digit()) {
            return Err(error.into());
        }
        whole
    } else {
        unsigned
    };
    let sep = whole.chars().find(|c| SPACES.contains(c)).ok_or(error)?;
    for (i, digits) in whole.split(sep).enumerate() {
        let valid_len = if i == 0 {
            (1..=3).contains(&digits.len())
        } else {
            digits.len() == 3
        };
        if !valid_len || !digits.bytes().all(|c| c.is_ascii_digit()) {
            return Err(error.into());
        }
    }
    math::real(&text.replace(sep, ""))
}

pub(super) fn check(stop: &AtomicBool) -> Result<()> {
    if stop.load(Ordering::Relaxed) {
        return Err(tr("Zastaveno").into());
    }
    Ok(())
}
pub(super) fn delimiter(input: &[u8]) -> u8 {
    // Inspect just the header outside quoted fields. Czech exports commonly use semicolons.
    let mut quoted = false;
    let mut delim = b',';
    for &b in input {
        match b {
            b'"' => quoted = !quoted,
            b',' | b';' | b'\t' if !quoted => {
                delim = b;
                break;
            }
            b'\n' | b'\r' if !quoted => break,
            _ => {}
        }
    }
    delim
}

// csv::Reader accepts EOF inside a quoted field. Check the original bytes
// while streaming, before a truncated export can produce a plausible sum.
#[derive(Clone, Copy, PartialEq)]
enum Field {
    Start,
    Plain,
    Quoted,
    Closed,
}
struct CheckedCsv<R> {
    input: R,
    delim: u8,
    field: Field,
    line: usize,
    header_only: bool,
    header_done: bool,
}
impl<R: Read> Read for CheckedCsv<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.input.read(buf)?;
        if buf.is_empty() || self.header_done {
            return Ok(n);
        }
        let invalid = |line| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!("{} · CSV #{}", tr("Neplatné uvozovky v CSV na řádku"), line),
            )
        };
        if n == 0 && self.field == Field::Quoted {
            return Err(invalid(self.line));
        }
        for &b in &buf[..n] {
            self.field = match (self.field, b) {
                (Field::Start | Field::Closed, b'"') => Field::Quoted,
                (Field::Quoted, b'"') => Field::Closed,
                (Field::Quoted, _) => Field::Quoted,
                (_, b'\r' | b'\n') => {
                    if self.header_only {
                        self.header_done = true;
                        break;
                    }
                    Field::Start
                }
                (_, v) if v == self.delim => Field::Start,
                (Field::Closed, _) => return Err(invalid(self.line)),
                _ => Field::Plain,
            };
            if b == b'\n' {
                self.line += 1;
            }
        }
        Ok(n)
    }
}
pub(super) fn reader<R: BufRead>(
    mut input: R,
    header_only: bool,
) -> Result<csv::Reader<impl Read>> {
    if input.fill_buf()?.starts_with(b"\xEF\xBB\xBF") {
        input.consume(3);
    }
    let delim = delimiter(input.fill_buf()?);
    let input = CheckedCsv {
        input,
        delim,
        field: Field::Start,
        line: 1,
        header_only,
        header_done: false,
    };
    Ok(csv::ReaderBuilder::new()
        .delimiter(delim)
        .from_reader(input))
}
fn csv_reduce(input: impl BufRead, command: &str, stop: &AtomicBool) -> Result<String> {
    let mut csv = reader(input, command == "csv-headers")?;
    let headers = csv.headers()?;
    if headers.is_empty() || headers.len() > 4096 {
        return Err(tr("Neplatná hlavička tabulky.").into());
    }
    if command == "csv-headers" {
        return Ok(headers.iter().collect::<Vec<_>>().join("\n"));
    }
    let mut row = csv::StringRecord::new();
    let (mut count, mut sum, mut corr, mut min, mut max) =
        (0u64, 0., 0., f64::INFINITY, f64::NEG_INFINITY);
    while csv.read_record(&mut row)? {
        check(stop)?;
        count += 1;
        if command == "csv-count" {
            continue;
        }
        let cell = &row[row.len() - 1];
        let n = match amount(command, cell) {
            Ok(value) => value,
            Err(_) if command == "csv-stats" && amount("csv-stats-grouped", cell).is_ok() => {
                return Err(GroupedAmount(count).into());
            }
            Err(_) => return Err(format!("{} · CSV #{}", tr("Neplatná hodnota."), count).into()),
        };
        // Compensated sum for columns containing differently scaled values.
        let next = sum + n;
        corr += if sum.abs() >= n.abs() {
            (sum - next) + n
        } else {
            (n - next) + sum
        };
        sum = next;
        min = min.min(n);
        max = max.max(n);
    }
    if command == "csv-count" {
        return Ok(count.to_string());
    }
    if count == 0 {
        return Err(tr("Chybí vstup pro skript.").into());
    }
    sum += corr;
    Ok(format!(
        r#"{{"count":{count},"max":{},"mean":{},"min":{},"sum":{}}}"#,
        math::decimal(max)?,
        math::decimal(sum / count as f64)?,
        math::decimal(min)?,
        math::decimal(sum)?
    ))
}

pub(super) fn reduce(mut input: impl BufRead, key: &str, stop: &AtomicBool) -> Result<String> {
    if key.starts_with("csv-") {
        return csv_reduce(input, key, stop);
    }
    if !matches!(
        key,
        "words"
            | "chars"
            | "bytes"
            | "lines"
            | "letters"
            | "sum"
            | "mean"
            | "min"
            | "max"
            | "range"
            | "sha256"
    ) {
        return Err(tr("Pro tento skript je vstup příliš velký.").into());
    }
    use sha2::Digest;
    let mut hash = sha2::Sha256::new();
    let mut first = true;
    let mut buf = String::new();
    let (mut count, mut sum, mut min, mut max) = (0usize, 0i128, i64::MAX, i64::MIN);
    loop {
        check(stop)?;
        buf.clear();
        let size = input.read_line(&mut buf)?;
        if size == 0 {
            break;
        }
        match key {
            "lines" => count += 1,
            "words" => count += buf.split_whitespace().count(),
            "chars" => count += buf.chars().count(),
            "bytes" => count += size,
            "letters" => count += buf.chars().filter(|c| c.is_alphabetic()).count(),
            "sha256" => hash.update(buf.as_bytes()),
            _ => {
                // Only a leading file signature may be removed, never an embedded one.
                let line = if first { data::without_bom(&buf) } else { &buf };
                first = false;
                for w in line
                    .split(|c: char| c.is_whitespace() || c == ';')
                    .filter(|w| !w.is_empty())
                {
                    let n = w.parse::<i64>()?;
                    sum += i128::from(n);
                    count += 1;
                    min = min.min(n);
                    max = max.max(n);
                }
            }
        }
    }
    match key {
        "sum" | "min" | "max" | "mean" | "range" if count == 0 => {
            Err(tr("Chybí vstup pro skript.").into())
        }
        "sum" => Ok(sum.to_string()),
        "mean" => math::decimal(sum as f64 / count as f64),
        "min" => Ok(min.to_string()),
        "max" => Ok(max.to_string()),
        "range" => Ok(max.abs_diff(min).to_string()),
        "sha256" => Ok(format!("{:x}", hash.finalize())),
        _ => Ok(count.to_string()),
    }
}

pub(super) fn fused(steps: &[String]) -> bool {
    steps == ["nonempty", "lines"]
        || steps == ["unique", "lines"]
        || steps == ["word-list", "unique", "lines"]
}

pub(super) fn count_lines(mut input: impl BufRead, key: &str, stop: &AtomicBool) -> Result<String> {
    use unicode_segmentation::UnicodeSegmentation;
    let mut seen = HashSet::new();
    let mut count = 0usize;
    let mut buf = String::new();
    loop {
        check(stop)?;
        buf.clear();
        if input.read_line(&mut buf)? == 0 {
            break;
        }
        let line = buf
            .strip_suffix("\n")
            .map(|v| v.strip_suffix('\r').unwrap_or(v))
            .unwrap_or(&buf);
        if key == "nonempty" {
            count += usize::from(!line.trim().is_empty());
        } else if key == "unique" {
            seen.insert(line.to_owned());
        } else {
            for word in line.unicode_words() {
                seen.insert(word.to_owned());
                if seen.len() > 1_000_000 {
                    return Err(tr("Překročen limit skriptu.").into());
                }
            }
        }
        if seen.len() > 1_000_000 {
            return Err(tr("Překročen limit skriptu.").into());
        }
    }
    Ok((count + seen.len()).to_string())
}

// Fuse the final aggregation for large attachments. Only split at line
// boundaries. A global set is necessary for duplicates across chunks.
fn reduce_recipe(mut input: impl BufRead, steps: &[String], stop: &AtomicBool) -> Result<String> {
    if let Some((head, tail)) = steps.split_first()
        && matches!(head.as_str(), "collect-rate" | "discounted-base")
    {
        let pair = rates::reduce(input, head == "discounted-base", stop)?;
        return run(tail, &pair);
    }
    let (last, prefix) = steps.split_last().ok_or(tr("Neznámý krok skriptu."))?;
    if !matches!(
        last.as_str(),
        "sort" | "unique" | "duplicates" | "line-counts"
    ) || !prefix.iter().all(|s| {
        matches!(
            s.as_str(),
            "trim" | "nonempty" | "lower" | "upper" | "sort" | "unique"
        )
    }) {
        return Err(tr("Pro tento skript je vstup příliš velký.").into());
    }
    let mut counts = std::collections::BTreeMap::<String, usize>::new();
    let mut duplicates = Vec::new();
    let mut chunk = String::new();
    let mut first = true;
    loop {
        check(stop)?;
        chunk.clear();
        while chunk.len() < 16384 && input.read_line(&mut chunk)? != 0 {}
        if chunk.is_empty() {
            break;
        }
        let text = if first {
            data::without_bom(&chunk)
        } else {
            &chunk
        };
        first = false;
        let part = run(prefix, text)?;
        for value in part.lines() {
            let n = counts.entry(value.to_owned()).or_default();
            *n += 1;
            if last == "duplicates" && *n == 2 {
                duplicates.push(value.to_owned())
            }
            if counts.len() > 1_000_000 {
                return Err(tr("Překročen limit skriptu.").into());
            }
        }
    }
    Ok(match last.as_str() {
        "duplicates" => duplicates.join("\n"),
        "line-counts" => counts
            .into_iter()
            .map(|(key, n)| format!("{n}\t{key}"))
            .collect::<Vec<_>>()
            .join("\n"),
        _ => counts.into_keys().collect::<Vec<_>>().join("\n"),
    })
}

impl Call<'_> {
    pub(crate) fn process_input(&self, db: &Store, paths: &[V], stop: &AtomicBool) -> Result<V> {
        let custom = load(db)?;
        let steps = self.steps(&custom)?;
        let key = steps.first().ok_or(tr("Neznámý krok skriptu."))?;
        let reduction = teachers::resolve(db, key)
            .and_then(|recipe| records::Reduction::for_steps(&recipe).map(|mode| (mode, recipe)));
        if paths.is_empty() && self.input.len() <= MAX && reduction.is_none() {
            return self.execute(db, &custom);
        }
        let mut file;
        let mut inline = self.input.as_bytes();
        let size;
        let reader: &mut dyn Read = if let [path] = paths {
            let path = Path::new(s(path));
            if !self.input.trim().is_empty() || !super::file_supported(path) {
                return Err(tr(TEXT_ONLY).into());
            }
            if !path.is_file() {
                return Err(tr("Neplatná hodnota.").into());
            }
            file = std::fs::File::open(path)?;
            size = file.metadata()?.len();
            &mut file
        } else if paths.is_empty() {
            size = self.input.len() as u64;
            &mut inline
        } else {
            return Err(tr(TEXT_ONLY).into());
        };
        if size > MAX_FILE {
            return Err(tr("Příloha může mít nejvýše 64 MiB.").into());
        }
        check(stop)?;
        let mut source = BufReader::new(reader.take(size + 1));
        let mut record = if let Some((mode, recipe)) = reduction {
            let out = mode.execute(&mut source, stop)?;
            if source.get_ref().limit() != 1 {
                return Err(tr("Neplatná hodnota.").into());
            }
            check(stop)?;
            if steps.len() == 1 {
                let len = recipe.len();
                self.finish(db, &custom, recipe, len, &out)?
            } else {
                self.finish(db, &custom, steps, 1, &out)?
            }
        } else if size <= MAX as u64 {
            let mut input = String::new();
            source.read_to_string(&mut input)?;
            if input.len() as u64 != size {
                return Err(tr("Neplatná hodnota.").into());
            }
            Call {
                keys: self.keys.clone(),
                input: &input,
            }
            .execute(db, &custom)?
        } else {
            let (out, start) = if matches!(
                steps[0].as_str(),
                "clean-codes"
                    | "duplicate-ids"
                    | "status-counts"
                    | "discount-tax"
                    | "tax-only"
                    | "total-share"
                    | "total-discount"
            ) {
                let recipe = teachers::resolve(db, &steps[0]).ok_or(tr("Neznámý krok skriptu."))?;
                (reduce_recipe(&mut source, &recipe, stop)?, 1)
            } else if fused(&steps) {
                (count_lines(&mut source, &steps[0], stop)?, steps.len())
            } else {
                (reduce(&mut source, &steps[0], stop)?, 1)
            };
            if steps[0] != "csv-headers" && source.get_ref().limit() != 1 {
                return Err(tr("Neplatná hodnota.").into());
            }
            check(stop)?;
            self.finish(db, &custom, steps, start, &out)?
        };
        record["inputBytes"] = json!(size);
        Ok(record)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lesson_signatures_are_only_consumed_at_the_start() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let db = Store::init(temp.path().join("profile"), None)?;
        let path = temp.path().join("export.txt");
        let stop = AtomicBool::new(false);
        for (command, body, expected) in [
            ("clean-codes", "ř3\nŘ3", "Ř3"),
            ("duplicate-ids", "J1\n\u{feff}J1\nA2\na2", "a2"),
            ("status-counts", "OK\nok", "2\tok"),
            ("event-export", "[\"Ž\",null,\"Ž\"]", "\"Ž\""),
            ("bytes", "ABC", "6"),
        ] {
            let text = format!("\u{feff}{body}");
            std::fs::write(&path, &text)?;
            let task = format!("/{command}");
            let record = parse(&task, true)
                .unwrap()
                .process_input(&db, &[json!(path)], &stop)?;
            assert_eq!(record["output"], expected, "{command}");
            assert_eq!(record["inputBytes"], text.len());
            assert_eq!(run(&[command.into()], &text)?, expected);
        }
        // Exactly 16 KiB including the first BOM, so the second marker
        // starts the next chunk and must survive as part of the value.
        let chunk = format!("\u{feff}{}\n\u{feff}ok\n", "ok\n".repeat(5460));
        let steps = teachers::resolve(&db, "status-counts").unwrap();
        assert_eq!(
            reduce_recipe(chunk.as_bytes(), &steps, &stop)?,
            "5460\tok\n1\t\u{feff}ok"
        );
        Ok(())
    }

    #[test]
    fn incomplete_exports_must_not_return_totals() -> Result<()> {
        let stop = AtomicBool::new(false);
        for broken in [
            "a;v\r\nabc;\"75",
            "a;v\n\"abc\"x;75",
            "a;v\n\"abc;75",
            "a;v\nabc;\"75\"\"",
        ] {
            for key in ["csv-stats", "csv-stats-grouped", "csv-count"] {
                assert!(
                    reduce(broken.as_bytes(), key, &stop).is_err(),
                    "{key} {broken:?}"
                );
            }
        }
        let csv = format!(
            "\u{feff}\"id\";value\r\n\"{}\"\"A\nB\";\"75\"\r\n",
            "a".repeat(8192)
        );
        assert_eq!(reduce(csv.as_bytes(), "csv-count", &stop)?, "1");
        let result = reduce(csv.as_bytes(), "csv-stats", &stop)?;
        assert_eq!(serde_json::from_str::<V>(&result)?["sum"], 75);
        let hidden = format!("id;CZK\n{}last;\"99", "v;10\n".repeat(49999));
        assert!(
            reduce(hidden.as_bytes(), "csv-stats", &stop)
                .unwrap_err()
                .to_string()
                .contains("#50001")
        );
        Ok(())
    }
    #[test]
    fn grouped_amounts_are_unambiguous() -> Result<()> {
        let key = "csv-stats-grouped";
        for (text, expected) in [
            ("-1 234 567,75", -1234567.75),
            ("+9 876.5", 9876.5),
            ("10 000", 10000.),
            ("1,23", 1.23),
        ] {
            assert_eq!(amount(key, text)?, expected);
        }
        for text in [
            "1 2",
            "12 34,50",
            "1  234",
            "1234 567",
            "1 234 567",
            "1 234,5 60",
            "12 345,",
            "1 234e4",
            "1,23 456",
        ] {
            assert!(amount(key, text).is_err(), "{text}");
        }
        assert!(amount("csv-stats", "1 234,50").is_err());
        Ok(())
    }
    #[test]
    fn large_file_and_history_are_kept_out_of_the_prompt() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("input.csv");
        let body = format!("ref;value\n{}", "\"INTERNAL;ID\";1,25\r\n".repeat(15_000));
        std::fs::write(&path, &body)?;
        let db = Store::init(dir.path().join("db"), None)?;
        let stop = AtomicBool::new(false);
        let thread = crate::id();
        let mut job = engine::Job {
            thread: thread.clone(),
            task: "Statistiky CSV".into(),
            settings: json!({"_documents":[path]}),
            ..Default::default()
        };
        let r = job.execute(&db, &stop, |_| {})?;
        assert_eq!(
            r["result"], r#"{"count":15000,"max":1.25,"mean":1.25,"min":1.25,"sum":18750}"#,
            "{r}"
        );
        assert!(!r.to_string().contains("INTERNAL"));
        job.settings = json!({});
        job.task = format!("/csv-stats: {body}");
        let inline = job.execute(&db, &stop, |_| {})?;
        assert_eq!(inline["result"], r["result"]);
        let history = crate::store::context_for(
            &[inline],
            &[],
            &V::Null,
            (&thread, "What was the total?"),
            "",
            false,
            None,
        );
        assert!(history.contains("18750") && !history.contains("INTERNAL") && history.len() < 500);
        job.task = format!("/upper: {}", "PRIVATE".repeat(1500));
        let big = job.execute(&db, &stop, |_| {})?;
        let history =
            crate::store::context_for(&[big], &[], &V::Null, (&thread, "next"), "", false, None);
        assert!(!history.contains("PRIVATE"));
        assert!(!db.0.join("usage.jsonl").exists());
        Ok(())
    }

    #[test]
    fn amounts_accept_a_single_utf8_signature_and_validate_the_last_row() -> Result<()> {
        let stop = AtomicBool::new(false);
        for key in ["sum", "min", "max", "mean", "range"] {
            let input = "\u{feff}2\r\n-4 9";
            assert_eq!(
                reduce(input.as_bytes(), key, &stop)?,
                run(&[key.to_owned()], "2 -4 9")?
            );
            for bad in ["\n\u{feff}2", "\u{feff}\u{feff}3", "3\n\u{feff}4"] {
                assert!(reduce(bad.as_bytes(), key, &stop).is_err());
                assert!(run(&[key.to_owned()], bad).is_err());
            }
        }
        let dbdir = tempfile::tempdir()?;
        let db = Store::init(dbdir.path().to_owned(), None)?;
        for (key, header, expected) in [
            ("total-share", "12.5%", "6250"),
            ("total-discount", "12.5%", "43750"),
            ("discount-tax", "12.5% 21%", "52937.5"),
            ("tax-only", "12.5% 21%", "9187.5"),
        ] {
            let input = format!("\u{feff}{header}\r\n{}", "1.25\r\n".repeat(40000));
            let small = format!("\u{feff}{header}\r\n50000");
            assert_eq!(run(&[key.to_owned()], &small)?, expected);
            let check = |input: &str, stop: &AtomicBool| {
                Call {
                    keys: vec![key.to_owned()],
                    input,
                }
                .process_input(&db, &[], stop)
            };
            assert_eq!(check(&input, &stop)?["output"], expected);
            assert!(check(&format!("{input}\u{feff}3"), &stop).is_err());
            assert!(check(&input, &AtomicBool::new(true)).is_err());
        }
        Ok(())
    }

    #[test]
    fn streaming_matches_plain_results_and_rejects_bad_rows() -> Result<()> {
        let stop = AtomicBool::new(false);
        let data = "12\r\n-4\n6;9\r\n";
        for key in [
            "sum", "min", "max", "range", "mean", "words", "chars", "bytes", "lines", "letters",
            "sha256",
        ] {
            assert_eq!(
                reduce(data.as_bytes(), key, &stop)?,
                run(&[key.to_owned()], data)?,
                "{key}"
            );
        }
        let csv = "id,value\n\"a\nb\",1\n\"b,b\",2\n";
        assert_eq!(reduce(csv.as_bytes(), "csv-count", &stop)?, "2");
        assert!(reduce(b"id,v\na,1\nb".as_slice(), "csv-stats", &stop).is_err());
        assert!(reduce(b"id,v\na,NaN".as_slice(), "csv-stats", &stop).is_err());
        assert!(reduce(data.as_bytes(), "sort", &stop).is_err());
        assert!(reduce(csv.as_bytes(), "csv-count", &AtomicBool::new(true)).is_err());
        Ok(())
    }
}
