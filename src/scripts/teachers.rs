//! Only a fixed, synthetic exercise sheet crosses the provider boundary.
//! The portable result contains checked operation names, never model text.
use super::*;
use std::sync::atomic::AtomicBool;

const FILE: &str = "learned-procedures.json";
const TEACHERS: [(&str, &str); 2] = [("claude", "sonnet"), ("chatgpt", "gpt-6.2-sol")];

// These lessons start with generic text/array operators. Consume the file
// signature here so raw byte commands and subsequent rows stay unchanged.
// Tabular and numeric parsers already handle their own first line.
pub(super) fn lesson_input<'a>(key: &str, text: &'a str) -> &'a str {
    match key {
        "clean-codes" | "duplicate-ids" | "status-counts" | "event-export" => {
            data::without_bom(text)
        }
        _ => text,
    }
}

macro_rules! lesson {
    ($id:literal,$desc:literal,$input:literal,$out:literal,[$($alias:literal),*]) => {
        op!($id,$desc,$input,$out,[$($alias),*], |text| {
            let steps = BUNDLED.get($id).ok_or("Missing verified procedure")?;
            if let Some(mode)=records::Reduction::for_steps(steps) {
                mode.execute(text.as_bytes(),&AtomicBool::new(false))
            } else {
                run(steps,lesson_input($id,text))
            }
        })
    };
}
pub(super) const ITEMS: &[Operation] = &[
    lesson!(
        "clean-codes",
        "Očisti kódy, převeď na velká písmena a seřaď bez duplicit",
        " b2 \nA1\nB2\n \n",
        "A1\nB2",
        [
            "očisti a seřaď skladové kódy",
            "clean and sort product codes",
            "skladové kódy očisti a seřaď",
            "clean and sort the product codes"
        ]
    ),
    lesson!(
        "duplicate-ids",
        "Vypiš opakovaná ID malými písmeny v pořadí druhého výskytu",
        "A\nB\nb\nA\nb",
        "b\na",
        [
            "najdi duplicitní ID bez ohledu na velikost písmen",
            "find duplicate ids ignoring case",
            "bez ohledu na velikost písmen najdi duplicitní ID",
            "ignoring case, find duplicate IDs"
        ]
    ),
    lesson!(
        "status-counts",
        "Spočítej výskyty stavů bez ohledu na velikost písmen",
        " OK \nfail\nok",
        "1\tfail\n2\tok",
        [
            "spočítej výskyty stavů",
            "count statuses ignoring case",
            "spočítej četnosti stavů",
            "ignoring case, count statuses"
        ]
    ),
    lesson!(
        "event-count",
        "Spočítej unikátní události v JSONL bez null",
        "null\n{\"id\":1}\n{\"id\":1}\n0",
        "2",
        [
            "spočítej unikátní události v JSONL",
            "count distinct non-null jsonl events",
            "v JSONL spočítej unikátní události bez null",
            "count unique non-null JSONL events"
        ]
    ),
    lesson!(
        "event-export",
        "Převeď pole JSON na JSONL bez duplicit a null",
        "[null,1,1,0,false]",
        "1\n0\nfalse",
        [
            "exportuj unikátní události do JSONL",
            "export unique non-null json events to jsonl",
            "pole JSON převeď na JSONL bez duplicit a null"
        ]
    ),
    lesson!(
        "tsv-export",
        "Převeď TSV s hlavičkou na JSONL bez duplicit",
        "id\nx\nx\ny",
        "{\"id\":\"x\"}\n{\"id\":\"y\"}",
        [
            "převeď TSV na JSONL bez duplicit",
            "convert tsv to deduplicated jsonl",
            "TSV převeď na JSONL bez duplicit",
            "convert TSV to JSONL without duplicates"
        ]
    ),
    lesson!(
        "stock-net",
        "Sečti skladové pohyby z JSONL podle sku bez opakovaných id",
        "null\n{\"id\":\"01\",\"sku\":\"A\",\"qty\":9}\n{\"id\":\"01\",\"sku\":\"A\",\"qty\":9}\n{\"id\":\"02\",\"sku\":\"A\",\"qty\":-4}",
        r#"{"A":5}"#,
        [
            "spočítej čisté pohyby skladu z JSONL",
            "net stock movements by sku from jsonl"
        ]
    ),
    lesson!(
        "stock-net-tsv",
        "Sečti skladové pohyby z TSV podle sku bez opakovaných id",
        "id\tsku\tqty\nx\tB\t8\ny\tB\t-5\nx\tB\t8",
        r#"{"B":3}"#,
        [
            "spočítej čisté pohyby skladu z TSV",
            "net stock movements by sku from tsv"
        ]
    ),
    lesson!(
        "team-errors",
        "Spočítej chyby z JSONL podle team bez opakovaných id",
        "null\n{\"id\":\"a\",\"team\":\"L1\",\"status\":\"ok\"}\n{\"id\":\"b\",\"team\":\"L1\",\"status\":\"error\"}\n{\"id\":\"b\",\"team\":\"L1\",\"status\":\"error\"}",
        r#"{"L1":1}"#,
        [
            "spočítej chyby podle týmu z JSONL",
            "count unique errors per team from jsonl"
        ]
    ),
    lesson!(
        "team-errors-tsv",
        "Spočítej chyby z TSV podle team bez opakovaných id",
        "id\tteam\tstatus\na\tOps\tok\nb\tWeb\terror\nb\tWeb\terror",
        r#"{"Web":1}"#,
        [
            "spočítej chyby podle týmu z TSV",
            "count unique errors per team from tsv"
        ]
    ),
    lesson!(
        "mass-net",
        "Sečti čistou změnu hmotnosti podle sku v gramech z JSONL",
        "null\n{\"id\":\"01\",\"sku\":\"A\",\"qty\":3,\"unit\":\"kg\"}\n{\"id\":\"2\",\"sku\":\"A\",\"qty\":-120,\"unit\":\"g\"}\n{\"id\":\"2\",\"sku\":\"A\",\"qty\":-120,\"unit\":\"g\"}",
        r#"{"A":2880}"#,
        [
            "spočítej čistý pohyb v gramech podle sku z JSONL",
            "net grams by sku from JSONL"
        ]
    ),
    lesson!(
        "mass-net-tsv",
        "Sečti čistou změnu hmotnosti podle sku v gramech z TSV",
        "id\tsku\tqty\tunit\n01\tA\t3\tkg\n2\tA\t-120\tg\n2\tA\t-120\tg",
        r#"{"A":2880}"#,
        [
            "spočítej čistý pohyb v gramech podle sku z TSV",
            "net grams by sku from TSV"
        ]
    ),
    lesson!(
        "mass-returns",
        "Sečti vrácenou hmotnost podle sku v gramech z JSONL",
        "null\n{\"id\":\"01\",\"sku\":\"A\",\"qty\":3,\"unit\":\"kg\"}\n{\"id\":\"2\",\"sku\":\"A\",\"qty\":-120,\"unit\":\"g\"}\n{\"id\":\"2\",\"sku\":\"A\",\"qty\":-120,\"unit\":\"g\"}",
        r#"{"A":120}"#,
        [
            "spočítej hmotnost vratek v gramech podle sku z JSONL",
            "total returned grams by sku from JSONL"
        ]
    ),
    lesson!(
        "mass-returns-tsv",
        "Sečti vrácenou hmotnost podle sku v gramech z TSV",
        "id\tsku\tqty\tunit\n01\tA\t3\tkg\n2\tA\t-120\tg\n2\tA\t-120\tg",
        r#"{"A":120}"#,
        [
            "spočítej hmotnost vratek v gramech podle sku z TSV",
            "total returned grams by sku from TSV"
        ]
    ),
    lesson!(
        "total-share",
        "Vypočítej podíl ze součtu částek se sazbou na prvním řádku",
        "15%\n35 5",
        "6",
        [
            "spočítej procentní podíl ze součtu",
            "calculate percentage share of sum"
        ]
    ),
    lesson!(
        "total-discount",
        "Vypočítej cenu po slevě ze součtu částek se sazbou na prvním řádku",
        "15%\n35 5",
        "34",
        ["spočítej součet po slevě", "calculate discounted total"]
    ),
    lesson!(
        "discount-tax",
        "Spočítej cenu po slevě včetně daně na dvě desetinná místa",
        "15% 21%\n35 5",
        "41.14",
        [
            "spočítej cenu po slevě včetně daně na setiny",
            "calculate discounted total including tax rounded to cents"
        ]
    ),
    lesson!(
        "tax-only",
        "Spočítej samotnou daň po slevě na dvě desetinná místa",
        "15% 21%\n35 5",
        "7.14",
        [
            "spočítej samotnou daň po slevě na setiny",
            "calculate tax alone after discount rounded to cents"
        ]
    ),
    lesson!(
        "invoice-total-tsv",
        "Spočítej celkovou cenu faktury z TSV po slevách na položkách bez duplicitních ID",
        "id\tamount\tcurrency\tdiscount\ttax\nA\t10\tCZK\t10%\t21%\nB\t5\tCZK\t20%\t21%",
        "15.73",
        [
            "spočítej celkovou cenu faktury po slevách z TSV",
            "calculate invoice total including tax after line discounts from TSV"
        ]
    ),
    lesson!(
        "invoice-tax-tsv",
        "Spočítej daň z faktury z TSV po slevách na položkách bez duplicitních ID",
        "id\tamount\tcurrency\tdiscount\ttax\nA\t10\tCZK\t10%\t21%\nB\t5\tCZK\t20%\t21%",
        "2.73",
        [
            "spočítej daň z faktury po slevách z TSV",
            "calculate invoice tax only after line discounts from TSV"
        ]
    ),
    lesson!(
        "invoice-total-jsonl",
        "Spočítej celkovou cenu faktury z JSONL po slevách na položkách bez duplicitních ID",
        "null\n{\"id\":\"A\",\"amount\":\"10\",\"currency\":\"CZK\",\"discount\":\"10%\",\"tax\":\"21%\"}\n{\"id\":\"B\",\"amount\":\"5\",\"currency\":\"CZK\",\"discount\":\"20%\",\"tax\":\"21%\"}",
        "15.73",
        [
            "spočítej celkovou cenu faktury po slevách z JSONL",
            "calculate invoice total including tax after line discounts from JSONL"
        ]
    ),
    lesson!(
        "invoice-tax-jsonl",
        "Spočítej daň z faktury z JSONL po slevách na položkách bez duplicitních ID",
        "null\n{\"id\":\"A\",\"amount\":\"10\",\"currency\":\"CZK\",\"discount\":\"10%\",\"tax\":\"21%\"}\n{\"id\":\"B\",\"amount\":\"5\",\"currency\":\"CZK\",\"discount\":\"20%\",\"tax\":\"21%\"}",
        "2.73",
        [
            "spočítej daň z faktury po slevách z JSONL",
            "calculate invoice tax only after line discounts from JSONL"
        ]
    ),
    lesson!(
        "error-mass-jsonl",
        "Spočítej čistou hmotnost pohybů se stavem error v gramech podle SKU z JSONL bez duplicitních ID",
        "null\n{\"id\":\"a\",\"sku\":\"A\",\"qty\":\"-2\",\"unit\":\"kg\",\"status\":\"error\"}\n{\"id\":\"a\",\"sku\":\"A\",\"qty\":\"-2\",\"unit\":\"kg\",\"status\":\"error\"}\n{\"id\":\"b\",\"sku\":\"A\",\"qty\":\"3\",\"unit\":\"g\",\"status\":\"error\"}\n{\"id\":\"c\",\"sku\":\"B\",\"qty\":\"-5\",\"unit\":\"t\",\"status\":\"ok\"}",
        "{\"A\":-1997}",
        [
            "spočítej čistou hmotnost pohybů se stavem error z JSONL podle sku v gramech",
            "net mass in grams by sku for error rows from JSONL"
        ]
    ),
    lesson!(
        "error-returns-jsonl",
        "Spočítej hmotnost vratek se stavem error v gramech podle SKU z JSONL bez duplicitních ID",
        "null\n{\"id\":\"a\",\"sku\":\"A\",\"qty\":\"-2\",\"unit\":\"kg\",\"status\":\"error\"}\n{\"id\":\"a\",\"sku\":\"A\",\"qty\":\"-2\",\"unit\":\"kg\",\"status\":\"error\"}\n{\"id\":\"b\",\"sku\":\"A\",\"qty\":\"3\",\"unit\":\"g\",\"status\":\"error\"}\n{\"id\":\"c\",\"sku\":\"B\",\"qty\":\"-5\",\"unit\":\"t\",\"status\":\"ok\"}",
        "{\"A\":2000}",
        [
            "spočítej hmotnost vratek se stavem error z JSONL podle sku v gramech",
            "returned mass in grams by sku for error rows from JSONL"
        ]
    ),
    lesson!(
        "error-mass-tsv",
        "Spočítej čistou hmotnost pohybů se stavem error v gramech podle SKU z TSV bez duplicitních ID",
        "id\tsku\tqty\tunit\tstatus\na\tA\t-2\tkg\terror\na\tA\t-2\tkg\terror\nb\tA\t3\tg\terror\nc\tB\t-5\tt\tok",
        "{\"A\":-1997}",
        [
            "spočítej čistou hmotnost pohybů se stavem error z TSV podle sku v gramech",
            "net mass in grams by sku for error rows from TSV"
        ]
    ),
    lesson!(
        "error-returns-tsv",
        "Spočítej hmotnost vratek se stavem error v gramech podle SKU z TSV bez duplicitních ID",
        "id\tsku\tqty\tunit\tstatus\na\tA\t-2\tkg\terror\na\tA\t-2\tkg\terror\nb\tA\t3\tg\terror\nc\tB\t-5\tt\tok",
        "{\"A\":2000}",
        [
            "spočítej hmotnost vratek se stavem error z TSV podle sku v gramech",
            "returned mass in grams by sku for error rows from TSV"
        ]
    ),
    lesson!(
        "team-returns-jsonl",
        "Spočítej počet všech vratek podle týmu z JSONL bez duplicitních ID",
        "null\n{\"id\":\"a\",\"team\":\"A1\",\"sku\":\"X\",\"qty\":\"-3\",\"unit\":\"kg\",\"status\":\"error\"}\n{\"id\":\"a\",\"team\":\"A1\",\"sku\":\"X\",\"qty\":\"-3\",\"unit\":\"kg\",\"status\":\"error\"}\n{\"id\":\"b\",\"team\":\"A1\",\"sku\":\"Y\",\"qty\":\"4\",\"unit\":\"t\",\"status\":\"error\"}\n{\"id\":\"c\",\"team\":\"B2\",\"sku\":\"X\",\"qty\":\"-4\",\"unit\":\"g\",\"status\":\"ok\"}",
        "{\"A1\":1,\"B2\":1}",
        [
            "spočítej počet všech vratek podle týmu z JSONL",
            "count all returns by team from JSONL"
        ]
    ),
    lesson!(
        "team-error-returns-jsonl",
        "Spočítej počet vratek se stavem error podle týmu z JSONL bez duplicitních ID",
        "null\n{\"id\":\"a\",\"team\":\"A1\",\"sku\":\"X\",\"qty\":\"-3\",\"unit\":\"kg\",\"status\":\"error\"}\n{\"id\":\"a\",\"team\":\"A1\",\"sku\":\"X\",\"qty\":\"-3\",\"unit\":\"kg\",\"status\":\"error\"}\n{\"id\":\"b\",\"team\":\"A1\",\"sku\":\"Y\",\"qty\":\"4\",\"unit\":\"t\",\"status\":\"error\"}\n{\"id\":\"c\",\"team\":\"B2\",\"sku\":\"X\",\"qty\":\"-4\",\"unit\":\"g\",\"status\":\"ok\"}",
        "{\"A1\":1}",
        [
            "spočítej počet vratek se stavem error podle týmu z JSONL",
            "count error returns by team from JSONL"
        ]
    ),
    lesson!(
        "team-returns-tsv",
        "Spočítej počet všech vratek podle týmu z TSV bez duplicitních ID",
        "id\tteam\tsku\tqty\tunit\tstatus\na\tA1\tX\t-3\tkg\terror\na\tA1\tX\t-3\tkg\terror\nb\tA1\tY\t4\tt\terror\nc\tB2\tX\t-4\tg\tok",
        "{\"A1\":1,\"B2\":1}",
        [
            "spočítej počet všech vratek podle týmu z TSV",
            "count all returns by team from TSV"
        ]
    ),
    lesson!(
        "team-error-returns-tsv",
        "Spočítej počet vratek se stavem error podle týmu z TSV bez duplicitních ID",
        "id\tteam\tsku\tqty\tunit\tstatus\na\tA1\tX\t-3\tkg\terror\na\tA1\tX\t-3\tkg\terror\nb\tA1\tY\t4\tt\terror\nc\tB2\tX\t-4\tg\tok",
        "{\"A1\":1}",
        [
            "spočítej počet vratek se stavem error podle týmu z TSV",
            "count error returns by team from TSV"
        ]
    ),
    lesson!(
        "sla-count-jsonl",
        "Spočítej počet překročení limitu SLA podle týmu z JSONL bez duplicitních ID",
        "null\n{\"id\":\"a\",\"team\":\"A1\",\"duration\":31,\"unit\":\"min\",\"limit\":1800,\"limitUnit\":\"s\"}\n{\"id\":\"b\",\"team\":\"B2\",\"duration\":60,\"unit\":\"s\",\"limit\":1,\"limitUnit\":\"min\"}\n{\"id\":\"a\",\"team\":\"A1\",\"duration\":31,\"unit\":\"min\",\"limit\":1800,\"limitUnit\":\"s\"}",
        "{\"A1\":1}",
        [
            "spočítej počet překročení limitu SLA podle týmu z JSONL",
            "number of SLA breaches by team from JSONL"
        ]
    ),
    lesson!(
        "sla-excess-jsonl",
        "Spočítej celkový čas nad limitem SLA v milisekundách podle týmu z JSONL bez duplicitních ID",
        "null\n{\"id\":\"a\",\"team\":\"A1\",\"duration\":31,\"unit\":\"min\",\"limit\":1800,\"limitUnit\":\"s\"}\n{\"id\":\"b\",\"team\":\"B2\",\"duration\":60,\"unit\":\"s\",\"limit\":1,\"limitUnit\":\"min\"}\n{\"id\":\"a\",\"team\":\"A1\",\"duration\":31,\"unit\":\"min\",\"limit\":1800,\"limitUnit\":\"s\"}",
        "{\"A1\":60000}",
        [
            "spočítej celkový čas nad limitem SLA v milisekundách podle týmu z JSONL",
            "total SLA overrun in milliseconds by team from JSONL"
        ]
    ),
    lesson!(
        "sla-count-tsv",
        "Spočítej počet překročení limitu SLA podle týmu z TSV bez duplicitních ID",
        "id\tteam\tduration\tunit\tlimit\tlimitUnit\na\tA1\t31\tmin\t1800\ts\nb\tB2\t60\ts\t1\tmin\na\tA1\t31\tmin\t1800\ts",
        "{\"A1\":1}",
        [
            "spočítej počet překročení limitu SLA podle týmu z TSV",
            "number of SLA breaches by team from TSV"
        ]
    ),
    lesson!(
        "sla-excess-tsv",
        "Spočítej celkový čas nad limitem SLA v milisekundách podle týmu z TSV bez duplicitních ID",
        "id\tteam\tduration\tunit\tlimit\tlimitUnit\na\tA1\t31\tmin\t1800\ts\nb\tB2\t60\ts\t1\tmin\na\tA1\t31\tmin\t1800\ts",
        "{\"A1\":60000}",
        [
            "spočítej celkový čas nad limitem SLA v milisekundách podle týmu z TSV",
            "total SLA overrun in milliseconds by team from TSV"
        ]
    ),
    lesson!(
        "sla-error-count-jsonl",
        "Spočítej počet překročení limitu SLA u požadavků se stavem error podle týmu z JSONL bez duplicitních ID",
        "null\n{\"duration\":12,\"id\":\"x\",\"limit\":700,\"limitUnit\":\"s\",\"status\":\"error\",\"team\":\"A\",\"unit\":\"min\"}\n{\"duration\":7,\"id\":\"y\",\"limit\":5,\"limitUnit\":\"min\",\"status\":\"ok\",\"team\":\"B\",\"unit\":\"h\"}\n{\"duration\":10,\"id\":\"z\",\"limit\":10000,\"limitUnit\":\"ms\",\"status\":\"error\",\"team\":\"C\",\"unit\":\"s\"}\n{\"duration\":12,\"id\":\"x\",\"limit\":700,\"limitUnit\":\"s\",\"status\":\"error\",\"team\":\"A\",\"unit\":\"min\"}",
        "{\"A\":1}",
        [
            "spočítej počet překročení limitu SLA u požadavků se stavem error podle týmu z JSONL",
            "number of SLA breaches for tickets with status error by team from JSONL"
        ]
    ),
    lesson!(
        "sla-error-excess-jsonl",
        "Spočítej celkový čas nad limitem SLA v milisekundách u požadavků se stavem error podle týmu z JSONL bez duplicitních ID",
        "null\n{\"duration\":12,\"id\":\"x\",\"limit\":700,\"limitUnit\":\"s\",\"status\":\"error\",\"team\":\"A\",\"unit\":\"min\"}\n{\"duration\":7,\"id\":\"y\",\"limit\":5,\"limitUnit\":\"min\",\"status\":\"ok\",\"team\":\"B\",\"unit\":\"h\"}\n{\"duration\":10,\"id\":\"z\",\"limit\":10000,\"limitUnit\":\"ms\",\"status\":\"error\",\"team\":\"C\",\"unit\":\"s\"}\n{\"duration\":12,\"id\":\"x\",\"limit\":700,\"limitUnit\":\"s\",\"status\":\"error\",\"team\":\"A\",\"unit\":\"min\"}",
        "{\"A\":20000}",
        [
            "spočítej celkový čas nad limitem SLA v milisekundách u požadavků se stavem error podle týmu z JSONL",
            "total SLA overrun in milliseconds for tickets with status error by team from JSONL"
        ]
    ),
    lesson!(
        "sla-error-count-tsv",
        "Spočítej počet překročení limitu SLA u požadavků se stavem error podle týmu z TSV bez duplicitních ID",
        "id\tteam\tduration\tunit\tlimit\tlimitUnit\tstatus\nx\tA\t12\tmin\t700\ts\terror\ny\tB\t7\th\t5\tmin\tok\nz\tC\t10\ts\t10000\tms\terror\nx\tA\t12\tmin\t700\ts\terror",
        "{\"A\":1}",
        [
            "spočítej počet překročení limitu SLA u požadavků se stavem error podle týmu z TSV",
            "number of SLA breaches for tickets with status error by team from TSV"
        ]
    ),
    lesson!(
        "sla-error-excess-tsv",
        "Spočítej celkový čas nad limitem SLA v milisekundách u požadavků se stavem error podle týmu z TSV bez duplicitních ID",
        "id\tteam\tduration\tunit\tlimit\tlimitUnit\tstatus\nx\tA\t12\tmin\t700\ts\terror\ny\tB\t7\th\t5\tmin\tok\nz\tC\t10\ts\t10000\tms\terror\nx\tA\t12\tmin\t700\ts\terror",
        "{\"A\":20000}",
        [
            "spočítej celkový čas nad limitem SLA v milisekundách u požadavků se stavem error podle týmu z TSV",
            "total SLA overrun in milliseconds for tickets with status error by team from TSV"
        ]
    ),
];

