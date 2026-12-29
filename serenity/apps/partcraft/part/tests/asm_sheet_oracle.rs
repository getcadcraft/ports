//! asm-sheet.js (0.17.0) against the JS: the scene, which part is seen where, balloons, chain lines, fastener parts.
//!   node tests/asm_sheet_oracle.mjs <app dir> tests/data/asm_sheet_oracle.json

mod fp19b;

use cc_part::asm_sheet as S;
use cc_part::jv;
use cc_part::vec::{M4, V3};
use fp19b::replay;
use serde_json::Value;
use std::collections::{HashMap, HashSet};

const DATA: &str = include_str!("data/asm_sheet_oracle.json");

fn nums(v: Option<&Value>) -> Vec<f64> {
    jv::arr(v).iter().map(|x| jv::as_num(Some(x)).unwrap_or(f64::NAN)).collect()
}
fn v3(v: Option<&Value>) -> V3 {
    let a = nums(v);
    [0, 1, 2].map(|k| a.get(k).copied().unwrap_or(f64::NAN))
}
fn m4(v: Option<&Value>) -> M4 {
    let a = nums(v);
    let mut o = [f64::NAN; 16];
    for (k, x) in a.iter().take(16).enumerate() {
        o[k] = *x;
    }
    o
}
fn box_mesh(b: &[f64]) -> (Vec<f64>, Vec<u32>) {
    let g = |i: usize| b.get(i).copied().unwrap_or(f64::NAN);
    let (x0, y0, z0, x1, y1, z1) = (g(0), g(1), g(2), g(3), g(4), g(5));
    (
        vec![x0, y0, z0, x1, y0, z0, x1, y1, z0, x0, y1, z0, x0, y0, z1, x1, y0, z1, x1, y1, z1, x0, y1, z1],
        vec![0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 1, 5, 0, 5, 4, 3, 7, 6, 3, 6, 2, 0, 4, 7, 0, 7, 3, 1, 2, 6, 1, 6, 5],
    )
}
fn mesh_of_def(d: &Value) -> (Vec<f64>, Vec<u32>) {
    if let Some(b) = d.get("box") {
        return box_mesh(&nums(Some(b)));
    }
    if let Some(t) = d.get("tris") {
        let mut p = Vec::new();
        for tri in jv::arr(Some(t)) {
            for pt in jv::arr(Some(tri)) {
                p.extend(nums(Some(pt)));
            }
        }
        let n = u32::try_from(jv::arr(Some(t)).len() * 3).unwrap_or(0);
        return (p, (0..n).collect());
    }
    (vec![], vec![])
}
fn build(def: &Value) -> S::Scene {
    let parts: HashMap<String, (Vec<f64>, Vec<u32>)> = def
        .get("parts")
        .and_then(Value::as_object)
        .map(|o| o.iter().map(|(k, v)| (k.clone(), mesh_of_def(v))).collect())
        .unwrap_or_default();
    let insts: Vec<S::Inst> = jv::arr(def.get("instances"))
        .iter()
        .map(|p| {
            let a = jv::arr(Some(p));
            S::Inst { id: cc_part::js::str_of(a.first()), part: cc_part::js::str_of(a.get(1)) }
        })
        .collect();
    let places = |v: Option<&Value>| -> HashMap<String, M4> {
        v.and_then(Value::as_object).map(|o| o.iter().map(|(k, x)| (k.clone(), m4(Some(x)))).collect()).unwrap_or_default()
    };
    let world = places(def.get("world"));
    let shown = def.get("shown").filter(|s| !s.is_null()).map(|s| places(Some(s)));
    S::Scene::new(&insts, &parts, &world, shown.as_ref())
}
fn digest(p: &[f64]) -> Value {
    let (mut s, mut w) = (0.0, 0.0);
    for (i, x) in p.iter().enumerate() {
        s += x;
        w += x * (1 + (i % 7)) as f64;
    }
    jv::obj(vec![("n", jv::unum(p.len())), ("sum", jv::num(s)), ("wsum", jv::num(w))])
}
fn digest_u(p: &[u32]) -> Value {
    digest(&p.iter().map(|x| f64::from(*x)).collect::<Vec<_>>())
}

