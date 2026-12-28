//! docx_read.rs and xmlnode.rs (docx-read.js and cvt2d/xml.js, 0.17.0) against the JavaScript: `tests/data/docx_read_oracle.json`
//! came from `docx_read_oracle.mjs`. The archives are stored zips built from the same parts on each side.

use cc_io_cad::docx_read::*;
use cc_io_cad::xmlnode::{Node, all, num, parse_xml};
use cc_io_cad::zip::{DosDate, zip};
use serde_json::{Map, Value, json};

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
fn hex_of(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}
fn unhex(s: &str) -> Vec<u8> {
    (0..s.len() / 2).map(|i| u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).unwrap()).collect()
}
fn run_json(r: &Run) -> Value {
    json!({ "text": r.text, "b": r.b, "i": r.i, "u": r.u, "k": r.k, "size": r.size, "color": r.color, "font": r.font, "va": r.va })
}
fn para_json(p: &Para) -> Value {
    let mut m = Map::new();
    m.insert("type".into(), json!("para"));
    m.insert("align".into(), json!(p.align));
    m.insert("left".into(), json!(p.left));
    m.insert("first".into(), json!(p.first));
    m.insert("heading".into(), json!(p.heading));
    m.insert("list".into(), p.list.as_ref().map_or(Value::Null, |l| json!({ "level": l.level, "label": l.label })));
    m.insert("before".into(), json!(p.before));
    m.insert("after".into(), json!(p.after));
    m.insert("runs".into(), Value::Array(p.runs.iter().map(run_json).collect()));
    if let Some(s) = p.size {
        m.insert("size".into(), json!(s));
    }
    Value::Object(m)
}
fn block_json(b: &Block) -> Value {
    match b {
        Block::Para(p) => para_json(p),
        Block::PageBreak => json!({ "type": "pagebreak" }),
        Block::Picture(p) => {
            json!({ "type": "picture", "bytes": p.bytes.as_ref().map(|b| json!({ "hex": hex_of(b) })), "name": p.name, "w": p.w, "h": p.h, "cropped": p.cropped })
        }
        Block::Table(t) => json!({
            "type": "table", "cols": t.cols, "header": t.header, "merges": t.merges,
            "rows": t.rows.iter().map(|r| r.iter().map(|c| c.as_ref().map(|c| json!({ "paras": c.paras.iter().map(para_json).collect::<Vec<_>>(), "align": c.align, "fill": c.fill }))).collect::<Vec<_>>()).collect::<Vec<_>>(),
        }),
    }
}
fn list_json(l: &[Block]) -> Value {
    Value::Array(l.iter().map(block_json).collect())
}
fn docx_json(d: &Docx) -> Value {
    let c = &d.counts;
    json!({
        "blocks": list_json(&d.blocks), "headers": list_json(&d.headers), "footers": list_json(&d.footers), "footnotes": list_json(&d.footnotes), "textboxes": list_json(&d.textboxes),
        "counts": { "paragraphs": c.paragraphs, "tables": c.tables, "pictures": c.pictures, "headers": c.headers, "footers": c.footers, "footnotes": c.footnotes, "textboxes": c.textboxes, "equations": c.equations, "charts": c.charts, "diagrams": c.diagrams, "objects": c.objects, "comments": c.comments, "deleted": c.deleted, "justified": c.justified, "cropped": c.cropped, "nested": c.nested, "unread": c.unread, "cut": c.cut },
        "bodyPt": d.body_pt, "font": d.font, "textWidthMm": d.text_width_mm,
    })
}
fn node_json(n: &Node) -> Value {
    let mut a = Map::new();
    for (k, v) in &n.attrs {
        a.insert(k.clone(), json!(v));
    }
    json!({ "name": n.name, "attrs": Value::Object(a), "children": n.children.iter().map(node_json).collect::<Vec<_>>(), "text": n.text })
}

#[test]
fn docx_cases_match() {
    let w: Value = serde_json::from_str(include_str!("data/docx_read_oracle.json")).unwrap();
    for (name, c) in w["cases"].as_object().unwrap() {
        let entries: Vec<(String, Vec<u8>)> = c["parts"]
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
        let got = read_docx(&bytes);
        match (&got, c["r"].get("error").and_then(Value::as_str)) {
            (Err(e), Some(want)) => assert_eq!(e.to_string(), want, "{name}"),
            (Ok(d), None) => same(&docx_json(d), &c["r"], name),
            (g, want) => panic!("{name}: got {:?}, JS {want:?}", g.as_ref().map(|_| "ok")),
        }
    }
}

#[test]
fn docx_refusals_match() {
    let w: Value = serde_json::from_str(include_str!("data/docx_read_oracle.json")).unwrap();
    for (k, v) in w["raw"].as_object().unwrap() {
        let bytes: Vec<u8> = v["bytes"].as_array().unwrap().iter().map(|x| x.as_u64().unwrap() as u8).collect();
        let got = read_docx(&bytes).err().map(|e| e.to_string());
        assert_eq!(got.as_deref(), v["r"].as_str().filter(|r| *r != "ok"), "{k}");
    }
    for r in w["looksZip"].as_array().unwrap() {
        let b: Vec<u8> = r[0].as_array().unwrap().iter().map(|x| x.as_u64().unwrap() as u8).collect();
        assert_eq!(looks_zip(&b), r[1].as_bool().unwrap(), "looksZip {r}");
    }
    for r in w["formatNumber"].as_array().unwrap() {
        assert_eq!(format_number(r[1].as_f64().unwrap(), r[0].as_str().unwrap()), r[2].as_str().unwrap(), "formatNumber {r}");
    }
}

#[test]
fn xml_matches() {
    let w: Value = serde_json::from_str(include_str!("data/docx_read_oracle.json")).unwrap();
    for r in w["xml"].as_array().unwrap() {
        let x = r["x"].as_str().unwrap();
        match (parse_xml(x), r.get("err")) {
            (Ok(n), None) => {
                same(&node_json(&n), &r["r"], x);
                let mut v = Vec::new();
                all(&n, "b", &mut v);
                assert_eq!(v.len() as u64, r["all"].as_u64().unwrap(), "all {x}");
            }
            (Err(_), Some(_)) => {}
            (g, e) => panic!("{x}: {g:?} vs {e:?}"),
        }
    }
    for r in w["num"].as_array().unwrap() {
        let v = r[0].as_str();
        assert_eq!(num(v, 99.0), r[1].as_f64().unwrap(), "num {r}");
        assert_eq!(num(v, 0.0), r[2].as_f64().unwrap(), "num0 {r}");
    }
}
