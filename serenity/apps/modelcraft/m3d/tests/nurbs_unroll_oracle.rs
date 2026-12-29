//! JS-oracle test for `cc_m3d::nurbs_unroll` (nurbs/unroll.js of the 0.17.0 tree, run under Node): `developability`, `unroll`
//! (cylinders, cones, a plane, doubly curved patches with and without `approx`, trims, curves and points carried over, hostile and
//! degenerate surfaces), `to_flat` / `from_flat`, `wrap_back` and `unroll_joined`. Expected values are Node output
//! (`data/nurbs_unroll_oracle.json`), made with
//!   JSAPP=<app folder of the 0.17.0 JS> node g_unroll.mjs > tests/data/nurbs_unroll_oracle.json
//! Long point lists are summarised as the JS side does (count, component sums, first and last three). Floats to 1e-9 (relative to
//! the value, at least 1).

mod nurbs_g3_util;

use cc_m3d::nurbs_json::curve_json;
use cc_m3d::nurbs_trim::{Fail, FailVar};
use cc_m3d::nurbs_unroll::*;
use nurbs_g3_util::*;
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/nurbs_unroll_oracle.json");

fn vars_json(f: &Fail) -> Value {
    let mut m = serde_json::Map::new();
    for (k, v) in &f.vars {
        m.insert(
            (*k).to_string(),
            match v {
                FailVar::Num(x) => json!(x),
                FailVar::Text(t) => json!(t),
            },
        );
    }
    Value::Object(m)
}
fn res<T>(r: Result<T, Fail>, f: impl FnOnce(T) -> Value) -> Value {
    match r {
        Ok(x) => json!({ "ok": f(x) }),
        Err(e) => json!({ "err": e.code, "vars": vars_json(&e) }),
    }
}
fn p2s(l: &[[f64; 2]]) -> Value {
    Value::Array(l.iter().map(|p| json!([p[0], p[1]])).collect())
}
/// The JS `sm`: count, component sums, first and last three.
fn sm(rows: &[Vec<f64>]) -> Value {
    let k = rows.first().map_or(0, |r| r.len());
    let mut sums = vec![0.0; k];
    for r in rows {
        for (i, x) in r.iter().enumerate() {
            sums[i] += x;
        }
    }
    let n = rows.len();
    json!({ "n": n, "sums": sums, "head": rows.iter().take(3).collect::<Vec<_>>(), "tail": rows[n.saturating_sub(3)..].iter().collect::<Vec<_>>() })
}
fn sm2(l: &[[f64; 2]]) -> Value {
    sm(&l.iter().map(|p| p.to_vec()).collect::<Vec<_>>())
}
fn sm3(l: &[[f64; 3]]) -> Value {
    sm(&l.iter().map(|p| p.to_vec()).collect::<Vec<_>>())
}
fn smr(l: &[[[f64; 2]; 2]]) -> Value {
    // a ruling is two points; the JS flattens it to four numbers but keeps the nesting in head and tail
    let k = if l.is_empty() { 0 } else { 4 };
    let mut sums = vec![0.0; k];
    for r in l {
        for (i, x) in [r[0][0], r[0][1], r[1][0], r[1][1]].iter().enumerate() {
            sums[i] += x;
        }
    }
    let n = l.len();
    let nest = |r: &[[f64; 2]; 2]| json!([[r[0][0], r[0][1]], [r[1][0], r[1][1]]]);
    json!({ "n": n, "sums": sums, "head": l.iter().take(3).map(nest).collect::<Vec<_>>(), "tail": l[n.saturating_sub(3)..].iter().map(nest).collect::<Vec<_>>() })
}

