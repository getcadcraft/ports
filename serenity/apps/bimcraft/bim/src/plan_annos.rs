//! plan-annos.js (BimCraft 0.17.0): dimensions between any two points, chained and angular dimensions, spot levels and plan
//! text, as pure logic over JSON values. A spec (`{ kind, refs, axis, offset, ... }`) and the plan context
//! (`{ walls, openings, columns, grids, levels }`, plan mm) are the JSON the JavaScript uses, so a saved annotation reads
//! back the same. The IFC side (the model reads and writes) is not here: it stands on the ModelWriter.
//!
//! Not ported (see the ledger): the geometry of `mark` and `symbol` annotations (plan-marks.js, anno-symbols.js: the caller
//! may hand a mark drawing in through [`GeoOpts::mark`]), the paper-sized `paper` primitives of symbols and tag heads, and a
//! dimension end other than the default tick (dim-ends.js).

#![allow(clippy::arithmetic_side_effects)]

use serde_json::{Map, Value as J, json};

use crate::display_units::{fmt_len, is_metric, len_mark};
use crate::js::{self, slice16, to_fixed, trim};
use crate::jsv::{get, get_o, jnum, jstr, num, sval, truthy};
use crate::plan_turn::{text_rot, turn_pt, unturn_pt};
use crate::snap_feats::{Wall, wall_geom};

pub const ANNO_PSET: &str = "CadCraft_PlanAnno";
pub const ANNO_TYPE: &str = "CadCraft_PlanAnno";
pub const ANNO_KINDS: [&str; 7] = ["dim", "chain", "angle", "spot", "text", "mark", "symbol"];
pub const MAX_REFS: usize = 64;
pub const SYMBOL_TEXT_MAX: usize = 40;
pub const TAG_SHAPES: [&str; 4] = ["box", "circle", "hex", "pill"];
pub const MARK_SHAPES: [&str; 4] = ["none", "circle", "box", "hex"];
pub const SERVICE_OF: [&str; 5] = ["duct", "pipe", "terminal", "fixture", "equipment"];
pub const MARK_SRC: [&str; 10] = ["mark", "type", "core", "layers", "size", "sys", "full", "flow", "typeflow", "keynote"];
pub const UNITS: [&str; 6] = ["ftin", "in", "ftdec", "mm", "cm", "m"];
const DEG: f64 = std::f64::consts::PI / 180.0;
const SAME_PLACE: f64 = 1.0;

type P2 = [f64; 2];

// ------------------------------------------------------------------------------------------------ small helpers
fn sub(a: P2, b: P2) -> P2 {
    [a[0] - b[0], a[1] - b[1]]
}
fn len(a: P2) -> f64 {
    a[0].hypot(a[1])
}
fn unit(a: P2) -> Option<P2> {
    let l = len(a);
    if l > 1e-9 { Some([a[0] / l, a[1] / l]) } else { None }
}
fn dot(a: P2, b: P2) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}
fn fin(x: f64) -> bool {
    x.is_finite()
}
/// `Number.isFinite(v)` (a number, not a numeric string).
fn isn(v: Option<&J>) -> bool {
    matches!(v, Some(J::Number(n)) if n.as_f64().is_some_and(f64::is_finite))
}
fn nz(v: Option<&J>) -> f64 {
    let n = num(v);
    if n.is_nan() { 0.0 } else { n }
}
fn r_to(v: f64, k: f64) -> f64 {
    js::round(v * k) / k
}
fn r2(v: f64) -> f64 {
    r_to(v, 100.0)
}
/// `finite(p)`: an array of two finite numbers.
fn pt_of(v: Option<&J>) -> Option<P2> {
    match v {
        Some(J::Array(a)) if a.len() == 2 && a.iter().all(|x| isn(Some(x))) => Some([num(a.first()), num(a.get(1))]),
        _ => None,
    }
}
fn jp(p: P2) -> J {
    J::Array(vec![jnum(p[0]), jnum(p[1])])
}
fn seq(a: Option<&J>, b: Option<&J>) -> bool {
    match (a, b) {
        (Some(J::Number(x)), Some(J::Number(y))) => x.as_f64() == y.as_f64(),
        (Some(x), Some(y)) => x == y,
        (None, None) => true,
        _ => false,
    }
}
fn arr<'a>(v: Option<&'a J>) -> &'a [J] {
    v.and_then(J::as_array).map_or(&[], Vec::as_slice)
}
fn s_of<'a>(v: Option<&'a J>) -> &'a str {
    v.and_then(J::as_str).unwrap_or("")
}
fn is_str(v: Option<&J>, s: &str) -> bool {
    v.and_then(J::as_str) == Some(s)
}
fn mk(pairs: Vec<(&str, J)>) -> Map<String, J> {
    let mut m = Map::new();
    for (k, v) in pairs {
        m.insert(k.to_string(), v);
    }
    m
}
/// A point taken as it stands: anything that is not a number is NaN (the JS `finite(p)` check on a raw point).
fn pt_strict(v: Option<&J>) -> P2 {
    let a = arr(v);
    let g = |i: usize| if isn(a.get(i)) { num(a.get(i)) } else { f64::NAN };
    [g(0), g(1)]
}
/// `(a, b)`: both ends of a JS array of two numbers (non-finite allowed through NaN).
fn pt_num(v: Option<&J>) -> P2 {
    let a = arr(v);
    [num(a.first()), num(a.get(1))]
}

// ------------------------------------------------------------------------------------------------ the paper sizes
fn own_pt(kind: &str) -> f64 {
    match kind {
        "text" | "dimension" => 6.0,
        "tag" | "grid" => 6.5,
        "room" => 7.5,
        "title" => 9.0,
        "schedule" => 7.0,
        _ => 6.0,
    }
}
/// `annoMm(kind)` with no building standard set: the app's own size as a capital height.
pub fn anno_mm(kind: &str) -> f64 {
    r_to(own_pt(kind) * (25.4 / 72.0) * 0.718, 1000.0)
}
/// `annoPt(kind)` with no building standard set.
pub fn anno_pt(kind: &str) -> f64 {
    own_pt(kind)
}

// ------------------------------------------------------------------------------------------------ the points
/// `near(a, b, e)`.
pub fn near(a: f64, b: f64, e: f64) -> bool {
    (a - b).abs() <= e
}
/// `columnPoints(c)`: [centre, c0, c1, c2, c3].
pub fn column_points(c: &J) -> Vec<P2> {
    let a = nz(get(c, "angle")) * DEG;
    let (ca, sa) = (a.cos(), a.sin());
    let w = nz(get(c, "width"));
    let hw = w / 2.0;
    let d = get(c, "depth");
    let hd = (if truthy(d) { num(d) } else { w }) / 2.0;
    let at0 = pt_num(get(c, "at"));
    let at = |x: f64, y: f64| [at0[0] + x * ca - y * sa, at0[1] + x * sa + y * ca];
    if is_str(get(c, "shape"), "round") {
        vec![at0, at(hw, 0.0), at(0.0, hw), at(-hw, 0.0), at(0.0, -hw)]
    } else {
        vec![at0, at(-hw, -hd), at(hw, -hd), at(hw, hd), at(-hw, hd)]
    }
}
/// `lineCross(a1, b1, a2, b2)`.
pub fn line_cross(a1: P2, b1: P2, a2: P2, b2: P2) -> Option<P2> {
    let r = sub(b1, a1);
    let s = sub(b2, a2);
    let den = r[0] * s[1] - r[1] * s[0];
    if den.abs() < 1e-9 * js::max(1.0, len(r) * len(s)) {
        return None;
    }
    let tt = ((a2[0] - a1[0]) * s[1] - (a2[1] - a1[1]) * s[0]) / den;
    Some([a1[0] + r[0] * tt, a1[1] + r[1] * tt])
}
fn grid_axis<'a>(ctx: &'a J, tag: Option<&J>) -> Option<&'a J> {
    arr(get(ctx, "grids")).iter().find(|g| seq(get(g, "tag"), tag))
}

