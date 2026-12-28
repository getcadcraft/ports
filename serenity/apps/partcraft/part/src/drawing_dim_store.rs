//! drawing-dim-store.js (0.12 ORS4.11, 0.17.0): the saved list of dimensions and marks: reading it from an untrusted file and
//! editing it. A drawing is the JSON object the JS holds; the edits change it in place, as the JS does.

use crate::drawing_anchors::read_anchor;
use crate::drawing_color::read_color;
use crate::drawing_ends::is_end;
use crate::drawing_units::read_units;
use crate::i18n::{F, t};
use crate::js;
use crate::jv;
use serde_json::{Map, Value};
use std::collections::HashSet;

/// `DIM_TYPES`.
pub const DIM_TYPES: [&str; 9] = ["h", "v", "aligned", "angle", "radius", "diameter", "callout", "model", "along"];
/// `LINEAR`.
pub const LINEAR: [&str; 3] = ["h", "v", "aligned"];
/// `DIR_KINDS`: the kinds of edge a direction can be taken from.
pub const DIR_KINDS: [&str; 3] = ["l", "il", "fb"];
/// `TOL_KINDS`.
pub const TOL_KINDS: [&str; 4] = ["sym", "dev", "limits", "fit"];
/// `MARK_KINDS`.
pub const MARK_KINDS: [&str; 4] = ["center", "axis", "line", "boltCircle"];
/// `CENTER_PATTERN`: long dash, gap, short dash, gap (sheet mm).
pub const CENTER_PATTERN: [f64; 4] = [8.0, 1.5, 1.5, 1.5];
/// `CENTER_LIMITS`: past, cross, dash.
pub const CENTER_PAST: [f64; 2] = [0.0, 50.0];
pub const CENTER_CROSS: [f64; 2] = [0.5, 30.0];
pub const CENTER_DASH: [f64; 2] = [0.1, 50.0];
/// `TEXT_HEIGHT` (sheet mm) and its limits.
pub const TEXT_HEIGHT: f64 = 3.5;
pub const TEXT_HEIGHT_LIMITS: [f64; 2] = [1.5, 20.0];
/// `LABEL_HEIGHT` (sheet mm) and its limits.
pub const LABEL_HEIGHT: f64 = 3.5;
pub const LABEL_HEIGHT_LIMITS: [f64; 2] = [2.5, 10.0];
/// `MAX_DIMS`, `MAX_MARKS`, `MAX_ORDINATES`, `MAX_ORD_POINTS`.
pub const MAX_DIMS: usize = 800;
pub const MAX_MARKS: usize = 800;
pub const MAX_ORDINATES: usize = 100;
pub const MAX_ORD_POINTS: usize = 200;

fn r3(v: f64) -> f64 {
    js::round(v * 1000.0) / 1000.0
}
fn n_of(v: Option<&Value>) -> f64 {
    jv::as_num(v).unwrap_or(f64::NAN)
}
fn is_num(v: Option<&Value>) -> bool {
    jv::as_num(v).is_some()
}
fn finite_in(v: Option<&Value>, lo: f64, hi: f64) -> Option<f64> {
    v.and_then(Value::as_f64).filter(|x| x.is_finite() && *x >= lo && *x <= hi)
}

