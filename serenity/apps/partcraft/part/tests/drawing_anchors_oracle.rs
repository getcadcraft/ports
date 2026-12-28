//! drawing-anchors.js and drawing-bolt-circle.js (0.17.0) against the JS: `tests/drawing_anchors_oracle.mjs` ran them under node on
//! chosen inputs (hostile ones too), `node tests/drawing_anchors_oracle.mjs <partcraft-0.17.0>/app > tests/data/drawing_anchors_oracle.json`;
//! every case is replayed (floats to 1e-9, everything else exactly).

mod common;

use cc_part::drawing_anchors as a;
use cc_part::drawing_bolt_circle as b;
use cc_part::jv;
use cc_part::vec::V3;
use common::compare;
use serde_json::{Value, json};
use std::collections::HashMap;

const DATA: &str = include_str!("data/drawing_anchors_oracle.json");

fn v3(x: Option<&Value>) -> V3 {
    let l = jv::arr(x);
    let g = |i: usize| jv::as_num(l.get(i)).unwrap_or(f64::NAN);
    [g(0), g(1), g(2)]
}
fn p2(x: Option<&Value>) -> [f64; 2] {
    let l = jv::arr(x);
    let g = |i: usize| jv::as_num(l.get(i)).unwrap_or(f64::NAN);
    [g(0), g(1)]
}
fn basis(v: &Value) -> a::Basis {
    a::Basis { right: v3(v.get("right")), up: v3(v.get("up")), dir: v3(v.get("dir")) }
}
fn segs(v: Option<&Value>) -> Vec<[f64; 4]> {
    jv::arr(v)
        .iter()
        .map(|s| {
            let l = jv::arr(Some(s));
            let g = |i: usize| jv::as_num(l.get(i)).unwrap_or(f64::NAN);
            [g(0), g(1), g(2), g(3)]
        })
        .collect()
}
fn want_of(v: Option<&Value>) -> Vec<String> {
    match v.and_then(Value::as_array) {
        Some(l) => l.iter().map(|x| js_s(x)).collect(),
        None => vec!["point".into(), "circle".into(), "line".into()],
    }
}
fn js_s(x: &Value) -> String {
    x.as_str().unwrap_or("").to_string()
}
fn hits(h: Vec<a::Hit>) -> Value {
    Value::Array(h.iter().map(a::Hit::to_json).collect())
}
fn rings_json(r: &[b::Ring]) -> Value {
    Value::Array(
        r.iter()
            .map(|x| json!({"holes": x.holes.iter().map(|h| h["id"].clone()).collect::<Vec<_>>(), "c": jv::nums(&x.c), "r": jv::num(x.r)}))
            .collect(),
    )
}