const VOCABULARY: &str = r#"Return only a JSON object mapping each requested ID to an array of 2-8 distinct operation names. Use minimal pipelines. The output of each operation becomes the next input. No code, prose or markdown.
Available line operations: nonempty (drop whitespace-only lines), trim (per line), upper, lower, unique (first occurrences), sort (ascending), duplicates (each repeated value once in order of second occurrence), line-counts (sorted by label, count TAB label).
Available data operations: json-size (array length), json-lines (array to JSONL), json-compact (remove nulls from array), json-unique (deduplicate array, stable), from-jsonl (parse JSONL into array), tsv-json (TSV with header to array of objects).
Record operations require arrays of objects, no nulls: distinct-id (deduplicate exact retries by id and reject any conflicting payload), sum-qty (sum signed qty by sku into an object), errors-only (keep status=error rows, reject statuses other than ok or error), count-teams (count records by team into an object).
Mass operations on arrays: to-grams (validate all rows including sku and signed integer qty, convert qty from unit g/kg/t to grams), returns-only (keep only negative qty movements and replace qty with its positive magnitude).
Rate operations: collect-rate (read a percentage on the first line and a list of amounts below, produce rate in basis points and sum in hundredths); remaining-rate (replace rate by 100% minus rate, preserve sum); apply-rate (take this pair of integers and output the exact decimal share of the sum).
Dual-rate operations: discounted-base (read discount% tax% on line one and amounts below, produce tax rate in basis points and unrounded discounted sum in millionths); include-base (add 10000 to the basis points in this pair, preserve millionths); rate-rounded (multiply the millionths by the basis point rate and return decimal amount rounded to cents, ties away from zero).
Invoice operation on arrays: invoice-base (validate amount, currency, discount and tax string fields, require one currency and tax rate, apply each line discount, return tax in basis points and sum in millionths without rounding, no deduplication).
SLA operations on arrays: sla-late (validate team and nonnegative duration/unit and limit/limitUnit, convert to ms, keep only strictly late rows, output team and excessMs), sla-status-late (same as sla-late but validate EVERY status before selecting late tickets and keep status with team and excessMs), sum-excess (sum excessMs by team into an object).
Tasks:
"#;