/// `usesAlongDims(d)`.
pub fn uses_along_dims(d: Option<&Value>) -> bool {
    jv::arr(d.and_then(|d| d.get("dims"))).iter().any(|m| jv::s(m, "type") == "along")
}
/// `readTextHeight(v)`: the height of dimension figures, or none.
pub fn read_text_height(v: Option<&Value>) -> Option<f64> {
    finite_in(v, TEXT_HEIGHT_LIMITS[0], TEXT_HEIGHT_LIMITS[1])
}
/// `readLabelHeight(v)`: the height of view names and letters, or none (also when it is the usual 3.5).
pub fn read_label_height(v: Option<&Value>) -> Option<f64> {
    finite_in(v, LABEL_HEIGHT_LIMITS[0], LABEL_HEIGHT_LIMITS[1]).filter(|x| *x != LABEL_HEIGHT)
}
/// `readCenters(c)`: the settings of center marks, center lines and bolt circles.
pub fn read_centers(c: Option<&Value>) -> Option<Value> {
    let c = c.filter(|c| c.is_object())?;
    let mut out = Map::new();
    if let Some(v) = finite_in(c.get("past"), CENTER_PAST[0], CENTER_PAST[1]) {
        out.insert("past".into(), jv::num(v));
    }
    if let Some(v) = finite_in(c.get("cross"), CENTER_CROSS[0], CENTER_CROSS[1]) {
        out.insert("cross".into(), jv::num(v));
    }
    if let Some(p) = c.get("pattern").and_then(Value::as_array)
        && p.len() == 4
        && p.iter().all(|v| finite_in(Some(v), CENTER_DASH[0], CENTER_DASH[1]).is_some())
    {
        out.insert("pattern".into(), Value::Array(p.clone()));
    }
    if out.is_empty() { None } else { Some(Value::Object(out)) }
}
/// `usesBoltCircle(d)`.
pub fn uses_bolt_circle(d: Option<&Value>) -> bool {
    let Some(d) = d.filter(|d| jv::truthy(Some(d))) else { return false };
    jv::arr(d.get("marks")).iter().any(|m| jv::s(m, "kind") == "boltCircle")
        || jv::arr(d.get("dims")).iter().any(|m| jv::arr(m.get("refs")).iter().any(|a| jv::s(a, "k") == "ring"))
}

// ---------------------------------------------------------------- edits