#[test]
fn drawing_anchors_match_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let fx = &root["fixtures"];
    let ix = a::anchor_index(Some(&fx["regen"]));
    let mut cands: HashMap<String, a::Candidates> = HashMap::new();
    let mut bad = Vec::new();
    let mut missing = 0usize;
    let cases = jv::arr(root.get("cases"));
    for (n, c) in cases.iter().enumerate() {
        let op = jv::s(c, "op");
        let g = &c["args"];
        let view_dir = |name: &str| -> Option<V3> { fx["views"].get(name).map(|v| v3(v.get("dir"))) };
        let got: Result<Value, String> = match op {
            "anchorIndex" => {
                if g.get("none").is_some() {
                    let x = a::anchor_index(None);
                    Ok(json!({"edges": x.edges.len(), "faces": x.faces.len(), "verts": x.verts.len()}))
                } else {
                    let mut keys: Vec<(String, usize)> = Vec::new();
                    for e in &ix.edges {
                        let k = jv::s(e, "key").to_string();
                        match keys.iter_mut().find(|(kk, _)| *kk == k) {
                            Some((_, n)) => *n += 1,
                            None => keys.push((k, 1)),
                        }
                    }
                    keys.sort_by(|x, y| x.0.cmp(&y.0));
                    let mut verts: Vec<Value> =
                        ix.verts.iter().map(|v| json!({"p": jv::pt3(v.p), "faces": v.faces, "key": v.key})).collect();
                    verts.sort_by_key(|v| {
                        format!("{}{}", jv::s(v, "key"), jv::arr(v.get("p")).iter().map(|n| js_n(n)).collect::<Vec<_>>().join(","))
                    });
                    Ok(
                        json!({"edges": ix.edges.len(), "faces": ix.faces.len(), "keys": keys.iter().map(|(k, n)| json!([k, n])).collect::<Vec<_>>(), "verts": verts}),
                    )
                }
            }
            "canon" => Ok(jv::pt3(a::canon(v3(g.get("d"))))),
            "planeAxes" => {
                let (x, y) = a::plane_axes(v3(g.get("n")));
                Ok(json!([jv::pt3(x), jv::pt3(y)]))
            }
            "circOf" => {
                let e = &fx["regen"]["edges"].get(g["edge"].as_u64().unwrap_or(0) as usize).cloned().unwrap_or_else(|| g.clone());
                let e = if g.get("hostile").is_some() {
                    json!({"type": "circle", "a": [0,0,0], "b": [1,0,0], "at": [2,0,0]})
                } else {
                    e.clone()
                };
                Ok(a::circ_of(&e).map_or(Value::Null, |c| json!({"c": jv::pt3(c.c), "n": jv::pt3(c.n), "r": jv::num(c.r)})))
            }
            "quadrant" => {
                let cc = &g["c"];
                let c = a::Circ { c: v3(cc.get("c")), n: v3(cc.get("n")), r: jv::n(cc, "r") };
                Ok(jv::pt3(a::quadrant(&c, v3(g.get("side")), g.get("view").and_then(Value::as_str).and_then(view_dir))))
            }
            "circlePoly" => {
                let e = &fx["regen"]["edges"][g["edge"].as_u64().unwrap_or(0) as usize];
                match a::circ_of(e) {
                    Some(ci) => Ok(Value::Array(a::circle_poly(e, &ci, 12).iter().map(|p| jv::pt3(*p)).collect())),
                    None => Err("no circle".into()),
                }
            }
            "resolveAnchor" => {
                let vd = g.get("view").and_then(Value::as_str).and_then(view_dir);
                Ok(a::resolve_anchor(&ix, &g["anchor"], vd).unwrap_or(Value::Null))
            }
            "storedPoint" => {
                let vd = g.get("view").and_then(Value::as_str).and_then(view_dir);
                Ok(jv::pt3(a::stored_point(&g["anchor"], vd)))
            }
            "stored" => Ok(a::stored(&g["anchor"])),
            "anchorKey" => Ok(Value::String(a::anchor_key(&g["anchor"]))),
            "axisExtent" => {
                if g.as_object().is_some_and(|o| o.contains_key("none")) {
                    Ok(jv::nums(&a::axis_extent(&ix, "nothing", [0.0; 3], [0.0, 1.0, 0.0])))
                } else {
                    Ok(jv::nums(&a::axis_extent(&ix, "hole.wall", [10.0, 0.0, 5.0], [0.0, 1.0, 0.0])))
                }
            }
            "ringOf" => {
                let mut holes = Vec::new();
                let mut gone = false;
                for h in jv::arr(g.get("holes")) {
                    // the oracle resolved the holes first, except for the cases that name them as they are
                    let r =
                        if g.get("far").is_some() || g.get("twin").is_some() { Some(h.clone()) } else { a::resolve_anchor(&ix, h, None) };
                    match r {
                        Some(x) => holes.push(x),
                        None => gone = true,
                    }
                }
                if gone {
                    Err("hole gone".into())
                } else {
                    Ok(a::ring_of(&holes).map_or(Value::Null, |(o, n, r)| json!({"o": jv::pt3(o), "n": jv::pt3(n), "r": jv::num(r)})))
                }
            }
            "readAnchor" => {
                let x = &g["anchor"];
                if x.as_str() == Some("$undefined") { Ok(Value::Null) } else { Ok(a::read_anchor(x).unwrap_or(Value::Null)) }
            }
            "viewCandidates" => {
                let vn = jv::s(g, "view");
                let cut = g.get("cutAt").and_then(Value::as_f64);
                let cd = a::view_candidates(&ix, &basis(&fx["views"][vn]), cut);
                let key = format!("{vn}{}", cut.map_or(String::new(), |c| format!("@{}", js_n(&json!(c)))));
                let j = cd.to_json();
                cands.insert(key, cd);
                Ok(j)
            }
            "pickAnchor" => {
                let cd = &cands[jv::s(g, "cand")];
                Ok(a::pick_anchor(cd, p2(g.get("uv")), jv::n(g, "tol"), &["point", "circle", "line"]).map_or(Value::Null, |h| h.to_json()))
            }
            "pickAnchors" => {
                let cd = &cands[jv::s(g, "cand")];
                let want = want_of(g.get("want"));
                let w: Vec<&str> = want.iter().map(String::as_str).collect();
                let cov: Option<Box<dyn Fn(V3) -> bool>> = match jv::s(g, "covered") {
                    "low" => Some(Box::new(|p: V3| p[1] < 3.0)),
                    "front" => Some(Box::new(|p: V3| p[2] > 9.0)),
                    _ => None,
                };
                Ok(hits(a::pick_anchors(cd, p2(g.get("uv")), jv::n(g, "tol"), &w, cov.as_deref())))
            }
            "pickCarried" => {
                let cd = &cands[jv::s(g, "cand")];
                Ok(a::pick_carried(cd, p2(g.get("uv")), jv::n(g, "tol"), jv::n(g, "limit")).map_or(Value::Null, |h| h.to_json()))
            }
            "onEdge" => {
                let cd = &cands["front"];
                let hit = a::pick_anchor(cd, p2(g.get("uv")), jv::n(g, "tol"), &["line"]);
                match (g.get("hit"), hit) {
                    (Some(_), _) => Ok(Value::Null),
                    (None, Some(h)) => Ok(a::on_edge(&h).unwrap_or(Value::Null)),
                    (None, None) => Ok(Value::Null),
                }
            }
            "onCircle" => {
                let ring = json!({"k": "c", "faces": ["top", "hole.wall"], "p": [8, 6, 5], "o": [10, 6, 5], "n": [0, 1, 0], "r": 2});
                let r = a::resolve_anchor(&ix, &ring, None).unwrap_or(Value::Null);
                Ok(a::on_circle(&r, &basis(&fx["views"][jv::s(g, "view")]), p2(g.get("uv"))).unwrap_or(Value::Null))
            }
            "uvHolds" => {
                let sg = if g.get("tol").is_some() { segs(g.get("segs")) } else { segs(fx.get("segs")) };
                let tol = if g.get("tol").is_some() { jv::n(g, "tol") } else { 0.05 };
                let uv = if g.get("uv").is_some() { p2(g.get("uv")) } else { [5.0, 0.04] };
                Ok(Value::Bool(a::uv_holds(&sg, uv, tol)))
            }
            "snapUv" => {
                Ok(a::snap_uv(&segs(fx.get("segs")), p2(g.get("uv")), jv::n(g, "tol")).map_or(Value::Null, |p| json!({"uv": jv::pt2(p)})))
            }
            "itemSides" => {
                let q = g.get("item").filter(|x| !x.is_null());
                Ok(Value::Array(a::item_sides(q).iter().map(|s| json!([jv::pt2(s[0]), jv::pt2(s[1])])).collect()))
            }
            "itemPoints" => {
                let q = g.get("item").filter(|x| !x.is_null());
                Ok(Value::Array(a::item_points(q).iter().map(ip).collect()))
            }
            "itemPoint" => Ok(a::item_point(g.get("item"), g["i"].as_u64().unwrap_or(0) as usize).map_or(Value::Null, |p| ip(&p))),
            "drawnLineAt" => {
                let items: Vec<Value> = jv::arr(g.get("items")).to_vec();
                let r = a::drawn_line_at(
                    &items,
                    jv::s(g, "viewId"),
                    &segs(fx.get("segs")),
                    p2(g.get("uv")),
                    jv::n(g, "tol"),
                    g.get("minLen").and_then(Value::as_f64).unwrap_or(0.0),
                );
                Ok(r.map_or(Value::Null, |d| json!({"anchor": d.anchor, "near": jv::pt2(d.near)})))
            }
            "flatPartsOf" => Ok(a::flat_parts_of(g.get("flat").filter(|x| !x.is_null())).to_json()),
            "fcFind" => {
                let parts = a::flat_parts_of(Some(&fx["flat"]));
                if g.get("parts").is_some() {
                    Ok(Value::Null)
                } else {
                    Ok(a::fc_find(&parts, &g["anchor"]).map_or(Value::Null, |c| {
                        let mut o = json!({"c": jv::pt2(c.c), "r": jv::num(c.r)});
                        if c.arc {
                            o["arc"] = true.into();
                            o["a0"] = jv::num(c.a0);
                            o["a1"] = jv::num(c.a1);
                        }
                        o
                    }))
                }
            }
            "fbFind" => {
                let parts = a::flat_parts_of(Some(&fx["flat"]));
                Ok(a::fb_find(&parts, &g["anchor"]).map_or(Value::Null, |f| {
                    let mut o = json!({"a": jv::pt2(f.a), "b": jv::pt2(f.b)});
                    if let Some(n) = &f.no {
                        o["no"] = n.clone();
                    }
                    o
                }))
            }
            "pickFlat" => {
                let parts = a::flat_parts_of(Some(&fx["flat"]));
                let items: Vec<Value> = jv::arr(fx.get("items")).to_vec();
                let want = want_of(g.get("want"));
                let w: Vec<&str> = want.iter().map(String::as_str).collect();
                Ok(a::pick_flat(&parts, &segs(fx.get("segs")), &items, "front", p2(g.get("uv")), jv::n(g, "tol"), &w)
                    .unwrap_or(Value::Null))
            }
            "findRings" => Ok(rings_json(&b::find_rings(jv::arr(g.get("holes"))))),
            "findRingsPlain" => {
                Ok(Value::Array(b::find_rings(jv::arr(g.get("holes"))).iter().map(|r| Value::Bool(b::plain_ring(r))).collect()))
            }
            "fitCircle" | "onOneCircle" => {
                let pts: Vec<[f64; 2]> = jv::arr(g.get("pts")).iter().map(|p| p2(Some(p))).collect();
                let r = if op == "fitCircle" {
                    b::fit_circle(&pts)
                } else {
                    b::on_one_circle(&pts, g.get("tol").and_then(Value::as_f64).unwrap_or(b::RING_TOL))
                };
                Ok(r.map_or(Value::Null, |c| json!({"c": jv::pt2(c.c), "r": jv::num(c.r)})))
            }
            "consts" => Ok(json!({"RING_TOL": b::RING_TOL, "MAX_RING": b::MAX_RING})),
            other => Err(format!("unknown op {other}")),
        };
        compare(n, op, &c["out"], got, &mut bad, &mut missing);
    }
    assert!(
        bad.is_empty(),
        "{} of {} cases differ:\n{}",
        bad.len(),
        cases.len(),
        bad.iter().take(25).cloned().collect::<Vec<_>>().join("\n")
    );
}

fn ip(p: &a::ItemPoint) -> Value {
    let mut o = json!({"i": p.i, "uv": jv::pt2(p.uv)});
    if let Some(r) = p.r {
        o["r"] = jv::num(r);
    }
    o
}
fn js_n(n: &Value) -> String {
    cc_part::js::num_str(n.as_f64().unwrap_or(f64::NAN))
}
