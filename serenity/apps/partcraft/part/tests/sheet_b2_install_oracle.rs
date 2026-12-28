//! The Node oracle for the sheet-mesh.js installers of FP19 slice b2 (the 0.16/0.17 sheet features): every part of
//! `tests/fixtures/sheet_b2_parts.json` (built in JS, see `tests/asm_sheet_b2_parts.mjs`) is rebuilt here with
//! `kernel::regenerate` and in Node with the app's kernel.js on manifold-3d 3.5.4, and the FNV-1a 64 hashes of `{ results (without lineage lost), sheetmetal, stats
//! (rounded), faces: sorted [name|type] }` are compared: `tests/asm_sheet_b2_install_oracle.mjs` prints them.
//! The rebuild is the one-at-a-time tool path JS also has (`batch: false`), because the batched path only reorders
//! the triangles of a multi-tool feature; the hash leaves out what the solid libraries decide differently for a
//! mitred union (vertex and triangle order, the unnamed mitre face's triangles landing on the arc surfaces in
//! different pieces, the last bit of the volume, the order of the faces, a one-segment edge sliver): volume, area,
//! tris, bodies, bbox and face count are rounded/order-free, and the face names and types are a sorted set.

use cc_part::kernel;
use cc_part::{js, jv, part};
use serde_json::Value;
use std::collections::HashMap;

fn fnv(s: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.as_bytes() {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x100_0000_01b3);
    }
    format!("{h:016x}")
}

fn map_of(items: Vec<(String, Value)>) -> Value {
    let mut m = serde_json::Map::new();
    for (k, v) in items {
        m.insert(k, v);
    }
    Value::Object(m)
}

fn rebuilt_hash(part: &Value, loose: bool, geom: bool) -> String {
    let r = kernel::regenerate(part, None);
    let mut results = Vec::new();
    for (k, v) in r.results.iter() {
        let mut v = v.clone();
        if let Some(m) = v.as_object_mut() {
            m.shift_remove("lost");
        }
        results.push((k.to_string(), v));
    }
    let mut fl: Vec<String> =
        jv::arr(r.faces.as_ref()).iter().map(|f| format!("{}|{}", js::str_of(f.get("name")), js::str_of(f.get("type")))).collect();
    fl.sort_by(|a, b| js::cmp16(a, b));
    if loose {
        fl.dedup();
    }
    if geom {
        fl.clear();
    }
    let faces = Value::Array(fl.into_iter().map(Value::String).collect());
    let r6 = |x: f64| jv::num(js::fixed_num(x, 6));
    let stats = match &r.stats {
        Some(s) => {
            let bb = s.get("bbox").cloned().unwrap_or(Value::Null);
            let axis = |a: Option<&Value>| Value::Array(jv::arr(a).iter().map(|x| r6(jv::as_num(Some(x)).unwrap_or(f64::NAN))).collect());
            // a `loose` case unions two sweeps whose triangulation the two solid libraries cut differently (same volume,
            // area, bbox and face names): its hash leaves the triangle count and the face-piece count out
            if geom {
                // a bend or jog: the one-hair stubs that join the bent strip to the sheet are slivers the two solid
                // libraries resolve differently, so the volume (1 digit), bodies and bbox (3 digits) are compared
                let g4 = |x: f64| jv::num(js::fixed_num(x, 3));
                let axis =
                    |a: Option<&Value>| Value::Array(jv::arr(a).iter().map(|x| g4(jv::as_num(Some(x)).unwrap_or(f64::NAN))).collect());
                let bb = s.get("bbox").cloned().unwrap_or(Value::Null);
                return {
                    let o = jv::obj(vec![
                        ("results", map_of(results)),
                        ("sheetmetal", map_of(r.sheetmetal.items())),
                        (
                            "stats",
                            jv::obj(vec![
                                ("volume", jv::num(js::fixed_num(jv::n(s, "volume"), 1))),
                                ("bodies", s.get("bodies").cloned().unwrap_or(Value::Null)),
                                ("bbox", jv::obj(vec![("min", axis(bb.get("min"))), ("max", axis(bb.get("max")))])),
                            ]),
                        ),
                        ("faces", Value::Array(Vec::new())),
                    ]);
                    fnv(&jv::stringify(&o))
                };
            }
            let mut pairs = vec![("volume", r6(jv::n(s, "volume"))), ("area", r6(jv::n(s, "area")))];
            if !loose {
                pairs.push(("tris", s.get("tris").cloned().unwrap_or(Value::Null)));
            }
            pairs.push(("bodies", s.get("bodies").cloned().unwrap_or(Value::Null)));
            pairs.push(("bbox", jv::obj(vec![("min", axis(bb.get("min"))), ("max", axis(bb.get("max")))])));
            if !loose {
                pairs.push(("faces", s.get("faces").cloned().unwrap_or(Value::Null)));
            }
            jv::obj(pairs)
        }
        None => Value::Null,
    };
    let o = jv::obj(vec![("results", map_of(results)), ("sheetmetal", map_of(r.sheetmetal.items())), ("stats", stats), ("faces", faces)]);
    fnv(&jv::stringify(&o))
}

const HASHES: &str = include_str!("data/sheet_b2_install_hashes.json");

/// The name prefixes of the cases whose installer is ported: the others of the fixture wait for theirs.
const BUILT: [&str; 9] = ["gusset", "loft", "rip", "bend", "jog", "corner", "form_", "form2", "roll"];

#[test]
fn sheet_b2_installers_match_the_js_under_node() {
    let raw = std::fs::read_to_string(format!("{}/tests/fixtures/sheet_b2_parts.json", env!("CARGO_MANIFEST_DIR"))).expect("fixture");
    let fixture: Value = serde_json::from_str(&raw).expect("fixture json");
    let want: Value = serde_json::from_str(HASHES).expect("hashes json");
    let mut bad = Vec::new();
    let mut seen = 0usize;
    for c in jv::arr(fixture.get("cases")) {
        let name = jv::s(c, "name");
        if !BUILT.iter().any(|p| name.starts_with(p)) {
            continue;
        }
        let p = c.get("part").cloned().unwrap_or(Value::Null);
        let geom = c.get("loose").and_then(Value::as_str) == Some("geom");
        let got = rebuilt_hash(&p, jv::truthy(c.get("loose")), geom);
        match want.get(name).and_then(Value::as_str) {
            Some(w) if w == got => seen += 1,
            Some(w) => bad.push(format!("{name}: {got} != {w}\n{}", summary(&p))),
            None => bad.push(format!("{name}: no expected hash ({got})")),
        }
    }
    assert!(bad.is_empty(), "{} matched; mismatches:\n{}", seen, bad.join("\n"));
    assert!(seen >= 1);
}

/// What a rebuild says (for a mismatch): each feature's status and message, and the stats.
fn summary(part: &Value) -> String {
    let r = kernel::regenerate(part, None);
    let res: Vec<String> = r.results.iter().map(|(k, v)| format!("{k}: {} {}", jv::s(v, "status"), jv::s(v, "message"))).collect();
    let names: Vec<String> = jv::arr(r.faces.as_ref())
        .iter()
        .map(|f| {
            format!("{}|{}|{}", js::str_of(f.get("name")), js::str_of(f.get("type")), jv::stringify(f.get("area").unwrap_or(&Value::Null)))
        })
        .collect();
    let sm = jv::stringify(&map_of(r.sheetmetal.items()));
    format!(
        "  {}\n  stats {}\n  faces {}\n  sheetmetal {}",
        res.join(" | "),
        jv::stringify(r.stats.as_ref().unwrap_or(&Value::Null)),
        names.join(" "),
        sm
    )
}