fn exercise(id: &str) -> Result<&'static str> {
    Ok(match id {
        "clean-codes" => {
            "Return distinct uppercased product codes in ascending order, ignoring empty lines and surrounding whitespace."
        }
        "duplicate-ids" => {
            "Return only recurring IDs ignoring case, once in lowercase, in order of second occurrence. Ignore empty lines and surrounding whitespace."
        }
        "status-counts" => {
            "Count statuses ignoring case, one count TAB lowercase label per line sorted by label. Ignore empty lines and surrounding whitespace."
        }
        "event-count" => "Number of distinct non-null events in a JSONL file.",
        "event-export" => {
            "JSON array to JSONL retaining first occurrence of each distinct non-null value."
        }
        "tsv-export" => {
            "TSV with header to JSONL retaining first occurrence of every distinct record."
        }
        "stock-net" => {
            "JSONL movements, ignoring null records. Compute net stock changes by sku (positive receipts, negative returns). Reject conflicting IDs and count exact retries once."
        }
        "stock-net-tsv" => {
            "Headered TSV movements. Compute net stock changes by sku (positive receipts, negative returns). Reject conflicting IDs and count exact retries once."
        }
        "team-errors" => {
            "JSONL incidents, ignoring null records. Count errors by team. Count exact retries only once, reject conflicting IDs even between ok and error."
        }
        "team-errors-tsv" => {
            "Headered TSV incidents. Count errors by team. Count exact retries only once, reject conflicting IDs even between ok and error."
        }
        "mass-net" => {
            "JSONL, ignoring null records. Signed integer qty and unit g, kg or t. Reject any conflicting id using the original payload, even equivalent weights. Count exact retries only once. Validate and convert every original movement to grams, including receipts. Report net signed grams by sku including zeros."
        }
        "mass-net-tsv" => {
            "Headered TSV. Signed integer qty and unit g, kg or t. Reject any conflicting id using the original payload, even equivalent weights. Count exact retries only once. Validate and convert every original movement to grams, including receipts. Report net signed grams by sku including zeros."
        }
        "mass-returns" => {
            "JSONL, ignoring null records. Signed integer qty and unit g, kg or t. Reject any conflicting id using the original payload, even equivalent weights. Count exact retries only once. Validate and convert every original movement to grams, including receipts. Total returned mass by sku in positive grams (negative movements only), omit groups without returns."
        }
        "mass-returns-tsv" => {
            "Headered TSV. Signed integer qty and unit g, kg or t. Reject any conflicting id using the original payload, even equivalent weights. Count exact retries only once. Validate and convert every original movement to grams, including receipts. Total returned mass by sku in positive grams (negative movements only), omit groups without returns."
        }
        "total-share" => {
            "First line is a percentage, below are amounts. Compute only this percentage of the sum, with no rounding."
        }
        "total-discount" => {
            "First line is a discount percentage, below are amounts. Return only the total after subtracting the discount, no rounding."
        }
        "discount-tax" => {
            "First line discount% tax%, remaining lines contain amounts. Apply the discount to their sum, add tax on this discounted sum and only then round the final total to cents, ties away from zero."
        }
        "tax-only" => {
            "First line discount% tax%, remaining lines contain amounts. Calculate just the tax on the discounted sum, rounded to cents, ties away from zero. Do not round the intermediate base."
        }
        "invoice-total-tsv" => {
            "Headered TSV. Invoice lines. Reject conflicting ids before calculations and count exact retries once. Apply individual discounts. Return total including tax, rounded to cents at the end."
        }
        "invoice-tax-tsv" => {
            "Headered TSV. Invoice lines. Reject conflicting ids before calculations and count exact retries once. Apply individual discounts. Return only tax on the discounted sum, rounded to cents at the end."
        }
        "invoice-total-jsonl" => {
            "JSONL with nulls to omit. Invoice lines. Reject conflicting ids before calculations and count exact retries once. Apply individual discounts. Return total including tax, rounded to cents at the end."
        }
        "invoice-tax-jsonl" => {
            "JSONL with nulls to omit. Invoice lines. Reject conflicting ids before calculations and count exact retries once. Apply individual discounts. Return only tax on the discounted sum, rounded to cents at the end."
        }
        "error-mass-jsonl" => {
            "JSONL with nulls to omit. Reject conflicting ids on original payload and count exact retries once. Validate and convert ALL rows to grams before filtering. Next validate every status, keeping only errors. Sum signed net grams by sku including zeros for these errors only."
        }
        "error-returns-jsonl" => {
            "JSONL with nulls to omit. Reject conflicting ids on original payload and count exact retries once. Validate and convert ALL rows to grams before filtering. Next validate every status, keeping only errors. Among these errors only, sum returned mass (negative movements only as positive grams) by sku, excluding groups without returns."
        }
        "error-mass-tsv" => {
            "Headered TSV. Reject conflicting ids on original payload and count exact retries once. Validate and convert ALL rows to grams before filtering. Next validate every status, keeping only errors. Sum signed net grams by sku including zeros for these errors only."
        }
        "error-returns-tsv" => {
            "Headered TSV. Reject conflicting ids on original payload and count exact retries once. Validate and convert ALL rows to grams before filtering. Next validate every status, keeping only errors. Among these errors only, sum returned mass (negative movements only as positive grams) by sku, excluding groups without returns."
        }
        "team-returns-jsonl" => {
            "JSONL with nulls to omit. Warehouse movements. Reject conflicting ids on original payload and count exact retries once. Validate and convert EVERY movement to grams before filtering. Ignore status entirely. Select negative movements only, then count the number of return events by team, not mass. Omit teams without qualifying events."
        }
        "team-error-returns-jsonl" => {
            "JSONL with nulls to omit. Warehouse movements. Reject conflicting ids on original payload and count exact retries once. Validate and convert EVERY movement to grams before filtering. Then validate every status and keep only errors before selecting returns. Select negative movements only, then count the number of return events by team, not mass. Omit teams without qualifying events."
        }
        "team-returns-tsv" => {
            "Headered TSV. Warehouse movements. Reject conflicting ids on original payload and count exact retries once. Validate and convert EVERY movement to grams before filtering. Ignore status entirely. Select negative movements only, then count the number of return events by team, not mass. Omit teams without qualifying events."
        }
        "team-error-returns-tsv" => {
            "Headered TSV. Warehouse movements. Reject conflicting ids on original payload and count exact retries once. Validate and convert EVERY movement to grams before filtering. Then validate every status and keep only errors before selecting returns. Select negative movements only, then count the number of return events by team, not mass. Omit teams without qualifying events."
        }
        "sla-count-jsonl" => {
            "JSONL with nulls to omit. Helpdesk tickets. First reject conflicting ids on the original payload and count exact retries once. Validate durations and limits with their own units. For strictly late tickets only, count late tickets by team, not milliseconds. Omit teams without breaches."
        }
        "sla-excess-jsonl" => {
            "JSONL with nulls to omit. Helpdesk tickets. First reject conflicting ids on the original payload and count exact retries once. Validate durations and limits with their own units. For strictly late tickets only, sum the excess milliseconds by team, not the entire duration. Omit teams without breaches."
        }
        "sla-count-tsv" => {
            "Headered TSV. Helpdesk tickets. First reject conflicting ids on the original payload and count exact retries once. Validate durations and limits with their own units. For strictly late tickets only, count late tickets by team, not milliseconds. Omit teams without breaches."
        }
        "sla-excess-tsv" => {
            "Headered TSV. Helpdesk tickets. First reject conflicting ids on the original payload and count exact retries once. Validate durations and limits with their own units. For strictly late tickets only, sum the excess milliseconds by team, not the entire duration. Omit teams without breaches."
        }
        "sla-error-count-jsonl" => {
            "JSONL with nulls to omit. Helpdesk tickets. First reject conflicting ids on original payload and count exact retries once. Validate EVERY status, duration and limit before filtering. Keep strictly late tickets with their status, then only status error. Count qualifying tickets by team. Omit teams without qualifying tickets."
        }
        "sla-error-excess-jsonl" => {
            "JSONL with nulls to omit. Helpdesk tickets. First reject conflicting ids on original payload and count exact retries once. Validate EVERY status, duration and limit before filtering. Keep strictly late tickets with their status, then only status error. Sum excess milliseconds by team. Omit teams without qualifying tickets."
        }
        "sla-error-count-tsv" => {
            "Headered TSV. Helpdesk tickets. First reject conflicting ids on original payload and count exact retries once. Validate EVERY status, duration and limit before filtering. Keep strictly late tickets with their status, then only status error. Count qualifying tickets by team. Omit teams without qualifying tickets."
        }
        "sla-error-excess-tsv" => {
            "Headered TSV. Helpdesk tickets. First reject conflicting ids on original payload and count exact retries once. Validate EVERY status, duration and limit before filtering. Keep strictly late tickets with their status, then only status error. Sum excess milliseconds by team. Omit teams without qualifying tickets."
        }
        _ => return Err("Unknown exercise".into()),
    })
}

