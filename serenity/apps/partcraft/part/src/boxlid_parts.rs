//! The parts of Box and lid that are numbers and words (0.17.0): boxlid-closures.js (snap, slide, slide-over, seal, latch, stack),
//! boxlid-cells.js (compartments and separate lids), boxlid-lids.js (magnets, label, hinge, doors), boxlid-screw.js's numbers (screw-in
//! lid, finger notches), boxlid-caps.js's numbers (screw-on and bayonet caps) and the English of boxlid-click-words.js and
//! boxlid-doors-words.js. The solids they size are built by the meshes (boxlid-mesh.js, boxlid-lids-mesh.js, the screw and cap solids), which
//! need the Manifold kernel and are not here. Features are `serde_json` values as in the rest of the crate; a refusal is the key and its values.

use crate::hardware::Problem;
use crate::{js, jv};
use serde_json::Value;

const EPS: f64 = 1e-9;
pub(crate) fn pb(key: &'static str) -> Problem {
    Problem { key, vars: Vec::new() }
}
pub(crate) fn pv(key: &'static str, vars: Vec<(&'static str, Value)>) -> Problem {
    Problem { key, vars }
}
pub(crate) fn x(v: f64) -> Value {
    jv::num(v)
}
pub(crate) fn n(f: &Value, k: &str) -> f64 {
    jv::n(f, k)
}
/// `f[k] ?? d`.
pub(crate) fn nn(f: &Value, k: &str, d: f64) -> f64 {
    if jv::nullish(f.get(k)) { d } else { jv::n(f, k) }
}
/// `!!f[k]`.
pub(crate) fn is(f: &Value, k: &str) -> bool {
    jv::truthy(f.get(k))
}
/// `f[k] !== undefined`.
pub(crate) fn defined(f: &Value, k: &str) -> bool {
    f.get(k).is_some()
}
fn st<'a>(f: &'a Value, k: &str) -> &'a str {
    jv::s(f, k)
}
/// `+v.toPrecision(4)`.
pub(crate) fn r4(v: f64) -> f64 {
    js::prec_num(v, 4)
}
/// `+v.toPrecision(6)`.
pub(crate) fn r6(v: f64) -> f64 {
    js::prec_num(v, 6)
}
/// `(f.mounts || []).length`: an array's length or a string's (UTF-16 units); anything else has none (`undefined`).
pub fn mounts_len(f: &Value) -> f64 {
    match f.get("mounts") {
        Some(Value::Array(a)) => a.len() as f64,
        Some(Value::String(t)) if !t.is_empty() => js::len16(t) as f64,
        None | Some(Value::Null) | Some(Value::Bool(false)) => 0.0,
        Some(Value::String(_)) => 0.0,
        _ => f64::NAN,
    }
}
/// `v | 0`.
pub fn or0(v: f64) -> i64 {
    if v.is_finite() { i64::from((v.trunc() % 4_294_967_296.0) as i64 as i32) } else { 0 }
}
fn jmin(a: f64, b: f64) -> f64 {
    js::min(a, b)
}
fn jmax(a: f64, b: f64) -> f64 {
    js::max(a, b)
}
fn minv(it: impl Iterator<Item = f64>) -> f64 {
    it.fold(f64::INFINITY, jmin)
}
fn merged(defaults: &[(&str, Value)], f: &Value) -> Value {
    let mut o = jv::obj(defaults.iter().map(|(k, v)| (*k, v.clone())).collect());
    for (k, _) in defaults {
        if let Some(v) = f.get(*k) {
            jv::set(&mut o, k, v.clone());
        }
    }
    o
}
fn fnum(v: f64) -> Value {
    x(v)
}
fn is_num_in(v: Option<&Value>, lo: f64, hi: f64) -> bool {
    v.is_none() || jv::finite(v).is_some_and(|q| q >= lo && q <= hi)
}
fn is_bool_or_undef(v: Option<&Value>) -> bool {
    v.is_none() || matches!(v, Some(Value::Bool(_)))
}

// ---------------------------------------------------------------------------------------------------------------- boxlid-closures.js

pub const SNAP_KEYS: [&str; 3] = ["bead", "skirtWall", "allow"];
pub const SLIDE_KEYS: [&str; 3] = ["groove", "click", "clickEach"];
pub const SLIDEOVER_KEYS: [&str; 2] = ["groove", "skirtWall"];
pub const CORD_KEYS: [&str; 3] = ["cord", "squeeze", "fill"];
pub const RING_KEYS: [&str; 4] = ["grooveW", "grooveD", "gasketH", "gasketPlay"];
/// `SEAL_KEYS`.
pub const SEAL_KEYS: [&str; 8] = ["cord", "squeeze", "fill", "sealKind", "grooveW", "grooveD", "gasketH", "gasketPlay"];
pub const LATCH_KEYS: [&str; 7] = ["latchSides", "latchCount", "latchWidth", "latchLength", "latchThick", "latchCatch", "latchAllow"];
pub const STACK_KEYS: [&str; 2] = ["stackDepth", "stackGap"];
pub const SEAL_STYLES: [&str; 4] = ["plug", "both", "snap", "screw"];
pub const LATCH_STYLES: [&str; 3] = ["plug", "cap", "flat"];
pub const LATCH_SIDES: [&str; 2] = ["long", "short"];
pub const OVER_WALL: f64 = 0.8;
pub const OVER_RIM: f64 = 1.5;
pub const OVER_BELOW: f64 = 1.0;
pub const RING_LEAST_W: f64 = 0.8;
pub const RING_LEAST_H: f64 = 0.6;
pub const RING_MOST_SQUEEZE: f64 = 0.4;
pub const LEAST_WALL: f64 = 0.6;
pub const STACK_RIM: f64 = 1.2;
pub const LATCH_SLIT: f64 = 1.0;
pub const LATCH_WALL: f64 = 1.0;
pub const STATION_GAP: f64 = 0.4;
pub const STATION_EDGE: f64 = 0.5;

/// `snapOf(f)`.
pub fn snap_of(f: &Value) -> Value {
    merged(&[("bead", x(0.6)), ("skirtWall", x(1.2)), ("allow", x(0.0))], f)
}
/// `slideOf(f)`.
pub fn slide_of(f: &Value) -> Value {
    merged(&[("groove", x(1.0)), ("click", Value::Bool(false)), ("clickEach", Value::Bool(false))], f)
}
/// `slideOverOf(f)`.
pub fn slide_over_of(f: &Value) -> Value {
    merged(&[("groove", x(1.0)), ("skirtWall", x(1.2))], f)
}
/// `sealOf(f)`.
pub fn seal_of(f: &Value) -> Value {
    merged(&[("cord", x(2.0)), ("squeeze", x(20.0)), ("fill", x(80.0))], f)
}
/// `ringOf(f)`.
pub fn ring_of(f: &Value) -> Value {
    merged(&[("grooveW", x(3.0)), ("grooveD", x(2.0)), ("gasketH", x(2.6)), ("gasketPlay", x(0.15))], f)
}
/// `isGasket(f)`: a printed ring seal.
pub fn is_gasket(f: &Value) -> bool {
    is(f, "seal") && jv::is_str(f.get("sealKind"), "ring")
}
/// `sealDepth(f)`.
pub fn seal_depth(f: &Value) -> f64 {
    if is_gasket(f) { n(&ring_of(f), "grooveD") } else { n(&gland_of(f), "depth") }
}
/// `latchOf(f)`.
pub fn latch_of(f: &Value) -> Value {
    merged(
        &[
            ("latchSides", Value::String("long".into())),
            ("latchCount", x(2.0)),
            ("latchWidth", x(10.0)),
            ("latchLength", x(12.0)),
            ("latchThick", x(1.2)),
            ("latchCatch", x(0.8)),
            ("latchAllow", x(0.0)),
        ],
        f,
    )
}
/// `stackOf(f)`.
pub fn stack_of(f: &Value) -> Value {
    merged(&[("stackDepth", x(2.0)), ("stackGap", x(0.2))], f)
}

/// `closureFieldsOk(f)`.
pub fn closure_fields_ok(f: &Value) -> bool {
    let num = |k: &str, lo: f64, hi: f64| is_num_in(f.get(k), lo, hi);
    let b = |k: &str| is_bool_or_undef(f.get(k));
    num("bead", 1e-6, 1e4)
        && num("skirtWall", 1e-6, 1e4)
        && num("allow", 0.0, 100.0)
        && num("groove", 1e-6, 1e4)
        && b("click")
        && b("clickEach")
        && b("seal")
        && num("cord", 0.1, 100.0)
        && num("squeeze", 5.0, 40.0)
        && num("fill", 40.0, 95.0)
        && (!defined(f, "sealKind") || jv::is_str(f.get("sealKind"), "ring"))
        && num("grooveW", 0.1, 100.0)
        && num("grooveD", 0.1, 100.0)
        && num("gasketH", 0.1, 100.0)
        && num("gasketPlay", 0.0, 0.5)
        && b("latch")
        && (!defined(f, "latchSides") || LATCH_SIDES.iter().any(|s| jv::is_str(f.get("latchSides"), s)))
        && (!defined(f, "latchCount") || n(f, "latchCount") == 1.0 || n(f, "latchCount") == 2.0)
        && num("latchWidth", 1.0, 1e4)
        && num("latchLength", 1e-6, 1e4)
        && num("latchThick", 0.4, 100.0)
        && num("latchCatch", 1e-6, 100.0)
        && num("latchAllow", 0.0, 100.0)
        && b("stack")
        && num("stackDepth", 0.4, 100.0)
        && num("stackGap", 0.0, 5.0)
}

/// `latchFacts(f)`: where the latches sit and how far a hook bends.
pub fn latch_facts(f: &Value) -> Value {
    let l = latch_of(f);
    let long_axis = if n(f, "length") >= n(f, "width") { "y" } else { "x" };
    let axis = if jv::is_str(l.get("latchSides"), "long") {
        long_axis
    } else if long_axis == "y" {
        "x"
    } else {
        "y"
    };
    let half = (if axis == "y" { n(f, "width") } else { n(f, "length") }) / 2.0;
    let straight = (if axis == "y" { n(f, "length") } else { n(f, "width") }) - 2.0 * n(f, "radius");
    let p = n(&l, "latchCatch");
    let deflection = p - n(f, "clearance");
    let length = n(&l, "latchLength") - 1.5 * p;
    let strain = 100.0 * 1.5 * n(&l, "latchThick") * deflection / (length * length);
    let sides = if n(&l, "latchCount") == 1.0 { vec![x(-1.0)] } else { vec![x(1.0), x(-1.0)] };
    let allow = n(&l, "latchAllow");
    jv::obj(vec![
        ("axis", axis.into()),
        ("sides", Value::Array(sides)),
        ("half", x(half)),
        ("straight", x(straight)),
        ("catch", x(p)),
        ("width", l["latchWidth"].clone()),
        ("thick", l["latchThick"].clone()),
        ("reach", l["latchLength"].clone()),
        ("deflection", x(deflection)),
        ("length", x(length)),
        ("strain", x(strain)),
        ("allow", l["latchAllow"].clone()),
        ("over", Value::Bool(allow > 0.0 && strain > allow)),
    ])
}

