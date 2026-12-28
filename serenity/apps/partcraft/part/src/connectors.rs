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

/// A placed instance `{ R: 3 rows, t }`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    pub r: [V3; 3],
    pub t: V3,
}

/// `toWorld(f, T)`: transform a local frame by a placed instance.
pub fn to_world(f: &CFrame, t: &Placed) -> CFrame {
    let rot = |v: V3| [dot(t.r[0], v), dot(t.r[1], v), dot(t.r[2], v)];
    CFrame { o: add(rot(f.o), t.t), x: rot(f.x), y: rot(f.y), z: rot(f.z) }
}

/// `align(fa, fb, opposed)`: where instance B must go so connector frame `fb` meets `fa` (world frames): the rotation R (rows) and the
/// translation t taking fb onto fa, Z against Z when opposed (face-to-face kinds), else Z with Z.
pub fn align(fa: &CFrame, fb: &CFrame, opposed: bool) -> Placed {
    let tx = if opposed { mul(fa.x, 1.0) } else { fa.x };
    let tz = if opposed { mul(fa.z, -1.0) } else { fa.z };
    let ty = cross(tz, tx);
    let row = |i: usize| -> V3 {
        let mut r = [0.0; 3];
        for (j, slot) in r.iter_mut().enumerate() {
            *slot = tx[i] * fb.x[j] + ty[i] * fb.y[j] + tz[i] * fb.z[j];
        }
        r
    };
    let r = [row(0), row(1), row(2)];
    let rb = [dot(r[0], fb.o), dot(r[1], fb.o), dot(r[2], fb.o)];
    Placed { r, t: sub(fa.o, rb) }
}

const AT: [&str; 4] = ["face", "round", "edge", "vertex"];

fn vec3(x: Option<&Value>) -> bool {
    let a = jv::arr(x);
    a.len() == 3 && a.iter().all(|n| n.as_f64().is_some_and(|f| f.is_finite() && f.abs() <= 1e7))
}
fn fin(x: Option<&Value>, lim: f64) -> f64 {
    match x.and_then(Value::as_f64) {
        Some(f) if f.is_finite() && f.abs() <= lim => f,
        _ => 0.0,
    }
}
fn non_zero(a: V3) -> bool {
    js::hypot3(a[0], a[1], a[2]) > 1e-9
}
fn vecs(p: &Value, keys: &[&str]) -> bool {
    keys.iter().all(|k| vec3(p.get(*k)))
}
fn copy3(p: &Value, k: &str) -> Value {
    Value::Array(jv::arr(p.get(k)).to_vec())
}

/// `cleanPlace(p)`.
fn clean_place(p: Option<&Value>) -> Option<Value> {
    let p = p.filter(|p| p.is_object())?;
    match jv::s(p, "kind") {
        "face" if vecs(p, &["o", "n"]) && non_zero(p3(p.get("n"))) => {
            Some(jv::obj(vec![("kind", "face".into()), ("o", copy3(p, "o")), ("n", copy3(p, "n"))]))
        }
        "axis" if vecs(p, &["o", "d"]) && non_zero(p3(p.get("d"))) => {
            Some(jv::obj(vec![("kind", "axis".into()), ("o", copy3(p, "o")), ("d", copy3(p, "d"))]))
        }
        "vertex" if vec3(p.get("p")) => {
            let mut o = jv::obj(vec![("kind", "vertex".into()), ("p", copy3(p, "p"))]);
            if vec3(p.get("z")) && non_zero(p3(p.get("z"))) {
                jv::set(&mut o, "z", copy3(p, "z"));
            }
            Some(o)
        }
        "edge" if vecs(p, &["a", "b"]) => {
            let n = vec3(p.get("n")) && non_zero(p3(p.get("n")));
            if n || non_zero(sub(p3(p.get("b")), p3(p.get("a")))) {
                let mut o = jv::obj(vec![("kind", "edge".into()), ("a", copy3(p, "a")), ("b", copy3(p, "b"))]);
                if n {
                    jv::set(&mut o, "n", copy3(p, "n"));
                }
                Some(o)
            } else {
                None
            }
        }
        "typed" if vec3(p.get("origin")) => {
            let ang = p.get("angles").filter(|a| a.is_array());
            let a = |k: usize| jv::num(fin(ang.and_then(|a| a.get(k)), 36000.0));
            Some(jv::obj(vec![("kind", "typed".into()), ("origin", copy3(p, "origin")), ("angles", Value::Array(vec![a(0), a(1)]))]))
        }
        _ => None,
    }
}

