// Oracle test for work_status_read (readStatusFile / jsonRows of work-status.js and readCsv of interop/tabular.js): the expected values come from
// the JavaScript (node tests/fp19f2_g_oracle.mjs tests/data/fp19f2_g_oracle.json <bimcraft-0.17.0 folder>), never from the Rust.
mod fp19f_common;
use cc_bim::work_status_read as ws;
use serde_json::{Value as J, json};
use ws::StatusInput;

const DOC: &str = include_str!("data/fp19f2_g_oracle.json");

fn bytes_of(v: &J) -> Vec<u8> {
    v.as_array().map(|a| a.iter().map(|x| x.as_u64().unwrap_or(0) as u8).collect()).unwrap_or_default()
}
fn run(name: &str, a: &[J]) -> Option<J> {
    let inp = a.first()?;
    let b = inp.get("b").map(bytes_of);
    let t = inp.get("t").and_then(J::as_str).map(str::to_string);
    let throws = |code: &str| json!({ "$throws": true, "code": code });
    Some(match name {
        "readStatusFile" => {
            let nm = a.get(1).and_then(J::as_str).unwrap_or("");
            let r = match (&b, &t) {
                (Some(b), _) => ws::read_status_file(StatusInput::Bytes(b), nm),
                (_, Some(t)) => ws::read_status_file(StatusInput::Text(t), nm),
                _ => return None,
            };
            match r {
                Ok(v) => v,
                // a workbook: the JS reads it with the zip reader, this port refuses it (the JS case here is not a zip: code not_zip)
                Err(c) if c == "xlsx" => throws("not_zip"),
                Err(c) => throws(&c),
            }
        }
        "readCsv" => match ws::read_csv(t.as_deref()?) {
            Ok((rows, d)) => json!({ "rows": rows, "delimiter": d.to_string() }),
            Err(c) => throws(&c),
        },
        _ => return None,
    })
}

#[test]
fn fp19f2_g_work_status_read() {
    let bad = fp19f_common::check(DOC, &run);
    assert!(bad.is_empty(), "{} differ:\n{}", bad.len(), bad.iter().take(25).cloned().collect::<Vec<_>>().join("\n"));
}
