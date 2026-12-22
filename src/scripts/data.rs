use super::*;

fn parse_json(s: &str) -> Result<V> {
    Ok(strict_json::parse(s)?)
}
fn array(s: &str) -> Result<Vec<V>> {
    Ok(strict_json::array(s)?)
}
fn obj(s: &str) -> Result<serde_json::Map<String, V>> {
    if let V::Object(o) = parse_json(s)? {
        Ok(o)
    } else {
        Err(tr("Očekávám objekt JSON.").into())
    }
}
// Some exporters add a single UTF-8 signature. Never strip it from
// subsequent records, identifiers or quoted JSON strings.
pub(super) fn without_bom(s: &str) -> &str {
    s.strip_prefix('\u{feff}').unwrap_or(s)
}
fn rows(s: &str) -> Result<Vec<Vec<&str>>> {
    let mut rows = Vec::<Vec<&str>>::new();
    for line in without_bom(s).lines() {
        let row: Vec<_> = line.split('\t').collect();
        if let Some(first) = rows.first()
            && row.len() != first.len()
        {
            return Err(tr("Řádky mají různý počet sloupců.").into());
        }
        rows.push(row);
    }
    if rows.is_empty() {
        return Err(tr("Chybí vstup pro skript.").into());
    }
    Ok(rows)
}
fn csv_cell(v: &str) -> String {
    if v.contains([',', '"', '\r', '\n']) {
        format!("\"{}\"", v.replace('"', "\"\""))
    } else {
        v.into()
    }
}
fn table(s: &str) -> Result<String> {
    let rows = rows(s)?;
    let mut out = String::new();
    for (i, row) in rows.iter().enumerate() {
        out.push_str("| ");
        out.push_str(
            &row.iter()
                .map(|c| c.replace('\\', "\\\\").replace('|', "\\|"))
                .collect::<Vec<_>>()
                .join(" | "),
        );
        out.push_str(" |\n");
        if i == 0 {
            out.push_str(&"| --- ".repeat(row.len()));
            out.push_str("|\n")
        }
    }
    out.pop();
    Ok(out)
}
pub(super) fn check_headers(headers: &[&str]) -> Result<()> {
    let mut seen = HashSet::new();
    if headers
        .iter()
        .any(|h| h.trim().is_empty() || !seen.insert(h))
    {
        return Err(tr("Neplatná hlavička tabulky.").into());
    }
    Ok(())
}
fn records(s: &str) -> Result<String> {
    let mut rows = rows(s)?.into_iter();
    let headers = rows.next().unwrap();
    check_headers(&headers)?;
    // Avoid expanding a long heading once per row beyond the script limit.
    let mut out = String::from("[");
    for row in rows {
        if out.len() > 1 {
            out.push(',')
        }
        let object: V = headers
            .iter()
            .zip(row)
            .map(|(&key, value)| (key, json!(value)))
            .collect();
        out.push_str(&object.to_string());
        if out.len() >= MAX {
            return Err(tr("Překročen limit skriptu.").into());
        }
    }
    out.push(']');
    Ok(out)
}

