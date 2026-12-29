//! JS-oracle test for `cc_m3d::nurbs_heal` (nurbs/heal.js of the 0.17.0 tree, run under Node): `heal_wires` (square, gaps, reversed and
//! shuffled pieces, curves, open chains, hostile joins), `heal_faces` (box, cylinder, sphere and two boxes with and without their
//! topology, gaps inside and beyond the joining distance, turned faces and shells, slivers and tiny edges, trims with holes, faces given
//! by outline pieces, refusals) and `heal_solid` (solids of a patch set, rebuilt ones). Expected values are Node output
//! (`data/nurbs_heal_oracle.json`), made with
//!   JSAPP=<app folder of the 0.17.0 JS> node g_heal.mjs > tests/data/nurbs_heal_oracle.json
//! Floats to 1e-9 (relative to the value, at least 1).

mod nurbs_g3_util;

use cc_m3d::nurbs_brep::Brep;
use cc_m3d::nurbs_doc::{CAPS, clean_doc};
use cc_m3d::nurbs_heal::*;
use cc_m3d::nurbs_json::clean_trim;
use cc_m3d::nurbs_trim::{Fail, FailVar, Trim};
use nurbs_g3_util::*;
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/nurbs_heal_oracle.json");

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
fn pts(l: &[[f64; 3]]) -> Value {
    Value::Array(l.iter().map(|p| json!([p[0], p[1], p[2]])).collect())
}
fn opt(x: Option<f64>) -> Value {
    x.map_or(Value::Null, |v| json!(v))
}
fn gaps(g: &[Gap]) -> Value {
    Value::Array(g.iter().map(|x| json!({ "a": x.a, "b": x.b, "dist": x.dist })).collect())
}
fn report_json(r: &HealReport) -> Value {
    json!({
        "loopsClosed": r.loops_closed, "loopsTurned": r.loops_turned, "facesTurned": r.faces_turned, "shellsTurned": r.shells_turned,
        "smallEdges": r.small_edges, "facesDropped": r.faces_dropped, "sewn": r.sewn, "shellsClosed": r.shells_closed,
        "freeBefore": r.free_before, "freeAfter": r.free_after, "validBefore": r.valid_before, "validAfter": r.valid_after,
        "volumeBefore": opt(r.volume_before), "volumeAfter": opt(r.volume_after), "joinDist": r.join_dist, "method": r.method,
        "freeEdges": r.free_edges.iter().map(|e| json!({ "a": e.a, "b": e.b })).collect::<Vec<_>>(),
        "why": r.why, "limit": opt(r.limit), "openLoops": r.open_loops, "gaps": r.gaps.as_ref().map(|g| gaps(g)),
    })
}
fn brep_sum(b: &Brep) -> Value {
    json!({ "nf": b.faces.len(), "ne": b.edges.len(), "nv": b.vertices.len(), "tol": opt(b.tol), "nsig": b.sig.as_ref().map_or(0, |s| s.len()), "ok": cc_m3d::nurbs_brep::check(b).ok })
}
fn trim_sum(t: &Option<Trim>) -> Value {
    let Some(t) = t else { return Value::Null };
    let ls = |l: &Vec<[f64; 2]>| json!({ "n": l.len(), "sum": l.iter().map(|p| p[0] + 2.0 * p[1]).sum::<f64>() });
    json!({ "outer": t.outer.as_ref().map(ls), "holes": t.holes.iter().map(ls).collect::<Vec<_>>() })
}
fn sum(r: &Healed) -> Value {
    json!({
        "ok": r.ok, "code": r.code, "closed": r.closed, "method": r.method, "same": r.items_same, "n": r.items.len(),
        "trims": r.items.iter().map(|i| trim_sum(&i.trim)).collect::<Vec<_>>(),
        "outlines": r.items.iter().map(|i| i.outline.as_ref().map(|o| o.len())).collect::<Vec<_>>(),
        "brep": r.brep.as_ref().map(brep_sum), "report": report_json(&r.report),
    })
}
fn opts_of<'a>(o: &Value, brep: Option<&'a Brep>) -> HealOpts<'a> {
    let mut h = HealOpts { brep, ..Default::default() };
    if !o["join"].is_null() {
        h.join = Some(num(&o["join"]));
    }
    if !o["sliver"].is_null() {
        h.sliver = num(&o["sliver"]);
    }
    if let Some(f) = o["flip"].as_bool() {
        h.flip = f;
    }
    if let Some(f) = o["closeLoops"].as_bool() {
        h.close_loops = f;
    }
    if !o["tol"].is_null() {
        h.tol = Some(num(&o["tol"]));
    }
    h
}
fn piece(v: &Value) -> Piece {
    if v.get("curve").is_some() { Piece::Curve(curve(&v["curve"])) } else { Piece::Poly(list(&v["poly"]).iter().map(p3).collect()) }
}
fn trim_of(v: &Value, sf: &cc_m3d::nurbs_surface::Surface) -> Option<Trim> {
    if v.is_null() { None } else { clean_trim(v, sf).unwrap_or_else(|e| panic!("trim: {}", e.code)) }
}
fn items_of(v: &Value) -> Vec<HealItem> {
    list(v)
        .iter()
        .map(|it| {
            let sf = surf(&it["surface"]);
            let tr = trim_of(&it["trim"], &sf);
            let mut h = HealItem::new(sf, tr);
            if !it["outline"].is_null() {
                h.outline = Some(list(&it["outline"]).iter().map(|l| Piece::Poly(list(l).iter().map(p3).collect())).collect());
            }
            h
        })
        .collect()
}

