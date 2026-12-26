//! analytical-ifc.js against the JavaScript: `tests/data/analytical_ifc_oracle.json` (made by
//! `tests/analytical_ifc_oracle.mjs`, which runs the 0.16.0 JavaScript under node on the wall-adopt fixture: writes the
//! analytical model into it in millimetres and in metres + kilonewtons, reads it back, replaces and removes it, and reads
//! edited copies of the written file). Every line the write made, the journal, the left-out kinds and every read result
//! are compared; floats to 1e-9 (relative above 1).

use std::collections::BTreeMap;
use std::sync::Arc;

use cc_bim::analytical_ifc::{self as ai, AnalyticalFile, Choice};
use cc_bim::draw::writer::W;
use cc_bim::wapi::{Api, JV, Line, P};
use serde_json::{Value as J, json};

fn load() -> J {
    let p = format!("{}/tests/data/analytical_ifc_oracle.json", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{p}: {e}"))).unwrap_or_else(|e| panic!("{p}: {e}"))
}
fn f(v: &J) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
fn close(a: &J, b: &J, path: &str) {
    match (a, b) {
        (J::Number(_), J::Number(_)) | (J::Null, J::Number(_)) | (J::Number(_), J::Null) => {
            let (x, y) = (f(a), f(b));
            if x.is_nan() || y.is_nan() || !x.is_finite() || !y.is_finite() {
                assert!(!x.is_finite() && !y.is_finite(), "{path}: {a} vs {b}");
            } else {
                assert!((x - y).abs() <= 1e-9 * y.abs().max(1.0), "{path}: {a} vs {b}");
            }
        }
        (J::Array(x), J::Array(y)) => {
            assert_eq!(x.len(), y.len(), "{path}: length {a} vs {b}");
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                close(p, q, &format!("{path}[{i}]"));
            }
        }
        (J::Object(x), J::Object(y)) => {
            let mut kx: Vec<_> = x.keys().collect();
            let mut ky: Vec<_> = y.keys().collect();
            kx.sort();
            ky.sort();
            assert_eq!(kx, ky, "{path}: keys");
            for k in x.keys() {
                close(&x[k], &y[k], &format!("{path}.{k}"));
            }
        }
        _ => assert_eq!(a, b, "{path}"),
    }
}
fn edit(text: &str, e: &J) -> String {
    match e["op"].as_str() {
        Some("drop") => {
            let c = e["contains"].as_str().unwrap();
            text.split('\n').filter(|l| !l.contains(c)).collect::<Vec<_>>().join("\n")
        }
        _ => {
            let from = e["from"].as_str().unwrap();
            assert!(text.contains(from), "edit does nothing: {from}");
            text.replacen(from, e["to"].as_str().unwrap(), 1)
        }
    }
}
fn edits(text: &str, list: &J) -> String {
    list.as_array().unwrap().iter().fold(text.to_string(), |t, e| edit(&t, e))
}
fn open(text: String) -> Api {
    Api::open(Arc::from(text.into_bytes().into_boxed_slice()), 1).unwrap()
}

fn pj(p: &P) -> J {
    match p {
        P::Undef | P::Null => J::Null,
        P::Bool(b) => json!(b),
        P::Num(n) => json!(n),
        P::Str(s) => json!(s.lossy()),
        P::Arr(a) => J::Array(a.iter().map(pj).collect()),
        P::Obj => json!({"o": 1}),
    }
}
fn jv(v: &JV) -> J {
    match v {
        JV::Null => J::Null,
        JV::Derived => json!({"t": null, "v": null}),
        JV::H(n) => json!({"h": n}),
        JV::Num(n) => json!(n),
        JV::Str(s) => json!(s.lossy()),
        JV::Bool(b) => json!(b),
        JV::T(t) => json!({"t": t.name.as_deref(), "v": pj(&t.v)}),
        JV::L(l) => J::Array(l.iter().map(jv).collect()),
    }
}
fn line_json(l: &Line, fresh: bool) -> J {
    let mut o = serde_json::Map::new();
    o.insert("c".into(), json!(&*l.class));
    for (k, v) in &l.attrs {
        if matches!(v, JV::Null) {
            continue;
        }
        o.insert(k.to_string(), if &**k == "GlobalId" && fresh { json!("<guid>") } else { jv(v) });
    }
    J::Object(o)
}
fn snap(api: &Api) -> BTreeMap<u64, (f64, String)> {
    let mut m = BTreeMap::new();
    for i in 1..=api.f.max_id as u64 {
        let id = i as f64;
        if let Ok(Some(l)) = api.line(id) {
            m.insert(i, (id, line_json(&l, false).to_string()));
        }
    }
    m
}

