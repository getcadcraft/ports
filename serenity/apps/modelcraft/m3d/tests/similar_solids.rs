//! JS-oracle tests for `cc_m3d::similar_solids` and `cc_m3d::game_set_names` (similar-solids.js,
//! game-set-names.js at modelcraft-v0.16.0, Node): measures of nine shapes (one hostile each), alike on ten
//! tolerances, findAlike/findBySize, scaleKey, Jacobi eigenvalues, the measurer cache, set members on seven name
//! lists (one with non-ASCII names), isPartOf and leaveOutMember.
//! Oracle: `node similar.mjs > data/similar_solids_oracle.json` (run in the sandbox).

mod m4common;
use cc_m3d::Model;
use cc_m3d::def::Inst;
use cc_m3d::game_set_names::*;
use cc_m3d::model::place;
use cc_m3d::similar_solids::*;
use m4common::{oracle, same};
use serde_json::{Value, json};
use std::collections::HashSet;

const ORACLE: &str = include_str!("data/similar_solids_oracle.json");

fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn tris_of(v: &Value) -> Vec<Tri> {
    let p = |q: &Value| [q[0].as_f64().unwrap_or(0.0), q[1].as_f64().unwrap_or(0.0), q[2].as_f64().unwrap_or(0.0)];
    list(v).iter().map(|t| [p(&t[0]), p(&t[1]), p(&t[2])]).collect()
}
fn mj(m: &Option<Measure>) -> Value {
    m.as_ref().map_or(
        Value::Null,
        |m| json!({"volume": m.volume, "area": m.area, "sizes": m.sizes.to_vec(), "box": m.bbox.to_vec(), "longest": m.longest}),
    )
}
fn from_json(v: &Value) -> Option<Measure> {
    if v.is_null() {
        return None;
    }
    let a = |k: &str| -> [f64; 3] {
        let x = &v[k];
        [x[0].as_f64().unwrap_or(0.0), x[1].as_f64().unwrap_or(0.0), x[2].as_f64().unwrap_or(0.0)]
    };
    Some(Measure {
        volume: v["volume"].as_f64()?,
        area: v["area"].as_f64()?,
        sizes: a("sizes"),
        bbox: a("box"),
        longest: v["longest"].as_f64()?,
    })
}

#[test]
fn measures_and_search() {
    let o = oracle(ORACLE);
    let mut by_name = std::collections::HashMap::new();
    for (k, r) in o["measure"].as_object().cloned().unwrap_or_default() {
        let m = measure_tris(&tris_of(&r[0]));
        same(&mj(&m), &r[1], &format!("measure {k}"));
        by_name.insert(k, m);
    }
    for r in list(&o["alike"]) {
        let tol = r[2].as_f64().unwrap_or(f64::NAN);
        let (a, b) = (by_name.get(r[0].as_str().unwrap_or("")), by_name.get(r[1].as_str().unwrap_or("")));
        assert_eq!(json!(alike(a.and_then(|x| x.as_ref()), b.and_then(|x| x.as_ref()), tol)), r[3], "alike {r}");
    }
    let items: Vec<Item> =
        list(&o["find"]["items"]).iter().map(|x| Item { id: x[0].as_f64().unwrap_or(0.0), m: from_json(&x[1]) }).collect();
    let al = &o["find"]["alike"];
    for (n, i) in [1usize, 5, 6].iter().enumerate() {
        same(&json!(find_alike(&items[*i - 1..*i], &items, 0.0)), &al[0][n], "findAlike seed");
    }
    same(&json!(find_alike(&items[..1], &items, 60.0)), &al[1], "findAlike 60");
    same(&json!(find_alike(&[], &items, 10.0)), &al[2], "findAlike none");
    let sz = &o["find"]["size"];
    same(&json!(find_by_size(&items, "volume", None, None)), &sz[0], "size 0");
    same(&json!(find_by_size(&items, "longest", Some(2.0), None)), &sz[1], "size 1");
    same(&json!(find_by_size(&items, "volume", Some(0.5), Some(8.0))), &sz[2], "size 2");
    same(&json!(find_by_size(&items, "volume", None, Some(1.0))), &sz[3], "size 3");
    same(&json!(find_by_size(&items, "volume", None, None)), &sz[4], "size 4");
    for r in list(&o["key"]) {
        let m: Vec<f64> = list(&r[1]).iter().map(|x| x.as_f64().unwrap_or(0.0)).collect();
        let mut a = [0.0; 16];
        a.copy_from_slice(&m);
        assert_eq!(scale_key(r[0].as_str().unwrap_or(""), &a), r[2].as_str().unwrap_or(""));
    }
    for r in list(&o["eig"]) {
        let m: Vec<Vec<f64>> = list(&r[0]).iter().map(|row| list(row).iter().map(|x| x.as_f64().unwrap_or(0.0)).collect()).collect();
        let e = eigen_sym3([[m[0][0], m[0][1], m[0][2]], [m[1][0], m[1][1], m[1][2]], [m[2][0], m[2][1], m[2][2]]]);
        same(&json!(e.to_vec()), &r[1], "eigen");
    }
    let find = |k: &str| tris_of(&o["measure"][k][0]);
    let mut r = Measurer::new();
    let a = r.measure("k", || find("cube"));
    let b = r.measure("k", || find("big"));
    let mut c_own = None;
    let c = r.with_box("z", &mut c_own, || find("slab"));
    let mut d_own = None;
    let d = r.with_box("flat", &mut d_own, || find("flat"));
    same(&json!({"a": mj(&a), "b": mj(&b), "c": mj(&c), "d": mj(&d), "calls": r.calls}), &o["meas"], "measurer");
}

fn named(names: &[Value]) -> (Model, Vec<f64>) {
    let mut m = Model::new();
    let mut ids = Vec::new();
    m.change("x", |m| {
        let gid = m.new_def("group", Some("G"));
        let root = m.defs.get_mut("root").ok_or(cc_m3d::Error::Type)?;
        for (i, n) in names.iter().enumerate() {
            let id = place(root, &gid, &[1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, i as f64, 0.0, 0.0, 1.0]);
            if let (Some(s), Some(inst)) = (n.as_str(), root.insts.get_mut(id)) {
                inst.name = Some(s.to_string());
            }
            ids.push(id);
        }
        Ok(())
    })
    .expect("build");
    (m, ids)
}

#[test]
fn game_sets() {
    let o = oracle(ORACLE);
    for r in list(&o["names"]) {
        let names = list(&r[0]);
        let (m, ids) = named(&names);
        let root = m.defs.get("root").expect("root");
        same(&json!(set_members(&m, root)), &r[1], &format!("members {}", r[0]));
        assert_eq!(json!(has_game_set(&m)), r[2]);
        let got: Vec<Value> = ids.iter().filter_map(|id| root.insts.get(*id)).map(|i| json!(name_of_placement(&m, i))).collect();
        assert_eq!(Value::Array(got), r[3]);
    }
    for r in list(&o["isPart"]) {
        assert_eq!(json!(is_part_of(r[0].as_str().unwrap_or(""), r[1].as_str().unwrap_or(""))), r[2], "isPartOf {r}");
    }
    for r in list(&o["leave"]) {
        let mut inst = Inst::new("d".to_string(), cc_m3d::vec::ident());
        inst.tag = r[0]["tag"].as_str().map(str::to_string);
        let off: HashSet<String> = list(&r[2]).iter().filter_map(|x| x.as_str().map(str::to_string)).collect();
        assert_eq!(json!(leave_out_member(&inst, r[1].as_bool(), &off)), r[3], "leave {r}");
    }
}
