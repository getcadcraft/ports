//! geom-join.js (0.17.0) against the JS: `node tests/oracle_js/geom_join.mjs <partcraft-0.17.0>/app > tests/data/geom_join_oracle.json`.
//! The shown surfaces and their rims, the side a line of points runs along, and `joinSurfaces` on small patch sets (the gaps are what
//! geom-check.js found in them).

mod p1common;

use cc_m3d::nurbs_doc::{self as nd, Doc, Geom};
use cc_m3d::nurbs_surface::Surface;
use cc_part::geom_join as gj;
use p1common::{report, same};
use serde_json::{Value, json};

const DATA: &str = include_str!("data/geom_join_oracle.json");

fn nums(v: &Value) -> Vec<f64> {
    v.as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect()
}
fn v3(v: &Value) -> [f64; 3] {
    let n = nums(v);
    [n[0], n[1], n[2]]
}
fn surface_of(s: &Value) -> Surface {
    Surface {
        deg_u: s["degU"].as_u64().unwrap() as usize,
        deg_v: s["degV"].as_u64().unwrap() as usize,
        knots_u: nums(&s["knotsU"]),
        knots_v: nums(&s["knotsV"]),
        cvs: s["cvs"].as_array().unwrap().iter().map(|r| r.as_array().unwrap().iter().map(v3).collect()).collect(),
        w: s.get("w").filter(|w| !w.is_null()).map(|w| w.as_array().unwrap().iter().map(nums).collect()),
    }
}
fn surface_json(s: &Surface) -> Value {
    json!({"degU": s.deg_u, "degV": s.deg_v, "knotsU": s.knots_u, "knotsV": s.knots_v, "cvs": s.cvs, "w": s.w})
}
/// A doc from the JS's summary of one.
fn doc_of(sum: &Value) -> Doc {
    let mut d = nd::new_doc();
    for it in sum["items"].as_array().unwrap() {
        let (nd2, id) =
            nd::add(&d, Geom::Surface(surface_of(&it["surface"])), it["name"].as_str().unwrap(), Some(it["id"].as_str().unwrap()));
        d = nd2;
        if !it["trim"].is_null() {
            d = nd::set_trim(&d, &id, Some(&it["trim"])).unwrap();
        }
        if it["hidden"].as_bool().unwrap() {
            for i in d.items.iter_mut().filter(|i| i.id == id) {
                i.hidden = true;
            }
        }
    }
    d
}
fn doc_summary(d: &Doc) -> Value {
    let items: Vec<Value> = d
        .items
        .iter()
        .map(|i| {
            let Geom::Surface(s) = &i.geom else { return json!(null) };
            json!({"id": i.id, "name": i.name, "hidden": i.hidden, "patch": null, "surface": surface_json(s), "trim": i.trim.as_ref().map(|t| json!({"outer": t.outer, "holes": t.holes}))})
        })
        .collect();
    let solids: Vec<Value> =
        d.solids.as_ref().map(|v| v.iter().map(|s| json!({"id": s.id, "faces": s.faces})).collect()).unwrap_or_default();
    json!({"items": items, "solids": solids, "links": d.links.iter().map(|l| json!({"a": l.a, "edgeA": l.edge_a, "b": l.b, "edgeB": l.edge_b, "want": l.want})).collect::<Vec<_>>()})
}
fn cmp_doc(want: &Value, got: &Value, id: &str, bad: &mut Vec<String>) {
    let mut w = want.clone();
    if let Some(o) = w.as_object_mut() {
        o.remove("keys");
        // the trims in the JS are what its cleaner wrote; Rust writes the same loops
        for it in o["items"].as_array_mut().unwrap() {
            if it["trim"].is_null() {
                continue;
            }
            it["trim"] = json!({"outer": it["trim"]["outer"], "holes": it["trim"]["holes"]});
        }
    }
    same(&w, got, id, bad);
}
fn rims_json(r: &[gj::Rim]) -> Value {
    Value::Array(r.iter().map(|q| json!({"points": q.points, "inward": q.inward})).collect())
}

