//! JS-oracle tests for `cc_m3d::nurbs_doc`, `nurbs_moves` and the document part of `nurbs_solid` (nurbs/doc.js, moves.js and
//! solid.js of the 0.17.0 tree, run under Node): `clean_doc` on 30 documents (valid, layered, hostile: wrong format and
//! version, over the item and control point limits, duplicate and bad ids, bad trims, links, solids with and without exact
//! topology, taken faces, sheets with opened edges), the build sequence (`add`, `link`, `set_trim`, `set_patch`, `set_fill`,
//! `set_on`, `replace`, `remove`), the layer and look queries, `continuity` of a document, `from_json`; and the kept
//! control point moves (`record`, `set_distance`, `remove`, `bake`, `tidy`, `clean`, the 200 moves limit). Expected values are the
//! Node output (`data/nurbs_doc_oracle.json`), made with
//!   node oracle_doc.mjs > tests/data/nurbs_doc_oracle.json
//! (imports `app/nurbs/doc.js`, `solid.js`, `moves.js`, `tools.js`, `construct.js`, `curve.js`, `fit.js`). Floats to 1e-9.

mod nurbs_g3_util;

use cc_m3d::nurbs_continuity::TOL;
use cc_m3d::nurbs_doc::*;
use cc_m3d::nurbs_json as nj;
use cc_m3d::nurbs_moves as mv;
use cc_m3d::nurbs_solid as sol;
use cc_m3d::nurbs_trim::{Fail, FailVar};
use nurbs_g3_util::*;
use serde_json::{Map, Value, json};

const ORACLE: &str = include_str!("data/nurbs_doc_oracle.json");

fn err_json(e: &Fail) -> Value {
    let mut vars = Map::new();
    for (k, v) in &e.vars {
        vars.insert(
            k.to_string(),
            match v {
                FailVar::Num(n) => json!(n),
                FailVar::Text(t) => json!(t),
            },
        );
    }
    json!({ "err": e.code, "vars": Value::Object(vars) })
}
fn caps_of(v: &Value) -> Caps {
    if v.is_null() {
        return CAPS;
    }
    Caps {
        items: num(&v["items"]) as usize,
        cvs: num(&v["cvs"]) as usize,
        layers: num(&v["layers"]) as usize,
        name: num(&v["name"]) as usize,
        bytes: num(&v["bytes"]) as usize,
    }
}
fn doc_of(v: &Value) -> Doc {
    clean_doc(v, &CAPS).unwrap_or_else(|e| panic!("doc: {}", e.code))
}
fn res(r: Result<Doc, Fail>) -> Value {
    match r {
        Ok(d) => to_json(&d),
        Err(e) => err_json(&e),
    }
}

#[test]
fn hostile_documents_match_the_js() {
    let o = parse(ORACLE);
    let (mut ok, mut bad) = (0, 0);
    for h in list(&o["hostile"]) {
        let got = match clean_doc(&h["x"], &caps_of(&h["caps"])) {
            Ok(d) => {
                ok += 1;
                json!({ "ok": to_json(&d) })
            }
            Err(e) => {
                bad += 1;
                err_json(&e)
            }
        };
        same(&format!("hostile {}", h["name"]), &got, &h["r"]);
    }
    assert!(ok >= 10 && bad >= 10);
}

