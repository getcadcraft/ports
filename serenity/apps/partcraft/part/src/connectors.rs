//! connectors.js (0.17.0) — a connector is a frame (origin, Z direction, turn about Z) kept on a part, not geometry (0.14 MW.370).
//! Pure maths, no kernel: placement kinds give an origin and a Z; flip, turn (degrees) and offset (mm along Z) finish the frame; a
//! joint between two connectors is frame to frame. The part keeps them as the list `part.connectors`.

use crate::js;
use crate::jv;
use crate::topo_refs as tr;
use crate::vec::{V3, add, cross, dot, mul, sub};
use serde_json::Value;

pub const JOINT_KINDS: [&str; 5] = ["rigid", "revolute", "slider", "cylindrical", "ball"];
pub const MAX_CONNECTORS: usize = 500;

fn p3(x: Option<&Value>) -> V3 {
    let a = jv::arr(x);
    let n = |i: usize| jv::as_num(a.get(i)).unwrap_or(f64::NAN);
    [n(0), n(1), n(2)]
}

/// `norm(a)` of connectors.js: a zero direction is an error (a programmer guard on a bad record).
fn norm(a: V3) -> Result<V3, String> {
    let l = js::hypot3(a[0], a[1], a[2]);
    if !(l > 1e-12) {
        return Err("connector: zero direction".into());
    }
    Ok([a[0] / l, a[1] / l, a[2] / l])
}

/// Any X perpendicular to z (stable choice).
fn base_x(z: V3) -> Result<V3, String> {
    let h = if z[2].abs() < 0.9 { [0.0, 0.0, 1.0] } else { [1.0, 0.0, 0.0] };
    norm(cross(h, z))
}

/// `placement(p)` → (origin, z): `{kind:'face',o,n}` `{kind:'axis',o,d}` `{kind:'vertex',p,z?}` `{kind:'edge',a,b,n?}`
/// `{kind:'typed',origin,z|angles:[rx,ry] deg}`.
pub fn placement(p: &Value) -> Result<(V3, V3), String> {
    match jv::s(p, "kind") {
        "face" => Ok((p3(p.get("o")), norm(p3(p.get("n")))?)),
        "axis" => Ok((p3(p.get("o")), norm(p3(p.get("d")))?)),
        "vertex" => {
            let z = if jv::truthy(p.get("z")) { p3(p.get("z")) } else { [0.0, 0.0, 1.0] };
            Ok((p3(p.get("p")), norm(z)?))
        }
        "edge" => {
            let (a, b) = (p3(p.get("a")), p3(p.get("b")));
            let n = if jv::truthy(p.get("n")) { p3(p.get("n")) } else { sub(b, a) };
            Ok((mul(add(a, b), 0.5), norm(n)?))
        }
        "typed" => {
            let origin = p3(p.get("origin"));
            if jv::truthy(p.get("z")) {
                return Ok((origin, norm(p3(p.get("z")))?));
            }
            let ang = if jv::truthy(p.get("angles")) { Some(jv::arr(p.get("angles"))) } else { None };
            let g = |i: usize| match ang {
                None => 0.0,
                Some(a) => a.get(i).map_or(f64::NAN, |x| jv::as_num(Some(x)).unwrap_or(f64::NAN)) * core::f64::consts::PI / 180.0,
            };
            let (rx, ry) = (g(0), g(1));
            // tilt about X, then about Y, from +Z
            let z1 = [0.0, -js::sin(rx), js::cos(rx)];
            Ok((origin, norm([z1[2] * js::sin(ry), z1[1], z1[2] * js::cos(ry)])?))
        }
        other => Err(format!(
            "connector: unknown placement {}",
            if jv::truthy(p.get("kind")) { other.to_string() } else { "undefined".to_string() }
        )),
    }
}

/// A finished frame `{ o, x, y, z }`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CFrame {
    pub o: V3,
    pub x: V3,
    pub y: V3,
    pub z: V3,
}
impl CFrame {
    pub fn to_json(&self) -> Value {
        jv::obj(vec![("o", jv::pt3(self.o)), ("x", jv::pt3(self.x)), ("y", jv::pt3(self.y)), ("z", jv::pt3(self.z))])
    }
}

/// `frame(c)`: the finished frame of a connector `{ place, flip, turn, offset }`. Flip reverses Z (and Y, keeping a right hand).
pub fn frame(c: &Value) -> Result<CFrame, String> {
    let (o, z0) = placement(c.get("place").unwrap_or(&Value::Null))?;
    let flip = jv::truthy(c.get("flip"));
    let z = if flip { mul(z0, -1.0) } else { z0 };
    let x0 = base_x(z0)?;
    let x = if flip { mul(x0, 1.0) } else { x0 };
    let y = cross(z, x);
    let num = |k: &str| if jv::truthy(c.get(k)) { jv::as_num(c.get(k)).unwrap_or(f64::NAN) } else { 0.0 };
    let t = num("turn") * core::f64::consts::PI / 180.0;
    let (ct, st) = (js::cos(t), js::sin(t));
    let xt = add(mul(x, ct), mul(y, st));
    let y = cross(z, xt);
    Ok(CFrame { o: add(o, mul(z, num("offset"))), x: xt, y, z })
}