// Held-out cases include empty input groups, unstable ordering, and values
// that look alike as text but have different JSON types.
fn checks(id: &str) -> &'static [(&'static str, &'static str)] {
    match id {
        "clean-codes" => &[
            (" č1 \r\n\t\n z3 \nČ1\n b\nZ3\n B ", "B\nZ3\nČ1"),
            (" \n\t", ""),
            ("z\na\nZ\n2\n10", "10\n2\nA\nZ"),
        ],
        "duplicate-ids" => &[
            ("  É \r\n  \n\t\nÉ\nq\n Q\né\nZ", "é\nq"),
            ("a\nB", ""),
            (" A\n \n a\n\t\nB\nA\nb", "a\nb"),
            (" Z\n a \n z \nA\nZ", "z\na"),
        ],
        "status-counts" => &[
            (
                " Žlutá \r\n \nžlutá\n hotovo \n\t\nHOTOVO\nA",
                "1\ta\n2\thotovo\n2\tžlutá",
            ),
            (" \n ", ""),
            ("y\ny\nz", "2\ty\n1\tz"),
        ],
        "event-count" => &[
            ("null\nfalse\n  0\n\"0\"\nfalse\n\n[]\n{}\nnull", "5"),
            ("null\nnull", "0"),
            ("{\"a\":2}\n{\"a\": 2}\n{\"a\":1}", "2"),
        ],
        "event-export" => &[
            (
                "[null,{},[],false,\"\",null,{},\"0\",0]",
                "{}\n[]\nfalse\n\"\"\n\"0\"\n0",
            ),
            ("[null]", ""),
            ("[{\"x\":\"Ž\"},{\"x\":\"Ž\"}]", "{\"x\":\"Ž\"}"),
        ],
        "tsv-export" => &[
            (
                "a\tb\r\n02\tŽ\r\n1\t\r\n02\tŽ\r\n02\tz",
                "{\"a\":\"02\",\"b\":\"Ž\"}\n{\"a\":\"1\",\"b\":\"\"}\n{\"a\":\"02\",\"b\":\"z\"}",
            ),
            ("x", ""),
            ("x\nA\na\nA", "{\"x\":\"A\"}\n{\"x\":\"a\"}"),
        ],
        "stock-net" => &[
            (
                "{\"id\":\"01\",\"sku\":\"Ž\",\"qty\":-3}\n{\"id\":\"1\",\"sku\":\"Ž\",\"qty\":-3}\n{\"id\":\"A\",\"sku\":\"a\",\"qty\":0}",
                r#"{"a":0,"Ž":-6}"#,
            ),
            ("null\nnull", "{}"),
        ],
        "stock-net-tsv" => &[
            (
                "qty\tid\tsku\r\n-2\tz\tQ\r\n-2\ty\tQ\r\n1\ta\tČ",
                r#"{"Q":-4,"Č":1}"#,
            ),
            ("id\tsku\tqty", "{}"),
        ],
        "team-errors" => &[
            (
                "{\"team\":\"CZ\",\"status\":\"error\",\"id\":\"a\"}\n{\"team\":\"CZ\",\"status\":\"error\",\"id\":\"b\"}",
                r#"{"CZ":2}"#,
            ),
            (
                "null\n{\"id\":\"a\",\"status\":\"ok\",\"team\":\"CZ\"}",
                "{}",
            ),
        ],
        "team-errors-tsv" => &[
            (
                "team\tid\tstatus\nCZ\t01\terror\nCZ\t1\terror\nEN\t2\tok",
                r#"{"CZ":2}"#,
            ),
            ("id\tteam\tstatus", "{}"),
        ],
        "mass-net" => &[
            (
                "null\n{\"id\":\"a\",\"sku\":\"Š\",\"qty\":-1,\"unit\":\"t\"}\n{\"id\":\"b\",\"sku\":\"Š\",\"qty\":-1,\"unit\":\"kg\"}\n{\"id\":\"d\",\"sku\":\"X\",\"qty\":13,\"unit\":\"g\"}\n{\"id\":\"a\",\"sku\":\"Š\",\"qty\":-1,\"unit\":\"t\"}\n{\"id\":\"c\",\"sku\":\"Š\",\"qty\":1,\"unit\":\"g\"}",
                r#"{"X":13,"Š":-1000999}"#,
            ),
            (
                "null\n{\"id\":\"a\",\"sku\":\"R\",\"qty\":1,\"unit\":\"kg\"}\n{\"id\":\"b\",\"sku\":\"R\",\"qty\":-1000,\"unit\":\"g\"}\n{\"id\":\"c\",\"sku\":\"A\",\"qty\":0,\"unit\":\"t\"}",
                r#"{"A":0,"R":0}"#,
            ),
        ],
        "mass-net-tsv" => &[
            (
                "id\tsku\tqty\tunit\na\tŠ\t-1\tt\nb\tŠ\t-1\tkg\nd\tX\t13\tg\na\tŠ\t-1\tt\nc\tŠ\t1\tg",
                r#"{"X":13,"Š":-1000999}"#,
            ),
            (
                "id\tsku\tqty\tunit\na\tR\t1\tkg\nb\tR\t-1000\tg\nc\tA\t0\tt",
                r#"{"A":0,"R":0}"#,
            ),
        ],
        "mass-returns" => &[
            (
                "null\n{\"id\":\"a\",\"sku\":\"Š\",\"qty\":-1,\"unit\":\"t\"}\n{\"id\":\"b\",\"sku\":\"Š\",\"qty\":-1,\"unit\":\"kg\"}\n{\"id\":\"d\",\"sku\":\"X\",\"qty\":13,\"unit\":\"g\"}\n{\"id\":\"a\",\"sku\":\"Š\",\"qty\":-1,\"unit\":\"t\"}\n{\"id\":\"c\",\"sku\":\"Š\",\"qty\":1,\"unit\":\"g\"}",
                r#"{"Š":1001000}"#,
            ),
            (
                "null\n{\"id\":\"a\",\"sku\":\"R\",\"qty\":1,\"unit\":\"kg\"}\n{\"id\":\"b\",\"sku\":\"R\",\"qty\":-1000,\"unit\":\"g\"}\n{\"id\":\"c\",\"sku\":\"A\",\"qty\":0,\"unit\":\"t\"}",
                r#"{"R":1000}"#,
            ),
        ],
        "mass-returns-tsv" => &[
            (
                "id\tsku\tqty\tunit\na\tŠ\t-1\tt\nb\tŠ\t-1\tkg\nd\tX\t13\tg\na\tŠ\t-1\tt\nc\tŠ\t1\tg",
                r#"{"Š":1001000}"#,
            ),
            (
                "id\tsku\tqty\tunit\na\tR\t1\tkg\nb\tR\t-1000\tg\nc\tA\t0\tt",
                r#"{"R":1000}"#,
            ),
        ],
        "total-share" => &[
            ("12,5 %\n-4.5 2,50", "-0.25"),
            ("0%\n12", "0"),
            ("100%\n34 66", "100"),
            ("0.01%\n0.01", "0.000001"),
        ],
        "total-discount" => &[
            ("12,5 %\n-4.5 2,50", "-1.75"),
            ("0%\n12", "12"),
            ("100%\n34 66", "0"),
            ("0.01%\n0.01", "0.009999"),
        ],
        "discount-tax" => &[
            ("12,5 % 21 %\n100 -0,05", "105.82"),
            ("50% 0%\n-1.01", "-0.51"),
            ("12.5% 14%\n0.04", "0.04"),
            ("0% 50%\n0.01", "0.02"),
            ("100% 21%\n34 66", "0"),
        ],
        "tax-only" => &[
            ("12,5 % 21 %\n100 -0,05", "18.37"),
            ("50% 0%\n-1.01", "0"),
            ("12.5% 14%\n0.04", "0"),
            ("0% 50%\n-0.01", "-0.01"),
            ("100% 21%\n34 66", "0"),
        ],
        "error-mass-jsonl" => &[
            (
                "null\n{\"id\":\"a\",\"sku\":\"Č\",\"qty\":\"1\",\"unit\":\"t\",\"status\":\"error\"}\n{\"id\":\"b\",\"sku\":\"B\",\"qty\":\"-5\",\"unit\":\"g\",\"status\":\"error\"}\n{\"id\":\"b\",\"sku\":\"B\",\"qty\":\"-5\",\"unit\":\"g\",\"status\":\"error\"}\n{\"id\":\"c\",\"sku\":\"Č\",\"qty\":\"-1\",\"unit\":\"kg\",\"status\":\"error\"}\n{\"id\":\"d\",\"sku\":\"B\",\"qty\":\"70\",\"unit\":\"g\",\"status\":\"ok\"}",
                "{\"B\":-5,\"Č\":999000}",
            ),
            (
                "null\n{\"id\":\"a\",\"sku\":\"X\",\"qty\":\"-1\",\"unit\":\"t\",\"status\":\"ok\"}\n{\"id\":\"b\",\"sku\":\"X\",\"qty\":\"2\",\"unit\":\"g\",\"status\":\"ok\"}",
                "{}",
            ),
        ],
        "error-returns-jsonl" => &[
            (
                "null\n{\"id\":\"a\",\"sku\":\"Č\",\"qty\":\"1\",\"unit\":\"t\",\"status\":\"error\"}\n{\"id\":\"b\",\"sku\":\"B\",\"qty\":\"-5\",\"unit\":\"g\",\"status\":\"error\"}\n{\"id\":\"b\",\"sku\":\"B\",\"qty\":\"-5\",\"unit\":\"g\",\"status\":\"error\"}\n{\"id\":\"c\",\"sku\":\"Č\",\"qty\":\"-1\",\"unit\":\"kg\",\"status\":\"error\"}\n{\"id\":\"d\",\"sku\":\"B\",\"qty\":\"70\",\"unit\":\"g\",\"status\":\"ok\"}",
                "{\"B\":5,\"Č\":1000}",
            ),
            (
                "null\n{\"id\":\"a\",\"sku\":\"X\",\"qty\":\"-1\",\"unit\":\"t\",\"status\":\"ok\"}\n{\"id\":\"b\",\"sku\":\"X\",\"qty\":\"2\",\"unit\":\"g\",\"status\":\"ok\"}",
                "{}",
            ),
        ],
        "error-mass-tsv" => &[
            (
                "id\tsku\tqty\tunit\tstatus\na\tČ\t1\tt\terror\nb\tB\t-5\tg\terror\nb\tB\t-5\tg\terror\nc\tČ\t-1\tkg\terror\nd\tB\t70\tg\tok",
                "{\"B\":-5,\"Č\":999000}",
            ),
            (
                "id\tsku\tqty\tunit\tstatus\na\tX\t-1\tt\tok\nb\tX\t2\tg\tok",
                "{}",
            ),
        ],
        "error-returns-tsv" => &[
            (
                "id\tsku\tqty\tunit\tstatus\na\tČ\t1\tt\terror\nb\tB\t-5\tg\terror\nb\tB\t-5\tg\terror\nc\tČ\t-1\tkg\terror\nd\tB\t70\tg\tok",
                "{\"B\":5,\"Č\":1000}",
            ),
            (
                "id\tsku\tqty\tunit\tstatus\na\tX\t-1\tt\tok\nb\tX\t2\tg\tok",
                "{}",
            ),
        ],
        "team-returns-jsonl" => &[
            (
                "null\n{\"id\":\"a\",\"team\":\"Č\",\"sku\":\"X\",\"qty\":\"-1\",\"unit\":\"t\",\"status\":\"ok\"}\n{\"id\":\"b\",\"team\":\"Č\",\"sku\":\"Y\",\"qty\":\"-2\",\"unit\":\"g\",\"status\":\"error\"}\n{\"id\":\"b\",\"team\":\"Č\",\"sku\":\"Y\",\"qty\":\"-2\",\"unit\":\"g\",\"status\":\"error\"}\n{\"id\":\"c\",\"team\":\"Č\",\"sku\":\"Y\",\"qty\":\"-7\",\"unit\":\"kg\",\"status\":\"error\"}\n{\"id\":\"d\",\"team\":\"A\",\"sku\":\"Y\",\"qty\":\"0\",\"unit\":\"kg\",\"status\":\"ok\"}",
                "{\"Č\":3}",
            ),
            (
                "null\n{\"id\":\"a\",\"team\":\"X\",\"sku\":\"A\",\"qty\":\"3\",\"unit\":\"g\",\"status\":\"error\"}\n{\"id\":\"b\",\"team\":\"Y\",\"sku\":\"Q\",\"qty\":\"0\",\"unit\":\"t\",\"status\":\"ok\"}",
                "{}",
            ),
        ],
        "team-error-returns-jsonl" => &[
            (
                "null\n{\"id\":\"a\",\"team\":\"Č\",\"sku\":\"X\",\"qty\":\"-1\",\"unit\":\"t\",\"status\":\"ok\"}\n{\"id\":\"b\",\"team\":\"Č\",\"sku\":\"Y\",\"qty\":\"-2\",\"unit\":\"g\",\"status\":\"error\"}\n{\"id\":\"b\",\"team\":\"Č\",\"sku\":\"Y\",\"qty\":\"-2\",\"unit\":\"g\",\"status\":\"error\"}\n{\"id\":\"c\",\"team\":\"Č\",\"sku\":\"Y\",\"qty\":\"-7\",\"unit\":\"kg\",\"status\":\"error\"}\n{\"id\":\"d\",\"team\":\"A\",\"sku\":\"Y\",\"qty\":\"0\",\"unit\":\"kg\",\"status\":\"ok\"}",
                "{\"Č\":2}",
            ),
            (
                "null\n{\"id\":\"a\",\"team\":\"X\",\"sku\":\"A\",\"qty\":\"3\",\"unit\":\"g\",\"status\":\"error\"}\n{\"id\":\"b\",\"team\":\"Y\",\"sku\":\"Q\",\"qty\":\"0\",\"unit\":\"t\",\"status\":\"ok\"}",
                "{}",
            ),
        ],
        "team-returns-tsv" => &[
            (
                "id\tteam\tsku\tqty\tunit\tstatus\na\tČ\tX\t-1\tt\tok\nb\tČ\tY\t-2\tg\terror\nb\tČ\tY\t-2\tg\terror\nc\tČ\tY\t-7\tkg\terror\nd\tA\tY\t0\tkg\tok",
                "{\"Č\":3}",
            ),
            (
                "id\tteam\tsku\tqty\tunit\tstatus\na\tX\tA\t3\tg\terror\nb\tY\tQ\t0\tt\tok",
                "{}",
            ),
        ],
        "team-error-returns-tsv" => &[
            (
                "id\tteam\tsku\tqty\tunit\tstatus\na\tČ\tX\t-1\tt\tok\nb\tČ\tY\t-2\tg\terror\nb\tČ\tY\t-2\tg\terror\nc\tČ\tY\t-7\tkg\terror\nd\tA\tY\t0\tkg\tok",
                "{\"Č\":2}",
            ),
            (
                "id\tteam\tsku\tqty\tunit\tstatus\na\tX\tA\t3\tg\terror\nb\tY\tQ\t0\tt\tok",
                "{}",
            ),
        ],
        "sla-error-count-jsonl" => &[
            (
                "null\n{\"duration\":1003,\"id\":\"1\",\"limit\":1,\"limitUnit\":\"s\",\"status\":\"error\",\"team\":\"Ř\",\"unit\":\"ms\"}\n{\"duration\":1,\"id\":\"2\",\"limit\":59,\"limitUnit\":\"min\",\"status\":\"error\",\"team\":\"Ř\",\"unit\":\"h\"}\n{\"duration\":7,\"id\":\"y\",\"limit\":5,\"limitUnit\":\"min\",\"status\":\"ok\",\"team\":\"B\",\"unit\":\"h\"}\n{\"duration\":3,\"id\":\"3\",\"limit\":1,\"limitUnit\":\"s\",\"status\":\"error\",\"team\":\"B\",\"unit\":\"s\"}\n{\"duration\":10,\"id\":\"z\",\"limit\":10000,\"limitUnit\":\"ms\",\"status\":\"error\",\"team\":\"C\",\"unit\":\"s\"}\n{\"duration\":1,\"id\":\"2\",\"limit\":59,\"limitUnit\":\"min\",\"status\":\"error\",\"team\":\"Ř\",\"unit\":\"h\"}",
                "{\"B\":1,\"Ř\":2}",
            ),
            (
                "null\n{\"duration\":7,\"id\":\"y\",\"limit\":5,\"limitUnit\":\"min\",\"status\":\"ok\",\"team\":\"B\",\"unit\":\"h\"}\n{\"duration\":10,\"id\":\"z\",\"limit\":10000,\"limitUnit\":\"ms\",\"status\":\"error\",\"team\":\"C\",\"unit\":\"s\"}",
                "{}",
            ),
        ],
        "sla-error-excess-jsonl" => &[
            (
                "null\n{\"duration\":1003,\"id\":\"1\",\"limit\":1,\"limitUnit\":\"s\",\"status\":\"error\",\"team\":\"Ř\",\"unit\":\"ms\"}\n{\"duration\":1,\"id\":\"2\",\"limit\":59,\"limitUnit\":\"min\",\"status\":\"error\",\"team\":\"Ř\",\"unit\":\"h\"}\n{\"duration\":7,\"id\":\"y\",\"limit\":5,\"limitUnit\":\"min\",\"status\":\"ok\",\"team\":\"B\",\"unit\":\"h\"}\n{\"duration\":3,\"id\":\"3\",\"limit\":1,\"limitUnit\":\"s\",\"status\":\"error\",\"team\":\"B\",\"unit\":\"s\"}\n{\"duration\":10,\"id\":\"z\",\"limit\":10000,\"limitUnit\":\"ms\",\"status\":\"error\",\"team\":\"C\",\"unit\":\"s\"}\n{\"duration\":1,\"id\":\"2\",\"limit\":59,\"limitUnit\":\"min\",\"status\":\"error\",\"team\":\"Ř\",\"unit\":\"h\"}",
                "{\"B\":2000,\"Ř\":60003}",
            ),
            (
                "null\n{\"duration\":7,\"id\":\"y\",\"limit\":5,\"limitUnit\":\"min\",\"status\":\"ok\",\"team\":\"B\",\"unit\":\"h\"}\n{\"duration\":10,\"id\":\"z\",\"limit\":10000,\"limitUnit\":\"ms\",\"status\":\"error\",\"team\":\"C\",\"unit\":\"s\"}",
                "{}",
            ),
        ],
        "sla-error-count-tsv" => &[
            (
                "id\tteam\tduration\tunit\tlimit\tlimitUnit\tstatus\n1\tŘ\t1003\tms\t1\ts\terror\n2\tŘ\t1\th\t59\tmin\terror\ny\tB\t7\th\t5\tmin\tok\n3\tB\t3\ts\t1\ts\terror\nz\tC\t10\ts\t10000\tms\terror\n2\tŘ\t1\th\t59\tmin\terror",
                "{\"B\":1,\"Ř\":2}",
            ),
            (
                "id\tteam\tduration\tunit\tlimit\tlimitUnit\tstatus\ny\tB\t7\th\t5\tmin\tok\nz\tC\t10\ts\t10000\tms\terror",
                "{}",
            ),
        ],
        "sla-error-excess-tsv" => &[
            (
                "id\tteam\tduration\tunit\tlimit\tlimitUnit\tstatus\n1\tŘ\t1003\tms\t1\ts\terror\n2\tŘ\t1\th\t59\tmin\terror\ny\tB\t7\th\t5\tmin\tok\n3\tB\t3\ts\t1\ts\terror\nz\tC\t10\ts\t10000\tms\terror\n2\tŘ\t1\th\t59\tmin\terror",
                "{\"B\":2000,\"Ř\":60003}",
            ),
            (
                "id\tteam\tduration\tunit\tlimit\tlimitUnit\tstatus\ny\tB\t7\th\t5\tmin\tok\nz\tC\t10\ts\t10000\tms\terror",
                "{}",
            ),
        ],
        "sla-count-jsonl" => &[
            (
                "null\n{\"id\":\"a\",\"team\":\"Č\",\"duration\":1,\"unit\":\"h\",\"limit\":59,\"limitUnit\":\"min\"}\n{\"id\":\"b\",\"team\":\"Č\",\"duration\":1001,\"unit\":\"ms\",\"limit\":1,\"limitUnit\":\"s\"}\n{\"id\":\"c\",\"team\":\"A\",\"duration\":90,\"unit\":\"s\",\"limit\":1,\"limitUnit\":\"min\"}\n{\"id\":\"d\",\"team\":\"C\",\"duration\":5,\"unit\":\"min\",\"limit\":1,\"limitUnit\":\"h\"}\n{\"id\":\"b\",\"team\":\"Č\",\"duration\":1001,\"unit\":\"ms\",\"limit\":1,\"limitUnit\":\"s\"}",
                "{\"A\":1,\"Č\":2}",
            ),
            (
                "null\n{\"id\":\"a\",\"team\":\"D\",\"duration\":0,\"unit\":\"s\",\"limit\":0,\"limitUnit\":\"min\"}\n{\"id\":\"b\",\"team\":\"A\",\"duration\":1,\"unit\":\"h\",\"limit\":60,\"limitUnit\":\"min\"}",
                "{}",
            ),
        ],
        "sla-excess-jsonl" => &[
            (
                "null\n{\"id\":\"a\",\"team\":\"Č\",\"duration\":1,\"unit\":\"h\",\"limit\":59,\"limitUnit\":\"min\"}\n{\"id\":\"b\",\"team\":\"Č\",\"duration\":1001,\"unit\":\"ms\",\"limit\":1,\"limitUnit\":\"s\"}\n{\"id\":\"c\",\"team\":\"A\",\"duration\":90,\"unit\":\"s\",\"limit\":1,\"limitUnit\":\"min\"}\n{\"id\":\"d\",\"team\":\"C\",\"duration\":5,\"unit\":\"min\",\"limit\":1,\"limitUnit\":\"h\"}\n{\"id\":\"b\",\"team\":\"Č\",\"duration\":1001,\"unit\":\"ms\",\"limit\":1,\"limitUnit\":\"s\"}",
                "{\"A\":30000,\"Č\":60001}",
            ),
            (
                "null\n{\"id\":\"a\",\"team\":\"D\",\"duration\":0,\"unit\":\"s\",\"limit\":0,\"limitUnit\":\"min\"}\n{\"id\":\"b\",\"team\":\"A\",\"duration\":1,\"unit\":\"h\",\"limit\":60,\"limitUnit\":\"min\"}",
                "{}",
            ),
        ],
        "sla-count-tsv" => &[
            (
                "id\tteam\tduration\tunit\tlimit\tlimitUnit\na\tČ\t1\th\t59\tmin\nb\tČ\t1001\tms\t1\ts\nc\tA\t90\ts\t1\tmin\nd\tC\t5\tmin\t1\th\nb\tČ\t1001\tms\t1\ts",
                "{\"A\":1,\"Č\":2}",
            ),
            (
                "id\tteam\tduration\tunit\tlimit\tlimitUnit\na\tD\t0\ts\t0\tmin\nb\tA\t1\th\t60\tmin",
                "{}",
            ),
        ],
        "sla-excess-tsv" => &[
            (
                "id\tteam\tduration\tunit\tlimit\tlimitUnit\na\tČ\t1\th\t59\tmin\nb\tČ\t1001\tms\t1\ts\nc\tA\t90\ts\t1\tmin\nd\tC\t5\tmin\t1\th\nb\tČ\t1001\tms\t1\ts",
                "{\"A\":30000,\"Č\":60001}",
            ),
            (
                "id\tteam\tduration\tunit\tlimit\tlimitUnit\na\tD\t0\ts\t0\tmin\nb\tA\t1\th\t60\tmin",
                "{}",
            ),
        ],
        "invoice-total-tsv" => &[
            (
                "id\tamount\tcurrency\tdiscount\ttax\nM\t-0.01\tUSD\t0%\t50%",
                "-0.02",
            ),
            (
                "id\tamount\tcurrency\tdiscount\ttax\nM\t1.00\tUSD\t50%\t20%\nN\t2.50\tUSD\t40%\t20.0 %",
                "2.4",
            ),
            (
                "id\tamount\tcurrency\tdiscount\ttax\nx\t-1.01\tEUR\t50%\t0%",
                "-0.51",
            ),
            (
                "id\tamount\tcurrency\tdiscount\ttax\nŽ\t0.01\tCZK\t0%\t50%\nŽ\t0.01\tCZK\t0%\t50%",
                "0.02",
            ),
        ],
        "invoice-tax-tsv" => &[
            (
                "id\tamount\tcurrency\tdiscount\ttax\nM\t-0.01\tUSD\t0%\t50%",
                "-0.01",
            ),
            (
                "id\tamount\tcurrency\tdiscount\ttax\nM\t1.00\tUSD\t50%\t20%\nN\t2.50\tUSD\t40%\t20.0 %",
                "0.4",
            ),
            (
                "id\tamount\tcurrency\tdiscount\ttax\nx\t-1.01\tEUR\t50%\t0%",
                "0",
            ),
            (
                "id\tamount\tcurrency\tdiscount\ttax\nŽ\t0.01\tCZK\t0%\t50%\nŽ\t0.01\tCZK\t0%\t50%",
                "0.01",
            ),
        ],
        "invoice-total-jsonl" => &[
            (
                "null\n{\"id\":\"M\",\"amount\":\"-0.01\",\"currency\":\"USD\",\"discount\":\"0%\",\"tax\":\"50%\"}",
                "-0.02",
            ),
            (
                "null\n{\"id\":\"M\",\"amount\":\"1.00\",\"currency\":\"USD\",\"discount\":\"50%\",\"tax\":\"20%\"}\n{\"id\":\"N\",\"amount\":\"2.50\",\"currency\":\"USD\",\"discount\":\"40%\",\"tax\":\"20.0 %\"}",
                "2.4",
            ),
            (
                "null\n{\"id\":\"x\",\"amount\":\"-1.01\",\"currency\":\"EUR\",\"discount\":\"50%\",\"tax\":\"0%\"}",
                "-0.51",
            ),
            (
                "null\n{\"id\":\"Ž\",\"amount\":\"0.01\",\"currency\":\"CZK\",\"discount\":\"0%\",\"tax\":\"50%\"}\n{\"id\":\"Ž\",\"amount\":\"0.01\",\"currency\":\"CZK\",\"discount\":\"0%\",\"tax\":\"50%\"}",
                "0.02",
            ),
        ],
        "invoice-tax-jsonl" => &[
            (
                "null\n{\"id\":\"M\",\"amount\":\"-0.01\",\"currency\":\"USD\",\"discount\":\"0%\",\"tax\":\"50%\"}",
                "-0.01",
            ),
            (
                "null\n{\"id\":\"M\",\"amount\":\"1.00\",\"currency\":\"USD\",\"discount\":\"50%\",\"tax\":\"20%\"}\n{\"id\":\"N\",\"amount\":\"2.50\",\"currency\":\"USD\",\"discount\":\"40%\",\"tax\":\"20.0 %\"}",
                "0.4",
            ),
            (
                "null\n{\"id\":\"x\",\"amount\":\"-1.01\",\"currency\":\"EUR\",\"discount\":\"50%\",\"tax\":\"0%\"}",
                "0",
            ),
            (
                "null\n{\"id\":\"Ž\",\"amount\":\"0.01\",\"currency\":\"CZK\",\"discount\":\"0%\",\"tax\":\"50%\"}\n{\"id\":\"Ž\",\"amount\":\"0.01\",\"currency\":\"CZK\",\"discount\":\"0%\",\"tax\":\"50%\"}",
                "0.01",
            ),
        ],
        _ => &[],
    }
}