/// wall-faces.js `isWallReference(r)`.
pub fn is_wall_reference(r: Option<&J>) -> bool {
    let s = sval(r);
    if matches!(s.as_str(), "exterior" | "interior" | "center" | "coreExterior" | "coreInterior" | "coreCenter") {
        return true;
    }
    let Some(d) = s.strip_prefix("layer") else { return false };
    let b = d.as_bytes();
    matches!(b.len(), 1 | 2) && b.iter().all(u8::is_ascii_digit) && b.first().is_some_and(|c| *c != b'0')
}
/// model-walls.js `locationOffset(just, t, extSide, assembly)`; None is the JS `null`.
pub fn location_offset(just: Option<&J>, t: f64, ext_side: Option<&J>, assembly: Option<&J>) -> Option<f64> {
    let js = sval(just);
    let layers = arr(get_o(assembly, "layers"));
    let sign = if is_str(ext_side, "right") { -1.0 } else { 1.0 };
    let lt = |l: &J| num(get(l, "t"));
    if let Some(d) = js.strip_prefix("layer") {
        let b = d.as_bytes();
        if matches!(b.len(), 1 | 2) && b.iter().all(u8::is_ascii_digit) && b.first().is_some_and(|c| *c != b'0') {
            let k: usize = d.parse().unwrap_or(0);
            if k >= layers.len() {
                return None;
            }
            let sum: f64 = layers.iter().take(k).fold(0.0, |s, l| s + lt(l));
            return Some(sign * (t / 2.0 - sum));
        }
    }
    if js.starts_with("core") {
        let first = layers.iter().position(|l| truthy(get(l, "core")))?;
        let last = layers.iter().rposition(|l| truthy(get(l, "core")))?;
        let outer: f64 = layers.iter().take(first).fold(0.0, |s, l| s + lt(l));
        let inner: f64 = layers.iter().take(last + 1).fold(0.0, |s, l| s + lt(l));
        let at = if js == "coreExterior" {
            outer
        } else if js == "coreInterior" {
            inner
        } else {
            (outer + inner) / 2.0
        };
        return Some(sign * (t / 2.0 - at));
    }
    let ext = if is_str(ext_side, "right") { -t / 2.0 } else { t / 2.0 };
    Some(match js.as_str() {
        "left" => t / 2.0,
        "right" => -t / 2.0,
        "exterior" => ext,
        "interior" => -ext,
        _ => 0.0,
    })
}
/// model-arcs.js `BULGE_MAX`.
pub fn bulge_max() -> f64 {
    (270.0_f64 / 4.0 * std::f64::consts::PI / 180.0).tan()
}
fn wall_of(w: &J) -> Wall {
    Wall {
        guid: sval(get(w, "guid")),
        storey: num(get(w, "storey")),
        a: pt_num(get(w, "a")),
        b: pt_num(get(w, "b")),
        t: num(get(w, "t")),
        bulge: num(get(w, "bulge")),
    }
}
/// wall-dimensions.js `referencePoint({ wall, reference, station }, walls, level)`; `level` None = any level.
pub fn reference_point(wall: Option<&J>, reference: Option<&J>, station: Option<&J>, walls: &[J], level: Option<&J>) -> Option<P2> {
    if !is_wall_reference(reference) || !isn(station) || num(station) < 0.0 || num(station) > 1.0 {
        return None;
    }
    let hosts: Vec<&J> = walls.iter().filter(|w| seq(get(w, "guid"), wall)).collect();
    if hosts.len() != 1 {
        return None;
    }
    let w = hosts.first().copied()?;
    let (a, b) = (get(w, "a"), get(w, "b"));
    let bulge = get(w, "bulge");
    let finite_all = arr(a).iter().chain(arr(b)).all(|x| isn(Some(x)))
        && isn(get(w, "t"))
        && (bulge.is_none() || matches!(bulge, Some(J::Null)) || isn(bulge));
    let t = num(get(w, "t"));
    let bg = if truthy(bulge) { num(bulge) } else { 0.0 };
    if truthy(get(w, "referenceIssue")) || (level.is_some() && !seq(get(w, "storey"), level)) || !finite_all {
        return None;
    }
    if bg.abs() > bulge_max() || arr(a).len() != 2 || arr(b).len() != 2 || t <= 0.0 {
        return None;
    }
    let (pa, pb) = (pt_num(a), pt_num(b));
    if (pb[0] - pa[0]).hypot(pb[1] - pa[1]) < 0.001 {
        return None;
    }
    let off = location_offset(reference, t, get(w, "extSide"), get(w, "assembly"))?;
    let g = wall_geom(&wall_of(w));
    if !off.is_finite() || !g.length().is_finite() || g.arc_radius().is_some_and(|r| r <= t / 2.0) {
        return None;
    }
    let p = g.at(g.length() * num(station), off);
    if fin(p[0]) && fin(p[1]) { Some(p) } else { None }
}

/// `refElement(R, ctx, storey)`: the element a note's leader points at, as the fields of a note read it, or None. The
/// property fields (`props`) are read through [`prop_of`].
pub fn ref_element(r: Option<&J>, ctx: &J, storey: Option<&J>) -> Option<J> {
    let r = r.filter(|v| v.is_object())?;
    let k = get(r, "k");
    let (src, e) = if is_str(k, "o") {
        let s = arr(get(ctx, "openings")).iter().find(|x| seq(get(x, "guid"), get(r, "open")))?;
        (
            s,
            json!({ "name": get(s, "name"), "type": get(s, "typeName"), "mark": get(s, "mark"), "width": get(s, "width"), "height": get(s, "height") }),
        )
    } else if is_str(k, "w") {
        let s = arr(get(ctx, "walls")).iter().find(|x| seq(get(x, "guid"), get(r, "wall")))?;
        let fh = get(s, "fixedHeight");
        (
            s,
            json!({ "name": get(s, "name"), "type": get(s, "typeName"), "mark": get(s, "mark"), "thickness": get(s, "t"), "height": if truthy(fh) { fh.cloned() } else { None } }),
        )
    } else if is_str(k, "c") {
        let s = arr(get(ctx, "columns")).iter().find(|x| seq(get(x, "guid"), get(r, "col")))?;
        let ty = if truthy(get(s, "typeName")) { get(s, "typeName") } else { get(s, "type") };
        (s, json!({ "name": get(s, "name"), "type": ty, "mark": get(s, "mark"), "width": get(s, "width"), "height": get(s, "height") }))
    } else {
        return None;
    };
    let mut e = e;
    let sid = get(src, "storey").filter(|v| !v.is_null()).or(storey);
    let lv = arr(get(ctx, "levels")).iter().find(|l| seq(get(l, "id"), sid));
    if let Some(m) = e.as_object_mut() {
        m.retain(|_, v| !v.is_null());
        m.insert("level".to_string(), lv.and_then(|l| get(l, "name")).cloned().unwrap_or_else(|| jstr("")));
    }
    Some(e)
}
/// The `ctx.propOf(src, pset, name)` of a context that carries its answers as `ctx.propTable[guid]["Pset.Name"]`.
pub fn prop_of(ctx: &J, src_guid: Option<&J>, key: &str) -> Option<J> {
    let table = get(ctx, "propTable")?;
    let t = get(table, &sval(src_guid))?;
    get(t, key).filter(|v| !v.is_null() && v.as_str() != Some("")).cloned()
}

fn collapse_ws(s: &str) -> String {
    let mut out = String::new();
    let mut gap = false;
    for c in s.chars() {
        if cc_cad::js::is_ws(c) {
            gap = true;
        } else {
            if gap && !out.is_empty() {
                out.push(' ');
            }
            gap = false;
            out.push(c);
        }
    }
    out
}
/// tag-style.js `fillFields(text, el, unit)`: the `{code}`s of a note filled from `el` (a dash when there is nothing).
/// `props(code)` answers `el.props[code]` for a `{p:Pset.Name}` code.
pub fn fill_fields(text: &str, el: Option<&J>, unit: &str, props: &dyn Fn(&str) -> Option<J>) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars.get(i).copied().unwrap_or(' ');
        if c == '{'
            && let Some((code, end)) = field_code(&chars, i)
        {
            let mut v: Option<J> = None;
            if let Some(el) = el {
                if let Some(p) = code.strip_prefix("p:") {
                    v = props(p);
                } else if ["name", "type", "mark", "level", "width", "height", "thickness"].contains(&code.as_str()) {
                    v = get(el, &code).filter(|x| !x.is_null()).cloned();
                }
                if ["width", "height", "thickness"].contains(&code.as_str())
                    && let Some(x) = v.as_ref().filter(|x| !x.is_null() && x.as_str() != Some(""))
                {
                    let n = num(Some(x));
                    v = Some(jstr(&if n > 0.0 { fmt_len(n, unit, false) } else { String::new() }));
                }
            }
            let t = match &v {
                None | Some(J::Null) => String::new(),
                Some(x) => trim(&collapse_ws(&sval(Some(x)))).to_string(),
            };
            out.push_str(if t.is_empty() { "\u{2013}" } else { &t });
            i = end;
            continue;
        }
        out.push(c);
        i += 1;
    }
    out
}
/// `\{(p:[^{}]{1,150}|[a-z]{2,12})\}` at `i`: (the code, the index after it).
fn field_code(chars: &[char], i: usize) -> Option<(String, usize)> {
    let rest = chars.get(i + 1..)?;
    if rest.starts_with(&['p', ':']) {
        let body: Vec<char> = rest.iter().skip(2).take_while(|c| **c != '{' && **c != '}').copied().collect();
        let n16: usize = body.iter().map(|c| c.len_utf16()).sum();
        let close = rest.get(2 + body.len());
        if close == Some(&'}') && (1..=150).contains(&n16) {
            return Some((format!("p:{}", body.iter().collect::<String>()), i + 1 + 2 + body.len() + 1));
        }
    }
    let word: Vec<char> = rest.iter().take_while(|c| c.is_ascii_lowercase()).copied().collect();
    if (2..=12).contains(&word.len()) && rest.get(word.len()) == Some(&'}') {
        return Some((word.iter().collect(), i + 1 + word.len() + 1));
    }
    None
}
/// The guid of the element a ref points at (the `src.guid` the property reads are keyed by).
pub fn ref_guid(r: &J) -> Option<J> {
    match get(r, "k").and_then(J::as_str) {
        Some("o") => get(r, "open").cloned(),
        Some("w") => get(r, "wall").cloned(),
        Some("c") => get(r, "col").cloned(),
        _ => None,
    }
}
/// `refElement(...).props[key]`: a `Pset.Name` read through the context's `propTable` (a `.` after the first character).
pub fn ref_prop(ctx: &J, r: &J, key: &str) -> Option<J> {
    let dotp = key.find('.')?;
    if dotp == 0 {
        return None;
    }
    prop_of(ctx, ref_guid(r).as_ref(), key)
}
/// `noteText(rec, ctx, storey, units)`.
pub fn note_text(rec: &J, ctx: &J, storey: Option<&J>, units: &str) -> String {
    let rf = get(rec, "ref");
    let el = if truthy(rf) { ref_element(rf, ctx, storey) } else { None };
    let props = |k: &str| -> Option<J> { rf.and_then(|r| ref_prop(ctx, r, k)) };
    fill_fields(&sval(get(rec, "text")), el.as_ref(), units, &props)
}