/// `dimById(d, id)`.
pub fn dim_by_id<'a>(d: Option<&'a Value>, id: &str) -> Option<&'a Value> {
    jv::arr(d.and_then(|d| d.get("dims"))).iter().find(|q| jv::s(q, "id") == id)
}
/// `markById(d, id)`.
pub fn mark_by_id<'a>(d: Option<&'a Value>, id: &str) -> Option<&'a Value> {
    jv::arr(d.and_then(|d| d.get("marks"))).iter().find(|q| jv::s(q, "id") == id)
}
/// `ordById(d, id)`.
pub fn ord_by_id<'a>(d: Option<&'a Value>, id: &str) -> Option<&'a Value> {
    jv::arr(d.and_then(|d| d.get("ordinates"))).iter().find(|q| jv::s(q, "id") == id)
}
/// `nextOf(d, prefix)`: the next id; the same counter as the views and sheets.
pub fn next_of(d: &mut Value, prefix: &str) -> String {
    let mut n = jv::as_num(d.get("nextId")).filter(|x| *x != 0.0 && !x.is_nan()).unwrap_or(1.0);
    for key in ["views", "sheets", "breaks", "breakouts", "dims", "marks", "items", "ordinates"] {
        for x in jv::arr(d.get(key)) {
            let id = js::string_of(x.get("id"));
            let num = js::str_num(&id.chars().skip(1).collect::<String>());
            n = js::max(n, num + 1.0);
        }
    }
    jv::set(d, "nextId", jv::num(n + 1.0));
    format!("{prefix}{}", js::num_str(n))
}
fn too_many(n: usize) -> String {
    t("draw.dim.err.too_many", &[("n", F::from(n))])
}
fn push_to(d: &mut Value, key: &str, q: Value) {
    let mut list = jv::arr(d.get(key)).to_vec();
    list.push(q);
    jv::set(d, key, Value::Array(list));
}
/// `addDim(d, def)`: add a dimension, → its id.
pub fn add_dim(d: &mut Value, def: &Value) -> Result<String, String> {
    if jv::arr(d.get("dims")).len() >= MAX_DIMS {
        return Err(too_many(MAX_DIMS));
    }
    let off = |i: usize| -> f64 {
        let v = jv::as_arr(def.get("off")).and_then(|a| a.get(i));
        let x = if jv::truthy(v) { n_of(v) } else { 0.0 };
        r3(x)
    };
    let id = next_of(d, "m");
    let mut q = def.clone();
    if !q.is_object() {
        q = Value::Object(Map::new());
    }
    jv::set(&mut q, "id", Value::String(id.clone()));
    jv::set(&mut q, "off", Value::Array(vec![jv::num(off(0)), jv::num(off(1))]));
    push_to(d, "dims", q);
    Ok(id)
}
/// `addMark(d, def)`.
pub fn add_mark(d: &mut Value, def: &Value) -> Result<String, String> {
    if jv::arr(d.get("marks")).len() >= MAX_MARKS {
        return Err(too_many(MAX_MARKS));
    }
    let id = next_of(d, "c");
    let mut q = def.clone();
    if !q.is_object() {
        q = Value::Object(Map::new());
    }
    jv::set(&mut q, "id", Value::String(id.clone()));
    push_to(d, "marks", q);
    Ok(id)
}
fn drop_where(d: &mut Value, key: &str, keep: impl Fn(&Value) -> bool) {
    if !jv::truthy(d.get(key)) {
        return;
    }
    let list: Vec<Value> = jv::arr(d.get(key)).iter().filter(|q| keep(q)).cloned().collect();
    if list.is_empty() {
        jv::del(d, key);
    } else {
        jv::set(d, key, Value::Array(list));
    }
}
/// `removeDim(d, id)`.
pub fn remove_dim(d: &mut Value, id: &str) {
    drop_where(d, "dims", |q| jv::s(q, "id") != id);
    drop_frames_of(d);
}
/// `dropFramesOf(d)`: a tolerance frame attached to a dimension goes with it.
pub fn drop_frames_of(d: &mut Value) {
    if !jv::arr(d.get("notes")).iter().any(|n| n.get("dim").is_some()) {
        return;
    }
    let have: HashSet<String> = jv::arr(d.get("dims")).iter().map(|q| js::string_of(q.get("id"))).collect();
    let notes: Vec<Value> =
        jv::arr(d.get("notes")).iter().filter(|n| n.get("dim").is_none() || have.contains(&js::string_of(n.get("dim")))).cloned().collect();
    jv::set(d, "notes", Value::Array(notes));
}
/// `pruneFrames(out)`: a frame whose dimension is not there (or is on another view) is a free frame at its last place.
pub fn prune_frames(out: &mut Value) {
    let dims: Vec<Value> = jv::arr(out.get("dims")).to_vec();
    if let Some(notes) = out.get_mut("notes").and_then(Value::as_array_mut) {
        for n in notes {
            if n.get("dim").is_some()
                && !dims.iter().any(|q| jv::strict_eq(q.get("id"), n.get("dim")) && jv::strict_eq(q.get("view"), n.get("view")))
            {
                jv::del(n, "dim");
            }
        }
    }
}
/// `usesDimExtras(d)`: does the drawing leave an extension line off, or hang a frame on a dimension?
pub fn uses_dim_extras(d: Option<&Value>) -> bool {
    let Some(d) = d.filter(|d| jv::truthy(Some(d))) else { return false };
    jv::arr(d.get("dims")).iter().any(|m| jv::truthy(m.get("ext1")) || jv::truthy(m.get("ext2")))
        || jv::arr(d.get("notes")).iter().any(|n| n.get("dim").is_some())
}
/// `removeMark(d, id)`.
pub fn remove_mark(d: &mut Value, id: &str) {
    drop_where(d, "marks", |q| jv::s(q, "id") != id);
}
/// `addOrdinate(d, def)`: → its id.
pub fn add_ordinate(d: &mut Value, def: &Value) -> Result<String, String> {
    if jv::arr(d.get("ordinates")).len() >= MAX_ORDINATES {
        return Err(too_many(MAX_ORDINATES));
    }
    let id = next_of(d, "o");
    let get = |k: &str| def.get(k).cloned().unwrap_or(Value::Null);
    let mut q = jv::obj(vec![
        ("id", Value::String(id.clone())),
        ("kind", "ordinate".into()),
        ("view", get("view")),
        ("axis", get("axis")),
        ("origin", get("origin")),
        ("points", Value::Array(jv::arr(def.get("points")).to_vec())),
        ("side", get("side")),
        ("offset", jv::num(r3(n_of(def.get("offset"))))),
    ]);
    if def.get("dec").is_some() {
        jv::set(&mut q, "dec", get("dec"));
    }
    push_to(d, "ordinates", q);
    Ok(id)
}
/// `removeOrdinate(d, id)`.
pub fn remove_ordinate(d: &mut Value, id: &str) {
    drop_where(d, "ordinates", |q| jv::s(q, "id") != id);
}
fn ord_mut<'a>(d: &'a mut Value, id: &str) -> Option<&'a mut Value> {
    d.get_mut("ordinates").and_then(Value::as_array_mut)?.iter_mut().find(|q| jv::s(q, "id") == id)
}
/// `addOrdPoint(d, id, anchor)`.
pub fn add_ord_point(d: &mut Value, id: &str, anchor: &Value) -> Result<(), String> {
    let Some(q) = ord_mut(d, id) else { return Ok(()) };
    let mut pts = jv::arr(q.get("points")).to_vec();
    if pts.len() >= MAX_ORD_POINTS {
        return Err(too_many(MAX_ORD_POINTS));
    }
    pts.push(anchor.clone());
    jv::set(q, "points", Value::Array(pts));
    Ok(())
}
/// `removeOrdPoint(d, id, n)`: take point number n (1 = the first after the origin) away; the shifts of dragged numbers stay with their points.
pub fn remove_ord_point(d: &mut Value, id: &str, n: f64) {
    let Some(q) = ord_mut(d, id) else { return };
    let len = jv::arr(q.get("points")).len() as f64;
    if n < 1.0 || n > len {
        return;
    }
    let pts: Vec<Value> =
        jv::arr(q.get("points")).iter().enumerate().filter(|(k, _)| (*k as f64) != n - 1.0).map(|(_, p)| p.clone()).collect();
    jv::set(q, "points", Value::Array(pts));
    let mut jog = Map::new();
    if let Some(j) = q.get("jog").and_then(Value::as_object) {
        for (k, v) in j {
            let kn = js::str_num(k);
            if kn != n {
                let nk = if kn > n { kn - 1.0 } else { kn };
                jog.insert(js::num_str(nk), v.clone());
            }
        }
    }
    if jog.is_empty() {
        jv::del(q, "jog");
    } else {
        jv::set(q, "jog", Value::Object(jog));
    }
}

