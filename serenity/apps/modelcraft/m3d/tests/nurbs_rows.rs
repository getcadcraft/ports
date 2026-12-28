//! JS-oracle test for the patch-set commands of nurbs/solid.js (`box`, `addFaces`, `addSolid`, `exactWhy`, `topologyOf`,
//! `measure`, `measureAny`, `deriveTopology`) and nurbs/tools.js (`railNeighbour`, `extendTarget`, `closingSet`, `onSurfaceCurve`,
//! `edgeCurves`, `addNew`, `replaced`) in `cc_m3d::{nurbs_solid, nurbs_tools}`. Expected values are Node output
//! (`data/nurbs_rows_oracle.json`) made with
//!   node oracle_rows.mjs > tests/data/nurbs_rows_oracle.json
//! which imports the 0.17.0 `app/nurbs/*.js` (tools.js with an `export { ... }` line added for its inner functions).
//! Floats to 1e-9.

mod nurbs_g3_util;

use cc_m3d::nurbs_curve::{self as cv, Curve};
use cc_m3d::nurbs_doc::{self as dc, Doc, Geom, new_doc};
use cc_m3d::nurbs_json::trim_json;
use cc_m3d::nurbs_solid as sol;
use cc_m3d::nurbs_tools as tl;
use cc_m3d::nurbs_trim::{Fail, Trim};
use nurbs_g3_util::*;
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/nurbs_rows_oracle.json");

fn nurbs_of(v: &Value) -> cc_m3d::nurbs_surface::Surface {
    surf(v)
}
fn planar(q: &Value) -> cc_m3d::nurbs_surface::Surface {
    let a = list(q);
    cc_m3d::nurbs_construct::planar_patch(p3(&a[0]), p3(&a[1]), p3(&a[2]), p3(&a[3]))
}
fn sum_s(s: &cc_m3d::nurbs_surface::Surface) -> f64 {
    s.cvs.iter().flatten().flat_map(|p| p.iter()).sum()
}
fn doc_out(d: &Doc) -> Value {
    let items: Vec<Value> = d
        .items
        .iter()
        .map(|it| match &it.geom {
            Geom::Surface(s) => json!({ "id": it.id, "name": it.name, "kind": "surface", "sum": sum_s(s), "deg": [s.deg_u, s.deg_v],
                "color": it.color, "layer": it.layer, "aka": if it.aka.is_empty() { Value::Null } else { json!(it.aka) },
                "trim": it.trim.as_ref().map(trim_json).unwrap_or(Value::Null), "on": Value::Null }),
            Geom::Curve(c) => {
                json!({ "id": it.id, "name": it.name, "kind": "curve", "sum": c.cvs.iter().flatten().sum::<f64>(), "deg": c.deg,
                "color": it.color, "layer": it.layer, "aka": Value::Null, "trim": Value::Null, "on": Value::Null })
            }
        })
        .collect();
    let solids: Vec<Value> =
        sol::solids(d).iter().map(|b| json!({ "id": b.id, "name": b.name, "faces": b.faces, "brep": b.brep.is_some() })).collect();
    json!({ "items": items, "solids": solids })
}
/// The JS doc dump, brought to what the Rust dump can show: no `on` and no `shells`, and `brep` only as present or not.
fn want_doc(v: &Value) -> Value {
    let mut o = v.clone();
    if let Some(a) = o["items"].as_array_mut() {
        for i in a {
            i["on"] = Value::Null;
        }
    }
    if let Some(a) = o["solids"].as_array_mut() {
        for b in a {
            b["brep"] = json!(!b["brep"].is_null());
        }
    }
    json!({ "items": o["items"], "solids": o["solids"] })
}
fn report_json(r: &sol::AddSolidReport, exact: Option<bool>) -> Value {
    let s = &r.sew;
    let mut o = json!({ "joined": s.joined, "closed": s.closed, "openEdges": s.open_edges, "nonManifold": s.non_manifold, "orientable": s.orientable,
        "maxGap": s.max_gap, "volume": s.volume, "area": s.area, "triangles": s.triangles, "tol": s.tol });
    if let Some(t) = &r.topology {
        o["topology"] = json!({ "ok": t.ok, "why": t.why });
        for (k, v) in [("edges", t.edges), ("exact", t.exact), ("fitted", t.fitted)] {
            if let Some(v) = v {
                o["topology"][k] = json!(v);
            }
        }
    }
    if let Some(e) = exact {
        o["exact"] = json!(e);
    }
    o
}
fn err_of(r: Result<Value, Fail>) -> Value {
    match r {
        Ok(v) => json!({ "ok": v }),
        Err(e) => json!({ "err": e.code }),
    }
}
fn want_err(v: &Value) -> Value {
    if v.get("err").is_some() { json!({ "err": v["err"] }) } else { v.clone() }
}
fn measure_json(m: Option<(f64, f64, [f64; 3], Vec<f64>)>) -> Value {
    match m {
        Some((v, a, c, f)) => json!({ "volume": v, "area": a, "centroid": c, "faceArea": f }),
        None => Value::Null,
    }
}
fn trim_of(outer: &[[f64; 2]]) -> Trim {
    Trim { outer: Some(outer.to_vec()), holes: Vec::new() }
}
fn pt2(v: &Value) -> Vec<[f64; 2]> {
    list(v).iter().map(|p| [num(&p[0]), num(&p[1])]).collect()
}