/// `refPoint(R, ctx, storey)`: `(point, live)`: not live = the element is gone and the last known point stands.
pub fn ref_point(r: Option<&J>, ctx: &J, storey: Option<&J>) -> Option<(P2, bool)> {
    let r = r.filter(|v| v.is_object())?;
    let p: Option<P2> = match get(r, "k").and_then(J::as_str) {
        Some("p") => return pt_of(get(r, "p")).map(|p| (p, true)),
        Some("w") => reference_point(get(r, "wall"), get(r, "reference"), get(r, "station"), arr(get(ctx, "walls")), storey),
        Some("o") => (|| {
            let o = arr(get(ctx, "openings")).iter().find(|x| seq(get(x, "guid"), get(r, "open")))?;
            let wall = arr(get(ctx, "walls")).iter().find(|x| seq(get(x, "guid"), get(o, "wallGuid")))?;
            if !seq(get(wall, "storey"), storey) || !is_wall_reference(get(r, "reference")) || truthy(get(wall, "referenceIssue")) {
                return None;
            }
            let g = wall_geom(&wall_of(wall));
            let off0 = num(get(o, "offset"));
            let width = num(get(o, "width"));
            let edge = get(r, "edge");
            let s = off0
                + if is_str(edge, "s") {
                    0.0
                } else if is_str(edge, "e") {
                    width
                } else {
                    width / 2.0
                };
            let off = location_offset(get(r, "reference"), num(get(wall, "t")), get(wall, "extSide"), get(wall, "assembly"))?;
            if !off.is_finite() {
                return None;
            }
            let q = g.at(s, off);
            if fin(q[0]) && fin(q[1]) { Some(q) } else { None }
        })(),
        Some("c") => (|| {
            let c = arr(get(ctx, "columns")).iter().find(|x| seq(get(x, "guid"), get(r, "col")))?;
            if !seq(get(c, "storey"), storey) {
                return None;
            }
            let pts = column_points(c);
            let at = get(r, "at");
            let i = if is_str(at, "c") { 0.0 } else { num(at) + 1.0 };
            if i >= 0.0 && i.fract() == 0.0 { pts.get(i as usize).copied() } else { None }
        })(),
        Some("g") => (|| {
            let g = grid_axis(ctx, get(r, "grid"))?;
            if !isn(get(r, "s")) {
                return None;
            }
            let (a, b, s) = (pt_num(get(g, "a")), pt_num(get(g, "b")), num(get(r, "s")));
            Some([a[0] + (b[0] - a[0]) * s, a[1] + (b[1] - a[1]) * s])
        })(),
        Some("x") => (|| {
            let gs = arr(get(r, "grids"));
            let g1 = grid_axis(ctx, gs.first())?;
            let g2 = grid_axis(ctx, gs.get(1))?;
            line_cross(pt_num(get(g1, "a")), pt_num(get(g1, "b")), pt_num(get(g2, "a")), pt_num(get(g2, "b")))
        })(),
        _ => return None,
    };
    if let Some(p) = p.filter(|p| fin(p[0]) && fin(p[1])) {
        return Some((p, true));
    }
    pt_of(get(r, "c")).map(|c| (c, false))
}
fn as_point(r: Option<&J>, ctx: &J, storey: Option<&J>) -> Option<P2> {
    ref_point(r, ctx, storey).map(|x| x.0)
}

// ------------------------------------------------------------------------------------------------ reading
fn view_ok(v: Option<&J>) -> bool {
    let s = if truthy(v) { sval(v) } else { String::new() };
    for p in ["plan:", "rcp:", "callout:", "drafting:"] {
        if let Some(rest) = s.strip_prefix(p) {
            return rest.chars().next().is_some_and(|c| !matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}'));
        }
    }
    false
}
/// anno-symbols.js `FAMILY_KEY_RE`.
pub fn family_key_ok(v: Option<&J>) -> bool {
    let s = if truthy(v) { sval(v) } else { String::new() };
    let n = s.chars().count();
    (1..=64).contains(&n) && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | ':' | '-'))
}
fn ref_ok(r: Option<&J>) -> bool {
    r.is_some_and(|r| truthy(Some(r)) && ["p", "w", "o", "c", "g", "x"].iter().any(|k| is_str(get(r, "k"), k)))
}
/// `validSpec(d)`.
pub fn valid_spec(d: &J) -> bool {
    if !d.is_object() || !isn(get(d, "version")) || num(get(d, "version")) != 1.0 {
        return false;
    }
    let kind = s_of(get(d, "kind"));
    if !ANNO_KINDS.contains(&kind) || !view_ok(get(d, "view")) {
        return false;
    }
    let refs_ok = |n: usize, max: usize| -> bool {
        get(d, "refs").is_some_and(|r| r.is_array())
            && (n..=max).contains(&arr(get(d, "refs")).len())
            && arr(get(d, "refs")).iter().all(|r| ref_ok(Some(r)))
    };
    if let Some(al) = get(d, "along")
        && !(["dim", "chain"].contains(&kind) && al.is_array() && arr(Some(al)).len() == 2 && arr(Some(al)).iter().all(|r| ref_ok(Some(r))))
    {
        return false;
    }
    match kind {
        "dim" => refs_ok(2, 2) && ["x", "y", "aligned"].iter().any(|a| is_str(get(d, "axis"), a)) && isn(get(d, "offset")),
        "chain" => refs_ok(2, MAX_REFS) && ["x", "y", "aligned"].iter().any(|a| is_str(get(d, "axis"), a)) && isn(get(d, "offset")),
        "angle" => {
            isn(get(d, "r"))
                && num(get(d, "r")) > 0.0
                && (if is_str(get(d, "mode"), "walls") {
                    arr(get(d, "walls")).len() == 2
                        && get(d, "walls").is_some_and(J::is_array)
                        && get(d, "signs").is_some_and(J::is_array)
                        && arr(get(d, "signs")).len() == 2
                } else {
                    is_str(get(d, "mode"), "pts") && refs_ok(3, 3)
                })
        }
        "spot" => {
            let z = get(d, "z").filter(|v| !v.is_null());
            truthy(get(d, "ref")) && ref_ok(get(d, "ref")) && (z.is_none() || isn(z))
        }
        "text" => {
            pt_of(get(d, "p")).is_some()
                && get(d, "text").and_then(J::as_str).is_some_and(|t| !t.is_empty())
                && (!truthy(get(d, "ref")) || ref_ok(get(d, "ref")))
        }
        "symbol" => pt_of(get(d, "p")).is_some() && isn(get(d, "rot")) && family_key_ok(get(d, "family")),
        "mark" => {
            let rf = get(d, "ref");
            if !truthy(rf) {
                return false;
            }
            let rk = get_o(rf, "k");
            let body = if is_str(get(d, "of"), "step") {
                let step = get_o(rf, "step");
                is_str(rk, "s")
                    && get_o(rf, "el").is_some_and(J::is_string)
                    && isn(step)
                    && num(step).fract() == 0.0
                    && num(step) >= 1.0
                    && pt_of(get(d, "at")).is_some()
            } else {
                let of_ok = s_of(get(d, "of"));
                (is_str(rk, "o") || is_str(rk, "w") || (is_str(rk, "m") && get_o(rf, "el").is_some_and(J::is_string)))
                    && (["door", "window", "wall"].contains(&of_ok) || SERVICE_OF.contains(&of_ok))
            };
            body && arr(get(d, "offset")).len() == 2
                && get(d, "offset").is_some_and(J::is_array)
                && arr(get(d, "offset")).iter().all(|x| isn(Some(x)))
        }
        _ => false,
    }
}
/// `cleanSpecKeep(s)`: a spec without the read-side fields.
pub fn clean_spec_keep(s: &J) -> J {
    let mut o = s.as_object().cloned().unwrap_or_default();
    for k in ["id", "guid", "storey", "geometry", "privateTo"] {
        o.remove(k);
    }
    J::Object(o)
}
// ------------------------------------------------------------------------------------------------ the numbers
/// `fmtDeg(deg)`.
pub fn fmt_deg(deg: f64) -> String {
    let r = r_to(deg, 10.0);
    (if r.fract() == 0.0 { js::num_str(r) } else { to_fixed(r, 1) }) + "\u{b0}"
}
/// `fmtSpot(mm, units)`.
pub fn fmt_spot(mm: f64, units: &str) -> String {
    let v = if mm.abs() < 0.5 { 0.0 } else { mm };
    let sign = if v == 0.0 {
        "\u{b1}"
    } else if v > 0.0 {
        "+"
    } else {
        "-"
    };
    if is_metric(units) { format!("{sign}{}", to_fixed(v.abs() / 1000.0, 3)) } else { format!("{sign}{}", fmt_len(v.abs(), units, false)) }
}
/// `spotValue(spec, ctx, storey)`.
pub fn spot_value(spec: &J, ctx: &J, storey: Option<&J>) -> f64 {
    let lv = arr(get(ctx, "levels")).iter().find(|l| seq(get(l, "id"), storey));
    let z = nz(get(spec, "z"));
    let base = if truthy(get(spec, "rel")) { 0.0 } else { lv.map_or(0.0, |l| nz(get(l, "elevation"))) };
    base + z
}

