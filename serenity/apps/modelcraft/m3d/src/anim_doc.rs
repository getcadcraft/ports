//! `render/anim.js` — an animation on a timeline (0.6 LC.10; 0.7 AN.1 any property, curves, cycles, clips): a camera path,
//! object keyframes and property tracks. Ported from `modelcraft-0.17.0/app/render/anim.js` (shipped unchanged by
//! ModelCraft, BimCraft, CivilCraft and PartCraft; the shared home is this crate, which all four depend on). The data
//! parts (shape keys, drivers, armatures, constraints, rigid bodies) are in [`crate::anim_doc_data`], the driver
//! expressions in [`crate::anim_expr`], the matrix helpers in [`crate::anim_math`].
//!
//! The animation is a `serde_json::Value` (the document the JS passes around: `{ format: 'cadcraft-anim', version: 1, fps,
//! length, camera, objects, props?, rests?, actions?, clips?, shapes?, rigs?, constraints?, physics?, drivers? }`), so a
//! file's animation, a function's arguments and its answer are the JS values they were. Every editing function returns a
//! new animation (the input is left alone; where the JS returns its input unchanged, the answer is a copy of it).
//! `clean_anim` is what makes an untrusted animation safe; the other functions expect what it (or `empty_anim`) makes. Where
//! the JS would throw on a malformed animation (a missing array, a track without keys), these answer as if the missing part
//! were empty, or leave the input as it is.
//!
//! Differences from the JS, none of which changes an answer: `scaleKeys` multiplies handle lengths in arrays that the JS
//! shares with its input (so the JS also changes the input's handles; the port does not); `pasteKeys` with a handle mode
//! on a key the track refused does nothing where the JS throws.

use crate::anim_doc_data::{clean_constraint, clean_driver, clean_physics, clean_rig, clean_shape_key, id_ok, run_drivers_into};
use crate::anim_math::{M16, V3, compose, decompose, euler_to_quat, path_key, qmul, quat_to_euler, slerp};
use crate::js;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::OnceLock;

pub const FORMAT: &str = "cadcraft-anim";
pub const EASES: [&str; 5] = ["smooth", "linear", "stop", "hold", "bezier"];
pub const FPS: [f64; 4] = [24.0, 25.0, 30.0, 60.0];
pub const CYCLES: [&str; 4] = ["hold", "repeat", "pingpong", "offset"];
pub const HANDLE_MODES: [&str; 4] = ["auto", "vector", "aligned", "free"];
pub const BLENDS: [&str; 2] = ["replace", "add"];
pub const EXTENDS: [&str; 3] = ["none", "forward", "both"];
/// `LIMITS`
pub const LIM_LENGTH: f64 = 3600.0;
pub const LIM_KEYS: usize = 2000;
pub const LIM_TRACKS: usize = 500;
pub const LIM_PATH: usize = 32;
pub const LIM_SIZE: usize = 4;
pub const LIM_ACTIONS: usize = 50;
pub const LIM_CLIPS: usize = 200;
pub const LIM_VALUE: f64 = 1e9;
pub const LIM_SHAPES: usize = 200;
pub const LIM_DRIVERS: usize = 200;
pub const LIM_VARS: usize = 16;
pub const LIM_RIGS: usize = 20;
pub const LIM_BONES: usize = 256;

fn re(cell: &'static OnceLock<Option<regex::Regex>>, pat: &str, s: &str) -> bool {
    cell.get_or_init(|| regex::Regex::new(pat).ok()).as_ref().is_some_and(|r| r.is_match(s))
}
/// `TARGET_RE.test(s)`
pub fn target_ok(s: &str) -> bool {
    static R: OnceLock<Option<regex::Regex>> = OnceLock::new();
    re(
        &R,
        r"^(?:camera|render|light:[A-Za-z0-9_-]{1,40}|mat:[A-Za-z0-9_.:-]{1,80}|obj:[0-9]{1,16}(?:/[0-9]{1,16}){0,31}|shape:[A-Za-z0-9_-]{1,40}|bone:[A-Za-z0-9_-]{1,40}/[A-Za-z0-9_.-]{1,64}|cns:n[0-9]{1,3})$",
        s,
    )
}
/// `PROP_RE.test(s)`
pub fn prop_ok(s: &str) -> bool {
    static R: OnceLock<Option<regex::Regex>> = OnceLock::new();
    re(&R, r"^[a-z][a-z0-9_]{0,40}$", s)
}

// ------------------------------------------------------------------------------------------------------ small helpers

/// `Math.round(x * 1000) / 1000`
pub fn r3(x: f64) -> f64 {
    js::round(x * 1000.0) / 1000.0
}
/// `typeof x === 'number' && Number.isFinite(x)`
pub fn fin(v: Option<&Value>) -> Option<f64> {
    v.and_then(Value::as_f64).filter(|x| x.is_finite())
}
/// `Math.min(hi, Math.max(lo, x))`
pub fn clamp(x: f64, lo: f64, hi: f64) -> f64 {
    js::min(hi, js::max(lo, x))
}
/// A number as the JS would print it in JSON: whole numbers without a fraction.
pub fn jn(x: f64) -> Value {
    if x.is_finite() && x == x.trunc() && x.abs() < 9.0e15 { Value::from(x as i64) } else { Value::from(x) }
}
fn jv(v: &[f64]) -> Value {
    Value::Array(v.iter().map(|x| jn(*x)).collect())
}
/// JS truthiness of a value
pub fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(js::truthy),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}
/// `String(x)`
pub fn js_string(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => js::num_str(n.as_f64().unwrap_or(f64::NAN)),
        Value::String(s) => s.clone(),
        Value::Array(a) => a.iter().map(js_string).collect::<Vec<_>>().join(","),
        Value::Object(_) => "[object Object]".to_string(),
    }
}
/// `cleanName(s)`: control characters removed, trimmed, at most 80 UTF-16 units (undefined and null are '').
pub fn clean_name(v: &Value) -> String {
    let s: String = js_string(v).chars().filter(|c| !((*c as u32) < 0x20 || *c == '\u{7f}')).collect();
    js::slice16(js::trim(&s), 80)
}
/// `x.every(...)` on an array of numbers
fn nums_of(v: &Value) -> Option<Vec<f64>> {
    v.as_array()?.iter().map(|x| x.as_f64()).collect()
}
fn arr(v: &Value) -> &[Value] {
    v.as_array().map(|a| a.as_slice()).unwrap_or(&[])
}
fn field<'a>(v: &'a Value, k: &str) -> &'a [Value] {
    v.get(k).map(arr).unwrap_or(&[])
}
fn num_f(v: &Value, k: &str) -> f64 {
    v.get(k).and_then(Value::as_f64).unwrap_or(f64::NAN)
}
fn str_f<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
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
fn arr_mut<'a>(o: &'a mut Value, k: &str) -> Option<&'a mut Vec<Value>> {
    o.get_mut(k)?.as_array_mut()
}
/// `isPt(p)`
pub fn is_pt(p: &Value) -> bool {
    nums_of(p).is_some_and(|v| v.len() == 3 && v.iter().all(|x| x.is_finite() && x.abs() < 1e9))
}
/// `isMatrix(m)`
pub fn is_matrix(m: &Value) -> bool {
    nums_of(m).is_some_and(|v| v.len() == 16 && v.iter().all(|x| x.is_finite() && x.abs() < 1e9))
}
/// `isVec(v, n)`
pub fn is_vec(v: &Value, n: Option<usize>) -> bool {
    nums_of(v).is_some_and(|a| {
        !a.is_empty() && a.len() <= LIM_SIZE && n.is_none_or(|n| a.len() == n) && a.iter().all(|x| x.is_finite() && x.abs() < LIM_VALUE)
    })
}
/// `isPath(p)`
pub fn is_path(p: &Value) -> bool {
    nums_of(p).is_some_and(|a| !a.is_empty() && a.len() <= LIM_PATH && a.iter().all(|x| js::is_integer(*x) && *x >= 0.0))
}
/// `pick(list, x, d)`
pub fn pick(list: &[&str], x: &Value, d: &str) -> String {
    match x.as_str() {
        Some(s) if list.contains(&s) => s.to_string(),
        _ => d.to_string(),
    }
}
/// `cleanEase(e)`
pub fn clean_ease(e: &Value) -> String {
    pick(&EASES, e, "smooth")
}
/// `pathKey(path)` for an array of values (`path.join('/')`)
pub fn path_key_v(path: &[Value]) -> String {
    path.iter().map(js_string).collect::<Vec<_>>().join("/")
}
fn kt(k: &Value) -> f64 {
    num_f(k, "t")
}
fn find_key(keys: &[Value], t: f64) -> Option<usize> {
    keys.iter().position(|k| kt(k) == t)
}
fn keys_of(o: &Value) -> Vec<Value> {
    field(o, "keys").to_vec()
}

/// `emptyAnim(length, fps)`
pub fn empty_anim(length: f64, fps: f64) -> Value {
    json!({
        "format": FORMAT, "version": 1, "fps": jn(if FPS.contains(&fps) { fps } else { 30.0 }),
        "length": jn(clamp(r3(length), 0.5, LIM_LENGTH)), "camera": [], "objects": []
    })
}

/// `cleanCam(c)`: a camera made safe, or None.
pub fn clean_cam(c: &Value) -> Option<Value> {
    let eye = c.get("eye")?;
    let target = c.get("target")?;
    if !is_pt(eye) || !is_pt(target) {
        return None;
    }
    let (e, t) = (nums_of(eye)?, nums_of(target)?);
    if js::hypot3(e[0] - t[0], e[1] - t[1], e[2] - t[2]) < 1e-9 {
        return None;
    }
    let fov = fin(c.get("fov")).map_or(35.0, |x| clamp(x, 10.0, 120.0));
    let height = fin(c.get("height")).map_or(10.0, |x| clamp(x, 1e-6, 1e7));
    let persp = c.get("persp") != Some(&Value::Bool(false));
    Some(json!({ "eye": eye.clone(), "target": target.clone(), "fov": jn(fov), "persp": persp, "height": jn(height) }))
}