#[test]
fn solids_like_the_js() {
    let o = parse(ORACLE);
    let d0 = new_doc();
    // box
    let (b1, id1, r1, e1) = sol::box_(&d0, [1.0, 2.0, 3.0], [10.0, 20.0, 30.0], "Block").expect("box");
    let (b2, id2, r2, e2) = sol::box_(&b1, [-5.0, 0.0, 0.0], [4.0, 4.0, 4.0], "").expect("box 2");
    same(
        "box r1",
        &json!({ "doc": doc_out(&b1), "id": id1, "report": report_json(&r1, Some(e1)) }),
        &json!({ "doc": want_doc(&o["box"]["r1"]["doc"]), "id": o["box"]["r1"]["id"], "report": o["box"]["r1"]["report"] }),
    );
    same(
        "box r2",
        &json!({ "doc": doc_out(&b2), "id": id2, "report": report_json(&r2, Some(e2)) }),
        &json!({ "doc": want_doc(&o["box"]["r2"]["doc"]), "id": o["box"]["r2"]["id"], "report": o["box"]["r2"]["report"] }),
    );
    for (k, (c, sz)) in
        [([0.0; 3], [0.0, 1.0, 1.0]), ([0.0; 3], [1.0, f64::INFINITY, 1.0]), ([0.0, f64::NAN, 0.0], [1.0; 3])].iter().enumerate()
    {
        let r = sol::box_(&d0, *c, *sz, "");
        assert_eq!(r.err().map(|e| e.code), o["box"]["bad"][k]["err"].as_str().map(|s| Box::leak(s.to_string().into_boxed_str()) as &str));
    }
    // lookups
    let w = &o["lookups"];
    let why = |d: &Doc, id: &str| sol::exact_why(d, id).map(Value::from).unwrap_or(Value::Null);
    same("why", &json!([why(&b2, "b1"), why(&b2, "b2"), why(&b2, "nope")]), &w["why"]);
    same("topo", &json!([sol::topology_of(&b2, "b1").is_some(), sol::topology_of(&b2, "nope").is_some()]), &w["topo"]);
    let mj = |d: &Doc, id: &str| measure_json(sol::measure(d, id).map(|m| (m.volume, m.area, m.centroid, m.face_area)));
    same("measure", &json!([mj(&b2, "b1"), mj(&b2, "b2"), mj(&b2, "nope")]), &w["measure"]);
    let any = |d: &Doc, id: &str| match sol::measure_any(d, id) {
        Some(m) => {
            json!({ "volume": m.volume, "area": m.area, "centroid": m.centroid, "faceArea": m.face_area, "method": m.method, "fitted": m.fitted, "dev": m.dev })
        }
        None => Value::Null,
    };
    same("measureAny", &json!([any(&b2, "b1"), any(&b2, "nope")]), &w["any"]);
    // addFaces: six faces of a cube, with names, aka and a colour
    let six: Vec<Value> = list(&o["inputs"]["six"]);
    let akas: [Vec<&str>; 6] = [vec![], vec![], vec!["Side1", "Old", "Old", "", "Side2"], vec!["x", "Side3", "y"], vec![], vec![]];
    let faces: Vec<sol::NewFace> = six
        .iter()
        .enumerate()
        .map(|(i, q)| sol::NewFace {
            surface: planar(q),
            trim: None,
            name: if i % 2 == 1 { Some(format!("Side{i}")) } else { None },
            aka: akas[i].iter().map(|s| s.to_string()).collect(),
        })
        .collect();
    let look = (None, Some("#aa5500".to_string()));
    let (nt, nid, nrep) =
        sol::add_faces(&d0, &faces, "Cube", sol::TOL, &sol::AddFacesOpts { look: look.clone(), ..Default::default() }).expect("addFaces");
    let a = &o["addFaces"];
    same(
        "addFaces",
        &json!({ "doc": doc_out(&nt), "id": nid, "report": report_json(&nrep, None), "why": why(&nt, &nid), "topo": sol::topology_of(&nt, &nid).is_some() }),
        &json!({ "doc": want_doc(&a["doc"]), "id": a["id"], "report": a["report"], "why": a["why"], "topo": a["topo"] }),
    );
    same("measureAny cube", &any(&nt, &nid), &a["measureAny"]);
    // a replaced face makes the topology stale
    let st = dc::replace(
        &b1,
        "s1",
        Geom::Surface(cc_m3d::nurbs_construct::planar_patch([0.0; 3], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0])),
    )
    .expect("replace");
    same("stale", &json!({ "why": why(&st, "b1"), "topo": sol::topology_of(&st, "b1").is_some(), "measure": mj(&st, "b1") }), &o["stale"]);
    // addSolid refusals and the sheet case
    let ad = &o["addSolid"];
    let ids = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let try_add = |d: &Doc, v: &[&str]| err_of(sol::add_solid(d, &ids(v), &sol::AddSolidOpts::default()).map(|_| Value::Null));
    same("none", &try_add(&d0, &[]), &want_err(&ad["none"]));
    same("noItem", &try_add(&d0, &["zz"]), &want_err(&ad["noItem"]));
    same("taken", &try_add(&b1, &["s1", "s2", "s3", "s4", "s5", "s6"]), &want_err(&ad["taken"]));
    let mut five = d0.clone();
    for f in &faces[..5] {
        five = dc::add(&five, Geom::Surface(f.surface.clone()), "f", None).0;
    }
    same("open", &try_add(&five, &["s1", "s2", "s3", "s4", "s5"]), &json!({ "err": ad["open"]["err"] }));
    let (_, ci) = dc::add(&d0, Geom::Curve(cv::line([0.0; 3], [1.0, 0.0, 0.0])), "c", None);
    assert_eq!(ci, "c1");
    let with_c = dc::add(&d0, Geom::Curve(cv::line([0.0; 3], [1.0, 0.0, 0.0])), "c", None).0;
    same("curve", &try_add(&with_c, &["c1"]), &want_err(&ad["curve"]));
    // derive: the topology of faces is found with step.js's shellOf (the oracle loads step.js)
    let t = &o["topologyOn"];
    let (dd, rep) = sol::derive_topology(&nt, &nid, sol::TOL).expect("derive");
    let mut rj = json!({ "ok": rep.ok, "why": rep.why });
    for (k, v) in [("edges", rep.edges), ("exact", rep.exact), ("fitted", rep.fitted)] {
        if let Some(v) = v {
            rj[k] = json!(v);
        }
    }
    same("derive", &json!({ "report": rj, "same": doc_out(&dd) == doc_out(&nt) }), &t["derive"]);
    same("deriveNo", &err_of(sol::derive_topology(&nt, "zz", sol::TOL).map(|_| Value::Null)), &want_err(&t["deriveNo"]));
}

