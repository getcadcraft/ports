//! asm-from.js (0.17.0) — MW.1483: a joint's Offset X, Y or Z measured from a flat face or a straight edge of the first side's part,
//! and the catches of a joint mark dragged on its face. DOM-free.
//!   joint.from = { ox | oy | offset: { from: { at: 'face' | 'edge', on: <topo-refs reference> }, d, s, name } }

use crate::asm_origin as ao;
use crate::js;
use crate::jv;
use crate::topo_refs as tr;
use crate::vec::{self as v, M4, V3};
use serde_json::Value;

pub const FROM_KEYS: [&str; 3] = ["ox", "oy", "offset"];
const SQUARE_DEG: f64 = 0.5;

fn axis_of(key: &str) -> usize {
    match key {
        "ox" => 0,
        "oy" => 1,
        _ => 2,
    }
}
fn col(m: &M4, k: usize) -> V3 {
    [m[k * 4], m[k * 4 + 1], m[k * 4 + 2]]
}
fn p3(x: Option<&Value>) -> V3 {
    let a = jv::arr(x);
    let n = |i: usize| jv::as_num(a.get(i)).unwrap_or(f64::NAN);
    [n(0), n(1), n(2)]
}
fn r9(x: f64) -> f64 {
    js::fixed_num(x, 9) + 0.0
}

/// What a reference means on a build: a face (unit normal and a point on it) or a straight edge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RefGeo {
    Face { n: V3, q: V3 },
    Edge { a: V3, b: V3 },
}

/// `refFromPick(build, { face, edge })`: the record of a face (by its index in the build) or an edge → the reference a joint keeps.
pub fn ref_from_pick(build: Option<&Value>, face: Option<usize>, edge: Option<usize>) -> Option<Value> {
    let tbl = tr::tables(build);
    let by_index = |list: &str, i: usize| jv::arr(tbl.get(list)).iter().find(|x| jv::as_num(x.get("index")) == Some(i as f64)).cloned();
    if let Some(e) = edge {
        let e = by_index("edges", e)?;
        return if jv::is_str(e.get("type"), "line") {
            Some(jv::obj(vec![("at", "edge".into()), ("on", tr::ref_of("edge", &e).ok()?)]))
        } else {
            None
        };
    }
    let f = by_index("faces", face?)?;
    if jv::is_str(f.get("type"), "plane") && jv::truthy(f.get("n")) && jv::truthy(f.get("name")) {
        Some(jv::obj(vec![("at", "face".into()), ("on", tr::ref_of("face", &f).ok()?)]))
    } else {
        None
    }
}

/// `refGeometry(build, ref)`: what a reference means on this build, or None when it is gone.
pub fn ref_geometry(build: Option<&Value>, rf: &Value) -> Option<RefGeo> {
    let tbl = tr::tables(build);
    let at = jv::s(rf, "at");
    let rec = tr::find(at, &tbl, rf.get("on").unwrap_or(&Value::Null));
    if rec.is_null() {
        return None;
    }
    if at == "face" {
        return if jv::is_str(rec.get("type"), "plane") && jv::truthy(rec.get("n")) && jv::truthy(rec.get("at")) {
            Some(RefGeo::Face { n: v::norm(p3(rec.get("n"))), q: p3(rec.get("at")) })
        } else {
            None
        };
    }
    if jv::is_str(rec.get("type"), "line") { Some(RefGeo::Edge { a: p3(rec.get("a")), b: p3(rec.get("b")) }) } else { None }
}

/// `refName(part, ref)`: the names of the features a reference belongs to, for a person ("Slot"), from the part.
pub fn ref_name(part: &Value, rf: &Value) -> String {
    let on = rf.get("on").unwrap_or(&Value::Null);
    let name =
        if jv::is_str(rf.get("at"), "face") { js::string_of(on.get("name")) } else { js::string_of(jv::arr(on.get("faces")).first()) };
    let id = tr::features_of(&name).into_iter().next();
    let found = id.as_ref().and_then(|id| {
        jv::arr(part.get("features"))
            .iter()
            .find(|f| jv::is_str(f.get("id"), id))
            .map(|f| f.get("name"))
            .filter(|n| jv::truthy(*n))
            .map(|n| js::string_of(n))
    });
    found.or(id).unwrap_or_default()
}

