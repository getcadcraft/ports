//! The data parts of `render/anim.js` (0.7 AN.2–AN.5): shape keys, drivers, armatures, constraints and rigid-body settings,
//! with the editing functions that go with them. Ported from `modelcraft-0.17.0/app/render/anim.js`; see
//! [`crate::anim_doc`] for how the animation document is held (a `serde_json::Value`) and for the core.

use crate::anim_doc::{
    LIM_BONES, LIM_DRIVERS, LIM_RIGS, LIM_SHAPES, LIM_SIZE, LIM_TRACKS, LIM_VARS, OMap, Pose, ReadVarFn, clamp, clean_name, def_re_ok, fin,
    is_matrix, is_path, is_pt, is_vec, jn, js_string, path_key_v, pick, prop_ok, target_ok, truthy,
};
use crate::anim_expr::{EXPR_LIMIT, compile_expr, is_const_name, is_func_name, var_name_ok};
use crate::js;
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::sync::OnceLock;

fn rx(cell: &'static OnceLock<Option<regex::Regex>>, pat: &str) -> Option<&'static regex::Regex> {
    cell.get_or_init(|| regex::Regex::new(pat).ok()).as_ref()
}
fn matches_re(cell: &'static OnceLock<Option<regex::Regex>>, pat: &str, s: &str) -> bool {
    rx(cell, pat).is_some_and(|r| r.is_match(s))
}
/// `ID_RE.test(s)`: an action's or a clip's id.
pub fn id_ok(s: &str) -> bool {
    static R: OnceLock<Option<regex::Regex>> = OnceLock::new();
    matches_re(&R, r"^[a-z][a-z0-9]{0,15}$", s)
}
/// `SHAPE_ID_RE.test(s)`
pub fn shape_id_ok(s: &str) -> bool {
    static R: OnceLock<Option<regex::Regex>> = OnceLock::new();
    matches_re(&R, r"^k[0-9]{1,4}$", s)
}
/// `RIG_ID_RE.test(s)`
pub fn rig_id_ok(s: &str) -> bool {
    static R: OnceLock<Option<regex::Regex>> = OnceLock::new();
    matches_re(&R, r"^r[0-9]{1,3}$", s)
}
/// `BONE_ID_RE.test(s)`
pub fn bone_id_ok(s: &str) -> bool {
    static R: OnceLock<Option<regex::Regex>> = OnceLock::new();
    matches_re(&R, r"^[a-z][a-z0-9_.-]{0,40}$", s)
}
fn cns_id_ok(s: &str) -> bool {
    static R: OnceLock<Option<regex::Regex>> = OnceLock::new();
    matches_re(&R, r"^n[0-9]{1,3}$", s)
}
fn owner_ok(s: &str) -> bool {
    static R: OnceLock<Option<regex::Regex>> = OnceLock::new();
    matches_re(&R, r"^(?:obj:[0-9]{1,16}(?:/[0-9]{1,16}){0,31}|bone:r[0-9]{1,3}/[a-z][a-z0-9_.-]{0,40})$", s)
}

pub const RIG_MODES: [&str; 2] = ["lbs", "dqs"];
pub const CONSTRAINT_TYPES: [&str; 6] = ["ik", "lookat", "copy", "limit", "childof", "path"];
pub const AXES: [&str; 6] = ["+x", "-x", "+y", "-y", "+z", "-z"];
const TRS: [&str; 3] = ["location", "rotation", "scale"];

fn arr(v: &Value) -> &[Value] {
    v.as_array().map(|a| a.as_slice()).unwrap_or(&[])
}
fn field<'a>(v: &'a Value, k: &str) -> &'a [Value] {
    v.get(k).map(arr).unwrap_or(&[])
}
fn str_f<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}
fn num_f(v: &Value, k: &str) -> f64 {
    v.get(k).and_then(Value::as_f64).unwrap_or(f64::NAN)
}
fn set(o: &mut Value, k: &str, v: Value) {
    if let Some(m) = o.as_object_mut() {
        m.insert(k.to_string(), v);
    }
}
fn del(o: &mut Value, k: &str) {
    if let Some(m) = o.as_object_mut() {
        m.shift_remove(k);
    }
}
fn nums_of(v: &Value) -> Option<Vec<f64>> {
    v.as_array()?.iter().map(|x| x.as_f64()).collect()
}
fn is_false(v: Option<&Value>) -> bool {
    v == Some(&Value::Bool(false))
}
fn is_true(v: Option<&Value>) -> bool {
    v == Some(&Value::Bool(true))
}
/// `{...a, ...b}`
fn spread(a: &Value, b: &Value) -> Value {
    let mut m: Map<String, Value> = a.as_object().cloned().unwrap_or_default();
    if let Some(bm) = b.as_object() {
        for (k, v) in bm {
            m.insert(k.clone(), v.clone());
        }
    }
    Value::Object(m)
}
/// the same `copy(anim)` the core uses (the whole animation is copied)
fn copy(a: &Value) -> Value {
    a.clone()
}
/// `tidy(a)`
fn tidy(a: &mut Value) {
    let empty = |a: &Value, k: &str| a.get(k).and_then(Value::as_array).is_some_and(Vec::is_empty);
    if empty(a, "props") {
        del(a, "props");
    }
    if empty(a, "rests") {
        del(a, "rests");
    }
    if empty(a, "actions") {
        del(a, "actions");
        del(a, "clips");
    }
    if empty(a, "clips") {
        del(a, "clips");
    }
}