// ---------------------------------------------------------------- reading an untrusted file

fn bad() -> String {
    t("draw.err.file_bad", &[])
}
fn need(c: bool) -> Result<(), String> {
    if c { Ok(()) } else { Err(bad()) }
}
fn num(v: Option<&Value>) -> bool {
    jv::as_num(v).is_some_and(|x| x.is_finite() && x.abs() <= 1e7)
}
fn words(v: Option<&Value>, n: usize) -> Result<String, String> {
    need(v.is_some_and(Value::is_string))?;
    Ok(js::slice16(&js::strip_ctrl_c1(v.and_then(Value::as_str).unwrap_or("")), n))
}
/// `/^(front|top|right|iso|section|detail|v[1-9]\d{0,4})$/`
fn is_view_name(s: &str) -> bool {
    if matches!(s, "front" | "top" | "right" | "iso" | "section" | "detail") {
        return true;
    }
    let b = s.as_bytes();
    b.len() >= 2 && b.len() <= 6 && b[0] == b'v' && (b'1'..=b'9').contains(&b[1]) && b[2..].iter().all(u8::is_ascii_digit)
}
fn is_view(v: Option<&Value>) -> bool {
    v.and_then(Value::as_str).is_some_and(is_view_name)
}
/// `/^<prefix>[1-9]\d{0,5}$/`
fn is_id(s: &str, prefix: u8) -> bool {
    let b = s.as_bytes();
    b.len() >= 2 && b.len() <= 7 && b[0] == prefix && (b'1'..=b'9').contains(&b[1]) && b[2..].iter().all(u8::is_ascii_digit)
}
fn digits(s: &str, lo: usize, hi: usize) -> bool {
    s.len() >= lo && s.len() <= hi && s.bytes().all(|c| c.is_ascii_digit())
}
/// `/^[A-Za-z0-9_-]{1,24}$/`
fn is_src_word(s: &str) -> bool {
    (1..=24).contains(&s.len()) && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
}
fn is_hex16(v: Option<&Value>) -> bool {
    v.and_then(Value::as_str).is_some_and(|s| s.len() == 16 && s.bytes().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c)))
}
fn within(v: Option<&Value>, lim: [f64; 2]) -> bool {
    finite_in(v, lim[0], lim[1]).is_some()
}
/// `Object.entries(o)` order: integer-like keys ascending first, then the rest as they were set.
pub(crate) fn js_entries(o: &Map<String, Value>) -> Vec<(&String, &Value)> {
    let is_index = |k: &str| {
        k == "0"
            || (k.as_bytes().first().is_some_and(|c| (b'1'..=b'9').contains(c))
                && digits(k, 1, 10)
                && k.parse::<u64>().is_ok_and(|n| n < 4_294_967_295))
    };
    let mut idx: Vec<(&String, &Value)> = o.iter().filter(|(k, _)| is_index(k)).collect();
    idx.sort_by_key(|(k, _)| k.parse::<u64>().unwrap_or(0));
    idx.extend(o.iter().filter(|(k, _)| !is_index(k)));
    idx
}