fn cube_faces(o: &Value) -> Vec<sol::NewFace> {
    let akas: [Vec<&str>; 6] = [vec![], vec![], vec!["Side1", "Old", "Old", "", "Side2"], vec!["x", "Side3", "y"], vec![], vec![]];
    list(&o["inputs"]["six"])
        .iter()
        .enumerate()
        .map(|(i, q)| sol::NewFace {
            surface: planar(q),
            trim: None,
            name: if i % 2 == 1 { Some(format!("Side{i}")) } else { None },
            aka: akas[i].iter().map(|s| s.to_string()).collect(),
        })
        .collect()
}

fn rail_json(r: Result<Option<tl::RailNb>, Fail>) -> Value {
    match r {
        Ok(Some(n)) => json!({ "surface": n.surface, "edge": n.edge }),
        Ok(None) => Value::Null,
        Err(e) => json!({ "err": e.code }),
    }
}

#[test]
fn tools_like_the_js() {
    let o = parse(ORACLE);
    let sq = |x0: f64, x1: f64| cc_m3d::nurbs_construct::planar_patch([x0, 0.0, 0.0], [x1, 0.0, 0.0], [x1, 10.0, 0.0], [x0, 10.0, 0.0]);
    let (d, _) = tl::add_new(&new_doc(), Geom::Surface(sq(0.0, 10.0)), "A");
    let (d, _) = tl::add_new(&d, Geom::Surface(sq(10.0, 20.0)), "");
    let (doc2, cid) = tl::add_new(&d, Geom::Curve(cv::line([10.0, 0.0, 0.0], [10.0, 10.0, 0.0])), "rail");
    assert_eq!(cid, "c3");
    let rail = cv::line([10.0, 0.0, 0.0], [10.0, 10.0, 0.0]);
    let far = cv::line([10.0, 0.0, 5.0], [10.0, 10.0, 5.0]);
    let w = &o["rail"];
    same(
        "rail",
        &json!({
            "found": rail_json(tl::rail_neighbour(&doc2, "s1", &rail, None, 1e-6)),
            "foundOther": rail_json(tl::rail_neighbour(&doc2, "s2", &rail, None, 1e-6)),
            "none": rail_json(tl::rail_neighbour(&doc2, "s1", &far, None, 1e-6)),
            "given": rail_json(tl::rail_neighbour(&doc2, "s1", &rail, Some(("s2", "v1")), 1e-6)),
            "selfGiven": rail_json(tl::rail_neighbour(&doc2, "s1", &rail, Some(("s1", "u0")), 1e-6)),
            "curveGiven": rail_json(tl::rail_neighbour(&doc2, "s1", &rail, Some(("c3", "u0")), 1e-6)),
            "badEdge": rail_json(tl::rail_neighbour(&doc2, "s1", &rail, Some(("s2", "zz")), 1e-6)),
            "tolWide": rail_json(tl::rail_neighbour(&doc2, "s1", &far, None, 6.0)),
        }),
        &json!({ "found": w["found"], "foundOther": w["foundOther"], "none": w["none"], "given": w["given"], "selfGiven": want_err(&w["selfGiven"]),
        "curveGiven": want_err(&w["curveGiven"]), "badEdge": want_err(&w["badEdge"]), "tolWide": w["tolWide"] }),
    );
    // addNew and replaced
    let (dn, nid) = tl::add_new(&doc2, Geom::Curve(cv::line([0.0; 3], [0.0, 0.0, 7.0])), "new");
    same(
        "addNew",
        &json!({ "id": nid, "doc": doc_out(&dn)["items"] }),
        &json!({ "id": o["addNew"]["id"], "doc": want_doc(&o["addNew"]["doc"])["items"] }),
    );
    let rp = tl::replaced(
        &doc2,
        "s1",
        Geom::Surface(cc_m3d::nurbs_construct::planar_patch([0.0, 0.0, 1.0], [10.0, 0.0, 1.0], [10.0, 10.0, 1.0], [0.0, 10.0, 1.0])),
    )
    .expect("replaced");
    same("replaced", &doc_out(&rp)["items"], &want_doc(&o["replaced"]["ok"])["items"]);
    assert!(tl::replaced(&doc2, "s1", Geom::Curve(cv::line([0.0; 3], [1.0; 3]))).is_err());
    assert!(o["replaced"]["bad"]["err"].is_string());
    assert!(tl::replaced(&doc2, "zz", Geom::Curve(cv::line([0.0; 3], [1.0; 3]))).is_err());
    // joinSet
    let six_ids: Vec<String> = (1..=6).map(|k| format!("s{k}")).collect();
    let js = &o["joinSet"];
    let (nt6, _, _) = sol::add_faces(
        &new_doc(),
        &cube_faces(&o),
        "Cube",
        sol::TOL,
        &sol::AddFacesOpts { look: (None, Some("#aa5500".to_string())), ..Default::default() },
    )
    .expect("cube");
    same("joinSet again", &doc_out(&tl::join_set(&nt6, &six_ids).expect("again")), &want_doc(&js["again"]));
    same(
        "joinSet box",
        &doc_out(
            &tl::join_set(&sol::box_(&new_doc(), [1.0, 2.0, 3.0], [10.0, 20.0, 30.0], "Block").expect("box").0, &six_ids).expect("box"),
        ),
        &want_doc(&js["fromBox"]),
    );
    same("joinSet bad", &err_of(tl::join_set(&nt6, &six_ids[..2]).map(|_| Value::Null)), &want_err(&js["bad"]));
    // extendTarget
    let (b1, _, _, _) = sol::box_(&new_doc(), [1.0, 2.0, 3.0], [10.0, 20.0, 30.0], "Block").expect("box");
    let ext = |d: &Doc, against: &str, at: f64, surface: &str, target: Value| {
        let r = tl::extend_target(d, &tl::ExtendOpts { against, plane_at: at, surface, target: &target });
        match r {
            Err(e) => json!({ "err": e.code }),
            Ok(tl::ExtendTarget::Plane { o, n }) => json!({ "ok": { "plane": { "o": o, "n": n } } }),
            Ok(tl::ExtendTarget::Curve(c)) => json!({ "ok": { "curve": { "deg": c.deg, "knots": c.knots, "cvs": c.cvs, "w": c.w } } }),
            Ok(tl::ExtendTarget::Surfaces(v)) => {
                json!({ "ok": { "surfaces": v.iter().map(|f| json!({ "surface": cc_m3d::nurbs_json::surface_json(&f.surface),
                "trim": f.trim.as_ref().map(trim_json).unwrap_or(Value::Null) })).collect::<Vec<_>>() } })
            }
        }
    };
    let e = &o["extend"];
    let mut got = serde_json::Map::new();
    let nul = Value::Null;
    got.insert("x".into(), ext(&b1, "x", 4.0, "", nul.clone()));
    got.insert("z".into(), ext(&b1, "z", 7.5, "", nul.clone()));
    got.insert("badAxis".into(), ext(&b1, "q", 1.0, "", nul.clone()));
    got.insert("farAt".into(), ext(&b1, "y", 2e6, "", nul.clone()));
    got.insert("nanAt".into(), ext(&b1, "y", f64::NAN, "", nul.clone()));
    got.insert("self".into(), ext(&b1, "pick", 0.0, "s1", json!("s1")));
    got.insert("body".into(), ext(&b1, "pick", 0.0, "zz", json!("b1")));
    got.insert("bodySelf".into(), ext(&b1, "pick", 0.0, "s1", json!("b1")));
    got.insert("bodyByFace".into(), ext(&b1, "pick", 0.0, "zz", json!("s2")));
    got.insert("bodyByFaceSelf".into(), ext(&b1, "pick", 0.0, "s2", json!("s2")));
    got.insert("surf".into(), ext(&doc2, "pick", 0.0, "s1", json!("s2")));
    got.insert("curve".into(), ext(&doc2, "pick", 0.0, "s1", json!("c3")));
    got.insert("unknown".into(), ext(&doc2, "pick", 0.0, "s1", json!("nope")));
    got.insert("plane".into(), ext(&doc2, "pick", 0.0, "s1", json!({ "plane": { "o": [0, 0, 5], "n": [0, 0, 2] } })));
    got.insert("planeBad".into(), ext(&doc2, "pick", 0.0, "s1", json!({ "plane": { "o": [0, 0, 5], "n": [0, 0, 0] } })));
    got.insert("facesEmpty".into(), ext(&doc2, "pick", 0.0, "s1", json!({ "surfaces": [] })));
    got.insert("mesh".into(), ext(&doc2, "pick", 0.0, "s1", json!({ "mesh": { "positions": [] } })));
    got.insert("none".into(), ext(&doc2, "pick", 0.0, "s1", nul.clone()));
    got.insert("facesBad".into(), ext(&doc2, "pick", 0.0, "s1", json!({ "surfaces": [{ "surface": { "degU": 1 } }] })));
    let faces_t = json!({ "surfaces": [
        { "surface": cc_m3d::nurbs_json::surface_json(&cc_m3d::nurbs_construct::planar_patch([0.0; 3], [3.0, 0.0, 0.0], [3.0, 3.0, 0.0], [0.0, 3.0, 0.0])), "trim": { "outer": [[0.1, 0.1], [0.9, 0.1], [0.9, 0.9], [0.1, 0.9]] } },
        { "surface": cc_m3d::nurbs_json::surface_json(&cc_m3d::nurbs_construct::planar_patch([0.0, 0.0, 2.0], [3.0, 0.0, 2.0], [3.0, 3.0, 2.0], [0.0, 3.0, 2.0])) } ] });
    got.insert("faces".into(), ext(&doc2, "pick", 0.0, "s1", faces_t));
    for (k, v) in &got {
        let want = if e[k]["err"].is_string() { want_err(&e[k]) } else { e[k].clone() };
        same(&format!("extend {k}"), v, &want);
    }
    // closingSet
    let c = &o["closing"];
    let (bx, _, _, _) = sol::box_(&new_doc(), [-5.0, 0.0, 0.0], [4.0, 4.0, 4.0], "").expect("box");
    let _ = (&bx, c);
    let two = sol::box_(&b1, [-5.0, 0.0, 0.0], [4.0, 4.0, 4.0], "").expect("box").0;
    same("closing box", &json!(tl::closing_set(&two)), &c["box"]);
    let mut five = new_doc();
    for q in list(&o["inputs"]["six"]).iter().take(5) {
        five = dc::add(&five, Geom::Surface(planar(q)), "f", None).0;
    }
    same("closing five", &json!(tl::closing_set(&five)), &c["five"]);
    same("closing one", &json!(tl::closing_set(&d.clone().tap_one())), &c["one"]);
}