#[test]
fn the_built_document_matches_the_js() {
    let o = parse(ORACLE);
    let built = &o["states"]["built"];
    let item = |i: usize| &built["items"][i];
    let (sa, sb, sc) = (
        nj::clean_surface(&item(0)["surface"], 1 << 20),
        nj::clean_surface(&item(1)["surface"], 1 << 20),
        nj::clean_surface(&item(2)["surface"], 1 << 20),
    );
    let (sa, sb, sc) = (
        sa.unwrap_or_else(|e| panic!("{}", e.code)),
        sb.unwrap_or_else(|e| panic!("{}", e.code)),
        sc.unwrap_or_else(|e| panic!("{}", e.code)),
    );
    let (ca, cb) = (curve(&item(3)["curve"]), curve(&item(4)["curve"]));
    let mut d = new_doc();
    let mut ids = Vec::new();
    for (g, name, id) in [
        (Geom::Surface(sa.clone()), "A", Some("a")),
        (Geom::Surface(sb), "B", Some("b")),
        (Geom::Surface(sc), "C \u{202e} bad\u{1}name", None),
        (Geom::Curve(ca), "ca", Some("ca")),
        (Geom::Curve(cb.clone()), "", None),
        (Geom::Curve(cb.clone()), "", Some("bad id")),
        (Geom::Curve(cb), "", Some("ca")),
    ] {
        let (nd, _) = add(&d, g, name, id);
        d = nd;
    }
    ids.extend(d.items.iter().map(|i| i.id.clone()));
    same("ids", &json!(ids), &o["ids"]);
    d = link(&d, "a", "u1", "b", "u0", "G2").unwrap_or_else(|e| panic!("{}", e.code));
    d = link(&d, "b", "u0", "a", "u1", "G1").unwrap_or_else(|e| panic!("{}", e.code));
    d = link(&d, "a", "v1", "b", "v0", "G3").unwrap_or_else(|e| panic!("{}", e.code));
    let errs = [
        link(&d, "a", "u1", "a", "u0", "G1"),
        link(&d, "a", "u1", "ca", "u0", "G1"),
        link(&d, "a", "u1", "b", "u0", "G4"),
        link(&d, "a", "zz", "b", "u0", "G1"),
        link(&d, "q", "u1", "b", "u0", "G1"),
    ];
    same(
        "link errors",
        &Value::Array(
            errs.iter()
                .map(|r| match r {
                    Ok(_) => json!({ "ok": true }),
                    Err(e) => err_json(e),
                })
                .collect(),
        ),
        &o["errs"],
    );
    d = set_trim(&d, "a", Some(&item(0)["trim"])).unwrap_or_else(|e| panic!("{}", e.code));
    d = set_patch(&d, "b", &item(1)["patch"]);
    d = set_fill(&d, &["a".to_string(), "b".to_string()]);
    d = set_on(&d, "ca", &item(3)["on"]).unwrap_or_else(|e| panic!("{}", e.code));
    same("built", &to_json(&d), built);
    let terr = [
        set_trim(&d, "ca", None),
        set_trim(&d, "zz", None),
        set_trim(&d, "a", Some(&json!({ "outer": [[0, 0]] }))),
        set_on(&d, "a", &Value::Null),
        replace(&d, "zz", Geom::Surface(sa.clone())),
    ];
    same(
        "trim errors",
        &Value::Array(
            terr.iter()
                .map(|r| match r {
                    Ok(_) => json!({ "ok": true }),
                    Err(e) => err_json(e),
                })
                .collect(),
        ),
        &o["trimErrs"],
    );
    same("noTrim", &res(set_trim(&d, "a", None)), &o["states"]["noTrim"]);
    same("noPatch", &to_json(&set_patch(&d, "b", &Value::Null)), &o["states"]["noPatch"]);
    same("noOn", &res(set_on(&d, "ca", &Value::Null)), &o["states"]["noOn"]);
    same("removedA", &to_json(&remove(&d, "a")), &o["states"]["removedA"]);
    same("replaced", &res(replace(&d, "b", Geom::Surface(sa))), &o["states"]["replaced"]);
    let ca2 = curve(&item(4)["curve"]);
    same("replacedCurve", &res(replace(&d, "ca", Geom::Curve(ca2))), &o["states"]["replacedCurve"]);
    let sets: Vec<Vec<String>> = ["a", "b", "c3", "zz"].iter().map(|i| fill_set(&d, i)).collect();
    same("fillSets", &json!(sets), &o["fillSets"]);
    // text in and out
    let text = o["builtText"].as_str().unwrap_or("");
    same("from_json", &res(from_json(text, &CAPS)), &o["fromJ"][0]["ok"]);
    assert_eq!(
        err_json(&from_json("{bad", &CAPS).err().unwrap_or(Fail::new("none"))),
        o["fromJ"][1].clone().as_object().map(|m| json!({ "err": m["err"], "vars": m["vars"] })).unwrap_or(Value::Null)
    );
    same(
        "from_json 5",
        &err_json(&from_json("5", &CAPS).err().unwrap_or(Fail::new("none"))),
        &json!({ "err": "nurbs.err.not_doc", "vars": {} }),
    );
    let small = Caps { bytes: 100, ..CAPS };
    same("from_json big", &err_json(&from_json(text, &small).err().unwrap_or(Fail::new("none"))), &o["fromJ"][3]);
    assert_eq!(to_json_text(&doc_of(&to_json(&d))), to_json_text(&d));
}