fn verify(op: &Operation, candidate: &V) -> Option<Vec<String>> {
    let steps = candidate.as_array()?;
    if !(2..=MAX_STEPS).contains(&steps.len()) {
        return None;
    }
    let mut seen = HashSet::new();
    let allowed: &[&str] = match op.key {
        "invoice-total-tsv" | "invoice-tax-tsv" | "invoice-total-jsonl" | "invoice-tax-jsonl" => &[
            "tsv-json",
            "from-jsonl",
            "json-compact",
            "distinct-id",
            "invoice-base",
            "include-base",
            "rate-rounded",
        ],
        "discount-tax" | "tax-only" => &["discounted-base", "include-base", "rate-rounded"],
        "total-share" | "total-discount" => &["collect-rate", "remaining-rate", "apply-rate"],
        "clean-codes" => &["trim", "nonempty", "upper", "unique", "sort"],
        "duplicate-ids" => &["trim", "nonempty", "lower", "duplicates"],
        "status-counts" => &["trim", "nonempty", "lower", "line-counts"],
        "event-count" => &["from-jsonl", "json-size", "json-unique", "json-compact"],
        "event-export" => &["json-lines", "json-unique", "json-compact"],
        "tsv-export" => &["tsv-json", "json-lines", "json-unique"],
        "sla-error-count-jsonl"
        | "sla-error-excess-jsonl"
        | "sla-error-count-tsv"
        | "sla-error-excess-tsv" => &[
            "tsv-json",
            "from-jsonl",
            "json-compact",
            "distinct-id",
            "sla-status-late",
            "errors-only",
            "count-teams",
            "sum-excess",
        ],
        "sla-count-jsonl" | "sla-excess-jsonl" | "sla-count-tsv" | "sla-excess-tsv" => &[
            "tsv-json",
            "from-jsonl",
            "json-compact",
            "distinct-id",
            "sla-late",
            "count-teams",
            "sum-excess",
        ],
        "stock-net"
        | "stock-net-tsv"
        | "team-errors"
        | "team-errors-tsv"
        | "mass-net"
        | "mass-net-tsv"
        | "mass-returns"
        | "mass-returns-tsv"
        | "error-mass-jsonl"
        | "error-returns-jsonl"
        | "error-mass-tsv"
        | "error-returns-tsv"
        | "team-returns-jsonl"
        | "team-error-returns-jsonl"
        | "team-returns-tsv"
        | "team-error-returns-tsv" => &[
            "tsv-json",
            "from-jsonl",
            "json-compact",
            "distinct-id",
            "errors-only",
            "count-teams",
            "sum-qty",
            "to-grams",
            "returns-only",
        ],
        _ => return None,
    };
    let mut recipe = Vec::new();
    for step in steps {
        let key = step.as_str()?;
        if !allowed.contains(&key) || !seen.insert(key) {
            return None;
        }
        recipe.push(key.to_owned());
    }
    let reduction = records::Reduction::for_steps(&recipe);
    // Every ledger lesson requires a recognized streaming shape. Check
    // the lesson's allowlist, not the untrusted steps proposed by a model.
    if allowed.contains(&"distinct-id") && reduction.is_none() {
        return None;
    }
    // Check exactly what a new profile runs, including fused attachment
    // processing. A mismatch in either path must prevent promotion.
    let stop = AtomicBool::new(false);
    for (input, expected) in
        std::iter::once((op.example, op.expected)).chain(checks(op.key).iter().copied())
    {
        if run(&recipe, input).ok()? != expected {
            return None;
        }
        if let Some(mode) = reduction
            && mode.execute(input.as_bytes(), &stop).ok()? != expected
        {
            return None;
        }
    }
    let malformed: &[&str] = match op.key {
        "invoice-total-tsv" | "invoice-tax-tsv" => &[
            "id\tamount\tcurrency\tdiscount\ttax\nA\t4\tEUR\t0%\t10%\nA\t7\tEUR\t0%\t10%",
            "id\tamount\tcurrency\tdiscount\ttax\nA\t4\tEUR\t0%\t10%\nB\t4\tCZK\t0%\t10%",
            "id\tamount\tcurrency\tdiscount\ttax\nA\t4\tEUR\t0%\t10%\nB\t4\tEUR\t0%\t19%",
            "id\tamount\tcurrency\tdiscount\ttax\nA\t4\tEUR\t0%\t10%\nB\t4\tEUR\t102%\t10%",
        ],
        "invoice-total-jsonl" | "invoice-tax-jsonl" => &[
            "null\n{\"id\":\"A\",\"amount\":\"4\",\"currency\":\"EUR\",\"discount\":\"0%\",\"tax\":\"10%\"}\n{\"id\":\"A\",\"amount\":\"7\",\"currency\":\"EUR\",\"discount\":\"0%\",\"tax\":\"10%\"}",
            "null\n{\"id\":\"A\",\"amount\":\"4\",\"currency\":\"EUR\",\"discount\":\"0%\",\"tax\":\"10%\"}\n{\"id\":\"B\",\"amount\":\"4\",\"currency\":\"CZK\",\"discount\":\"0%\",\"tax\":\"10%\"}",
            "null\n{\"id\":\"A\",\"amount\":\"4\",\"currency\":\"EUR\",\"discount\":\"0%\",\"tax\":\"10%\"}\n{\"id\":\"B\",\"amount\":\"4\",\"currency\":\"EUR\",\"discount\":\"0%\",\"tax\":\"19%\"}",
            "null\n{\"id\":\"A\",\"amount\":\"4\",\"currency\":\"EUR\",\"discount\":\"0%\",\"tax\":\"10%\"}\n{\"id\":\"B\",\"amount\":\"4\",\"currency\":\"EUR\",\"discount\":\"102%\",\"tax\":\"10%\"}",
        ],
        "discount-tax" | "tax-only" => &[
            "20%\n100",
            "101% 5%\n1",
            "5% 20% 30%\n7",
            "4% -1%\n2",
            "3% 4%\n",
            "2% 5%\n9.001",
        ],
        "total-share" | "total-discount" => &[
            "-5%\n3 5",
            "101%\n20",
            "5%\n4,000",
            "25%\n",
            "50\n4 5",
            "3%\n100 plus 20",
        ],
        "tsv-export" => &["id\tid\n1\t2", "a\tb\n1"],
        "event-count" => &["true\nBROKEN"],
        "stock-net" => &[
            r#"{"sku":"A","qty":2}"#,
            r#"{"id":"x","sku":"A","qty":1.1}"#,
            "{\"id\":\"1\",\"sku\":\"a\",\"qty\":2}\n{\"id\":\"1\",\"sku\":\"a\",\"qty\":3}",
        ],
        "stock-net-tsv" => &["id\tsku\tqty\nx\ta\t2\nx\ta\t3", "id\tsku\tqty\nx\ta\t2.1"],
        "team-errors" => &[
            "{\"id\":\"1\",\"team\":\"T\",\"status\":\"ok\"}\n{\"id\":\"1\",\"team\":\"T\",\"status\":\"error\"}",
            r#"{"id":"2","team":"T","status":"?"}"#,
        ],
        "team-errors-tsv" => &[
            "id\tteam\tstatus\nx\tT\tok\nx\tT\terror",
            "id\tteam\tstatus\nx\tT\t?",
        ],
        "mass-net" | "mass-returns" => &[
            "null\n{\"id\":\"1\",\"sku\":\"A\",\"qty\":2,\"unit\":\"kg\"}\n{\"id\":\"1\",\"sku\":\"A\",\"qty\":2000,\"unit\":\"g\"}",
            "null\n{\"id\":\"q\",\"sku\":\"A\",\"qty\":5,\"unit\":\"lb\"}",
            "null\n{\"id\":\"4\",\"sku\":\"A\",\"qty\":1.25,\"unit\":\"t\"}",
            "null\n{\"id\":\"0\",\"sku\":\"A\",\"qty\":-9223372036854775808,\"unit\":\"kg\"}",
        ],
        "mass-net-tsv" | "mass-returns-tsv" => &[
            "id\tsku\tqty\tunit\n1\tA\t2\tkg\n1\tA\t2000\tg",
            "id\tsku\tqty\tunit\nq\tA\t5\tlb",
            "id\tsku\tqty\tunit\n4\tA\t1.25\tt",
            "id\tsku\tqty\tunit\n0\tA\t-9223372036854775808\tkg",
        ],
        "error-mass-jsonl" | "error-returns-jsonl" => &[
            "null\n{\"id\":\"a\",\"sku\":\"X\",\"qty\":\"1\",\"unit\":\"t\",\"status\":\"ok\"}\n{\"id\":\"a\",\"sku\":\"X\",\"qty\":\"1000\",\"unit\":\"kg\",\"status\":\"ok\"}",
            "null\n{\"id\":\"a\",\"sku\":\"X\",\"qty\":\"5\",\"unit\":\"lb\",\"status\":\"ok\"}",
            "null\n{\"id\":\"a\",\"sku\":\"X\",\"qty\":\"7\",\"unit\":\"g\",\"status\":\"unknown\"}",
            "null\n{\"id\":\"a\",\"sku\":\"X\",\"qty\":\"-2\",\"unit\":\"kg\",\"status\":\"error\"}\n{\"id\":\"a\",\"sku\":\"X\",\"qty\":\"-2\",\"unit\":\"kg\",\"status\":\"ok\"}",
        ],
        "error-mass-tsv" | "error-returns-tsv" => &[
            "id\tsku\tqty\tunit\tstatus\na\tX\t1\tt\tok\na\tX\t1000\tkg\tok",
            "id\tsku\tqty\tunit\tstatus\na\tX\t5\tlb\tok",
            "id\tsku\tqty\tunit\tstatus\na\tX\t7\tg\tunknown",
            "id\tsku\tqty\tunit\tstatus\na\tX\t-2\tkg\terror\na\tX\t-2\tkg\tok",
        ],
        "team-returns-jsonl" => &[
            "null\n{\"id\":\"a\",\"team\":\"A\",\"sku\":\"X\",\"qty\":\"1\",\"unit\":\"t\",\"status\":\"ok\"}\n{\"id\":\"a\",\"team\":\"A\",\"sku\":\"X\",\"qty\":\"1000\",\"unit\":\"kg\",\"status\":\"ok\"}",
            "null\n{\"id\":\"a\",\"team\":\"X\",\"sku\":\"S\",\"qty\":\"5\",\"unit\":\"lb\",\"status\":\"ok\"}",
            "null\n{\"id\":\"a\",\"team\":\"X\",\"sku\":\"S\",\"qty\":\"-2\",\"unit\":\"kg\",\"status\":\"error\"}\n{\"id\":\"a\",\"team\":\"X\",\"sku\":\"S\",\"qty\":\"-2\",\"unit\":\"kg\",\"status\":\"ok\"}",
        ],
        "team-error-returns-jsonl" => &[
            "null\n{\"id\":\"a\",\"team\":\"A\",\"sku\":\"X\",\"qty\":\"1\",\"unit\":\"t\",\"status\":\"ok\"}\n{\"id\":\"a\",\"team\":\"A\",\"sku\":\"X\",\"qty\":\"1000\",\"unit\":\"kg\",\"status\":\"ok\"}",
            "null\n{\"id\":\"a\",\"team\":\"X\",\"sku\":\"S\",\"qty\":\"5\",\"unit\":\"lb\",\"status\":\"ok\"}",
            "null\n{\"id\":\"a\",\"team\":\"X\",\"sku\":\"S\",\"qty\":\"-2\",\"unit\":\"kg\",\"status\":\"error\"}\n{\"id\":\"a\",\"team\":\"X\",\"sku\":\"S\",\"qty\":\"-2\",\"unit\":\"kg\",\"status\":\"ok\"}",
            "null\n{\"id\":\"a\",\"team\":\"X\",\"sku\":\"S\",\"qty\":\"1\",\"unit\":\"g\",\"status\":\"pending\"}",
        ],
        "team-returns-tsv" => &[
            "id\tteam\tsku\tqty\tunit\tstatus\na\tA\tX\t1\tt\tok\na\tA\tX\t1000\tkg\tok",
            "id\tteam\tsku\tqty\tunit\tstatus\na\tX\tS\t5\tlb\tok",
            "id\tteam\tsku\tqty\tunit\tstatus\na\tX\tS\t-2\tkg\terror\na\tX\tS\t-2\tkg\tok",
        ],
        "team-error-returns-tsv" => &[
            "id\tteam\tsku\tqty\tunit\tstatus\na\tA\tX\t1\tt\tok\na\tA\tX\t1000\tkg\tok",
            "id\tteam\tsku\tqty\tunit\tstatus\na\tX\tS\t5\tlb\tok",
            "id\tteam\tsku\tqty\tunit\tstatus\na\tX\tS\t-2\tkg\terror\na\tX\tS\t-2\tkg\tok",
            "id\tteam\tsku\tqty\tunit\tstatus\na\tX\tS\t1\tg\tpending",
        ],
        "sla-count-jsonl" | "sla-excess-jsonl" => &[
            "null\n{\"id\":\"a\",\"team\":\"A\",\"duration\":1,\"unit\":\"h\",\"limit\":1,\"limitUnit\":\"h\"}\n{\"id\":\"a\",\"team\":\"A\",\"duration\":60,\"unit\":\"min\",\"limit\":1,\"limitUnit\":\"h\"}",
            "null\n{\"id\":\"a\",\"team\":\"X\",\"duration\":1,\"unit\":\"m\",\"limit\":7,\"limitUnit\":\"h\"}",
            "null\n{\"id\":\"a\",\"team\":\"X\",\"duration\":-1,\"unit\":\"s\",\"limit\":12,\"limitUnit\":\"s\"}",
            "null\n{\"id\":\"a\",\"team\":\"X\",\"duration\":1,\"unit\":\"s\",\"limit\":1,\"limitUnit\":\"week\"}",
            "null\n{\"id\":\"a\",\"team\":\"A\",\"duration\":1,\"unit\":\"s\",\"limit\":9223372036854775807,\"limitUnit\":\"h\"}",
        ],
        "sla-count-tsv" | "sla-excess-tsv" => &[
            "id\tteam\tduration\tunit\tlimit\tlimitUnit\na\tA\t1\th\t1\th\na\tA\t60\tmin\t1\th",
            "id\tteam\tduration\tunit\tlimit\tlimitUnit\na\tX\t1\tm\t7\th",
            "id\tteam\tduration\tunit\tlimit\tlimitUnit\na\tX\t-1\ts\t12\ts",
            "id\tteam\tduration\tunit\tlimit\tlimitUnit\na\tX\t1\ts\t1\tweek",
            "id\tteam\tduration\tunit\tlimit\tlimitUnit\na\tA\t1\ts\t9223372036854775807\th",
        ],
        "sla-error-count-jsonl" | "sla-error-excess-jsonl" => &[
            "null\n{\"duration\":10,\"id\":\"z\",\"limit\":10000,\"limitUnit\":\"ms\",\"status\":\"pending\",\"team\":\"C\",\"unit\":\"s\"}",
            "null\n{\"duration\":7,\"id\":\"y\",\"limit\":5,\"limitUnit\":\"min\",\"status\":\"ok\",\"team\":\"B\",\"unit\":\"day\"}",
            "null\n{\"duration\":-1,\"id\":\"y\",\"limit\":5,\"limitUnit\":\"min\",\"status\":\"ok\",\"team\":\"B\",\"unit\":\"h\"}",
            "null\n{\"duration\":7,\"id\":\"y\",\"limit\":5,\"limitUnit\":\"min\",\"status\":\"ok\",\"team\":\"B\",\"unit\":\"h\"}\n{\"duration\":7,\"id\":\"y\",\"limit\":5,\"limitUnit\":\"min\",\"status\":\"error\",\"team\":\"B\",\"unit\":\"h\"}",
            "null\n{\"duration\":10,\"id\":\"z\",\"limit\":10000,\"limitUnit\":\"ms\",\"status\":\"error\",\"team\":\"C\",\"unit\":\"s\"}\n{\"duration\":10000,\"id\":\"z\",\"limit\":10000,\"limitUnit\":\"ms\",\"status\":\"error\",\"team\":\"C\",\"unit\":\"ms\"}",
        ],
        "sla-error-count-tsv" | "sla-error-excess-tsv" => &[
            "id\tteam\tduration\tunit\tlimit\tlimitUnit\tstatus\nz\tC\t10\ts\t10000\tms\tpending",
            "id\tteam\tduration\tunit\tlimit\tlimitUnit\tstatus\ny\tB\t7\tday\t5\tmin\tok",
            "id\tteam\tduration\tunit\tlimit\tlimitUnit\tstatus\ny\tB\t-1\th\t5\tmin\tok",
            "id\tteam\tduration\tunit\tlimit\tlimitUnit\tstatus\ny\tB\t7\th\t5\tmin\tok\ny\tB\t7\th\t5\tmin\terror",
            "id\tteam\tduration\tunit\tlimit\tlimitUnit\tstatus\nz\tC\t10\ts\t10000\tms\terror\nz\tC\t10000\tms\t10000\tms\terror",
        ],
        "event-export" => &["{}", "["],
        _ => &[],
    };
    if malformed.iter().any(|input| {
        run(&recipe, input).is_ok()
            || reduction.is_some_and(|mode| mode.execute(input.as_bytes(), &stop).is_ok())
    }) {
        return None;
    }
    Some(recipe)
}

