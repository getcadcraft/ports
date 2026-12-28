//! docx_place.rs `place_docx` (docx-place.js placeDocx, 0.17.0) against the JavaScript: `tests/data/docx_place_oracle.json` came
//! from `docx_place_oracle.mjs`; the documents are the cases of `docx_read_oracle.json`. Table blocks (tables.js / tables-cad.js)
//! and .emf / .wmf pictures are not covered: the runs that have them turn tables off.

use cc_cad::Doc;
use cc_io_cad::docx_place::{PlaceOpts, place_docx};
use cc_io_cad::docx_read::read_docx;
use cc_io_cad::zip::{DosDate, zip};
use serde_json::Value;

fn same(a: &Value, b: &Value, what: &str) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
            assert!(x == y || (x - y).abs() <= 1e-9 * (1.0 + y.abs()), "{what}: {x} vs {y}");
        }
        (Value::Object(x), Value::Object(y)) => {
            let ks: Vec<&String> = x.keys().chain(y.keys()).collect();
            for k in ks {
                same(x.get(k).unwrap_or(&Value::Null), y.get(k).unwrap_or(&Value::Null), &format!("{what}.{k}"));
            }
        }
        (Value::Array(x), Value::Array(y)) => {
            assert_eq!(x.len(), y.len(), "{what} length");
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                same(p, q, &format!("{what}[{i}]"));
            }
        }
        _ => assert_eq!(a, b, "{what}"),
    }
}
fn unhex(s: &str) -> Vec<u8> {
    (0..s.len() / 2).map(|i| u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).unwrap()).collect()
}
fn hex_of(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

#[test]
fn place_docx_matches() {
    let src: Value = serde_json::from_str(include_str!("data/docx_read_oracle.json")).unwrap();
    let w: Value = serde_json::from_str(include_str!("data/docx_place_oracle.json")).unwrap();
    for (n, run) in w["runs"].as_array().unwrap().iter().enumerate() {
        let name = run["name"].as_str().unwrap();
        let tag = format!("run {n} {name}");
        let entries: Vec<(String, Vec<u8>)> = src["cases"][name]["parts"]
            .as_object()
            .unwrap()
            .iter()
            .map(|(k, v)| {
                (
                    k.clone(),
                    if let Some(h) = v.get("hex").and_then(Value::as_str) { unhex(h) } else { v.as_str().unwrap().as_bytes().to_vec() },
                )
            })
            .collect();
        let bytes = zip(&entries, DosDate { year: 2024, month: 1, day: 1, hour: 0, minute: 0, second: 0 }).unwrap();
        let data = read_docx(&bytes).unwrap();
        let o = &run["opts"];
        let flag = |k: &str, d: bool| o.get(k).and_then(Value::as_bool).unwrap_or(d);
        let opts = PlaceOpts {
            at: (o["at"]["x"].as_f64().unwrap(), o["at"]["y"].as_f64().unwrap()),
            h: o.get("h").and_then(Value::as_f64).unwrap_or(0.0),
            width: o.get("width").and_then(Value::as_f64).unwrap_or(0.0),
            per_para: flag("perPara", false),
            side: flag("side", false),
            text: flag("text", true),
            tables: flag("tables", true),
            pictures: flag("pictures", true),
            headers: flag("headers", false),
            footnotes: flag("footnotes", false),
            textboxes: flag("textboxes", false),
            stem: o.get("stem").and_then(Value::as_str).map(str::to_string),
        };
        let mut doc = Doc::new();
        let p = place_docx(&mut doc, &data, &opts).unwrap();
        let r = &run["r"];
        assert_eq!(p.ids, r["ids"].as_array().unwrap().iter().map(|x| x.as_u64().unwrap()).collect::<Vec<_>>(), "{tag} ids");
        let m = &r["made"];
        assert_eq!(
            (p.made.text, p.made.tables, p.made.pictures, p.made.page_breaks),
            (
                m["text"].as_u64().unwrap() as usize,
                m["tables"].as_u64().unwrap() as usize,
                m["pictures"].as_u64().unwrap() as usize,
                m["pageBreaks"].as_u64().unwrap() as usize
            ),
            "{tag} made"
        );
        let l = &r["left"];
        assert_eq!(
            (p.left.pictures, p.left.unsupported, p.left.table_cut, p.left.tables_blocked),
            (
                l["pictures"].as_u64().unwrap() as usize,
                l["unsupported"].as_u64().unwrap() as usize,
                l["tableCut"].as_u64().unwrap() as usize,
                0
            ),
            "{tag} left"
        );
        same(&serde_json::json!(p.height), &r["height"], &format!("{tag} height"));
        same(&serde_json::json!(p.width), &r["width"], &format!("{tag} width"));
        let ents: Vec<Value> = doc.all().iter().map(|e| e.to_value()).collect();
        same(&Value::Array(ents), &run["ents"], &format!("{tag} ents"));
        let blocks: Vec<Value> = doc.blocks.values().map(|b| b.to_value()).collect();
        let jb: Vec<Value> = run["blocks"].as_array().unwrap().clone();
        assert_eq!(blocks.len(), jb.len(), "{tag} blocks");
        for (a, b) in blocks.iter().zip(&jb) {
            same(&a["name"], &b["name"], &format!("{tag} block name"));
            same(&a["entities"], &b["entities"], &format!("{tag} block {} entities", b["name"]));
        }
        let styles: Vec<Value> = doc.text_styles.iter().map(|(k, v)| serde_json::json!([k, v])).collect();
        same(&Value::Array(styles), &run["styles"], &format!("{tag} styles"));
        let pics: Vec<Value> =
            doc.pictures.iter().map(|(k, v)| serde_json::json!([k, v.name, v.w, v.h, v.mime, hex_of(&v.bytes)])).collect();
        same(&Value::Array(pics), &run["pictures"], &format!("{tag} pictures"));
    }
}