/// What `refPosition` answers: `{ v, nk }` or `{ square: false }`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Position {
    At { v: f64, nk: f64 },
    NotSquare,
}

/// `refPosition(frame, key, values, geo)`: the value of offset `key` that lies ON the reference, the joint's other two offsets being
/// `values`. `frame` is the first side's mate frame (part coordinates, column-major).
pub fn ref_position(frame: &M4, key: &str, values: &Value, geo: &RefGeo) -> Position {
    let k = axis_of(key);
    let e = col(frame, k);
    let mut p = col(frame, 3);
    for (i, other) in FROM_KEYS.iter().enumerate() {
        if *other != key {
            let x = or0(values.get(*other));
            p = v::add(p, v::mul(col(frame, i), x));
        }
    }
    match geo {
        RefGeo::Face { n, q } => {
            let along = v::dot(*n, e);
            if along.abs() < js::cos(SQUARE_DEG * core::f64::consts::PI / 180.0) {
                return Position::NotSquare;
            }
            Position::At { v: v::dot(*n, v::sub(*q, p)) / along, nk: js::sign(along) }
        }
        RefGeo::Edge { a, b } => {
            if v::dot(v::norm(v::sub(*b, *a)), e).abs() > js::sin(SQUARE_DEG * core::f64::consts::PI / 180.0) {
                return Position::NotSquare;
            }
            Position::At { v: v::dot(v::sub(*a, col(frame, 3)), e), nk: 0.0 }
        }
    }
}

/// `put(j, key, v)`: put a value on offset `key` (X and Y of 0 are not kept, as before).
fn put(j: &mut Value, key: &str, x: f64) {
    if (x == 0.0 || x.is_nan()) && key != "offset" {
        jv::del(j, key);
    } else {
        jv::set(j, key, jv::num(x));
    }
}

/// `sideOf(value, v, s0)`: the distance and the side that mean the value `value`, the reference being at `v`. `s0`: the side to keep
/// when on the reference.
fn side_of(value: f64, x: f64, s0: f64) -> (f64, f64) {
    let gap = value - x;
    if gap.abs() < 1e-7 { (0.0, s0) } else { (r9(gap.abs()), if gap > 0.0 { 1.0 } else { -1.0 }) }
}

/// `v || 0` used as a number: a falsy value is 0, a string is coerced, anything else that is not a number is NaN.
pub fn or0(x: Option<&Value>) -> f64 {
    if !jv::truthy(x) {
        return 0.0;
    }
    match x {
        Some(Value::String(s)) => js::str_num(s),
        other => jv::as_num(other).unwrap_or(f64::NAN),
    }
}

fn num_or0(j: &Value, key: &str) -> f64 {
    or0(j.get(key))
}

/// `setFrom(j, frame, build, part, key, ref)`: measure offset `key` of joint `j` from the picked reference: the joint stays where it is
/// and `d` is its distance from there. → false when the reference is not square to the offset's direction (or is gone).
pub fn set_from(j: &mut Value, frame: &M4, build: Option<&Value>, part: &Value, key: &str, rf: &Value) -> bool {
    let Some(geo) = ref_geometry(build, rf) else { return false };
    let Position::At { v: pv, nk } = ref_position(frame, key, j, &geo) else { return false };
    // a joint that sits on the reference: X and Y are counted into the part, Z out of it
    let cur = num_or0(j, key);
    let inward = if key == "offset" {
        if nk != 0.0 && !nk.is_nan() { nk } else { 1.0 }
    } else if nk != 0.0 && !nk.is_nan() {
        -nk
    } else if pv > cur {
        -1.0
    } else {
        1.0
    };
    let (d, s) = side_of(cur, pv, inward);
    if !jv::truthy(j.get("from")) {
        jv::set(j, "from", jv::obj(vec![]));
    }
    let rec = jv::obj(vec![("from", rf.clone()), ("d", jv::num(d)), ("s", jv::num(s)), ("name", ref_name(part, rf).into())]);
    if let Some(f) = j.get_mut("from") {
        jv::set(f, key, rec);
    }
    if let Some(ex) = j.get_mut("expr").filter(|e| e.is_object()) {
        jv::del(ex, key);
    }
    true
}

