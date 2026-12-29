//! tables/xlsx.js `writeXlsx` and powerline/outputs.js `quantitiesXlsx` (0.17.0) against the modules run under Node. Expected
//! values are the JavaScript's own:
//!   node.sh xl_oracle.mjs > tests/data/xlsx_oracle.json
//! (TZ=UTC; stored workbooks are compared byte for byte, deflated ones by their unpacked entries: a different deflate
//! encoder gives different compressed bytes for the same content.)

use cc_civil::powerline_outputs::QRow;
use cc_io_civil::xlsx::{XlsxOpts, quantities_xlsx, write_xlsx};
use cc_io_civil::zipfile::{DosDate, list_zip, unzip_entry};
use serde_json::{Map, Value};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/xlsx_oracle.json")).expect("oracle")
}
fn unhex(s: &str) -> Vec<u8> {
    (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).expect("hex")).collect()
}
/// The oracle's markers back to cells: NaN / Infinity / undefined are empty cells, `{ v: undefined }` has no `v`.
fn fix(v: &Value, in_array: bool) -> Value {
    match v {
        Value::String(s) if s == "$NaN" || s == "$Inf" || s == "$-Inf" => Value::Null,
        Value::String(s) if s == "$undefined" && in_array => Value::Null,
        Value::String(s) if s == "$-0" => serde_json::json!(-0.0),
        Value::Array(a) => Value::Array(a.iter().map(|x| fix(x, true)).collect()),
        Value::Object(o) => {
            let mut m = Map::new();
            for (k, x) in o {
                if x.as_str() == Some("$undefined") {
                    continue;
                }
                m.insert(k.clone(), fix(x, false));
            }
            Value::Object(m)
        }
        other => other.clone(),
    }
}
fn entries(b: &[u8]) -> Map<String, Value> {
    let mut m = Map::new();
    for e in list_zip(b).expect("zip") {
        let data = unzip_entry(b, &e, 1 << 24).expect("entry");
        m.insert(e.name.clone(), Value::String(String::from_utf8(data).expect("utf8")));
    }
    m
}
const STAMP: DosDate = DosDate { year: 2025, month: 3, day: 4, hour: 5, minute: 6, second: 8 };
const CREATED_MS: f64 = 1_741_064_768_999.0; // 2025-03-04T05:06:08.999Z

#[test]
fn workbooks_match_the_js_writer() {
    let o = oracle();
    for c in o["cases"].as_array().expect("cases") {
        let name = c["name"].as_str().unwrap_or("");
        let sheets: Vec<Value> = fix(&c["sheets"], false).as_array().cloned().unwrap_or_default();
        let op = |k: &str, d: &str| c["opts"].get(k).and_then(Value::as_str).unwrap_or(d).to_string();
        let opts = XlsxOpts {
            title: op("title", ""),
            creator: op("creator", "CadCraft"),
            currency: op("currency", "$"),
            created_ms: CREATED_MS,
            stamp: Some(STAMP),
            compress: false,
        };
        let stored = write_xlsx(&sheets, &opts);
        let want = unhex(c["stored"].as_str().unwrap_or(""));
        if stored != want {
            // find the first differing entry for a readable message
            let (g, w) = (entries(&stored), entries(&want));
            for (k, wv) in &w {
                assert_eq!(g.get(k), Some(wv), "{name}: entry {k}");
            }
            panic!("{name}: zip bytes differ ({} vs {})", stored.len(), want.len());
        }
        let packed = write_xlsx(&sheets, &XlsxOpts { compress: true, ..opts });
        assert_eq!(Value::Object(entries(&packed)), c["packedEntries"], "{name}: deflated entries");
    }
    // no stamp: 1980-01-01 on every entry
    let none = write_xlsx(
        &[serde_json::json!({ "name": "S", "rows": [["a", 1]] })],
        &XlsxOpts { created_ms: CREATED_MS, compress: false, ..XlsxOpts::default() },
    );
    assert_eq!(none, unhex(o["noStamp"].as_str().unwrap_or("")));
}

#[test]
fn quantities_workbook_matches_outputs_js() {
    let o = oracle();
    let rows: Vec<QRow> = o["q"]["rows"]
        .as_array()
        .expect("rows")
        .iter()
        .map(|r| {
            let s = |k: &str| r.get(k).and_then(Value::as_str).unwrap_or("").to_string();
            QRow {
                key: s("key"),
                name: s("name"),
                kind: s("kind"),
                unit: s("unit"),
                qty: r["qty"].as_f64().unwrap_or(0.0),
                note: s("note"),
                item: None,
            }
        })
        .collect();
    let want = |k: &str| o["q"][k].clone();
    assert_eq!(Value::Object(entries(&quantities_xlsx(&rows, None, CREATED_MS, STAMP, true))), want("default"), "default title");
    assert_eq!(Value::Object(entries(&quantities_xlsx(&rows, Some("My <title>"), CREATED_MS, STAMP, true))), want("titled"), "own title");
    assert_eq!(Value::Object(entries(&quantities_xlsx(&[], None, CREATED_MS, STAMP, true))), want("empty"), "no rows");
}