trait TapOne {
    fn tap_one(self) -> Doc;
}
impl TapOne for Doc {
    /// A set of one surface (the JS `A.doc`).
    fn tap_one(self) -> Doc {
        let mut d = self;
        d.items.truncate(1);
        d
    }
}

fn items_of(r: Result<(Doc, Vec<String>, Value), Fail>) -> Value {
    match r {
        Ok((d, ids, rep)) => json!({ "ok": { "doc": doc_out(&d)["items"], "ids": ids, "report": rep } }),
        Err(e) => json!({ "err": e.code }),
    }
}

fn edge_of(v: &Value) -> tl::EdgeIn {
    let circ = v.get("circ").filter(|c| !c.is_null()).map(|c| tl::Circ { c: p3(&c["c"]), n: p3(&c["n"]), r: num(&c["r"]) });
    tl::EdgeIn {
        kind: v["type"].as_str().unwrap_or("").to_string(),
        a: v.get("a").filter(|x| !x.is_null()).map(p3).unwrap_or([0.0; 3]),
        at: v.get("at").filter(|x| !x.is_null()).map(p3).unwrap_or([0.0; 3]),
        b: v.get("b").filter(|x| !x.is_null()).map(p3).unwrap_or([0.0; 3]),
        circ,
        closed: v["closed"].as_bool().unwrap_or(false),
        points: v.get("points").map(|p| list(p).iter().map(p3).collect()).unwrap_or_default(),
    }
}

