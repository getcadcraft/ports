//! JS-oracle test for `cc_m3d::nurbs_filletsheet` (nurbs/filletsheet.js of the 0.17.0 tree, run under Node): `fillet_between` on a floor
//! and a wall (both sides, flips, picks, every trim mode, a tolerance, a slanted wall either way), on a floor or wall split in two (carry
//! on and off, one surface, joined by a loose tolerance), a crease that stops the march, trimmed faces, a bicubic bump, and the refusals
//! (radius, same face, nothing to roll between), plus `ball_sides`. Expected values are the Node output
//! (`data/nurbs_filletsheet_oracle.json`):
//!   JSAPP=<app folder of the 0.17.0 JS> node g_filletsheet.mjs > tests/data/nurbs_filletsheet_oracle.json
//! Numbers agree to 1e-9 (the strips by a digest: degrees, counts, sums of control points and knots, domain, corners and middle point);
//! error codes and their variables exactly.

mod nurbs_g3_util;

use cc_m3d::nurbs_filletsheet as fs;
use cc_m3d::nurbs_sheet::SheetItem;
use cc_m3d::nurbs_surface as s;
use cc_m3d::nurbs_trim::{FailVar, Trim};
use nurbs_g3_util::*;
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/nurbs_filletsheet_oracle.json");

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
fn digest(sf: &s::Surface) -> Value {
    let du = s::domain_u(sf);
    let dv = s::domain_v(sf);
    let sum: f64 = sf.cvs.iter().flatten().flatten().sum();
    json!({
        "degU": sf.deg_u, "degV": sf.deg_v, "nu": sf.cvs.len(), "nv": sf.cvs[0].len(), "w": sf.w.is_some(),
        "s": sum, "ku": sf.knots_u.iter().sum::<f64>(), "kv": sf.knots_v.iter().sum::<f64>(),
        "dom": [[du.0, du.1], [dv.0, dv.1]],
        "corners": [s::point(sf, du.0, dv.0), s::point(sf, du.1, dv.1)],
        "mid": s::point(sf, (du.0 + du.1) / 2.0, (dv.0 + dv.1) / 2.0),
    })
}
fn items_of(v: &Value) -> Vec<SheetItem> {
    list(v)
        .iter()
        .map(|i| SheetItem::new(surf(&i["surface"]), trim_of(&i["trim"]), i["name"].as_str().unwrap_or(""), i["id"].as_str().unwrap_or("")))
        .collect()
}
fn pick(v: &Value) -> Option<[f64; 2]> {
    if v.is_null() { None } else { Some([num(&v[0]), num(&v[1])]) }
}
fn stop_json(q: &fs::Stop) -> Value {
    let mut m = serde_json::Map::new();
    m.insert("why".into(), json!(q.why));
    if let Some(x) = &q.name {
        m.insert("name".into(), json!(x));
    }
    if let Some(x) = &q.other {
        m.insert("other".into(), json!(x));
    }
    if let Some(x) = q.angle {
        m.insert("angle".into(), json!(x));
    }
    if let Some(x) = q.radius {
        m.insert("radius".into(), json!(x));
    }
    Value::Object(m)
}
fn report_json(r: &fs::Report) -> Value {
    json!({
        "radius": r.radius, "sideA": r.side_a, "sideB": r.side_b, "strips": r.strips, "pairs": r.pairs, "length": r.length, "closed": r.closed,
        "facesA": r.faces_a, "facesB": r.faces_b, "gapA": r.gap_a, "gapB": r.gap_b, "angle": r.angle, "radiusError": r.radius_error,
        "dev": r.dev, "tol": r.tol, "one": r.one, "stops": r.stops.iter().map(stop_json).collect::<Vec<_>>(),
        "notes": r.notes.iter().map(|n| json!({ "note": n.note, "name": n.name })).collect::<Vec<_>>(),
    })
}

#[test]
fn fillet_between_matches_js() {
    let want = parse(ORACLE);
    let mut n = 0;
    for c in list(&want["cases"]) {
        let name = c["name"].as_str().unwrap_or("?");
        let items = items_of(&c["items"]);
        let o = &c["opts"];
        let loose = |_: usize, _: usize| Some(0.5);
        let opts = fs::Opts {
            radius: o["radius"].as_f64().unwrap_or(if o.get("radius").is_some() { f64::NAN } else { 5.0 }),
            pick_a: pick(&o["pickA"]),
            pick_b: pick(&o["pickB"]),
            flip_a: o["flipA"].as_bool().unwrap_or(false),
            flip_b: o["flipB"].as_bool().unwrap_or(false),
            carry: o["carry"].as_bool().unwrap_or(true),
            trim: o["trim"].as_str().unwrap_or("both"),
            one: o["one"].as_bool().unwrap_or(false),
            tol: o["tol"].as_f64().unwrap_or(0.01),
            join_tol: if name == "jointol" { Some(&loose) } else { None },
        };
        let got = fs::fillet_between(&items, c["ia"].as_u64().unwrap_or(0) as usize, c["ib"].as_u64().unwrap_or(0) as usize, &opts);
        let r = &c["r"];
        match got {
            Err(e) => {
                let mut vars = serde_json::Map::new();
                for (k, v) in &e.vars {
                    vars.insert(
                        (*k).to_string(),
                        match v {
                            FailVar::Num(x) => json!(x),
                            FailVar::Text(t) => json!(t),
                        },
                    );
                }
                let j = json!({ "err": e.code, "vars": if vars.is_empty() { Value::Null } else { Value::Object(vars) } });
                same(
                    name,
                    &j,
                    &json!({ "err": r["err"], "vars": if r["vars"].as_object().is_some_and(|m| m.is_empty()) { Value::Null } else { r["vars"].clone() } }),
                );
            }
            Ok(x) => {
                assert!(r["err"].is_null(), "{name}: JS refused with {}", r["err"]);
                let j = json!({
                    "strips": x.strips.iter().map(digest).collect::<Vec<_>>(),
                    "cuts": x.cuts.iter().map(|(i, t)| json!({ "index": i, "trim": trim_json(t) })).collect::<Vec<_>>(),
                    "drop": x.drop,
                    "report": report_json(&x.report),
                });
                same(name, &j, &json!({ "strips": r["strips"], "cuts": r["cuts"], "drop": r["drop"], "report": r["report"] }));
            }
        }
        n += 1;
    }
    assert_eq!(n, list(&want["cases"]).len());
}

#[test]
fn ball_sides_match_js() {
    let want = parse(ORACLE);
    for c in list(&want["sides"]) {
        let name = c["name"].as_str().unwrap_or("?");
        let (a, b) = (&c["a"], &c["b"]);
        let ia = SheetItem::new(surf(&a["surface"]), None, "a", "a");
        let ib = SheetItem::new(surf(&b["surface"]), None, "b", "b");
        let o = &c["o"];
        let got = fs::ball_sides(
            &ia,
            &ib,
            &fs::SideOpts {
                pick_a: pick(&o["pickA"]),
                pick_b: pick(&o["pickB"]),
                flip_a: o["flipA"].as_bool().unwrap_or(false),
                flip_b: o["flipB"].as_bool().unwrap_or(false),
                size: o["size"].as_f64().unwrap_or(0.0),
            },
        );
        let j = json!({
            "sigA": got.sig_a, "sigB": got.sig_b, "P3A": got.p3a, "P3B": got.p3b,
            "arrows": got.arrows.iter().map(|x| json!({ "from": x.from, "dir": x.dir, "length": x.length })).collect::<Vec<_>>(),
        });
        same(name, &j, &c["g"]);
    }
}