/// `extrasProblem(f)`: the latches or the stacking rim cannot be made.
pub fn extras_problem(f: &Value) -> Option<Problem> {
    let style = st(f, "style");
    if is(f, "latch") {
        if !LATCH_STYLES.contains(&style) {
            return Some(pb("boxlid.err.latch_style"));
        }
        if (n(f, "length") - n(f, "width")).abs() < 1e-9 * jmax(1.0, n(f, "length")) && n(f, "radius") >= n(f, "length") / 2.0 - 1e-9 {
            return Some(pb("boxlid.err.latch_round"));
        }
        let fa = latch_facts(f);
        let p = n(&fa, "catch");
        if n(&fa, "straight") < n(&fa, "width") + 2.0 * LATCH_SLIT - EPS {
            return Some(pv("boxlid.err.latch_side", vec![("max", x(r4(jmax(n(&fa, "straight") - 2.0 * LATCH_SLIT, 0.0))))]));
        }
        if !(p > n(f, "clearance") + EPS) {
            return Some(pv("boxlid.err.latch_no_catch", vec![("min", x(r4(n(f, "clearance"))))]));
        }
        if n(f, "wall") < jmax(LATCH_WALL, p) - EPS {
            return Some(pv("boxlid.err.latch_wall", vec![("min", x(r4(jmax(LATCH_WALL, p))))]));
        }
        if n(&fa, "reach") < 5.0 * p + 0.5 - EPS {
            return Some(pv("boxlid.err.latch_short", vec![("min", x(r4(5.0 * p + 0.5)))]));
        }
        if n(&fa, "reach") > n(f, "height") - 1.0 + EPS {
            return Some(pv("boxlid.err.latch_low", vec![("min", x(r4(n(&fa, "reach") + 1.0)))]));
        }
        if jv::is_true(fa.get("over")) {
            return Some(pv(
                "boxlid.err.latch_strain",
                vec![("strain", x(js::fixed_num(n(&fa, "strain"), 2))), ("allow", fa["allow"].clone())],
            ));
        }
    }
    if is(f, "stack") {
        if style == "slide" || style == "slideover" {
            return Some(pb("boxlid.err.stack_slide"));
        }
        let s = stack_of(f);
        let inset = STACK_RIM + n(&s, "stackGap");
        let sd = n(&s, "stackDepth");
        if sd > n(f, "height") / 2.0 + EPS {
            return Some(pv("boxlid.err.stack_deep", vec![("max", x(r4(n(f, "height") / 2.0)))]));
        }
        if jmin(n(f, "length"), n(f, "width")) <= 2.0 * inset + 1.0 {
            return Some(pv("boxlid.err.stack_small", vec![("min", x(r4(2.0 * inset + 1.0)))]));
        }
        if sd > n(f, "floor") - LEAST_WALL + EPS && n(f, "wall") - inset < LEAST_WALL - EPS {
            return Some(pv("boxlid.err.stack_floor", vec![("floor", x(r4(sd + LEAST_WALL))), ("wall", x(r4(inset + LEAST_WALL)))]));
        }
    }
    None
}

/// `snapFacts(f)`.
pub fn snap_facts(f: &Value) -> Value {
    let s = snap_of(f);
    let b = n(&s, "bead");
    let length = n(f, "depth") - 1.5 * b;
    let deflection = b - n(f, "clearance");
    let strain = 100.0 * 1.5 * n(&s, "skirtWall") * deflection / (length * length);
    let allow = n(&s, "allow");
    jv::obj(vec![
        ("length", x(length)),
        ("from", x(n(f, "depth") - 3.0 * b)),
        ("to", f.get("depth").cloned().unwrap_or(Value::Null)),
        ("deflection", x(deflection)),
        ("strain", x(strain)),
        ("over", Value::Bool(allow > 0.0 && strain > allow)),
        ("bead", x(b)),
        ("skirtWall", s["skirtWall"].clone()),
        ("allow", s["allow"].clone()),
    ])
}

/// `slideFacts(f)`.
pub fn slide_facts(f: &Value) -> Value {
    let g = n(&slide_of(f), "groove");
    let (c, t) = (n(f, "clearance"), n(f, "thick"));
    let in_w = n(f, "width") - 2.0 * n(f, "wall");
    let channel = t + 2.0 * c;
    let lip = t;
    let sill = n(f, "height") - lip - channel;
    jv::obj(vec![
        ("groove", x(g)),
        ("channel", x(channel)),
        ("lip", x(lip)),
        ("sill", x(sill)),
        ("plate", Value::Array(vec![x(n(f, "length") - n(f, "wall") - c), x(in_w + 2.0 * (g - c))])),
        ("bump", x(2.0 * c + 0.3)),
    ])
}

/// `clickStations(f)`: a click at every divider.
pub fn click_stations(f: &Value) -> Value {
    let fa = slide_facts(f);
    let c = n(f, "clearance");
    let h = n(&fa, "bump");
    let half = h + c;
    let cells = cells_of(f);
    let corner = jmax(n(f, "wall"), n(f, "radius"));
    let end = n(f, "length") / 2.0 - n(f, "wall") - c;
    let ridge = n(f, "length") / 2.0 - corner - half - STATION_EDGE;
    let offset = end - ridge;
    let take = if cells.nl.is_finite() { jmax(cells.nl - 1.0, 0.0) } else { 0.0 } as usize;
    let mut across: Vec<f64> = divider_rects(f, 0.0).iter().take(take).map(|r| (r[0] + r[1]) / 2.0).collect();
    across.sort_by(|a, b| b.partial_cmp(a).unwrap_or(core::cmp::Ordering::Equal));
    let closing = -n(f, "length") / 2.0 + corner + 3.0 + half;
    let apart = 2.0 * half + STATION_GAP;
    let min_length = jmax(apart + c - cells.d / 2.0, apart + offset + corner + 3.0 + half - n(f, "wall") - cells.d / 2.0);
    let stations: Vec<Value> =
        across.iter().enumerate().map(|(i, d)| jv::obj(vec![("k", x(i as f64 + 1.0)), ("divider", x(*d)), ("x", x(d - offset))])).collect();
    jv::obj(vec![
        ("offset", x(offset)),
        ("ridge", x(ridge)),
        ("shut", x(ridge)),
        ("stations", Value::Array(stations)),
        ("closing", x(closing)),
        ("spacing", x(cells.il + cells.d)),
        ("minLength", x(min_length)),
    ])
}
/// `clickEachProblem(f)`.
pub fn click_each_problem(f: &Value) -> Option<Problem> {
    let cells = cells_of(f);
    let fa = slide_facts(f);
    if cells.nl < 2.0 {
        return Some(pb(if cells.nw > 1.0 { "boxlid.err.click_each_along" } else { "boxlid.err.click_each_none" }));
    }
    let (bump, c) = (n(&fa, "bump"), n(f, "clearance"));
    if n(f, "thick") - (bump - c) < LEAST_WALL - EPS {
        return Some(pv("boxlid.err.click_each_roof", vec![("min", x(r4(bump - c + LEAST_WALL))), ("wall", x(LEAST_WALL))]));
    }
    let s = click_stations(f);
    let ml = n(&s, "minLength");
    if cells.il < ml - 1e-9 {
        return Some(pv("boxlid.err.click_each_narrow", vec![("min", x(js::fixed_num((ml * 10.0 - 1e-6).ceil() / 10.0, 1)))]));
    }
    None
}

/// `slideOverFacts(f)`: the outside grooves and the rails in them.
pub fn slide_over_facts(f: &Value) -> Value {
    let s = slide_over_of(f);
    let g = n(&s, "groove");
    let c = n(f, "clearance");
    let flat = jmax(1.0, 2.0 * c + 0.6);
    let mouth = flat + 2.0 * g;
    let top = n(f, "height") - OVER_RIM;
    let foot = top - mouth;
    let (l, w) = (n(f, "length"), n(f, "width"));
    let sw = n(&s, "skirtWall");
    jv::obj(vec![
        ("groove", x(g)),
        ("skirtWall", x(sw)),
        ("play", x(c)),
        ("flat", x(flat)),
        ("mouth", x(mouth)),
        ("top", x(top)),
        ("foot", x(foot)),
        ("skirtFoot", x(foot - OVER_BELOW)),
        ("rail", x(g - c)),
        ("travel", x(l - n(f, "wall") - c)),
        ("plate", Value::Array(vec![x(l + c + sw), x(w + 2.0 * (c + sw))])),
        ("railArea", x(g * (mouth - 2.0 * core::f64::consts::SQRT_2 * c) - g * (g - 2.0 * c))),
    ])
}

/// `glandOf(f)`: the groove for the cord.
pub fn gland_of(f: &Value) -> Value {
    let s = seal_of(f);
    let (cord, squeeze, fill) = (n(&s, "cord"), n(&s, "squeeze"), n(&s, "fill"));
    let depth = cord * (1.0 - squeeze / 100.0);
    jv::obj(vec![
        ("cord", x(cord)),
        ("squeeze", x(squeeze)),
        ("fill", x(fill)),
        ("depth", x(depth)),
        ("width", x((core::f64::consts::PI * cord * cord / 4.0) / (fill / 100.0) / depth)),
    ])
}

/// The room a seal groove has (`room` of `sealDims`): `ring` for plug and both, `band` and `inner` for a rim. Not given = NaN.
#[derive(Clone, Copy, Debug)]
pub struct Room {
    pub ring: f64,
    pub band: f64,
    pub inner: f64,
}
impl Room {
    /// `{ ring }`.
    pub fn ring(ring: f64) -> Room {
        Room { ring, band: f64::NAN, inner: f64::NAN }
    }
    /// `{ band, inner }`.
    pub fn band(band: f64, inner: f64) -> Room {
        Room { ring: f64::NAN, band, inner }
    }
    fn inner0(&self) -> f64 {
        if self.inner.is_nan() || self.inner == 0.0 { 0.0 } else { self.inner }
    }
}