// ------------------------------------------------------------------------------------------------ geometry
#[derive(Debug, Clone, PartialEq)]
pub struct Dim {
    pub a: P2,
    pub b: P2,
    pub witnesses: [P2; 2],
    pub value: f64,
    pub off: Option<f64>,
    pub overall: bool,
}
impl Dim {
    pub fn json(&self) -> Map<String, J> {
        let mut m = mk(vec![
            ("a", jp(self.a)),
            ("b", jp(self.b)),
            ("witnesses", J::Array(vec![jp(self.witnesses[0]), jp(self.witnesses[1])])),
            ("value", jnum(self.value)),
        ]);
        if let Some(o) = self.off {
            m.insert("off".to_string(), jnum(o));
        }
        if self.overall {
            m.insert("overall".to_string(), J::Bool(true));
        }
        m
    }
}
/// `dimLine(P0, P1, axis)`.
pub fn dim_line(p0: P2, p1: P2, axis: &str) -> Dim {
    let b = if axis == "x" {
        [p1[0], p0[1]]
    } else if axis == "y" {
        [p0[0], p1[1]]
    } else {
        p1
    };
    Dim { a: p0, b, witnesses: [p0, p1], value: len(sub(b, p0)), off: None, overall: false }
}
/// `chainDims(points, axis, offset, overall, gap, base)`.
pub fn chain_dims(points: &[P2], axis: &str, offset: f64, overall: bool, gap: f64, base: Option<[P2; 2]>) -> Vec<Dim> {
    let Some(first) = points.first().copied() else { return Vec::new() };
    let origin = base.map_or(first, |b| b[0]);
    let u = if axis == "x" {
        [1.0, 0.0]
    } else if axis == "y" {
        [0.0, 1.0]
    } else {
        let end = base.map_or(points.last().copied().unwrap_or(first), |b| b[1]);
        unit(sub(end, origin)).unwrap_or([1.0, 0.0])
    };
    let mut rows: Vec<(P2, f64)> = points.iter().map(|p| (*p, dot(sub(*p, origin), u))).collect();
    rows.sort_by(|x, y| js::num_cmp(x.1, y.1));
    let at = |s: f64| [origin[0] + u[0] * s, origin[1] + u[1] * s];
    let mut out = Vec::new();
    for w in rows.windows(2) {
        let (r0, r1) = (w[0], w[1]);
        let d = r1.1 - r0.1;
        if d < 0.5 {
            continue;
        }
        out.push(Dim { a: at(r0.1), b: at(r1.1), witnesses: [r0.0, r1.0], value: d, off: Some(offset), overall: false });
    }
    if overall && out.len() > 1 {
        let (f, l) = (rows[0], rows[rows.len() - 1]);
        let d = l.1 - f.1;
        out.push(Dim {
            a: at(f.1),
            b: at(l.1),
            witnesses: [f.0, l.0],
            value: d,
            off: Some(offset + if offset < 0.0 { -gap } else { gap }),
            overall: true,
        });
    }
    out
}
type At<'a> = &'a dyn Fn(&J) -> Option<P2>;
/// `alongPoints(spec, at)`.
pub fn along_points(spec: &J, at: At) -> Option<[P2; 2]> {
    if !is_str(get(spec, "axis"), "aligned") || !truthy(get(spec, "along")) {
        return None;
    }
    let two: Vec<Option<P2>> = arr(get(spec, "along")).iter().map(at).collect();
    let (a, b) = (two.first().copied().flatten()?, two.get(1).copied().flatten()?);
    if two.len() == 2 && unit(sub(b, a)).is_some() { Some([a, b]) } else { None }
}
fn natural(kind: &str, axis: &str, pts: &[P2]) -> P2 {
    let (p0, p1) = (pts.first().copied().unwrap_or([0.0, 0.0]), pts.get(1).copied().unwrap_or([0.0, 0.0]));
    if axis == "x" {
        return [if kind == "dim" && p1[0] < p0[0] { -1.0 } else { 1.0 }, 0.0];
    }
    if axis == "y" {
        return [0.0, if kind == "dim" && p1[1] < p0[1] { -1.0 } else { 1.0 }];
    }
    unit(sub(pts.last().copied().unwrap_or(p0), p0)).unwrap_or([1.0, 0.0])
}
#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    pub pts: Vec<P2>,
    pub origin: P2,
    pub u: P2,
    pub n: P2,
    pub s: Vec<f64>,
    pub order: Vec<usize>,
}
/// `dimFrame(spec, at)`.
pub fn dim_frame(spec: &J, at: At) -> Option<Frame> {
    let pts: Option<Vec<P2>> = arr(get(spec, "refs")).iter().map(at).collect();
    let pts = pts?;
    if pts.len() < 2 {
        return None;
    }
    let base = along_points(spec, at);
    let origin = base.map_or(pts[0], |b| b[0]);
    let u = match base {
        Some(b) => unit(sub(b[1], b[0]))?,
        None => natural(s_of(get(spec, "kind")), &sval(get(spec, "axis")), &pts),
    };
    let s: Vec<f64> = pts.iter().map(|p| dot(sub(*p, origin), u)).collect();
    let mut order: Vec<usize> = (0..s.len()).collect();
    order.sort_by(|a, b| js::num_cmp(s[*a], s[*b]));
    Some(Frame { pts, origin, u, n: [-u[1], u[0]], s, order })
}
fn rebuild(spec: &J, refs: Vec<J>, f: &Frame, at: At) -> Option<J> {
    let mut out = spec.as_object().cloned().unwrap_or_default();
    for k in ["id", "guid", "storey", "geometry", "issue", "privateTo", "along"] {
        out.remove(k);
    }
    let along = get(spec, "along");
    let kind = if refs.len() == 2 { "dim" } else { "chain" };
    out.insert("kind".to_string(), jstr(kind));
    if kind == "dim" {
        out.remove("overall");
    } else {
        out.insert("overall".to_string(), J::Bool(is_str(get(spec, "kind"), "chain") && truthy(get(spec, "overall"))));
    }
    let offset = num(get(spec, "offset"));
    let l = [f.origin[0] + f.n[0] * offset, f.origin[1] + f.n[1] * offset];
    let pts: Option<Vec<P2>> = refs.iter().map(at).collect();
    let pts = pts?;
    let axis = sval(get(spec, "axis"));
    let u = natural(kind, &axis, &pts);
    let reach = pts.iter().fold(1000.0, |m, p| js::max(m, len(sub(*p, f.origin))));
    let mut from = *pts.first()?;
    let mut n = [-u[1], u[0]];
    if axis == "aligned" && (u[0] * f.u[1] - u[1] * f.u[0]).abs() * reach > 0.05 {
        let all = arr(get(spec, "refs"));
        let keep = truthy(along) && along_points(spec, at).is_some();
        let al = if keep {
            along.cloned().unwrap_or(J::Null)
        } else {
            J::Array(vec![all.first().cloned().unwrap_or(J::Null), all.last().cloned().unwrap_or(J::Null)])
        };
        out.insert("along".to_string(), al);
        from = f.origin;
        n = f.n;
    }
    out.insert("refs".to_string(), J::Array(refs));
    out.insert("offset".to_string(), jnum(r_to(dot(sub(l, from), n), 1e6)));
    Some(J::Object(out))
}
/// `addRef(spec, ref, at)`: the new spec, or the words key of the refusal.
pub fn add_ref(spec: &J, rf: &J, at: At) -> Result<J, String> {
    let refs = arr(get(spec, "refs"));
    if refs.len() >= MAX_REFS {
        return Err("annos.dimpt.max".into());
    }
    let (f, p) = (dim_frame(spec, at), at(rf));
    let (Some(f), Some(p)) = (f, p) else { return Err("annos.dimpt.gone".into()) };
    let s = dot(sub(p, f.origin), f.u);
    if f.s.iter().any(|v| (v - s).abs() < SAME_PLACE) {
        return Err("annos.dimpt.same".into());
    }
    let mut next: Vec<J> = refs.iter().take(refs.len().saturating_sub(1)).cloned().collect();
    next.push(rf.clone());
    if let Some(l) = refs.last() {
        next.push(l.clone());
    }
    rebuild(spec, next, &f, at).ok_or_else(|| "annos.dimpt.gone".to_string())
}
/// `removeRef(spec, index, at)`: `index` in the drawn order.
pub fn remove_ref(spec: &J, index: usize, at: At) -> Result<J, String> {
    let refs = arr(get(spec, "refs"));
    if refs.len() <= 2 {
        return Err("annos.dimpt.two".into());
    }
    let f = dim_frame(spec, at);
    let Some((f, i)) = f.and_then(|f| f.order.get(index).copied().map(|i| (f, i))) else { return Err("annos.dimpt.gone".into()) };
    let next: Vec<J> = refs.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, r)| r.clone()).collect();
    rebuild(spec, next, &f, at).ok_or_else(|| "annos.dimpt.gone".to_string())
}
/// `moveRef(spec, index, ref, at)`.
pub fn move_ref(spec: &J, index: usize, rf: &J, at: At) -> Result<J, String> {
    let f = dim_frame(spec, at);
    let i = f.as_ref().and_then(|f| f.order.get(index).copied());
    let p = at(rf);
    let (Some(f), Some(i), Some(p)) = (f, i, p) else { return Err("annos.dimpt.gone".into()) };
    let s = dot(sub(p, f.origin), f.u);
    if f.s.iter().enumerate().any(|(j, v)| j != i && (v - s).abs() < SAME_PLACE) {
        return Err("annos.dimpt.same".into());
    }
    let next: Vec<J> = arr(get(spec, "refs")).iter().enumerate().map(|(j, r)| if j == i { rf.clone() } else { r.clone() }).collect();
    rebuild(spec, next, &f, at).ok_or_else(|| "annos.dimpt.gone".to_string())
}
/// `wallLine(ctx, guid, storey)`: the wall as a line for an angle (None for a curved wall).
pub fn wall_line<'a>(ctx: &'a J, guid: Option<&J>, storey: Option<&J>) -> Option<&'a J> {
    let w = arr(get(ctx, "walls")).iter().find(|x| seq(get(x, "guid"), guid))?;
    let (a, b) = (pt_num(get(w, "a")), pt_num(get(w, "b")));
    if seq(get(w, "storey"), storey) && !truthy(get(w, "bulge")) && len(sub(b, a)) > 0.001 { Some(w) } else { None }
}
#[derive(Debug, Clone, PartialEq)]
pub struct AngleBasis {
    pub v: P2,
    pub u1: P2,
    pub u2: P2,
    pub free: bool,
}
/// `angleBasis(spec, ctx, storey)`.
pub fn angle_basis(spec: &J, ctx: &J, storey: Option<&J>) -> Option<AngleBasis> {
    if is_str(get(spec, "mode"), "walls") {
        let ws = arr(get(spec, "walls"));
        let w1 = wall_line(ctx, ws.first(), storey)?;
        let w2 = wall_line(ctx, ws.get(1), storey)?;
        let (a1, b1, a2, b2) = (pt_num(get(w1, "a")), pt_num(get(w1, "b")), pt_num(get(w2, "a")), pt_num(get(w2, "b")));
        let v = line_cross(a1, b1, a2, b2)?;
        let u1 = unit(sub(b1, a1))?;
        let u2 = unit(sub(b2, a2))?;
        let sg = arr(get(spec, "signs"));
        let (s0, s1) = (num(sg.first()), num(sg.get(1)));
        return Some(AngleBasis { v, u1: [u1[0] * s0, u1[1] * s0], u2: [u2[0] * s1, u2[1] * s1], free: false });
    }
    let rs = arr(get(spec, "refs"));
    let v = as_point(rs.first(), ctx, storey)?;
    let a = as_point(rs.get(1), ctx, storey)?;
    let b = as_point(rs.get(2), ctx, storey)?;
    let (u1, u2) = (unit(sub(a, v))?, unit(sub(b, v))?);
    Some(AngleBasis { v, u1, u2, free: true })
}
#[derive(Debug, Clone, PartialEq)]
pub struct AngleSweep {
    pub v: P2,
    pub a0: f64,
    pub a1: f64,
    pub deg: f64,
    pub u1: P2,
    pub u2: P2,
}
/// `angleSweep(spec, ctx, storey)`.
pub fn angle_sweep(spec: &J, ctx: &J, storey: Option<&J>) -> Option<AngleSweep> {
    let b = angle_basis(spec, ctx, storey)?;
    let a0 = b.u1[1].atan2(b.u1[0]);
    let mut d = b.u2[1].atan2(b.u2[0]) - a0;
    while d > std::f64::consts::PI {
        d -= 2.0 * std::f64::consts::PI;
    }
    while d <= -std::f64::consts::PI {
        d += 2.0 * std::f64::consts::PI;
    }
    let deg = d.abs() / DEG;
    if !(0.05..=179.95).contains(&deg) {
        return None;
    }
    Some(AngleSweep { v: b.v, a0, a1: a0 + d, deg, u1: b.u1, u2: b.u2 })
}
/// `approxWidth(s, mm)`.
pub fn approx_width(s: &str, mm: f64) -> f64 {
    js::len16(s) as f64 * mm * 0.58
}
fn text_lines(s: &str) -> Vec<String> {
    let parts: Vec<&str> = s.split('\n').collect();
    let n = parts.len();
    parts
        .iter()
        .enumerate()
        .map(|(i, p)| if i + 1 < n { p.strip_suffix('\r').unwrap_or(p).to_string() } else { (*p).to_string() })
        .collect()
}