// ---- shape keys (0.7 AN.4): their names, sliders and ranges; the offsets are the mesh's (anim/shapes.js) ----

/// `cleanShapeKey(k)`
pub fn clean_shape_key(k: &Value) -> Option<Value> {
    let id = k.get("id")?.as_str().filter(|s| shape_id_ok(s))?;
    let mut min = fin(k.get("min")).map_or(0.0, |x| clamp(x, -10.0, 10.0));
    let mut max = fin(k.get("max")).map_or(1.0, |x| clamp(x, -10.0, 10.0));
    if max < min {
        std::mem::swap(&mut min, &mut max);
    }
    if max - min < 1e-6 {
        max = min + 1.0;
    }
    let name = clean_name(k.get("name").unwrap_or(&Value::Null));
    let name = if name.is_empty() { id.to_string() } else { name };
    let value = fin(k.get("value")).map_or(0.0, |x| clamp(x, min, max));
    Some(json!({ "id": id, "name": name, "value": jn(value), "min": jn(min), "max": jn(max), "mute": is_true(k.get("mute")) }))
}
/// `shapeKeys(anim, def)`
pub fn shape_keys(anim: &Value, def: &str) -> Vec<Value> {
    field(anim, "shapes").iter().find(|s| str_f(s, "def") == def).map(|s| field(s, "keys").to_vec()).unwrap_or_default()
}
/// `setShapeKey(anim, def, id, patch)`: a shape key's name, slider, range or mute (made when missing).
pub fn set_shape_key(anim: &Value, def: &Value, id: &Value, patch: &Value) -> Value {
    let (Some(def), Some(id)) = (def.as_str(), id.as_str()) else { return anim.clone() };
    if !def_re_ok(def) || !shape_id_ok(id) {
        return anim.clone();
    }
    let mut a = copy(anim);
    let mut shapes: Vec<Value> = field(&a, "shapes").to_vec();
    let si = match shapes.iter().position(|s| str_f(s, "def") == def) {
        Some(i) => i,
        None => {
            shapes.push(json!({ "def": def, "keys": [] }));
            shapes.len() - 1
        }
    };
    let mut keys: Vec<Value> = field(&shapes[si], "keys").to_vec();
    let i = keys.iter().position(|k| str_f(k, "id") == id);
    if i.is_none() && keys.len() >= LIM_SHAPES {
        return anim.clone();
    }
    let base = match i {
        Some(i) => keys[i].clone(),
        None => json!({ "id": id, "name": id }),
    };
    let mut merged = spread(&base, patch);
    set(&mut merged, "id", Value::String(id.to_string()));
    let Some(next) = clean_shape_key(&merged) else { return anim.clone() };
    match i {
        Some(i) => keys[i] = next,
        None => keys.push(next),
    }
    set(&mut shapes[si], "keys", Value::Array(keys));
    set(&mut a, "shapes", Value::Array(shapes));
    a
}
/// `removeShapeKey(anim, def, id)`: remove a shape key's entry, its tracks and its drivers (the mesh layer is the page's to
/// remove).
pub fn remove_shape_key(anim: &Value, def: &Value, id: &Value) -> Value {
    let mut a = copy(anim);
    let shapes: Vec<Value> = field(&a, "shapes")
        .iter()
        .map(|s| {
            if s.get("def") == Some(def) {
                json!({ "def": def.clone(), "keys": field(s, "keys").iter().filter(|k| k.get("id") != Some(id)).cloned().collect::<Vec<_>>() })
            } else {
                s.clone()
            }
        })
        .filter(|s| !field(s, "keys").is_empty())
        .collect();
    if shapes.is_empty() {
        del(&mut a, "shapes");
    } else {
        set(&mut a, "shapes", Value::Array(shapes));
    }
    let target = format!("shape:{}", js_string(def));
    if a.get("props").is_some_and(truthy) {
        let props: Vec<Value> =
            field(&a, "props").iter().filter(|p| !(str_f(p, "target") == target && p.get("prop") == Some(id))).cloned().collect();
        set(&mut a, "props", Value::Array(props));
        tidy(&mut a);
    }
    if a.get("drivers").is_some_and(truthy) {
        let ds: Vec<Value> =
            field(&a, "drivers").iter().filter(|d| !(str_f(d, "target") == target && d.get("prop") == Some(id))).cloned().collect();
        if ds.is_empty() {
            del(&mut a, "drivers");
        } else {
            set(&mut a, "drivers", Value::Array(ds));
        }
    }
    a
}
/// `shapeWeights(vals, def)`: the shape-key values of mesh definition `def` out of propsAt's map: id → weight.
pub fn shape_weights(vals: &OMap<Vec<f64>>, def: &str) -> Vec<(String, f64)> {
    let pre = format!("shape:{def}|");
    vals.items.iter().filter_map(|(k, v)| k.strip_prefix(&pre).map(|id| (id.to_string(), v.first().copied().unwrap_or(f64::NAN)))).collect()
}

