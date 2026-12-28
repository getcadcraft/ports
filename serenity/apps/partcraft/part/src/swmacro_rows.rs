//! swmacro.js (0.17.0): the text and geometry helpers the SolidWorks macro writer stands on: Windows-1252 text, feature
//! names SolidWorks accepts, balanced brackets, and the points a regen gives for the faces and edges a macro picks.
//! The macro writer itself (`partToSwb`) is not here: see the ledger.

use crate::js;
use crate::jv;
use crate::vec::{self as v, Frame, V3};
use serde_json::Value;

const CP1252_HIGH: &str = "€‚ƒ„…†‡ˆ‰Š‹ŒŽ‘’“”•–—˜™š›œžŸ";
const CP1252_BYTES: [u8; 27] = [
    0x80, 0x82, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89, 0x8a, 0x8b, 0x8c, 0x8e, 0x91, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99,
    0x9a, 0x9b, 0x9c, 0x9e, 0x9f,
];

/// `in1252(ch)`: is this character in Windows-1252?
pub fn in1252(ch: char) -> bool {
    let c = u32::from(ch);
    c == 9 || c == 10 || c == 13 || (32..127).contains(&c) || (0xa0..=0xff).contains(&c) || CP1252_HIGH.contains(ch)
}
/// `cp1252(s)`: every character outside Windows-1252 turned into "?" (line breaks and tabs into a space).
pub fn cp1252(s: &str) -> String {
    s.chars()
        .map(|ch| match ch {
            '\r' | '\n' | '\t' => ' ',
            c if in1252(c) => c,
            _ => '?',
        })
        .collect()
}
/// `toCp1252(text)`: the bytes of Windows-1252 text (characters outside it become "?").
pub fn to_cp1252(text: &str) -> Vec<u8> {
    text.chars()
        .map(|ch| {
            let c = u32::from(ch);
            if c < 0x80 || (0xa0..=0xff).contains(&c) {
                c as u8
            } else {
                CP1252_HIGH.chars().position(|h| h == ch).and_then(|k| CP1252_BYTES.get(k).copied()).unwrap_or(0x3f)
            }
        })
        .collect()
}
/// `swName(s)`: a name SolidWorks accepts for a feature or dimension (no @ " / \ : * ? < > |), at most 60 characters.
pub fn sw_name(s: &str) -> String {
    let cleaned: String = cp1252(s).chars().map(|c| if "@\"\\/:*?<>|".contains(c) { '_' } else { c }).collect();
    let t = js::trim(&cleaned);
    let out = js::slice16(t, 60);
    if out.is_empty() { "Feature".to_string() } else { out }
}
/// `balancedInside(s)`: do the outer brackets of `s` close before its end? (true when they do not)
pub fn balanced_inside(s: &str) -> bool {
    let mut d = 0_i64;
    let n = s.chars().count();
    for (i, c) in s.chars().enumerate() {
        if c == '(' {
            d += 1;
        } else if c == ')' {
            d -= 1;
            if d == 0 && i + 1 < n {
                return false;
            }
        }
    }
    true
}

