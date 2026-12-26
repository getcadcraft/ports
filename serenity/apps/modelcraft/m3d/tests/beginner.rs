//! JS-oracle tests for `cc_m3d::beginner` (beginner.js at modelcraft-v0.16.0, Node, on real `Model`s): every shape
//! (and the two refusals), then 31 operations on a scene of six placed shapes: isHole, solidsAndHoles, placementBox,
//! setHole (on, off, round trip), align (eight option sets), distribute, stack, beside, mirrorAcross, dropToGround.
//! The model after each operation (placement matrices and colours, definitions' starters and face colours) is compared.
//! Oracle: `node beginner.mjs > data/beginner_oracle.json` (run in the sandbox).

mod m4common;
use cc_m3d::Model;
use cc_m3d::beginner::*;
use cc_m3d::model::place;
use cc_m3d::vec::{mmul, translation};
use m4common::{oracle, same};
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/beginner_oracle.json");

fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn dstate(d: &cc_m3d::Def) -> Value {
    let (mut s, mut w, mut k) = ([0.0f64; 3], 0.0f64, 0.0f64);
    for p in d.verts.values() {
        for i in 0..3 {
            s[i] += p[i];
        }
        k += 1.0;
        w += k * (p[0] + 2.0 * p[1] + 3.0 * p[2]);
    }
    let mut cols = serde_json::Map::new();
    for f in d.faces.values() {
        let c = f.color.clone().unwrap_or_else(|| "none".into());
        let n = cols.get(&c).and_then(Value::as_f64).unwrap_or(0.0);
        cols.insert(c, json!(n + 1.0));
    }
    json!({"name": d.name, "kind": d.kind, "starter": d.starter, "nv": d.verts.len(), "nf": d.faces.len(), "ne": d.edges.len(),
        "soft": d.edges.values().filter(|e| e.soft).count(), "s": s.to_vec(), "w": w, "cols": cols, "mesh": d.mesh.is_some()})
}
fn scene() -> (Model, Vec<f64>) {
    let mut m = Model::new();
    let mut ids = Vec::new();
    m.change("s", |m| {
        for (k, shape, pos, sc) in [
            ("a", "box", [0.0, 0.0, 0.5], 1.0),
            ("b", "cylinder", [0.1, 0.05, 0.0], 2.0),
            ("c", "cone", [0.3, -0.02, 0.2], 1.0),
            ("d", "sphere", [0.25, 0.2, -0.1], 3.0),
            ("e", "roof", [-0.2, 0.1, 0.05], 1.5),
            ("f", "hole-box", [0.05, 0.3, 0.0], 1.0),
        ] {
            let d = build_shape(m, shape, k)?;
            let mat = mmul(&translation(pos), &[sc, 0.0, 0.0, 0.0, 0.0, sc, 0.0, 0.0, 0.0, 0.0, sc, 0.0, 0.0, 0.0, 0.0, 1.0]);
            ids.push(place(m.defs.get_mut("root").ok_or(cc_m3d::Error::Type)?, &d, &mat));
        }
        Ok(())
    })
    .expect("scene");
    (m, ids)
}
fn bbj(b: &Option<cc_m3d::vec::BBox>) -> Value {
    b.as_ref().map_or(Value::Null, |b| json!({"min": b.min.to_vec(), "max": b.max.to_vec()}))
}
fn insts(m: &Model) -> Value {
    json!(
        m.defs
            .get("root")
            .map(|r| r.insts.iter().map(|(id, i)| json!([id, i.m.to_vec(), i.color])).collect::<Vec<_>>())
            .unwrap_or_default()
    )
}
fn defs_starter(m: &Model) -> Value {
    json!(
        m.defs
            .values()
            .map(|d| {
                let mut cols: Vec<String> = Vec::new();
                for f in d.faces.values() {
                    let c = f.color.clone().unwrap_or_default();
                    if !cols.contains(&c) {
                        cols.push(c);
                    }
                }
                json!([d.name, d.starter, cols])
            })
            .collect::<Vec<_>>()
    )
}
fn sels(v: &[cc_m3d::ops::Sel]) -> Value {
    json!(v.iter().map(|s| json!({"t": s.t, "id": s.id})).collect::<Vec<_>>())
}
fn ids_of(v: &Value) -> Vec<f64> {
    v.as_array().map(|a| a.iter().filter_map(Value::as_f64).collect()).unwrap_or_default()
}

