//! group-mods.js (0.8 GH.2) — the modifier stack of a group or component: scale, linear and radial array, mirror and
//! boolean items, evaluated into placements of the source. Items are JSON objects as the mesh stack's
//! (`{type, on, view, render, name, params}`); the data is `def.mods = {src, ops}` on a derived component definition.
//! A boolean item is not a placement (group-bool.js cuts); `def.boolFresh` has no counterpart in this tree.

use crate::def::{Def, GroupMods};
use crate::error::{Error, Res};
use crate::mesh_modifiers::{clean_mods, new_mod};
use crate::model::{Model, place};
use crate::model_extra::is_stacked;
use crate::vec::{BBox, M4, P3, apply, apply_dir, det3, ident, invert, len, mmul, mul, norm, rotation, translation};
use serde_json::{Value, json};

pub const GROUP_TYPES: [&str; 4] = ["scale", "array", "mirror", "boolean"];
pub const MAX_COPIES: f64 = 1000.0;
pub const MAX_ITEMS: usize = 32;

fn bad(key: &str) -> Error {
    Error::Msg(crate::i18n::t(key, &[]))
}
fn ok(x: f64) -> bool {
    x.is_finite() && x.abs() < 1e7
}
fn axis_of(a: &str) -> P3 {
    match a {
        "x" => [1.0, 0.0, 0.0],
        "y" => [0.0, 1.0, 0.0],
        _ => [0.0, 0.0, 1.0],
    }
}
/// `wholeTurn(deg)`.
pub fn whole_turn(deg: f64) -> bool {
    deg.abs() > 1.0 && (deg / 360.0 - crate::js::round(deg / 360.0)).abs() < 1e-9
}
fn point(x: &Value) -> Value {
    match x.as_array() {
        Some(a) if a.len() == 3 && a.iter().all(|y| y.as_f64().is_some_and(|v| v.is_finite() && v.abs() < 1e6)) => x.clone(),
        _ => json!([0, 0, 0]),
    }
}
fn num(v: &Value, d: f64) -> f64 {
    v.as_f64().unwrap_or(d)
}
fn v3(v: &Value) -> P3 {
    [num(&v[0], f64::NAN), num(&v[1], f64::NAN), num(&v[2], f64::NAN)]
}

