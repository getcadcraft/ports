//! JS-oracle tests for `cc_m3d::scale_each` (scale-each.js and scale-nu.js at modelcraft-v0.16.0, Node, on a real
//! `Model` with two boxes, a loose face and two placements): `eachObjects`, `scaleEachPlan` on nineteen option sets
//! (every refusal), `gradientChoice`, `scaleEach` (committed, undone, previewed and aborted), `scaleSelection`,
//! `selectionBox` and `anchorPoint`. Zones (scale-zones.js) are not in this tree.
//! Oracle: `node each.mjs > data/scale_each_oracle.json` (run in the sandbox).

mod m4common;
use cc_m3d::Model;
use cc_m3d::model::place;
use cc_m3d::ops::{Sel, add_polygon, push_pull};
use cc_m3d::scale_each::*;
use cc_m3d::vec::translation;
use m4common::{oracle, same};
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/scale_each_oracle.json");

fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn f(v: &Value) -> f64 {
    match v {
        Value::String(s) if s == "NaN" => f64::NAN,
        _ => v.as_f64().unwrap_or(f64::NAN),
    }
}
fn v3(v: &Value) -> [f64; 3] {
    [f(&v[0]), f(&v[1]), f(&v[2])]
}

fn box_in(def: &mut cc_m3d::Def, x: f64, y: f64, s: f64) {
    add_polygon(def, &[[x, y, 0.0], [x + s, y, 0.0], [x + s, y + s, 0.0], [x, y + s, 0.0]], None).expect("polygon");
    let fid = def.faces.keys().last().expect("a face");
    push_pull(def, fid, s);
}
fn build() -> Model {
    let mut m = Model::new();
    m.change("build", |m| {
        {
            let r = m.defs.get_mut("root").expect("root");
            box_in(r, 0.0, 0.0, 1.0);
            box_in(r, 3.0, 0.0, 2.0);
            add_polygon(r, &[[8.0, 0.0, 0.0], [9.0, 0.0, 0.0], [9.0, 1.0, 0.0], [8.0, 1.0, 0.0]], None)?;
        }
        let gid = m.new_def("group", Some("G"));
        box_in(m.defs.get_mut(&gid).expect("group"), 0.0, 0.0, 1.0);
        let r = m.defs.get_mut("root").expect("root");
        place(r, &gid, &translation([0.0, 5.0, 0.0]));
        place(r, &gid, &[2.0, 0.0, 0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 0.0, 0.0, 2.0, 0.0, 6.0, 6.0, 0.0, 1.0]);
        Ok(())
    })
    .expect("build");
    m
}
fn sel(m: &Model) -> Vec<Sel> {
    let r = m.defs.get("root").expect("root");
    r.faces.keys().map(|id| Sel::new("f", id)).chain(r.insts.keys().map(|id| Sel::new("i", id))).collect()
}
fn state(m: &Model) -> Value {
    let r = m.defs.get("root").expect("root");
    let (mut s, mut w, mut k) = ([0.0f64; 3], 0.0f64, 0.0f64);
    for (_, p) in r.verts.iter() {
        for i in 0..3 {
            s[i] += p[i];
        }
        k += 1.0;
        w += k * (p[0] + 2.0 * p[1] + 3.0 * p[2]);
    }
    json!({"nv": r.verts.len(), "nf": r.faces.len(), "sum": s.to_vec(), "w": w, "insts": r.insts.values().map(|i| i.m.to_vec()).collect::<Vec<_>>()})
}
fn opts_of(o: &Value) -> EachOpts {
    let arg = |v: &Value| match v {
        Value::Null => FactorArg::Unset,
        Value::String(s) if s == "NaN" => FactorArg::Num(f64::NAN),
        Value::String(s) => FactorArg::Text(s.clone()),
        x => FactorArg::Num(x.as_f64().unwrap_or(f64::NAN)),
    };
    EachOpts {
        mode: o["mode"].as_str().map(str::to_string),
        from: arg(&o["from"]),
        to: arg(&o["to"]),
        seed: o["seed"].as_f64(),
        direction: if o["direction"].is_array() { Some([v3(&o["direction"][0]), v3(&o["direction"][1])]) } else { None },
        radial: if o["radial"].is_array() { Some(v3(&o["radial"])) } else { None },
        axes: o["axes"].as_str().map(str::to_string),
        anchor: o["anchor"].as_str().map(str::to_string),
    }
}
fn plan_json(p: &[EachPlan]) -> Value {
    Value::Array(p.iter().map(|x| json!({"id": x.id, "factors": x.factors.to_vec(), "anchor": x.anchor.to_vec()})).collect())
}

