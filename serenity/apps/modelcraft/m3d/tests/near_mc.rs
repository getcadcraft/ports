//! JS-oracle tests for `cc_m3d::near_mc` (near-mc.js at modelcraft-v0.16.0, Node, on a real `Model`): `triDist` on 48
//! triangle pairs (random, touching, crossing, identical, degenerate, parallel, shared edge), and `nearObjects` on a model
//! of eight placed shapes (one hidden, one empty group, one component with three inside it, a missing id) for 17 requests:
//! distances 0, 0.01, 0.5, 3, 100, -1, NaN and Infinity, the chosen one inside another, a level path and a bad level path.
//! Oracle: `node near.mjs > data/near_mc_oracle.json` (run in the sandbox).

mod m4common;
use cc_m3d::Model;
use cc_m3d::beginner::build_shape;
use cc_m3d::model::place;
use cc_m3d::near_mc::*;
use cc_m3d::vec::{IDENT, mmul, translation};
use m4common::{oracle, same};
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/near_mc_oracle.json");

fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn nums(v: &Value) -> Vec<f64> {
    list(v).iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect()
}
fn nn(x: f64) -> Value {
    if x.is_finite() { json!(x) } else { json!("NaN") }
}
fn sc(s: f64) -> cc_m3d::vec::M4 {
    [s, 0.0, 0.0, 0.0, 0.0, s, 0.0, 0.0, 0.0, 0.0, s, 0.0, 0.0, 0.0, 0.0, 1.0]
}

#[test]
fn triangle_distances() {
    let o = oracle(ORACLE);
    for r in list(&o["tri"]) {
        let t = tri_dist(&nums(&r[0]), &nums(&r[1]));
        let got = json!({"d": nn(t.d), "pa": t.pa.iter().map(|x| nn(*x)).collect::<Vec<_>>(), "pb": t.pb.iter().map(|x| nn(*x)).collect::<Vec<_>>(), "hit": t.hit});
        same(&got, &r[2], &format!("triDist {} {}", r[0], r[1]));
    }
}

fn model() -> (Model, Value) {
    let mut m = Model::new();
    let mut ids = serde_json::Map::new();
    m.change("s", |m| {
        let put = |m: &mut Model, k: &str, shape: &str, pos: [f64; 3], s: f64, into: &str| -> cc_m3d::Res<f64> {
            let d = build_shape(m, shape, k)?;
            let def = m.def_mut(into).ok_or(cc_m3d::Error::Type)?;
            Ok(place(def, &d, &mmul(&translation(pos), &sc(s))))
        };
        let mut rec = |k: &str, v: f64| ids.insert(k.into(), json!(v));
        rec("a", put(m, "a", "box", [0.0, 0.0, 0.0], 10.0, "root")?);
        rec("b", put(m, "b", "box", [3.0, 0.0, 0.0], 10.0, "root")?);
        rec("c", put(m, "c", "sphere", [3.0, 0.5, 0.0], 5.0, "root")?);
        let d = put(m, "d", "cylinder", [-4.0, 0.0, 0.0], 8.0, "root")?;
        rec("d", d);
        rec("e", put(m, "e", "box", [0.2, 0.2, 0.2], 2.0, "root")?);
        let f = put(m, "f", "cone", [0.0, 4.0, 0.0], 10.0, "root")?;
        rec("f", f);
        rec("g", put(m, "g", "box", [30.0, 30.0, 30.0], 10.0, "root")?);
        let h = put(m, "h", "box", [0.0, -2.0, 0.0], 10.0, "root")?;
        rec("h", h);
        let root = m.def_mut("root").ok_or(cc_m3d::Error::Type)?;
        if let Some(i) = root.insts.get_mut(h) {
            i.hidden = true;
        }
        if let Some(i) = root.insts.get_mut(f) {
            i.name = Some("Zed".into());
        }
        if let Some(i) = root.insts.get_mut(d) {
            i.name = Some("Alpha".into());
        }
        let e = m.new_def("group", Some("Empty"));
        let root = m.def_mut("root").ok_or(cc_m3d::Error::Type)?;
        rec("empty", place(root, &e, &IDENT));
        let g = m.new_def("component", Some("Inner"));
        let root = m.def_mut("root").ok_or(cc_m3d::Error::Type)?;
        rec("inner", place(root, &g, &IDENT));
        rec("in1", put(m, "in1", "box", [0.0, 0.0, 0.0], 2.0, &g)?);
        rec("in2", put(m, "in2", "box", [0.5, 0.0, 0.0], 2.0, &g)?);
        rec("in3", put(m, "in3", "box", [5.0, 0.0, 0.0], 2.0, &g)?);
        Ok(())
    })
    .expect("model");
    (m, Value::Object(ids))
}

#[test]
fn near_objects_oracle() {
    let o = oracle(ORACLE);
    let (m, ids) = model();
    for k in ["a", "b", "c", "d", "e", "f", "g", "h", "empty", "inner"] {
        same(&ids[k], &o["ids"][k], &format!("id {k}"));
    }
    for r in list(&o["near"]) {
        let dist = match &r[1] {
            Value::String(s) if s == "Inf" => f64::INFINITY,
            Value::String(_) => f64::NAN,
            x => x.as_f64().unwrap_or(f64::NAN),
        };
        let got = match near_objects(&m, r[0].as_f64().unwrap_or(f64::NAN), dist, &nums(&r[2])) {
            Ok(n) => {
                json!({"rows": n.rows.iter().map(|w| json!({"id": w.id, "name": w.name, "distance": nn(w.distance), "pointA": w.point_a.to_vec(), "pointB": w.point_b.to_vec(), "touching": w.touching})).collect::<Vec<_>>(),
                "checked": n.checked, "skipped": n.skipped, "found": n.found})
            }
            Err(_) => json!({"error": "refused"}),
        };
        let want = if r[3].get("error").is_some() { json!({"error": "refused"}) } else { r[3].clone() };
        same(&got, &want, &format!("nearObjects {} {} {}", r[0], r[1], r[2]));
    }
}