pub(super) const ITEMS: &[Operation] = &[
    tool!(
        "json-keys",
        "Vypiš klíče objektu JSON",
        "{\"b\":2,\"a\":1}",
        "a\nb",
        |s| Ok(obj(s)?.keys().cloned().collect::<Vec<_>>().join("\n"))
    ),
    tool!(
        "json-values",
        "Vypiš hodnoty objektu JSON jako pole",
        "{\"a\":1,\"b\":2}",
        "[1,2]",
        |s| Ok(V::Array(obj(s)?.into_iter().map(|(_, v)| v).collect()).to_string())
    ),
    tool!(
        "json-size",
        "Spočítej prvky pole JSON",
        "[true,null,3]",
        "3",
        |s| Ok(array(s)?.len().to_string())
    ),
    tool!(
        "json-quote",
        "Převeď text na řetězec JSON",
        "A\nB",
        "\"A\\nB\"",
        |s| Ok(serde_json::to_string(s)?)
    ),
    tool!(
        "json-unquote",
        "Dekóduj řetězec JSON",
        "\"A\\nB\"",
        "A\nB",
        |s| Ok(serde_json::from_str::<String>(s)?)
    ),
    tool!(
        "json-lines",
        "Převeď pole JSON na JSONL",
        "[1,{\"b\":2}]",
        "1\n{\"b\":2}",
        |s| Ok(array(s)?
            .iter()
            .map(V::to_string)
            .collect::<Vec<_>>()
            .join("\n"))
    ),
    tool!(
        "from-jsonl",
        "Převeď JSONL na pole JSON",
        "{\"a\":1}\n2",
        "[{\"a\":1},2]",
        |s| Ok(V::Array(
            without_bom(s)
                .lines()
                .filter(|l| !l.trim().is_empty())
                .map(parse_json)
                .collect::<Result<Vec<_>>>()?
        )
        .to_string())
    ),
    tool!(
        "lines-json",
        "Převeď řádky na pole řetězců JSON",
        "A\nB",
        "[\"A\",\"B\"]",
        |s| Ok(serde_json::to_string(&s.lines().collect::<Vec<_>>())?)
    ),
    tool!(
        "json-join",
        "Spoj pole řetězců JSON po řádcích",
        "[\"A\",\"B\"]",
        "A\nB",
        |s| Ok(serde_json::from_str::<Vec<String>>(s)?.join("\n"))
    ),
    tool!(
        "json-compact",
        "Odstraň položky null z pole JSON",
        "[1,null,false,0]",
        "[1,false,0]",
        |s| Ok(V::Array(array(s)?.into_iter().filter(|v| !v.is_null()).collect()).to_string())
    ),
    tool!(
        "json-unique",
        "Odstraň duplicity z pole JSON",
        "[2,1,2]",
        "[2,1]",
        |s| {
            let mut seen = HashSet::new();
            Ok(V::Array(
                array(s)?
                    .into_iter()
                    .filter(|v| seen.insert(v.to_string()))
                    .collect(),
            )
            .to_string())
        }
    ),
    tool!(
        "tsv-json",
        "Převeď TSV s hlavičkou na objekty JSON",
        "a\tb\n1\t2",
        "[{\"a\":\"1\",\"b\":\"2\"}]",
        records
    ),
    tool!(
        "tsv-csv",
        "Převeď TSV na CSV s čárkami",
        "X\tY,Z",
        "X,\"Y,Z\"",
        |s| Ok(rows(s)?
            .iter()
            .map(|r| r.iter().map(|v| csv_cell(v)).collect::<Vec<_>>().join(","))
            .collect::<Vec<_>>()
            .join("\n"))
    ),
    tool!(
        "tsv-md",
        "Převeď TSV na tabulku Markdown",
        "A\tB\n1\t2",
        "| A | B |\n| --- | --- |\n| 1 | 2 |",
        table
    ),
    tool!(
        "transpose",
        "Transponuj tabulku TSV",
        "a\tb\n1\t2",
        "a\t1\nb\t2",
        |s| {
            let rows = rows(s)?;
            Ok((0..rows[0].len())
                .map(|i| rows.iter().map(|r| r[i]).collect::<Vec<_>>().join("\t"))
                .collect::<Vec<_>>()
                .join("\n"))
        }
    ),
    tool!("columns", "Spočítej sloupce TSV", "a\tb\tc", "3", |s| Ok(
        rows(s)?[0].len().to_string()
    )),
    tool!(
        "first-column",
        "Vypiš první sloupec TSV",
        "a\tb\n1\t2",
        "a\n1",
        |s| Ok(rows(s)?.iter().map(|r| r[0]).collect::<Vec<_>>().join("\n"))
    ),
    tool!(
        "last-column",
        "Vypiš poslední sloupec TSV",
        "a\tb\n1\t2",
        "b\n2",
        |s| Ok(rows(s)?
            .iter()
            .map(|r| r[r.len() - 1])
            .collect::<Vec<_>>()
            .join("\n"))
    ),
];