fn rel6(r: &[bool; 6]) -> J {
    json!(r.to_vec())
}
fn file_json(f: &AnalyticalFile) -> J {
    json!({
        "name": f.name, "nodes": f.nodes, "supports": f.supports, "model": f.model, "warnings": f.warnings, "ours": f.ours,
        "leftOut": f.left_out, "loadsRead": f.loads_read, "hasCases": f.has_cases, "surfaceMembers": f.surface_members,
        "members": f.members.iter().map(|b| json!({"id": b.id, "i": b.i, "j": b.j, "section": b.section, "material": b.material,
            "roll": b.roll, "rel": {"i": rel6(&b.rel_i), "j": rel6(&b.rel_j)}, "gid": b.gid})).collect::<Vec<_>>(),
    })
}

/// Everything `readAll` of the oracle script read, from our side: the same keys, the same `threw` marks.
fn read_all(api: &mut Api, want: &J, what: &str) {
    if want.is_null() {
        return;
    }
    let file = ai::read_analytical_ifc(api);
    match (&want["file"], &file) {
        (w, Err(e)) => assert!(w["threw"].is_string(), "{what}: we threw ({e:?}), JS did not"),
        (w, Ok(None)) => assert!(w.is_null(), "{what}: we read none, JS: {w}"),
        (w, Ok(Some(x))) => {
            assert!(!w["threw"].is_string(), "{what}: JS threw {w}");
            close(&file_json(x), w, &format!("{what}.file"));
        }
    }
    let info = ai::analytical_ifc_info(api);
    match (&want["info"], &info) {
        (w, Err(_)) => assert!(w["threw"].is_string(), "{what}: info threw, JS did not: {w}"),
        (w, Ok(None)) => assert!(w.is_null(), "{what}: info none, JS: {w}"),
        (w, Ok(Some(i))) => close(
            &json!({"nodes": i.nodes, "members": i.members, "supports": i.supports, "plates": i.plates, "cases": i.cases,
                "combos": i.combos, "loads": i.loads, "leftOut": i.left_out, "ours": i.ours}),
            w,
            &format!("{what}.info"),
        ),
    }
    let c = ai::read_records_choice(api);
    match (&want["choice"], &c) {
        (w, Err(_)) => assert!(w["threw"].is_string(), "{what}: choice threw, JS did not"),
        (w, Ok(c)) => close(&json!({"source": c.source, "settings": c.settings}), w, &format!("{what}.choice")),
    }
    let Ok(Some(file)) = file else { return };
    if want["settings"].is_null() && want["frames"].is_null() {
        return;
    }
    let base = json!({"zoom": 2, "cases": [], "keep": "me"});
    let st = ai::settings_from_file(&file, &base);
    match &want["settings"] {
        w if w["threw"].is_string() => assert!(st.is_err(), "{what}: settings should throw"),
        w => close(&st.unwrap(), w, &format!("{what}.settings")),
    }
    if let Some(frames) = want["frames"].as_object() {
        for (k, w) in frames {
            let an = &want["analyses"][k];
            let name = format!("Name {k}");
            let got = ai::frame_from_file(&file, an, &name);
            if w["threw"].is_string() {
                assert!(got.is_err(), "{what}.frames.{k}: should throw");
                continue;
            }
            let x = got.unwrap_or_else(|e| panic!("{what}.frames.{k}: {e:?}"));
            let parts: Vec<J> = x
                .parts
                .iter()
                .map(|(g, l)| json!([g, l.iter().map(|p| json!({"k": p.k, "s0": p.s0, "s1": p.s1})).collect::<Vec<_>>()]))
                .collect();
            close(
                &json!({"model": x.model, "parts": parts, "nodes": x.nodes, "notes": x.notes, "warnings": x.warnings, "leftOutFile": x.left_out_file}),
                w,
                &format!("{what}.frames.{k}"),
            );
        }
    }
}