// ---- drivers (0.7 AN.4) ----

/// `cleanDriver(d)`
pub fn clean_driver(d: &Value) -> Option<Value> {
    let target = d.get("target")?.as_str()?;
    let prop = d.get("prop")?.as_str()?;
    if !target_ok(target) || target.starts_with("obj:") || !prop_ok(prop) {
        return None;
    }
    let expr = d.get("expr")?.as_str()?;
    if expr.encode_utf16().count() > EXPR_LIMIT {
        return None;
    }
    let mut vars: Vec<Value> = Vec::new();
    let mut names: Vec<String> = Vec::new();
    for v in field(d, "vars").iter().take(LIM_VARS) {
        let Some(name) = v.get("name").and_then(Value::as_str) else { continue };
        let lower = name.to_lowercase();
        if !var_name_ok(name) || names.iter().any(|n| n == name) || is_func_name(&lower) || is_const_name(&lower) {
            continue;
        }
        let vt = v.get("target");
        let vp = v.get("prop");
        let ok_target = if vt.and_then(Value::as_str) == Some("time") {
            matches!(vp.and_then(Value::as_str), Some("seconds") | Some("frame"))
        } else {
            vt.and_then(Value::as_str).is_some_and(target_ok) && vp.and_then(Value::as_str).is_some_and(prop_ok)
        };
        if !ok_target {
            continue;
        }
        names.push(name.to_string());
        let comp =
            v.get("comp").and_then(Value::as_f64).filter(|c| js::is_integer(*c)).map_or(0.0, |c| clamp(c, 0.0, (LIM_SIZE - 1) as f64));
        vars.push(json!({ "name": name, "target": vt.cloned().unwrap_or(Value::Null), "prop": vp.cloned().unwrap_or(Value::Null), "comp": jn(comp) }));
    }
    let expr: String = expr.chars().map(|c| if (c as u32) < 0x20 || c == '\u{7f}' { ' ' } else { c }).collect();
    Some(json!({ "target": target, "prop": prop, "expr": expr, "vars": vars }))
}
/// `setDriver(anim, target, prop, {expr, vars})`
pub fn set_driver(anim: &Value, target: &Value, prop: &Value, expr: &Value, vars: &Value) -> Value {
    let Some(c) = clean_driver(&json!({ "target": target.clone(), "prop": prop.clone(), "expr": expr.clone(), "vars": vars.clone() }))
    else {
        return anim.clone();
    };
    let mut a = copy(anim);
    let mut ds: Vec<Value> =
        field(&a, "drivers").iter().filter(|d| !(d.get("target") == Some(target) && d.get("prop") == Some(prop))).cloned().collect();
    if ds.len() >= LIM_DRIVERS {
        return anim.clone();
    }
    ds.push(c);
    set(&mut a, "drivers", Value::Array(ds));
    a
}
/// `removeDriver(anim, target, prop)`
pub fn remove_driver(anim: &Value, target: &Value, prop: &Value) -> Value {
    if !field(anim, "drivers").iter().any(|d| d.get("target") == Some(target) && d.get("prop") == Some(prop)) {
        return anim.clone();
    }
    let mut a = copy(anim);
    let ds: Vec<Value> =
        field(&a, "drivers").iter().filter(|d| !(d.get("target") == Some(target) && d.get("prop") == Some(prop))).cloned().collect();
    if ds.is_empty() {
        del(&mut a, "drivers");
    } else {
        set(&mut a, "drivers", Value::Array(ds));
    }
    a
}
/// `runDrivers(anim, t, poses, vals, readVar)`: each driver's expression run with its variables read, its result put into
/// `vals` (component 0 of a longer value).
pub(crate) fn run_drivers_into(anim: &Value, t: f64, poses: &OMap<Pose>, vals: &mut OMap<Vec<f64>>, read_var: Option<ReadVarFn<'_>>) {
    for d in field(anim, "drivers") {
        let c = compile_expr(str_f(d, "expr"));
        if !c.ok {
            continue;
        }
        let mut env: HashMap<String, f64> = HashMap::new();
        for v in field(d, "vars") {
            let (vt, vp) = (str_f(v, "target"), str_f(v, "prop"));
            let x: Option<Vec<f64>> = if vt == "time" {
                Some(vec![if vp == "frame" { t * num_f(anim, "fps") } else { t }])
            } else if let Some(k) = vt.strip_prefix("obj:") {
                match poses.get(k) {
                    Some(p) if TRS.contains(&vp) => crate::anim_doc::matrix_trs_part(&p.m, vp),
                    _ => read_var.and_then(|f| f(vt, vp)),
                }
            } else {
                vals.get(&format!("{vt}|{vp}")).cloned().or_else(|| read_var.and_then(|f| f(vt, vp)))
            };
            let comp = num_f(v, "comp");
            let xv =
                x.and_then(|x| if comp >= 0.0 { x.get(comp as usize).copied() } else { None }).filter(|y| y.is_finite()).unwrap_or(0.0);
            env.insert(str_f(v, "name").to_string(), xv);
        }
        let key = format!("{}|{}", str_f(d, "target"), str_f(d, "prop"));
        let r = c.run(&env);
        match vals.get(&key) {
            Some(cur) if cur.len() > 1 => {
                let mut nv = cur.clone();
                nv[0] = r;
                vals.set(&key, nv);
            }
            _ => vals.set(&key, vec![r]),
        }
    }
}