#[test]
fn shapes() {
    let o = oracle(ORACLE);
    for r in list(&o["shapes"]) {
        let id = r[0].as_str().unwrap_or("");
        let mut m = Model::new();
        let got = match m.change("x", |m| build_shape(m, id, "N")) {
            Ok(did) => dstate(m.defs.get(&did).expect("def")),
            Err(e) => json!({"error": match e { cc_m3d::Error::Msg(s) => s, _ => String::new() }}),
        };
        same(&got, &r[1], &format!("shape {id}"));
    }
}

#[test]
fn operations() {
    let o = oracle(ORACLE);
    let ops = list(&o["ops"]);
    assert_eq!(ops.len(), 31);
    for r in ops {
        let name = r[0].as_str().unwrap_or("").to_string();
        let (mut m, ids) = scene();
        let mut all = ids.clone();
        let (a, b, c, f) = (ids[0], ids[1], ids[2], ids[5]);
        let val: Value = match name.split(' ').next().unwrap_or("") {
            "isHole" => json!(all.iter().map(|i| is_hole(&m, "root", *i)).collect::<Vec<_>>()),
            "solidsAndHoles" => {
                all.push(9999.0);
                let (s, h) = solids_and_holes(&m, "root", &all);
                json!({"solids": s, "holes": h})
            }
            "placementBox" => {
                all.push(9999.0);
                json!(all.iter().map(|i| bbj(&placement_box(&m, "root", *i))).collect::<Vec<_>>())
            }
            "setHoleOn" => json!(m.change("h", |m| set_hole(m, "root", &[a, b, f, 9999.0], true)).expect("h")),
            "setHoleOff" => json!(m.change("h", |m| set_hole(m, "root", &[f, a], false)).expect("h")),
            "setHoleRoundtrip" => {
                let x = m.change("h", |m| set_hole(m, "root", &all, true)).expect("h");
                let y = m.change("h", |m| set_hole(m, "root", &all, false)).expect("h");
                json!([x, y])
            }
            "align" => {
                let rest: Vec<&str> = name.splitn(4, ' ').collect();
                let axis: usize = rest[1].parse().unwrap_or(0);
                let opts: Value = serde_json::from_str(rest[3]).unwrap_or(Value::Null);
                let anchor = match opts["anchor"].as_str() {
                    Some("b") => Some(b),
                    Some("c") => Some(c),
                    Some(_) => Some(777.0),
                    None => None,
                };
                let centres = opts["centres"].as_bool().unwrap_or(false);
                json!(m.change("a", |m| Ok(align(m, "root", &all, axis, rest[2], anchor, centres))).expect("a"))
            }
            "alignOne" => json!(m.change("a", |m| Ok(align(m, "root", &[a], 0, "min", None, false))).expect("a")),
            "distribute" => json!(m.change("a", |m| Ok(distribute(m, "root", &all, name[11..].parse().unwrap_or(0)))).expect("a")),
            "distribute2" => json!(m.change("a", |m| Ok(distribute(m, "root", &[a, b], 0))).expect("a")),
            "stack" => json!(m.change("a", |m| Ok(stack(m, "root", &all, a, &name[6..]))).expect("a")),
            "stackNoAnchor" => json!(m.change("a", |m| Ok(stack(m, "root", &all, 4242.0, "keep"))).expect("a")),
            "beside" => {
                let p: Vec<&str> = name.split(' ').collect();
                let (axis, side, gap): (usize, f64, f64) =
                    (p[1].parse().unwrap_or(0), p[2].parse().unwrap_or(1.0), p[3].parse().unwrap_or(0.0));
                json!(m.change("a", |m| Ok(beside(m, "root", &all, c, axis, side, gap))).expect("a"))
            }
            "mirror" => {
                let p: Vec<&str> = name.split(' ').collect();
                let (axis, copy): (usize, bool) = (p[1].parse().unwrap_or(0), p[2] == "true");
                let s = m.change("a", |m| Ok(mirror_across(m, "root", &all, axis, b, copy))).expect("a");
                sels(&s)
            }
            "mirrorBad" => {
                let s = m
                    .change("a", |m| Ok((mirror_across(m, "root", &[a], 0, a, false), mirror_across(m, "root", &[a, b], 0, 4242.0, false))))
                    .expect("a");
                json!([sels(&s.0), sels(&s.1)])
            }
            "drop" => {
                all.push(9999.0);
                json!(m.change("a", |m| Ok(drop_to_ground(m, "root", &all))).expect("a"))
            }
            other => panic!("unknown op {other}"),
        };
        let want = &r[1];
        same(&val, &want["val"], &format!("{name} value"));
        same(&insts(&m), &want["inst"], &format!("{name} placements"));
        same(&defs_starter(&m), &want["defs"], &format!("{name} defs"));
        let _ = ids_of(&Value::Null);
    }
}