/// `sealDims(f, room)`: the seal groove for this lid, or why not.
pub fn seal_dims(f: &Value, room: &Room) -> Result<Value, Problem> {
    if is_gasket(f) {
        return gasket_dims(f, room);
    }
    let g = gland_of(f);
    let c = n(f, "clearance");
    let style = st(f, "style");
    let (depth, width) = (n(&g, "depth"), n(&g, "width"));
    let mut out = g.clone();
    if style == "plug" || style == "both" {
        let cut = depth - c;
        if !(cut > 0.05) {
            return Err(pb("boxlid.err.seal_small"));
        }
        if n(f, "depth") < width + 1.0 - EPS {
            return Err(pv("boxlid.err.seal_short", vec![("min", x(r4(width + 1.0)))]));
        }
        let left = room.ring - cut;
        if left < LEAST_WALL - EPS {
            return Err(pv("boxlid.err.seal_wall", vec![("min", x(LEAST_WALL)), ("need", x(r4(cut + LEAST_WALL)))]));
        }
        jv::set(&mut out, "where", "plug".into());
        jv::set(&mut out, "cut", x(cut));
        jv::set(&mut out, "left", x(left));
        return Ok(out);
    }
    let left = (room.band - width) / 2.0;
    if left < LEAST_WALL - EPS {
        return Err(pv("boxlid.err.seal_rim", vec![("min", x(LEAST_WALL)), ("need", x(r4(width + 2.0 * LEAST_WALL + room.inner0())))]));
    }
    jv::set(&mut out, "where", "rim".into());
    jv::set(&mut out, "cut", x(depth));
    jv::set(&mut out, "left", x(left));
    jv::set(&mut out, "mid", x(room.band / 2.0));
    Ok(out)
}

fn gasket_dims(f: &Value, room: &Room) -> Result<Value, Problem> {
    let o = ring_of(f);
    let c = n(f, "clearance");
    let style = st(f, "style");
    let plug = style == "plug" || style == "both";
    let (width, depth, h) = (n(&o, "grooveW"), n(&o, "grooveD"), n(&o, "gasketH"));
    let play = n(&o, "gasketPlay");
    let w = width - 2.0 * play;
    let squeezed = if plug { !(h > depth + c + EPS) } else { !(h > depth + EPS) };
    if squeezed {
        return Err(pv(
            if plug { "boxlid.err.ring_squeeze_plug" } else { "boxlid.err.ring_squeeze" },
            vec![("min", x(r4(if plug { depth + c } else { depth })))],
        ));
    }
    if h - depth > RING_MOST_SQUEEZE * h + EPS {
        return Err(pv("boxlid.err.ring_tall", vec![("max", x(r4(depth / (1.0 - RING_MOST_SQUEEZE))))]));
    }
    if w < RING_LEAST_W - EPS || h < RING_LEAST_H - EPS {
        return Err(pv(
            "boxlid.err.ring_section",
            vec![("w", x(RING_LEAST_W)), ("h", x(RING_LEAST_H)), ("groove", x(r4(RING_LEAST_W + 2.0 * play)))],
        ));
    }
    let mut out = jv::obj(vec![
        ("kind", "ring".into()),
        ("width", x(width)),
        ("depth", x(depth)),
        ("gasket", jv::obj(vec![("w", x(w)), ("h", x(h)), ("play", x(play))])),
    ]);
    if plug {
        if n(f, "depth") < width + 1.0 - EPS {
            return Err(pv("boxlid.err.seal_short", vec![("min", x(r4(width + 1.0)))]));
        }
        let left = room.ring - depth;
        if left < LEAST_WALL - EPS {
            return Err(pv("boxlid.err.ring_wall", vec![("min", x(LEAST_WALL)), ("need", x(r4(depth + LEAST_WALL)))]));
        }
        jv::set(&mut out, "where", "plug".into());
        jv::set(&mut out, "cut", x(depth));
        jv::set(&mut out, "left", x(left));
        return Ok(out);
    }
    let left = (room.band - width) / 2.0;
    if left < LEAST_WALL - EPS {
        return Err(pv("boxlid.err.ring_rim", vec![("min", x(LEAST_WALL)), ("need", x(r4(width + 2.0 * LEAST_WALL + room.inner0())))]));
    }
    if !jv::is_str(f.get("mode"), "opening") && depth > n(f, "height") - n(f, "floor") + EPS {
        return Err(pv("boxlid.err.ring_deep", vec![("max", x(r4(n(f, "height") - n(f, "floor"))))]));
    }
    jv::set(&mut out, "where", "rim".into());
    jv::set(&mut out, "cut", x(depth));
    jv::set(&mut out, "left", x(left));
    jv::set(&mut out, "mid", x(room.band / 2.0));
    Ok(out)
}

/// `ringEdges(d)`: the printed ring's two edges in the flat, as offsets from the outline it follows.
pub fn ring_edges(d: &Value) -> [f64; 2] {
    let gasket = d.get("gasket").cloned().unwrap_or(Value::Null);
    if jv::is_str(d.get("where"), "plug") {
        [-n(d, "cut"), n(&gasket, "h") - n(d, "cut")]
    } else {
        [-(n(d, "mid") + n(&gasket, "w") / 2.0), -(n(d, "mid") - n(&gasket, "w") / 2.0)]
    }
}
/// `ringRise(d)`: how high the ring lies on the plate.
pub fn ring_rise(d: &Value) -> f64 {
    let gasket = d.get("gasket").cloned().unwrap_or(Value::Null);
    if jv::is_str(d.get("where"), "plug") { n(&gasket, "w") } else { n(&gasket, "h") }
}

/// `closureProblem(f)`: a snap or slide lid typed in sizes cannot be made.
pub fn closure_problem(f: &Value) -> Option<Problem> {
    let style = st(f, "style");
    if is(f, "latch") && !LATCH_STYLES.contains(&style) {
        return Some(pb("boxlid.err.latch_style"));
    }
    if is(f, "stack") && (style == "slide" || style == "slideover") {
        return Some(pb("boxlid.err.stack_slide"));
    }
    let (c, w) = (n(f, "clearance"), n(f, "wall"));
    if style == "slideover" {
        let s = slide_over_of(f);
        let fa = slide_over_facts(f);
        let g = n(&s, "groove");
        if n(f, "radius") > 1e-9 {
            return Some(pb("boxlid.err.over_square"));
        }
        if or0(n(f, "posts")) > 0 {
            return Some(pb("boxlid.err.slide_posts"));
        }
        if w - g < OVER_WALL - EPS {
            return Some(pv("boxlid.err.over_wall", vec![("min", x(OVER_WALL)), ("max", x(r4(jmax(w - OVER_WALL, 0.0))))]));
        }
        if !(g - c >= 0.3 - EPS) {
            return Some(pv("boxlid.err.slide_fit", vec![("min", x(r4(c + 0.3)))]));
        }
        if n(&fa, "skirtFoot") < 0.5 - EPS {
            return Some(pv("boxlid.err.over_low", vec![("min", x(r4(n(&fa, "mouth") + OVER_RIM + OVER_BELOW + 0.5)))]));
        }
    }
    if style == "snap" {
        let s = snap_of(f);
        let bead = n(&s, "bead");
        if !(bead > c + EPS) {
            return Some(pv("boxlid.err.snap_no_catch", vec![("min", x(r4(c)))]));
        }
        if w - bead < LEAST_WALL - EPS {
            return Some(pv("boxlid.err.snap_wall", vec![("min", x(LEAST_WALL)), ("max", x(r4(jmax(w - LEAST_WALL, 0.0))))]));
        }
        if n(f, "depth") < 3.0 * bead + 0.5 - EPS {
            return Some(pv("boxlid.err.snap_short", vec![("min", x(r4(3.0 * bead + 0.5)))]));
        }
        if is(f, "seal") && n(f, "depth") - 3.0 * bead < seal_depth(f) + LEAST_WALL - EPS {
            return Some(pv("boxlid.err.snap_seal_close", vec![("min", x(r4(3.0 * bead + seal_depth(f) + LEAST_WALL)))]));
        }
    }
    if style == "slide" {
        let s = slide_of(f);
        let fa = slide_facts(f);
        let short = jmin(n(f, "length"), n(f, "width"));
        let g = n(&s, "groove");
        if 2.0 * n(f, "radius") >= short - 1e-6 {
            return Some(pb("boxlid.err.slide_round"));
        }
        if or0(n(f, "posts")) > 0 {
            return Some(pb("boxlid.err.slide_posts"));
        }
        if w - g < LEAST_WALL - EPS {
            return Some(pv("boxlid.err.slide_wall", vec![("min", x(LEAST_WALL)), ("max", x(r4(jmax(w - LEAST_WALL, 0.0))))]));
        }
        if !(g - c >= 0.3 - EPS) {
            return Some(pv("boxlid.err.slide_fit", vec![("min", x(r4(c + 0.3)))]));
        }
        if !(n(&fa, "sill") > n(f, "floor") + EPS) {
            return Some(pv("boxlid.err.slide_low", vec![("min", x(r4(n(f, "floor") + n(&fa, "lip") + n(&fa, "channel"))))]));
        }
        if is(&s, "click")
            && !(0.3 + c < n(f, "thick") - EPS && n(f, "length") > 2.0 * jmax(w, n(f, "radius")) + 3.0 + 4.0 * n(&fa, "bump") + w)
        {
            return Some(pb("boxlid.err.slide_click"));
        }
        if is(&s, "clickEach") {
            if let Some(e) = click_each_problem(f) {
                return Some(e);
            }
        }
    }
    extras_problem(f)
}

/// `offsetArea(L, W, r, d)`: area of the offset by d of a rounded rectangle.
pub fn offset_area(l: f64, w: f64, r: f64, d: f64) -> f64 {
    let rr = if r > 0.0 { jmax(r + d, 0.0) } else { 0.0 };
    (l + 2.0 * d) * (w + 2.0 * d) - (4.0 - core::f64::consts::PI) * rr * rr
}
/// `beadVolume(L, W, r, base, b)`: volume of the bead-shaped ring of a snap lid.
pub fn bead_volume(l: f64, w: f64, r: f64, base: f64, b: f64) -> f64 {
    let strip = |d: f64| offset_area(l, w, r, base) - offset_area(l, w, r, base - d);
    let ramp = (b / 6.0) * (strip(0.0) + 4.0 * strip(b / 2.0) + strip(b));
    2.0 * ramp + strip(b) * b
}

// ---------------------------------------------------------------------------------------------------------------- boxlid-cells.js

pub const BOXLID_LIDS: [&str; 4] = ["one", "each", "group", "doors"];
pub const CELL_KEYS: [&str; 6] = ["cellsL", "cellsW", "divider", "lids", "lidGroup", "doorGap"];
pub const DOOR_GAP_MIN: f64 = 0.2;
pub const DOOR_GAP_MAX: f64 = 3.0;
pub const CELLS_MAX: f64 = 12.0;
pub const LID_GAP: f64 = 0.3;
pub const LEAST_DIVIDER: f64 = 0.6;
pub const LEAST_ROW_GAP: f64 = 0.1;

