//! JS-oracle tests for `cc_m3d::group_mods` (group-mods.js at modelcraft-v0.16.0, Node, on real `Model`s): cleanGroupOps
//! and cleanGroup on 20 stacks (junk entries, too many copies, collapse, NaN, 40 items), groupMatrices with and without
//! a box, copyCount, radialStep, wholeTurn, copyArray on 15 Move/Rotate copies, and modifierDef / setModifiers / canModify /
//! stackBox on a model. The JS refusal texts are the catalog keys (no catalog is loaded under Node); Rust returns the
//! catalog text, so refusals are compared as refusals.
//! Oracle: `node gmods.mjs > data/group_mods_oracle.json` (run in the sandbox).

mod m4common;
use cc_m3d::Model;
use cc_m3d::group_mods::*;
use cc_m3d::model::place;
use cc_m3d::ops::{add_polygon, push_pull};
use cc_m3d::vec::{BBox, ident};
use m4common::{oracle, same};
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/group_mods_oracle.json");

fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn nan_fix(v: &Value) -> Value {
    match v {
        Value::String(s) if s == "NaN" => json!(f64::NAN),
        Value::Array(a) => Value::Array(a.iter().map(nan_fix).collect()),
        Value::Object(o) => Value::Object(o.iter().map(|(k, x)| (k.clone(), nan_fix(x))).collect()),
        x => x.clone(),
    }
}
fn v3(v: &Value) -> [f64; 3] {
    [v[0].as_f64().unwrap_or(f64::NAN), v[1].as_f64().unwrap_or(f64::NAN), v[2].as_f64().unwrap_or(f64::NAN)]
}
fn m16(v: &Value) -> [f64; 16] {
    let mut m = [0.0; 16];
    for (i, x) in m.iter_mut().enumerate() {
        *x = v[i].as_f64().unwrap_or(f64::NAN);
    }
    m
}
fn mats_json(r: Result<Vec<[f64; 16]>, cc_m3d::Error>) -> Value {
    match r {
        Ok(ms) => json!(ms.iter().map(|m| m.to_vec()).collect::<Vec<_>>()),
        Err(_) => json!({"error": true}),
    }
}
fn jerr(v: &Value) -> Value {
    if v.get("error").is_some() { json!({"error": true}) } else { v.clone() }
}

#[test]
fn clean_and_matrices() {
    let o = oracle(ORACLE);
    let rows = list(&o["clean"]);
    assert_eq!(rows.len(), 20);
    for r in &rows {
        let got = Value::Array(clean_group_ops(&nan_fix(&r[1])));
        same(&got, &nan_fix(&r[2]), &format!("clean {}", r[0]));
    }
    for r in list(&o["mats"]) {
        let ops = list(&nan_fix(&r[1]));
        let b = BBox { min: v3(&r[2]["min"]), max: v3(&r[2]["max"]) };
        same(&jerr(&mats_json(group_matrices(&ops, Some(&b)))), &jerr(&r[3]), &format!("mats {} box", r[0]));
        same(&jerr(&mats_json(group_matrices(&ops, None))), &jerr(&r[4]), &format!("mats {} nobox", r[0]));
    }
    for r in list(&o["count"]) {
        let cl = list(&o["mats"]).iter().find(|m| m[0] == r[0]).map(|m| list(&nan_fix(&m[1]))).unwrap_or_default();
        same(&json!(copy_count(&cl)), &r[1], &format!("count {}", r[0]));
    }
    for r in list(&o["group"]) {
        let got = clean_group(&nan_fix(&r[1])).map_or(Value::Null, |g| json!({"src": g.src, "ops": g.ops}));
        same(&got, &nan_fix(&r[2]), &format!("cleanGroup {}", r[0]));
    }
    for r in list(&o["rstep"]) {
        same(&json!(radial_step(&r[0])), &r[1], "radialStep");
    }
    for r in list(&o["whole"]) {
        assert_eq!(json!(whole_turn(r[0].as_f64().unwrap_or(0.0))), r[1], "wholeTurn {}", r[0]);
    }
}