/// `cleanConnectors(raw)`: a file's `connectors` to the clean list (a broken one is dropped, a repeated id too).
pub fn clean_connectors(raw: Option<&Value>) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();
    let mut ids: Vec<String> = Vec::new();
    for c in raw.and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]) {
        if out.len() >= MAX_CONNECTORS {
            break;
        }
        let Some(id) = c.get("id").and_then(Value::as_str).filter(|_| c.is_object()) else { continue };
        if !crate::re::prefixed_id(id, 'c') || ids.iter().any(|x| x == id) {
            continue;
        }
        let Some(place) = clean_place(c.get("place")) else { continue };
        let rf = c.get("ref").filter(|r| jv::truthy(Some(r)));
        let cref = rf.and_then(|r| {
            let at = r.get("at").and_then(Value::as_str).filter(|a| AT.contains(a))?;
            let on = tr::clean_ref(if at == "round" { "face" } else { at }, r.get("on"));
            jv::truthy(Some(&on)).then(|| (at.to_string(), on, r))
        });
        ids.push(id.to_string());
        let name_raw = match c.get("name") {
            None | Some(Value::Null) => String::new(),
            other => js::string_of(other),
        };
        let name: String = js::slice16(&name_raw.chars().map(|ch| if (ch as u32) < 0x20 { ' ' } else { ch }).collect::<String>(), 80);
        let mut o = jv::obj(vec![("id", id.into()), ("name", (if name.is_empty() { id.to_string() } else { name }).into())]);
        if let Some((at, on, r)) = cref {
            let mut rr = jv::obj(vec![("at", at.into()), ("on", on)]);
            if let Some(f) = r.get("face").and_then(Value::as_str).filter(|f| js::len16(f) <= 400) {
                jv::set(&mut rr, "face", f.into());
            }
            jv::set(&mut o, "ref", rr);
        }
        jv::set(&mut o, "place", place);
        if c.get("flip").and_then(Value::as_bool) == Some(true) {
            jv::set(&mut o, "flip", true.into());
        }
        if fin(c.get("turn"), 36000.0) != 0.0 {
            jv::set(&mut o, "turn", c.get("turn").cloned().unwrap_or(Value::Null));
        }
        if fin(c.get("offset"), 1e7) != 0.0 {
            jv::set(&mut o, "offset", c.get("offset").cloned().unwrap_or(Value::Null));
        }
        if let Some(k) = c.get("kind").and_then(Value::as_str).filter(|k| JOINT_KINDS.contains(k)) {
            jv::set(&mut o, "kind", k.into());
        }
        if c.get("hidden").and_then(Value::as_bool) == Some(true) {
            jv::set(&mut o, "hidden", true.into());
        }
        if c.get("lost").and_then(Value::as_bool) == Some(true) {
            jv::set(&mut o, "lost", true.into());
        }
        out.push(o);
    }
    out
}

/// `resolveConnectors(part, regen)`: after a whole rebuild every connector follows what it is on; gone, it stays where it was and is
/// marked. → how many changed.
pub fn resolve_connectors(part: &mut Value, regen: Option<&Value>) -> Result<usize, String> {
    if jv::arr(part.get("connectors")).is_empty() {
        return Ok(0);
    }
    let tbl = tr::tables(regen);
    if jv::arr(tbl.get("faces")).is_empty() {
        return Ok(0);
    }
    let sig = |c: &Value| -> String {
        let a = Value::Array(vec![
            c.get("place").cloned().unwrap_or(Value::Null),
            (c.get("lost").and_then(Value::as_bool) == Some(true)).into(),
            c.get("ref").and_then(|r| r.get("on")).cloned().unwrap_or(Value::Null),
        ]);
        jv::stringify(&a)
    };
    let mut changed = 0;
    let n = jv::arr(part.get("connectors")).len();
    for k in 0..n {
        let Some(c) = part.get("connectors").and_then(|l| l.get(k)).cloned() else { continue };
        let Some(rf) = c.get("ref").filter(|r| jv::truthy(Some(r))) else { continue };
        let was = sig(&c);
        let now = place_from_ref(&tbl, rf)?;
        if let Some(cm) = part.get_mut("connectors").and_then(|l| l.get_mut(k)) {
            match now {
                Some((place, on)) => {
                    jv::set(cm, "place", place);
                    if let Some(r) = cm.get_mut("ref") {
                        jv::set(r, "on", on);
                    }
                    jv::del(cm, "lost");
                }
                None => jv::set(cm, "lost", true.into()),
            }
            if sig(cm) != was {
                changed += 1;
            }
        }
    }
    Ok(changed)
}