// ---- armatures (0.7 AN.2): the rig's data; the sums are anim/rig.js ----

/// `cleanBone(b)`
pub fn clean_bone(b: &Value) -> Option<Value> {
    let id = b.get("id")?.as_str().filter(|s| bone_id_ok(s))?;
    let (head, tail) = (b.get("head")?, b.get("tail")?);
    if !is_pt(head) || !is_pt(tail) {
        return None;
    }
    let (h, t) = (nums_of(head)?, nums_of(tail)?);
    if js::hypot3(t[0] - h[0], t[1] - h[1], t[2] - h[2]) < 1e-6 {
        return None;
    }
    let name = clean_name(b.get("name").unwrap_or(&Value::Null));
    let parent = b.get("parent").and_then(Value::as_str).filter(|p| bone_id_ok(p)).unwrap_or("");
    Some(json!({
        "id": id, "name": if name.is_empty() { id.to_string() } else { name }, "parent": parent, "head": head.clone(), "tail": tail.clone(),
        "roll": jn(fin(b.get("roll")).map_or(0.0, |x| clamp(x, -360.0, 360.0))), "deform": !is_false(b.get("deform"))
    }))
}
/// `cleanPoseOf(p)`
pub fn clean_pose_of(p: &Value) -> Option<Value> {
    if !p.is_object() && !p.is_array() {
        return None;
    }
    let mut o = Map::new();
    for k in TRS {
        if let Some(v) = p.get(k).filter(|v| is_vec(v, Some(3))) {
            o.insert(k.to_string(), v.clone());
        }
    }
    if o.is_empty() { None } else { Some(Value::Object(o)) }
}
/// `cleanRig(r)`
pub fn clean_rig(r: &Value) -> Option<Value> {
    let id = r.get("id")?.as_str().filter(|s| rig_id_ok(s))?;
    let def = r.get("def")?.as_str().filter(|s| def_re_ok(s))?;
    let rb = r.get("bones")?.as_array()?;
    let mut bones: Vec<Value> = Vec::new();
    let mut ids: Vec<String> = Vec::new();
    for b in rb.iter().take(LIM_BONES) {
        if let Some(c) = clean_bone(b) {
            let bid = str_f(&c, "id").to_string();
            if !ids.contains(&bid) {
                ids.push(bid);
                bones.push(c);
            }
        }
    }
    // a parent that isn't a bone of this rig, or a loop of parents: the bone becomes a root
    let index: HashMap<String, usize> = bones.iter().enumerate().map(|(i, b)| (str_f(b, "id").to_string(), i)).collect();
    for bi in 0..bones.len() {
        let parent = str_f(&bones[bi], "parent").to_string();
        if !parent.is_empty() && !index.contains_key(&parent) {
            set(&mut bones[bi], "parent", Value::String(String::new()));
            continue;
        }
        let mut seen: Vec<String> = vec![str_f(&bones[bi], "id").to_string()];
        let mut p = parent;
        while !p.is_empty() {
            if seen.contains(&p) {
                set(&mut bones[bi], "parent", Value::String(String::new()));
                break;
            }
            seen.push(p.clone());
            p = index.get(&p).map(|i| str_f(&bones[*i], "parent").to_string()).unwrap_or_default();
        }
    }
    let mut pose = Map::new();
    if let Some(rp) = r.get("pose").filter(|p| p.is_object()) {
        for b in &bones {
            let bid = str_f(b, "id");
            if let Some(c) = rp.get(bid).and_then(clean_pose_of) {
                pose.insert(bid.to_string(), c);
            }
        }
    }
    let name = clean_name(r.get("name").unwrap_or(&Value::Null));
    Some(json!({
        "id": id, "name": if name.is_empty() { id.to_string() } else { name }, "def": def,
        "mode": pick(&RIG_MODES, r.get("mode").unwrap_or(&Value::Null), "lbs"), "bones": bones, "pose": Value::Object(pose)
    }))
}
/// `rigsOf(anim, def)`
pub fn rigs_of(anim: &Value, def: Option<&str>) -> Vec<Value> {
    field(anim, "rigs").iter().filter(|r| def.is_none_or(|d| str_f(r, "def") == d)).cloned().collect()
}
/// `withRig(anim, id, fn)`: None = unchanged (no such rig, or `f` refused).
fn with_rig(anim: &Value, id: &Value, f: impl FnOnce(&mut Value) -> bool) -> Option<Value> {
    let i = field(anim, "rigs").iter().position(|r| r.get("id") == Some(id))?;
    let mut a = copy(anim);
    let mut rigs: Vec<Value> = field(&a, "rigs").to_vec();
    if !f(&mut rigs[i]) {
        return None;
    }
    if let Some(c) = clean_rig(&rigs[i]) {
        rigs[i] = c;
    }
    set(&mut a, "rigs", Value::Array(rigs));
    Some(a)
}
/// `addRig(anim, def, name)`: a new rig on mesh definition `def` (no bones yet; setBone adds them). The default name is
/// "Armature <n>" (the page names it in its words).
pub fn add_rig(anim: &Value, def: &Value, name: &Value) -> Value {
    let Some(def) = def.as_str().filter(|d| def_re_ok(d)) else { return anim.clone() };
    if field(anim, "rigs").len() >= LIM_RIGS {
        return anim.clone();
    }
    let mut a = copy(anim);
    let mut rigs: Vec<Value> = field(&a, "rigs").to_vec();
    let mut n = 1;
    while rigs.iter().any(|r| str_f(r, "id") == format!("r{n}")) {
        n += 1;
    }
    let nm = clean_name(name);
    rigs.push(json!({ "id": format!("r{n}"), "name": if nm.is_empty() { format!("Armature {n}") } else { nm }, "def": def, "mode": "lbs", "bones": [], "pose": {} }));
    set(&mut a, "rigs", Value::Array(rigs));
    a
}
/// `rigsOf(anim)` ids: the last rig's id (what `addRig` made)
pub fn last_rig_id(anim: &Value) -> Option<String> {
    field(anim, "rigs").last().map(|r| str_f(r, "id").to_string())
}
/// `setRig(anim, id, patch)`
pub fn set_rig(anim: &Value, id: &Value, patch: &Value) -> Value {
    with_rig(anim, id, |r| {
        if let Some(v) = patch.get("name") {
            set(r, "name", v.clone());
        }
        if let Some(v) = patch.get("mode") {
            set(r, "mode", v.clone());
        }
        true
    })
    .unwrap_or_else(|| anim.clone())
}
/// `removeRig(anim, id)`
pub fn remove_rig(anim: &Value, id: &Value) -> Value {
    if !field(anim, "rigs").iter().any(|r| r.get("id") == Some(id)) {
        return anim.clone();
    }
    let mut a = copy(anim);
    let rigs: Vec<Value> = field(&a, "rigs").iter().filter(|r| r.get("id") != Some(id)).cloned().collect();
    if rigs.is_empty() {
        del(&mut a, "rigs");
    } else {
        set(&mut a, "rigs", Value::Array(rigs));
    }
    if a.get("props").is_some_and(truthy) {
        let pre = format!("bone:{}/", js_string(id));
        let props: Vec<Value> = field(&a, "props").iter().filter(|p| !str_f(p, "target").starts_with(&pre)).cloned().collect();
        set(&mut a, "props", Value::Array(props));
        tidy(&mut a);
    }
    a
}
/// `setBone(anim, rig, bone)`: add or change a bone (by id).
pub fn set_bone(anim: &Value, rig: &Value, bone: &Value) -> Value {
    let Some(mut c) = clean_bone(bone) else { return anim.clone() };
    with_rig(anim, rig, |r| {
        let mut bones: Vec<Value> = field(r, "bones").to_vec();
        let i = bones.iter().position(|b| str_f(b, "id") == str_f(&c, "id"));
        if i.is_none() && bones.len() >= LIM_BONES {
            return false;
        }
        if str_f(&c, "parent") == str_f(&c, "id") {
            set(&mut c, "parent", Value::String(String::new()));
        }
        match i {
            Some(i) => bones[i] = c.clone(),
            None => bones.push(c.clone()),
        }
        set(r, "bones", Value::Array(bones));
        true
    })
    .unwrap_or_else(|| anim.clone())
}
/// `removeBone(anim, rig, id)`: remove a bone: its children hang from its parent; its pose and tracks go (its weight layer is
/// the page's).
pub fn remove_bone(anim: &Value, rig: &Value, id: &Value) -> Value {
    let changed = with_rig(anim, rig, |r| {
        let bones: Vec<Value> = field(r, "bones").to_vec();
        let Some(b) = bones.iter().find(|x| x.get("id") == Some(id)) else { return false };
        let bparent = b.get("parent").cloned().unwrap_or(Value::Null);
        let mut nb: Vec<Value> = Vec::new();
        for mut x in bones.iter().cloned() {
            if x.get("parent") == Some(id) {
                set(&mut x, "parent", bparent.clone());
            }
            if x.get("id") != Some(id) {
                nb.push(x);
            }
        }
        set(r, "bones", Value::Array(nb));
        if let Some(p) = r.get_mut("pose") {
            if let Some(k) = id.as_str() {
                del(p, k);
            }
        }
        true
    });
    match changed {
        None => anim.clone(),
        Some(mut a) => {
            if a.get("props").is_some_and(truthy) {
                let target = format!("bone:{}/{}", js_string(rig), js_string(id));
                let props: Vec<Value> = field(&a, "props").iter().filter(|p| str_f(p, "target") != target).cloned().collect();
                set(&mut a, "props", Value::Array(props));
                tidy(&mut a);
            }
            a
        }
    }
}
/// `setPose(anim, rig, bone, p)`: a bone's pose where no track sets it (each part optional).
pub fn set_pose(anim: &Value, rig: &Value, bone: &Value, p: &Value) -> Value {
    with_rig(anim, rig, |r| {
        if !field(r, "bones").iter().any(|b| b.get("id") == Some(bone)) {
            return false;
        }
        let Some(c) = clean_pose_of(p) else { return false };
        let key = js_string(bone);
        let cur = r.get("pose").and_then(|po| po.get(&key)).cloned().unwrap_or_else(|| json!({}));
        let merged = spread(&cur, &c);
        match r.get_mut("pose") {
            Some(po) => set(po, &key, merged),
            None => set(r, "pose", json!({ key: merged })),
        }
        true
    })
    .unwrap_or_else(|| anim.clone())
}
/// `clearPose(anim, rig)`
pub fn clear_pose(anim: &Value, rig: &Value) -> Value {
    with_rig(anim, rig, |r| {
        set(r, "pose", json!({}));
        true
    })
    .unwrap_or_else(|| anim.clone())
}
/// `bonePose(vals, rig, bone)`: a bone's pose out of propsAt's map (location, rotation, scale).
pub fn bone_pose(vals: &OMap<Vec<f64>>, rig: &str, bone: &str) -> ([f64; 3], [f64; 3], [f64; 3]) {
    let k = format!("bone:{rig}/{bone}|");
    let g = |p: &str, d: [f64; 3]| -> [f64; 3] {
        match vals.get(&format!("{k}{p}")) {
            Some(v) => {
                [v.first().copied().unwrap_or(f64::NAN), v.get(1).copied().unwrap_or(f64::NAN), v.get(2).copied().unwrap_or(f64::NAN)]
            }
            None => d,
        }
    };
    (g("location", [0.0; 3]), g("rotation", [0.0; 3]), g("scale", [1.0; 3]))
}