#[test]
fn layers_and_looks_match_the_js() {
    let o = parse(ORACLE);
    let d = doc_of(&o["raw"]);
    same("layers doc", &to_json(&d), &o["states"]["layers"]);
    let lq = &o["lq"];
    let hid: Vec<bool> = d.items.iter().map(|it| item_hidden(&d, it)).collect();
    same("hidden", &json!(hid), &lq["hidden"]);
    let col: Vec<Value> = d.items.iter().map(|it| json!(item_color(&d, it))).collect();
    same("color", &Value::Array(col), &lq["color"]);
    let n = d.layers.len();
    same("path", &json!((0..n).map(|i| layer_path(&d, Some(i))).collect::<Vec<_>>()), &lq["path"]);
    same("layer hidden", &json!((0..n).map(|i| layer_hidden(&d, Some(i))).collect::<Vec<_>>()), &lq["lh"]);
    let look: Vec<Value> = d
        .items
        .iter()
        .map(|it| {
            let (l, c, h) = look_of(it);
            let mut m = Map::new();
            if let Some(l) = l {
                m.insert("layer".into(), json!(l));
            }
            if let Some(c) = c {
                m.insert("color".into(), json!(c));
            }
            if h {
                m.insert("hidden".into(), json!(true));
            }
            Value::Object(m)
        })
        .collect();
    same("look", &Value::Array(look), &lq["look"]);
    let from: Vec<Value> = d
        .items
        .iter()
        .map(|it| {
            let (l, c) = sol::look_from(&d, Some(it));
            let mut m = Map::new();
            if let Some(l) = l {
                m.insert("layer".into(), json!(l));
            }
            if let Some(c) = c {
                m.insert("color".into(), json!(c));
            }
            Value::Object(m)
        })
        .collect();
    same("lookFrom", &Value::Array(from), &lq["lookFrom"]);
    assert!(sol::look_from(&d, None) == (None, None));
}

#[test]
fn solids_and_sheets_match_the_js() {
    let o = parse(ORACLE);
    let d = doc_of(&o["states"]["solids"]);
    same("solids doc", &to_json(&d), &o["states"]["solids"]);
    let ids: Vec<String> = sol::solids(&d).iter().map(|b| b.id.clone()).collect();
    same("solid ids", &json!(ids), &o["solidIds"]);
    assert!(sol::solids(&d).iter().all(|b| b.brep.is_some()));
    let first = &sol::solids(&d)[0];
    assert!(sol::solid(&d, &first.id).is_some() && sol::solid(&d, "zz").is_none());
    assert!(sol::solid_of(&d, &first.faces[0]).map(|b| b.id.clone()) == Some(first.id.clone()));
    assert_eq!(sol::faces_of(&d, &first.id).map(|f| f.len()).unwrap_or(0), first.faces.len());
    assert_eq!(sol::faces_of(&d, "zz").err().map(|e| e.code), Some("nurbs.err.no_solid"));
    assert_eq!(sol::next_solid_id(&d), "b4");
    assert_eq!(sol::next_shell_id(&d), "h1");
    let mut used = std::collections::HashSet::new();
    assert_eq!(sol::next_item_id(&d, &mut used), format!("s{}", d.items.len() + 1));
    assert_eq!(sol::next_item_id(&d, &mut used), format!("s{}", d.items.len() + 2));
    // removing a solid with its faces takes the items and links with it
    let r = sol::remove_solid(&d, &first.id, true).unwrap_or_else(|e| panic!("{}", e.code));
    assert_eq!(r.items.len(), d.items.len() - first.faces.len());
    assert_eq!(r.solids.as_ref().map(|s| s.len()), Some(2));
    let r1 = sol::remove_solid(&d, &first.id, false).unwrap_or_else(|e| panic!("{}", e.code));
    assert_eq!(r1.items.len(), d.items.len());
    let r0 = sol::with_solids(&d, Vec::new());
    assert!(r0.solids.is_none());
    // a sheet
    let mut x = o["states"]["solids"].clone();
    x["solids"] = json!([]);
    x["shells"] = json!([{ "id": "h1", "name": "sheet", "faces": [x["items"][0]["id"], x["items"][1]["id"]], "closed": true }]);
    let d2 = doc_of(&x);
    assert_eq!(sol::shells(&d2).len(), 1);
    assert!(sol::shell_with(&d2, d2.items[0].id.as_str()).is_some() && sol::shell_with(&d2, "zz").is_none());
    assert_eq!(sol::next_shell_id(&d2), "h2");
    let r2 = sol::remove_shell(&d2, "h1", true).unwrap_or_else(|e| panic!("{}", e.code));
    assert_eq!(r2.items.len(), d2.items.len() - 2);
    assert!(r2.shells.is_none());
    assert_eq!(sol::remove_shell(&d2, "zz", false).err().map(|e| e.code), Some("nurbs.err.no_shell"));
    // dropping a face from a doc: a solid goes, a sheet opens
    let rm = remove(&d2, &d2.items[0].id);
    assert!(rm.shells.is_none());
}