/// `cleanGroupOps(list)`: items from anything: only the group types (a radial or linear array only), as the mesh stack cleans them.
pub fn clean_group_ops(list: &Value) -> Vec<Value> {
    let items: Vec<Value> = list
        .as_array()
        .map(|a| {
            a.iter()
                .filter(|m| {
                    let ty = m.get("type").and_then(Value::as_str).unwrap_or("");
                    let mode = m.get("params").and_then(|p| p.get("mode"));
                    let truthy = |x: &Value| match x {
                        Value::Null => false,
                        Value::Bool(b) => *b,
                        Value::Number(n) => n.as_f64().is_some_and(|v| v != 0.0 && !v.is_nan()),
                        Value::String(t) => !t.is_empty(),
                        _ => true,
                    };
                    let odd = ty == "array" && mode.is_some_and(|x| truthy(x) && x != "linear" && x != "radial");
                    m.is_object() && GROUP_TYPES.contains(&ty) && !odd
                })
                .take(MAX_ITEMS)
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    clean_mods(&Value::Array(items.clone()))
        .into_iter()
        .enumerate()
        .map(|(i, m)| {
            let mut params = m.params.clone();
            if m.ty == "mirror" {
                params = json!({"x": m.params["x"], "y": m.params["y"], "z": m.params["z"], "merge": false, "dist": m.params["dist"]});
            } else if m.ty == "array" {
                if let Some(o) = params.as_object_mut() {
                    o.insert("merge".into(), json!(false));
                    o.insert("curve".into(), json!(""));
                    if m.params["mode"] == "radial" {
                        let raw = &items[i]["params"];
                        o.insert("fill".into(), json!(raw["fill"] != json!(false)));
                        o.insert("center".into(), point(&raw["center"]));
                    }
                }
            }
            json!({"type": m.ty, "on": m.on, "view": m.view, "render": m.render, "name": m.name, "params": params})
        })
        .collect()
}

/// `radialStep(p)`: degrees from one copy of a radial array to the next.
pub fn radial_step(p: &Value) -> f64 {
    let (angle, count) = (num(&p["angle"], f64::NAN), num(&p["count"], f64::NAN));
    if p["fill"] == json!(false) { angle } else { angle / if whole_turn(angle) { count } else { crate::js::max(1.0, count - 1.0) } }
}

/// `copyCount(ops)`: how many copies the enabled items make (1 = just the source).
pub fn copy_count(ops: &[Value]) -> f64 {
    ops.iter().fold(1.0, |n, m| {
        let on = m["on"].as_bool().unwrap_or(false);
        match m["type"].as_str() {
            Some("array") if on => n * num(&m["params"]["count"], f64::NAN),
            Some("mirror") if on => {
                n * 2f64.powi(["x", "y", "z"].iter().filter(|k| m["params"][**k].as_bool().unwrap_or(false)).count() as i32)
            }
            _ => n,
        }
    })
}

/// `cleanGroup(m)`: the model's hook for a file or clipboard stack: None when it is not sound.
pub fn clean_group(m: &Value) -> Option<GroupMods> {
    let src = m.get("src")?.as_str()?;
    let ops_in = m.get("ops")?.as_array()?;
    let ops = clean_group_ops(&Value::Array(ops_in.clone()));
    if ops.len() != ops_in.len() || copy_count(&ops) > MAX_COPIES {
        return None;
    }
    Some(GroupMods { src: src.to_string(), ops })
}

fn corners_of(b: &BBox) -> Vec<P3> {
    let mut out = Vec::new();
    for i in 0..2 {
        for j in 0..2 {
            for k in 0..2 {
                out.push([
                    if i == 1 { b.max[0] } else { b.min[0] },
                    if j == 1 { b.max[1] } else { b.min[1] },
                    if k == 1 { b.max[2] } else { b.min[2] },
                ]);
            }
        }
    }
    out
}

/// `groupMatrices(ops, box)`: the placements of the source for these items (first = the original).
pub fn group_matrices(ops: &[Value], bbox: Option<&BBox>) -> Res<Vec<M4>> {
    let mut ms: Vec<M4> = vec![ident()];
    for op in ops {
        if !op["on"].as_bool().unwrap_or(false) {
            continue;
        }
        let p = &op["params"];
        match op["type"].as_str().unwrap_or("") {
            "boolean" => continue,
            "scale" => {
                let mut s = ident();
                let f = v3(&p["factors"]);
                (s[0], s[5], s[10]) = (f[0], f[1], f[2]);
                ms = ms.iter().map(|m| mmul(&s, m)).collect();
            }
            "mirror" => {
                for (k, axis) in [("x", 0usize), ("y", 5), ("z", 10)] {
                    if !p[k].as_bool().unwrap_or(false) {
                        continue;
                    }
                    if ms.len() as f64 * 2.0 > MAX_COPIES {
                        return Err(bad("app.gmod.bad_stack"));
                    }
                    let mut f = ident();
                    f[axis] = -1.0;
                    let more: Vec<M4> = ms.iter().map(|m| mmul(&f, m)).collect();
                    ms.extend(more);
                }
            }
            "array" if p["mode"] == "radial" => {
                let count = num(&p["count"], f64::NAN);
                if ms.len() as f64 * count > MAX_COPIES {
                    return Err(bad("app.gmod.bad_stack"));
                }
                let step = (radial_step(p) * std::f64::consts::PI) / 180.0;
                let center = v3(&p["center"]);
                let ax = axis_of(p["axis"].as_str().unwrap_or("z"));
                let mut next = Vec::new();
                let mut i = 0.0;
                while i < count {
                    let r = rotation(ax, step * i, center);
                    for m in &ms {
                        next.push(mmul(&r, m));
                    }
                    i += 1.0;
                }
                ms = next;
            }
            "array" => {
                let count = num(&p["count"], f64::NAN);
                if ms.len() as f64 * count > MAX_COPIES {
                    return Err(bad("app.gmod.bad_stack"));
                }
                let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
                if let Some(b) = bbox {
                    for m in &ms {
                        for c in corners_of(b) {
                            let q = apply(m, c);
                            for i in 0..3 {
                                lo[i] = crate::js::min(lo[i], q[i]);
                                hi[i] = crate::js::max(hi[i], q[i]);
                            }
                        }
                    }
                } else {
                    lo = [0.0; 3];
                    hi = [0.0; 3];
                }
                let (rel, abs) = (v3(&p["rel"]), v3(&p["abs"]));
                let step: Vec<f64> = (0..3).map(|i| (hi[i] - lo[i]) * rel[i] + abs[i]).collect();
                let mut next = Vec::new();
                let mut i = 0.0;
                while i < count {
                    for m in &ms {
                        next.push(mmul(&translation([step[0] * i, step[1] * i, step[2] * i]), m));
                    }
                    i += 1.0;
                }
                ms = next;
            }
            _ => return Err(bad("app.gmod.bad_stack")),
        }
        if ms.iter().any(|m| !m.iter().all(|x| ok(*x)) || det3(m).abs() < 0.999e-12) {
            return Err(bad("app.gmod.bad_stack"));
        }
    }
    Ok(ms)
}

/// `canModify(def)`: a plain group or component that can start a stack.
pub fn can_modify(def: Option<&Def>) -> bool {
    def.is_some_and(|d| d.kind != "root" && d.kind != "mesh" && d.mesh.is_none() && !is_stacked(d) && d.dyn_.is_none())
}

/// `stackBox(model, srcDef)`: the box of the source in its own axes, or None when it is empty.
pub fn stack_box(model: &Model, src: &str) -> Option<BBox> {
    model.bbox(src, &ident())
}

fn checked(ops: &Value) -> Res<Vec<Value>> {
    let clean = clean_group_ops(ops);
    // `(ops || []).length`: an array's length; nothing (null, false, 0, "") is 0; anything else has no length and never matches
    let n = match ops {
        Value::Array(a) => Some(a.len()),
        Value::Null | Value::Bool(false) => Some(0),
        Value::String(t) if t.is_empty() => Some(0),
        Value::Number(x) if x.as_f64() == Some(0.0) => Some(0),
        Value::String(t) => Some(t.encode_utf16().count()),
        _ => None,
    };
    if n != Some(clean.len()) || copy_count(&clean) > MAX_COPIES {
        return Err(bad("app.gmod.bad_stack"));
    }
    Ok(clean)
}

/// `setModifiers(model, def, ops)`: call inside `Model::change`.
pub fn set_modifiers(model: &mut Model, def_id: &str, ops: &Value) -> Res<()> {
    let src_id = match model.defs.get(def_id) {
        Some(d) if is_stacked(d) && d.dyn_.is_none() => d.mods.as_ref().map(|m| m.src.clone()),
        _ => None,
    };
    let src_id = src_id.ok_or_else(|| bad("m3d.model.mods_source_only"))?;
    match model.defs.get(&src_id) {
        Some(s) if src_id != def_id && !is_stacked(s) && s.dyn_.is_none() && s.mesh.is_none() => {}
        _ => return Err(bad("m3d.model.mods_source_only")),
    }
    let items = checked(ops)?;
    let matrices = group_matrices(&items, stack_box(model, &src_id).as_ref())?;
    let def = model.defs.get_mut(def_id).ok_or(Error::Type)?;
    def.insts.clear();
    def.next = 1.0;
    for m in &matrices {
        place(def, &src_id, m);
    }
    def.mods = Some(GroupMods { src: src_id, ops: items });
    Ok(())
}

/// `modifierDef(model, src, ops)`: the new derived definition → its id (call inside `Model::change`).
pub fn modifier_def(model: &mut Model, src_id: &str, ops: &Value) -> Res<String> {
    if !can_modify(model.defs.get(src_id)) {
        return Err(bad("m3d.model.mods_source_only"));
    }
    let name = model.defs.get(src_id).map(|d| d.name.clone()).unwrap_or_default();
    let base = match regex::Regex::new(r"#\d+$") {
        Ok(r) => r.replace(&name, "").into_owned(),
        Err(_) => name,
    };
    let uniq = model.unique_name(&base);
    let id = model.new_def("component", Some(&uniq));
    if let Some(d) = model.defs.get_mut(&id) {
        d.mods = Some(GroupMods { src: src_id.to_string(), ops: vec![] });
    }
    set_modifiers(model, &id, ops)?;
    Ok(id)
}

/// What `copyArray` is given: a move (the first copy's offset) or a turn.
#[derive(Clone, Debug)]
pub enum CopyKind {
    Move(P3),
    Turn { axis: P3, angle: f64, center: P3 },
}

/// `copyArray(instM, {turn | move, n, divide})`: the array item that repeats a Move or Rotate copy, or None.
pub fn copy_array(inst_m: &M4, kind: &CopyKind, n: f64, divide: bool) -> Option<Value> {
    let inv = invert(inst_m);
    if !(n >= 1.0) {
        return None;
    }
    let tidy = |x: f64| if x.abs() < 1e-12 { 0.0 } else { crate::js::to_precision(x, 15).parse::<f64>().unwrap_or(f64::NAN) };
    let fits = |v: &[f64]| v.iter().all(|x| x.is_finite() && x.abs() < 1e6);
    let mut item = new_mod("array")?;
    let mut params = item["params"].clone();
    params["count"] = json!(n + 1.0);
    match kind {
        CopyKind::Move(mv) => {
            let d = apply_dir(&inv, if divide { mul(*mv, 1.0 / n) } else { *mv });
            let abs: Vec<f64> = d.iter().map(|x| tidy(*x)).collect();
            if !fits(&abs) {
                return None;
            }
            params["mode"] = json!("linear");
            params["rel"] = json!([0, 0, 0]);
            params["abs"] = json!(abs);
        }
        CopyKind::Turn { axis, angle, center } => {
            let u = norm(apply_dir(&inv, *axis));
            let k = (0..3).find(|&i| u[i].abs() > 1.0 - 1e-9)?;
            let deg =
                crate::js::to_precision(angle * 180.0 / std::f64::consts::PI * crate::js::sign(u[k]) * crate::js::sign(det3(inst_m)), 14)
                    .parse::<f64>()
                    .unwrap_or(f64::NAN);
            let fill = divide && !whole_turn(deg);
            let ang = if divide && !fill { deg / n } else { deg };
            let c: Vec<f64> = apply(&inv, *center).iter().map(|x| tidy(*x)).collect();
            if !fits(&c) || !(ang.abs() <= 3600.0) {
                return None;
            }
            let want = mmul(&inv, &mmul(&rotation(*axis, *angle, *center), inst_m));
            let ax = ["x", "y", "z"][k];
            let got = rotation(axis_of(ax), (deg * std::f64::consts::PI) / 180.0, [c[0], c[1], c[2]]);
            let cl = len([c[0], c[1], c[2]]);
            if want.iter().zip(got.iter()).any(|(a, b)| (a - b).abs() > 1e-7 * (1.0 + cl) || (a - b).is_nan()) {
                return None;
            }
            params["mode"] = json!("radial");
            params["axis"] = json!(ax);
            params["angle"] = json!(ang);
            params["fill"] = json!(fill);
            params["center"] = json!(c);
        }
    }
    item["params"] = params;
    Some(item)
}