/// `cellsOf(f)`: the compartment settings with their start values and the inside size of one compartment.
#[derive(Clone, Debug)]
pub struct Cells {
    pub nl: f64,
    pub nw: f64,
    pub d: f64,
    pub lids: String,
    pub gap: f64,
    pub group: f64,
    pub il: f64,
    pub iw: f64,
}
impl Cells {
    /// The object `cellsOf` returns.
    pub fn to_json(&self) -> Value {
        jv::obj(vec![
            ("nL", x(self.nl)),
            ("nW", x(self.nw)),
            ("d", x(self.d)),
            ("lids", self.lids.clone().into()),
            ("gap", x(self.gap)),
            ("group", x(self.group)),
            ("iL", x(self.il)),
            ("iW", x(self.iw)),
        ])
    }
}
/// `cellsOf(f)`.
pub fn cells_of(f: &Value) -> Cells {
    let (nl, nw) = (nn(f, "cellsL", 1.0), nn(f, "cellsW", 1.0));
    let d = nn(f, "divider", n(f, "wall"));
    let lids =
        if jv::nullish(f.get("lids")) { "one".to_string() } else { f.get("lids").and_then(Value::as_str).unwrap_or("\u{1}").to_string() };
    let gap = if lids == "doors" { nn(f, "doorGap", LID_GAP) } else { LID_GAP };
    let group = if lids == "group" { nn(f, "lidGroup", 2.0) } else { 1.0 };
    Cells {
        nl,
        nw,
        d,
        gap,
        group,
        il: (n(f, "length") - 2.0 * n(f, "wall") - (nl - 1.0) * d) / nl,
        iw: (n(f, "width") - 2.0 * n(f, "wall") - (nw - 1.0) * d) / nw,
        lids,
    }
}
/// `hasDividers(f)`.
pub fn has_dividers(f: &Value) -> bool {
    !jv::is_str(f.get("mode"), "opening") && (nn(f, "cellsL", 1.0) > 1.0 || nn(f, "cellsW", 1.0) > 1.0)
}
/// `separateLids(f)`.
pub fn separate_lids(f: &Value) -> bool {
    !jv::is_str(f.get("mode"), "opening") && !(jv::nullish(f.get("lids")) || jv::is_str(f.get("lids"), "one"))
}
/// `isDoors(f)`.
pub fn is_doors(f: &Value) -> bool {
    !jv::is_str(f.get("mode"), "opening") && jv::is_str(f.get("lids"), "doors")
}
fn span(i: f64, inner: f64, d: f64, outer: f64, wall: f64) -> [f64; 2] {
    let a = -outer / 2.0 + wall + i * (inner + d);
    [a, a + inner]
}
/// The most places `dividerRects` and `lidPieces` walk (a file's count is at most 12; a typed one that is far larger is refused anyway).
const WALK_MAX: usize = 10_000;
fn count_up(v: f64) -> usize {
    if v.is_finite() && v > 0.0 { (v.ceil() as usize).min(WALK_MAX) } else { 0 }
}
/// `dividerRects(f, over)`: the dividers as rectangles `[x0, x1, y0, y1]`, running `over` into the walls they join.
pub fn divider_rects(f: &Value, over: f64) -> Vec<[f64; 4]> {
    let c = cells_of(f);
    let hx = n(f, "length") / 2.0 - n(f, "wall") + over;
    let hy = n(f, "width") / 2.0 - n(f, "wall") + over;
    let mut out = Vec::new();
    for i in 0..count_up(c.nl - 1.0) {
        let xx = span(i as f64, c.il, c.d, n(f, "length"), n(f, "wall"))[1];
        out.push([xx, xx + c.d, -hy, hy]);
    }
    for j in 0..count_up(c.nw - 1.0) {
        let y = span(j as f64, c.iw, c.d, n(f, "width"), n(f, "wall"))[1];
        out.push([-hx, hx, y, y + c.d]);
    }
    out
}
/// One separate lid, seated: its footprint and the compartments it covers.
#[derive(Clone, Debug)]
pub struct LidPiece {
    pub foot: [f64; 4],
    pub cells: Vec<[f64; 4]>,
}
impl LidPiece {
    /// `{ foot, cells }`.
    pub fn to_json(&self) -> Value {
        jv::obj(vec![("foot", jv::nums(&self.foot)), ("cells", Value::Array(self.cells.iter().map(|c| jv::nums(c)).collect()))])
    }
}
/// `lidPieces(f)`: the separate lids, seated, in the order of the compartments (along the length first, then across the width).
pub fn lid_pieces(f: &Value) -> Vec<LidPiece> {
    if !separate_lids(f) {
        return Vec::new();
    }
    let c = cells_of(f);
    let step = if c.lids == "group" { c.group } else { 1.0 };
    if c.lids == "doors" {
        let (hx, hy) = (n(f, "length") / 2.0, n(f, "width") / 2.0);
        let (ix, iy) = (hx - n(f, "wall"), hy - n(f, "wall"));
        let g = c.gap / 2.0;
        return vec![
            LidPiece { foot: [-hx, hx, -hy, -g], cells: vec![[-ix, ix, -iy, -g]] },
            LidPiece { foot: [-hx, hx, g, hy], cells: vec![[-ix, ix, g, iy]] },
        ];
    }
    let mut out = Vec::new();
    if !(step > 0.0 && step.is_finite()) {
        return out;
    }
    let (len, wid, wall) = (n(f, "length"), n(f, "width"), n(f, "wall"));
    let mut i0 = 0.0;
    let mut guard = 0;
    while i0 < c.nl && guard < WALK_MAX {
        guard += 1;
        let i1 = jmin(i0 + step, c.nl) - 1.0;
        for j in 0..count_up(c.nw) {
            let jf = j as f64;
            let [ya, yb] = span(jf, c.iw, c.d, wid, wall);
            let mut cells = Vec::new();
            let mut i = i0;
            while i <= i1 && cells.len() < WALK_MAX {
                let [a, b] = span(i, c.il, c.d, len, wall);
                cells.push([a, b, ya, yb]);
                i += 1.0;
            }
            let (first, last) = (cells.first().copied().unwrap_or([f64::NAN; 4]), cells.last().copied().unwrap_or([f64::NAN; 4]));
            let foot = [
                if i0 == 0.0 { -len / 2.0 } else { first[0] - c.d / 2.0 + LID_GAP / 2.0 },
                if i1 == c.nl - 1.0 { len / 2.0 } else { last[1] + c.d / 2.0 - LID_GAP / 2.0 },
                if j == 0 { -wid / 2.0 } else { ya - c.d / 2.0 + LID_GAP / 2.0 },
                if jf == c.nw - 1.0 { wid / 2.0 } else { yb + c.d / 2.0 - LID_GAP / 2.0 },
            ];
            out.push(LidPiece { foot, cells });
        }
        i0 += step;
    }
    out
}

fn through_problem(f: &Value, posts: &[[f64; 2]]) -> Option<Problem> {
    let c = cells_of(f);
    let (hl, hw) = (n(f, "length") / 2.0 - n(f, "wall"), n(f, "width") / 2.0 - n(f, "wall"));
    let over = |a0: f64, a1: f64, b0: f64, b1: f64| jmin(a1, b1) - jmax(a0, b0) > 1e-9;
    let strips = divider_rects(f, 0.0);
    let nv = count_up(c.nl - 1.0).min(strips.len());
    let (vertical, across) = strips.split_at(nv);
    let hit = |x0: f64, x1: f64, y0: f64, y1: f64| {
        vertical.iter().any(|s| over(x0, x1, s[0], s[1])) || across.iter().any(|s| over(y0, y1, s[2], s[3]))
    };
    let mounts = jv::arr(f.get("mounts"));
    for (i, m) in mounts.iter().enumerate() {
        let (mx, my) = (jv::as_num(m.get(0)).unwrap_or(f64::NAN), jv::as_num(m.get(1)).unwrap_or(f64::NAN));
        let (xx, y, r) = (mx - hl, my - hw, n(f, "mountD") / 2.0);
        if hit(xx - r, xx + r, y - r, y + r) {
            return Some(pv("boxlid.err.divider_mount", vec![("n", x(i as f64 + 1.0))]));
        }
    }
    let r = n(f, "postD") / 2.0;
    for [px, py] in posts {
        let xs = if px.abs() < 1e-9 {
            [-r, r]
        } else if *px > 0.0 {
            [px - r, hl]
        } else {
            [-hl, px + r]
        };
        let ys = if py.abs() < 1e-9 {
            [-r, r]
        } else if *py > 0.0 {
            [py - r, hw]
        } else {
            [-hw, py + r]
        };
        if hit(xs[0], xs[1], ys[0], ys[1]) {
            return Some(pb("boxlid.err.divider_post"));
        }
    }
    None
}

/// `cellsProblem(f, posts)`: the compartments and lids cannot be made.
pub fn cells_problem(f: &Value, posts: &[[f64; 2]]) -> Option<Problem> {
    let c = cells_of(f);
    let count = |v: f64, lo: f64| js::is_integer(v) && v >= lo && v <= CELLS_MAX;
    if !(count(c.nl, 1.0) && count(c.nw, 1.0) && BOXLID_LIDS.contains(&c.lids.as_str())) {
        return Some(pv("boxlid.err.cells_count", vec![("max", x(CELLS_MAX))]));
    }
    if c.lids == "group" && !(count(c.group, 2.0) && c.group <= c.nl) {
        return Some(pv("boxlid.err.lid_group", vec![("max", x(c.nl))]));
    }
    if c.lids == "doors" && !(c.gap >= DOOR_GAP_MIN - 1e-9 && c.gap <= DOOR_GAP_MAX + 1e-9) {
        return Some(pv("boxlid.err.doors_gap_range", vec![("min", x(DOOR_GAP_MIN)), ("max", x(DOOR_GAP_MAX))]));
    }
    let walls = has_dividers(f);
    if !walls && c.lids == "one" {
        return None;
    }
    let style = st(f, "style");
    if walls {
        if !(c.d.is_finite() && c.d >= LEAST_DIVIDER) {
            return Some(pv("boxlid.err.divider_thin", vec![("min", x(LEAST_DIVIDER))]));
        }
        let min = 2.0 * n(f, "wall") + 2.0 * n(f, "clearance") + 1.0;
        let need = |k: f64| js::fixed_num(2.0 * n(f, "wall") + k * min + (k - 1.0) * c.d, 3);
        if c.nl > 1.0 && c.il < min - 1e-9 {
            return Some(pv("boxlid.err.cells_narrow_l", vec![("n", x(c.nl)), ("min", x(js::fixed_num(min, 3))), ("size", x(need(c.nl)))]));
        }
        if c.nw > 1.0 && c.iw < min - 1e-9 {
            return Some(pv("boxlid.err.cells_narrow_w", vec![("n", x(c.nw)), ("min", x(js::fixed_num(min, 3))), ("size", x(need(c.nw)))]));
        }
        if style == "screw" {
            return Some(pb("boxlid.err.cells_screw"));
        }
    }
    if c.lids != "one" {
        if style != "plug" && style != "flat" && style != "cap" {
            return Some(pb("boxlid.err.lids_style_2"));
        }
        if is(f, "stack") || is(f, "seal") {
            return Some(pb("boxlid.err.lids_extras_2"));
        }
        if or0(n(f, "posts")) > 0 {
            return Some(pb("boxlid.err.lids_posts"));
        }
    } else if is(f, "seal") && (style == "plug" || style == "both") {
        return Some(pb("boxlid.err.cells_seal"));
    }
    if walls { through_problem(f, posts) } else { None }
}

