//! sldprt/xt.js (0.17.0) against the JS: `node tests/oracle_js/sldprt_xt.mjs <partcraft-0.17.0>/app > tests/data/sldprt_xt_oracle.json`.
//! Made-up neutral-binary transmit files (every base node type, own layouts, new node types, big pointers), and damaged ones: every cut, byte flips,
//! bad heads, schemas, lengths and pointers. Nodes, counts, layouts, the end offset, and the refusal's code and params.

mod p1common;

use cc_part::jv;
use cc_part::sldprt_xt::{base_fields, base_table, parse_field, read_transmit};
use p1common::{report, same};
use serde_json::{Value, json};

const DATA: &str = include_str!("data/sldprt_xt_oracle.json");

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap_or(0)).collect()
}

#[test]
fn sldprt_xt_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let mut bad = Vec::new();
    // the base schema table: every type, name and field spec as the module's BASE
    let js_base = root["base"].as_object().expect("base");
    assert_eq!(js_base.len(), base_table().len());
    for (t, name, spec) in base_table() {
        let row = jv::arr(js_base.get(&t.to_string()));
        assert_eq!(row[0].as_str(), Some(*name), "type {t}");
        assert_eq!(row[1].as_str(), Some(*spec), "type {t}");
        let f = base_fields(*t).expect("fields");
        assert_eq!(f.len(), spec.split(' ').count());
        assert_eq!(f[0], parse_field(spec.split(' ').next().unwrap_or("")));
    }
    let (mut ok, mut refused) = (0, 0);
    for c in jv::arr(root.get("cases")) {
        let name = c["name"].as_str().unwrap_or("");
        let bytes = unhex(c["hex"].as_str().unwrap_or(""));
        match (read_transmit(&bytes), c["out"].get("threw")) {
            (Ok(r), None) => {
                ok += 1;
                let nodes: Vec<Value> = r.xt.nodes.iter().map(|(k, v)| json!([k.parse::<f64>().unwrap_or(f64::NAN), v])).collect();
                let layouts: Vec<Value> = r
                    .layouts
                    .iter()
                    .map(|(t, l)| json!([t, l.name, l.variable, l.fields.iter().map(|f| json!([f.name, f.ty, f.n])).collect::<Vec<_>>()]))
                    .collect();
                let got =
                    json!({"version": r.version, "schema": r.schema, "nodes": nodes, "counts": r.counts, "layouts": layouts, "end": r.end});
                same(&c["out"]["ok"], &got, name, &mut bad);
            }
            (Err(e), Some(w)) => {
                refused += 1;
                if w["code"].as_str() != Some(e.code) {
                    bad.push(format!("{name}: code JS {} != Rust {}", w["code"], e.code));
                } else {
                    same(&w["params"], &e.params, &format!("{name} params"), &mut bad);
                }
            }
            (a, b) => bad.push(format!("{name}: Rust {:?} against JS {b:?}", a.map(|_| "read").map_err(|e| e.code))),
        }
    }
    assert!(ok >= 30 && refused >= 100, "{ok} read, {refused} refused");
    report("sldprt_xt", &bad);
}