#[test]
fn geom_join_against_js() {
    let root: Value = serde_json::from_str(DATA).unwrap();
    let mut bad: Vec<String> = Vec::new();
    for c in root["entries"].as_array().unwrap() {
        let name = c["name"].as_str().unwrap();
        let d = doc_of(&c["doc"]);
        let got: Vec<Value> = gj::surface_entries(&d, c["tol"].as_f64().unwrap())
            .iter()
            .map(|x| {
                let (n, f6) = (x.positions.len(), |a: &[f64]| a.iter().take(6).copied().collect::<Vec<f64>>());
                let last: Vec<f64> = x.positions.iter().skip(n.saturating_sub(6)).copied().collect();
                let sum = |a: &[[f64; 3]]| a.iter().flatten().fold(0.0, |s, v| s + v);
                json!({"id": x.id, "name": x.name, "nPos": n, "sumPos": x.positions.iter().fold(0.0, |s, v| s + v), "firstPos": f6(&x.positions), "lastPos": last,
                    "nIdx": x.indices.len(), "sumIdx": x.indices.iter().fold(0.0, |s, &v| s + f64::from(v)), "firstIdx": x.indices.iter().take(9).collect::<Vec<_>>(),
                    "edges": x.edges.iter().map(|q| {
                        let pick = |a: &[[f64; 3]]| a.iter().take(3).chain(a.iter().skip(a.len().saturating_sub(2))).copied().collect::<Vec<_>>();
                        let pts = if q.points.len() <= 3 { q.points.iter().chain(q.points.iter().skip(q.points.len().saturating_sub(2))).copied().collect::<Vec<_>>() } else { pick(&q.points) };
                        let inw = if q.inward.len() <= 3 { q.inward.iter().chain(q.inward.iter().skip(q.inward.len().saturating_sub(2))).copied().collect::<Vec<_>>() } else { pick(&q.inward) };
                        json!({"n": q.points.len(), "points": pts, "sumP": sum(&q.points), "inward": inw, "sumI": sum(&q.inward)})
                    }).collect::<Vec<_>>()})
            })
            .collect();
        same(&c["r"], &Value::Array(got), &format!("entries {name}"), &mut bad);
    }
    let flat = doc_of(&root["docs"]["two flats 0.2"]);
    let first = gj::surface_entries(&flat, 0.02);
    if let Some(e) = first.first() {
        same(&root["rims"][0], &rims_json(&e.edges), "rims", &mut bad);
    }
    // the triangle trim (rims_tri) is built in the JS from one flat
    let mut tri_doc = nd::new_doc();
    {
        let s = surface_of(&root["docs"]["two flats 0.2"]["items"][0]["surface"]);
        let (d2, id) = nd::add(&tri_doc, Geom::Surface(s), "", None);
        tri_doc = nd::set_trim(&d2, &id, Some(&json!({"outer": [[0.1, 0.1], [0.9, 0.1], [0.5, 0.9]], "holes": []}))).unwrap();
    }
    if let Some(e) = gj::surface_entries(&tri_doc, 0.01).first() {
        same(&root["rims_tri"], &rims_json(&e.edges), "rims_tri", &mut bad);
    }
    let sdoc = doc_of(&root["sides_doc"]);
    for (n, s) in root["sides"].as_array().unwrap().iter().enumerate() {
        let pts: Vec<[f64; 3]> = s["pts"].as_array().unwrap().iter().map(v3).collect();
        let it = &sdoc.items[s["item"].as_u64().unwrap() as usize];
        let got = gj::side_at(it, &pts, s["near"].as_f64().unwrap()).unwrap();
        same(&s["r"], &json!(got), &format!("side[{n}] item {} {}", s["item"], s["line"]), &mut bad);
    }
    {
        let t = doc_of(&root["sides_trim"]["doc"]);
        let pts: Vec<[f64; 3]> = (0..=12).map(|i| [0.0, 50.0 * f64::from(i) / 12.0, 0.0]).collect();
        same(&root["sides_trim"]["r"], &json!(gj::side_at(&t.items[0], &pts, 0.05).unwrap()), "side trimmed", &mut bad);
    }
    for c in root["cases"].as_array().unwrap() {
        let name = c["name"].as_str().unwrap();
        let d = doc_of(&root["docs"][name]);
        let gaps: Vec<gj::Gap> = c["gaps"]
            .as_array()
            .unwrap()
            .iter()
            .map(|g| gj::Gap {
                kind: g["kind"].as_str().unwrap().into(),
                a: g["a"].as_str().unwrap().into(),
                b: g["b"].as_str().unwrap().into(),
                widest: g["widest"].as_f64().unwrap(),
                where_: g["where"].as_array().unwrap().iter().map(v3).collect(),
                to: g["to"].as_array().unwrap().iter().map(v3).collect(),
            })
            .collect();
        let links: Vec<(String, String)> =
            c["links"].as_array().unwrap().iter().map(|l| (l[0].as_str().unwrap().into(), l[1].as_str().unwrap().into())).collect();
        let all = c["all"].as_bool().unwrap().then_some(gaps.as_slice());
        let got = gj::join_surfaces(&d, &gaps, c["dist"].as_f64().unwrap(), all, &links);
        let id = format!("case {name}");
        match (&c["res"]["r"], &c["res"]["threw"], got) {
            (_, t, Err(e)) if !t.is_null() => {
                let _ = e;
            }
            (_, _, Err(e)) => bad.push(format!("{id}: Rust failed with {e}")),
            (w, _, Ok(gj::Joined::Limit { limit })) => same(w, &json!({"ok": false, "why": "limit", "limit": limit}), &id, &mut bad),
            (w, _, Ok(gj::Joined::Nothing { skipped })) => {
                let mut o = json!({"ok": false, "why": "nothing"});
                if let Some(s) = skipped {
                    o["skipped"] = json!(s);
                }
                same(w, &o, &id, &mut bad);
            }
            (w, _, Ok(gj::Joined::Done { doc, moved, solids, merged, skipped, surfaces })) => {
                same(
                    &json!({"ok": true, "moved": w["moved"], "solids": w["solids"], "merged": w["merged"], "skipped": w["skipped"], "surfaces": w["surfaces"]}),
                    &json!({"ok": true, "moved": moved, "solids": solids, "merged": merged, "skipped": skipped, "surfaces": surfaces}),
                    &id,
                    &mut bad,
                );
                cmp_doc(&w["doc"], &doc_summary(&doc), &format!("{id} doc"), &mut bad);
            }
        }
    }
    report("geom_join", &bad);
}