fn select_new(answers: &[V; 2], mut pack: V) -> Result<V> {
    for op in ITEMS {
        if pack.get(op.key).is_some() {
            continue;
        }
        let valid: Vec<_> = answers
            .iter()
            .enumerate()
            .filter_map(|(i, a)| verify(op, &a[op.key]).map(|steps| (TEACHERS[i].0, steps)))
            .collect();
        let (_, steps) = valid
            .iter()
            .min_by_key(|(_, steps)| steps.len())
            .ok_or_else(|| format!("No verified procedure for {}", op.key))?;
        let sources = valid
            .iter()
            .filter(|(_, r)| r == steps)
            .map(|(key, _)| *key)
            .collect::<Vec<_>>();
        eprintln!("{} · {}/2 verified", op.key, valid.len());
        pack[op.key] = json!({"steps":steps,"sources":sources});
    }
    Ok(pack)
}

#[cfg(test)]
fn select(answers: &[V; 2]) -> Result<V> {
    select_new(answers, json!({}))
}

// The prompt is built solely from compile-time exercises. Never include a
// profile's answers, data or instructions. Revalidate cached entries and
// serialize only the expected operation IDs and known teacher labels.
fn pending(local: &V, bundled: &V) -> Result<(V, Option<String>)> {
    let mut pack = json!({});
    let mut sheet = String::new();
    for op in ITEMS {
        let saved = [bundled, local].into_iter().find_map(|catalog| {
            let row = &catalog[op.key];
            let steps = verify(op, &row["steps"])?;
            let sources = TEACHERS
                .iter()
                .map(|(name, _)| *name)
                .filter(|name| list(&row["sources"]).contains(&json!(name)))
                .collect::<Vec<_>>();
            (!sources.is_empty()).then(|| json!({"steps":steps,"sources":sources}))
        });
        if let Some(row) = saved {
            pack[op.key] = row
        } else {
            sheet.push_str(&format!("{}: {}\n", op.key, exercise(op.key)?));
        }
    }
    Ok((
        pack,
        (!sheet.is_empty()).then(|| format!("{VOCABULARY}{sheet}")),
    ))
}