/// `sortKeys(keys)`: by time (stable), a later key at the same time replacing the earlier one.
pub fn sort_keys(mut keys: Vec<Value>) -> Vec<Value> {
    keys.sort_by(|a, b| kt(a).partial_cmp(&kt(b)).unwrap_or(std::cmp::Ordering::Equal));
    let mut out: Vec<Value> = Vec::with_capacity(keys.len());
    for k in keys {
        match out.last_mut() {
            Some(last) if kt(last) == kt(&k) => *last = k,
            _ => out.push(k),
        }
    }
    out
}
/// `cleanCycle(c)`: `{before, after}` or None when both ends hold.
pub fn clean_cycle(c: &Value) -> Option<Value> {
    if !c.is_object() {
        return None;
    }
    let before = pick(&CYCLES, c.get("before").unwrap_or(&Value::Null), "hold");
    let after = pick(&CYCLES, c.get("after").unwrap_or(&Value::Null), "hold");
    if before == "hold" && after == "hold" { None } else { Some(json!({ "before": before, "after": after })) }
}
/// `cleanHandle(h, n, side)`
pub fn clean_handle(h: &Value, n: usize, side: i32) -> Option<Value> {
    let v = nums_of(h)?;
    if v.len() == n + 1 && v.iter().all(|x| x.is_finite() && x.abs() < LIM_VALUE) && (if side < 0 { v[0] <= 0.0 } else { v[0] >= 0.0 }) {
        Some(h.clone())
    } else {
        None
    }
}
/// `cleanPropKey(k, n, time)`; `time(k && k.t)` → the key's time or None.
pub fn clean_prop_key(k: &Value, n: usize, time: &dyn Fn(Option<&Value>) -> Option<f64>) -> Option<Value> {
    let t = time(k.get("t"))?;
    let kv = k.get("v")?;
    if !is_vec(kv, Some(n)) {
        return None;
    }
    let mut out = json!({ "t": jn(t), "v": kv.clone(), "ease": clean_ease(k.get("ease").unwrap_or(&Value::Null)) });
    let hm = pick(&HANDLE_MODES, k.get("hm").unwrap_or(&Value::Null), "auto");
    if hm != "auto" {
        set(&mut out, "hm", Value::String(hm.clone()));
    }
    if hm == "aligned" || hm == "free" {
        if let Some(hl) = clean_handle(k.get("hl").unwrap_or(&Value::Null), n, -1) {
            set(&mut out, "hl", hl);
        }
        if let Some(hr) = clean_handle(k.get("hr").unwrap_or(&Value::Null), n, 1) {
            set(&mut out, "hr", hr);
        }
    }
    Some(out)
}
fn clean_prop_track(p: &Value, time: &dyn Fn(Option<&Value>) -> Option<f64>) -> Option<Value> {
    let target = p.get("target")?.as_str()?;
    let prop = p.get("prop")?.as_str()?;
    if !target_ok(target) || !prop_ok(prop) {
        return None;
    }
    let keys = p.get("keys")?.as_array()?;
    let first = keys.iter().find(|k| k.get("v").is_some_and(|v| is_vec(v, None)))?;
    let n = arr(first.get("v")?).len();
    let ks: Vec<Value> = keys.iter().take(LIM_KEYS).filter_map(|k| clean_prop_key(k, n, time)).collect();
    if ks.is_empty() {
        return None;
    }
    let mut out =
        json!({ "target": target, "prop": prop, "name": clean_name(p.get("name").unwrap_or(&Value::Null)), "keys": sort_keys(ks) });
    if let Some(cy) = clean_cycle(p.get("cycle").unwrap_or(&Value::Null)) {
        set(&mut out, "cycle", cy);
    }
    Some(out)
}
fn clean_objects(list: &Value, time: &dyn Fn(Option<&Value>) -> Option<f64>) -> Vec<Value> {
    let mut out = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    for o in arr(list).iter().take(LIM_TRACKS) {
        let Some(path) = o.get("path").filter(|p| is_path(p)) else { continue };
        let key = path_key_v(arr(path));
        if seen.contains(&key) {
            continue;
        }
        let mut ks = Vec::new();
        for k in field(o, "keys").iter().take(LIM_KEYS) {
            let t = time(k.get("t"));
            if let (Some(t), Some(m)) = (t, k.get("m").filter(|m| is_matrix(m))) {
                ks.push(json!({ "t": jn(t), "m": m.clone(), "ease": clean_ease(k.get("ease").unwrap_or(&Value::Null)) }));
            }
        }
        if ks.is_empty() {
            continue;
        }
        seen.push(key);
        let mut tr = json!({ "path": path.clone(), "name": clean_name(o.get("name").unwrap_or(&Value::Null)), "keys": sort_keys(ks) });
        if let Some(cy) = clean_cycle(o.get("cycle").unwrap_or(&Value::Null)) {
            set(&mut tr, "cycle", cy);
        }
        out.push(tr);
    }
    out
}
fn clean_props(list: &Value, time: &dyn Fn(Option<&Value>) -> Option<f64>) -> Vec<Value> {
    let mut out = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    for p in arr(list).iter().take(LIM_TRACKS) {
        let Some(c) = clean_prop_track(p, time) else { continue };
        let k = format!("{}|{}", str_f(&c, "target"), str_f(&c, "prop"));
        if seen.contains(&k) {
            continue;
        }
        seen.push(k);
        out.push(c);
    }
    out
}
fn def_ok(s: &str) -> bool {
    static R: OnceLock<Option<regex::Regex>> = OnceLock::new();
    re(&R, r"^[A-Za-z0-9_-]{1,40}$", s)
}
/// `DEF_RE.test(s)`
pub fn def_re_ok(s: &str) -> bool {
    def_ok(s)
}

/// `cleanAnim(a)`: a file's animation, checked (it is untrusted): unknown keys dropped, numbers range-checked, keys sorted.
/// None = nothing usable.
pub fn clean_anim(a: &Value) -> Option<Value> {
    if !a.is_object() || a.get("format").and_then(Value::as_str) != Some(FORMAT) || a.get("version").and_then(Value::as_f64) != Some(1.0) {
        return None;
    }
    let len = fin(a.get("length")).unwrap_or(10.0);
    let fps = a.get("fps").and_then(Value::as_f64).unwrap_or(f64::NAN);
    let mut out = empty_anim(len, fps);
    let l = num_f(&out, "length");
    let time = move |t: Option<&Value>| fin(t).filter(|t| *t >= 0.0 && *t <= l + 1e-9).map(r3);
    if let Some(cam) = a.get("camera").and_then(Value::as_array) {
        let mut ks = Vec::new();
        for k in cam.iter().take(LIM_KEYS) {
            let t = time(k.get("t"));
            let c = k.get("cam").and_then(clean_cam);
            if let (Some(t), Some(c)) = (t, c) {
                ks.push(json!({ "t": jn(t), "cam": c, "ease": clean_ease(k.get("ease").unwrap_or(&Value::Null)) }));
            }
        }
        set(&mut out, "camera", Value::Array(sort_keys(ks)));
    }
    set(&mut out, "objects", Value::Array(clean_objects(a.get("objects").unwrap_or(&Value::Null), &time)));
    // 0.7 AN.1: written only when there is something, so a file without them reads back as it was
    let props = clean_props(a.get("props").unwrap_or(&Value::Null), &time);
    if !props.is_empty() {
        set(&mut out, "props", Value::Array(props));
    }
    if let Some(cy) = clean_cycle(a.get("cameraCycle").unwrap_or(&Value::Null)) {
        set(&mut out, "cameraCycle", cy);
    }
    if let Some(rests) = a.get("rests").and_then(Value::as_array) {
        let mut rs: Vec<Value> = Vec::new();
        let mut seen: Vec<String> = Vec::new();
        for r in rests.iter().take(LIM_TRACKS) {
            if let (Some(p), Some(m)) = (r.get("path").filter(|p| is_path(p)), r.get("m").filter(|m| is_matrix(m))) {
                let k = path_key_v(arr(p));
                if !seen.contains(&k) {
                    seen.push(k);
                    rs.push(json!({ "path": p.clone(), "m": m.clone() }));
                }
            }
        }
        if !rs.is_empty() {
            set(&mut out, "rests", Value::Array(rs));
        }
    }
    // 0.7 AN.4: shape keys and drivers
    if let Some(shapes) = a.get("shapes").and_then(Value::as_array) {
        let mut out2: Vec<Value> = Vec::new();
        let mut defs: Vec<String> = Vec::new();
        for sh in shapes.iter().take(LIM_TRACKS) {
            let Some(def) = sh.get("def").and_then(Value::as_str).filter(|d| def_ok(d) && !defs.iter().any(|x| x == d)) else { continue };
            let Some(skeys) = sh.get("keys").and_then(Value::as_array) else { continue };
            let mut keys: Vec<Value> = Vec::new();
            let mut ids: Vec<String> = Vec::new();
            for k in skeys.iter().take(LIM_SHAPES) {
                if let Some(c) = clean_shape_key(k) {
                    let id = str_f(&c, "id").to_string();
                    if !ids.contains(&id) {
                        ids.push(id);
                        keys.push(c);
                    }
                }
            }
            if keys.is_empty() {
                continue;
            }
            defs.push(def.to_string());
            out2.push(json!({ "def": def, "keys": keys }));
        }
        if !out2.is_empty() {
            set(&mut out, "shapes", Value::Array(out2));
        }
    }
    if let Some(rigs) = a.get("rigs").and_then(Value::as_array) {
        let mut rs: Vec<Value> = Vec::new();
        let mut ids: Vec<String> = Vec::new();
        for r in rigs.iter().take(LIM_RIGS) {
            if let Some(c) = clean_rig(r) {
                let id = str_f(&c, "id").to_string();
                if !ids.contains(&id) {
                    ids.push(id);
                    rs.push(c);
                }
            }
        }
        if !rs.is_empty() {
            set(&mut out, "rigs", Value::Array(rs));
        }
    }
    if let Some(cons) = a.get("constraints").and_then(Value::as_array) {
        let mut cs: Vec<Value> = Vec::new();
        let mut ids: Vec<String> = Vec::new();
        for c in cons.iter().take(LIM_TRACKS) {
            if let Some(x) = clean_constraint(c) {
                let id = str_f(&x, "id").to_string();
                if !ids.contains(&id) {
                    ids.push(id);
                    cs.push(x);
                }
            }
        }
        if !cs.is_empty() {
            set(&mut out, "constraints", Value::Array(cs));
        }
    }
    if let Some(ph) = clean_physics(a.get("physics").unwrap_or(&Value::Null)) {
        set(&mut out, "physics", ph);
    }
    if let Some(drivers) = a.get("drivers").and_then(Value::as_array) {
        let mut ds: Vec<Value> = Vec::new();
        let mut seen: Vec<String> = Vec::new();
        for d in drivers.iter().take(LIM_DRIVERS) {
            if let Some(c) = clean_driver(d) {
                let k = format!("{}|{}", str_f(&c, "target"), str_f(&c, "prop"));
                if !seen.contains(&k) {
                    seen.push(k);
                    ds.push(c);
                }
            }
        }
        if !ds.is_empty() {
            set(&mut out, "drivers", Value::Array(ds));
        }
    }
    if let Some(actions) = a.get("actions").and_then(Value::as_array) {
        let mut acts: Vec<Value> = Vec::new();
        let mut ids: Vec<String> = Vec::new();
        // an action's keys are its own times
        let any_time = |t: Option<&Value>| fin(t).filter(|t| *t >= 0.0 && *t <= LIM_LENGTH).map(r3);
        for x in actions.iter().take(LIM_ACTIONS) {
            let Some(id) = x.get("id").and_then(Value::as_str).filter(|i| id_ok(i) && !ids.iter().any(|y| y == i)) else { continue };
            let objects = clean_objects(x.get("objects").unwrap_or(&Value::Null), &any_time);
            let props: Vec<Value> = clean_props(x.get("props").unwrap_or(&Value::Null), &any_time)
                .into_iter()
                .filter(|p| str_f(p, "target") != "camera" && str_f(p, "target") != "render")
                .collect();
            if objects.is_empty() && props.is_empty() {
                continue;
            }
            ids.push(id.to_string());
            acts.push(json!({ "id": id, "name": clean_name(x.get("name").unwrap_or(&Value::Null)), "objects": objects, "props": props }));
        }
        if !acts.is_empty() {
            set(&mut out, "actions", Value::Array(acts.clone()));
        }
        if let Some(clips_in) = a.get("clips").and_then(Value::as_array) {
            if !acts.is_empty() {
                let mut clips: Vec<Value> = Vec::new();
                let mut cids: Vec<String> = Vec::new();
                for c in clips_in.iter().take(LIM_CLIPS) {
                    let act = c.get("action").and_then(|a| acts.iter().find(|x| x.get("id") == Some(a)));
                    let Some(act) = act else { continue };
                    let Some(cid) = c.get("id").and_then(Value::as_str).filter(|i| id_ok(i) && !cids.iter().any(|y| y == i)) else {
                        continue;
                    };
                    cids.push(cid.to_string());
                    clips.push(clean_clip(c, act));
                }
                if !clips.is_empty() {
                    set(&mut out, "clips", Value::Array(clips));
                }
            }
        }
    }
    Some(out)
}