/// `cellsFacts(f)`.
pub fn cells_facts(f: &Value) -> Value {
    let c = cells_of(f);
    let pieces = lid_pieces(f);
    let sizes: Vec<Value> = if pieces.is_empty() {
        vec![jv::nums(&[n(f, "length"), n(f, "width")])]
    } else {
        pieces.iter().map(|p| jv::nums(&[p.foot[1] - p.foot[0], p.foot[3] - p.foot[2]])).collect()
    };
    jv::obj(vec![
        ("compartments", x(c.nl * c.nw)),
        ("inside", jv::nums(&[c.il, c.iw])),
        ("lids", x(if pieces.is_empty() { 1.0 } else { pieces.len() as f64 })),
        ("lidSizes", Value::Array(sizes)),
    ])
}
/// `dividerVolume(f, top)`.
pub fn divider_volume(f: &Value, top: f64) -> f64 {
    let c = cells_of(f);
    let h = top - n(f, "floor");
    ((c.nl - 1.0) * c.d * (n(f, "width") - 2.0 * n(f, "wall")) + (c.nw - 1.0) * c.d * (n(f, "length") - 2.0 * n(f, "wall"))
        - (c.nl - 1.0) * (c.nw - 1.0) * c.d * c.d)
        * h
}

// ---------------------------------------------------------------------------------------------------------------- boxlid-lids.js

pub const LID_KEYS: [&str; 11] =
    ["lidMagnet", "magnetD", "magnetT", "magnetFit", "magnetShape", "magnetTurn", "lidLabel", "labelL", "labelW", "labelDepth", "lidHinge"];
pub const CAP_LIP: f64 = 0.8;
pub const CAP_SKIRT: f64 = 0.8;
pub const LEAST_LEFT: f64 = 0.6;
pub const LABEL_SHARE: f64 = 0.7;
pub const LABEL_CORNER: f64 = 1.0;
pub const HINGE_EDGE: f64 = 4.0;
/// `HINGE`: the click-on hinge's own numbers.
pub const HINGE_PIN: f64 = 3.0;
pub const HINGE_KNUCKLE: f64 = 7.0;
pub const HINGE_CLEARANCE: f64 = 0.3;
pub const HINGE_SNAP: f64 = 15.0;
pub const HINGE_SEGMENT: f64 = 4.0;
pub const HINGE_MAX_LENGTH: f64 = 24.0;
pub const HINGE_THICK_LEAST: f64 = 1.5;
/// `POCKET_SHAPES` (magnet-shape.js).
pub const POCKET_SHAPES: [&str; 2] = ["round", "hex"];

/// `lidOf(f)`.
pub fn lid_of(f: &Value) -> Value {
    merged(
        &[
            ("magnetD", x(6.0)),
            ("magnetT", x(2.0)),
            ("magnetFit", x(0.1)),
            ("magnetShape", Value::String("round".into())),
            ("magnetTurn", x(0.0)),
            ("labelDepth", x(0.4)),
        ],
        f,
    )
}
fn pocket_radius(size: f64, shape: &str) -> f64 {
    crate::hardware_mesh_rows::corner_radius(size, shape == "hex")
}
/// `usesHexLidMagnets(f)`.
pub fn uses_hex_lid_magnets(f: &Value) -> bool {
    separate_lids(f) && is(f, "lidMagnet") && jv::is_str(f.get("magnetShape"), "hex")
}
/// `usesLidExtras(f)`.
pub fn uses_lid_extras(f: &Value) -> bool {
    separate_lids(f)
        && (is(f, "lidMagnet") || is(f, "lidLabel") || is(f, "lidHinge") || is(f, "latch") || jv::is_str(f.get("style"), "cap"))
}

/// `hingeDims(lidLen, span)`: the click-on hinge's sizes for a lid whose back edge is `lid_len` long (`span` defaults to `lid_len - HINGE_EDGE`).
pub fn hinge_dims(lid_len: f64, span: Option<f64>) -> Value {
    let span = span.unwrap_or(lid_len - HINGE_EDGE);
    let (rk, rb, hc) = (HINGE_KNUCKLE / 2.0, HINGE_PIN / 2.0 + HINGE_CLEARANCE, HINGE_CLEARANCE);
    let least = 3.0 * HINGE_SEGMENT + 2.0 * hc;
    let length = jmin(jmax(span, least), HINGE_MAX_LENGTH);
    let kw = (length - 2.0 * hc) / 3.0;
    jv::obj(vec![
        ("length", x(length)),
        ("kw", x(kw)),
        ("least", x(least)),
        ("Rk", x(rk)),
        ("rb", x(rb)),
        ("pinR", x(HINGE_PIN / 2.0)),
        ("da", x(rk + hc)),
        ("opening", x(HINGE_PIN * (1.0 - HINGE_SNAP / 100.0))),
        ("arm", x(rk - rb)),
        ("hc", x(hc)),
        ("leastLid", x(least + HINGE_EDGE)),
    ])
}
/// `capDimsOf(f)`.
pub fn cap_dims_of(f: &Value) -> Value {
    let c = n(f, "clearance");
    jv::obj(vec![
        ("lip", x(CAP_LIP)),
        ("skirt", x(CAP_SKIRT)),
        ("high", f.get("depth").cloned().unwrap_or(Value::Null)),
        ("wall", x(CAP_LIP + c + CAP_SKIRT)),
        ("divider", x(CAP_LIP + 2.0 * (c + CAP_SKIRT))),
    ])
}
/// `plateZ(f)`: height of the lid plate's underside above the box's base.
pub fn plate_z(f: &Value) -> f64 {
    n(f, "height") + if jv::is_str(f.get("style"), "cap") { n(f, "depth") } else { 0.0 }
}
/// `doorDrop(f)`.
pub fn door_drop(f: &Value) -> f64 {
    if jv::is_str(f.get("style"), "flat") { 0.0 } else { n(f, "depth") }
}
/// `hingeReach(f)`.
pub fn hinge_reach(f: &Value) -> f64 {
    n(f, "width") / 2.0 + HINGE_KNUCKLE / 2.0 + HINGE_CLEARANCE
}
/// `doorLeastGap(f)`.
pub fn door_least_gap(f: &Value) -> f64 {
    if door_drop(f) > 0.0 { door_drop(f).powi(2) / (2.0 * hinge_reach(f)) + 0.05 } else { 0.0 }
}
/// `doorEnd(f)`: how far from the middle a door's step or skirt ends.
pub fn door_end(f: &Value) -> f64 {
    let (a, d) = (hinge_reach(f), door_drop(f));
    jmax(cells_of(f).gap / 2.0, if d < a { a - js::sqrt(a * a - d * d) } else { a })
}
/// `doorPocket(f, sx, sy, r)`: the centre of a door's magnet in the end wall at sx on the door's side sy.
pub fn door_pocket(f: &Value, sx: f64, sy: f64, r: f64) -> [f64; 2] {
    let y = cells_of(f).gap / 2.0 + r + LEAST_LEFT;
    let rad = n(f, "radius");
    let over = y - (n(f, "width") / 2.0 - rad);
    let mut xx = n(f, "length") / 2.0 - n(f, "wall") / 2.0;
    if over > 0.0 && rad > n(f, "wall") / 2.0 {
        xx = n(f, "length") / 2.0 - rad + js::sqrt(jmax((rad - n(f, "wall") / 2.0).powi(2) - over * over, 0.0));
    }
    [sx * xx, sy * y]
}

/// Where one separate lid's features go (`lidSpots` entry), in the box's own frame.
#[derive(Clone, Debug)]
pub struct Spot {
    pub piece: LidPiece,
    pub row: f64,
    pub xc: f64,
    pub yc: f64,
    pub len: f64,
    pub wid: f64,
    pub hinge: f64,
    pub hspan: f64,
    pub front: f64,
    pub wall_front: bool,
    pub pocket_y: f64,
    pub label: Option<[f64; 2]>,
    pub pocket_r: f64,
    pub pockets: Vec<[f64; 2]>,
}
impl Spot {
    /// The object `lidSpots` gives for this lid.
    pub fn to_json(&self) -> Value {
        jv::obj(vec![
            ("piece", self.piece.to_json()),
            ("row", x(self.row)),
            ("xc", x(self.xc)),
            ("yc", x(self.yc)),
            ("len", x(self.len)),
            ("wid", x(self.wid)),
            ("hinge", x(self.hinge)),
            ("hspan", x(self.hspan)),
            ("front", x(self.front)),
            ("wallFront", Value::Bool(self.wall_front)),
            ("pocketY", x(self.pocket_y)),
            ("label", self.label.map_or(Value::Null, |l| jv::obj(vec![("L", x(l[0])), ("W", x(l[1]))]))),
            ("pocketR", x(self.pocket_r)),
            ("pockets", Value::Array(self.pockets.iter().map(|p| jv::nums(p)).collect())),
        ])
    }
}
/// `lidSpots(f)`: where each separate lid's features go, in the order of `lid_pieces`.
pub fn lid_spots(f: &Value) -> Vec<Spot> {
    if !separate_lids(f) {
        return Vec::new();
    }
    let c = cells_of(f);
    let d = lid_of(f);
    let r = pocket_radius(n(&d, "magnetD") + 2.0 * n(&d, "magnetFit"), st(&d, "magnetShape"));
    let doors = is_doors(f);
    lid_pieces(f)
        .into_iter()
        .enumerate()
        .map(|(idx, piece)| {
            let j = if doors {
                idx as f64
            } else if c.nw > 0.0 && c.nw.is_finite() {
                idx as f64 % c.nw
            } else {
                f64::NAN
            };
            let [x0, x1, y0, y1] = piece.foot;
            let (len, wid) = (x1 - x0, y1 - y0);
            let hinge = if is(f, "lidHinge") {
                if doors {
                    if j == 0.0 { -1.0 } else { 1.0 }
                } else if c.nw == 1.0 {
                    1.0
                } else if j == 0.0 {
                    -1.0
                } else {
                    1.0
                }
            } else {
                0.0
            };
            let (mut front, mut wall_front) = (0.0, false);
            if doors {
                front = if j == 0.0 { 1.0 } else { -1.0 };
            } else if hinge != 0.0 {
                front = -hinge;
                wall_front = c.nw == 1.0;
            } else if c.nw == 1.0 || j == 0.0 {
                front = -1.0;
                wall_front = true;
            } else if j == c.nw - 1.0 {
                front = 1.0;
                wall_front = true;
            }
            let pocket_y = front * (n(f, "width") / 2.0 - n(f, "wall") / 2.0);
            let (xc, yc) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
            let label = if is(f, "lidLabel") {
                let mut w = nn(f, "labelW", LABEL_SHARE * wid);
                if !defined(f, "labelW") && is(f, "lidMagnet") && wall_front {
                    w = jmin(w, jmax(2.0 * ((pocket_y - yc).abs() - r - LEAST_LEFT), 0.0));
                }
                Some([nn(f, "labelL", LABEL_SHARE * len), w])
            } else {
                None
            };
            let reach = jmin(xc - jmax(x0, -n(f, "length") / 2.0 + n(f, "radius")), jmin(x1, n(f, "length") / 2.0 - n(f, "radius")) - xc);
            let pockets = if doors {
                [-1.0, 1.0].iter().map(|sx| door_pocket(f, *sx, if j == 0.0 { -1.0 } else { 1.0 }, r)).collect()
            } else {
                vec![[xc, pocket_y]]
            };
            Spot {
                piece,
                row: j,
                xc,
                yc,
                len,
                wid,
                hinge,
                hspan: jmin(len - HINGE_EDGE, 2.0 * reach),
                front,
                wall_front,
                pocket_y,
                label,
                pocket_r: r,
                pockets,
            }
        })
        .collect()
}