/// tag-style.js `framePoints(shape, cx, cy, hw, hh)`: the closed outline of a frame, None for no frame.
pub fn frame_points(shape: &str, cx: f64, cy: f64, hw: f64, hh: f64) -> Option<Vec<P2>> {
    if !(hw > 0.0 && hh > 0.0) || !TAG_SHAPES.contains(&shape) {
        return None;
    }
    let pi = std::f64::consts::PI;
    let pts: Vec<P2> = match shape {
        "box" => vec![[-hw, -hh], [hw, -hh], [hw, hh], [-hw, hh]],
        "circle" => {
            let r = hw.hypot(hh);
            (0..36).map(|i| [r * (f64::from(i) * pi / 18.0).cos(), r * (f64::from(i) * pi / 18.0).sin()]).collect()
        }
        "hex" => {
            let k = js::min(hh, hw * 0.5);
            vec![[-hw - k, 0.0], [-hw, -hh], [hw, -hh], [hw + k, 0.0], [hw, hh], [-hw, hh]]
        }
        _ => {
            let (r, ex) = (hh, hw);
            let mut v = Vec::new();
            for i in 0..=12 {
                let a = -pi / 2.0 + f64::from(i) * pi / 12.0;
                v.push([ex + r * a.cos(), r * a.sin()]);
            }
            for i in 0..=12 {
                let a = pi / 2.0 + f64::from(i) * pi / 12.0;
                v.push([-ex + r * a.cos(), r * a.sin()]);
            }
            v
        }
    };
    let mut out: Vec<P2> = pts.iter().map(|p| [cx + p[0], cy + p[1]]).collect();
    out.push(out[0]);
    Some(out)
}

/// What [`anno_geometry`] is asked with (the JS `o`).
pub struct GeoOpts<'a> {
    pub ratio: f64,
    pub units: &'a str,
    /// `o.fmt`: mm to the dimension's words; None = the drawing's units.
    pub fmt: Option<&'a dyn Fn(f64) -> String>,
    /// The view's turn, degrees.
    pub turn: f64,
    pub key: Option<J>,
    pub gap: Option<f64>,
    /// `markGeometry(rec, ctx, { ratio, turn, units })` of plan-marks.js, when the caller has it.
    pub mark: Option<&'a dyn Fn(&J, &J, f64, f64, &str) -> Option<J>>,
}
impl Default for GeoOpts<'_> {
    fn default() -> Self {
        GeoOpts { ratio: 50.0, units: "mm", fmt: None, turn: 0.0, key: None, gap: None, mark: None }
    }
}
fn merge(mut m: Map<String, J>, level: &Map<String, J>) -> J {
    for (k, v) in level {
        m.insert(k.clone(), v.clone());
    }
    J::Object(m)
}
/// `annoGeometry(rec, ctx, o)`: the drawing of one annotation in plan mm (see the JS header). `mark` and `symbol` kinds
/// are drawn only through `o.mark` (marks); a symbol gives None.
pub fn anno_geometry(rec: &J, ctx: &J, o: &GeoOpts) -> Option<J> {
    anno_geometry_sym(rec, ctx, o, None)
}

/// The geometry of a symbol family in paper mm for a family key and the placed symbol's own words (`ctx.symbolGeom` of the JS).
pub type SymbolGeom<'a> = &'a dyn Fn(&str, Option<&str>) -> Option<Vec<crate::family_symbol::SymItem>>;