#[test]
fn the_records_match_the_javascript() {
    let d = load();
    let warm = d["warm"].as_str().unwrap().to_string();
    for (si, sc) in d["scenarios"].as_array().unwrap().iter().enumerate() {
        let text = edits(&warm, &sc["extra"]);
        let mut api = open(text);
        let frame = json!({"model": sc["model"]});
        let gid = sc["gidOf"].as_bool().unwrap_or(false);
        let gid_of = |b: &J| format!("GID-{}", b["id"].as_str().unwrap_or(""));
        for st in sc["steps"].as_array().unwrap() {
            let name = st["name"].as_str().unwrap();
            let what = format!("scenario {si} ({}, {}, gid {gid}) step {name}", sc["variant"], sc["frame"]);
            let before = snap(&api);
            let top = api.f.max_id;
            let mut journal = None;
            let mut id = None;
            let mut ids = None;
            let mut left = None;
            match name {
                "read-nothing" => {}
                "warm-up" => continue,
                "write" | "write-again" => {
                    let g: Option<&dyn Fn(&J) -> String> = if gid { Some(&gid_of) } else { None };
                    let (r, lo) = ai::write_analytical_ifc(&mut api, &frame, g).unwrap_or_else(|e| panic!("{what}: {e:?}"));
                    journal = Some(r.journal);
                    id = r.id;
                    ids = Some(r.ids);
                    left = Some(lo);
                }
                "remove" => {
                    let r = ai::remove_analytical_ifc(&mut api).unwrap();
                    journal = Some(r.journal);
                    id = r.id;
                    ids = Some(r.ids);
                }
                "put-choice" | "put-choice-beams" => {
                    let c = if name == "put-choice" {
                        Choice { source: "records".into(), settings: "{\"a\":1}".into() }
                    } else {
                        Choice { source: "beams".into(), settings: String::new() }
                    };
                    let mut w = W::new(&mut api).unwrap();
                    let ((), j) = w.run(|w| ai::put_records_choice(w, &c)).unwrap();
                    journal = Some(j);
                    id = Some(0.0);
                    ids = Some(Vec::new());
                }
                other => panic!("unknown step {other}"),
            }
            assert!(st["threw"].is_null(), "{what}: JS threw {}", st["threw"]);
            let after = snap(&api);
            let mut changed = serde_json::Map::new();
            let mut deleted = Vec::new();
            for (k, (i, s)) in &after {
                if before.get(k).map(|b| &b.1) != Some(s) {
                    changed.insert(k.to_string(), line_json(&api.line(*i).unwrap().unwrap(), *i > top));
                }
            }
            for (k, (i, _)) in &before {
                if !after.contains_key(k) {
                    deleted.push(*i);
                }
            }
            if st["changed"].is_object() {
                close(&J::Object(changed), &st["changed"], &format!("{what}: changed"));
                deleted.sort_by(|a, b| a.partial_cmp(b).unwrap());
                close(&json!(deleted), &st["deleted"], &format!("{what}: deleted"));
            } else {
                assert_eq!(changed.len() as u64, st["changed"].as_u64().unwrap(), "{what}: changed count");
                assert_eq!(deleted.len() as u64, st["deleted"].as_u64().unwrap(), "{what}: deleted count");
            }
            if let Some(j) = &journal {
                let wj = &st["journal"];
                close(&json!(j.created), &wj["created"], &format!("{what}: created"));
                let mut a: Vec<f64> = j.before.iter().map(|(i, _)| *i).collect();
                let mut b: Vec<f64> = wj["before"].as_array().unwrap().iter().map(f).collect();
                a.sort_by(|x, y| x.partial_cmp(y).unwrap());
                b.sort_by(|x, y| x.partial_cmp(y).unwrap());
                assert_eq!(a, b, "{what}: journal.before");
                close(&json!(id), &st["id"], &format!("{what}: id"));
                close(&json!(ids), &st["ids"], &format!("{what}: ids"));
            }
            if let Some(l) = left {
                close(&J::Array(l), &st["leftOut"], &format!("{what}: leftOut"));
            }
            read_all(&mut api, &st["read"], &what);
        }
        // edited and foreign-looking copies of the written file
        if let Some(text1) = sc["text1"].as_str() {
            for m in sc["mutations"].as_array().unwrap() {
                let what = format!("mutation {}", m["name"]);
                let mut api = open(edits(text1, &m["edits"]));
                read_all(&mut api, &m["read"], &what);
            }
        }
    }
}

#[test]
fn z_sign_and_units() {
    // a plate counter-clockwise seen from above has +1; the same plate turned over has -1
    let p = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0]];
    let q = [p[0], p[3], p[2], p[1]];
    assert_eq!(ai::z_sign(&p) * ai::z_sign(&q), -1.0);
}