/// `snapKindFirst(a)`: joint kind at a snap: the first part's suggestion wins; rigid if none or unknown.
pub fn snap_kind_first(a: Option<&Value>) -> String {
    match a.and_then(|x| x.get("kind")).and_then(Value::as_str) {
        Some(k) if JOINT_KINDS.contains(&k) => k.to_string(),
        _ => "rigid".to_string(),
    }
}

fn r9(x: f64) -> f64 {
    js::fixed_num(x, 9)
}
fn r9v(v: V3) -> Value {
    jv::nums(&v.map(r9))
}

/// `placeFromRef(tbl, ref)`: the placement a reference gives now. `tbl` = topo-refs `tables()` of the rebuild; `ref` = `{ at, on,
/// face? }`. → `{ place, on }` (on: the reference moved to where the record is now), or None when what it was on is gone.
pub fn place_from_ref(tbl: &Value, rf: &Value) -> Result<Option<(Value, Value)>, String> {
    let at = jv::s(rf, "at");
    let kind = if at == "round" { "face" } else { at };
    let on_ref = rf.get("on").unwrap_or(&Value::Null);
    let rec = tr::find(kind, tbl, on_ref);
    if rec.is_null() {
        return Ok(None);
    }
    let on = tr::ref_of(kind, &rec)?;
    let face_named =
        |name: &Value| tr::find("face", tbl, &jv::obj(vec![("name", name.clone()), ("at", rec.get("at").cloned().unwrap_or(Value::Null))]));
    let rat = p3(rec.get("at"));
    let place = if at == "face" && jv::truthy(rec.get("n")) {
        Some(jv::obj(vec![("kind", "face".into()), ("o", r9v(rat)), ("n", r9v(p3(rec.get("n"))))]))
    } else if at == "round" && jv::truthy(rec.get("axis")) {
        let ax = rec.get("axis").unwrap_or(&Value::Null);
        let d = norm(p3(ax.get("d")))?;
        let ao = p3(ax.get("o"));
        let o = add(ao, mul(d, dot(sub(rat, ao), d)));
        Some(jv::obj(vec![("kind", "axis".into()), ("o", r9v(o)), ("d", r9v(d))]))
    } else if at == "vertex" {
        Some(jv::obj(vec![("kind", "vertex".into()), ("p", r9v(rat))]))
    } else if at == "edge" && jv::truthy(rec.get("circ")) {
        // a round edge: its centre, along its axis, pointing out of the flat face it lies on
        let circ = rec.get("circ").unwrap_or(&Value::Null);
        let mut d = norm(p3(circ.get("n")))?;
        let flat = jv::arr(rec.get("faces"))
            .iter()
            .map(&face_named)
            .find(|f| !f.is_null() && jv::is_str(f.get("type"), "plane") && jv::truthy(f.get("n")));
        if let Some(f) = flat
            && dot(d, p3(f.get("n"))) < 0.0
        {
            d = mul(d, -1.0);
        }
        Some(jv::obj(vec![("kind", "axis".into()), ("o", r9v(p3(circ.get("c")))), ("d", r9v(d))]))
    } else if at == "edge" {
        let f = if jv::truthy(rf.get("face")) { Some(face_named(rf.get("face").unwrap_or(&Value::Null))) } else { None };
        if jv::truthy(rf.get("face")) && !f.as_ref().is_some_and(|f| !f.is_null() && jv::truthy(f.get("n"))) {
            return Ok(None);
        }
        let mut o = jv::obj(vec![("kind", "edge".into()), ("a", r9v(p3(rec.get("a")))), ("b", r9v(p3(rec.get("b"))))]);
        if let Some(f) = f.filter(|f| !f.is_null()) {
            jv::set(&mut o, "n", r9v(p3(f.get("n"))));
        }
        Some(o)
    } else {
        None
    };
    Ok(place.map(|p| (p, on)))
}

/// `resolve(c, live)`: a lost reference keeps the last frame and is flagged.
pub fn resolve(c: &Value, live: Option<&Value>) -> Result<Value, String> {
    let mut o = c.clone();
    match live {
        Some(l) => {
            let mut tmp = c.clone();
            jv::set(&mut tmp, "place", l.clone());
            jv::set(&mut o, "last", frame(&tmp)?.to_json());
            jv::set(&mut o, "lost", false.into());
        }
        None => jv::set(&mut o, "lost", true.into()),
    }
    Ok(o)
}

/// `frameOf(c)`: the last frame of a lost connector, else its frame.
pub fn frame_of(c: &Value) -> Result<CFrame, String> {
    if jv::truthy(c.get("lost")) && jv::truthy(c.get("last")) {
        let l = c.get("last").unwrap_or(&Value::Null);
        return Ok(CFrame { o: p3(l.get("o")), x: p3(l.get("x")), y: p3(l.get("y")), z: p3(l.get("z")) });
    }
    frame(c)
}

/// `nextId(part)`: the next free connector id.
pub fn next_id(part: &Value) -> String {
    let mut n = 0.0;
    for c in jv::arr(part.get("connectors")) {
        let v = js::str_num(js::string_of(c.get("id")).get(1..).unwrap_or(""));
        n = js::max(n, if v.is_nan() || v == 0.0 { 0.0 } else { v });
    }
    format!("c{}", js::num_str(n + 1.0))
}