struct Reader {
    ids: HashSet<String>,
}
impl Reader {
    fn id_of(&mut self, v: Option<&Value>, prefix: u8) -> Result<String, String> {
        let s = v.and_then(Value::as_str);
        need(s.is_some_and(|s| is_id(s, prefix) && !self.ids.contains(s)))?;
        let s = s.unwrap_or("").to_string();
        self.ids.insert(s.clone());
        Ok(s)
    }
}
fn refs(list: Option<&Value>, lo: usize, hi: usize) -> Result<Vec<Value>, String> {
    let l = list.and_then(Value::as_array);
    need(l.is_some_and(|l| l.len() >= lo && l.len() <= hi))?;
    let mut out = Vec::new();
    for a in l.map_or(&[][..], Vec::as_slice) {
        let q = read_anchor(a);
        need(q.is_some())?;
        if let Some(q) = q {
            out.push(q);
        }
    }
    Ok(out)
}

/// `readDims(d, out)`: reads the dimensions, marks and ordinates (and the settings beside them) of an untrusted drawing into `out`.
pub fn read_dims(d: &Value, out: &mut Value) -> Result<(), String> {
    if let Some(stamp) = read_stamp(d.get("stamp")) {
        jv::set(out, "stamp", stamp);
    }
    let mut rd = Reader { ids: HashSet::new() };
    let present = |k: &str| d.get(k).is_some_and(|x| !x.is_null());
    if present("dims") {
        let list = d.get("dims").and_then(Value::as_array);
        need(list.is_some_and(|l| l.len() <= MAX_DIMS))?;
        let mut dims = Vec::new();
        for m in list.map_or(&[][..], Vec::as_slice) {
            dims.push(read_dim(&mut rd, m)?);
        }
        if !dims.is_empty() {
            jv::set(out, "dims", Value::Array(dims));
        }
    }
    if present("marks") {
        let list = d.get("marks").and_then(Value::as_array);
        need(list.is_some_and(|l| l.len() <= MAX_MARKS))?;
        let mut marks = Vec::new();
        for m in list.map_or(&[][..], Vec::as_slice) {
            need(m.is_object() && MARK_KINDS.contains(&jv::s(m, "kind")) && is_view(m.get("view")))?;
            let kind = jv::s(m, "kind");
            let id = rd.id_of(m.get("id"), b'c')?;
            let r = if kind == "line" { refs(m.get("refs"), 2, 2)? } else { refs(m.get("refs"), 1, 1)? };
            let mut q =
                jv::obj(vec![("id", id.into()), ("view", m["view"].clone()), ("kind", kind.into()), ("refs", Value::Array(r.clone()))]);
            need(r.first().is_some_and(|a| (jv::s(a, "k") == "ring") == (kind == "boltCircle")))?;
            if within(m.get("past"), CENTER_PAST) {
                jv::set(&mut q, "past", m["past"].clone());
            }
            marks.push(q);
        }
        if !marks.is_empty() {
            jv::set(out, "marks", Value::Array(marks));
        }
    }
    if present("ordinates") {
        let list = d.get("ordinates").and_then(Value::as_array);
        need(list.is_some_and(|l| l.len() <= MAX_ORDINATES))?;
        let mut ords = Vec::new();
        for m in list.map_or(&[][..], Vec::as_slice) {
            ords.push(read_ordinate(&mut rd, m)?);
        }
        if !ords.is_empty() {
            jv::set(out, "ordinates", Value::Array(ords));
        }
    }
    if jv::truthy(d.get("noOverall")) {
        jv::set(out, "noOverall", true.into());
    }
    if let Some(h) = read_text_height(d.get("textHeight")) {
        jv::set(out, "textHeight", jv::num(h));
    }
    if let Some(h) = read_label_height(d.get("labelHeight")) {
        jv::set(out, "labelHeight", jv::num(h));
    }
    if let Some(c) = read_centers(d.get("centers")) {
        jv::set(out, "centers", c);
    }
    if jv::is_true(d.get("rings")) {
        jv::set(out, "rings", true.into());
    }
    Ok(())
}