/// What `ctx.at(i)` and `ctx.regen` give: a regen as the file-side value (`faces`, `edges`, `mesh`, `frames`).
pub struct Ctx<'a> {
    pub regen: Option<&'a Value>,
    pub at: &'a dyn Fn(usize) -> Option<&'a Value>,
}
fn v3_of(x: Option<&Value>) -> V3 {
    let a = jv::arr(x);
    let n = |i: usize| jv::as_num(a.get(i)).unwrap_or(f64::NAN);
    [n(0), n(1), n(2)]
}
/// `frameOfSketch(f, i, ctx)`: the frame a sketch sits in (base plane, fixed plane, or the one on a face from the regen).
pub fn frame_of_sketch(f: &Value, i: usize, ctx: &Ctx) -> Result<Option<Frame>, String> {
    let p = match f.get("plane") {
        None => return Err(read_err("undefined", "kind")),
        Some(Value::Null) => return Err(read_err("null", "kind")),
        Some(p) => p,
    };
    match p.get("kind").and_then(Value::as_str) {
        Some("base") => Ok(p.get("name").and_then(Value::as_str).and_then(v::base_plane)),
        Some("fixed") => Ok(Some(v::frame_for(v3_of(p.get("n")), v3_of(p.get("o"))))),
        _ => {
            let rg = (ctx.at)(i + 1).or(ctx.regen);
            Ok(rg.and_then(|r| r.get("frames")).and_then(|m| m.get(js::str_of(f.get("id")))).filter(|x| !x.is_null()).map(Frame::from_json))
        }
    }
}
fn read_err(what: &str, key: &str) -> String {
    format!("Cannot read properties of {what} (reading '{key}')")
}
/// A value as a template or `+` would print it: undefined and null by name.
fn shown(v: Option<&Value>) -> String {
    match v {
        None => "undefined".into(),
        Some(Value::Null) => "null".into(),
        other => js::str_of(other),
    }
}
/// `faceNameOf(ref)`.
pub fn face_name_of(r: &Value) -> String {
    if jv::truthy(r.get("name")) {
        return shown(r.get("name"));
    }
    let mut s = format!("{}.{}", shown(r.get("feature")), shown(r.get("face")));
    if jv::truthy(r.get("entity")) {
        s.push(':');
        s.push_str(&shown(r.get("entity")));
    }
    s
}
/// `facePoint(rg, test)`: a point inside a face (the largest of its triangles, its centroid put back on the face's plane).
pub fn face_point(rg: Option<&Value>, test: &dyn Fn(&Value, usize) -> bool) -> Option<V3> {
    let rg = rg?;
    let faces = rg.get("faces").and_then(Value::as_array)?;
    let mesh = rg.get("mesh").filter(|m| jv::truthy(m.get("triFace")))?;
    let ok: Vec<usize> = faces.iter().enumerate().filter(|(i, f)| test(f, *i)).map(|(i, _)| i).collect();
    if ok.is_empty() {
        return None;
    }
    let (pos, idx, tf) = (jv::arr(mesh.get("positions")), jv::arr(mesh.get("indices")), jv::arr(mesh.get("triFace")));
    let at = |list: &[Value], i: usize| list.get(i).and_then(|x| jv::as_num(Some(x))).unwrap_or(f64::NAN);
    let corner = |t: usize, k: usize| -> V3 {
        let vi = at(idx, 3 * t + k);
        let b = vi * 3.0;
        let g = |o: f64| {
            let j = b + o;
            if j >= 0.0 && j.fract() == 0.0 { at(pos, j as usize) } else { f64::NAN }
        };
        [g(0.0), g(1.0), g(2.0)]
    };
    let (mut best, mut ba, mut bc): (Option<usize>, f64, V3) = (None, 0.0, [0.0; 3]);
    for (t, f) in tf.iter().enumerate() {
        let fi = jv::as_num(Some(f)).unwrap_or(f64::NAN);
        if !(fi >= 0.0 && fi.fract() == 0.0 && ok.contains(&(fi as usize))) {
            continue;
        }
        let (a, b, c) = (corner(t, 0), corner(t, 1), corner(t, 2));
        let area = v::len(v::cross(v::sub(b, a), v::sub(c, a))) / 2.0;
        if area > ba {
            ba = area;
            best = Some(t);
            bc = v::mul(v::add(v::add(a, b), c), 1.0 / 3.0);
        }
    }
    let t = best?;
    let face = tf.get(t).and_then(|x| jv::as_num(Some(x))).and_then(|x| faces.get(x as usize))?;
    if face.get("type").and_then(Value::as_str) == Some("plane") && jv::truthy(face.get("n")) && jv::truthy(face.get("o")) {
        let (n, o) = (v3_of(face.get("n")), v3_of(face.get("o")));
        bc = v::sub(bc, v::mul(n, v::dot(v::sub(bc, o), n)));
    }
    Some(bc)
}
/// `nearestBy(list, at, pointOf)`: the first of the list nearest `at` (the first one when `at` is absent).
pub fn nearest_by<'a, T>(list: &'a [T], at: Option<V3>, point_of: &dyn Fn(&T) -> V3) -> Option<&'a T> {
    let mut best = None;
    let mut bd = f64::INFINITY;
    for x in list {
        let d = at.map_or(0.0, |a| v::len(v::sub(point_of(x), a)));
        if d < bd {
            bd = d;
            best = Some(x);
        }
    }
    best
}
/// `edgePoint(rg, ref)`: the midpoint of the edge an EdgeRef means in a regen (same two face names, nearest its point).
pub fn edge_point(rg: Option<&Value>, r: &Value) -> Option<V3> {
    let edges = rg?.get("edges").and_then(Value::as_array)?;
    let mut names: Vec<String> = jv::arr(r.get("faces")).iter().map(|x| js::str_of(Some(x))).collect();
    names.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
    let key = names.join("|");
    let cands: Vec<&Value> = edges.iter().filter(|e| e.get("key").and_then(Value::as_str) == Some(key.as_str())).collect();
    let at = nn(r.get("at")).map(|x| v3_of(Some(x)));
    nearest_by(&cands, at, &|e| v3_of(e.get("at"))).map(|e| v3_of(e.get("at")))
}
fn nn(x: Option<&Value>) -> Option<&Value> {
    x.filter(|v| !v.is_null())
}
/// `faceRefPoint(rg, ref)`: a point inside the face a FaceRef means in a regen.
pub fn face_ref_point(rg: Option<&Value>, r: &Value) -> Result<Option<V3>, String> {
    let Some(faces) = rg.and_then(|g| g.get("faces")).and_then(Value::as_array) else { return Ok(None) };
    let cands: Vec<(usize, &Value)> =
        faces.iter().enumerate().filter(|(_, f)| jv::strict_eq(f.get("name"), r.get("name"))).map(|(i, f)| (i, f)).collect();
    let at = nn(r.get("at")).map(|x| v3_of(Some(x)));
    if at.is_some() {
        // the JS reads `[0]` of every candidate's `at`: a face without one throws
        for c in &cands {
            match c.1.get("at") {
                None => return Err(read_err("undefined", "0")),
                Some(Value::Null) => return Err(read_err("null", "0")),
                _ => {}
            }
        }
    }
    let Some(hit) = nearest_by(&cands, at, &|c| v3_of(c.1.get("at"))) else { return Ok(None) };
    Ok(face_point(rg, &|_f, i| i == hit.0))
}