/// `clearFrom(j, key)`: back to a plain offset with the value it has now.
pub fn clear_from(j: &mut Value, key: &str) {
    let Some(f) = j.get_mut("from").filter(|f| jv::truthy(Some(f))) else { return };
    jv::del(f, key);
    if f.as_object().is_some_and(|o| o.is_empty()) {
        jv::del(j, "from");
    }
}

/// `setDistance(j, key, d)`: the distance typed into a measured field.
pub fn set_distance(j: &mut Value, key: &str, d: f64) {
    if let Some(r) = j.get_mut("from").and_then(|f| f.get_mut(key)).filter(|r| jv::truthy(Some(r))) {
        jv::set(r, "d", jv::num(r9(d)));
    }
}

/// `setOffsetValue(j, frame, build, key, value)`: an offset moved another way (a drag of the mark): a measured one keeps its
/// reference and takes the new distance.
pub fn set_offset_value(j: &mut Value, frame: &M4, build: Option<&Value>, key: &str, value: f64) {
    put(j, key, value);
    let Some(rec) = j.get("from").and_then(|f| f.get(key)).filter(|r| jv::truthy(Some(r))).cloned() else { return };
    let geo = if build.is_some_and(|b| jv::truthy(Some(b))) { ref_geometry(build, rec.get("from").unwrap_or(&Value::Null)) } else { None };
    if let Some(geo) = geo
        && let Position::At { v: pv, .. } = ref_position(frame, key, j, &geo)
    {
        let s0 = jv::as_num(rec.get("s")).unwrap_or(f64::NAN);
        let (d, s) = side_of(value, pv, s0);
        if let Some(r) = j.get_mut("from").and_then(|f| f.get_mut(key)) {
            jv::set(r, "d", jv::num(d));
            jv::set(r, "s", jv::num(s));
        }
    }
}

/// What `updateFrom` could not work out: `{ joint, key, why: 'gone' | 'square', name, jointName }`.
#[derive(Clone, Debug, PartialEq)]
pub struct Lost {
    pub joint: String,
    pub key: String,
    pub why: &'static str,
    pub name: Value,
    pub joint_name: Value,
}