/// `annoGeometry` with the symbol families given: a `symbol` annotation is a `paper` primitive of its family's drawing (MW.748), upright on
/// the page and turned by its own angle.
pub fn anno_geometry_sym(rec: &J, ctx: &J, o: &GeoOpts, sym: Option<SymbolGeom>) -> Option<J> {
    let ru = get(rec, "units");
    let own: Option<&str> = ru.and_then(J::as_str).filter(|u| UNITS.contains(u) && *u != o.units);
    let storey = get(rec, "storey");
    let ratio = if o.ratio > 0.0 { o.ratio } else { 50.0 };
    let fmt = |mm: f64| -> String {
        if let Some(u) = own {
            len_mark(mm, u)
        } else if let Some(f) = o.fmt {
            f(mm)
        } else {
            fmt_len(mm, o.units, false)
        }
    };
    let key = o.key.clone();
    let t = o.turn;
    let level: Map<String, J> = if t != 0.0 && !t.is_nan() { mk(vec![("rot", jnum(-t * DEG))]) } else { Map::new() };
    let pg = |p: P2, dx: f64, dy: f64| -> P2 {
        let d = unturn_pt([dx, dy], t);
        [p[0] + d[0], p[1] + d[1]]
    };
    let cap = |kind: &str| anno_mm(kind) * ratio;
    let kind = s_of(get(rec, "kind"));
    let with_key = |m: &mut Map<String, J>| {
        if let Some(k) = &key {
            m.insert("key".to_string(), k.clone());
        }
    };
    match kind {
        "dim" => {
            let rs = arr(get(rec, "refs"));
            let (a, b) = (as_point(rs.first(), ctx, storey)?, as_point(rs.get(1), ctx, storey)?);
            let at = |r: &J| as_point(Some(r), ctx, storey);
            let base = along_points(rec, &at);
            let offset = num(get(rec, "offset"));
            let axis = sval(get(rec, "axis"));
            let g = match base {
                Some(bs) => chain_dims(&[a, b], &axis, offset, false, 0.0, Some(bs)).into_iter().next()?,
                None => dim_line(a, b, &axis),
            };
            if g.value < 0.5 || g.value.is_nan() {
                return None;
            }
            let mut m = g.json();
            m.insert("off".to_string(), jnum(offset));
            m.insert("text".to_string(), jstr(&fmt(g.value)));
            with_key(&mut m);
            Some(json!({ "dims": [J::Object(m)], "prims": [], "pick": [], "value": jnum(g.value) }))
        }
        "chain" => {
            let pts: Option<Vec<P2>> = arr(get(rec, "refs")).iter().map(|r| as_point(Some(r), ctx, storey)).collect();
            let pts = pts?;
            let gap = o.gap.unwrap_or(7.0) * ratio;
            let at = |r: &J| as_point(Some(r), ctx, storey);
            let dims = chain_dims(
                &pts,
                &sval(get(rec, "axis")),
                num(get(rec, "offset")),
                truthy(get(rec, "overall")),
                gap,
                along_points(rec, &at),
            );
            if dims.is_empty() {
                return None;
            }
            let value = dims.iter().fold(0.0, |s, d| s + if d.overall { 0.0 } else { d.value });
            let list: Vec<J> = dims
                .iter()
                .map(|d| {
                    let mut m = d.json();
                    m.insert("text".to_string(), jstr(&fmt(d.value)));
                    with_key(&mut m);
                    J::Object(m)
                })
                .collect();
            Some(json!({ "dims": list, "prims": [], "pick": [], "value": jnum(value) }))
        }
        "angle" => {
            let sw = angle_sweep(rec, ctx, storey)?;
            let r = num(get(rec, "r"));
            let mid = (sw.a0 + sw.a1) / 2.0;
            let ext = 2.5 * ratio;
            let text = fmt_deg(sw.deg);
            let dirm = [mid.cos(), mid.sin()];
            let mut prims: Vec<J> = vec![
                json!({ "t": "arc", "c": jp(sw.v), "r": jnum(r), "a0": jnum(js::min(sw.a0, sw.a1)), "a1": jnum(js::max(sw.a0, sw.a1)), "w": 0.13 }),
            ];
            let turns_left = if sw.a1 >= sw.a0 { 1.0 } else { -1.0 };
            for (ri, u) in [sw.u1, sw.u2].iter().enumerate() {
                let (r0, r1) = (r - 1.2 * ratio, r + ext);
                prims.push(json!({ "t": "poly", "pts": [jp([sw.v[0] + u[0] * r0, sw.v[1] + u[1] * r0]), jp([sw.v[0] + u[0] * r1, sw.v[1] + u[1] * r1])], "w": 0.13 }));
                let at = [sw.v[0] + u[0] * r, sw.v[1] + u[1] * r];
                let way = (if ri > 0 { -1.0 } else { 1.0 }) * turns_left;
                let ang = u[1].atan2(u[0]);
                prims.push(json!({ "t": "sym", "at": jp(at), "off": [[-1, -1], [1, 1]], "rot": jnum(ang), "w": 0.13, "tan": jp([-ang.sin() * way, ang.cos() * way]) }));
            }
            let gap_t = 1.6 * ratio;
            let tp = [sw.v[0] + dirm[0] * (r + gap_t), sw.v[1] + dirm[1] * (r + gap_t)];
            let across = turn_pt(dirm, t)[0];
            let al = if across > 0.35 {
                "left"
            } else if across < -0.35 {
                "right"
            } else {
                "center"
            };
            prims.push(merge(
                mk(vec![
                    ("t", jstr("text")),
                    ("at", jp(tp)),
                    ("s", jstr(&text)),
                    ("kind", jstr("dimension")),
                    ("align", jstr(al)),
                    ("mid", J::Bool(true)),
                ]),
                &level,
            ));
            let mut pick: Vec<J> = Vec::new();
            let n = 24;
            for i in 0..n {
                let q0 = sw.a0 + (sw.a1 - sw.a0) * f64::from(i) / f64::from(n);
                let q1 = sw.a0 + (sw.a1 - sw.a0) * f64::from(i + 1) / f64::from(n);
                pick.push(J::Array(
                    [sw.v[0] + q0.cos() * r, sw.v[1] + q0.sin() * r, sw.v[0] + q1.cos() * r, sw.v[1] + q1.sin() * r]
                        .iter()
                        .map(|x| jnum(*x))
                        .collect(),
                ));
            }
            let tw = approx_width(&text, cap("dimension") * 1.4);
            let th = cap("dimension") * 1.2;
            let x0 = if al == "left" {
                0.0
            } else if al == "right" {
                -tw
            } else {
                -tw / 2.0
            };
            for y in [0.0, -th / 2.0, th / 2.0] {
                let (a, b) = (pg(tp, x0, y), pg(tp, x0 + tw, y));
                pick.push(J::Array([a[0], a[1], b[0], b[1]].iter().map(|x| jnum(*x)).collect()));
            }
            Some(json!({ "dims": [], "prims": prims, "pick": pick, "value": jnum(sw.deg), "text": text,
                "handle": jp([sw.v[0] + mid.cos() * r, sw.v[1] + mid.sin() * r]), "V": jp(sw.v), "mid": jnum(mid) }))
        }
        "spot" => {
            let p = as_point(get(rec, "ref"), ctx, storey)?;
            let v = spot_value(rec, ctx, storey);
            let side = if seq(get(rec, "side"), Some(&json!(-1))) { -1.0 } else { 1.0 };
            let pre = if truthy(get(rec, "prefix")) { format!("{} ", sval(get(rec, "prefix"))) } else { String::new() };
            let suf = if truthy(get(rec, "suffix")) { format!(" {}", sval(get(rec, "suffix"))) } else { String::new() };
            let mid_txt = if let Some(u) = own {
                let tail = if is_metric(u) {
                    " m".to_string()
                } else if u == "ftin" {
                    String::new()
                } else {
                    format!(" {}", if u == "ftdec" { "ft" } else { u })
                };
                format!("{}{tail}", fmt_spot(v, u))
            } else {
                fmt_spot(v, o.units)
            };
            let text = format!("{pre}{mid_txt}{suf}");
            let sym = |off: J, extra: Vec<(&str, J)>| -> J {
                let mut m = mk(vec![("t", jstr("sym")), ("at", jp(p)), ("off", off)]);
                for (k, x) in extra {
                    m.insert(k.to_string(), x);
                }
                m.insert("w".to_string(), json!(0.13));
                merge(m, &level)
            };
            let tw = approx_width(&text, anno_mm("dimension") * 1.45);
            let mut prims = vec![
                sym(json!([[-2, 0], [2, 0]]), vec![]),
                sym(json!([[0, -2], [0, 2]]), vec![]),
                sym(json!([[0, 0], [-1.5, 2.6], [1.5, 2.6]]), vec![("closed", J::Bool(true)), ("fill", J::Bool(true))]),
            ];
            prims.push(sym(J::Array(vec![json!([0, 2.6]), json!([jnum(side * 2.2), 2.6]), json!([jnum(side * (2.2 + tw)), 2.6])]), vec![]));
            prims.push(merge(
                mk(vec![
                    ("t", jstr("text")),
                    ("at", jp(p)),
                    ("dx", jnum(side * 2.4)),
                    ("dy", json!(3.1)),
                    ("s", jstr(&text)),
                    ("kind", jstr("dimension")),
                    ("align", jstr(if side > 0.0 { "left" } else { "right" })),
                ]),
                &level,
            ));
            let pw = (tw + 2.4) * ratio;
            let ph = 6.0 * ratio;
            let x0 = if side > 0.0 { -2.0 * ratio } else { -pw };
            let x1 = if side > 0.0 { pw } else { 2.0 * ratio };
            let row = |ax: f64, ay: f64, bx: f64, by: f64| -> J {
                let (a, b) = (pg(p, ax, ay), pg(p, bx, by));
                J::Array([a[0], a[1], b[0], b[1]].iter().map(|x| jnum(*x)).collect())
            };
            let pick = vec![
                row(-2.0 * ratio, 0.0, 2.0 * ratio, 0.0),
                row(0.0, -2.0 * ratio, 0.0, 2.0 * ratio),
                row(x0, 2.6 * ratio, x1, 2.6 * ratio),
                row(x0, 4.0 * ratio, x1, 4.0 * ratio),
            ];
            Some(json!({ "dims": [], "prims": prims, "pick": pick, "value": jnum(v), "text": text, "P": jp(p), "ph": jnum(ph) }))
        }
        "symbol" => {
            let family = sval(get(rec, "family"));
            let words = get(rec, "text").filter(|v| truthy(Some(*v))).map(|v| sval(Some(v)));
            let base = sym?(&family, words.as_deref())?;
            let geom = crate::anno_symbols::turn_geometry(&base, nz(get(rec, "rot")) - if t.is_nan() { 0.0 } else { t });
            let [bx0, by0, bx1, by1] = crate::anno_symbols::geometry_bounds(&geom);
            let p = pt_num(get(rec, "p"));
            let at = |x: f64, y: f64| -> P2 { [p[0] + x * ratio, p[1] + y * ratio] };
            let bx = [at(bx0, by0), at(bx1, by0), at(bx1, by1), at(bx0, by1)];
            let row = |a: P2, b: P2| json!([jnum(a[0]), jnum(a[1]), jnum(b[0]), jnum(b[1])]);
            let mut pick: Vec<J> = (0..4).map(|i| row(bx[i], bx[(i + 1) % 4])).collect();
            pick.push(row(at(bx0, (by0 + by1) / 2.0), at(bx1, (by0 + by1) / 2.0)));
            pick.push(row(at((bx0 + bx1) / 2.0, by0), at((bx0 + bx1) / 2.0, by1)));
            for it in geom.iter().filter(|it| it.kind != "text") {
                for i in 0..it.pts.len().saturating_sub(1) {
                    pick.push(row(at(it.pts[i][0], it.pts[i][1]), at(it.pts[i + 1][0], it.pts[i + 1][1])));
                }
            }
            let mut signature = p[0] + 3.0 * p[1];
            for it in &geom {
                signature += if it.kind == "text" {
                    it.at[0] + it.at[1] + it.h + it.text.encode_utf16().count() as f64
                } else {
                    it.pts.iter().enumerate().fold(0.0, |v, (i, q)| v + (i as f64 + 1.0) * (q[0] + 2.0 * q[1]))
                };
            }
            Some(
                json!({ "dims": [], "prims": [{ "t": "paper", "at": jp(p), "geom": crate::anno_symbols::geometry_json(&geom) }], "pick": pick,
                "value": jnum(js::round(signature * 100.0) / 100.0), "box": bx.iter().map(|q| jp(*q)).collect::<Vec<_>>() }),
            )
        }
        "mark" => {
            let hook = o.mark?;
            let mut r = rec.clone();
            if let Some(m) = r.as_object_mut() {
                m.insert("storey".to_string(), storey.cloned().unwrap_or(J::Null));
            }
            hook(&r, ctx, ratio, t, o.units)
        }
        "text" => {
            let sz = num(get(rec, "size"));
            let size = if sz > 0.0 { sz } else { 1.0 };
            let full = note_text(rec, ctx, storey, o.units);
            let lines = text_lines(&full);
            let cap_mm = cap("text") * size;
            let line_h = cap_mm * 1.45;
            let rot = text_rot(nz(get(rec, "rot")), t, false) * DEG;
            let (ca, sa) = (rot.cos(), rot.sin());
            let p0 = pt_num(get(rec, "p"));
            let to = |x: f64, y: f64| -> P2 { [p0[0] + x * ca - y * sa, p0[1] + x * sa + y * ca] };
            let tw = lines.iter().fold(f64::NEG_INFINITY, |m, l| js::max(m, approx_width(l, cap_mm * 1.4)));
            let nl = lines.len() as f64;
            let th = cap_mm + (nl - 1.0) * line_h;
            let mut prims: Vec<J> = lines
                .iter()
                .enumerate()
                .map(|(i, s)| {
                    let mut m = mk(vec![
                        ("t", jstr("text")),
                        ("at", jp(to(0.0, -(i as f64) * line_h))),
                        ("s", jstr(s)),
                        ("kind", jstr("text")),
                        ("rot", jnum(rot)),
                        ("align", jstr("left")),
                    ]);
                    if size != 1.0 {
                        m.insert("k".to_string(), jnum(size));
                    }
                    J::Object(m)
                })
                .collect();
            let bx = [
                to(-0.4 * cap_mm, -(nl - 1.0) * line_h - 0.4 * cap_mm),
                to(tw + 0.4 * cap_mm, -(nl - 1.0) * line_h - 0.4 * cap_mm),
                to(tw + 0.4 * cap_mm, cap_mm + 0.4 * cap_mm),
                to(-0.4 * cap_mm, cap_mm + 0.4 * cap_mm),
            ];
            let line4 = |a: P2, b: P2| -> J { J::Array([a[0], a[1], b[0], b[1]].iter().map(|x| jnum(*x)).collect()) };
            let mut pick: Vec<J> = vec![
                line4(to(0.0, 0.0), to(tw, 0.0)),
                line4(to(0.0, th / 2.0 - (nl - 1.0) * line_h), to(tw, th / 2.0 - (nl - 1.0) * line_h)),
                line4(to(0.0, th), to(tw, th)),
                line4(to(0.0, -(nl - 1.0) * line_h), to(tw, -(nl - 1.0) * line_h)),
            ];
            let (mut tip_j, mut from_j) = (J::Null, J::Null);
            if truthy(get(rec, "ref"))
                && let Some(tip) = as_point(get(rec, "ref"), ctx, storey)
            {
                let mid_y = (cap_mm - (nl - 1.0) * line_h) / 2.0;
                let sides = [
                    to(-0.4 * cap_mm, mid_y),
                    to(tw + 0.4 * cap_mm, mid_y),
                    to(tw / 2.0, cap_mm + 0.4 * cap_mm),
                    to(tw / 2.0, -(nl - 1.0) * line_h - 0.4 * cap_mm),
                ];
                let mut from = sides[0];
                for q in &sides {
                    if len(sub(*q, tip)) < len(sub(from, tip)) {
                        from = *q;
                    }
                }
                tip_j = jp(tip);
                from_j = jp(from);
                if let Some(d) = unit(sub(tip, from)) {
                    prims.push(json!({ "t": "poly", "pts": [jp(from), jp(tip)], "w": 0.18 }));
                    prims.push(json!({ "t": "sym", "at": jp(tip), "off": [[0, 0], [-2.6, 0.9], [-2.6, -0.9]], "rot": jnum(d[1].atan2(d[0])), "closed": true, "fill": true, "w": 0.13 }));
                    pick.push(line4(from, tip));
                }
            }
            if let Some(fr) = get(rec, "frame").and_then(J::as_str).filter(|f| TAG_SHAPES.contains(f)) {
                let cx = (bx[0][0] + bx[2][0]) / 2.0;
                let cy = (bx[0][1] + bx[2][1]) / 2.0;
                let w2 = (bx[1][0] - bx[0][0]).hypot(bx[1][1] - bx[0][1]) / 2.0 + cap_mm * 0.3;
                let h2 = (bx[3][0] - bx[0][0]).hypot(bx[3][1] - bx[0][1]) / 2.0 + cap_mm * 0.3;
                if let Some(fp) = frame_points(fr, 0.0, 0.0, w2, h2) {
                    let pts: Vec<J> = fp.iter().map(|q| jp([cx + q[0] * ca - q[1] * sa, cy + q[0] * sa + q[1] * ca])).collect();
                    prims.push(json!({ "t": "poly", "pts": pts, "w": 0.18 }));
                }
            }
            Some(
                json!({ "dims": [], "prims": prims, "pick": pick, "value": 0, "text": full, "box": bx.iter().map(|q| jp(*q)).collect::<Vec<_>>(), "tip": tip_j, "from": from_j, "capMm": jnum(cap_mm) }),
            )
        }
        _ => None,
    }
}

