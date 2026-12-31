//! `read_part` against part.js (0.17.0) on the header keys of a part file: created, description, worked time, kernel, meshOk,
//! designKind, mirrored, combView, imported, openReport, pmi, ownForms, an extrude's plateCheck, picture, followWall, the Wall rule, and a
//! configuration row's `texts`. Expected values: tests/oracle_js/read_header17_oracle.mjs run under node on the real 0.17.0 app.

mod common;
use cc_part::part;
use common::close;
use serde_json::{Value, json};

#[test]
fn read_part_reads_the_header_keys_as_the_js_does() {
    let data: Value = serde_json::from_str(include_str!("data/read_header17_oracle.json")).expect("oracle json");
    let mut bad: Vec<String> = Vec::new();
    for c in data["cases"].as_array().expect("cases") {
        let name = c["name"].as_str().unwrap_or("");
        if let Some(lens) = c.get("lens") {
            let strokes: Vec<Value> = lens
                .as_array()
                .expect("lens")
                .iter()
                .map(|n| Value::Array(vec![json!(1); 3 * usize::try_from(n.as_u64().unwrap_or(0)).unwrap_or(0)]))
                .collect();
            let raw = json!({ "format": "partcraft", "version": 2, "name": "R", "units": "mm", "resolution": 32, "seq": 100, "rollback": null, "features": [],
                "pmi": { "source": "s", "drawn": [{ "name": "a", "strokes": strokes }] } });
            let kept: Vec<Vec<usize>> = match part::read_part(&raw) {
                Ok(p) => p["pmi"]["drawn"]
                    .as_array()
                    .map(|d| {
                        d.iter()
                            .map(|x| {
                                x["strokes"]
                                    .as_array()
                                    .map(|s| s.iter().map(|v| v.as_array().map_or(0, Vec::len)).collect())
                                    .unwrap_or_default()
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
                Err(e) => {
                    bad.push(format!("{name}: {e}"));
                    continue;
                }
            };
            close(&c["kept"], &json!(kept), name, &mut bad);
            continue;
        }
        let got = part::read_part(&c["raw"]);
        match (c.get("ok"), got) {
            (Some(want), Ok(g)) => close(want, &g, name, &mut bad),
            (Some(_), Err(e)) => bad.push(format!("{name}: Rust error: {e}")),
            (None, Ok(_)) => bad.push(format!("{name}: the JS refused ({}) and Rust read it", c["err"])),
            (None, Err(e)) => {
                let want = c["err"].as_str().unwrap_or("");
                // the JS ran without a catalog: it answers the key (with `name: ` before a row's own words); the Rust has the words
                let words = |k: &str| cc_part::i18n::t(k, &[("name", cc_part::i18n::F::from("A"))]);
                let said = match want.split_once(": ") {
                    Some((n, k)) if k.contains('.') && !k.contains(' ') => format!("{n}: {}", words(k)),
                    _ => words(want),
                };
                let said2 = words(want);
                let unknown = want == "configs.err.unknown" && e.starts_with("Configuration A sets ");
                if e != want && e != said && e != said2 && !unknown && !(want.starts_with("sheet.forms.file") && e.contains(' ')) {
                    bad.push(format!("{name}: error {e:?} != {want:?}"));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{} differences, first: {:#?}", bad.len(), &bad[..bad.len().min(60)]);
}