/// `updateFrom(asm, builds, frameOf)`: work the measured offsets of every joint out again. `frame_of(end, build, part)` = mateFrame.
/// Those that cannot be keep their last value.
pub fn update_from(asm: &mut Value, builds: &Value, frame_of: &dyn Fn(&Value, Option<&Value>, &Value) -> Result<M4, String>) -> Vec<Lost> {
    let mut out = Vec::new();
    let n = jv::arr(asm.get("joints")).len();
    for k in 0..n {
        let Some(j) = jv::arr(asm.get("joints")).get(k).cloned() else { continue };
        if !jv::truthy(j.get("from")) {
            continue;
        }
        let inst = jv::arr(asm.get("instances")).iter().find(|i| jv::strict_eq(i.get("id"), j.get("a").and_then(|a| a.get("inst"))));
        let pid = inst.map(|i| js::str_of(i.get("part")));
        let Some(p) = pid.as_ref().and_then(|pid| asm.get("parts").and_then(|ps| ps.get(pid))).filter(|p| jv::truthy(Some(p))).cloned()
        else {
            continue;
        };
        let Some(build) = pid.as_ref().and_then(|pid| builds.get(pid)).filter(|b| jv::truthy(Some(b))).cloned() else { continue };
        // the joint's own face is gone: that is said already
        let Ok(frame) = frame_of(j.get("a").unwrap_or(&Value::Null), Some(&build), p.get("part").unwrap_or(&Value::Null)) else { continue };
        for key in FROM_KEYS {
            let Some(rec) = j.get("from").and_then(|f| f.get(key)).filter(|r| jv::truthy(Some(r))) else { continue };
            let geo = ref_geometry(Some(&build), rec.get("from").unwrap_or(&Value::Null));
            // the joint as it stands now: an earlier key of this loop has changed its values
            let live = jv::arr(asm.get("joints")).get(k).cloned().unwrap_or(Value::Null);
            let got = geo.map(|g| ref_position(&frame, key, &live, &g));
            match got {
                Some(Position::At { v: pv, .. }) => {
                    let s = jv::as_num(rec.get("s")).unwrap_or(f64::NAN);
                    let d = jv::as_num(rec.get("d")).unwrap_or(f64::NAN);
                    if let Some(jm) = asm.get_mut("joints").and_then(|a| a.get_mut(k)) {
                        put(jm, key, r9(pv + s * d));
                    }
                }
                other => out.push(Lost {
                    joint: js::string_of(j.get("id")),
                    key: key.to_string(),
                    why: if other.is_some() { "square" } else { "gone" },
                    name: rec.get("name").cloned().unwrap_or(Value::Null),
                    joint_name: j.get("name").cloned().unwrap_or(Value::Null),
                }),
            }
        }
    }
    out
}

/// `readFrom(raw)`: a file's `from` (untrusted) → the clean one, or None when it is damaged.
pub fn read_from(raw: Option<&Value>) -> Option<Value> {
    let raw = raw.filter(|r| r.is_object())?;
    let mut out = jv::obj(vec![]);
    let mut any = false;
    for key in FROM_KEYS {
        let Some(r) = raw.get(key) else { continue };
        let at = r.get("from").and_then(|f| f.get("at")).and_then(Value::as_str).filter(|a| matches!(*a, "face" | "edge"));
        let on = at.map(|a| tr::clean_ref(a, r.get("from").and_then(|f| f.get("on")))).filter(|o| !o.is_null());
        let d = r.get("d").and_then(Value::as_f64).filter(|d| d.is_finite() && d.abs() <= 1e7);
        let s = r.get("s").and_then(Value::as_f64).filter(|s| *s == 1.0 || *s == -1.0);
        let (Some(at), Some(on), Some(d), Some(s)) = (at, on, d, s) else { return None };
        let name = match r.get("name") {
            Some(Value::String(n)) => js::slice16(n, 60),
            _ => String::new(),
        };
        jv::set(
            &mut out,
            key,
            jv::obj(vec![
                ("from", jv::obj(vec![("at", at.into()), ("on", on)])),
                ("d", jv::num(d)),
                ("s", jv::num(s)),
                ("name", name.into()),
            ]),
        );
        any = true;
    }
    any.then_some(out)
}