// ------------------------------------------------------------------------------------------------ the sheet items
/// plan-annos-items.js `annoItems(prims, P, k, o)` with the project's dimension ends at their default (a tick) and no paper scale.
pub fn anno_items(prims: &[J], p: &dyn Fn(P2) -> P2) -> Vec<J> {
    anno_items_with(prims, p, &ItemOpts::default())
}

/// What `annoItems` is asked with besides the primitives and the mapping: `o.paper` (P-space units per paper mm: 1 on a sheet) and the
/// project's dimension ends in force (`activeEnds()` of dim-ends.js).
pub struct ItemOpts {
    pub paper: Option<f64>,
    pub ends: crate::dim_ends::Ends,
}
impl Default for ItemOpts {
    fn default() -> Self {
        ItemOpts { paper: None, ends: crate::dim_ends::DEFAULT_ENDS }
    }
}

/// plan-annos-items.js `annoItems(prims, P, k, o)`: the sheet items of the primitives (paper mm, y up). A `paper` primitive (a symbol or a tag
/// head) is its geometry in paper mm round a plan point; an angle dimension's `sym` with a `tan` draws the project's end.
pub fn anno_items_with(prims: &[J], p: &dyn Fn(P2) -> P2, o: &ItemOpts) -> Vec<J> {
    let mut out: Vec<J> = Vec::new();
    for pr in prims {
        let t = s_of(get(pr, "t"));
        let w = if truthy(get(pr, "w")) { num(get(pr, "w")) } else { 0.13 };
        match t {
            "paper" => {
                let geom = crate::anno_symbols::geometry_of(get(pr, "geom"));
                let geom = match o.paper {
                    Some(k) if k != 0.0 && !k.is_nan() => crate::anno_symbols::scale_geometry(&geom, k),
                    _ => geom,
                };
                out.extend(crate::anno_heads::head_items(&geom, p(pt_num(get(pr, "at"))), [0.0, 1.0], &json!({}), true, ""));
            }
            "sym" if truthy(get(pr, "tan")) && o.ends.kind != "tick" => {
                let tan = pt_num(get(pr, "tan"));
                let sh = crate::dim_ends::end_shape(
                    o.ends.kind,
                    o.ends.size,
                    p(pt_num(get(pr, "at"))),
                    tan,
                    [-tan[1], tan[0]],
                    1.0,
                    o.paper.filter(|k| *k != 0.0 && !k.is_nan()).unwrap_or(1.0),
                );
                for l in &sh.lines {
                    out.push(json!({ "t": "line", "pts": [jp(l[0]), jp(l[1])], "w": jnum(w), "g": 0 }));
                }
                if !sh.fills.is_empty() {
                    let polys: Vec<J> = sh.fills.iter().map(|f| J::Array(f.iter().map(|q| jp(*q)).collect())).collect();
                    out.push(json!({ "t": "fill", "polys": polys, "g": 0 }));
                }
            }
            "poly" => {
                let pts: Vec<J> = arr(get(pr, "pts")).iter().map(|q| jp(p(pt_strict(Some(q))))).collect();
                let mut m = mk(vec![("t", jstr("line")), ("pts", J::Array(pts)), ("w", jnum(w)), ("g", json!(0))]);
                if truthy(get(pr, "dash")) {
                    m.insert("dash".to_string(), get(pr, "dash").cloned().unwrap_or(J::Null));
                }
                out.push(J::Object(m));
            }
            "arc" => {
                let (c, r, a0, a1) = (pt_num(get(pr, "c")), num(get(pr, "r")), num(get(pr, "a0")), num(get(pr, "a1")));
                let n = js::max(6.0, ((a1 - a0).abs() / (std::f64::consts::PI / 36.0)).ceil()) as usize;
                let pts: Vec<J> = (0..=n)
                    .map(|i| {
                        let q = a0 + (a1 - a0) * i as f64 / n as f64;
                        jp(p([c[0] + r * q.cos(), c[1] + r * q.sin()]))
                    })
                    .collect();
                out.push(json!({ "t": "line", "pts": pts, "w": jnum(w), "g": 0 }));
            }
            "sym" => {
                let c = p(pt_num(get(pr, "at")));
                let rot = if truthy(get(pr, "rot")) { num(get(pr, "rot")) } else { 0.0 };
                let (ca, sa) = (rot.cos(), rot.sin());
                // MW.1687: a tick of the project's size
                let z = if truthy(get(pr, "tan")) { o.ends.size } else { 1.0 };
                let mut pts: Vec<P2> = arr(get(pr, "off"))
                    .iter()
                    .map(|d| pt_num(Some(d)))
                    .map(|[dx, dy]| [c[0] + (dx * ca - dy * sa) * z, c[1] + (dx * sa + dy * ca) * z])
                    .collect();
                if truthy(get(pr, "closed"))
                    && let Some(f) = pts.first().copied()
                {
                    pts.push(f);
                }
                if truthy(get(pr, "fill")) {
                    let poly: Vec<J> = pts.iter().take(pts.len().saturating_sub(1)).map(|q| jp(*q)).collect();
                    out.push(json!({ "t": "fill", "polys": [poly], "g": 0 }));
                } else {
                    out.push(json!({ "t": "line", "pts": pts.iter().map(|q| jp(*q)).collect::<Vec<_>>(), "w": jnum(w), "g": 0 }));
                }
            }
            "text" => {
                let c = p(pt_num(get(pr, "at")));
                let rot = if truthy(get(pr, "rot")) { num(get(pr, "rot")) } else { 0.0 };
                let (ca, sa) = (rot.cos(), rot.sin());
                let dx = if truthy(get(pr, "dx")) { num(get(pr, "dx")) } else { 0.0 };
                let kind = sval(get(pr, "kind"));
                let dy = (if truthy(get(pr, "dy")) { num(get(pr, "dy")) } else { 0.0 })
                    - if truthy(get(pr, "mid")) { anno_mm(&kind) / 2.0 } else { 0.0 };
                let k = if truthy(get(pr, "k")) { num(get(pr, "k")) } else { 1.0 };
                let align = if truthy(get(pr, "align")) { get(pr, "align").cloned().unwrap_or(J::Null) } else { jstr("center") };
                out.push(json!({ "t": "text", "s": get(pr, "s"), "x": jnum(c[0] + dx * ca - dy * sa), "y": jnum(c[1] + dx * sa + dy * ca), "size": jnum(anno_pt(&kind) * k), "rot": jnum(rot), "align": align, "bold": truthy(get(pr, "bold")) }));
            }
            _ => {}
        }
    }
    out
}
/// `annoCurves(g, ratio)`: the primitives as lines in plan mm for the IFC curves.
pub fn anno_curves(g: &J) -> Vec<Vec<P2>> {
    anno_curves_at(g, 50.0)
}
/// `annoCurves(g, ratio)`: the primitives as lines in plan mm for the IFC curves, the paper-sized marks (a symbol or tag head) at `ratio`.
pub fn anno_curves_at(g: &J, ratio: f64) -> Vec<Vec<P2>> {
    anno_curves_with(g, ratio, &crate::dim_ends::DEFAULT_ENDS)
}
/// `annoCurves` with the project's dimension ends in force (an angle dimension's arrow or dot is drawn with them).
pub fn anno_curves_with(g: &J, ratio: f64, ends: &crate::dim_ends::Ends) -> Vec<Vec<P2>> {
    let mut out: Vec<Vec<P2>> = Vec::new();
    for d in arr(get(g, "dims")) {
        let (a, b) = (pt_num(get(d, "a")), pt_num(get(d, "b")));
        let l = len(sub(b, a));
        if l < 0.5 {
            continue;
        }
        let u = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
        let n = [-u[1], u[0]];
        let off = nz(get(d, "off"));
        let pa = [a[0] + n[0] * off, a[1] + n[1] * off];
        let pb = [b[0] + n[0] * off, b[1] + n[1] * off];
        out.push(vec![pa, pb]);
        if truthy(get(d, "witnesses")) {
            let w = arr(get(d, "witnesses"));
            out.push(vec![pt_strict(w.first()), pa]);
            out.push(vec![pt_strict(w.get(1)), pb]);
        }
    }
    let flat: Vec<J> = arr(get(g, "prims")).iter().filter(|p| !is_str(get(p, "t"), "paper")).cloned().collect();
    let flat_opts = ItemOpts { paper: None, ends: ends.clone() };
    for it in anno_items_with(&flat, &|q| q, &flat_opts) {
        if is_str(get(&it, "t"), "line") && arr(get(&it, "pts")).len() > 1 {
            out.push(arr(get(&it, "pts")).iter().map(|q| pt_strict(Some(q))).collect());
        }
    }
    // MW.748: a symbol's (or tag head's) paper drawing in the file, sized for the curves' scale
    let paper: Vec<J> = arr(get(g, "prims")).iter().filter(|p| is_str(get(p, "t"), "paper")).cloned().collect();
    let o = ItemOpts { paper: Some(ratio), ends: ends.clone() };
    for it in anno_items_with(&paper, &|q| q, &o) {
        if is_str(get(&it, "t"), "line") && arr(get(&it, "pts")).len() > 1 {
            out.push(arr(get(&it, "pts")).iter().map(|q| pt_strict(Some(q))).collect());
        }
    }
    out.retain(|l| l.iter().all(|q| fin(q[0]) && fin(q[1])));
    out
}