// ---- constraints (0.7 AN.3): the data; anim/constraints.js solves them ----

/// `cleanTarget(x)`
pub fn clean_target(x: &Value) -> Option<Value> {
    if !x.is_object() {
        return None;
    }
    match str_f(x, "kind") {
        "obj" if x.get("path").is_some_and(is_path) => {
            Some(json!({ "kind": "obj", "path": x.get("path").cloned().unwrap_or(Value::Null) }))
        }
        "bone"
            if x.get("rig").and_then(Value::as_str).is_some_and(rig_id_ok)
                && x.get("bone").and_then(Value::as_str).is_some_and(bone_id_ok) =>
        {
            Some(
                json!({ "kind": "bone", "rig": x.get("rig").cloned().unwrap_or(Value::Null), "bone": x.get("bone").cloned().unwrap_or(Value::Null) }),
            )
        }
        "point" if x.get("p").is_some_and(is_pt) => Some(json!({ "kind": "point", "p": x.get("p").cloned().unwrap_or(Value::Null) })),
        _ => None,
    }
}
/// `cleanRange(r)`
pub fn clean_range(r: Option<&Value>) -> Value {
    match r.and_then(Value::as_array).filter(|a| a.len() == 3) {
        Some(a) => Value::Array(
            a.iter()
                .map(|x| {
                    let ok = x.as_array().filter(|p| p.len() == 2).and_then(|p| {
                        let (lo, hi) = (fin(p.first())?, fin(p.get(1))?);
                        if lo <= hi && lo.abs() < 1e9 && hi.abs() < 1e9 { Some(json!([p[0].clone(), p[1].clone()])) } else { None }
                    });
                    ok.unwrap_or(Value::Null)
                })
                .collect(),
        ),
        None => json!([null, null, null]),
    }
}
/// `cleanConstraint(c)`
pub fn clean_constraint(c: &Value) -> Option<Value> {
    let id = c.get("id")?.as_str().filter(|s| cns_id_ok(s))?;
    let owner = c.get("owner")?.as_str().filter(|s| owner_ok(s))?;
    let ty = c.get("type")?.as_str().filter(|t| CONSTRAINT_TYPES.contains(t))?;
    let bone = owner.starts_with("bone:");
    if (ty == "ik" && !bone) || (ty == "path" && bone) {
        return None;
    }
    let null = Value::Null;
    let mut out = json!({
        "id": id, "name": clean_name(c.get("name").unwrap_or(&null)), "owner": owner, "type": ty,
        "target": clean_target(c.get("target").unwrap_or(&null)).unwrap_or(Value::Null),
        "influence": jn(fin(c.get("influence")).map_or(1.0, |x| clamp(x, 0.0, 1.0))), "on": !is_false(c.get("on"))
    });
    let int_or =
        |k: &str, lo: f64, hi: f64, d: f64| c.get(k).and_then(Value::as_f64).filter(|x| js::is_integer(*x)).map_or(d, |x| clamp(x, lo, hi));
    if ty == "ik" {
        set(&mut out, "chain", jn(int_or("chain", 1.0, 16.0, 2.0)));
        set(&mut out, "iterations", jn(int_or("iterations", 1.0, 50.0, 12.0)));
        set(&mut out, "pole", clean_target(c.get("pole").unwrap_or(&null)).unwrap_or(Value::Null));
    }
    if ty == "lookat" || ty == "path" {
        set(&mut out, "axis", Value::String(pick(&AXES, c.get("axis").unwrap_or(&null), "+y")));
        set(&mut out, "up", Value::String(pick(&AXES, c.get("up").unwrap_or(&null), "+z")));
    }
    let sub = |k: &str, f: &str| c.get(k).and_then(|m| m.get(f));
    if ty == "copy" {
        set(
            &mut out,
            "mix",
            json!({ "location": !is_false(sub("mix", "location")), "rotation": !is_false(sub("mix", "rotation")), "scale": is_true(sub("mix", "scale")) }),
        );
    }
    if ty == "limit" {
        set(
            &mut out,
            "limits",
            json!({ "location": clean_range(sub("limits", "location")), "rotation": clean_range(sub("limits", "rotation")), "scale": clean_range(sub("limits", "scale")) }),
        );
    }
    if ty == "childof" {
        set(&mut out, "inverse", c.get("inverse").filter(|m| is_matrix(m)).cloned().unwrap_or(Value::Null));
    }
    if ty == "path" {
        set(&mut out, "offset", jn(fin(c.get("offset")).map_or(0.0, |x| clamp(x, 0.0, 1.0))));
        set(&mut out, "follow", Value::Bool(!is_false(c.get("follow"))));
    }
    Some(out)
}
/// `constraintsOf(anim, owner)`
pub fn constraints_of(anim: &Value, owner: Option<&str>) -> Vec<Value> {
    field(anim, "constraints").iter().filter(|c| owner.is_none_or(|o| str_f(c, "owner") == o)).cloned().collect()
}
/// `addConstraint(anim, owner, type, patch)`: its id is the last constraint's.
pub fn add_constraint(anim: &Value, owner: &Value, ty: &Value, patch: &Value) -> Value {
    let list = field(anim, "constraints");
    if list.len() >= LIM_TRACKS {
        return anim.clone();
    }
    let mut n = 1;
    while list.iter().any(|c| str_f(c, "id") == format!("n{n}")) {
        n += 1;
    }
    let mut merged = spread(&json!({}), patch);
    set(&mut merged, "id", Value::String(format!("n{n}")));
    set(&mut merged, "owner", owner.clone());
    set(&mut merged, "type", ty.clone());
    let Some(c) = clean_constraint(&merged) else { return anim.clone() };
    let mut a = copy(anim);
    let mut cs = list.to_vec();
    cs.push(c);
    set(&mut a, "constraints", Value::Array(cs));
    a
}
/// `setConstraint(anim, id, patch)`
pub fn set_constraint(anim: &Value, id: &Value, patch: &Value) -> Value {
    let list = field(anim, "constraints");
    let Some(i) = list.iter().position(|c| c.get("id") == Some(id)) else { return anim.clone() };
    let cur = &list[i];
    let mut merged = spread(cur, patch);
    set(&mut merged, "id", id.clone());
    set(&mut merged, "owner", cur.get("owner").cloned().unwrap_or(Value::Null));
    set(&mut merged, "type", cur.get("type").cloned().unwrap_or(Value::Null));
    let Some(c) = clean_constraint(&merged) else { return anim.clone() };
    let mut a = copy(anim);
    let mut cs = list.to_vec();
    cs[i] = c;
    set(&mut a, "constraints", Value::Array(cs));
    a
}
/// `removeConstraint(anim, id)`
pub fn remove_constraint(anim: &Value, id: &Value) -> Value {
    if !field(anim, "constraints").iter().any(|c| c.get("id") == Some(id)) {
        return anim.clone();
    }
    let mut a = copy(anim);
    let cs: Vec<Value> = field(&a, "constraints").iter().filter(|c| c.get("id") != Some(id)).cloned().collect();
    if cs.is_empty() {
        del(&mut a, "constraints");
    } else {
        set(&mut a, "constraints", Value::Array(cs));
    }
    if a.get("props").is_some_and(truthy) {
        let target = format!("cns:{}", js_string(id));
        let props: Vec<Value> = field(&a, "props").iter().filter(|p| str_f(p, "target") != target).cloned().collect();
        set(&mut a, "props", Value::Array(props));
        tidy(&mut a);
    }
    a
}
/// `moveConstraint(anim, id, dir)`: move a constraint earlier (dir −1) or later (+1) among those of its owner (they run in
/// order).
pub fn move_constraint(anim: &Value, id: &Value, dir: f64) -> Value {
    let list = field(anim, "constraints");
    let Some(i) = list.iter().position(|c| c.get("id") == Some(id)) else { return anim.clone() };
    let step: i64 = if dir < 0.0 { -1 } else { 1 };
    let mut j = i as i64 + step;
    while j >= 0 && (j as usize) < list.len() && list[j as usize].get("owner") != list[i].get("owner") {
        j += step;
    }
    if j < 0 || j as usize >= list.len() {
        return anim.clone();
    }
    let mut a = copy(anim);
    let mut cs = list.to_vec();
    cs.swap(i, j as usize);
    set(&mut a, "constraints", Value::Array(cs));
    a
}
/// `setRest(anim, path, m)`: keep a placement's own matrix as its rest (once: an existing rest stays).
pub fn set_rest(anim: &Value, path: &Value, m: &Value) -> Value {
    if !is_path(path) || !is_matrix(m) || field(anim, "rests").iter().any(|r| path_key_v(field(r, "path")) == path_key_v(arr(path))) {
        return anim.clone();
    }
    let mut a = copy(anim);
    let mut rs = field(&a, "rests").to_vec();
    rs.push(json!({ "path": path.clone(), "m": m.clone() }));
    set(&mut a, "rests", Value::Array(rs));
    a
}