/// `actionRange(act)`: the first and last key time of an action's tracks, [0, 0] when it has none.
pub fn action_range(act: &Value) -> (f64, f64) {
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for tr in field(act, "objects").iter().chain(field(act, "props")) {
        for k in field(tr, "keys") {
            lo = js::min(lo, kt(k));
            hi = js::max(hi, kt(k));
        }
    }
    if lo <= hi { (lo, hi) } else { (0.0, 0.0) }
}
/// `cleanClip(c, act)`
pub fn clean_clip(c: &Value, act: &Value) -> Value {
    let (lo, hi) = action_range(act);
    let mut from = fin(c.get("from")).map_or(lo, |x| clamp(r3(x), lo, hi));
    let mut to = fin(c.get("to")).map_or(hi, |x| clamp(r3(x), lo, hi));
    if to < from {
        std::mem::swap(&mut from, &mut to);
    }
    let name = clean_name(c.get("name").unwrap_or(&Value::Null));
    let name = if name.is_empty() { act.get("name").cloned().unwrap_or(Value::Null) } else { Value::String(name) };
    json!({
        "id": c.get("id").cloned().unwrap_or(Value::Null), "name": name, "action": act.get("id").cloned().unwrap_or(Value::Null),
        "start": jn(fin(c.get("start")).map_or(0.0, |x| clamp(r3(x), 0.0, LIM_LENGTH))), "from": jn(from), "to": jn(to),
        "scale": jn(fin(c.get("scale")).map_or(1.0, |x| clamp(x, 0.01, 100.0))),
        "repeat": jn(fin(c.get("repeat")).map_or(1.0, |x| clamp(x, 0.01, 1000.0))),
        "blend": pick(&BLENDS, c.get("blend").unwrap_or(&Value::Null), "replace"),
        "influence": jn(fin(c.get("influence")).map_or(1.0, |x| clamp(x, 0.0, 1.0))),
        "mute": c.get("mute") == Some(&Value::Bool(true)),
        "extend": pick(&EXTENDS, c.get("extend").unwrap_or(&Value::Null), "forward"),
    })
}

// ---- editing (each returns a new animation; the input is left alone) ----

/// `grow(a, t)`
fn grow(a: &mut Value, t: f64) {
    if t > num_f(a, "length") {
        set(a, "length", jn(clamp(r3(t), 0.5, LIM_LENGTH)));
    }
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
fn ease_or(ease: &Value, old: Option<&Value>, d: &str) -> String {
    if !ease.is_null() {
        return clean_ease(ease);
    }
    match old {
        Some(o) => clean_ease(o.get("ease").unwrap_or(&Value::Null)),
        None => d.to_string(),
    }
}

/// `setCameraKey(anim, t, cam, ease)`
pub fn set_camera_key(anim: &Value, t: f64, cam: &Value, ease: &Value) -> Value {
    let Some(c) = clean_cam(cam) else { return anim.clone() };
    if !t.is_finite() || !(0.0..=LIM_LENGTH).contains(&t) {
        return anim.clone();
    }
    let mut a = anim.clone();
    let at = r3(t);
    let old = field(&a, "camera").iter().find(|k| kt(k) == at).cloned();
    let e = ease_or(ease, old.as_ref(), "smooth");
    let mut ks = field(&a, "camera").to_vec();
    ks.push(json!({ "t": jn(at), "cam": c, "ease": e }));
    set(&mut a, "camera", Value::Array(sort_keys(ks)));
    grow(&mut a, at);
    a
}

/// `setObjectKey(anim, path, name, t, m, ease)`
pub fn set_object_key(anim: &Value, path: &Value, name: &Value, t: f64, m: &Value, ease: &Value) -> Value {
    let Some(p) = path.as_array().filter(|p| !p.is_empty()) else { return anim.clone() };
    if !is_matrix(m) || !t.is_finite() || !(0.0..=LIM_LENGTH).contains(&t) {
        return anim.clone();
    }
    let mut a = anim.clone();
    let at = r3(t);
    let key = path_key_v(p);
    let idx = field(&a, "objects").iter().position(|x| path_key_v(field(x, "path")) == key);
    let objects = match arr_mut(&mut a, "objects") {
        Some(o) => o,
        None => return anim.clone(),
    };
    let i = match idx {
        Some(i) => {
            if truthy(name) {
                set(&mut objects[i], "name", Value::String(clean_name(name)));
            }
            i
        }
        None => {
            if objects.len() >= LIM_TRACKS {
                return anim.clone();
            }
            objects.push(json!({ "path": path.clone(), "name": clean_name(name), "keys": [] }));
            objects.len() - 1
        }
    };
    let keys = keys_of(&objects[i]);
    let old = keys.iter().find(|k| kt(k) == at).cloned();
    let e = ease_or(ease, old.as_ref(), "smooth");
    let mut ks = keys;
    ks.push(json!({ "t": jn(at), "m": m.clone(), "ease": e }));
    set(&mut objects[i], "keys", Value::Array(sort_keys(ks)));
    grow(&mut a, at);
    a
}

/// `findProp(anim, target, prop)`: the index of the property track, -1 when there is none.
pub fn find_prop(anim: &Value, target: &str, prop: &str) -> i64 {
    field(anim, "props").iter().position(|p| str_f(p, "target") == target && str_f(p, "prop") == prop).map_or(-1, |i| i as i64)
}

/// `setPropKey(anim, target, prop, t, v, ease, {name, rest})`: a key on a property track (made when missing). `v` is a
/// number or a list of 1–4 numbers, the same count on every key of a track. `rest` (obj: targets): the placement's matrix
/// before it moved, kept once per placement.
#[allow(clippy::too_many_arguments)]
pub fn set_prop_key(anim: &Value, target: &Value, prop: &Value, t: f64, v: &Value, ease: &Value, name: &Value, rest: &Value) -> Value {
    let vec = if v.is_number() { Value::Array(vec![v.clone()]) } else { v.clone() };
    let (Some(target), Some(prop)) = (target.as_str(), prop.as_str()) else { return anim.clone() };
    if !target_ok(target) || !prop_ok(prop) || !is_vec(&vec, None) || !t.is_finite() || !(0.0..=LIM_LENGTH).contains(&t) {
        return anim.clone();
    }
    let mut a = anim.clone();
    let at = r3(t);
    if a.get("props").is_none() {
        set(&mut a, "props", Value::Array(Vec::new()));
    }
    let n = arr(&vec).len();
    let Some(props) = arr_mut(&mut a, "props") else { return anim.clone() };
    let idx = props.iter().position(|p| str_f(p, "target") == target && str_f(p, "prop") == prop);
    let i = match idx {
        Some(i) => {
            if let Some(k0) = field(&props[i], "keys").first() {
                if arr(k0.get("v").unwrap_or(&Value::Null)).len() != n {
                    return anim.clone();
                }
            }
            if truthy(name) {
                set(&mut props[i], "name", Value::String(clean_name(name)));
            }
            i
        }
        None => {
            if props.len() >= LIM_TRACKS {
                return anim.clone();
            }
            props.push(json!({ "target": target, "prop": prop, "name": clean_name(name), "keys": [] }));
            props.len() - 1
        }
    };
    let keys = keys_of(&props[i]);
    let old = keys.iter().find(|k| kt(k) == at).cloned();
    let e = ease_or(ease, old.as_ref(), "bezier");
    let mut k = json!({ "t": jn(at), "v": vec.clone(), "ease": e });
    if let Some(o) = &old {
        if let Some(hm) = o.get("hm").filter(|h| truthy(h)) {
            set(&mut k, "hm", hm.clone());
            if let Some(hl) = o.get("hl").filter(|h| truthy(h)) {
                set(&mut k, "hl", hl.clone());
            }
            if let Some(hr) = o.get("hr").filter(|h| truthy(h)) {
                set(&mut k, "hr", hr.clone());
            }
        }
    }
    let mut ks = keys;
    ks.push(k);
    set(&mut props[i], "keys", Value::Array(sort_keys(ks)));
    if let (Some(p), true) = (target.strip_prefix("obj:"), is_matrix(rest)) {
        let path: Vec<Value> = p.split('/').map(|s| jn(js::str_num(s))).collect();
        let pk = path_key_v(&path);
        if a.get("rests").is_none() {
            set(&mut a, "rests", Value::Array(Vec::new()));
        }
        if let Some(rs) = arr_mut(&mut a, "rests") {
            if !rs.iter().any(|r| path_key_v(field(r, "path")) == pk) {
                rs.push(json!({ "path": path, "m": rest.clone() }));
            }
        }
    }
    grow(&mut a, at);
    a
}

/// A track address: 'camera', an object index, or 'p<i>' (a property track).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tr {
    Camera,
    Prop(usize),
    Obj(usize),
}
fn p_index(s: &str) -> Option<&str> {
    let d = s.strip_prefix('p')?;
    if !d.is_empty() && d.bytes().all(|c| c.is_ascii_digit()) { Some(d) } else { None }
}
fn obj_index(track: &Value) -> Option<usize> {
    match track {
        Value::Number(n) => {
            let x = n.as_f64()?;
            if x >= 0.0 && x == x.trunc() && x < 9.0e15 { Some(x as usize) } else { None }
        }
        Value::String(s) => {
            let i: usize = s.parse().ok()?;
            if i.to_string() == *s { Some(i) } else { None }
        }
        _ => None,
    }
}
/// `trackOf(a, track)`: which track, when it exists.
fn track_of(a: &Value, track: &Value) -> Option<Tr> {
    if track.as_str() == Some("camera") {
        return Some(Tr::Camera);
    }
    if let Some(d) = track.as_str().and_then(p_index) {
        let i: usize = d.parse().ok()?;
        return if i < field(a, "props").len() { Some(Tr::Prop(i)) } else { None };
    }
    let i = obj_index(track)?;
    if i < field(a, "objects").len() { Some(Tr::Obj(i)) } else { None }
}
fn tr_keys(a: &Value, tr: Tr) -> Vec<Value> {
    match tr {
        Tr::Camera => field(a, "camera").to_vec(),
        Tr::Prop(i) => field(a, "props").get(i).map(keys_of).unwrap_or_default(),
        Tr::Obj(i) => field(a, "objects").get(i).map(keys_of).unwrap_or_default(),
    }
}
/// the track object (None for the camera)
fn tr_obj(a: &mut Value, tr: Tr) -> Option<&mut Value> {
    match tr {
        Tr::Camera => None,
        Tr::Prop(i) => arr_mut(a, "props")?.get_mut(i),
        Tr::Obj(i) => arr_mut(a, "objects")?.get_mut(i),
    }
}
/// `x.set(ks)`: the keys of the track; a property or object track left with none is removed.
fn tr_set(a: &mut Value, tr: Tr, ks: Vec<Value>) {
    match tr {
        Tr::Camera => set(a, "camera", Value::Array(ks)),
        Tr::Prop(i) => {
            if !ks.is_empty() {
                if let Some(p) = tr_obj(a, tr) {
                    set(p, "keys", Value::Array(ks));
                }
            } else {
                if let Some(props) = arr_mut(a, "props") {
                    if i < props.len() {
                        props.remove(i);
                    }
                }
                tidy(a);
            }
        }
        Tr::Obj(i) => {
            if !ks.is_empty() {
                if let Some(o) = tr_obj(a, tr) {
                    set(o, "keys", Value::Array(ks));
                }
            } else if let Some(objects) = arr_mut(a, "objects") {
                // an object with no keys left no longer moves
                if i < objects.len() {
                    objects.remove(i);
                }
            }
        }
    }
}

