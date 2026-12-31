//! mesh-solid.js (0.17.0) against the JS: `node tests/oracle_js/mesh_solid.mjs <partcraft-0.17.0>/app > tests/data/mesh_solid_oracle.json`.
//! meshFacts on soups and welded meshes, the feature reading on hand-built triangle soups and patch lists (boxes turned about two axes with
//! and without noise, holes, bosses, rounds, bars and every refusal), planeRef and faceText.

mod p1common;

use cc_part::jv;
use cc_part::mesh_solid::{Base, FitFace, Patch, PatchKind, default_num, face_text, mesh_facts, plane_ref, read_features};
use p1common::{report, same};
use serde_json::{Value, json};

const DATA: &str = include_str!("data/mesh_solid_oracle.json");

fn f(v: &Value) -> f64 {
    match v {
        Value::String(t) if t == "NaN" => f64::NAN,
        Value::String(t) if t == "Inf" => f64::INFINITY,
        Value::String(t) if t == "-Inf" => f64::NEG_INFINITY,
        o => o.as_f64().unwrap_or(f64::NAN),
    }
}
fn v3(v: &Value) -> [f64; 3] {
    let a = jv::arr(Some(v));
    [f(&a[0]), f(&a[1]), f(&a[2])]
}
fn nums(a: &[f64]) -> Value {
    jv::nums(a)
}
fn patch(p: &Value) -> Patch {
    let m = &p["model"];
    let kind = match p["kind"].as_str().unwrap_or("") {
        "plane" => PatchKind::Plane { n: v3(&m["n"]), o: v3(&m["o"]) },
        "cylinder" => PatchKind::Cylinder {
            a: v3(&m["a"]),
            c: v3(&m["c"]),
            z0: f(&m["z0"]),
            z1: f(&m["z1"]),
            r: f(&m["r"]),
            span_deg: f(&m["spanDeg"]),
        },
        "sphere" => PatchKind::Sphere { r: f(&m["r"]) },
        _ => PatchKind::Other,
    };
    Patch { kind, area: f(&p["area"]) }
}
fn facts_json(r: Result<cc_part::mesh_solid::Facts, &'static str>) -> Value {
    match r {
        Err(_) => json!({"threw": "TypeError"}),
        Ok(x) => json!({
            "P": x.p.iter().map(|p| nums(p)).collect::<Vec<_>>(),
            "tris": x.tris.iter().map(|t| json!({"v": t.v, "n": nums(&t.n), "area": jv::num(t.area), "c": nums(&t.c)})).collect::<Vec<_>>(),
            "volume": jv::num(x.volume), "closed": x.closed, "size": jv::num(x.size), "lo": nums(&x.lo), "hi": nums(&x.hi)
        }),
    }
}

#[test]
fn mesh_solid_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let mut bad = Vec::new();
    for c in jv::arr(root.get("facts")) {
        let pos: Vec<f64> = jv::arr(c.get("positions")).iter().map(f).collect();
        let ix: Vec<u32> = jv::arr(c.get("indices")).iter().map(|v| v.as_u64().and_then(|x| u32::try_from(x).ok()).unwrap_or(0)).collect();
        same(&c["out"], &facts_json(mesh_facts(&pos, &ix)), &format!("facts {}", c["name"]), &mut bad);
    }
    let (mut read, mut refused) = (0, 0);
    for c in jv::arr(root.get("cases")) {
        let pos: Vec<f64> = jv::arr(c.get("positions")).iter().map(f).collect();
        let ix: Vec<u32> = jv::arr(c.get("indices")).iter().map(|v| v.as_u64().and_then(|x| u32::try_from(x).ok()).unwrap_or(0)).collect();
        let patches: Vec<Patch> = jv::arr(c.get("patches")).iter().map(patch).collect();
        let facts = mesh_facts(&pos, &ix).expect("facts");
        let got = match read_features(&facts, &patches, f(&c["tol"])) {
            Err(e) => {
                refused += 1;
                json!({"why": e.why, "err": null})
            }
            Ok(r) => {
                read += 1;
                let base = match &r.base {
                    Base::Box { lo, hi } => json!({"type": "box", "lo": nums(lo), "hi": nums(hi)}),
                    Base::Cylinder { k, c, r, lo, hi } => {
                        json!({"type": "cylinder", "k": k, "c": nums(c), "r": jv::num(*r), "lo": jv::num(*lo), "hi": jv::num(*hi)})
                    }
                };
                let bosses: Vec<Value> = r.bosses.iter().map(|b| json!({"k": b.k, "s": b.s, "c": nums(&b.c), "r": jv::num(b.r), "from": jv::num(b.from), "height": jv::num(b.height)})).collect();
                let holes: Vec<Value> = r.holes.iter().map(|h| json!({"k": h.k, "s": h.s, "c": nums(&h.c), "r": jv::num(h.r), "from": jv::num(h.from), "depth": jv::num(h.depth), "through": h.through})).collect();
                let rounds: Vec<Value> = r.rounds.iter().map(|x| json!({"k": x.k, "sides": x.sides.iter().map(|(i, s)| json!({"i": i, "s": s})).collect::<Vec<_>>(), "r": jv::num(x.r), "area": jv::num(x.area)})).collect();
                json!({"ok": {"B": r.b.iter().map(|v| nums(v)).collect::<Vec<_>>(), "base": base, "bosses": bosses, "holes": holes, "rounds": rounds}})
            }
        };
        let want = if c["out"].get("ok").is_some() { c["out"].clone() } else { json!({"why": c["out"]["why"], "err": null}) };
        same(&want, &got, &format!("read {}", c["name"]), &mut bad);
    }
    assert!(read >= 25 && refused >= 15, "{read} read, {refused} refused");
    for c in jv::arr(root.get("refs")) {
        same(&c["r"], &plane_ref(v3(&c["n"]), v3(&c["p"])), &format!("planeRef {} {}", c["n"], c["p"]), &mut bad);
    }
    let t = |k: &str, v: &[(&str, String)]| {
        let body: Vec<String> = v
            .iter()
            .map(|(a, b)| format!("{}:{}", serde_json::to_string(a).unwrap_or_default(), serde_json::to_string(b).unwrap_or_default()))
            .collect();
        format!("{k}|{{{}}}", body.join(","))
    };
    for c in jv::arr(root.get("texts")) {
        let list: Vec<FitFace> = jv::arr(c["fit"].get("list"))
            .iter()
            .map(|x| FitFace {
                name: x["name"].as_str().unwrap_or("").into(),
                kind: x["kind"].as_str().unwrap_or("").into(),
                radius: if x["radius"].is_null() { None } else { Some(f(&x["radius"])) },
                max: f(&x["max"]),
            })
            .collect();
        let got = face_text(&list, &t, &default_num);
        same(&c["out"], &json!(got), "faceText", &mut bad);
    }
    report("mesh_solid", &bad);
}