fn want_items(v: &Value) -> Value {
    if v.get("ok").is_none() {
        return want_err(v);
    }
    json!({ "ok": { "doc": want_doc(&v["ok"]["doc"])["items"], "ids": v["ok"]["ids"], "report": v["ok"]["report"] } })
}

#[test]
fn curves_like_the_js() {
    let o = parse(ORACLE);
    let wave = nurbs_of(&o["inputs"]["wave"]);
    let (wd, _) = tl::add_new(&new_doc(), Geom::Surface(wave.clone()), "Wave");
    let uv1 = pt2(&o["inputs"]["uv1"]);
    let rep_osc = |r: Result<(Doc, String, tl::OnSurfaceReport), Fail>| match r {
        Ok((d, id, rp)) => {
            let doc = doc_out(&d)["items"].clone();
            json!({ "ok": { "doc": doc, "id": id, "report": { "points": rp.points, "closed": rp.closed, "deviation": rp.deviation, "tol": rp.tol, "length": rp.length, "face": rp.face, "joints": rp.joints.len() } } })
        }
        Err(e) => json!({ "err": e.code }),
    };
    let want_osc = |v: &Value| -> Value {
        if v.get("ok").is_none() {
            return want_err(v);
        }
        let r = &v["ok"]["report"];
        json!({ "ok": { "doc": want_doc(&v["ok"]["doc"])["items"], "id": v["ok"]["id"], "report": { "points": r["points"], "closed": r["closed"], "deviation": r["deviation"], "tol": r["tol"], "length": r["length"], "face": r["face"], "joints": r["joints"].as_array().map(|a| a.len()).unwrap_or(0) } } })
    };
    let base = |tol: f64| tl::OnSurfaceOpts { surface: Some("s1".into()), uv: uv1.clone(), tol, ..Default::default() };
    let os = &o["onSurface"];
    let run = |d: &Doc, o: &tl::OnSurfaceOpts, words: Option<&str>| rep_osc(tl::on_surface_curve(d, o, words));
    // (the JS `on` record is not compared: the doc dump leaves it out on both sides)
    same("os basic", &run(&wd, &base(0.01), None), &want_osc(&os["basic"]));
    same(
        "os named",
        &run(&wd, &tl::OnSurfaceOpts { name: Some("Mine".into()), ..base(0.01) }, Some("Kurve auf {surface}")),
        &want_osc(&os["named"]),
    );
    same(
        "os closed",
        &run(
            &wd,
            &tl::OnSurfaceOpts { uv: pt2(&json!([[0.2, 0.2], [0.8, 0.2], [0.8, 0.8], [0.2, 0.8]])), closed: true, ..base(0.02) },
            None,
        ),
        &want_osc(&os["closed"]),
    );
    same("os noSurface", &run(&wd, &tl::OnSurfaceOpts { surface: None, ..base(0.01) }, None), &json!({ "err": os["noSurface"]["err"] }));
    let face = tl::HostFace {
        surface: wave.clone(),
        trim: Some(trim_of(&pt2(&json!([[0.05, 0.05], [0.95, 0.05], [0.95, 0.95], [0.05, 0.95]])))),
        name: Some("Wall".into()),
    };
    same("os face", &run(&new_doc(), &tl::OnSurfaceOpts { surface: None, face: Some(face), ..base(0.01) }, None), &want_osc(&os["face"]));
    let face2 = tl::HostFace { surface: wave.clone(), trim: None, name: None };
    same(
        "os faceNoName",
        &run(&new_doc(), &tl::OnSurfaceOpts { surface: None, face: Some(face2), ..base(0.01) }, None),
        &want_osc(&os["faceNoName"]),
    );
    same("os badTol", &run(&wd, &base(1e-9), None), &want_err(&os["badTol"]));
    same("os noItem", &run(&wd, &tl::OnSurfaceOpts { surface: Some("zz".into()), ..base(0.01) }, None), &want_err(&os["noItem"]));
    let (first, fid, _) = tl::on_surface_curve(&wd, &base(0.01), None).expect("first");
    let reb =
        tl::OnSurfaceOpts { curve: Some(fid.clone()), uv: pt2(&json!([[0.1, 0.1], [0.4, 0.4], [0.7, 0.8], [0.9, 0.5]])), ..base(0.01) };
    same("os rebuilt", &run(&first, &reb, None), &want_osc(&os["rebuilt"]));
    let (ld, lid) = tl::add_new(&wd, Geom::Curve(cv::line([0.0, 0.0, 0.1], [0.0, 0.0, 5.0])), "L");
    let m = tl::OnSurfaceOpts {
        uv: pt2(&json!([[0.0, 0.0], [0.4, 0.3], [0.9, 0.5]])),
        start_to: Some(format!("{lid}.start")),
        start_match: Some("G1".into()),
        ..base(0.05)
    };
    same("os matched", &run(&ld, &m, None), &want_err(&os["matched"]));
    same(
        "os matchSelf",
        &run(&first, &tl::OnSurfaceOpts { curve: Some(fid.clone()), start_to: Some(format!("{fid}.end")), ..base(0.01) }, None),
        &want_err(&os["matchSelf"]),
    );
    same(
        "os matchBadEnd",
        &run(&ld, &tl::OnSurfaceOpts { start_to: Some(format!("{lid}.mid")), ..base(0.01) }, None),
        &want_err(&os["matchBadEnd"]),
    );
    same(
        "os matchMissing",
        &run(&ld, &tl::OnSurfaceOpts { end_to: Some("zz.end".into()), ..base(0.01) }, None),
        &want_err(&os["matchMissing"]),
    );
    same(
        "os matchG0",
        &run(&ld, &tl::OnSurfaceOpts { end_to: Some(format!("{lid}.end")), end_match: Some("G0".into()), ..base(0.05) }, None),
        &want_err(&os["matchG0"]),
    );

    // edgeCurves
    let ec = &o["edgeCurves"];
    let e = &o["inputs"]["E"];
    let ed = |k: &str| edge_of(&e[k]);
    let report_of = |r: &tl::EdgeReport| json!({ "count": r.count, "closed": r.closed, "edges": r.edges, "radii": r.radii, "fitted": r.fitted, "maxDeviation": r.max_deviation, "holesLeft": r.holes_left });
    let run_ec = |d: &Doc, op: &tl::EdgeCurveOpts, host: Option<&tl::EdgeHost>| {
        items_of(tl::edge_curves(d, op, host).map(|(d, ids, r)| (d, ids, report_of(&r))))
    };
    let opts =
        |holes: bool, surfaces: &[&str]| tl::EdgeCurveOpts { tol: 0.01, holes, surfaces: surfaces.iter().map(|s| s.to_string()).collect() };
    let loose =
        tl::EdgeHost { edges: ["l1", "l2", "l3", "arc", "circle", "fit", "far"].iter().map(|k| ed(k)).collect(), ..Default::default() };
    same("ec loose", &run_ec(&new_doc(), &opts(false, &[]), Some(&loose)), &want_items(&ec["loose"]));
    let two_faces = tl::EdgeHost {
        faces: vec![
            tl::HostFaceEdges { flat: false, edges: ["l1", "l2", "l3"].iter().map(|k| ed(k)).collect() },
            tl::HostFaceEdges { flat: true, edges: ["l1", "l2", "l3", "far", "circle"].iter().map(|k| ed(k)).collect() },
        ],
        ..Default::default()
    };
    same("ec face", &run_ec(&new_doc(), &opts(false, &[]), Some(&two_faces)), &want_items(&ec["face"]));
    let hole_face = tl::EdgeHost {
        faces: vec![tl::HostFaceEdges { flat: true, edges: ["l1", "l2", "l3", "circle"].iter().map(|k| ed(k)).collect() }],
        ..Default::default()
    };
    same("ec faceHoles", &run_ec(&new_doc(), &opts(true, &[]), Some(&hole_face)), &want_items(&ec["faceHoles"]));
    let words = tl::EdgeHost {
        edges: ["l1", "arc", "l3"].iter().map(|k| ed(k)).collect(),
        names: vec![
            ("line".into(), "Linie".into()),
            ("arc".into(), "Bogen".into()),
            ("joined".into(), "Verbunden".into()),
            ("border".into(), "Rand".into()),
        ],
        ..Default::default()
    };
    same("ec words", &run_ec(&new_doc(), &opts(false, &[]), Some(&words)), &want_items(&ec["words"]));
    same("ec surfaces", &run_ec(&wd, &opts(false, &["s1"]), None), &want_items(&ec["surfaces"]));
    let l1 = tl::EdgeHost { edges: vec![ed("l1")], ..Default::default() };
    let (ab, _) = tl::add_new(
        &new_doc(),
        Geom::Surface(cc_m3d::nurbs_construct::planar_patch([0.0; 3], [10.0, 0.0, 0.0], [10.0, 10.0, 0.0], [0.0, 10.0, 0.0])),
        "A",
    );
    let (ab, _) = tl::add_new(
        &ab,
        Geom::Surface(cc_m3d::nurbs_construct::planar_patch([10.0, 0.0, 0.0], [20.0, 0.0, 0.0], [20.0, 10.0, 0.0], [10.0, 10.0, 0.0])),
        "",
    );
    let (ab, _) = tl::add_new(&ab, Geom::Curve(cv::line([10.0, 0.0, 0.0], [10.0, 10.0, 0.0])), "rail");
    same("ec both", &run_ec(&ab, &opts(false, &["s1", "s2"]), Some(&l1)), &want_items(&ec["both"]));
    let tr = Trim {
        outer: Some(pt2(&json!([[0.1, 0.1], [0.9, 0.1], [0.9, 0.9], [0.1, 0.9]]))),
        holes: vec![pt2(&json!([[0.4, 0.4], [0.6, 0.4], [0.6, 0.6], [0.4, 0.6]]))],
    };
    let td = dc::set_trim(&wd, "s1", Some(&trim_json(&tr))).expect("trim");
    same("ec trimmed 0", &run_ec(&td, &opts(false, &["s1"]), None), &want_items(&ec["trimmed"][0]));
    same("ec trimmed 1", &run_ec(&td, &opts(true, &["s1"]), None), &want_items(&ec["trimmed"][1]));
    same("ec none", &run_ec(&new_doc(), &opts(false, &[]), None), &want_err(&ec["none"]));
    same("ec noItem", &run_ec(&new_doc(), &opts(false, &["zz"]), None), &want_err(&ec["noItem"]));
    let (cd, _) = tl::add_new(&ab, Geom::Curve(cv::line([0.0; 3], [1.0; 3])), "c");
    same("ec curveItem", &run_ec(&cd, &opts(false, &["c3"]), None), &want_err(&ec["curveItem"]));
    let _: Option<Curve> = None;
}