// ---- rigid bodies (0.7 AN.5): the settings; anim/physics.js simulates ----

/// `PHYSICS_DEFAULTS`
pub fn physics_defaults() -> Value {
    json!({ "gravity": [0, 0, -9.81], "ground": { "on": true, "z": 0 }, "from": 0, "to": 3, "substeps": 20, "bodies": [] })
}
/// `cleanPhysics(x)`: the animation's physics settings, checked (untrusted like the rest of a file); None = none.
pub fn clean_physics(x: &Value) -> Option<Value> {
    if !x.is_object() && !x.is_array() {
        return None;
    }
    let cl = |v: Option<&Value>, lo: f64, hi: f64, d: f64| fin(v).map_or(d, |v| clamp(v, lo, hi));
    let g = x.get("gravity").and_then(nums_of).filter(|g| g.len() == 3 && g.iter().all(|v| v.is_finite() && v.abs() < 1000.0));
    let gravity = match g {
        Some(_) => x.get("gravity").cloned().unwrap_or(Value::Null),
        None => json!([0, 0, -9.81]),
    };
    let mut bodies: Vec<Value> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    for b in field(x, "bodies").iter().take(500) {
        let Some(path) = b.get("path").filter(|p| is_path(p)) else { continue };
        let k = path_key_v(arr(path));
        if seen.contains(&k) {
            continue;
        }
        seen.push(k);
        bodies.push(json!({
            "path": path.clone(), "kind": if str_f(b, "kind") == "passive" { "passive" } else { "active" },
            "shape": if str_f(b, "shape") == "sphere" { "sphere" } else { "box" },
            "mass": jn(cl(b.get("mass"), 0.001, 1e6, 1.0)), "friction": jn(cl(b.get("friction"), 0.0, 2.0, 0.5)), "bounce": jn(cl(b.get("bounce"), 0.0, 1.0, 0.1))
        }));
    }
    let from = cl(x.get("from"), 0.0, 3600.0, 0.0);
    let to = js::max(from + 0.1, cl(x.get("to"), 0.0, 3600.0, 3.0));
    let ground = x.get("ground");
    Some(json!({
        "gravity": gravity,
        "ground": { "on": !is_false(ground.and_then(|g| g.get("on"))), "z": jn(cl(ground.and_then(|g| g.get("z")), -1e6, 1e6, 0.0)) },
        "from": jn(from), "to": jn(to), "substeps": jn(js::round(cl(x.get("substeps"), 1.0, 100.0, 20.0))), "bodies": bodies
    }))
}
/// `bodyOf(anim, path)`
pub fn body_of(anim: &Value, path: &Value) -> Option<Value> {
    let k = path_key_v(arr(path));
    anim.get("physics")?.get("bodies")?.as_array()?.iter().find(|b| path_key_v(field(b, "path")) == k).cloned()
}
/// `setPhysics(anim, patch)`
pub fn set_physics(anim: &Value, patch: &Value) -> Value {
    let cur = anim.get("physics").filter(|p| truthy(p)).cloned().unwrap_or_else(physics_defaults);
    let mut merged = spread(&cur, patch);
    let ground = spread(cur.get("ground").unwrap_or(&Value::Null), patch.get("ground").filter(|g| truthy(g)).unwrap_or(&Value::Null));
    set(&mut merged, "ground", ground);
    set(&mut merged, "bodies", cur.get("bodies").cloned().unwrap_or(Value::Null));
    let Some(next) = clean_physics(&merged) else { return anim.clone() };
    let mut a = copy(anim);
    set(&mut a, "physics", next);
    a
}
/// `setBody(anim, path, body)`: a placement's rigid body (made, changed, or removed with null).
pub fn set_body(anim: &Value, path: &Value, body: &Value) -> Value {
    let cur = anim.get("physics").filter(|p| truthy(p)).cloned().unwrap_or_else(physics_defaults);
    let pk = path_key_v(arr(path));
    let others: Vec<Value> = field(&cur, "bodies").iter().filter(|b| path_key_v(field(b, "path")) != pk).cloned().collect();
    let old = body_of(anim, path);
    let mut bodies = others;
    if truthy(body) {
        let mut nb = spread(&spread(&old.unwrap_or_else(|| json!({})), body), &json!({}));
        set(&mut nb, "path", path.clone());
        bodies.push(nb);
    }
    let mut merged = spread(&cur, &json!({}));
    set(&mut merged, "bodies", Value::Array(bodies));
    let next = clean_physics(&merged);
    let mut a = copy(anim);
    match next {
        Some(n) if !(field(&n, "bodies").is_empty() && !truthy(body)) => set(&mut a, "physics", n),
        _ => del(&mut a, "physics"),
    }
    a
}