// ------------------------------------------------------------------------------------------------ writing
/// `cleanRef(r)`; Err is the JS TypeError of a malformed ref.
pub fn clean_ref(r: &J) -> Result<J, String> {
    if !r.is_object() {
        return Err("TypeError".into());
    }
    let k = get(r, "k");
    let mut o = Map::new();
    if let Some(k) = k {
        o.insert("k".to_string(), k.clone());
    }
    let ks = s_of(k);
    let list = |v: Option<&J>, f: &dyn Fn(f64) -> f64| -> Result<J, String> {
        match v {
            Some(J::Array(a)) => Ok(J::Array(a.iter().map(|x| jnum(f(num(Some(x))))).collect())),
            _ => Err("TypeError".into()),
        }
    };
    let cp = |o: &mut Map<String, J>, key: &str, src: &str| {
        if let Some(v) = get(r, src) {
            o.insert(key.to_string(), v.clone());
        }
    };
    match ks {
        "p" => {
            o.insert("p".to_string(), list(get(r, "p"), &|v| r_to(v, 1000.0))?);
        }
        "w" => {
            cp(&mut o, "wall", "wall");
            cp(&mut o, "reference", "reference");
            o.insert("station".to_string(), jnum(r_to(num(get(r, "station")), 1e6)));
        }
        "o" => {
            cp(&mut o, "open", "open");
            cp(&mut o, "edge", "edge");
            cp(&mut o, "reference", "reference");
        }
        "c" => {
            cp(&mut o, "col", "col");
            cp(&mut o, "at", "at");
        }
        "m" => {
            o.insert("el".to_string(), jstr(&sstr_of(get(r, "el"))));
        }
        "s" => {
            o.insert("el".to_string(), jstr(&sstr_of(get(r, "el"))));
            cp(&mut o, "step", "step");
        }
        "g" => {
            cp(&mut o, "grid", "grid");
            o.insert("s".to_string(), jnum(r_to(num(get(r, "s")), 1e6)));
        }
        "x" => match get(r, "grids") {
            Some(J::Array(a)) => {
                o.insert("grids".to_string(), J::Array(a.clone()));
            }
            _ => return Err("TypeError".into()),
        },
        _ => {}
    }
    if pt_of(get(r, "c")).is_some() {
        o.insert("c".to_string(), list(get(r, "c"), &r2)?);
    }
    Ok(J::Object(o))
}
fn sstr_of(v: Option<&J>) -> String {
    crate::jsv::sstr(v)
}
/// `cleanSpec(input)`: Err is the words key (`annos.err.invalid`) or `TypeError` for an input the JS throws on.
pub fn clean_spec(input: &J) -> Result<J, String> {
    if !input.is_object() {
        return Err("TypeError".into());
    }
    let kind = s_of(get(input, "kind"));
    let mut s = mk(vec![("version", json!(1))]);
    if let Some(k) = get(input, "kind") {
        s.insert("kind".to_string(), k.clone());
    }
    if let Some(v) = get(input, "view") {
        s.insert("view".to_string(), v.clone());
    }
    let refs = |v: Option<&J>| -> Result<J, String> {
        match v {
            Some(J::Array(a)) => Ok(J::Array(a.iter().map(clean_ref).collect::<Result<Vec<_>, _>>()?)),
            _ => Err("TypeError".into()),
        }
    };
    let axis = || -> J { if truthy(get(input, "axis")) { get(input, "axis").cloned().unwrap_or(J::Null) } else { jstr("aligned") } };
    let ins = |s: &mut Map<String, J>, k: &str, v: J| {
        s.insert(k.to_string(), v);
    };
    if kind == "dim" || kind == "chain" {
        ins(&mut s, "refs", refs(get(input, "refs"))?);
        ins(&mut s, "axis", axis());
        ins(&mut s, "offset", jnum(nz(get(input, "offset"))));
        if kind == "chain" {
            ins(&mut s, "overall", J::Bool(truthy(get(input, "overall"))));
        }
        if is_str(s.get("axis"), "aligned") && get(input, "along").is_some_and(J::is_array) {
            ins(&mut s, "along", refs(get(input, "along"))?);
        }
    }
    if kind == "angle" {
        ins(&mut s, "mode", get(input, "mode").cloned().unwrap_or(J::Null));
        ins(&mut s, "r", jnum(num(get(input, "r"))));
        if is_str(get(input, "mode"), "walls") {
            let w = get(input, "walls").and_then(J::as_array).ok_or("TypeError")?;
            ins(&mut s, "walls", J::Array(w.clone()));
            let sg = get(input, "signs").and_then(J::as_array).ok_or("TypeError")?;
            ins(&mut s, "signs", J::Array(sg.iter().map(|v| jnum(if num(Some(v)) < 0.0 { -1.0 } else { 1.0 })).collect()));
        } else {
            ins(&mut s, "refs", refs(get(input, "refs"))?);
        }
    }
    if kind == "spot" {
        ins(&mut s, "ref", clean_ref(get(input, "ref").ok_or("TypeError")?)?);
        ins(&mut s, "z", jnum(nz(get(input, "z"))));
        ins(&mut s, "rel", J::Bool(truthy(get(input, "rel"))));
        ins(&mut s, "prefix", jstr(&if truthy(get(input, "prefix")) { sval(get(input, "prefix")) } else { String::new() }));
        ins(&mut s, "suffix", jstr(&if truthy(get(input, "suffix")) { sval(get(input, "suffix")) } else { String::new() }));
        ins(&mut s, "side", json!(if seq(get(input, "side"), Some(&json!(-1))) { -1 } else { 1 }));
    }
    let round_pt = |v: Option<&J>| -> Result<J, String> {
        match v {
            Some(J::Array(a)) => Ok(J::Array(a.iter().map(|x| jnum(r2(num(Some(x))))).collect())),
            _ => Err("TypeError".into()),
        }
    };
    if kind == "text" {
        ins(&mut s, "p", round_pt(get(input, "p"))?);
        ins(&mut s, "text", jstr(&crate::jsv::sstr(get(input, "text"))));
        ins(&mut s, "rot", jnum(nz(get(input, "rot"))));
        if truthy(get(input, "ref")) {
            ins(&mut s, "ref", clean_ref(get(input, "ref").ok_or("TypeError")?)?);
        }
        if get(input, "frame").and_then(J::as_str).is_some_and(|f| TAG_SHAPES.contains(&f)) {
            ins(&mut s, "frame", get(input, "frame").cloned().unwrap_or(J::Null));
        }
    }
    if kind == "symbol" {
        ins(&mut s, "p", round_pt(get(input, "p"))?);
        ins(&mut s, "rot", jnum((((nz(get(input, "rot"))) % 360.0) + 360.0) % 360.0));
        ins(&mut s, "family", jstr(&crate::jsv::sstr(get(input, "family"))));
        let raw = sval(get(input, "text"));
        let cleaned: String = raw.chars().map(|c| if (c as u32) < 0x20 || c as u32 == 0x7f { ' ' } else { c }).collect();
        let words = slice16(trim(&cleaned), SYMBOL_TEXT_MAX);
        if !words.is_empty() {
            ins(&mut s, "text", jstr(&words));
        }
    }
    if kind == "mark" {
        ins(&mut s, "of", get(input, "of").cloned().unwrap_or(J::Null));
        ins(&mut s, "ref", clean_ref(get(input, "ref").ok_or("TypeError")?)?);
        let src = sval(get(input, "src"));
        ins(
            &mut s,
            "src",
            jstr(if MARK_SRC.contains(&src.as_str()) && get(input, "src").is_some_and(J::is_string) { &src } else { "mark" }),
        );
        let shape = get(input, "shape").and_then(J::as_str).filter(|x| MARK_SHAPES.contains(x)).unwrap_or("circle");
        ins(&mut s, "shape", jstr(shape));
        let off = if truthy(get(input, "offset")) { get(input, "offset") } else { None };
        let offv = match off {
            Some(J::Array(a)) => J::Array(a.iter().map(|x| jnum(r2(num(Some(x))))).collect()),
            Some(_) => return Err("TypeError".into()),
            None => json!([0, 0]),
        };
        ins(&mut s, "offset", offv);
        ins(&mut s, "leader", J::Bool(truthy(get(input, "leader"))));
        if truthy(get(input, "text")) {
            ins(&mut s, "text", jstr(&slice16(&sval(get(input, "text")), 80)));
        }
        if is_str(get(input, "of"), "step") {
            ins(&mut s, "going", J::Bool(truthy(get(input, "going"))));
            ins(&mut s, "rise", J::Bool(truthy(get(input, "rise"))));
            let at = if truthy(get(input, "at")) { get(input, "at") } else { None };
            let atv = match at {
                Some(J::Array(a)) => J::Array(a.iter().map(|x| jnum(r2(num(Some(x))))).collect()),
                Some(_) => return Err("TypeError".into()),
                None => json!([]),
            };
            ins(&mut s, "at", atv);
        }
    }
    let size = num(get(input, "size"));
    if kind == "text" && size > 0.0 && (size - 1.0).abs() > 1e-6 {
        ins(&mut s, "size", jnum(js::min(20.0, js::max(0.1, r_to(size, 1e4)))));
    }
    if ["dim", "chain", "spot"].contains(&kind) && get(input, "units").and_then(J::as_str).is_some_and(|u| UNITS.contains(&u)) {
        ins(&mut s, "units", get(input, "units").cloned().unwrap_or(J::Null));
    }
    let out = J::Object(s);
    if !valid_spec(&out) {
        return Err("annos.err.invalid".into());
    }
    Ok(out)
}