/// `lidsProblem(f)`: the lids cannot carry what is asked.
pub fn lids_problem(f: &Value) -> Option<Problem> {
    if !separate_lids(f) {
        if is(f, "lidMagnet") || is(f, "lidLabel") || is(f, "lidHinge") {
            return Some(pb("boxlid.err.lid_needs_lids"));
        }
        return None;
    }
    let c = cells_of(f);
    let t0 = n(f, "thick");
    let d = lid_of(f);
    let spots = lid_spots(f);
    let (w, l) = (n(f, "width"), n(f, "length"));
    let doors = is_doors(f);
    let style = st(f, "style");
    let shortest = || minv(spots.iter().map(|s| s.len));
    if doors && !is(f, "lidHinge") {
        return Some(pb("boxlid.err.doors_hinge"));
    }
    if doors && is(f, "latch") {
        return Some(pb("boxlid.err.doors_latch"));
    }
    if style == "cap" {
        let cd = cap_dims_of(f);
        if !(n(f, "depth") >= 1.0 - EPS) {
            return Some(pv("boxlid.err.lid_cap_depth", vec![("min", x(1.0))]));
        }
        if n(f, "wall") < n(&cd, "wall") - EPS {
            return Some(pv("boxlid.err.lid_cap_wall", vec![("min", x(r4(n(&cd, "wall"))))]));
        }
        if !doors && spots.len() > 1 && has_dividers(f) && c.d < n(&cd, "divider") - EPS {
            return Some(pv("boxlid.err.lid_cap_divider", vec![("min", x(r4(n(&cd, "divider"))))]));
        }
    }
    if is(f, "latch") {
        if l < w {
            return Some(pb("boxlid.err.lid_latch_long"));
        }
        if spots.iter().any(|s| !s.wall_front) {
            return Some(pb(if is(f, "lidHinge") && c.nw == 2.0 { "boxlid.err.lid_latch_hinge" } else { "boxlid.err.lid_latch_wall" }));
        }
        let fa = latch_facts(f);
        let least = n(&fa, "width") + 2.0 * LATCH_SLIT;
        if shortest() < least - EPS {
            return Some(pv("boxlid.err.lid_latch_short", vec![("min", x(r4(least)))]));
        }
    }
    let (md, mt, mf) = (n(&d, "magnetD"), n(&d, "magnetT"), n(&d, "magnetFit"));
    if is(f, "lidMagnet") {
        if !(md > 0.0 && mt > 0.0 && mf >= 0.0 && (md + mt + mf).is_finite()) {
            return Some(pb("boxlid.err.positive"));
        }
        let pd = md + 2.0 * mf;
        let deep = mt + mf;
        let hex = jv::is_str(d.get("magnetShape"), "hex");
        let wide = 2.0 * pocket_radius(pd, st(&d, "magnetShape"));
        if style == "cap" {
            return Some(pb("boxlid.err.lid_magnet_cap"));
        }
        if !doors && spots.iter().any(|s| !s.wall_front) {
            return Some(pb("boxlid.err.lid_magnet_wall"));
        }
        if t0 < deep + LEAST_LEFT - EPS {
            return Some(pv("boxlid.err.lid_magnet_thin", vec![("min", x(r4(deep + LEAST_LEFT))), ("depth", x(r4(deep)))]));
        }
        if n(f, "wall") < wide + 2.0 * LEAST_LEFT - EPS {
            return Some(pv(
                if hex { "boxlid.err.lid_magnet_rim_hex" } else { "boxlid.err.lid_magnet_rim" },
                vec![("min", x(r4(wide + 2.0 * LEAST_LEFT))), ("pocket", x(r4(wide)))],
            ));
        }
        if shortest() < wide + 2.0 * LEAST_LEFT - EPS {
            return Some(pv("boxlid.err.lid_magnet_short", vec![("min", x(r4(wide + 2.0 * LEAST_LEFT)))]));
        }
        if deep > n(f, "height") - n(f, "floor") - EPS {
            return Some(pv("boxlid.err.depth", vec![("max", x(r4(n(f, "height") - n(f, "floor"))))]));
        }
        if doors {
            let need = c.gap / 2.0 + wide + 2.0 * LEAST_LEFT;
            if w / 2.0 < need - EPS {
                return Some(pv("boxlid.err.doors_magnet_narrow", vec![("min", x(r4(2.0 * need)))]));
            }
        }
    }
    if is(f, "lidLabel") {
        let ld = n(&d, "labelDepth");
        if !(ld > 0.0
            && ld.is_finite()
            && (!defined(f, "labelL") || n(f, "labelL") > 0.0)
            && (!defined(f, "labelW") || n(f, "labelW") > 0.0))
        {
            return Some(pb("boxlid.err.positive"));
        }
        if t0 - ld < LEAST_LEFT - EPS {
            return Some(pv("boxlid.err.lid_label_thin", vec![("min", x(r4(ld + LEAST_LEFT)))]));
        }
        let max_l = shortest() - 2.0 * LEAST_LEFT;
        let max_w = minv(spots.iter().map(|s| s.wid)) - 2.0 * LEAST_LEFT;
        if !(2.0 * LABEL_CORNER <= max_l + EPS && 2.0 * LABEL_CORNER <= max_w + EPS) {
            return Some(pb("boxlid.err.lid_label_small"));
        }
        for s in &spots {
            let lab = s.label.unwrap_or([f64::NAN, f64::NAN]);
            if lab[0] > max_l + EPS || lab[1] > max_w + EPS {
                return Some(pv("boxlid.err.lid_label_big", vec![("l", x(r4(max_l))), ("w", x(r4(max_w)))]));
            }
            if !(lab[1] >= 2.0 * LABEL_CORNER - EPS) {
                return Some(pv(
                    "boxlid.err.lid_label_magnet",
                    vec![("max", x(r4(jmax(0.0, 2.0 * ((s.pocket_y - s.yc).abs() - s.pocket_r - LEAST_LEFT)))))],
                ));
            }
            if doors
                && is(f, "lidMagnet")
                && t0 - (mt + mf) - ld < LEAST_LEFT - EPS
                && s.pockets.iter().any(|p| {
                    p[0].abs() - lab[0] / 2.0 < s.pocket_r + LEAST_LEFT - EPS
                        && (p[1] - s.yc).abs() - lab[1] / 2.0 < s.pocket_r + LEAST_LEFT - EPS
                })
            {
                let p1 = s.pockets.get(1).map_or(f64::NAN, |p| p[0]);
                return Some(pv(
                    "boxlid.err.doors_label_magnet",
                    vec![("max", x(r4(jmax(0.0, 2.0 * (p1.abs() - s.pocket_r - LEAST_LEFT)))))],
                ));
            }
            if is(f, "lidMagnet")
                && s.wall_front
                && lab[1] / 2.0 + s.pocket_r + LEAST_LEFT > (s.pocket_y - s.yc).abs() + EPS
                && lab[0] / 2.0 + 0.0 > -1.0
            {
                return Some(pv(
                    "boxlid.err.lid_label_magnet",
                    vec![("max", x(r4(jmax(0.0, 2.0 * ((s.pocket_y - s.yc).abs() - s.pocket_r - LEAST_LEFT)))))],
                ));
            }
        }
    }
    if is(f, "lidHinge") {
        if !doors && c.nw > 2.0 {
            return Some(pb("boxlid.err.lid_hinge_rows"));
        }
        if l < w {
            return Some(pb("boxlid.err.lid_hinge_long"));
        }
        let h = hinge_dims(f64::INFINITY, None);
        let short = shortest();
        if short < n(&h, "leastLid") - EPS {
            return Some(pv("boxlid.err.lid_hinge_short", vec![("min", x(r4(n(&h, "leastLid")))), ("least", x(r4(n(&h, "least"))))]));
        }
        if t0 < HINGE_THICK_LEAST - EPS {
            return Some(pv("boxlid.err.lid_hinge_thick", vec![("min", x(HINGE_THICK_LEAST))]));
        }
        for s in &spots {
            if s.hspan < n(&h, "least") - EPS {
                return Some(pv("boxlid.err.lid_hinge_corner", vec![("r", x(r4(n(f, "radius")))), ("min", x(r4(n(&h, "least"))))]));
            }
        }
    }
    if doors {
        let min = door_least_gap(f);
        if c.gap < min - EPS {
            let max_step = (js::sqrt((DOOR_GAP_MAX - 0.05) * 2.0 * hinge_reach(f)) * 10.0).floor() / 10.0;
            return Some(pv(
                if min > DOOR_GAP_MAX { "boxlid.err.doors_step_deep" } else { "boxlid.err.doors_gap" },
                vec![
                    ("min", x(js::fixed_num((min * 100.0 - 1e-6).ceil() / 100.0, 2))),
                    ("depth", x(r4(door_drop(f)))),
                    ("max", x(r4(max_step))),
                ],
            ));
        }
    }
    None
}