/// `catchList(build, frame)`: what a dragged mark catches on the joint's face: the corners, straight-edge middles and circle centers of
/// the flat faces in the frame's plane, and the middle of those faces. → [{ kind: 'corner' | 'middle' | 'center' | 'face', p, uv, cand? }]
pub fn catch_list(build: Option<&Value>, frame: &M4) -> Result<Vec<Value>, String> {
    let Some(build) = build.filter(|b| jv::truthy(Some(b))) else { return Ok(vec![]) };
    let (x, y, z, o) = (col(frame, 0), col(frame, 1), col(frame, 2), col(frame, 3));
    let uv = |p: V3| -> [f64; 2] {
        let q = v::sub(p, o);
        [r9(v::dot(q, x)), r9(v::dot(q, y))]
    };
    let bbox = build.get("stats").and_then(|s| s.get("bbox")).filter(|b| jv::truthy(Some(b)));
    let size = match bbox {
        Some(b) => {
            let (mx, mn) = (p3(b.get("max")), p3(b.get("min")));
            js::max_of([mx[0] - mn[0], mx[1] - mn[1], mx[2] - mn[2]])
        }
        None => 1.0,
    };
    let eps = 1e-5 * js::max(1.0, size);
    let tbl = tr::tables(Some(build));
    let faces: Vec<&Value> = jv::arr(tbl.get("faces"))
        .iter()
        .filter(|f| {
            jv::is_str(f.get("type"), "plane")
                && jv::truthy(f.get("n"))
                && jv::truthy(f.get("at"))
                && v::dot(v::norm(p3(f.get("n"))), z) > 1.0 - 1e-6
                && v::dot(v::sub(p3(f.get("at")), o), z).abs() < eps
        })
        .collect();
    let mut out: Vec<Value> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    let mut lo = [f64::INFINITY; 2];
    let mut hi = [f64::NEG_INFINITY; 2];
    let mut grow = |p: V3| {
        let q = uv(p);
        for k in 0..2 {
            lo[k] = js::min(lo[k], q[k]);
            hi[k] = js::max(hi[k], q[k]);
        }
    };
    for f in &faces {
        let idx = jv::as_num(f.get("index")).unwrap_or(-1.0);
        for c in ao::origin_candidates(Some(build), if idx >= 0.0 { idx as usize } else { usize::MAX })? {
            let p = p3(c.get("p"));
            let q = uv(p);
            let key = format!("{}{}", jv::s(&c, "kind"), q.iter().map(|v| js::to_fixed(*v, 4)).collect::<Vec<_>>().join(","));
            if seen.contains(&key) {
                continue;
            }
            seen.push(key);
            out.push(jv::obj(vec![
                ("kind", c.get("kind").cloned().unwrap_or(Value::Null)),
                ("p", jv::pt3(p)),
                ("uv", jv::nums(&q)),
                ("cand", c.clone()),
            ]));
        }
        for e in jv::arr(tbl.get("edges")) {
            if jv::arr(e.get("faces")).iter().any(|n| jv::strict_eq(Some(n), f.get("name"))) {
                if jv::truthy(e.get("circ")) {
                    for p in ao::rim_points(e, 16) {
                        grow(p);
                    }
                } else {
                    grow(p3(e.get("a")));
                    grow(p3(e.get("b")));
                }
            }
        }
    }
    if lo[0] <= hi[0] {
        let m = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0];
        let p = v::add(o, v::add(v::mul(x, m[0]), v::mul(y, m[1])));
        out.push(jv::obj(vec![("kind", "face".into()), ("p", jv::pt3(p)), ("uv", jv::nums(&m.map(r9)))]));
    }
    Ok(out)
}

/// `pickCatch(list, screen, x, y, reach)`: the catch within `reach` screen pixels of the pointer, nearest first (a corner wins a tie).
pub fn pick_catch(list: &[Value], screen: &dyn Fn(V3) -> Option<[f64; 2]>, x: f64, y: f64, reach: f64) -> Option<usize> {
    let rank = |k: &str| match k {
        "corner" => 0.0,
        "center" => 1.0,
        "middle" => 2.0,
        "face" => 3.0,
        _ => f64::NAN,
    };
    let mut best: Option<usize> = None;
    let mut bd = f64::INFINITY;
    for (n, c) in list.iter().enumerate() {
        let q = screen(p3(c.get("p")));
        let d = q.map_or(f64::INFINITY, |q| js::hypot2(q[0] - x, q[1] - y));
        let better = d < bd - 0.5 || (best.is_some_and(|b| d <= bd + 0.5 && rank(jv::s(c, "kind")) < rank(jv::s(&list[b], "kind"))));
        if d <= reach && better {
            best = Some(n);
            bd = d;
        }
    }
    best
}

/// `toStep(v, step)`: whole steps from the origin.
pub fn to_step(x: f64, step: f64) -> f64 {
    if step > 0.0 { r9(js::round(x / step) * step) } else { r9(x) }
}