/// `removeKey(anim, track, t)`
pub fn remove_key(anim: &Value, track: &Value, t: f64) -> Value {
    let mut a = anim.clone();
    let Some(x) = track_of(&a, track) else { return anim.clone() };
    let ks: Vec<Value> = tr_keys(&a, x).into_iter().filter(|k| kt(k) != r3(t)).collect();
    tr_set(&mut a, x, ks);
    a
}
/// `moveKey(anim, track, t, t2)`
pub fn move_key(anim: &Value, track: &Value, t: f64, t2: f64) -> Value {
    let mut a = anim.clone();
    let Some(x) = track_of(&a, track) else { return anim.clone() };
    if !t2.is_finite() {
        return anim.clone();
    }
    let mut ks = tr_keys(&a, x);
    let Some(i) = find_key(&ks, r3(t)) else { return anim.clone() };
    let nt = r3(clamp(t2, 0.0, LIM_LENGTH));
    set(&mut ks[i], "t", jn(nt));
    tr_set(&mut a, x, sort_keys(ks));
    grow(&mut a, nt);
    a
}
/// `setEase(anim, track, t, ease)`
pub fn set_ease(anim: &Value, track: &Value, t: f64, ease: &Value) -> Value {
    let mut a = anim.clone();
    let Some(x) = track_of(&a, track) else { return anim.clone() };
    let mut ks = tr_keys(&a, x);
    let Some(i) = find_key(&ks, r3(t)) else { return anim.clone() };
    set(&mut ks[i], "ease", Value::String(clean_ease(ease)));
    if let Some(o) = tr_set_in_place(&mut a, x, ks) {
        return o;
    }
    a
}
/// Replaces the keys of a track without the removal rule (the keys are the same ones, edited).
fn tr_set_in_place(a: &mut Value, tr: Tr, ks: Vec<Value>) -> Option<Value> {
    match tr {
        Tr::Camera => set(a, "camera", Value::Array(ks)),
        _ => {
            if let Some(o) = tr_obj(a, tr) {
                set(o, "keys", Value::Array(ks));
            }
        }
    }
    None
}
/// `removeTrack(anim, track)`
pub fn remove_track(anim: &Value, track: &Value) -> Value {
    let mut a = anim.clone();
    if track.as_str() == Some("camera") {
        set(&mut a, "camera", Value::Array(Vec::new()));
        del(&mut a, "cameraCycle");
    } else if let Some(d) = track.as_str().and_then(p_index) {
        if let (Ok(i), Some(props)) = (d.parse::<usize>(), arr_mut(&mut a, "props")) {
            if i < props.len() {
                props.remove(i);
            }
        }
        tidy(&mut a);
    } else if let Some(i) = obj_index(track) {
        if let Some(objects) = arr_mut(&mut a, "objects") {
            if i < objects.len() {
                objects.remove(i);
            }
        }
    }
    a
}
/// `retime(anim, length)`: stretch or squeeze every key to a new length (seconds).
pub fn retime(anim: &Value, length: f64) -> Value {
    if !length.is_finite() {
        return anim.clone();
    }
    let l = clamp(r3(length), 0.5, LIM_LENGTH);
    let k = l / num_f(anim, "length");
    let mut a = anim.clone();
    set(&mut a, "length", jn(l));
    let plain = |x: &Value| {
        let mut y = x.clone();
        set(&mut y, "t", jn(r3(kt(x) * k)));
        y
    };
    let stretch = |x: &Value| {
        let mut y = plain(x);
        for h in ["hl", "hr"] {
            if let Some(v) = x.get(h).filter(|v| truthy(v)) {
                let mut nv = arr(v).to_vec();
                if let Some(first) = nv.first().and_then(Value::as_f64) {
                    nv[0] = jn(first * k);
                }
                set(&mut y, h, Value::Array(nv));
            }
        }
        y
    };
    let cam: Vec<Value> = field(&a, "camera").iter().map(plain).collect();
    set(&mut a, "camera", Value::Array(sort_keys(cam)));
    for list in ["objects", "props"] {
        if let Some(tracks) = arr_mut(&mut a, list) {
            for o in tracks.iter_mut() {
                let ks: Vec<Value> = field(o, "keys").iter().map(stretch).collect();
                set(o, "keys", Value::Array(sort_keys(ks)));
            }
        }
    }
    if let Some(clips) = arr_mut(&mut a, "clips") {
        for c in clips.iter_mut() {
            let (start, scale) = (num_f(c, "start"), num_f(c, "scale"));
            set(c, "start", jn(r3(start * k)));
            set(c, "scale", jn(clamp(scale * k, 0.01, 100.0)));
        }
    }
    a
}

/// A property key's data for the handle functions.
struct PK {
    t: f64,
    ease: String,
    v: Vec<f64>,
    hm: String,
    hl: Option<Vec<f64>>,
    hr: Option<Vec<f64>>,
}
fn pkeys(track: &Value) -> Vec<PK> {
    field(track, "keys")
        .iter()
        .map(|k| PK {
            t: kt(k),
            ease: str_f(k, "ease").to_string(),
            v: k.get("v").and_then(nums_of).unwrap_or_default(),
            hm: str_f(k, "hm").to_string(),
            hl: k.get("hl").and_then(nums_of),
            hr: k.get("hr").and_then(nums_of),
        })
        .collect()
}

/// The Bézier handles of a property key as absolute points: `[t, v[]]` left and right.
#[derive(Clone, Debug, PartialEq)]
pub struct HandlePts {
    pub l: (f64, Vec<f64>),
    pub r: (f64, Vec<f64>),
}

/// a key as the interpolators see it: its time, its ease and the numbers that are interpolated
struct KV {
    t: f64,
    ease: String,
    val: Vec<f64>,
}
fn kvs_of_props(pk: &[PK]) -> Vec<KV> {
    pk.iter().map(|k| KV { t: k.t, ease: k.ease.clone(), val: k.v.clone() }).collect()
}