/// `lidFacts(f)`: counts and sizes the facts line shows.
pub fn lid_facts(f: &Value) -> Value {
    if !separate_lids(f) {
        return Value::Null;
    }
    let spots = lid_spots(f);
    let d = lid_of(f);
    let magnets = if is(f, "lidMagnet") { 2.0 * spots.iter().map(|s| s.pockets.len() as f64).sum::<f64>() } else { 0.0 };
    let pocket = if is(f, "lidMagnet") {
        jv::nums(&[n(&d, "magnetD") + 2.0 * n(&d, "magnetFit"), n(&d, "magnetT") + n(&d, "magnetFit")])
    } else {
        Value::Null
    };
    let hinge = if is(f, "lidHinge") { hinge_dims(f64::INFINITY, Some(minv(spots.iter().map(|s| s.hspan)))) } else { Value::Null };
    let label = match (is(f, "lidLabel"), spots.first().and_then(|s| s.label)) {
        (true, Some(l)) => jv::nums(&[l[0], l[1], n(&d, "labelDepth")]),
        _ => Value::Null,
    };
    jv::obj(vec![
        ("magnets", x(magnets)),
        ("pocket", pocket),
        ("open", x(if is(f, "lidHinge") { 180.0 } else { 0.0 })),
        ("hinge", hinge),
        ("label", label),
        ("latches", x(if is(f, "latch") { spots.len() as f64 } else { 0.0 })),
    ])
}
/// `lidFieldsOk(f)`: the keys hold usable values.
pub fn lid_fields_ok(f: &Value) -> bool {
    let num = |k: &str, lo: f64, hi: f64| {
        f.get(k).is_none() || matches!(f.get(k), Some(Value::Number(_))) && jv::finite(f.get(k)).is_some_and(|q| q >= lo && q <= hi)
    };
    let b = |k: &str| f.get(k).is_none() || jv::is_true(f.get(k));
    b("lidMagnet")
        && b("lidLabel")
        && b("lidHinge")
        && num("magnetD", 1e-6, 1e4)
        && num("magnetT", 1e-6, 1e4)
        && num("magnetFit", 0.0, 10.0)
        && (!defined(f, "magnetShape") || POCKET_SHAPES.iter().any(|s| jv::is_str(f.get("magnetShape"), s)))
        && num("magnetTurn", -360.0, 360.0)
        && num("labelL", 1e-6, 1e5)
        && num("labelW", 1e-6, 1e5)
        && num("labelDepth", 1e-6, 1e4)
}

// ---------------------------------------------------------------------------------------------------------------- boxlid-screw.js

pub const BOXLID_GRIPS: [&str; 4] = ["plain", "knurl", "flats", "notches"];
pub const SCREW_FORM: &str = "trapezoid-45";
pub const SCREW_KEYS: [&str; 10] = ["pitch", "threadDepth", "turns", "ring", "ringWall", "grip", "flats", "notches", "notchW", "notchD"];
const COLLAR_WALL: f64 = 0.6;
const MIN_CORE: f64 = 1.0;
/// `SCREW_DEFAULTS`: turns, ringWall, flats, notchW, notchD.
pub const SCREW_TURNS: f64 = 2.5;
pub const SCREW_RING_WALL: f64 = 2.0;
pub const SCREW_FLATS: f64 = 6.0;
pub const SCREW_NOTCH_W: f64 = 10.0;
pub const SCREW_NOTCH_D: f64 = 1.5;
/// `SCREW_DEFAULTS` as the JS object.
pub fn screw_defaults() -> Value {
    jv::obj(vec![
        ("turns", x(SCREW_TURNS)),
        ("ring", Value::Bool(false)),
        ("ringWall", x(SCREW_RING_WALL)),
        ("grip", "plain".into()),
        ("flats", x(SCREW_FLATS)),
        ("notchW", x(SCREW_NOTCH_W)),
        ("notchD", x(SCREW_NOTCH_D)),
    ])
}
/// `autoScrewPitch(dia)`.
pub fn auto_screw_pitch(dia: f64) -> f64 {
    if dia <= 40.0 {
        2.0
    } else if dia <= 80.0 {
        3.0
    } else {
        4.0
    }
}
/// `defaultNotches(rim)`.
pub fn default_notches(rim: f64) -> f64 {
    jmax(4.0, js::round(2.0 * core::f64::consts::PI * rim / 18.0))
}
/// `notchDims(f, rim, keep)`: the finger-notch numbers of a round plate of radius `rim` whose thread stands on radius `keep`.
pub fn notch_dims(f: &Value, rim: f64, keep: f64) -> Result<Value, Problem> {
    let nn_ = nn(f, "notches", default_notches(rim));
    let w = nn(f, "notchW", SCREW_NOTCH_W);
    let d = nn(f, "notchD", SCREW_NOTCH_D);
    if !(js::is_integer(nn_) && nn_ >= 3.0 && nn_ <= 48.0 && w.is_finite() && w > 0.0 && d.is_finite() && d > 0.0) {
        return Err(pb("boxlid.err.notch_size"));
    }
    let max_n = (0.85 * 2.0 * core::f64::consts::PI * rim / w + 1e-9).floor();
    if nn_ > max_n {
        return Err(pv("boxlid.err.notch_many", vec![("max", x(jmax(0.0, max_n)))]));
    }
    let max_d = rim - keep - 0.4;
    if d > max_d + 1e-9 {
        return Err(pv("boxlid.err.notch_depth", vec![("max", x(r4(jmax(0.0, max_d))))]));
    }
    if !(d < w / 2.0) {
        return Err(pv("boxlid.err.notch_deep", vec![("max", x(r4(w / 2.0)))]));
    }
    Ok(jv::obj(vec![("n", x(nn_)), ("w", x(w)), ("d", x(d)), ("rc", x((w * w / 4.0 + d * d) / (2.0 * d)))]))
}
/// `screwCorners(pitch, depth, rMinor)`: the profile over one pitch as (u, r) corners, crest first.
pub fn screw_corners(pitch: f64, depth: f64, r_minor: f64) -> [[f64; 2]; 5] {
    let flat = (pitch - 2.0 * depth) / 2.0;
    let r = r_minor + depth;
    [[0.0, r], [flat, r], [flat + depth, r_minor], [flat + depth + flat, r_minor], [pitch, r]]
}
/// `screwDims(f, ro, wallT, collarOnly)`: the numbers of a screw-in lid for an opening of radius `ro` whose wall is `wall_t` thick.
pub fn screw_dims(f: &Value, ro: f64, wall_t: f64, collar_only: bool) -> Result<Value, Problem> {
    let c = n(f, "clearance");
    let pitch = nn(f, "pitch", auto_screw_pitch(2.0 * ro));
    let turns = nn(f, "turns", SCREW_TURNS);
    let num = |v: f64| v.is_finite() && v > 0.0;
    if !num(pitch) || !num(turns) || (defined(f, "threadDepth") && !num(n(f, "threadDepth"))) {
        return Err(pb("boxlid.err.positive"));
    }
    let depth = nn(f, "threadDepth", 0.3 * pitch);
    if !(2.0 * depth < 0.9 * pitch) {
        return Err(pv("boxlid.err.screw_depth", vec![("max", x(r4(0.45 * pitch)))]));
    }
    let wh = if !collar_only && wall_t >= depth + 1.0 { "wall" } else { "collar" };
    if wh == "collar" && wall_t < COLLAR_WALL {
        return Err(pv("boxlid.err.screw_wall", vec![("need", x(COLLAR_WALL)), ("wall", x(r4(wall_t)))]));
    }
    let r_sock = if wh == "wall" { [ro, ro + depth] } else { [ro - depth, ro] };
    let r_plug = [r_sock[0] - c, r_sock[1] - c];
    if !(r_plug[0] > MIN_CORE) {
        return Err(pv("boxlid.err.screw_small", vec![("min", x(r4(2.0 * (MIN_CORE + c + if wh == "collar" { depth } else { 0.0 }))))]));
    }
    let mut hole = 0.0;
    if is(f, "ring") {
        let rw = nn(f, "ringWall", SCREW_RING_WALL);
        hole = r_plug[0] - rw;
        if !(rw > 0.0) || !(hole > 0.5) {
            return Err(pv("boxlid.err.screw_ring", vec![("max", x(r4(r_plug[0] - 0.5)))]));
        }
    }
    Ok(jv::obj(vec![
        ("pitch", x(pitch)),
        ("depth", x(depth)),
        ("turns", x(turns)),
        ("lp", x(turns * pitch)),
        ("zone", x(turns * pitch + pitch)),
        ("where", wh.into()),
        ("ro", x(ro)),
        ("c", x(c)),
        ("rSock", jv::nums(&r_sock)),
        ("rPlug", jv::nums(&r_plug)),
        ("hole", x(hole)),
    ]))
}
/// `loopCircle(loop)`: the circle an opening loop is, `(cx, cy, r)`, or `None` when it is not round.
pub fn loop_circle(lp: &[[f64; 2]]) -> Option<(f64, f64, f64)> {
    if lp.len() < 8 {
        return None;
    }
    let (mut cx, mut cy) = (0.0, 0.0);
    for p in lp {
        cx += p[0];
        cy += p[1];
    }
    let k = lp.len() as f64;
    cx /= k;
    cy /= k;
    let rs: Vec<f64> = lp.iter().map(|p| js::hypot2(p[0] - cx, p[1] - cy)).collect();
    let r = rs.iter().fold(0.0, |a, b| a + b) / rs.len() as f64;
    if rs.iter().all(|q| (q - r).abs() <= 0.005 * r + 1e-9) { Some((cx, cy, r)) } else { None }
}

// ---------------------------------------------------------------------------------------------------------------- boxlid-caps.js

