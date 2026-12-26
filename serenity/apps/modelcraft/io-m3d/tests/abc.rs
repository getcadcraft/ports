//! io/abc.js (readAbc, importAbc) against the JavaScript's own results.
//!
//! The oracle: `tests/data/abc_oracle.json`, written by `node gen-abc.mjs > abc_oracle.json`: a script that writes
//! Alembic (Ogawa) archives by hand (a small writer for groups, data, compound / scalar / array properties with size
//! hints, stored-sample ranges, constant properties, indexed and inline metadata, four time samplings), reads each with
//! `io/abc.js` (`i18n.js` initialised with `lang/en.json`) at several times and imports it into a `Model`. 29 archives:
//! a clockwise cube with no normals, with outward and with inward normals, uv as an array and as an indexed compound,
//! `uni` and `con` scopes and an index past the values, every xform operation with nesting, an object that does not
//! inherit and a mesh with children, control characters and long names, a cache read at 11 times, stored-sample ranges,
//! eleven POD types, subdivision surfaces, points / cameras / unknown schemas as notes, faces under three corners, a
//! file with no time samplings, string face counts, xforms with unknown operations / too few values / NaN / infinite scale / string values.
//! Then 5 × 118 archives cut short or with one byte changed (digest of what was read) and 16 refused by hand.

mod common;

use cc_io_m3d::abc::{AbcNode, AbcParam, import_abc, read_abc};
use cc_m3d::Model;
use common::{mesh_summary, same, unhex};
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/abc_oracle.json");

fn param(p: &Option<AbcParam>) -> Value {
    match p {
        None => Value::Null,
        Some(p) => json!({"vals": p.vals, "indices": p.indices, "scope": p.scope, "nc": p.nc}),
    }
}

fn node(n: &AbcNode) -> Value {
    json!({"name": n.name, "schema": n.schema, "matrix": n.matrix, "inherits": n.inherits,
        "mesh": n.mesh.as_ref().map_or(Value::Null, |m| json!({"positions": m.positions, "indices": m.indices, "counts": m.counts,
            "uv": param(&m.uv), "N": param(&m.n), "subd": m.subd, "samples": m.samples})),
        "children": n.children.iter().map(node).collect::<Vec<_>>()})
}

fn insts(model: &Model, def: &str, depth: usize) -> Value {
    let d = model.def(def).expect("def");
    let mut out = Vec::new();
    for (_, i) in d.insts.iter() {
        let sd = model.def(&i.def).expect("sub");
        out.push(json!({"name": i.name, "m": i.m, "def": {"name": sd.name, "kind": sd.kind,
            "mesh": sd.mesh.as_ref().map_or(Value::Null, mesh_summary),
            "insts": if depth < 8 { insts(model, &i.def, depth + 1) } else { json!([]) }}}));
    }
    Value::Array(out)
}

fn lite(b: &[u8]) -> Value {
    match read_abc(b, None) {
        Ok(a) => {
            fn walk(o: &AbcNode, n: &mut f64, ms: &mut f64, ps: &mut f64, m2: &mut f64) {
                *n += 1.0;
                if let Some(m) = &o.mesh {
                    *ms += 1.0;
                    *ps += m.positions.len() as f64;
                }
                if let Some(m) = &o.matrix {
                    *m2 += m.iter().sum::<f64>();
                }
                for c in &o.children {
                    walk(c, n, ms, ps, m2);
                }
            }
            let (mut n, mut ms, mut ps, mut m2) = (0.0, 0.0, 0.0, 0.0);
            walk(&a.objects, &mut n, &mut ms, &mut ps, &mut m2);
            let notes: serde_json::Map<String, Value> = a.notes.iter().map(|(k, v)| (k.clone(), json!(v))).collect();
            json!({"ok": {"n": n, "ms": ms, "ps": ps, "ms2": if m2.is_finite() { json!(m2) } else { Value::Null }, "notes": notes, "samples": a.samples, "times": a.times}})
        }
        Err(e) => json!({"err": e.message, "code": e.code}),
    }
}

fn check_lite(want: &Value, got: &Value, tag: &str) {
    assert_eq!(want["err"], got["err"], "{tag}");
    if !want["code"].is_null() {
        assert_eq!(want["code"], got["code"], "{tag}");
    }
    if want["ok"].is_object() {
        if let Err(e) = same(&want["ok"], &got["ok"], tag) {
            panic!("{e}");
        }
    }
}

#[test]
fn read_and_import_match_the_javascript() {
    let o: Value = serde_json::from_str(ORACLE).expect("oracle");
    let cases = o["cases"].as_array().expect("cases");
    assert_eq!(cases.len(), 29);
    for c in cases {
        let name = c["name"].as_str().expect("name");
        let bytes = unhex(c["hex"].as_str().expect("hex"));
        for r in c["results"].as_array().expect("results") {
            let tag = format!("{name} @ {}", r["time"]);
            let res = &r["res"];
            match read_abc(&bytes, r["time"].as_f64()) {
                Err(e) => {
                    assert_eq!(res["err"].as_str(), Some(e.message.as_str()), "{tag}");
                    if !res["code"].is_null() {
                        assert_eq!(res["code"].as_str(), Some(e.code), "{tag}");
                    }
                }
                Ok(abc) => {
                    assert!(res["err"].is_null(), "{tag}: the JavaScript refused it: {}", res["err"]);
                    let ok = &res["ok"];
                    let notes: serde_json::Map<String, Value> = abc.notes.iter().map(|(k, v)| (k.clone(), json!(v))).collect();
                    let got = json!({"objects": node(&abc.objects), "samples": abc.samples, "times": abc.times, "notes": notes, "fileVersion": abc.file_version});
                    if let Err(e) = same(&ok["abc"], &got, &format!("{tag} read")) {
                        panic!("{e}");
                    }
                    let mut model = Model::new();
                    let imp = import_abc(&mut model, &abc, "Cache");
                    if let Err(e) = same(&ok["report"], &Value::Object(imp.report.clone()), &format!("{tag} report")) {
                        panic!("{e}");
                    }
                    let tree = json!({"name": model.def(&imp.def).expect("def").name, "insts": insts(&model, &imp.def, 0)});
                    if let Err(e) = same(&ok["tree"], &tree, &format!("{tag} model")) {
                        panic!("{e}");
                    }
                }
            }
        }
    }
}

#[test]
fn hostile_files() {
    let o: Value = serde_json::from_str(ORACLE).expect("oracle");
    let cases = o["cases"].as_array().expect("cases");
    let srcs: Vec<Vec<u8>> = cases.iter().map(|c| unhex(c["hex"].as_str().expect("hex"))).collect();
    let hostile = o["hostile"].as_array().expect("hostile");
    assert!(hostile.len() > 500);
    for (k, h) in hostile.iter().enumerate() {
        let b = &srcs[h["src"].as_u64().expect("src") as usize];
        let at = h["at"].as_u64().expect("at") as usize;
        let data: Vec<u8> = if h["op"] == "cut" {
            b[..at].to_vec()
        } else {
            let mut c = b.clone();
            c[at] = h["v"].as_u64().expect("v") as u8;
            c
        };
        check_lite(&h["res"], &lite(&data), &format!("hostile {k} {} @{at}", h["op"]));
    }
    for h in o["hand"].as_array().expect("hand") {
        let name = h["name"].as_str().expect("name");
        check_lite(&h["res"], &lite(&unhex(h["hex"].as_str().expect("hex"))), name);
    }
}
