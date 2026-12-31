//! resizehole.js (0.15 MW.811, 0.17.0): the data and checks of "Resize hole or boss".
//!
//! `resizehole { faces: [FaceRef] (exactly one: the round wall of a hole or a round boss), diameter: mm (0 = as it is), moveU, moveV: mm,
//! how far its axis moves across itself, along the two directions of moveAxes(axis) }`. Built by the mesh kernel (resizehole-mesh.js).
//!
//! The labels (`RESIZEHOLE_LABELS`) and the three `registerParamField` calls are the UI's and the parameter registry's.

use crate::i18n::{F, t};
use crate::vec;
use crate::{js, jv};
use serde_json::Value;
use std::collections::HashSet;

/// `RESIZEHOLE_BASE`: the base name of a new feature.
pub const BASE: &str = "ResizeHole";

/// What `moveAxes` answers: the two directions and, for an axis along X, Y or Z, which model axes they are.
#[derive(Clone, Debug, PartialEq)]
pub struct MoveAxes {
    pub u: vec::V3,
    pub v: vec::V3,
    pub names: Option<[char; 2]>,
}

/// `moveAxes(d)`: the two directions a hole or boss with axis `d` moves along. An axis along X, Y or Z moves along the other two model
/// axes (in X, Y, Z order); a leaning axis gets two directions square to it.
pub fn move_axes(d: vec::V3) -> MoveAxes {
    let n = vec::norm(d);
    if let Some(k) = (0..3).find(|&i| n.get(i).is_some_and(|x| js::abs(*x) > 1.0 - 1e-7)) {
        let rest: Vec<usize> = (0..3).filter(|&i| i != k).collect();
        let (a, b) = (rest.first().copied().unwrap_or(0), rest.get(1).copied().unwrap_or(0));
        let unit = |at: usize| {
            let mut v = [0.0; 3];
            if let Some(x) = v.get_mut(at) {
                *x = 1.0;
            }
            v
        };
        let name = |at: usize| ['X', 'Y', 'Z'].get(at).copied().unwrap_or('X');
        return MoveAxes { u: unit(a), v: unit(b), names: Some([name(a), name(b)]) };
    }
    let first = n.iter().copied().find(|x| js::abs(*x) > 1e-9).filter(|x| *x != 0.0).unwrap_or(1.0);
    let fr = vec::frame_for(if first < 0.0 { vec::mul(n, -1.0) } else { n }, [0.0, 0.0, 0.0]);
    MoveAxes { u: fr.x, v: fr.y, names: None }
}

/// `resizeholeStart(face)`: the values a step takes when a face is picked for it: that face's diameter, not moved.
pub fn resizehole_start(face: Option<&Value>) -> Value {
    let r = face.and_then(|f| jv::as_num(f.get("r"))).filter(|r| *r > 0.0);
    jv::obj(vec![
        ("diameter", r.map_or(jv::unum(0), |r| jv::num(js::fixed_num(r * 2.0, 6)))),
        ("moveU", jv::unum(0)),
        ("moveV", jv::unum(0)),
    ])
}

/// `resizeholeProblem(f)`: the one thing wrong with the values, as a language key, or None.
pub fn resizehole_problem(f: &Value) -> Option<&'static str> {
    let d = jv::as_num(f.get("diameter"));
    if !d.is_some_and(|d| d.is_finite() && (0.0..=1e5).contains(&d)) {
        return Some("resizehole.err.diameter");
    }
    for k in ["moveU", "moveV"] {
        if !jv::as_num(f.get(k)).is_some_and(|x| x.is_finite() && js::abs(x) <= 1e5) {
            return Some("resizehole.err.move");
        }
    }
    None
}

/// What `readResizehole` asks of the part reader (`c`): is a name good, which features a name uses, and the ids that exist.
pub struct ReadCtx<'a> {
    pub good_name: &'a dyn Fn(Option<&Value>) -> bool,
    pub name_features: &'a dyn Fn(&str) -> Vec<String>,
    pub ids: &'a HashSet<String>,
}

/// `readResizehole(f, g, c)`: read the file's step `f` into the feature `g` (changed in place), or the error text.
pub fn read_resizehole(f: &Value, g: &mut Value, c: &ReadCtx) -> Result<(), String> {
    let name = js::str_of(g.get("name"));
    let need = |ok: bool, key: &str| if ok { Ok(()) } else { Err(t(key, &[("name", F::S(name.clone()))])) };
    let faces = f.get("faces").and_then(Value::as_array);
    need(faces.is_some_and(|a| a.len() <= 1), "model.file.bad.its_face_list")?;
    let mut out: Vec<Value> = Vec::new();
    for r in faces.map(Vec::as_slice).unwrap_or(&[]) {
        let ok = jv::truthy(Some(r))
            && (c.good_name)(r.get("name"))
            && r.get("name").and_then(Value::as_str).is_some_and(|n| (c.name_features)(n).iter().all(|x| c.ids.contains(x)));
        need(ok, "model.file.bad.a_face_reference")?;
        let at = r.get("at");
        let at_ok = at.is_none()
            || at
                .and_then(Value::as_array)
                .is_some_and(|a| a.len() == 3 && a.iter().all(|x| jv::finite(Some(x)).is_some_and(|n| js::abs(n) <= 1e9)));
        need(at_ok, "model.file.bad.a_face_position")?;
        let mut o = jv::obj(vec![("name", r.get("name").cloned().unwrap_or(Value::Null))]);
        if let Some(a) = at.filter(|a| jv::truthy(Some(a))) {
            jv::set(&mut o, "at", a.clone());
        }
        out.push(o);
    }
    jv::set(g, "faces", Value::Array(out));
    for k in ["diameter", "moveU", "moveV"] {
        let v = f.get(k).filter(|v| !v.is_null()).cloned().unwrap_or_else(|| jv::unum(0));
        jv::set(g, k, v);
    }
    need(resizehole_problem(g).is_none(), "resizehole.file.bad.value")
}

/// `usesResizehole(part)`: does the part have a Resize hole step?
pub fn uses_resizehole(part: &Value) -> bool {
    jv::arr(part.get("features")).iter().any(|f| jv::is_str(f.get("type"), "resizehole"))
}