#[test]
fn continuity_of_a_document_matches_the_js() {
    let o = parse(ORACLE);
    let d = doc_of(&o["cdoc"]);
    for (k, samples, tol) in [("cont", 33usize, TOL), ("cont2", 5, cc_m3d::nurbs_continuity::Tol { g0: 0.001, ..TOL })] {
        let (rep, probs) = continuity(&d, &tol, samples).unwrap_or_else(|e| panic!("{}", e.code));
        let edges: Vec<Value> = rep
            .edges
            .iter()
            .map(|e| json!({ "a": e.a, "edgeA": e.edge_a, "b": e.b, "edgeB": e.edge_b, "want": e.want, "cls": e.cls, "gap": e.m.gap, "angle": e.m.angle, "dk": e.m.dk.max }))
            .collect();
        let got = json!({ "edges": edges, "problems": probs, "worst": rep.worst.map(|i| i as i64) });
        same(k, &got, &o[k]);
    }
}

fn moves_of(d: &Doc, id: &str) -> Option<mv::Moves> {
    d.items.iter().find(|i| i.id == id).and_then(|i| i.moves.clone())
}
fn poles_of(v: &Value) -> Vec<[usize; 2]> {
    list(v).iter().map(|p| [num(&p[0]) as usize, num(&p[1]) as usize]).collect()
}
fn pf(p: &[[usize; 2]]) -> Vec<[f64; 2]> {
    p.iter().map(|q| [q[0] as f64, q[1] as f64]).collect()
}

fn do_move(cur: &Doc, poles: &[[usize; 2]], dir: &str, dist: f64, mid: &str) -> Doc {
    let before = cur.items.iter().find(|i| i.id == "m1").cloned().unwrap_or_else(|| panic!("m1"));
    let sf = before.surface().cloned().unwrap_or_else(|| panic!("surface"));
    let mm = cc_m3d::nurbs_tools::moved_net(&sf, &pf(poles), dir, dist).unwrap_or_else(|e| panic!("{}", e.code));
    let nd = replace(cur, "m1", Geom::Surface(mm.surface)).unwrap_or_else(|e| panic!("{}", e.code));
    mv::record(&nd, "m1", &before, poles, dir, dist, mid)
}
fn kept(k: mv::Kept) -> Value {
    match k {
        mv::Kept::Done { doc, .. } => json!({ "doc": to_json(&doc) }),
        mv::Kept::Error { key, vars } => {
            json!({ "error": { "key": key, "vars": vars.iter().map(|(k, v)| (k.to_string(), json!(v))).collect::<Map<_, _>>() } })
        }
    }
}