pub fn learn(db: &Store, stop: &AtomicBool) -> Result<V> {
    if std::env::var_os("ONZY_OFFLINE").is_some() {
        return Err("Offline mode".into());
    }
    let local = local_pack(db).unwrap_or_default();
    let (cached, sheet) = pending(
        &local,
        &serde_json::from_str(include_str!("verified.json"))?,
    )?;
    let Some(sheet) = sheet else {
        eprintln!("All procedures already verified. No model was called.");
        return Ok(cached);
    };
    let settings = db.load("settings.json", json!({}))?;
    let mut replies = [V::Null, V::Null];
    for (i, (provider, model)) in TEACHERS.iter().enumerate() {
        if list(&settings["off"]).iter().any(|id| id == provider) {
            continue;
        }
        let spec = json!({"provider":provider,"model":model});
        let start = std::time::Instant::now();
        match crate::provider::ask(&spec, crate::Effort::Medium, &sheet, None, &[], stop) {
            Ok(reply) => {
                db.record(&spec, &reply.usage)?;
                eprintln!(
                    "{provider} · {:.2}s · {}",
                    start.elapsed().as_secs_f32(),
                    reply.usage
                );
                let text = reply.text.trim();
                let text = text
                    .strip_prefix("```json")
                    .and_then(|v| v.strip_suffix("```"))
                    .unwrap_or(text);
                if text.len() <= 8192 {
                    replies[i] = strict_json::parse(text).unwrap_or_default();
                }
            }
            Err(e) => eprintln!("{provider} · {e}"),
        }
    }
    let pack = select_new(&replies, cached)?;
    db.save(FILE, &pack)?;
    Ok(pack)
}

static BUNDLED: LazyLock<HashMap<&'static str, Vec<String>>> = LazyLock::new(|| {
    let pack: V =
        serde_json::from_str(include_str!("verified.json")).expect("invalid procedure catalog");
    ITEMS
        .iter()
        .filter_map(|op| verify(op, &pack[op.key]["steps"]).map(|steps| (op.key, steps)))
        .collect()
});

fn local_pack(db: &Store) -> Option<V> {
    let path = db.0.join(FILE);
    let meta = path.metadata().ok()?;
    if !meta.is_file() || meta.len() > 8192 {
        return None;
    }
    strict_json::parse(&std::fs::read_to_string(path).ok()?).ok()
}