fn view_named(name: &str) -> Value {
    let (r, u, d): (V3, V3, V3) = match name {
        "front" => ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]),
        "top" => ([1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]),
        "right" => ([0.0, 0.0, -1.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]),
        _ => (
            [0.7071067811865476, 0.0, -0.7071067811865476],
            [-0.40824829046386296, 0.8164965809277261, -0.40824829046386296],
            [0.5773502691896258, 0.5773502691896258, 0.5773502691896258],
        ),
    };
    serde_json::json!({"id": name, "basis": {"right": r, "up": u, "dir": d}})
}
fn view_of(v: &Value) -> Value {
    match v.as_str() {
        Some(n) => view_named(n),
        None => v.clone(),
    }
}
/// Run `f` with the map the oracle's `mkMap` builds from a view definition.
fn with_map<R>(v: &Value, f: impl FnOnce(&S::MapView) -> R) -> R {
    let basis = v.get("basis").filter(|b| b.is_object()).map(|b| [v3(b.get("right")), v3(b.get("up")), v3(b.get("dir"))]);
    let num = |k: &str, d: f64| jv::as_num(v.get(k)).unwrap_or(d);
    let (s, ox, oy) = (num("s", 1.0), num("ox", 30.0), num("oy", 90.0));
    let rect = v.get("hiddenRect").filter(|r| !r.is_null()).map(|r| nums(Some(r)));
    let hidden_fn = move |u: f64, w: f64| rect.as_ref().is_some_and(|r| u >= r[0] && w >= r[1] && u <= r[2] && w <= r[3]);
    let to_sheet = move |u: f64, w: f64| [ox + u * s, oy - w * s];
    let model = move |p: V3| {
        let b = basis.unwrap_or([[f64::NAN; 3]; 3]);
        to_sheet(p[0] * b[0][0] + p[1] * b[0][1] + p[2] * b[0][2], p[0] * b[1][0] + p[1] * b[1][1] + p[2] * b[1][2])
    };
    let has_hidden = v.get("hiddenRect").is_some_and(|r| !r.is_null());
    let body_hide: Option<HashSet<String>> =
        v.get("bodyHide").filter(|b| !b.is_null()).map(|b| jv::arr(Some(b)).iter().map(|x| cc_part::js::str_of(Some(x))).collect());
    let map = S::MapView {
        id: jv::s(v, "id").to_string(),
        basis,
        unfold: jv::truthy(v.get("unfold")),
        kind: v.get("kind").and_then(Value::as_str).unwrap_or("").to_string(),
        body_hide,
        hidden: if has_hidden { Some(&hidden_fn) } else { None },
        model_to_sheet: &model,
        to_sheet: &to_sheet,
        x: num("x", 20.0),
        y: num("y", 20.0),
        w: num("w", 100.0),
        h: num("h", 80.0),
    };
    f(&map)
}
fn hit_out(h: Option<S::Hit>) -> Value {
    h.map_or(Value::Null, |h| jv::obj(vec![("inst", h.inst.into()), ("point", jv::pt3(h.point)), ("uv", jv::nums(&h.uv))]))
}