#[test]
fn kept_moves_match_the_js() {
    let o = parse(ORACLE);
    let m = &o["mv"];
    let mut cur = doc_of(&m["m0"]);
    let m0 = cur.clone();
    for st in list(&m["steps"]) {
        cur = do_move(&cur, &poles_of(&st["poles"]), st["dir"].as_str().unwrap_or(""), num(&st["dist"]), st["mid"].as_str().unwrap_or(""));
        same("step", &to_json(&cur), &st["doc"]);
    }
    let ids: Vec<String> = moves_of(&cur, "m1").map(|m| m.list.iter().map(|x| x.id.clone()).collect()).unwrap_or_default();
    same("ids", &json!(ids), &m["ids"]);
    let mid = &ids[1];
    same("setDistance", &kept(mv::set_distance(&cur, "m1", mid, 7.0)), &json!({ "doc": m["setDist"] }));
    let bad = [
        mv::set_distance(&cur, "m1", mid, f64::NAN),
        mv::set_distance(&cur, "m1", mid, 1e7),
        mv::set_distance(&cur, "m1", "nope", 1.0),
        mv::set_distance(&cur, "zz", mid, 1.0),
    ];
    let want = list(&m["setDistBad"]);
    for (g, w) in bad.into_iter().zip(want) {
        let g = kept(g);
        // the JS answers { error: { key, vars } } with the id as given
        same("setDistance bad", &g, &w);
    }
    same("remove1", &kept(mv::remove(&cur, "m1", &ids[0])), &json!({ "doc": m["remove1"] }));
    let mut rr = cur.clone();
    for i in &ids {
        if let mv::Kept::Done { doc, .. } = mv::remove(&rr, "m1", i) {
            rr = doc;
        }
    }
    same("removeAll", &to_json(&rr), &m["removeAll"]);
    same("bake", &to_json(&mv::bake(&cur, "m1")), &m["bake"]);
    same("bakeNone", &to_json(&mv::bake(&m0, "m1")), &m["bakeNone"]);
    // tidy on documents read from JSON (nothing known to hold)
    let raw_cur = to_json(&cur);
    let t = mv::tidy(&doc_of(&raw_cur));
    same("tidyGood", &json!({ "doc": to_json(&t.0), "baked": t.1 }), &m["tidyGood"]);
    let mut stale = raw_cur.clone();
    stale["items"][0]["surface"]["cvs"][0][0][2] = json!(stale["items"][0]["surface"]["cvs"][0][0][2].as_f64().unwrap_or(0.0) + 1.0);
    stale["items"][0]["name"] = json!("stale one");
    let t = mv::tidy(&doc_of(&stale));
    same("tidyStale", &json!({ "doc": to_json(&t.0), "baked": t.1 }), &m["tidyStale"]);
    let mut copy = raw_cur.clone();
    let mut second = copy["items"][0].clone();
    second["id"] = json!("m2");
    second["name"] = json!("");
    if let Some(a) = copy["items"].as_array_mut() {
        a.push(second);
    }
    let t = mv::tidy(&doc_of(&copy));
    same("tidyCopy", &json!({ "doc": to_json(&t.0), "baked": t.1 }), &m["tidyCopy"]);
    let mut face = raw_cur.clone();
    face["solids"] = json!([{ "id": "bx", "name": "bx", "faces": ["m1"] }]);
    let t = mv::tidy(&doc_of(&face));
    same("tidyFace", &json!({ "doc": to_json(&t.0), "baked": t.1 }), &m["tidyFace"]);
    let t = mv::tidy(&m0);
    same("tidyNone", &json!({ "baked": t.1, "same": true }), &m["tidyNone"]);
    // clean
    let sf = cur.items[0].surface().cloned().unwrap_or_else(|| panic!("surface"));
    let mut cleaned = 0;
    for c in list(&m["clean"]) {
        let got = mv::clean(&c["x"], &sf).map(|x| mv::moves_json(&x)).unwrap_or(Value::Null);
        same("clean", &got, &c["r"]);
        if !got.is_null() {
            cleaned += 1;
        }
    }
    assert_eq!(cleaned, 1);
    // past the limit the oldest move is baked into the base
    let big = &m["big"];
    let mut cur = m0.clone();
    for (i, mid) in list(&big["allIds"]).iter().enumerate() {
        let (p, dist) = ([[1usize, 1 + (i % 2)]], 0.01 * ((i % 5) as f64 + 1.0));
        cur = do_move(&cur, &p, "z", dist, mid.as_str().unwrap_or(""));
    }
    let bl = moves_of(&cur, "m1").unwrap_or_else(|| panic!("moves"));
    assert_eq!(bl.list.len() as f64, num(&big["n"]));
    assert_eq!(bl.list[0].id, big["first"].as_str().unwrap_or(""));
    let sum: f64 = bl.base.cvs.iter().flatten().flatten().sum();
    assert!((sum - num(&big["sum"])).abs() <= 1e-9 * num(&big["sum"]).abs().max(1.0));
    let ds: Vec<f64> = bl.list.iter().take(8).map(|x| x.distance).collect();
    same("dists", &json!(ds), &big["dists"]);
    assert!(mv::new_id().starts_with('m'));
}