#[test]
fn copy_arrays() {
    let o = oracle(ORACLE);
    for r in list(&o["copy"]) {
        let (m, spec) = (m16(&r[0]), &r[1]);
        let kind = if spec["move"].is_array() {
            CopyKind::Move(v3(&spec["move"]))
        } else {
            CopyKind::Turn {
                axis: v3(&spec["turn"]["axis"]),
                angle: spec["turn"]["angle"].as_f64().unwrap_or(0.0),
                center: v3(&spec["turn"]["center"]),
            }
        };
        let got =
            copy_array(&m, &kind, spec["n"].as_f64().unwrap_or(f64::NAN), spec["divide"].as_bool().unwrap_or(false)).unwrap_or(Value::Null);
        same(&got, &r[2], &format!("copyArray {spec}"));
    }
}

fn build() -> (Model, String, String) {
    let mut m = Model::new();
    let mut ids = (String::new(), String::new());
    m.change("b", |m| {
        let g = m.new_def("group", Some("Src#2"));
        {
            let d = m.defs.get_mut(&g).ok_or(cc_m3d::Error::Type)?;
            add_polygon(d, &[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0]], None)?;
            let f = d.faces.keys().last().ok_or(cc_m3d::Error::Type)?;
            push_pull(d, f, 1.0);
        }
        place(m.defs.get_mut("root").ok_or(cc_m3d::Error::Type)?, &g, &ident());
        let e = m.new_def("group", Some("Empty"));
        ids = (g, e);
        Ok(())
    })
    .expect("build");
    (m, ids.0, ids.1)
}
fn dstate(m: &Model) -> Value {
    Value::Array(
        m.defs
            .values()
            .map(|d| json!({"name": d.name, "kind": d.kind, "mods": d.mods.as_ref().map(|g| json!({"src": g.src, "ops": g.ops})), "next": d.next, "insts": d.insts.values().map(|i| json!([i.def, i.m.to_vec()])).collect::<Vec<_>>()}))
            .collect(),
    )
}
fn rj<T>(r: cc_m3d::Res<T>, ok: impl FnOnce(T) -> Value) -> Value {
    match r {
        Ok(v) => ok(v),
        Err(_) => json!({"error": true}),
    }
}

#[test]
fn on_a_model() {
    let o = oracle(ORACLE);
    let rows = list(&o["model"]);
    assert_eq!(rows.len(), 8);
    for r in rows {
        let (mut m, src, empty) = build();
        let stack = nan_fix(&r[1]);
        let made = m.change("x", |m| modifier_def(m, &src, &stack));
        let got_r = rj(made, |id| json!({"id": id}));
        same(&jerr(&got_r), &jerr(&r[2]), &format!("modifierDef {}", r[0]));
        same(&dstate(&m), &r[3], &format!("state {}", r[0]));
        let derived = m.defs.iter().find(|(_, d)| d.mods.is_some()).map(|(k, _)| k.clone());
        let lin = json!([{"type": "array", "on": true, "view": true, "render": true, "name": "", "params": {"count": 2, "mode": "linear", "rel": [1, 0, 0], "abs": [0, 0, 0]}}]);
        let r2 = match &derived {
            Some(d) => rj(m.change("y", |m| set_modifiers(m, d, &lin)), |_| json!("ok")),
            None => Value::Null,
        };
        same(&jerr(&r2), &jerr(&r[4]), &format!("setModifiers {}", r[0]));
        let r3 = rj(m.change("z", |m| set_modifiers(m, &src, &json!([]))), |_| json!("ok"));
        same(&jerr(&r3), &jerr(&r[5]), "setModifiers plain");
        let target = derived.clone().unwrap_or_else(|| src.clone());
        let r4 = rj(m.change("w", |m| modifier_def(m, &target, &json!([]))).map(|_| ()), |_| json!("ok"));
        same(&jerr(&r4), &jerr(&r[6]), "modifierDef again");
        same(&dstate(&m), &r[7], &format!("final state {}", r[0]));
        let can = [
            can_modify(m.defs.get(&src)),
            can_modify(derived.as_ref().and_then(|d| m.defs.get(d))),
            can_modify(m.defs.get("root")),
            can_modify(None),
            can_modify(m.defs.get(&empty)),
        ];
        assert_eq!(json!(can), r[8], "canModify {}", r[0]);
        let bj = |b: Option<BBox>| b.map_or(Value::Null, |b| json!({"min": b.min.to_vec(), "max": b.max.to_vec()}));
        same(&bj(stack_box(&m, &src)), &r[9], "stackBox");
        same(&bj(stack_box(&m, &empty)), &r[10], "stackBox empty");
    }
}