fn read_dim(rd: &mut Reader, m: &Value) -> Result<Value, String> {
    need(m.is_object() && jv::as_str(m.get("type")).is_some_and(|t| DIM_TYPES.contains(&t)) && is_view(m.get("view")))?;
    let ty = jv::s(m, "type");
    let off_ok = m
        .get("off")
        .and_then(Value::as_array)
        .is_some_and(|a| a.len() == 2 && a.iter().all(|v| num(Some(v)) && n_of(Some(v)).abs() <= 3000.0));
    need(off_ok)?;
    let id = rd.id_of(m.get("id"), b'm')?;
    let mut q = jv::obj(vec![
        ("id", id.into()),
        ("view", m["view"].clone()),
        ("type", ty.into()),
        ("off", Value::Array(jv::arr(m.get("off")).to_vec())),
    ]);
    if ty == "model" {
        let s = m.get("src").filter(|s| jv::truthy(Some(s)));
        let f = s.and_then(|s| s.get("f")).and_then(Value::as_str);
        let k_ok = match s.and_then(|s| s.get("k")) {
            Some(Value::String(k)) => k.starts_with('k') && digits(&k[1..], 1, 9),
            _ => matches!(s.and_then(|s| s.get("field")).and_then(Value::as_str), Some("depth" | "r" | "chamfer")),
        };
        need(f.is_some_and(|f| f.starts_with('f') && digits(&f[1..], 1, 16)) && k_ok)?;
        let s = s.ok_or_else(bad)?;
        let src = if s.get("k").is_some() {
            jv::obj(vec![("f", s["f"].clone()), ("k", s["k"].clone())])
        } else {
            jv::obj(vec![("f", s["f"].clone()), ("field", s["field"].clone())])
        };
        jv::set(&mut q, "src", src);
        jv::set(&mut q, "refs", Value::Array(Vec::new()));
        if let Some(l) = m.get("last") {
            let at_ok = l.get("at").and_then(Value::as_array).is_some_and(|a| a.len() == 2 && a.iter().all(|v| num(Some(v))));
            need(jv::truthy(Some(l)) && l.is_object() && num(l.get("value")) && l.get("text").is_some_and(Value::is_string) && at_ok)?;
            let text = words(l.get("text"), 80)?;
            jv::set(
                &mut q,
                "last",
                jv::obj(vec![("value", l["value"].clone()), ("text", text.into()), ("at", Value::Array(jv::arr(l.get("at")).to_vec()))]),
            );
        }
    } else {
        let (lo, hi) = match ty {
            "radius" | "diameter" | "callout" => (1, 1),
            "angle" => (2, 3),
            "along" => (2, 2),
            _ => (1, 2),
        };
        jv::set(&mut q, "refs", Value::Array(refs(m.get("refs"), lo, hi)?));
        if let Some(l) = m.get("last") {
            need(jv::truthy(Some(l)) && l.get("text").is_some_and(Value::is_string))?;
            let text = words(l.get("text"), 160)?;
            jv::set(&mut q, "last", jv::obj(vec![("text", text.into())]));
        }
    }
    if jv::is_true(m.get("noTol")) && ty == "model" {
        jv::set(&mut q, "noTol", true.into());
    }
    if let Some(o) = m.get("tol").filter(|o| !o.is_null()) {
        let kind = o.get("kind").and_then(Value::as_str).filter(|k| jv::truthy(Some(o)) && TOL_KINDS.contains(k));
        need(kind.is_some())?;
        let kind = kind.unwrap_or("");
        if kind == "sym" {
            need(num(o.get("v")) && n_of(o.get("v")) >= 0.0)?;
            jv::set(&mut q, "tol", jv::obj(vec![("kind", "sym".into()), ("v", o["v"].clone())]));
        } else if kind == "fit" {
            let code = words(o.get("code"), 12)?;
            jv::set(&mut q, "tol", jv::obj(vec![("kind", "fit".into()), ("code", code.into())]));
        } else {
            need(num(o.get("plus")) && num(o.get("minus")))?;
            jv::set(&mut q, "tol", jv::obj(vec![("kind", kind.into()), ("plus", o["plus"].clone()), ("minus", o["minus"].clone())]));
        }
    }
    if ty == "along" {
        let dir = m.get("dir").filter(|d| d.is_object() || d.is_array());
        let a = dir.and_then(|d| d.get("ref")).and_then(read_anchor);
        let r = a.filter(|a| DIR_KINDS.contains(&jv::s(a, "k"))).unwrap_or(Value::Null);
        let mut o = jv::obj(vec![("ref", r)]);
        if jv::is_true(m.get("dir").and_then(|d| d.get("square"))) {
            jv::set(&mut o, "square", true.into());
        }
        jv::set(&mut q, "dir", o);
    }
    if m.get("dec").is_some() {
        need(jv::int(m.get("dec")).is_some_and(|d| (0.0..=4.0).contains(&d)))?;
        jv::set(&mut q, "dec", m["dec"].clone());
    }
    for k in ["pre", "post"] {
        if m.get(k).is_some() {
            let s = words(m.get(k), 40)?;
            if !s.is_empty() {
                jv::set(&mut q, k, s.into());
            }
        }
    }
    if let Some(tn) = m.get("tan").filter(|x| !x.is_null()) {
        need(matches!(tn.as_str(), Some("near" | "far")) && matches!(ty, "h" | "v" | "aligned"))?;
        jv::set(&mut q, "tan", tn.clone());
    }
    if jv::truthy(m.get("paren")) {
        jv::set(&mut q, "paren", true.into());
    } else if jv::is_true(m.get("basic")) && ty != "callout" {
        jv::set(&mut q, "basic", true.into());
    }
    if ty != "model"
        && let Some(s) = m.get("src").and_then(Value::as_str).filter(|s| is_src_word(s))
    {
        jv::set(&mut q, "src", s.into());
    }
    for k in ["end", "end1", "end2"] {
        if let Some(v) = m.get(k).filter(|x| !x.is_null()) {
            need(is_end(Some(v)))?;
            jv::set(&mut q, k, v.clone());
        }
    }
    for k in ["ext1", "ext2"] {
        if let Some(v) = m.get(k).filter(|x| !x.is_null()) {
            need(v.as_str() == Some("hide"))?;
            jv::set(&mut q, k, v.clone());
        }
    }
    if let Some(c) = read_color(m.get("color")) {
        jv::set(&mut q, "color", c.into());
    }
    if read_text_height(m.get("th")).is_some() {
        jv::set(&mut q, "th", m["th"].clone());
    }
    if let Some(u) = m.get("units").filter(|x| !x.is_null()) {
        let r = read_units(Some(u));
        need(r.is_some())?;
        if let Some(r) = r {
            jv::set(&mut q, "units", r.to_json());
        }
    }
    Ok(q)
}