fn loops(v: &Value) -> Vec<[f64; 2]> {
    list(v).iter().map(|p| [num(&p[0]), num(&p[1])]).collect()
}
fn opts_of(o: &Value) -> UnrollOpts {
    let mut u = UnrollOpts::default();
    if let Some(x) = o["tol"].as_f64() {
        u.tol = x;
    }
    if let Some(x) = o["maxStretch"].as_f64() {
        u.max_stretch = x;
    }
    if let Some(x) = o["spacing"].as_f64() {
        u.spacing = x;
    }
    if let Some(x) = o["samples"].as_f64() {
        u.samples = x;
    }
    if let Some(x) = o["relaxPasses"].as_f64() {
        u.relax_passes = x;
    }
    u.approx = o["approx"].as_bool().unwrap_or(false);
    u.dir = o["dir"].as_str().and_then(|s| s.chars().next());
    u.curves = list(&o["curves"]).iter().map(curve).collect();
    u.points = list(&o["points"]).iter().map(p3).collect();
    u
}
fn trim_of(o: &Value) -> Option<UvTrim> {
    let t = o.get("trim")?;
    if t.is_null() {
        return None;
    }
    Some(UvTrim { outer: t.get("outer").map(loops), holes: list(&t["holes"]).iter().map(loops).collect() })
}
fn flat_of(u: &Unrolled) -> Value {
    let g = &u.map.grid;
    let a: Vec<f64> = if g.a.len() > 4 { vec![g.a[0], g.a[1], g.a[g.a.len() - 1]] } else { g.a.clone() };
    json!({
        "outline": sm2(&u.outline), "edge": sm2(&u.edge), "holes": u.holes.iter().map(|h| sm2(h)).collect::<Vec<_>>(), "rulings": smr(&u.rulings),
        "areaSurface": u.area_surface, "areaFlat": u.area_flat, "stretch": u.stretch, "stretchStrip": u.stretch_strip, "dir": u.dir.to_string(),
        "seam": u.seam, "approx": u.approx, "kMax": u.k_max, "width": u.width, "height": u.height,
        "curves": u.curves.iter().map(|c| json!({ "off": c.off_surface, "pts": sm2(&c.points) })).collect::<Vec<_>>(),
        "points": u.points.iter().map(|p| json!({ "flat": p.flat.map(|f| json!([f[0], f[1]])), "uv": [p.uv.0, p.uv.1], "d": p.d })).collect::<Vec<_>>(),
        "na": g.a.len(), "nb": g.b.len(), "box": u.map.bbox, "flat0": p2s(&u.map.flat[0]), "flatLast": p2s(&u.map.flat[u.map.flat.len() - 1]), "A": a,
    })
}

#[test]
fn developability_like_js() {
    let w = parse(ORACLE);
    let cases = list(&w["dev"]);
    assert!(cases.len() >= 14);
    for (n, c) in cases.iter().enumerate() {
        let d = developability(&surf(&c["s"]), c["n"].as_f64().unwrap_or(9.0));
        let got = json!({ "ok": { "kMax": d.k_max, "dir": d.dir.to_string(), "straightness": d.straightness, "straightU": d.straight_u, "straightV": d.straight_v } });
        same(&format!("dev {n}"), &got, &c["r"]);
    }
}

#[test]
fn unroll_like_js() {
    let w = parse(ORACLE);
    let cases = list(&w["unroll"]);
    assert!(cases.len() >= 20);
    for (n, c) in cases.iter().enumerate() {
        let o = opts_of(&c["opts"]);
        let got = res(unroll(&surf(&c["s"]), trim_of(&c["opts"]).as_ref(), &o), |u| flat_of(&u));
        same(&format!("unroll {n} ({})", c["k"]), &got, &c["r"]);
    }
}