pub const CAP_STYLES: [&str; 2] = ["screwcap", "bayonet"];
pub const CAP_LUGS: [f64; 2] = [2.0, 3.0];
pub const SCREWCAP_KEYS: [&str; 8] = ["pitch", "threadDepth", "turns", "grip", "flats", "notches", "notchW", "notchD"];
pub const BAYONET_KEYS: [&str; 9] = ["lugs", "lugW", "lugH", "lugD", "grip", "flats", "notches", "notchW", "notchD"];
pub const TETHER_KEYS: [&str; 3] = ["tetherLen", "tetherW", "tetherT"];
pub const CAP_ALL_KEYS: [&str; 8] = ["lugs", "lugW", "lugH", "lugD", "tether", "tetherLen", "tetherW", "tetherT"];
const RING_GAP: f64 = 0.25;
const BEAD: f64 = 0.8;
const MOUTH: f64 = 0.5;
const MIN_WALL: f64 = 0.8;
const SLOT_LAND: f64 = 1.2;
/// `CAP_DEFAULTS` as the JS object.
pub fn cap_defaults() -> Value {
    jv::obj(vec![
        ("turns", x(2.5)),
        ("grip", "plain".into()),
        ("flats", x(6.0)),
        ("lugs", x(2.0)),
        ("lugW", x(5.0)),
        ("lugH", x(2.0)),
        ("lugD", x(1.2)),
        ("tetherLen", x(0.0)),
        ("tetherW", x(6.0)),
        ("tetherT", x(1.0)),
    ])
}
/// `capDims(f)`: all the numbers of a cap and neck from the feature.
pub fn cap_dims(f: &Value) -> Result<Value, Problem> {
    let mut d = cap_defaults();
    if let Some(m) = cap_defaults().as_object() {
        for (k, _) in m {
            if let Some(v) = f.get(k) {
                jv::set(&mut d, k, v.clone());
            }
        }
    }
    let (c, h, w, t, r) = (n(f, "clearance"), n(f, "height"), n(f, "wall"), n(f, "thick"), n(f, "length") / 2.0);
    let pos = |v: f64| v.is_finite() && v > 0.0;
    if w < MIN_WALL {
        return Err(pv("boxlid.err.cap_wall", vec![("min", x(MIN_WALL))]));
    }
    let (out, depth, mut pitch, zone, mut alpha);
    if jv::is_str(f.get("style"), "screwcap") {
        pitch = nn(f, "pitch", auto_screw_pitch(n(f, "length")));
        depth = nn(f, "threadDepth", 0.3 * pitch);
        if !(pos(pitch) && pos(depth) && pos(n(&d, "turns"))) {
            return Err(pb("boxlid.err.positive"));
        }
        if !(2.0 * depth < 0.9 * pitch) {
            return Err(pv("boxlid.err.screw_depth", vec![("max", x(r4(0.45 * pitch)))]));
        }
        out = depth;
        zone = n(&d, "turns") * pitch + MOUTH;
        alpha = 0.0;
    } else {
        pitch = 0.0;
        let (lugs, lug_w, lug_h, lug_d) = (n(&d, "lugs"), n(&d, "lugW"), n(&d, "lugH"), n(&d, "lugD"));
        if !(CAP_LUGS.contains(&lugs) && pos(lug_w) && pos(lug_h) && pos(lug_d)) {
            return Err(pb("boxlid.err.positive"));
        }
        if lug_d < 0.5 || lug_h < 0.8 {
            return Err(pb("boxlid.err.cap_lug_small"));
        }
        depth = lug_d;
        out = lug_d;
        alpha = lug_w / (2.0 * r);
        let pi = core::f64::consts::PI;
        let land = (2.0 * pi / lugs - pi / 2.0 - 2.0 * (alpha + c / r)) * r;
        if land < SLOT_LAND - 1e-9 {
            return Err(pv(
                "boxlid.err.cap_lugs",
                vec![("max", x(r6(jmax(0.0, js::fixed_num((2.0 * pi / lugs - pi / 2.0) * r - SLOT_LAND - 2.0 * c, 2)))))],
            ));
        }
        zone = 3.0 * lug_h + c;
    }
    let keep = r + out + c;
    let ro = keep + w;
    if jv::is_str(f.get("grip"), "notches") {
        notch_dims(f, ro, keep)?;
    }
    let skirt_bottom = h - zone;
    let mut tether = Value::Null;
    let mut lowest = skirt_bottom;
    if is(f, "tether") {
        let (tt, tw) = (n(&d, "tetherT"), n(&d, "tetherW"));
        let len = n(&d, "tetherLen");
        if !(pos(tt) && pos(tw) && len.is_finite() && len >= 0.0) {
            return Err(pb("boxlid.err.positive"));
        }
        if tt < 0.4 || tt > t + 1e-9 {
            return Err(pv("boxlid.err.cap_strip_thick", vec![("max", x(r6(t)))]));
        }
        if tw < 2.0 || tw > 2.0 * r {
            return Err(pv("boxlid.err.cap_strip_wide", vec![("max", x(r6(2.0 * r)))]));
        }
        if out < RING_GAP + 0.2 - 1e-9 {
            return Err(pv("boxlid.err.cap_ring_hold", vec![("min", x(RING_GAP + 0.2))]));
        }
        let seat_top = skirt_bottom - 0.2;
        let seat_h = tt + 0.6;
        let bead_top = seat_top - seat_h;
        let bead_bottom = bead_top - 2.0 * BEAD - 0.4;
        lowest = bead_bottom;
        let least = (2.0 * zone + t + seat_h).ceil();
        let auto = (least + ro).ceil();
        if len > 0.0 && len < least - 1e-9 {
            return Err(pv("boxlid.err.cap_strip_short", vec![("min", x(least))]));
        }
        let ri = r + RING_GAP;
        tether = jv::obj(vec![
            ("t", x(tt)),
            ("w", x(tw)),
            ("len", x(if len > 0.0 { len } else { auto })),
            ("least", x(least)),
            ("auto", Value::Bool(!(len > 0.0))),
            ("ri", x(ri)),
            ("ro", x(ri + jmax(2.0, w))),
            ("seatTop", x(seat_top)),
            ("seatH", x(seat_h)),
            ("beadTop", x(bead_top)),
            ("beadBottom", x(bead_bottom)),
        ]);
    }
    if lowest < n(f, "floor") + 0.5 - 1e-9 {
        return Err(pv("boxlid.err.cap_low", vec![("min", x(r6((((h - lowest + n(f, "floor") + 0.5) * 100.0).ceil()) / 100.0)))]));
    }
    pitch = if jv::is_str(f.get("style"), "screwcap") { pitch } else { 0.0 };
    alpha = if jv::is_str(f.get("style"), "screwcap") { 0.0 } else { alpha };
    for (k, v) in [
        ("c", c),
        ("R", r),
        ("H", h),
        ("w", w),
        ("T", t),
        ("pitch", pitch),
        ("depth", depth),
        ("zone", zone),
        ("out", out),
        ("keep", keep),
        ("Ro", ro),
        ("alpha", alpha),
        ("skirtBottom", skirt_bottom),
    ] {
        jv::set(&mut d, k, x(v));
    }
    jv::set(&mut d, "tether", tether);
    Ok(d)
}
/// `capFacts(f)`: the read-out Properties shows (sizes in mm); `None` when the sizes are refused.
pub fn cap_facts(f: &Value) -> Option<Value> {
    let d = cap_dims(f).ok()?;
    let screw = jv::is_str(f.get("style"), "screwcap");
    let tether = match d.get("tether") {
        Some(t) if t.is_object() => {
            jv::obj(vec![("length", t["len"].clone()), ("least", t["least"].clone()), ("ring", x(2.0 * n(t, "ri")))])
        }
        _ => Value::Null,
    };
    Some(jv::obj(vec![
        ("neck", x(2.0 * n(&d, "R"))),
        ("major", x(2.0 * (n(&d, "R") + n(&d, "out")))),
        ("capInside", x(2.0 * (n(&d, "R") + n(&d, "c")))),
        ("capOutside", x(2.0 * n(&d, "Ro"))),
        ("skirt", d["zone"].clone()),
        ("pitch", d["pitch"].clone()),
        ("depth", d["depth"].clone()),
        ("lugs", if jv::is_str(f.get("style"), "bayonet") { d["lugs"].clone() } else { x(0.0) }),
        ("clearance", d["c"].clone()),
        ("turns", if screw { d["turns"].clone() } else { x(0.0) }),
        ("tether", tether),
    ]))
}

// ---------------------------------------------------------------------------------------------------------------- the English of the two word files

/// `BOXLID_CLICK_EN` (boxlid-click-words.js) and `BOXLID_DOORS_EN` (boxlid-doors-words.js): the English put into the catalog until a
/// language file carries the key.
pub const BOXLID_WORDS_EN: &[(&str, &str)] = &[
    ("boxlid.ui.click_each", "Click at each divider"),
    ("boxlid.ui.click_each_need", "Needs at least one divider across the lid's travel: 2 or more compartments along the length."),
    (
        "boxlid.err.click_each_none",
        "Click at each divider needs a divider across the lid's travel: make 2 or more compartments along the length, or turn it off.",
    ),
    (
        "boxlid.err.click_each_along",
        "Click at each divider cannot work here: these dividers run along the lid's travel: there is nothing for the lid to stop at. Make 2 or more compartments along the length, or turn it off.",
    ),
    (
        "boxlid.err.click_each_roof",
        "The dimples would leave less than {wall} mm of roof over the grooves: make the lid at least {min} mm thick, lower the clearance, or turn Click at each divider off.",
    ),
    (
        "boxlid.err.click_each_narrow",
        "The compartments are too short for a click at each divider: make each at least {min} mm long (a longer box or fewer compartments), or turn it off.",
    ),
    ("boxlid.ui.lids.doors", "Two doors"),
    ("boxlid.field.door_gap", "Gap between the doors"),
    ("boxlid.ui.doors_hinge_on", "Each door hinges on its own long wall, so the hinge is switched on."),
    ("boxlid.ui.doors_facts", "Two doors, each {l} x {w} mm, {gap} mm apart. Each door swings {open} degrees."),
    ("boxlid.ui.doors_magnets", "Magnets to buy: {magnets}. Two in each door and two facing them in the end walls, beside the gap."),
    ("boxlid.err.doors_gap_range", "The gap between the doors must be {min} to {max} mm."),
    ("boxlid.err.doors_hinge", "Two doors are held by their hinges: switch the hinge on."),
    ("boxlid.err.doors_latch", "Doors cannot have a latch: there is no wall at their free edges. Use magnets."),
    (
        "boxlid.err.doors_gap",
        "The doors reach {depth} mm below their hinges and would catch on each other: make the gap at least {min} mm.",
    ),
    (
        "boxlid.err.doors_step_deep",
        "The doors reach {depth} mm below their hinges and would catch on each other even with the widest gap: make the step at most {max} mm deep.",
    ),
    ("boxlid.err.doors_magnet_narrow", "Each door needs room for its magnets beside the gap: make the box at least {min} mm wide."),
    (
        "boxlid.err.doors_label_magnet",
        "The label would thin the door too much over the magnets: make it at most {max} mm long, or the lid thicker.",
    ),
];
/// `boxlidClickStrings()` / `boxlidDoorStrings()`: the text of `key` with the values filled in: the catalog's when it has the key,
/// else the English of these two files, else the key.
pub fn words(key: &str, vars: &[(&str, crate::i18n::F)]) -> String {
    if crate::i18n::has(key) {
        return crate::i18n::t(key, vars);
    }
    match BOXLID_WORDS_EN.iter().find(|(k, _)| *k == key) {
        Some((_, en)) => crate::i18n::fill(en, vars),
        None => crate::i18n::t(key, vars),
    }
}