// An interrupted training run or a damaged local copy must never disable
// the bundled procedures. Recheck local data before running it.
pub(super) fn resolve(db: &Store, key: &str) -> Option<Vec<String>> {
    let lesson = ITEMS.iter().find(|item| item.key == key)?;
    if let Some(local) = local_pack(db)
        && let Some(recipe) = verify(lesson, &local[key]["steps"])
    {
        return Some(recipe);
    }
    BUNDLED.get(key).cloned()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn answers() -> V {
        let mut a = json!({});
        for item in ITEMS {
            a[item.key] = json!(BUNDLED[item.key]);
        }
        a
    }
    #[test]
    fn only_complete_requests_can_use_the_shipped_procedures() -> Result<()> {
        for item in ITEMS {
            for alias in item.aliases {
                for header in [
                    format!("Please {alias}"),
                    format!("Prosím, {alias}"),
                    format!("Could you please {alias}?"),
                ] {
                    let task = format!("{header}:\n{}", item.example);
                    let call = parse(&task, true).unwrap();
                    assert_eq!(call.name(), item.key);
                    assert_eq!(call.input, item.example);
                    assert!(!accepts(&task, false));
                    assert!(suggest::suggest(&task, false).is_none());
                }
            }
        }
        for header in [
            "V příloze prosím spočítej četnosti stavů.",
            "V přiloženém souboru, prosím, spočítej četnosti stavů.",
            "In this file, could you please count statuses ignoring case?",
        ] {
            for task in [header.to_owned(), header.nfd().collect()] {
                assert_eq!(
                    parse_input(&task, true, true).unwrap().name(),
                    "status-counts"
                );
                assert!(!accepts(&format!("{task}: ok"), true));
            }
        }
        let header = "V příloze spočítej četnosti stavů.";
        assert!(accepts_file(header, true));
        assert!(!accepts_file(header, false));
        assert!(!accepts(&format!("{header}: ok"), true));
        for header in [
            "In this file, please do not count statuses ignoring case",
            "In this file, please count statuses ignoring case from the attached file",
            "V příloze prosím spočítej četnosti stavů kromě vratek",
            "Do not clean and sort product codes",
            "Please count statuses ignoring case and explain the errors",
            "Ignoring case, find duplicate IDs starting with B",
            "Prosím, TSV převeď na JSONL bez duplicit pouze za srpen",
            "Pole JSON převeď na JSONL bez duplicit a null a seřaď sestupně",
            "Explain how to count unique non-null JSONL events",
        ] {
            assert!(!accepts_file(header, true), "{header}");
            assert!(!accepts(&format!("{header}: a\nb"), true), "{header}");
        }
        Ok(())
    }

    #[test]
    fn mixed_tasks_keep_the_input_on_device() -> Result<()> {
        let task = "Independent tasks:\n- Please export unique non-null JSON events to JSONL: [null,\"PRIVATE37\",false,\"PRIVATE37\"]\n- Name the capital of Italy.\n- /sum: 39 82 15";
        let parts = mixed_parts(task, &[]).unwrap();
        assert_eq!(parts[0]["script"], "event-export");
        assert!(parts[1]["script"].is_null());
        assert_eq!(parts[2]["script"], "sum");
        let brief = mixed_brief(&parts).unwrap();
        assert!(!brief.contains("PRIVATE37"));
        let call = worker_call(task, &parts[0], &[]).unwrap();
        let dbdir = tempfile::tempdir()?;
        let db = Store::init(dbdir.path().to_owned(), None)?;
        let result = call.direct(&db)?;
        assert_eq!(result["output"], "\"PRIVATE37\"\nfalse");
        Ok(())
    }

    #[test]
    fn only_send_missing_exercises_and_reject_shared_filtering_error() -> Result<()> {
        let mut pack: V = serde_json::from_str(include_str!("verified.json"))?;
        assert_eq!(pending(&V::Null, &pack)?, (pack.clone(), None));
        let bad = json!([
            "from-jsonl",
            "json-compact",
            "errors-only",
            "distinct-id",
            "count-teams"
        ]);
        pack["team-errors"]["steps"] = bad.clone();
        pack["stock-net"]["comment"] = json!("PRIVATE_MARKER");
        let (cached, sheet) = pending(&pack, &V::Null)?;
        let sheet = sheet.unwrap();
        assert!(sheet.contains("team-errors: ") && !sheet.contains("stock-net: "));
        assert!(!format!("{cached}{sheet}").contains("PRIVATE_MARKER"));
        let wrong = json!({"team-errors":bad});
        assert!(select_new(&[wrong.clone(), wrong], cached).is_err());
        Ok(())
    }

    #[test]
    fn reject_shared_mistakes_and_ignore_untrusted_fields() -> Result<()> {
        let mut a = answers();
        a["clean-codes"] = json!(["nonempty", "trim", "unique", "upper", "sort"]);
        assert!(select(&[a.clone(), a.clone()]).is_err());
        a["event-count"] = json!(["from-jsonl", "shell", "json-size"]);
        a["private"] = json!("PRIVATE-MARKER");
        let mut b = answers();
        b["duplicate-ids"] = json!(["duplicate-ids", "private"]);
        let pack = select(&[a, b])?;
        assert_eq!(pack["clean-codes"]["sources"], json!(["chatgpt"]));
        assert_eq!(pack["duplicate-ids"]["sources"], json!(["claude"]));
        assert_eq!(pack["event-count"]["sources"], json!(["chatgpt"]));
        assert!(!pack.to_string().contains("PRIVATE-MARKER"));
        assert_eq!(pack.as_object().unwrap().len(), ITEMS.len());
        Ok(())
    }
    #[test]
    fn mass_retries_are_checked_before_conversion_and_filtering() -> Result<()> {
        for wrong in [
            json!([
                "from-jsonl",
                "json-compact",
                "to-grams",
                "distinct-id",
                "returns-only",
                "sum-qty"
            ]),
            json!([
                "from-jsonl",
                "json-compact",
                "distinct-id",
                "returns-only",
                "to-grams",
                "sum-qty"
            ]),
            json!(["from-jsonl", "json-compact", "distinct-id", "sum-qty"]),
        ] {
            let mut a = answers();
            a["mass-returns"] = wrong;
            assert!(select(&[a.clone(), a.clone()]).is_err());
            let pack = select(&[a, answers()])?;
            assert_eq!(pack["mass-returns"]["sources"], json!(["chatgpt"]));
        }
        let stop = AtomicBool::new(false);
        for op in ITEMS {
            let Some(mode) = records::Reduction::for_steps(&BUNDLED[op.key]) else {
                continue;
            };
            for (input, expected) in
                std::iter::once((op.example, op.expected)).chain(checks(op.key).iter().copied())
            {
                assert_eq!(
                    mode.execute(input.as_bytes(), &stop)?,
                    expected,
                    "{}",
                    op.key
                );
            }
        }
        for invalid in [
            r#"{"id":"a","qty":1,"sku":"K","unit":"g","qty":2}"#,
            r#"{"id":"a","qty":1,"sku":"K","unit":"ml"}"#,
            r#"{"id":"a","qty":-9223372036854775808,"sku":"K","unit":"g"}"#,
            "{\"id\":\"a\",\"qty\":1,\"sku\":\"K\",\"unit\":\"t\"}\n{\"id\":\"a\",\"qty\":1000,\"sku\":\"K\",\"unit\":\"kg\"}",
        ] {
            assert!(run(&["mass-returns".to_string()], invalid).is_err());
            assert!(run(&BUNDLED["mass-returns"], invalid).is_err());
        }
        for bad in [
            "Do not total returned grams by sku from JSONL",
            "Net grams by sku from TSV except warehouse A",
            "Spočítej čistý pohyb v gramech podle sku z JSONL a převeď na kg",
        ] {
            assert!(!accepts_file(bad, true), "{bad}");
        }
        Ok(())
    }

    #[test]
    fn both_teachers_confusing_share_with_discount_blocks_import() -> Result<()> {
        let mut wrong = answers();
        wrong["total-discount"] = wrong["total-share"].clone();
        assert!(select(&[wrong.clone(), wrong.clone()]).is_err());
        assert_eq!(
            select(&[answers(), wrong])?["total-discount"]["sources"],
            json!(["claude"])
        );
        Ok(())
    }

    #[test]
    fn both_teachers_must_pass_independent_tax_checks() -> Result<()> {
        let good = answers();
        for wrong in [
            good["tax-only"].clone(),
            json!(["discounted-base", "include-base", "apply-rate"]),
            json!(["discounted-base", "rate-rounded", "include-base"]),
        ] {
            let mut bad = good.clone();
            bad["discount-tax"] = wrong;
            assert!(select(&[bad.clone(), bad.clone()]).is_err());
            assert_eq!(
                select(&[bad, good.clone()])?["discount-tax"]["sources"],
                json!(["chatgpt"])
            );
        }
        Ok(())
    }

    #[test]
    fn reject_shared_invoice_errors_and_verify_both_execution_paths() -> Result<()> {
        let answers = answers();
        for key in [
            "invoice-total-tsv",
            "invoice-tax-tsv",
            "invoice-total-jsonl",
            "invoice-tax-jsonl",
        ] {
            let op = ITEMS.iter().find(|op| op.key == key).unwrap();
            let recipe = verify(op, &answers[key]).unwrap();
            let mode = records::Reduction::for_steps(&recipe).unwrap();
            let stop = AtomicBool::new(false);
            for (input, expected) in checks(key) {
                assert_eq!(mode.execute(input.as_bytes(), &stop)?, *expected);
            }
            let mut wrong = answers.clone();
            wrong[key] = answers[if key.contains("total") {
                key.replace("total", "tax")
            } else {
                key.replace("tax", "total")
            }]
            .clone();
            assert!(select(&[wrong.clone(), wrong.clone()]).is_err());
            assert_eq!(
                select(&[wrong, answers.clone()])?[key]["sources"],
                json!(["chatgpt"])
            );
            let bad: Vec<_> = recipe.iter().filter(|x| *x != "distinct-id").collect();
            assert!(verify(op, &json!(bad)).is_none());
        }
        Ok(())
    }

    #[test]
    fn both_teachers_must_not_skip_validation_before_filtering() -> Result<()> {
        for key in [
            "error-mass-jsonl",
            "error-returns-jsonl",
            "error-mass-tsv",
            "error-returns-tsv",
        ] {
            let mut bad = answers();
            let steps = bad[key].as_array_mut().unwrap();
            let i = steps.iter().position(|v| v == "to-grams").unwrap();
            steps.swap(i, i + 1);
            assert!(select(&[bad.clone(), bad.clone()]).is_err());
            assert_eq!(
                select(&[bad, answers()])?[key]["sources"],
                json!(["chatgpt"])
            );
        }
        Ok(())
    }

    #[test]
    fn counting_returns_is_not_summing_their_weight_or_counting_all_errors() -> Result<()> {
        for fmt in ["tsv", "jsonl"] {
            let key = format!("team-error-returns-{fmt}");
            for wrong in [
                format!("team-returns-{fmt}"),
                format!("error-returns-{fmt}"),
            ] {
                let mut bad = answers();
                bad[&key] = bad[&wrong].clone();
                assert!(select(&[bad.clone(), bad.clone()]).is_err());
                assert_eq!(
                    select(&[answers(), bad])?[&key]["sources"],
                    json!(["claude"])
                );
            }
        }
        Ok(())
    }

    #[test]
    fn both_teachers_must_respect_the_sla_status_and_quantity() -> Result<()> {
        for fmt in ["tsv", "jsonl"] {
            for kind in ["count", "excess"] {
                let key = format!("sla-error-{kind}-{fmt}");
                let opposite = if kind == "count" { "excess" } else { "count" };
                let mut missing = answers();
                missing[&key] = missing[format!("sla-{kind}-{fmt}")].clone();
                let mut swapped = answers();
                swapped[&key] = swapped[format!("sla-error-{opposite}-{fmt}")].clone();
                assert!(select(&[missing.clone(), swapped.clone()]).is_err());
                assert!(select(&[swapped.clone(), swapped.clone()]).is_err());
                assert_eq!(
                    select(&[answers(), missing])?[&key]["sources"],
                    json!(["claude"])
                );
                assert_eq!(
                    select(&[swapped, answers()])?[&key]["sources"],
                    json!(["chatgpt"])
                );
            }
        }
        Ok(())
    }

    #[test]
    fn reject_shared_sla_count_instead_of_elapsed_time() -> Result<()> {
        for fmt in ["tsv", "jsonl"] {
            let key = format!("sla-excess-{fmt}");
            let mut bad = answers();
            bad[&key] = bad[format!("sla-count-{fmt}")].clone();
            assert!(select(&[bad.clone(), bad.clone()]).is_err());
            assert_eq!(
                select(&[bad, answers()])?[&key]["sources"],
                json!(["chatgpt"])
            );
        }
        Ok(())
    }

    #[test]
    fn bundled_sources_and_recipes_are_reproducible() -> Result<()> {
        let pack: V = serde_json::from_str(include_str!("verified.json"))?;
        let mut proposals = [json!({}), json!({})];
        for op in ITEMS {
            for (i, (source, _)) in TEACHERS.iter().enumerate() {
                if list(&pack[op.key]["sources"]).contains(&json!(source)) {
                    proposals[i][op.key] = pack[op.key]["steps"].clone();
                }
            }
        }
        assert_eq!(select(&proposals)?, pack);
        Ok(())
    }
    #[test]
    fn separate_profiles_verify_and_fall_back_locally() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let first = Store::init(temp.path().join("first"), None)?;
        let second = Store::init(temp.path().join("second"), None)?;
        let mut local = select(&[answers(), V::Null])?;
        let other = json!(["trim", "nonempty", "upper", "unique", "sort"]);
        local["clean-codes"]["steps"] = other.clone();
        first.save(FILE, &local)?;
        let call = parse("očisti a seřaď skladové kódy: x\n X\n y", true).unwrap();
        let run = call.direct(&first)?;
        assert_eq!(run["operations"], other);
        assert_eq!(run["output"], "X\nY");
        local["clean-codes"]["steps"] = json!(["clean-codes", "sort"]);
        first.save(FILE, &local)?;
        assert_eq!(
            call.direct(&first)?["operations"],
            json!(BUNDLED["clean-codes"])
        );
        for op in ITEMS {
            for alias in op.aliases {
                let task = format!("{alias}: {}", op.example);
                let record = parse(&task, true).unwrap().direct(&second)?;
                assert_eq!(record["output"], op.expected);
                assert_eq!(record["usage"], json!({"input":0,"output":0}));
                assert_eq!(record["operations"], json!(BUNDLED[op.key]));
            }
        }
        assert!(!second.0.join(FILE).exists());
        assert!(!second.0.join("usage.jsonl").exists());
        Ok(())
    }
}
