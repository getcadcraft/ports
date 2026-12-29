//! writeNc1 (with the markings: KO outlines of plates welded on, SI part mark; rolled parts as the straight bar, bends, slots, edge preparations, mitres,
//! copes), ncRefusal, ncOutlines and markOutlines of nc1.js of 0.17.0 against the JS run under node. Oracle data: tests/data/nc1_017_oracle.json, made with
//! `node --import ./reg.mjs o_nc1.mjs conn17_raw.json nc1_017_oracle.json` (o_nc1.mjs imports model.js, build.js and nc1.js of DetailCraft 0.17.0, builds 21
//! models (the connection models of cc-detail's tests/conn_017.rs and copes, cut ends, curved members and plates of its own) and writes each part's NC text
//! with and without markings, its refusal, outlines and mark outlines; the i18n stub gives `key#[[name, value]]` for refusals and the bare key inside NC
//! text, as the Rust catalogs do for the keys of 0.17 they lack). Numbers are rounded to nine decimals in the file.

use cc_detail::build::{Part, build_017};
use cc_detail::i18n::{F, t};
use cc_detail::model::read_model_json;
use cc_io_detail::nc1::NcInfo;
use cc_io_detail::nc1_write::{MarkOutlines, NcInfo017, Outline, mark_outlines, nc_outlines, nc_refusal_017, write_nc1_017};
use serde_json::Value;

fn n(v: &Value) -> f64 {
    match v {
        Value::String(s) if s == "@nan" => f64::NAN,
        _ => v.as_f64().unwrap_or(f64::NAN),
    }
}
fn render(s: &str) -> String {
    match s.split_once('#') {
        Some((k, f)) if !k.contains(' ') => {
            let fills: Vec<(String, String)> = serde_json::from_str(f).unwrap_or_default();
            let fs: Vec<(&str, F)> = fills
                .iter()
                .map(|(a, b)| {
                    (
                        a.as_str(),
                        if b.starts_with("nc.kind.") {
                            F::from(t(b, &[]).as_str())
                        } else {
                            b.parse::<f64>().map_or_else(|_| F::from(b.as_str()), F::N)
                        },
                    )
                })
                .collect();
            t(k, &fs)
        }
        _ => s.to_string(),
    }
}
fn outlines(v: &Value) -> Vec<Outline> {
    v.as_array()
        .into_iter()
        .flatten()
        .map(|o| Outline {
            face: o["face"].as_str().and_then(|s| s.chars().next()).unwrap_or('?'),
            pts: o["pts"].as_array().into_iter().flatten().map(|q| [n(&q[0]), n(&q[1])]).collect(),
        })
        .collect()
}
fn same(a: &[Outline], b: &[Outline], what: &str) {
    assert_eq!(a.len(), b.len(), "{what}: count");
    for (x, y) in a.iter().zip(b) {
        assert_eq!(x.face, y.face, "{what}: face");
        assert_eq!(x.pts.len(), y.pts.len(), "{what}: points");
        for (p, q) in x.pts.iter().zip(&y.pts) {
            assert!((p[0] - q[0]).abs() < 1e-6 && (p[1] - q[1]).abs() < 1e-6, "{what}: {p:?} vs {q:?}");
        }
    }
}
/// Two NC texts line by line; the numbers of a line within 1e-6 of each other (the files write two decimals, so a rounding at the edge is allowed one unit).
fn same_text(g: &str, w: &str, what: &str) {
    let (gl, wl): (Vec<&str>, Vec<&str>) = (g.split("\r\n").collect(), w.split("\r\n").collect());
    assert_eq!(gl.len(), wl.len(), "{what}: line count\n{g}\n---\n{w}");
    for (i, (a, b)) in gl.iter().zip(&wl).enumerate() {
        assert_eq!(a, b, "{what}: line {i}");
    }
}
fn mark_same(g: &MarkOutlines, w: &Value, what: &str) {
    same(&g.outlines, &outlines(&w["outlines"]), &format!("{what} outlines"));
    same(&g.under, &outlines(&w["under"]), &format!("{what} under"));
    assert_eq!(g.differ, w["differ"].as_bool().unwrap_or(false), "{what}: differ");
}

#[test]
fn nc_files_read_as_the_js_writes_them() {
    let cases: Vec<Value> = serde_json::from_str(include_str!("data/nc1_017_oracle.json")).unwrap_or_default();
    assert!(cases.len() >= 20);
    let (mut files, mut signed, mut outlined, mut refused) = (0, 0, 0, 0);
    for c in &cases {
        let name = c["name"].as_str().unwrap_or("");
        let Ok((state, _)) = read_model_json(c["text"].as_str().unwrap_or("")) else { panic!("{name}: read") };
        let built = build_017(&state).unwrap_or_else(|e| panic!("{name}: {e}"));
        for p in c["parts"].as_array().cloned().unwrap_or_default() {
            let id = p["id"].as_str().unwrap_or("");
            let what = format!("{name} {id}");
            let part: &Part = built.get(id).unwrap_or_else(|| panic!("{what}: no part"));
            let want_refusal = p["refusal"].as_str().map(render);
            assert_eq!(nc_refusal_017(part), want_refusal, "{what}: refusal");
            if want_refusal.is_some() {
                refused += 1;
            }
            same(&nc_outlines(part, &built), &outlines(&p["outlines"]), &format!("{what} ncOutlines"));
            if !p["outlines"].as_array().is_none_or(Vec::is_empty) {
                outlined += 1;
            }
            let Some(mo) = mark_outlines(&[id.to_string()], &built) else { panic!("{what}: mark outlines") };
            mark_same(&mo, &p["mark"], &what);
            let info = |order: &str, count: &str, sign: bool, o: &MarkOutlines| NcInfo017 {
                base: NcInfo { order: order.into(), mark: id.into(), count: count.into(), phase: "1".into() },
                sign,
                outlines: o.outlines.clone(),
                under: o.under.clone(),
            };
            if let Some(w) = p["nc"].as_str() {
                same_text(&write_nc1_017(part, &info("ORD-1", "2", true, &mo)), w, &format!("{what} nc"));
                files += 1;
                if w.contains("\r\nSI\r\n") {
                    signed += 1;
                }
            }
            if let Some(w) = p["nc0"].as_str() {
                let none = MarkOutlines { outlines: vec![], under: vec![], differ: false };
                same_text(&write_nc1_017(part, &info("O", "1", false, &none)), w, &format!("{what} nc0"));
            }
        }
        for q in c["pairs"].as_array().cloned().unwrap_or_default() {
            let ids = [q[0].as_str().unwrap_or("").to_string(), q[1].as_str().unwrap_or("").to_string()];
            let Some(mo) = mark_outlines(&ids, &built) else { panic!("{name}: pair") };
            mark_same(&mo, &q[2], &format!("{name} pair {ids:?}"));
        }
    }
    assert!(files >= 80 && signed >= 60 && outlined >= 5 && refused >= 2, "{files} {signed} {outlined} {refused}");
}