/// `tangent(keys, i, get)`: the speed of a value at key i (per second): a curve through its neighbours (Catmull–Rom on
/// uneven times), nothing at the ends and at 'stop' keys.
fn tangent(keys: &[KV], i: usize) -> Option<Vec<f64>> {
    let k = keys.get(i)?;
    // a key that then holds still is arrived at slowly too, as is one after a hold
    if i == 0 || i + 1 == keys.len() || k.ease == "stop" || k.ease == "hold" || keys.get(i - 1)?.ease == "hold" {
        return None;
    }
    let (a, b) = (&keys.get(i - 1)?.val, &keys.get(i + 1)?.val);
    let dt = keys.get(i + 1)?.t - keys.get(i - 1)?.t;
    Some(a.iter().enumerate().map(|(j, x)| (b.get(j).copied().unwrap_or(f64::NAN) - x) / dt).collect())
}
/// `between(keys, i, s, get)`: a value between keys i and i+1 at s: Hermite with the keys' speeds, a straight line, or held.
fn between(keys: &[KV], i: usize, s: f64) -> Vec<f64> {
    let (Some(k0), Some(k1)) = (keys.get(i), keys.get(i + 1)) else { return Vec::new() };
    let (p0, p1) = (&k0.val, &k1.val);
    if k0.ease == "hold" {
        return p0.clone();
    }
    if k0.ease == "linear" {
        return p0.iter().enumerate().map(|(j, x)| x + (p1.get(j).copied().unwrap_or(f64::NAN) - x) * s).collect();
    }
    let dt = k1.t - k0.t;
    let m0 = if k0.ease == "stop" { None } else { tangent(keys, i) };
    let m1 = if k1.ease == "stop" { None } else { tangent(keys, i + 1) };
    let s2 = s * s;
    let s3 = s2 * s;
    let h00 = 2.0 * s3 - 3.0 * s2 + 1.0;
    let h10 = s3 - 2.0 * s2 + s;
    let h01 = -2.0 * s3 + 3.0 * s2;
    let h11 = s3 - s2;
    p0.iter()
        .enumerate()
        .map(|(j, x)| {
            let p1j = p1.get(j).copied().unwrap_or(f64::NAN);
            h00 * x
                + h01 * p1j
                + h10 * dt * m0.as_ref().map_or(0.0, |m| m.get(j).copied().unwrap_or(f64::NAN))
                + h11 * dt * m1.as_ref().map_or(0.0, |m| m.get(j).copied().unwrap_or(f64::NAN))
        })
        .collect()
}
/// `eased(ease, s)`: how far along (0…1) a stretch starting at a key is at s, for values that can't be curved through.
fn eased(ease: &str, s: f64) -> f64 {
    if ease == "hold" {
        0.0
    } else if ease == "linear" {
        s
    } else {
        s * s * (3.0 - 2.0 * s)
    }
}
/// `locate(keys, t)`: {i, s}: between keys i and i+1 at s of the way (before the first / after the last: clamped).
fn locate(ts: &[f64], t: f64) -> (usize, f64) {
    let n = ts.len();
    if n == 0 || t <= ts[0] {
        return (0, 0.0);
    }
    if t >= ts[n - 1] {
        return (n - 1, 0.0);
    }
    let (mut lo, mut hi) = (0usize, n - 1);
    while hi - lo > 1 {
        let mid = (lo + hi) >> 1;
        if ts[mid] <= t {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    (lo, (t - ts[lo]) / (ts[lo + 1] - ts[lo]))
}
/// `cycleTime(keys, t, cyc)`: time on a cycling track: t mapped into the keys' span, and n = how many whole spans away it is
/// (for 'offset').
fn cycle_time(ts: &[f64], t: f64, cyc: Option<(&str, &str)>) -> (f64, f64) {
    let n = ts.len();
    let Some((before, after)) = cyc else { return (t, 0.0) };
    if n < 2 {
        return (t, 0.0);
    }
    let (t0, t1) = (ts[0], ts[n - 1]);
    let p = t1 - t0;
    if p <= 1e-9 {
        return (t, 0.0);
    }
    let mode = if t > t1 {
        after
    } else if t < t0 {
        before
    } else {
        "hold"
    };
    if mode == "hold" {
        return (t, 0.0);
    }
    let x = (t - t0) / p;
    let k = x.floor();
    let f = x - k;
    if mode == "pingpong" {
        return (if k % 2.0 != 0.0 { t1 - f * p } else { t0 + f * p }, 0.0);
    }
    (t0 + f * p, if mode == "offset" { k } else { 0.0 })
}
fn cycle_of(track: &Value) -> Option<(&str, &str)> {
    let c = track.get("cycle")?;
    if !truthy(c) {
        return None;
    }
    Some((c.get("before").and_then(Value::as_str).unwrap_or(""), c.get("after").and_then(Value::as_str).unwrap_or("")))
}

/// `handlePoints(track, i)`: the Bézier handles of property key i, as absolute points. Auto handles lie along the
/// Catmull–Rom speed (flat at the ends and at stop/hold keys), a third of the way to the neighbour; vector handles point at
/// the neighbour; stored ones are used as they are.
pub fn handle_points(track: &Value, i: usize) -> Option<HandlePts> {
    let pk = pkeys(track);
    handle_points_of(&pk, i)
}
fn handle_points_of(pk: &[PK], i: usize) -> Option<HandlePts> {
    let kvs = kvs_of_props(pk);
    let k = pk.get(i)?;
    let prev = if i > 0 { pk.get(i - 1) } else { None };
    let next = pk.get(i + 1);
    let dl = prev.map_or(0.0, |p| k.t - p.t);
    let dr = next.map_or(0.0, |n| n.t - k.t);
    let m = if k.hm == "vector" { None } else { tangent(&kvs, i) };
    let side = |other: Option<&PK>, d: f64, s: f64| -> (f64, Vec<f64>) {
        if k.hm == "free" || k.hm == "aligned" {
            if let Some(h) = if s < 0.0 { &k.hl } else { &k.hr } {
                return (
                    k.t + h.first().copied().unwrap_or(f64::NAN),
                    k.v.iter().enumerate().map(|(j, v)| v + h.get(j + 1).copied().unwrap_or(f64::NAN)).collect(),
                );
            }
        }
        let Some(other) = other else { return (k.t + (s * d) / 3.0, k.v.clone()) };
        if k.hm == "vector" {
            return (
                k.t + (s * d) / 3.0,
                k.v.iter().enumerate().map(|(j, v)| v + (other.v.get(j).copied().unwrap_or(f64::NAN) - v) / 3.0).collect(),
            );
        }
        (
            k.t + (s * d) / 3.0,
            k.v.iter()
                .enumerate()
                .map(|(j, v)| v + (s * m.as_ref().map_or(0.0, |m| m.get(j).copied().unwrap_or(f64::NAN)) * d) / 3.0)
                .collect(),
        )
    };
    Some(HandlePts { l: side(prev, dl, -1.0), r: side(next, dr, 1.0) })
}

fn handle_value(pts: &HandlePts, k: &PK, left: bool) -> Value {
    let (t, v) = if left { &pts.l } else { &pts.r };
    let mut h = vec![jn(t - k.t)];
    h.extend(v.iter().enumerate().map(|(j, x)| jn(x - k.v.get(j).copied().unwrap_or(f64::NAN))));
    Value::Array(h)
}

/// `setHandle(anim, track, t, side, h)`: a property key's handle: side 'l' or 'r', h = [dt, dv…]. An auto or vector key
/// becomes 'free'; an aligned key turns its other handle to match.
pub fn set_handle(anim: &Value, track: &Value, t: f64, side: &Value, h: &Value) -> Value {
    let mut a = anim.clone();
    let Some(x) = track_of(&a, track) else { return anim.clone() };
    let Some(trk) = tr_obj(&mut a.clone(), x).map(|o| o.clone()) else { return anim.clone() };
    let keys = tr_keys(&a, x);
    let Some(i) = find_key(&keys, r3(t)) else { return anim.clone() };
    let Some(vv) = keys[i].get("v").and_then(nums_of) else { return anim.clone() };
    let left = side.as_str() == Some("l");
    let Some(c) = clean_handle(h, vv.len(), if left { -1 } else { 1 }) else { return anim.clone() };
    let pk = pkeys(&trk);
    let Some(pts) = handle_points_of(&pk, i) else { return anim.clone() };
    let mut k = keys[i].clone();
    if str_f(&k, "hm") != "aligned" {
        set(&mut k, "hm", Value::String("free".into()));
    }
    if !k.get("hl").is_some_and(truthy) {
        set(&mut k, "hl", handle_value(&pts, &pk[i], true));
    }
    if !k.get("hr").is_some_and(truthy) {
        set(&mut k, "hr", handle_value(&pts, &pk[i], false));
    }
    let (mine, other) = if left { ("hl", "hr") } else { ("hr", "hl") };
    set(&mut k, mine, c.clone());
    let c0 = arr(&c).first().and_then(Value::as_f64).unwrap_or(f64::NAN);
    if str_f(&k, "hm") == "aligned" && c0.abs() > 1e-9 {
        let o0 = k.get(other).map(arr).and_then(|v| v.first()).and_then(Value::as_f64).unwrap_or(f64::NAN);
        let ratio = o0.abs() / c0.abs();
        set(&mut k, other, Value::Array(arr(&c).iter().map(|x2| jn(-x2.as_f64().unwrap_or(f64::NAN) * ratio)).collect()));
    }
    let mut ks = keys;
    ks[i] = k;
    tr_set_in_place(&mut a, x, ks);
    a
}
/// `setHandleMode(anim, track, t, mode)`: a property key's handle mode ('auto', 'vector', 'aligned', 'free'); aligned and
/// free keep the handles as they are now.
pub fn set_handle_mode(anim: &Value, track: &Value, t: f64, mode: &Value) -> Value {
    let mut a = anim.clone();
    let Some(x) = track_of(&a, track) else { return anim.clone() };
    let Some(trk) = tr_obj(&mut a.clone(), x).map(|o| o.clone()) else { return anim.clone() };
    let keys = tr_keys(&a, x);
    let Some(i) = find_key(&keys, r3(t)) else { return anim.clone() };
    if keys[i].get("v").is_none() {
        return anim.clone();
    }
    let Some(mode) = mode.as_str().filter(|m| HANDLE_MODES.contains(m)) else { return anim.clone() };
    let pk = pkeys(&trk);
    let Some(pts) = handle_points_of(&pk, i) else { return anim.clone() };
    let mut k = keys[i].clone();
    del(&mut k, "hl");
    del(&mut k, "hr");
    del(&mut k, "hm");
    if mode == "aligned" || mode == "free" {
        set(&mut k, "hm", Value::String(mode.to_string()));
        set(&mut k, "hl", handle_value(&pts, &pk[i], true));
        set(&mut k, "hr", handle_value(&pts, &pk[i], false));
    } else if mode == "vector" {
        set(&mut k, "hm", Value::String("vector".into()));
    }
    let mut ks = keys;
    ks[i] = k;
    tr_set_in_place(&mut a, x, ks);
    a
}
/// `setCycle(anim, track, before, after)`
pub fn set_cycle(anim: &Value, track: &Value, before: &Value, after: &Value) -> Value {
    let mut a = anim.clone();
    let cy = clean_cycle(&json!({ "before": before.clone(), "after": after.clone() }));
    if track.as_str() == Some("camera") {
        match cy {
            Some(c) => set(&mut a, "cameraCycle", c),
            None => del(&mut a, "cameraCycle"),
        }
        return a;
    }
    let Some(x) = track_of(&a, track) else { return anim.clone() };
    let Some(o) = tr_obj(&mut a, x) else { return anim.clone() };
    match cy {
        Some(c) => set(o, "cycle", c),
        None => del(o, "cycle"),
    }
    a
}

/// `bySel(a, sel)`: the chosen keys grouped by track (in the order the tracks are first met): (track, times).
fn by_sel(a: &Value, sel: &Value) -> Vec<(Tr, Vec<f64>)> {
    let mut groups: Vec<(String, Tr, Vec<f64>)> = Vec::new();
    for s in arr(sel) {
        let tv = s.get("track").unwrap_or(&Value::Null);
        let Some(x) = track_of(a, tv) else { continue };
        let k = js_string(tv);
        let t = r3(num_f(s, "t"));
        match groups.iter_mut().find(|g| g.0 == k) {
            Some(g) => {
                if !g.2.contains(&t) {
                    g.2.push(t);
                }
            }
            None => groups.push((k, x, vec![t])),
        }
    }
    groups.into_iter().map(|(_, x, ts)| (x, ts)).collect()
}
/// `moveKeys(anim, sel, dt)`: move the chosen keys (on any tracks) by dt seconds; keys they land on are replaced.
pub fn move_keys(anim: &Value, sel: &Value, dt: f64) -> Value {
    if !dt.is_finite() {
        return anim.clone();
    }
    let mut a = anim.clone();
    for (x, ts) in by_sel(&a, sel) {
        let mut keys = tr_keys(&a, x);
        for k in keys.iter_mut() {
            if ts.contains(&kt(k)) {
                let nt = r3(clamp(kt(k) + dt, 0.0, LIM_LENGTH));
                set(k, "t", jn(nt));
                grow(&mut a, nt);
            }
        }
        keys.sort_by(|p, q| kt(p).partial_cmp(&kt(q)).unwrap_or(std::cmp::Ordering::Equal));
        // a moved key wins over one it lands on
        let moved: Vec<bool> = keys.iter().map(|k| ts.contains(&r3(kt(k) - dt)) || ts.contains(&kt(k))).collect();
        let mut out: Vec<(Value, bool)> = Vec::new();
        for (k, m) in keys.into_iter().zip(moved) {
            match out.last_mut() {
                Some(last) if kt(&last.0) == kt(&k) => {
                    if m || !last.1 {
                        *last = (k, m);
                    }
                }
                _ => out.push((k, m)),
            }
        }
        tr_set(&mut a, x, out.into_iter().map(|p| p.0).collect());
    }
    a
}
/// `scaleKeys(anim, sel, pivot, f)`: spread the chosen keys out from (or in towards) time `pivot` by factor f.
pub fn scale_keys(anim: &Value, sel: &Value, pivot: f64, f: f64) -> Value {
    if !f.is_finite() || f <= 0.0 || !pivot.is_finite() {
        return anim.clone();
    }
    let mut a = anim.clone();
    for (x, ts) in by_sel(&a, sel) {
        let mut keys = tr_keys(&a, x);
        for k in keys.iter_mut() {
            if ts.contains(&kt(k)) {
                let nt = r3(clamp(pivot + (kt(k) - pivot) * f, 0.0, LIM_LENGTH));
                set(k, "t", jn(nt));
                grow(&mut a, nt);
                for h in ["hl", "hr"] {
                    if let Some(v) = k.get(h).filter(|v| truthy(v)) {
                        let mut nv = arr(v).to_vec();
                        if let Some(first) = nv.first().and_then(Value::as_f64) {
                            nv[0] = jn(first * f);
                        }
                        set(k, h, Value::Array(nv));
                    }
                }
            }
        }
        tr_set(&mut a, x, sort_keys(keys));
    }
    a
}
/// `trackId(a, track)`
fn track_id(a: &Value, track: &Value) -> Option<Value> {
    if track.as_str() == Some("camera") {
        return Some(json!({ "kind": "camera" }));
    }
    if track.as_str().and_then(p_index).is_some() {
        let p = match track_of(a, track)? {
            Tr::Prop(i) => field(a, "props").get(i)?,
            _ => return None,
        };
        return Some(
            json!({ "kind": "prop", "target": p.get("target").cloned().unwrap_or(Value::Null), "prop": p.get("prop").cloned().unwrap_or(Value::Null), "name": p.get("name").cloned().unwrap_or(Value::Null) }),
        );
    }
    let i = obj_index(track)?;
    let o = field(a, "objects").get(i)?;
    Some(
        json!({ "kind": "object", "path": o.get("path").cloned().unwrap_or(Value::Null), "name": o.get("name").cloned().unwrap_or(Value::Null) }),
    )
}
/// `copyKeys(anim, sel)`: the chosen keys, times from the earliest of them (for pasting at another time).
pub fn copy_keys(anim: &Value, sel: &Value) -> Value {
    let mut groups: Vec<(String, Value, Vec<Value>)> = Vec::new();
    let mut t0 = f64::INFINITY;
    for s in arr(sel) {
        let tv = s.get("track").unwrap_or(&Value::Null);
        let x = track_of(anim, tv);
        let id = track_id(anim, tv);
        let k = x.and_then(|x| {
            let ks = tr_keys(anim, x);
            find_key(&ks, r3(num_f(s, "t"))).map(|i| ks[i].clone())
        });
        let (Some(k), Some(id)) = (k, id) else { continue };
        let g = js_string(tv);
        match groups.iter_mut().find(|x| x.0 == g) {
            Some(x) => x.2.push(k.clone()),
            None => groups.push((g, id, vec![k.clone()])),
        }
        t0 = js::min(t0, kt(&k));
    }
    let tracks: Vec<Value> = groups
        .into_iter()
        .map(|(_, id, keys)| {
            let mut o = id;
            let ks: Vec<Value> = keys
                .into_iter()
                .map(|mut k| {
                    let nt = r3(kt(&k) - t0);
                    set(&mut k, "t", jn(nt));
                    k
                })
                .collect();
            set(&mut o, "keys", Value::Array(ks));
            o
        })
        .collect();
    json!({ "format": "cadcraft-keys", "tracks": tracks })
}
/// `pasteKeys(anim, clip, t)`: keys copied with `copyKeys`, put down from time t (onto the same tracks, made when missing).
pub fn paste_keys(anim: &Value, clip: &Value, t: f64) -> Value {
    if str_f(clip, "format") != "cadcraft-keys" || !clip.get("tracks").is_some_and(Value::is_array) || !t.is_finite() {
        return anim.clone();
    }
    let mut a = anim.clone();
    for tr in field(clip, "tracks").iter().take(LIM_TRACKS) {
        for k in field(tr, "keys").iter().take(LIM_KEYS) {
            let Some(kt_) = fin(k.get("t")) else { continue };
            let at = t + kt_;
            let ease = k.get("ease").unwrap_or(&Value::Null);
            match str_f(tr, "kind") {
                "camera" => a = set_camera_key(&a, at, k.get("cam").unwrap_or(&Value::Null), ease),
                "object" if tr.get("path").is_some_and(is_path) => {
                    a = set_object_key(
                        &a,
                        tr.get("path").unwrap_or(&Value::Null),
                        tr.get("name").unwrap_or(&Value::Null),
                        at,
                        k.get("m").unwrap_or(&Value::Null),
                        ease,
                    )
                }
                "prop" => {
                    let target = tr.get("target").unwrap_or(&Value::Null);
                    let prop = tr.get("prop").unwrap_or(&Value::Null);
                    a = set_prop_key(
                        &a,
                        target,
                        prop,
                        at,
                        k.get("v").unwrap_or(&Value::Null),
                        ease,
                        tr.get("name").unwrap_or(&Value::Null),
                        &Value::Null,
                    );
                    let hm = str_f(k, "hm");
                    if k.get("hm").is_some_and(truthy) && hm != "auto" {
                        let i = find_prop(&a, target.as_str().unwrap_or(""), prop.as_str().unwrap_or(""));
                        if i >= 0 {
                            let n = field(&a, "props")[i as usize]
                                .get("keys")
                                .and_then(|ks| arr(ks).first())
                                .and_then(|k0| k0.get("v"))
                                .map_or(0, |v| arr(v).len());
                            let kidx = find_key(field(&a, "props")[i as usize].get("keys").map(arr).unwrap_or(&[]), r3(at));
                            if let Some(ki) = kidx {
                                let key_t = kt(&field(&a, "props")[i as usize].get("keys").map(arr).unwrap_or(&[])[ki]);
                                if let Some(c) = clean_prop_key(k, n, &|_| Some(key_t)) {
                                    if let Some(props) = arr_mut(&mut a, "props") {
                                        if let Some(keys) = props[i as usize].get_mut("keys").and_then(Value::as_array_mut) {
                                            if let (Some(dst), Some(src)) = (keys[ki].as_object_mut(), c.as_object()) {
                                                for (kk, vv) in src {
                                                    dst.insert(kk.clone(), vv.clone());
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }
    a
}

// ---- reading ----

/// `keyTimes(anim)`: every key time on any track, sorted.
pub fn key_times(anim: &Value) -> Vec<f64> {
    let mut s: Vec<f64> = field(anim, "camera").iter().map(kt).collect();
    for list in ["objects", "props"] {
        for o in field(anim, list) {
            s.extend(field(o, "keys").iter().map(kt));
        }
    }
    s.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    s.dedup();
    s
}
/// `nextKey(anim, t, dir)`: the next key after t (dir 1) or before it (dir -1), on any track; None when there is none.
pub fn next_key(anim: &Value, t: f64, dir: f64) -> Option<f64> {
    let ts = key_times(anim);
    if dir > 0.0 {
        return ts.into_iter().find(|x| *x > t + 1e-6);
    }
    ts.into_iter().rev().find(|x| *x < t - 1e-6)
}
/// `frameCount(anim, fps)`
pub fn frame_count(anim: &Value, fps: Option<f64>) -> f64 {
    let fps = fps.unwrap_or_else(|| num_f(anim, "fps"));
    js::max(1.0, js::round(num_f(anim, "length") * fps) + 1.0)
}
/// `frameTime(i, fps)`
pub fn frame_time(i: f64, fps: f64) -> f64 {
    i / fps
}

fn bz(a: f64, b: f64, c: f64, d: f64, u: f64) -> f64 {
    let w = 1.0 - u;
    w * w * w * a + 3.0 * w * w * u * b + 3.0 * w * u * u * c + u * u * u * d
}
/// `propBetween(keys, i, t, s, track)`: a property value between keys i and i+1 at time t (the keys' eases; 'bezier' through
/// the handles).
fn prop_between(pk: &[PK], kvs: &[KV], i: usize, t: f64, s: f64) -> Vec<f64> {
    let (Some(k0), Some(k1)) = (pk.get(i), pk.get(i + 1)) else { return Vec::new() };
    if k0.ease != "bezier" {
        return between(kvs, i, s);
    }
    let (Some(p0), Some(p1)) = (handle_points_of(pk, i), handle_points_of(pk, i + 1)) else { return Vec::new() };
    let (h0, h1) = (p0.r, p1.l);
    let (t0, t3) = (k0.t, k1.t);
    let d = t3 - t0;
    // keep the handles from crossing in time (the curve must not run backwards): shrink both by the same factor
    let mut a = clamp(h0.0 - t0, 0.0, d);
    let mut b = clamp(t3 - h1.0, 0.0, d);
    let f = if a + b > d { d / (a + b) } else { 1.0 };
    let ra = if (h0.0 - t0) > 0.0 { (a * f) / (h0.0 - t0) } else { 0.0 };
    let rb = if (t3 - h1.0) > 0.0 { (b * f) / (t3 - h1.0) } else { 0.0 };
    a *= f;
    b *= f;
    let (t1, t2) = (t0 + a, t3 - b);
    // solve x(u) = t (x rises with u): bisection, a few steps of it
    let (mut lo, mut hi, mut u) = (0.0f64, 1.0f64, s);
    for _ in 0..40 {
        u = (lo + hi) / 2.0;
        if bz(t0, t1, t2, t3, u) < t {
            lo = u;
        } else {
            hi = u;
        }
    }
    k0.v.iter()
        .enumerate()
        .map(|(j, v0)| {
            let v1 = k1.v.get(j).copied().unwrap_or(f64::NAN);
            let p1 = v0 + (h0.1.get(j).copied().unwrap_or(f64::NAN) - v0) * ra;
            let p2 = v1 + (h1.1.get(j).copied().unwrap_or(f64::NAN) - v1) * rb;
            bz(*v0, p1, p2, v1, u)
        })
        .collect()
}
/// `valueAt(track, t)`: a property track's value at time t, its cycles followed.
pub fn value_at(track: &Value, t: f64) -> Vec<f64> {
    let pk = pkeys(track);
    if pk.is_empty() {
        return Vec::new();
    }
    let kvs = kvs_of_props(&pk);
    let ts: Vec<f64> = pk.iter().map(|k| k.t).collect();
    let (ct, cn) = cycle_time(&ts, t, cycle_of(track));
    let (i, s) = locate(&ts, ct);
    let mut v = if s == 0.0 || i + 1 == pk.len() { pk[i].v.clone() } else { prop_between(&pk, &kvs, i, ct, s) };
    if cn != 0.0 {
        let (a, b) = (&pk[0].v, &pk[pk.len() - 1].v);
        v = v
            .iter()
            .enumerate()
            .map(|(j, x)| x + cn * (b.get(j).copied().unwrap_or(f64::NAN) - a.get(j).copied().unwrap_or(f64::NAN)))
            .collect();
    }
    v
}
/// One curve of a property track: the graph editor's list entry.
#[derive(Clone, Debug, PartialEq)]
pub struct Channel {
    pub track: String,
    pub comp: usize,
    pub target: String,
    pub prop: String,
    pub name: Value,
}
/// `channels(anim)`: every number a property track holds, one per curve.
pub fn channels(anim: &Value) -> Vec<Channel> {
    let mut out = Vec::new();
    for (i, p) in field(anim, "props").iter().enumerate() {
        let n = field(p, "keys").first().and_then(|k| k.get("v")).map_or(0, |v| arr(v).len());
        for c in 0..n {
            out.push(Channel {
                track: format!("p{i}"),
                comp: c,
                target: str_f(p, "target").to_string(),
                prop: str_f(p, "prop").to_string(),
                name: p.get("name").cloned().unwrap_or(Value::Null),
            });
        }
    }
    out
}
/// `n | 0` (ToInt32)
fn to_int32(x: f64) -> i32 {
    if !x.is_finite() {
        return 0;
    }
    let m = x.trunc().rem_euclid(4294967296.0);
    (if m >= 2147483648.0 { m - 4294967296.0 } else { m }) as i32
}
/// `sampleChannel(track, comp, t0, t1, n)`: n values of one curve from t0 to t1 (for drawing).
pub fn sample_channel(track: &Value, comp: usize, t0: f64, t1: f64, n: f64) -> Vec<f64> {
    let len = std::cmp::max(2, to_int32(n)) as usize;
    (0..len)
        .map(|i| {
            let v = value_at(track, t0 + ((t1 - t0) * i as f64) / (len as f64 - 1.0));
            v.get(comp).copied().unwrap_or(f64::NAN)
        })
        .collect()
}

fn cam_vec(k: &Value) -> Vec<f64> {
    let cam = k.get("cam").unwrap_or(&Value::Null);
    let mut v: Vec<f64> = cam.get("eye").and_then(nums_of).unwrap_or_default();
    v.extend(cam.get("target").and_then(nums_of).unwrap_or_default());
    v.push(num_f(cam, "fov"));
    v.push(libm::log(num_f(cam, "height")));
    v
}
/// `cameraAt(anim, t)`: the camera at time t (seconds), or None when the camera has no keys. A 'camera' fov track sets the
/// lens.
pub fn camera_at(anim: &Value, t: f64) -> Option<Value> {
    let keys = field(anim, "camera");
    if keys.is_empty() {
        return None;
    }
    let ts: Vec<f64> = keys.iter().map(kt).collect();
    let cyc = anim
        .get("cameraCycle")
        .filter(|c| truthy(c))
        .map(|c| (c.get("before").and_then(Value::as_str).unwrap_or(""), c.get("after").and_then(Value::as_str).unwrap_or("")));
    let (ct, cn) = cycle_time(&ts, t, cyc);
    let (i, s) = locate(&ts, ct);
    let cam0 = |k: &Value| k.get("cam").and_then(clean_cam);
    let mut cam;
    if s == 0.0 || i + 1 == keys.len() {
        cam = cam0(&keys[i])?;
    } else {
        let kvs: Vec<KV> = keys.iter().map(|k| KV { t: kt(k), ease: str_f(k, "ease").to_string(), val: cam_vec(k) }).collect();
        let v = between(&kvs, i, s);
        let g = |j: usize| v.get(j).copied().unwrap_or(f64::NAN);
        let k = eased(str_f(&keys[i], "ease"), s);
        let (a, b) = (keys[i].get("cam").unwrap_or(&Value::Null), keys[i + 1].get("cam").unwrap_or(&Value::Null));
        let persp = if k < 0.5 { a.get("persp") } else { b.get("persp") };
        let c = json!({
            "eye": [jn(g(0)), jn(g(1)), jn(g(2))], "target": [jn(g(3)), jn(g(4)), jn(g(5))], "fov": jn(clamp(g(6), 10.0, 120.0)),
            "persp": persp.cloned().unwrap_or(Value::Null), "height": jn(clamp(libm::exp(g(7)), 1e-6, 1e7))
        });
        cam = clean_cam(&c).or_else(|| cam0(&keys[i]))?;
    }
    if cn != 0.0 {
        let (a, b) = (keys[0].get("cam")?, keys[keys.len() - 1].get("cam")?);
        let ge = |c: &Value, f: &str| c.get(f).and_then(nums_of).unwrap_or_default();
        let (ae, be, at_, bt_) = (ge(a, "eye"), ge(b, "eye"), ge(a, "target"), ge(b, "target"));
        let (mut eye, mut tg) = (ge(&cam, "eye"), ge(&cam, "target"));
        for j in 0..3 {
            eye[j] += cn * (be[j] - ae[j]);
            tg[j] += cn * (bt_[j] - at_[j]);
        }
        set(&mut cam, "eye", jv(&eye));
        set(&mut cam, "target", jv(&tg));
    }
    let f = find_prop(anim, "camera", "fov");
    if f >= 0 {
        let v = value_at(&field(anim, "props")[f as usize], t);
        set(&mut cam, "fov", jn(clamp(v.first().copied().unwrap_or(f64::NAN), 10.0, 120.0)));
    }
    Some(cam)
}

// ---- matrices ----

/// `matrixToTRS(m, near)`: a placement matrix as location, rotation (XYZ degrees; `near` picks among equal answers) and scale.
pub fn matrix_to_trs(m: &M16, near: Option<V3>) -> (V3, V3, V3) {
    let d = decompose(m);
    (d.t, quat_to_euler(d.q, near), d.s)
}
/// `trsToMatrix({location, rotation, scale})`
pub fn trs_to_matrix(location: V3, rotation: V3, scale: V3) -> M16 {
    compose(location, euler_to_quat(rotation), scale)
}
fn m16(v: &Value) -> M16 {
    let mut m = [0.0; 16];
    if let Some(a) = nums_of(v) {
        for (i, x) in a.iter().take(16).enumerate() {
            m[i] = *x;
        }
    }
    m
}
fn v3(v: &[f64]) -> V3 {
    [v.first().copied().unwrap_or(f64::NAN), v.get(1).copied().unwrap_or(f64::NAN), v.get(2).copied().unwrap_or(f64::NAN)]
}
/// `poseAt(track, t)`: one object's placement matrix at time t: its position follows the keys' curve, its turn and size
/// blend between keys.
pub fn pose_at(track: &Value, t: f64) -> Option<M16> {
    let keys = field(track, "keys");
    if keys.is_empty() {
        return None;
    }
    let ts: Vec<f64> = keys.iter().map(kt).collect();
    let (ct, cn) = cycle_time(&ts, t, cycle_of(track));
    let (i, s) = locate(&ts, ct);
    let mut m;
    if s == 0.0 || i + 1 == keys.len() {
        m = m16(keys[i].get("m").unwrap_or(&Value::Null));
    } else {
        let ds: Vec<_> = keys.iter().map(|k| decompose(&m16(k.get("m").unwrap_or(&Value::Null)))).collect();
        let kvs: Vec<KV> =
            keys.iter().zip(&ds).map(|(k, d)| KV { t: kt(k), ease: str_f(k, "ease").to_string(), val: d.t.to_vec() }).collect();
        let pos = between(&kvs, i, s);
        let k = eased(str_f(&keys[i], "ease"), s);
        let (a, b) = (&ds[i], &ds[i + 1]);
        let q = slerp(a.q, b.q, k);
        let sc = [a.s[0] + (b.s[0] - a.s[0]) * k, a.s[1] + (b.s[1] - a.s[1]) * k, a.s[2] + (b.s[2] - a.s[2]) * k];
        m = compose(v3(&pos), q, sc);
    }
    if cn != 0.0 {
        let (a, b) = (m16(keys[0].get("m").unwrap_or(&Value::Null)), m16(keys[keys.len() - 1].get("m").unwrap_or(&Value::Null)));
        for j in 12..15 {
            m[j] += cn * (b[j] - a[j]);
        }
    }
    Some(m)
}

/// `clipLocal(c, t)`: the time inside an action that clip c plays at timeline time t, or None when the clip isn't playing
/// then.
pub fn clip_local(c: &Value, t: f64) -> Option<f64> {
    let (from, to, start, scale, repeat) = (num_f(c, "from"), num_f(c, "to"), num_f(c, "start"), num_f(c, "scale"), num_f(c, "repeat"));
    let span = to - from;
    let l = js::max(span, 1e-6) * scale * repeat;
    let extend = str_f(c, "extend");
    if c.get("mute").is_some_and(truthy) {
        return None;
    }
    if t < start - 1e-9 {
        return if extend == "both" { Some(from) } else { None };
    }
    if t > start + l + 1e-9 {
        return if extend == "none" { None } else { Some(to) };
    }
    if span <= 1e-9 {
        return Some(from);
    }
    // seconds of action played
    let x = (t - start) / scale;
    // the last frame of the last repeat
    if x >= span * repeat - 1e-9 {
        return Some(to);
    }
    Some(from + (x % span))
}

/// A JS `Map` (insertion order kept; setting a key again keeps its place).
#[derive(Clone, Debug, PartialEq)]
pub struct OMap<T> {
    pub items: Vec<(String, T)>,
    index: HashMap<String, usize>,
}
impl<T> Default for OMap<T> {
    fn default() -> Self {
        OMap { items: Vec::new(), index: HashMap::new() }
    }
}
impl<T> OMap<T> {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn get(&self, k: &str) -> Option<&T> {
        self.index.get(k).and_then(|i| self.items.get(*i)).map(|e| &e.1)
    }
    pub fn has(&self, k: &str) -> bool {
        self.index.contains_key(k)
    }
    pub fn set(&mut self, k: &str, v: T) {
        match self.index.get(k) {
            Some(i) => {
                if let Some(e) = self.items.get_mut(*i) {
                    e.1 = v;
                }
            }
            None => {
                self.index.insert(k.to_string(), self.items.len());
                self.items.push((k.to_string(), v));
            }
        }
    }
    pub fn len(&self) -> usize {
        self.items.len()
    }
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

/// A placement's pose while evaluating: its path and matrix.
#[derive(Clone, Debug, PartialEq)]
pub struct Pose {
    pub path: Vec<f64>,
    pub m: M16,
}
const TRS: [&str; 3] = ["location", "rotation", "scale"];
fn id_trs(p: &str) -> [f64; 3] {
    if p == "scale" { [1.0, 1.0, 1.0] } else { [0.0, 0.0, 0.0] }
}
/// `evalTracks(objects, props, t, rests)`: poses and property values of one set of tracks (the timeline's own, or an
/// action's) at time t.
fn eval_tracks(objects: &[Value], props: &[Value], t: f64, rests: &OMap<M16>) -> (OMap<Pose>, OMap<Vec<f64>>) {
    let mut poses: OMap<Pose> = OMap::new();
    let mut vals: OMap<Vec<f64>> = OMap::new();
    for o in objects {
        let path = nums_of(o.get("path").unwrap_or(&Value::Null)).unwrap_or_default();
        let key = path_key(&path);
        if let Some(m) = pose_at(o, t) {
            poses.set(&key, Pose { path, m });
        }
    }
    let mut by_obj: Vec<(String, [Option<Vec<f64>>; 3])> = Vec::new();
    for p in props {
        let v = value_at(p, t);
        let (target, prop) = (str_f(p, "target"), str_f(p, "prop"));
        if let (Some(k), Some(ti)) = (target.strip_prefix("obj:"), TRS.iter().position(|x| *x == prop)) {
            if v.len() == 3 {
                let at = match by_obj.iter().position(|e| e.0 == k) {
                    Some(i) => i,
                    None => {
                        by_obj.push((k.to_string(), [None, None, None]));
                        by_obj.len() - 1
                    }
                };
                by_obj[at].1[ti] = Some(v);
                continue;
            }
        }
        vals.set(&format!("{target}|{prop}"), v);
    }
    for (k, parts) in by_obj {
        // channels without a track: from the matrix track at t, else the placement before it moved, else none
        let under = poses.get(&k).map(|p| p.m).or_else(|| rests.get(&k).copied());
        let (bl, br, bs) = match under {
            Some(u) => matrix_to_trs(&u, parts[1].as_ref().map(|r| v3(r))),
            None => (id_trs("location"), id_trs("rotation"), id_trs("scale")),
        };
        let loc = parts[0].as_ref().map_or(bl, |v| v3(v));
        let rot = parts[1].as_ref().map_or(br, |v| v3(v));
        let sc = parts[2].as_ref().map_or(bs, |v| v3(v));
        let path: Vec<f64> = k.split('/').map(js::str_num).collect();
        poses.set(&k, Pose { path, m: trs_to_matrix(loc, rot, sc) });
    }
    (poses, vals)
}

/// What `evaluate` gives: placements and property values.
pub struct Evaluated {
    pub poses: OMap<Pose>,
    pub vals: OMap<Vec<f64>>,
}
/// `base(key)`: the value without the animation; `read_var(target, prop)`: what isn't animated, for drivers.
pub type BaseFn<'a> = &'a dyn Fn(&str) -> Option<Vec<f64>>;
pub type ReadVarFn<'a> = &'a dyn Fn(&str, &str) -> Option<Vec<f64>>;

/// `evaluate(anim, t, base, readVar)`: everything animated at time t: the clips mixed in order, then the timeline's own
/// tracks on top.
pub fn evaluate(anim: &Value, t: f64, base: Option<BaseFn<'_>>, read_var: Option<ReadVarFn<'_>>) -> Evaluated {
    let mut rests: OMap<M16> = OMap::new();
    for r in field(anim, "rests") {
        rests.set(&path_key_v(field(r, "path")), m16(r.get("m").unwrap_or(&Value::Null)));
    }
    let mut poses: OMap<Pose> = OMap::new();
    let mut vals: OMap<Vec<f64>> = OMap::new();
    for c in field(anim, "clips") {
        let Some(lt) = clip_local(c, t) else { continue };
        let Some(act) = field(anim, "actions").iter().find(|x| x.get("id") == c.get("action")) else { continue };
        let (r_poses, r_vals) = eval_tracks(field(act, "objects"), field(act, "props"), lt, &rests);
        let w = num_f(c, "influence");
        let blend = str_f(c, "blend");
        for (k, p) in &r_poses.items {
            let under = poses.get(k).map(|x| x.m).or_else(|| rests.get(k).copied());
            let Some(under) = under.filter(|_| !(blend == "replace" && w >= 1.0)) else {
                poses.set(k, Pose { path: p.path.clone(), m: p.m });
                continue;
            };
            let (a, b) = (decompose(&under), decompose(&p.m));
            if blend == "add" {
                // what the action adds: its move away from its own first pose
                let first = field(act, "objects")
                    .iter()
                    .find(|o| path_key_v(field(o, "path")) == *k)
                    .and_then(|tr| field(tr, "keys").first().map(|k0| decompose(&m16(k0.get("m").unwrap_or(&Value::Null)))));
                let dq = match &first {
                    Some(f) => qmul(b.q, [-f.q[0], -f.q[1], -f.q[2], f.q[3]]),
                    None => b.q,
                };
                let dt = match &first {
                    Some(f) => [b.t[0] - f.t[0], b.t[1] - f.t[1], b.t[2] - f.t[2]],
                    None => [0.0, 0.0, 0.0],
                };
                let m = compose([a.t[0] + w * dt[0], a.t[1] + w * dt[1], a.t[2] + w * dt[2]], slerp(a.q, qmul(dq, a.q), w), a.s);
                poses.set(k, Pose { path: p.path.clone(), m });
            } else {
                let tt = [a.t[0] + (b.t[0] - a.t[0]) * w, a.t[1] + (b.t[1] - a.t[1]) * w, a.t[2] + (b.t[2] - a.t[2]) * w];
                let ss = [a.s[0] + (b.s[0] - a.s[0]) * w, a.s[1] + (b.s[1] - a.s[1]) * w, a.s[2] + (b.s[2] - a.s[2]) * w];
                poses.set(k, Pose { path: p.path.clone(), m: compose(tt, slerp(a.q, b.q, w), ss) });
            }
        }
        for (k, v) in &r_vals.items {
            let b = vals.get(k).cloned().or_else(|| base.and_then(|f| f(k)));
            if blend == "add" {
                vals.set(
                    k,
                    v.iter().enumerate().map(|(j, x)| b.as_ref().map_or(0.0, |b| b.get(j).copied().unwrap_or(f64::NAN)) + w * x).collect(),
                );
            } else {
                match &b {
                    Some(b) if b.len() == v.len() => vals.set(k, v.iter().enumerate().map(|(j, x)| b[j] + (x - b[j]) * w).collect()),
                    _ => vals.set(k, v.clone()),
                }
            }
        }
    }
    let mut under_rests = rests.clone();
    for (k, p) in &poses.items {
        under_rests.set(k, p.m);
    }
    let (own_poses, own_vals) = eval_tracks(field(anim, "objects"), field(anim, "props"), t, &under_rests);
    for (k, p) in own_poses.items {
        poses.set(&k, p);
    }
    for (k, v) in own_vals.items {
        vals.set(&k, v);
    }
    // 0.7 AN.4: shape-key sliders where nothing animates them, then the drivers (in order: one may read the one before)
    for sh in field(anim, "shapes") {
        for k in field(sh, "keys") {
            let key = format!("shape:{}|{}", str_f(sh, "def"), str_f(k, "id"));
            if !vals.has(&key) {
                vals.set(&key, vec![num_f(k, "value")]);
            }
        }
    }
    // 0.7 AN.2: every bone's pose where no track sets it (its rig's pose, else at rest)
    for rg in field(anim, "rigs") {
        for b in field(rg, "bones") {
            for p in TRS {
                let key = format!("bone:{}/{}|{}", str_f(rg, "id"), str_f(b, "id"), p);
                if !vals.has(&key) {
                    let from_pose = rg.get("pose").and_then(|po| po.get(str_f(b, "id"))).and_then(|bp| bp.get(p)).and_then(nums_of);
                    vals.set(&key, from_pose.unwrap_or_else(|| id_trs(p).to_vec()));
                }
            }
        }
    }
    // 0.7 AN.3: each constraint's influence and offset where no track sets them
    for c in field(anim, "constraints") {
        let id = str_f(c, "id");
        if !vals.has(&format!("cns:{id}|influence")) {
            vals.set(&format!("cns:{id}|influence"), vec![num_f(c, "influence")]);
        }
        if str_f(c, "type") == "path" && !vals.has(&format!("cns:{id}|offset")) {
            vals.set(&format!("cns:{id}|offset"), vec![num_f(c, "offset")]);
        }
    }
    if anim.get("drivers").is_some_and(truthy) {
        run_drivers_into(anim, t, &poses, &mut vals, read_var);
    }
    for sh in field(anim, "shapes") {
        for k in field(sh, "keys") {
            let key = format!("shape:{}|{}", str_f(sh, "def"), str_f(k, "id"));
            let v = vals.get(&key).and_then(|v| v.first().copied());
            let val = if k.get("mute").is_some_and(truthy) {
                0.0
            } else {
                clamp(v.unwrap_or_else(|| num_f(k, "value")), num_f(k, "min"), num_f(k, "max"))
            };
            vals.set(&key, vec![val]);
        }
    }
    Evaluated { poses, vals }
}
/// A placement that moves, at a time.
#[derive(Clone, Debug, PartialEq)]
pub struct PoseAt {
    pub path: Vec<f64>,
    pub key: String,
    pub m: M16,
}
/// `posesAt(anim, t)`: every placement that moves, at time t (matrix tracks, transform curves and clips together).
pub fn poses_at(anim: &Value, t: f64) -> Vec<PoseAt> {
    if !anim.get("props").is_some_and(truthy) && !anim.get("clips").is_some_and(truthy) {
        return field(anim, "objects")
            .iter()
            .filter_map(|o| {
                let path = nums_of(o.get("path").unwrap_or(&Value::Null)).unwrap_or_default();
                Some(PoseAt { key: path_key(&path), path, m: pose_at(o, t)? })
            })
            .collect();
    }
    evaluate(anim, t, None, None).poses.items.into_iter().map(|(key, p)| PoseAt { path: p.path, key, m: p.m }).collect()
}
/// `propsAt(anim, t, base, readVar)`: every animated property except placements, at time t: 'target|prop' → numbers.
pub fn props_at(anim: &Value, t: f64, base: Option<BaseFn<'_>>, read_var: Option<ReadVarFn<'_>>) -> OMap<Vec<f64>> {
    let any = ["props", "clips", "shapes", "drivers", "rigs", "constraints"].iter().any(|k| anim.get(*k).is_some_and(truthy));
    if !any {
        return OMap::new();
    }
    evaluate(anim, t, base, read_var).vals
}
pub(crate) fn matrix_trs_part(m: &M16, part: &str) -> Option<Vec<f64>> {
    let (l, r, s) = matrix_to_trs(m, None);
    match part {
        "location" => Some(l.to_vec()),
        "rotation" => Some(r.to_vec()),
        "scale" => Some(s.to_vec()),
        _ => None,
    }
}

/// `toPropTracks(anim, i)`: an object's matrix keys as location / rotation / scale curves (graph-editable), its matrix track
/// removed.
pub fn to_prop_tracks(anim: &Value, i: &Value) -> Value {
    let Some(idx) = obj_index(i) else { return anim.clone() };
    let Some(o) = field(anim, "objects").get(idx) else { return anim.clone() };
    let mut a = remove_track(anim, i);
    let mut near: Option<V3> = None;
    let target = format!("obj:{}", path_key_v(field(o, "path")));
    let first_m = field(o, "keys").first().and_then(|k| k.get("m")).cloned().unwrap_or(Value::Null);
    for k in field(o, "keys") {
        let (loc, rot, sc) = matrix_to_trs(&m16(k.get("m").unwrap_or(&Value::Null)), near);
        near = Some(rot);
        let ease =
            if str_f(k, "ease") == "smooth" { Value::String("bezier".into()) } else { k.get("ease").cloned().unwrap_or(Value::Null) };
        for (p, v) in TRS.iter().zip([loc, rot, sc]) {
            a = set_prop_key(
                &a,
                &Value::String(target.clone()),
                &Value::String((*p).into()),
                kt(k),
                &jv(&v),
                &ease,
                o.get("name").unwrap_or(&Value::Null),
                &first_m,
            );
        }
    }
    if let Some(cy) = o.get("cycle").filter(|c| truthy(c)) {
        for p in TRS {
            let j = find_prop(&a, &target, p);
            if j >= 0 {
                a = set_cycle(
                    &a,
                    &Value::String(format!("p{j}")),
                    cy.get("before").unwrap_or(&Value::Null),
                    cy.get("after").unwrap_or(&Value::Null),
                );
            }
        }
    }
    a
}

// ---- clips (0.7 AN.1: NLA-style) ----

/// `freeId(list, prefix)`
fn free_id(list: &[Value], prefix: &str) -> String {
    let mut n = 1;
    while list.iter().any(|x| str_f(x, "id") == format!("{prefix}{n}")) {
        n += 1;
    }
    format!("{prefix}{n}")
}
/// `stashAction(anim, name)`: the timeline's object and property tracks (not the camera, not render settings) saved as an
/// action, played back by a new clip where they were. The default name is "Action <n>" (the page renames it in its words).
pub fn stash_action(anim: &Value, name: &Value) -> Value {
    let mut a = anim.clone();
    let keep = |p: &Value| matches!(str_f(p, "target"), "camera" | "render");
    let props: Vec<Value> = field(&a, "props").iter().filter(|p| !keep(p)).cloned().collect();
    if field(&a, "objects").is_empty() && props.is_empty() {
        return anim.clone();
    }
    let actions = field(&a, "actions").to_vec();
    if actions.len() >= LIM_ACTIONS || field(&a, "clips").len() >= LIM_CLIPS {
        return anim.clone();
    }
    let nm = clean_name(name);
    let nm = if nm.is_empty() { format!("Action {}", actions.len() + 1) } else { nm };
    let act = json!({ "id": free_id(&actions, "a"), "name": nm, "objects": field(&a, "objects").to_vec(), "props": props });
    let mut acts = actions;
    acts.push(act.clone());
    set(&mut a, "actions", Value::Array(acts));
    set(&mut a, "objects", Value::Array(Vec::new()));
    let rest: Vec<Value> = field(&a, "props").iter().filter(|p| keep(p)).cloned().collect();
    set(&mut a, "props", Value::Array(rest));
    let (lo, _) = action_range(&act);
    let mut clips = field(&a, "clips").to_vec();
    // plays exactly what the tracks did, held at both ends
    clips.push(clean_clip(&json!({ "id": free_id(&clips, "c"), "start": jn(lo), "extend": "both" }), &act));
    set(&mut a, "clips", Value::Array(clips));
    tidy(&mut a);
    a
}
/// `addClip(anim, actionId, start)`
pub fn add_clip(anim: &Value, action_id: &Value, start: f64) -> Value {
    let Some(act) = field(anim, "actions").iter().find(|x| x.get("id") == Some(action_id)).cloned() else { return anim.clone() };
    if !start.is_finite() || field(anim, "clips").len() >= LIM_CLIPS {
        return anim.clone();
    }
    let mut a = anim.clone();
    let mut clips = field(&a, "clips").to_vec();
    let c = clean_clip(&json!({ "id": free_id(&clips, "c"), "start": jn(start) }), &act);
    clips.push(c.clone());
    set(&mut a, "clips", Value::Array(clips));
    grow(&mut a, num_f(&c, "start") + (num_f(&c, "to") - num_f(&c, "from")) * num_f(&c, "scale") * num_f(&c, "repeat"));
    a
}
/// `setClip(anim, id, patch)`
pub fn set_clip(anim: &Value, id: &Value, patch: &Value) -> Value {
    let Some(i) = field(anim, "clips").iter().position(|c| c.get("id") == Some(id)) else { return anim.clone() };
    if !patch.is_object() {
        return anim.clone();
    }
    let mut a = anim.clone();
    let c = field(&a, "clips")[i].clone();
    let Some(act) = field(&a, "actions").iter().find(|x| x.get("id") == c.get("action")).cloned() else { return anim.clone() };
    let mut next = c;
    for k in ["name", "start", "from", "to", "scale", "repeat", "blend", "influence", "mute", "extend"] {
        if let Some(v) = patch.get(k) {
            set(&mut next, k, v.clone());
        }
    }
    let mut clips = field(&a, "clips").to_vec();
    clips[i] = clean_clip(&next, &act);
    if let Some(order) = patch.get("order").and_then(Value::as_f64).filter(|o| js::is_integer(*o)) {
        let x = clips.remove(i);
        let at = clamp(order, 0.0, clips.len() as f64) as usize;
        clips.insert(at, x);
    }
    set(&mut a, "clips", Value::Array(clips.clone()));
    if let Some(cc) = clips.iter().find(|x| x.get("id") == Some(id)) {
        grow(&mut a, num_f(cc, "start") + (num_f(cc, "to") - num_f(cc, "from")) * num_f(cc, "scale") * num_f(cc, "repeat"));
    }
    a
}
/// `removeClip(anim, id)`: remove a clip; an action no clip plays any more goes with it.
pub fn remove_clip(anim: &Value, id: &Value) -> Value {
    if !field(anim, "clips").iter().any(|c| c.get("id") == Some(id)) {
        return anim.clone();
    }
    let mut a = anim.clone();
    let clips: Vec<Value> = field(&a, "clips").iter().filter(|c| c.get("id") != Some(id)).cloned().collect();
    let actions: Vec<Value> =
        field(&a, "actions").iter().filter(|x| clips.iter().any(|c| c.get("action") == x.get("id"))).cloned().collect();
    set(&mut a, "clips", Value::Array(clips));
    set(&mut a, "actions", Value::Array(actions));
    tidy(&mut a);
    a
}

/// `fromScenes(scenes, {move, hold})`: camera keys from saved scenes, in order (the walkthrough video): each scene is held
/// for `hold` seconds, and the camera moves to the next one over `move` seconds, slowing into every scene. → (keys, length)
pub fn from_scenes(scenes: &Value, move_: f64, hold: f64) -> (Vec<Value>, f64) {
    let mut keys: Vec<Value> = Vec::new();
    let mut t = 0.0;
    for sc in arr(scenes) {
        let Some(cam) = sc.get("cam").and_then(clean_cam) else { continue };
        if !keys.is_empty() {
            t += move_;
        }
        keys.push(json!({ "t": jn(r3(t)), "cam": cam.clone(), "ease": if hold > 0.0 { "hold" } else { "stop" } }));
        if hold > 0.0 {
            t += hold;
            keys.push(json!({ "t": jn(r3(t)), "cam": cam, "ease": "stop" }));
        }
    }
    (sort_keys(keys), js::max(0.5, r3(t)))
}

// ---- putKeys ----

/// `putKeys(anim, target, prop, keys, {name, rest})`: many keys on one property track at once (a bake): each `{t, v, ease}`;
/// a key at the time of one already there replaces it.
pub fn put_keys(anim: &Value, target: &Value, prop: &Value, keys: &Value, name: &Value, rest: &Value) -> Value {
    let ks = arr(keys);
    let Some(k0) = ks.first() else { return anim.clone() };
    let mut a = set_prop_key(
        anim,
        target,
        prop,
        num_f(k0, "t"),
        k0.get("v").unwrap_or(&Value::Null),
        k0.get("ease").unwrap_or(&Value::Null),
        name,
        rest,
    );
    let i = find_prop(&a, target.as_str().unwrap_or(""), prop.as_str().unwrap_or(""));
    if i < 0 {
        return anim.clone();
    }
    let i = i as usize;
    let n = field(&a, "props")[i].get("keys").and_then(|k| arr(k).first()).and_then(|k| k.get("v")).map_or(0, |v| arr(v).len());
    let mut add2: Vec<Value> = Vec::new();
    for k in ks.iter().skip(1) {
        let t = num_f(k, "t");
        if !t.is_finite() || t < 0.0 || t > LIM_LENGTH || !k.get("v").is_some_and(|v| is_vec(v, Some(n))) {
            continue;
        }
        add2.push(json!({ "t": jn(r3(t)), "v": k.get("v").cloned().unwrap_or(Value::Null), "ease": clean_ease(k.get("ease").unwrap_or(&Value::Null)) }));
    }
    let mut all = keys_of(&field(&a, "props")[i]);
    all.extend(add2.iter().cloned());
    let mut sorted = sort_keys(all);
    sorted.truncate(LIM_KEYS);
    if let Some(p) = arr_mut(&mut a, "props").and_then(|p| p.get_mut(i)) {
        set(p, "keys", Value::Array(sorted));
    }
    for k in &add2 {
        grow(&mut a, kt(k));
    }
    a
}