#[test]
fn objects_plans_and_gradients() {
    let o = oracle(ORACLE);
    let m = build();
    let (objs, loose) = each_objects(&m, &[], &sel(&m));
    let got: Vec<Value> = objs.iter().map(|x| json!({"id": x.id, "kind": x.kind.to_string(), "nsel": x.sel.len(), "min": x.min.to_vec(), "max": x.max.to_vec(), "origin": x.origin.to_vec()})).collect();
    same(&json!({"objects": got, "loose": loose}), &o["objects"], "objects");
    for r in list(&o["plans"]) {
        let got = match scale_each_plan(&objs, &opts_of(&r[0])) {
            Ok(p) => plan_json(&p),
            Err(e) => json!({"error": e}),
        };
        same(&got, &r[1], &format!("plan {}", r[0]));
    }
    for r in list(&o["grad"]) {
        let k = r[0].as_str().unwrap_or("");
        let src: Vec<EachObject> = match k {
            "row-1" => objs[..1].to_vec(),
            "row-0" => vec![],
            _ => objs.clone(),
        };
        let kind = if k.starts_with("row") { "row" } else { k };
        let (d, rad) = gradient_choice(&src, kind);
        let got = match (d, rad) {
            (Some(d), _) => json!({"direction": [d[0].to_vec(), d[1].to_vec()]}),
            (_, Some(c)) => json!({"radial": c.to_vec()}),
            _ => Value::Null,
        };
        // an empty row gives NaN centres in the JS (-Infinity + Infinity): the oracle holds null there
        if k == "row-0" {
            continue;
        }
        same(&got, &r[1], &format!("grad {k}"));
    }
}

#[test]
fn scale_each_runs() {
    let o = oracle(ORACLE);
    for r in list(&o["runs"]) {
        let mut m = build();
        if r[0].is_string() {
            match r[0].as_str() {
                Some("empty") => {
                    let res = scale_each(&mut m, &[], &[], &EachOpts::default(), "x").expect("empty");
                    same(&json!({"n": res.n, "loose": res.loose}), &r[1], "empty");
                }
                Some("preview-abort") => {
                    let (objs, _) = each_objects(&m, &[], &sel(&m));
                    let opts = EachOpts { from: FactorArg::Num(2.0), ..Default::default() };
                    let plan = scale_each_preview(&mut m, &[], &objs, &opts).expect("preview");
                    let during = state(&m);
                    m.abort().expect("abort");
                    same(&json!({"plan": plan_json(&plan), "during": during, "after": state(&m)}), &r[1], "preview-abort");
                }
                _ => {
                    let (objs, _) = each_objects(&m, &[], &sel(&m));
                    let opts = EachOpts { from: FactorArg::Num(3.0), ..Default::default() };
                    let plan = scale_each_preview(&mut m, &[], &objs, &opts).expect("preview");
                    scale_each_commit(&mut m, "c").expect("commit");
                    same(&json!({"plan": plan_json(&plan), "after": state(&m)}), &r[1], "preview-commit");
                }
            }
            continue;
        }
        let s = sel(&m);
        let got = match scale_each(&mut m, &[], &s, &opts_of(&r[0]), "scale") {
            Ok(res) => {
                let st = state(&m);
                m.undo().expect("undo");
                json!({"n": res.n, "loose": res.loose, "state": st, "undo": state(&m)})
            }
            Err(e) => json!({"error": e, "state": state(&m)}),
        };
        let mut want = r[1].clone();
        if let Some(p) = want.as_object_mut() {
            p.remove("plan");
        }
        same(&got, &want, &format!("run {}", r[0]));
    }
}

#[test]
fn typed_factors_and_boxes() {
    let o = oracle(ORACLE);
    for r in list(&o["nu"]) {
        let mut m = build();
        if r[0].is_string() {
            let n = scale_selection(&mut m, &[], &[Sel::new("x", 1.0)], [2.0, 2.0, 2.0], [0.0; 3], "n").expect("none");
            assert_eq!(n, 0.0);
            assert_eq!(r[1].as_f64(), Some(0.0));
            continue;
        }
        let fs = v3(&r[0]);
        let s = sel(&m);
        let got = match scale_selection(&mut m, &[], &s, fs, v3(&r[1]), "nu") {
            Ok(n) => json!({"n": n, "state": state(&m)}),
            Err(e) => json!({"error": e}),
        };
        same(&got, &r[2], &format!("nu {}", r[0]));
    }
    let m = build();
    let s = sel(&m);
    let bx = |b: Option<cc_m3d::vec::BBox>| b.map_or(Value::Null, |b| json!({"min": b.min.to_vec(), "max": b.max.to_vec()}));
    let got = json!([
        bx(selection_box(&m, &[], &s)),
        bx(selection_box(&m, &[], &s[..3])),
        bx(selection_box(&m, &[], &[])),
        bx(selection_box(&m, &[99.0], &s))
    ]);
    same(&got, &o["box"], "box");
    for r in list(&o["anchor"]) {
        same(&json!(anchor_point([1.0, 2.0, 3.0], [5.0, 6.0, 9.0], r[0].as_str().unwrap_or("")).to_vec()), &r[1], "anchor");
    }
}