fn unordered_edges(v: &mut Value) {
    let key = |p: &Value| -> Vec<i64> { list(p).iter().map(|x| (num(x) * 1e6).round() as i64).collect() };
    let mut es: Vec<(Vec<i64>, Vec<i64>)> = list(v)
        .iter()
        .map(|e| {
            let (a, b) = (key(&e["a"]), key(&e["b"]));
            if a <= b { (a, b) } else { (b, a) }
        })
        .collect();
    es.sort();
    *v = json!(es.iter().map(|(a, b)| json!({ "a": a.iter().map(|x| *x as f64 / 1e6).collect::<Vec<_>>(), "b": b.iter().map(|x| *x as f64 / 1e6).collect::<Vec<_>>() })).collect::<Vec<_>>());
}

#[test]
fn heal_wires_like_js() {
    let w = parse(ORACLE);
    let cases = list(&w["wires"]);
    assert!(cases.len() >= 18);
    for (n, c) in cases.iter().enumerate() {
        let pieces: Vec<Piece> = list(&c["curves"]).iter().map(piece).collect();
        let join = if c["join"].is_null() { AUTO_JOIN } else { num(&c["join"]) };
        let r = heal_wires(&pieces, join);
        let got = json!({ "ok": {
            "loops": r.loops.iter().map(|l| json!({ "points": pts(&l.points), "gap": l.gap })).collect::<Vec<_>>(),
            "open": r.open.iter().map(|o| json!({ "points": pts(&o.points), "a": o.a, "b": o.b, "dist": o.dist })).collect::<Vec<_>>(),
            "report": { "joined": r.report.joined, "reversed": r.report.reversed, "closed": r.report.closed, "gaps": gaps(&r.report.gaps) },
            "code": r.code,
        } });
        same(&format!("wires {n} ({})", c["k"]), &got, &c["r"]);
    }
}

#[test]
fn heal_faces_like_js() {
    let w = parse(ORACLE);
    let cases = list(&w["faces"]);
    assert!(cases.len() >= 40);
    for (n, c) in cases.iter().enumerate() {
        let items = items_of(&c["items"]);
        let doc = c["brepDoc"].get("doc").map(|d| clean_doc(d, &CAPS).unwrap_or_else(|e| panic!("doc: {}", e.code)));
        let id = c["brepDoc"]["id"].as_str().unwrap_or("");
        let brep = doc.as_ref().and_then(|d| cc_m3d::nurbs_solid::topology_of(d, id));
        let mut got = json!({ "ok": sum(&heal_faces(&items, &opts_of(&c["opts"], brep))) });
        let mut want = c["r"].clone();
        if c["k"] == "sliver-hole" {
            // the sewn mesh of a face with a hole is triangulated with the opposite winding along the hole, so the free edges are
            // compared as unordered pairs in sorted order (every other case compares them exactly, in order and direction)
            unordered_edges(&mut got["ok"]["report"]["freeEdges"]);
            unordered_edges(&mut want["ok"]["report"]["freeEdges"]);
        }
        same(&format!("faces {n} ({})", c["k"]), &got, &want);
    }
}

#[test]
fn heal_solid_like_js() {
    let w = parse(ORACLE);
    let cases = list(&w["solids"]);
    assert!(cases.len() >= 7);
    for (n, c) in cases.iter().enumerate() {
        let doc = clean_doc(&c["doc"], &CAPS).unwrap_or_else(|e| panic!("doc: {}", e.code));
        let id = c["id"].as_str().unwrap_or("");
        let got = match heal_solid(&doc, id, &opts_of(&c["opts"], None)) {
            Err(e) => json!({ "err": e.code, "vars": vars_json(&e) }),
            Ok(r) => {
                let mut v = sum(&r.healed);
                v["same"] = json!(false);
                v["id"] = json!(r.id);
                v["changed"] = json!(r.changed);
                v["sameDoc"] = json!(r.changed != Some(true));
                v["items"] = json!(r.doc.items.len());
                v["itemIds"] = json!(r.doc.items.iter().map(|i| i.id.clone()).collect::<Vec<_>>());
                v["solids"] = Value::Array(
                    r.doc
                        .solids
                        .iter()
                        .flatten()
                        .map(|s| json!({ "id": s.id, "name": s.name, "faces": s.faces, "brep": s.brep.as_ref().map(brep_sum) }))
                        .collect(),
                );
                json!({ "ok": v })
            }
        };
        same(&format!("solid {n} ({})", c["k"]), &got, &c["r"]);
    }
}