#[test]
fn the_map_both_ways_like_js() {
    let w = parse(ORACLE);
    let cases = list(&w["maps"]);
    assert!(cases.len() >= 3);
    let uvd = |r: Option<UvD>| r.map_or(Value::Null, |x| json!({ "u": x.u, "v": x.v, "d": x.d }));
    for (n, c) in cases.iter().enumerate() {
        let u = unroll(&surf(&c["s"]), None, &opts_of(&c["opts"])).unwrap_or_else(|e| panic!("map {n}: {}", e.code));
        let l = &u.map;
        let uvs = list(&c["uvs"]);
        let fl: Vec<Option<[f64; 2]>> = uvs.iter().map(|p| to_flat(l, num(&p[0]), num(&p[1]))).collect();
        let got_fl = Value::Array(fl.iter().map(|p| p.map_or(Value::Null, |p| json!([p[0], p[1]]))).collect());
        same(&format!("toFlat {n}"), &got_fl, &c["fl"]);
        let back = Value::Array(fl.iter().map(|p| uvd(p.and_then(|p| from_flat(l, p, 1e-9)))).collect());
        same(&format!("back {n}"), &back, &c["back"]);
        let pts: Vec<[f64; 2]> = list(&c["pts"]).iter().map(|p| [num(&p[0]), num(&p[1])]).collect();
        same(&format!("from {n}"), &Value::Array(pts.iter().map(|p| uvd(from_flat(l, *p, 1e-9))).collect()), &c["from"]);
        same(&format!("fromSlack {n}"), &Value::Array(pts.iter().map(|p| uvd(from_flat(l, *p, 2.0))).collect()), &c["fromSlack"]);
    }
}

#[test]
fn wrap_back_like_js() {
    let w = parse(ORACLE);
    let cases = list(&w["wrap"]);
    assert!(cases.len() >= 5);
    for (n, c) in cases.iter().enumerate() {
        let o = opts_of(&c["opts"]);
        let curves: Vec<_> = list(&c["curves"]).iter().map(curve).collect();
        let got = res(wrap_back(&surf(&c["s"]), &curves, None, &o, c["opts"]["tol"].as_f64().unwrap_or(0.0)), |wr| {
            json!({
                "curves": wr.curves.iter().map(|k| json!({ "curve": curve_json(&k.curve), "deviation": k.deviation, "arc": k.arc })).collect::<Vec<_>>(),
                "points": wr.points.iter().map(|p| sm3(p)).collect::<Vec<_>>(), "deviation": wr.deviation,
            })
        });
        // the JS passes `at` as an array; the message takes its string form (numbers joined by commas)
        let mut want = c["r"].clone();
        if let Some(at) = want["vars"]["at"].as_array().cloned() {
            let text: Vec<String> = at.iter().map(|x| cc_m3d::js::num_str(num(x))).collect();
            want["vars"]["at"] = json!(text.join(","));
        }
        same(&format!("wrap {n} ({})", c["k"]), &got, &want);
    }
}

#[test]
fn unroll_joined_like_js() {
    let w = parse(ORACLE);
    let cases = list(&w["joined"]);
    assert!(cases.len() >= 7);
    for (n, c) in cases.iter().enumerate() {
        let items: Vec<_> = list(&c["list"]).iter().map(|s| (surf(s), None)).collect();
        let got = res(unroll_joined(&items, &UnrollOpts::default(), None), |j| {
            json!({
                "joins": j.joins.iter().map(|x| json!({ "a": x.a, "b": x.b, "edgeA": x.edge_a, "edgeB": x.edge_b, "length": x.length })).collect::<Vec<_>>(),
                "apart": j.apart.iter().map(|x| {
                    let mut m = serde_json::Map::new();
                    m.insert("a".into(), json!(x.a));
                    m.insert("b".into(), json!(x.b));
                    if let Some(e) = &x.edge_a { m.insert("edgeA".into(), json!(e)); }
                    if let Some(e) = &x.edge_b { m.insert("edgeB".into(), json!(e)); }
                    if let Some(e) = x.length_a { m.insert("lengthA".into(), json!(e)); }
                    if let Some(e) = x.length_b { m.insert("lengthB".into(), json!(e)); }
                    Value::Object(m)
                }).collect::<Vec<_>>(),
                "pieces": j.pieces.iter().map(|p| json!({ "outline": sm2(&p.outline), "edge": sm2(&p.edge), "rulings": smr(&p.rulings), "box": p.map.bbox, "flat0": p2s(&p.map.flat[0]) })).collect::<Vec<_>>(),
            })
        });
        same(&format!("joined {n} ({})", c["k"]), &got, &c["r"]);
    }
}