fn read_ordinate(rd: &mut Reader, m: &Value) -> Result<Value, String> {
    let side_ok = jv::as_num(m.get("side")).is_some_and(|s| s == 1.0 || s == -1.0);
    need(
        m.is_object()
            && jv::s(m, "kind") == "ordinate"
            && is_view(m.get("view"))
            && matches!(m.get("axis").and_then(Value::as_str), Some("x" | "y"))
            && side_ok,
    )?;
    need(num(m.get("offset")) && n_of(m.get("offset")) >= 0.0 && n_of(m.get("offset")) <= 3000.0)?;
    let id = rd.id_of(m.get("id"), b'o')?;
    let origin = {
        let l = Value::Array(vec![m.get("origin").cloned().unwrap_or(Value::Null)]);
        refs(Some(&l), 1, 1)?.remove(0)
    };
    let points = refs(m.get("points"), 0, MAX_ORD_POINTS)?;
    let np = points.len() as f64;
    let mut q = jv::obj(vec![
        ("id", id.into()),
        ("kind", "ordinate".into()),
        ("view", m["view"].clone()),
        ("axis", m["axis"].clone()),
        ("origin", origin),
        ("points", Value::Array(points)),
        ("side", m["side"].clone()),
        ("offset", m["offset"].clone()),
    ]);
    if m.get("dec").is_some() {
        need(jv::int(m.get("dec")).is_some_and(|d| (0.0..=4.0).contains(&d)))?;
        jv::set(&mut q, "dec", m["dec"].clone());
    }
    if jv::is_true(m.get("basic")) {
        jv::set(&mut q, "basic", true.into());
    }
    if let Some(j) = m.get("jog").filter(|x| !x.is_null()) {
        need(j.is_object())?;
        let mut jog = Map::new();
        for (k, v) in js_entries(j.as_object().unwrap_or(&Map::new())) {
            let key_ok = k == "0" || (k.as_bytes().first().is_some_and(|c| (b'1'..=b'9').contains(c)) && digits(k, 1, 3));
            need(key_ok && js::str_num(k) <= np && num(Some(v)) && n_of(Some(v)).abs() <= 3000.0)?;
            jog.insert(k.clone(), v.clone());
        }
        if !jog.is_empty() {
            jv::set(&mut q, "jog", Value::Object(jog));
        }
    }
    if let Some(c) = read_color(m.get("color")) {
        jv::set(&mut q, "color", c.into());
    }
    if read_text_height(m.get("th")).is_some() {
        jv::set(&mut q, "th", m["th"].clone());
    }
    if let Some(s) = m.get("src").and_then(Value::as_str).filter(|s| is_src_word(s)) {
        jv::set(&mut q, "src", s.into());
    }
    Ok(q)
}

/// `readStamp(s)`: the remembered look of the views from a file; a damaged one is dropped.
pub fn read_stamp(s: Option<&Value>) -> Option<Value> {
    let s = s.filter(|s| jv::truthy(Some(s)) && s.is_object())?;
    let kernel = s.get("kernel").and_then(Value::as_str).filter(|k| matches!(*k, "mesh" | "exact"))?;
    if !is_hex16(s.get("part")) {
        return None;
    }
    let views_v = s.get("views").filter(|v| jv::truthy(Some(v)) && (v.is_object() || v.is_array()))?;
    let empty = Map::new();
    let views_in = views_v.as_object().unwrap_or(&empty);
    let mut views = Map::new();
    for (k, v) in js_entries(views_in).into_iter().take(80) {
        if is_view_name(k) && is_hex16(Some(v)) {
            views.insert(k.clone(), v.clone());
        }
    }
    Some(jv::obj(vec![("kernel", kernel.into()), ("part", s["part"].clone()), ("views", Value::Object(views))]))
}
