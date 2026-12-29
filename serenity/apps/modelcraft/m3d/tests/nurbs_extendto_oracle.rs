//! JS-oracle test for `cc_m3d::nurbs_extendto` (nurbs/extendto.js of the 0.17.0 tree, run under Node): `lengthen`, `shorten`, `up_to` and
//! `strip_up_to` on a flat patch, a bicubic bump and trimmed patches, all four edges, to a plane, a wall, a tilted face, a body of two
//! faces, a trimmed face and two curves, with the refusals (bad length, bad edge, no target, a hole in the way, a target too narrow,
//! no hit, used up). 57 cases. Expected values are the Node output (`data/nurbs_extendto_oracle.json`), made with
//!   JSAPP=<app folder of the 0.17.0 JS> node g_extendto.mjs > tests/data/nurbs_extendto_oracle.json
//! A result is compared by its surface's digest (degrees, counts, sums of control points and knots, domain, corners and middle point),
//! its trim and its report, numbers to 1e-9 (relative to the value, at least 1); the error code exactly.

mod nurbs_g3_util;

use cc_m3d::nurbs_extendto as ex;
use cc_m3d::nurbs_surface as s;
use cc_m3d::nurbs_trim::Trim;
use nurbs_g3_util::*;
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/nurbs_extendto_oracle.json");

fn lp(v: &Value) -> Vec<[f64; 2]> {
    list(v).iter().map(|p| [num(&p[0]), num(&p[1])]).collect()
}
fn trim_of(v: &Value) -> Option<Trim> {
    if v.is_null() {
        return None;
    }
    Some(Trim { outer: if v["outer"].is_null() { None } else { Some(lp(&v["outer"])) }, holes: list(&v["holes"]).iter().map(lp).collect() })
}
fn trim_json(t: &Option<Trim>) -> Value {
    match t {
        None => Value::Null,
        Some(t) => json!({ "outer": t.outer, "holes": t.holes }),
    }
}
fn sum3(rows: &[Vec<[f64; 3]>]) -> f64 {
    rows.iter().flatten().flatten().sum()
}
fn digest(sf: &s::Surface) -> Value {
    let du = s::domain_u(sf);
    let dv = s::domain_v(sf);
    json!({
        "degU": sf.deg_u, "degV": sf.deg_v, "nu": sf.cvs.len(), "nv": sf.cvs[0].len(), "w": sf.w.is_some(),
        "s": sum3(&sf.cvs), "ku": sf.knots_u.iter().sum::<f64>(), "kv": sf.knots_v.iter().sum::<f64>(),
        "dom": [[du.0, du.1], [dv.0, dv.1]],
        "corners": [s::point(sf, du.0, dv.0), s::point(sf, du.1, dv.1)],
        "mid": s::point(sf, (du.0 + du.1) / 2.0, (dv.0 + dv.1) / 2.0),
    })
}
fn report(r: &ex::Report) -> Value {
    let mut m = serde_json::Map::new();
    if let Some(x) = r.exact {
        m.insert("exact".into(), json!(x));
    }
    if let Some(x) = r.kind {
        m.insert("kind".into(), json!(x));
    }
    for (k, v) in [("length", r.length), ("joint", r.joint), ("taken", r.taken), ("moved", r.moved), ("deviation", r.deviation)] {
        if let Some(v) = v {
            m.insert(k.into(), json!(v));
        }
    }
    if let Some(x) = r.trim_edge {
        m.insert("trimEdge".into(), json!(x));
    }
    if let Some(g) = r.gap {
        m.insert("gap".into(), json!(g));
    }
    if let Some((g, a, c)) = r.meets {
        m.insert("meets".into(), json!({ "gap": g, "angle": a, "cls": c }));
    }
    Value::Object(m)
}
fn target_of(v: &Value) -> ex::Target {
    let mut t = ex::Target::default();
    if !v["surfaces"].is_null() {
        t.surfaces =
            Some(list(&v["surfaces"]).iter().map(|f| ex::Face { surface: surf(&f["surface"]), trim: trim_of(&f["trim"]) }).collect());
    }
    if !v["plane"].is_null() {
        t.plane = Some((p3(&v["plane"]["o"]), p3(&v["plane"]["n"])));
    }
    if !v["curve"].is_null() {
        t.curve = Some(curve(&v["curve"]));
    }
    t
}

#[test]
fn extendto_matches_js() {
    let want = parse(ORACLE);
    let mut n = 0;
    for c in list(&want["cases"]) {
        let name = c["name"].as_str().unwrap_or("?");
        let sf = surf(&c["surf"]);
        let trim = trim_of(&c["trim"]);
        let edge = c["edge"].as_str().unwrap_or("");
        let res = match c["op"].as_str().unwrap_or("") {
            "lengthen" => ex::lengthen(&sf, &trim, edge, num(&c["a"])),
            "shorten" => ex::shorten(&sf, &trim, edge, num(&c["a"])),
            "upTo" => ex::up_to(&sf, &trim, edge, &target_of(&c["a"]), c["b"]["tol"].as_f64().unwrap_or(0.01)),
            _ => ex::strip_up_to(
                &sf,
                edge,
                &target_of(&c["a"]),
                c["b"]["angle"].as_f64().unwrap_or(0.0),
                c["b"]["tol"].as_f64().unwrap_or(0.01),
            ),
        };
        let r = &c["r"];
        match res {
            Err(e) => assert_eq!(r["err"].as_str(), Some(e.code), "{name}: error"),
            Ok(o) => {
                assert!(r["err"].is_null(), "{name}: JS failed with {}", r["err"]);
                same(&format!("{name}: surface"), &digest(&o.surface), &r["surface"]);
                same(&format!("{name}: trim"), &trim_json(&o.trim), &r["trim"]);
                same(&format!("{name}: report"), &report(&o.report), &r["report"]);
            }
        }
        n += 1;
    }
    assert_eq!(n, list(&want["cases"]).len());
}