#[test]
fn asm_sheet_matches_js() {
    let cases: Vec<Value> = serde_json::from_str(DATA).unwrap_or_default();
    let mut scenes: HashMap<String, S::Scene> = HashMap::new();
    for c in &cases {
        if jv::s(c, "fn") == "scene" {
            if let Some(i) = c.get("input") {
                scenes.insert(jv::s(i, "name").to_string(), build(i.get("def").unwrap_or(&Value::Null)));
            }
        }
    }
    let scene = |i: &Value| scenes.get(jv::s(i, "scene"));
    let (seen, bad) = replay(DATA, &|f, i| {
        Some(match f {
            "scene" => {
                let s = scenes.get(jv::s(i, "name"))?;
                let pieces = |m: &S::SceneMesh| {
                    Value::Array(
                        m.pieces
                            .iter()
                            .map(|p| {
                                jv::obj(vec![
                                    ("part", p.part.clone().into()),
                                    ("inst", p.inst.clone().into()),
                                    ("pos", digest(&p.positions)),
                                    ("idx", digest_u(&p.indices)),
                                ])
                            })
                            .collect(),
                    )
                };
                jv::obj(vec![
                    ("instances", Value::Array(s.instances.iter().map(|x| Value::String(x.id.clone())).collect())),
                    ("moved", s.moved.into()),
                    ("bbox", jv::obj(vec![("min", jv::pt3(s.bbox.min)), ("max", jv::pt3(s.bbox.max))])),
                    ("mesh", jv::obj(vec![("pos", digest(&s.mesh.positions)), ("idx", digest_u(&s.mesh.indices))])),
                    (
                        "shownMesh",
                        s.shown_mesh
                            .as_ref()
                            .map_or(Value::Null, |m| jv::obj(vec![("pos", digest(&m.positions)), ("idx", digest_u(&m.indices))])),
                    ),
                    ("pieces", pieces(&s.mesh)),
                    ("fasteners", Value::Array(vec![])),
                ])
            }
            "canBalloon" => with_map(&view_of(i.get("view")?), |m| S::can_balloon(m).into()),
            "hitInstance" => {
                let s = scene(i)?;
                let reach = jv::as_num(i.get("reach")).unwrap_or(0.0);
                let uv = nums(i.get("uv"));
                with_map(&view_of(i.get("view")?), |m| hit_out(S::hit_instance(s, m, [uv[0], uv[1]], reach)))
            }
            "localPoint" => {
                let s = scene(i)?;
                S::local_point(s, jv::s(i, "viewId"), jv::s(i, "inst"), v3(i.get("point"))).map_or(Value::Null, |p| jv::pt3(p))
            }
            "trailSegs" => {
                let trails: Vec<Vec<V3>> =
                    jv::arr(i.get("trails")).iter().map(|t| jv::arr(Some(t)).iter().map(|p| v3(Some(p))).collect()).collect();
                with_map(&view_named(jv::s(i, "view")), |m| Value::Array(S::trail_segs(m, &trails).iter().map(|s| jv::nums(s)).collect()))
            }
            "fastenerParts" => {
                let asm = serde_json::json!({"parts": i.get("parts").cloned().unwrap_or(Value::Null)});
                jv::strs(&S::fastener_parts(&asm))
            }
            "autoBalloons" => {
                let s = scene(i)?;
                let bom: Vec<(String, String)> = jv::arr(i.get("bom"))
                    .iter()
                    .map(|r| {
                        let a = jv::arr(Some(r));
                        (cc_part::js::str_of(a.first()), cc_part::js::str_of(a.get(1)))
                    })
                    .collect();
                let listed: Option<HashSet<String>> =
                    i.get("listed").map(|l| jv::arr(Some(l)).iter().map(|x| cc_part::js::str_of(Some(x))).collect());
                let key_map: HashMap<String, String> = jv::arr(i.get("keyBy"))
                    .iter()
                    .map(|r| {
                        let a = jv::arr(Some(r));
                        (cc_part::js::str_of(a.first()), cc_part::js::str_of(a.get(1)))
                    })
                    .collect();
                let key_fn = |id: &str| key_map.get(id).cloned();
                let info = S::BalloonInfo { bom, listed, key_of: if i.get("keyBy").is_some() { Some(&key_fn) } else { None } };
                let sheet = S::SheetLite { w: jv::n(i, "sheetW"), h: jv::n(i, "sheetH"), items: jv::arr(i.get("sheetItems")).to_vec() };
                let items = jv::arr(i.get("items")).to_vec();
                let view_id = jv::s(i, "view");
                let r = if i.get("missingMap").is_some() {
                    S::auto_balloons(s, &info, &items, &sheet, None, view_id)
                } else {
                    with_map(i.get("viewDef")?, |m| S::auto_balloons(s, &info, &items, &sheet, Some(m), view_id))
                };
                let made = Value::Array(
                    r.made
                        .iter()
                        .map(|b| {
                            jv::obj(vec![
                                ("kind", "balloon".into()),
                                ("view", b.view.clone().into()),
                                ("inst", b.inst.clone().into()),
                                ("p", jv::pt3(b.p)),
                                ("at", jv::nums(&b.at)),
                                ("off", jv::nums(&b.off)),
                            ])
                        })
                        .collect(),
                );
                let mut keys = vec!["made", "hidden", "already"];
                if r.wrong_view {
                    keys.push("wrongView");
                }
                jv::obj(vec![
                    ("made", made),
                    ("hidden", jv::strs(&r.hidden)),
                    ("already", jv::unum(r.already)),
                    ("wrongView", r.wrong_view.into()),
                    ("keys", jv::strs(&keys)),
                ])
            }
            _ => return None,
        })
    });
    assert!(bad.is_empty(), "{} of {seen} mismatches:\n{}", bad.len(), bad.iter().take(30).cloned().collect::<Vec<_>>().join("\n"));
    assert!(seen > 1100);
}
