//! featureline.js (0.17.0), the parts `featureline.rs` lacks: arc-aware segments, setting an arc by radius and its text,
//! the nearest point on a line, stroking, the grading items of an open line, construction lines, what made a line
//! (`src`) and a tied slope (`slopeFrom`), feature lines in DXF/DWG and the crossing of a line's arc with an alignment.

use crate::alignment::Element;
use crate::featureline::{Arc, Feature, FlatPt, USES, clean_feature, flatten_feature, ok_bulge, point_on_seg};
use crate::geo::{P2, P3};
use crate::js::{JsMath, hypot, max, min, slice16, strip_controls, to_fixed};
use crate::tin::Surface;
use crate::tr;
use serde_json::{Map, Value, json};
use std::f64::consts::PI;

const TAU: f64 = PI * 2.0;

fn fin(v: Option<&Value>) -> Option<f64> {
    crate::js::fin(v)
}
fn p3(f: &Feature, i: usize) -> P3 {
    f.pts.get(i).copied().unwrap_or(P3 { x: f64::NAN, y: f64::NAN, z: f64::NAN })
}
fn bulge(f: &Feature, i: usize) -> f64 {
    f.bulges.get(i).copied().unwrap_or(0.0)
}

// ---- how a line was made (0.17 s-3311) ----
const SRC_TOOLS: [&str; 3] = ["drape", "long", "offset"];
const SRC_MODES: [&str; 4] = ["slope", "elev", "grade", "toelev"];
const SRC_PROFILES: [&str; 3] = ["source", "fg", "eg"];
const SRC_NUMS: [&str; 15] = ["a", "b", "side", "off0", "off1", "s0", "s1", "z0", "z1", "grade", "target", "dist", "dz", "slope", "iv"];

/// `cleanSrc(o)`: what made a line (untrusted: the project file), or None.
pub fn clean_src(o: &Value) -> Option<Value> {
    if !o.is_object() {
        return None;
    }
    let tool = o.get("tool").and_then(Value::as_str).filter(|t| SRC_TOOLS.contains(t))?;
    let id = crate::js::string_of(o.get("id"));
    if !crate::js::test(crate::re!("^[a-z]{1,4}\\d{1,16}$"), &id) {
        return None;
    }
    let name = slice16(&strip_controls(&crate::js::string_or_empty(o.get("name")), " "), 120);
    let mut out = Map::new();
    out.insert("tool".into(), json!(tool));
    out.insert("id".into(), json!(id));
    out.insert("name".into(), json!(name));
    for k in SRC_NUMS {
        if let Some(v) = fin(o.get(k)).filter(|v| v.abs() <= 1e9) {
            out.insert(k.into(), crate::js::jnum(v));
        }
    }
    if let Some(m) = o.get("mode").and_then(Value::as_str).filter(|m| SRC_MODES.contains(m)) {
        out.insert("mode".into(), json!(m));
    }
    if let Some(m) = o.get("profile").and_then(Value::as_str).filter(|m| SRC_PROFILES.contains(m)) {
        out.insert("profile".into(), json!(m));
    }
    if o.get("ivOn") == Some(&Value::Bool(true)) {
        out.insert("ivOn".into(), json!(true));
    }
    Some(Value::Object(out))
}

/// `cleanSlopeFrom(o)`: what a tied slope result keeps (untrusted), or None when anything is wrong.
pub fn clean_slope_from(o: &Value) -> Option<Value> {
    if !o.is_object() {
        return None;
    }
    let source = crate::js::string_of(o.get("source"));
    if !crate::js::test(crate::re!("^f\\d{1,16}$"), &source) {
        return None;
    }
    let good = |v: Option<&Value>| fin(v).filter(|v| *v > 0.0 && *v < 1e6);
    let (s0, s1) = (good(o.get("slope0"))?, good(o.get("slope1"))?);
    let from = fin(o.get("from")).filter(|v| *v >= 0.0)?;
    let to = o.get("to")?;
    let to_ok = to.as_str() == Some("end") || fin(Some(to)).is_some_and(|t| t > from);
    if !to_ok {
        return None;
    }
    Some(json!({
        "source": source,
        "side": if fin(o.get("side")) == Some(-1.0) { -1 } else { 1 },
        "from": crate::js::jnum(from),
        "to": to,
        "slope0": crate::js::jnum(s0),
        "slope1": crate::js::jnum(s1),
        "surface": if o.get("surface").and_then(Value::as_str) == Some("fg") { "fg" } else { "eg" },
        "make": if o.get("make").and_then(Value::as_str) == Some("area") { "area" } else { "line" },
    }))
}

// ---- construction elements (0.13 FX.800) ----
/// `isConstruction(f)`.
pub fn is_construction(f: Option<&Feature>) -> bool {
    f.is_some_and(|f| f.construction)
}
/// `withConstruction(f, on)`: the line as a construction element (use 'off'), or an ordinary line again. The earlier use
/// (`was`) is kept in the project file only; the Feature has no such field, so the use put back is "off" unless `was` is given.
pub fn with_construction(f: &Feature, on: bool, was: Option<&str>) -> Feature {
    if on {
        if f.construction {
            return f.clone();
        }
        return Feature { construction: true, use_: "off".into(), ..f.clone() };
    }
    if !f.construction {
        return f.clone();
    }
    let back = was.filter(|w| *w == "eg" || *w == "design").unwrap_or("off");
    Feature { construction: false, use_: back.into(), ..f.clone() }
}
/// What `withConstruction(f, true)` stores as `was` (the use put back later): 'eg' or 'design', else none.
pub fn construction_was(f: &Feature) -> Option<&'static str> {
    match f.use_.as_str() {
        "eg" => Some("eg"),
        "design" => Some("design"),
        _ => None,
    }
}

// ---- arcs ----
/// `bulgeForRadius(a, b, r, left)`: the bulge of the shorter arc of radius r from a to b turning left or right; None when
/// r is under half the chord.
pub fn bulge_for_radius(a: P3, b: P3, r: f64, left: bool) -> Option<f64> {
    let c = hypot(b.x - a.x, b.y - a.y);
    if !(r > 0.0) || !(c > 1e-12) || r < c / 2.0 - 1e-9 * max(1.0, c) {
        return None;
    }
    let delta = 2.0 * (c / (2.0 * r)).min(1.0).jasin();
    Some((if left { 1.0 } else { -1.0 }) * (delta / 4.0).jtan())
}

/// `arcFrac(A, th)`: how far round an arc (0 to 1 of its sweep) the angle th lies, or None when it is off the arc.
pub fn arc_frac(a: &Arc, th: f64) -> Option<f64> {
    let sgn = if a.sweep > 0.0 {
        1.0
    } else if a.sweep < 0.0 {
        -1.0
    } else {
        a.sweep
    };
    let mut sw = ((th - a.a0) * sgn) % TAU;
    if sw < 0.0 {
        sw += TAU;
    }
    let s = a.sweep.abs();
    if sw > s + 1e-12 {
        if TAU - sw < 1e-12 {
            sw = 0.0;
        } else {
            return None;
        }
    }
    Some(min(1.0, sw / s))
}

/// A segment as `segments(f)` of 0.17 gives it: arc length, chord, the 3D length and the arc.
#[derive(Clone, Copy, Debug)]
pub struct SegFull {
    pub i: usize,
    pub j: usize,
    pub len: f64,
    pub chord: f64,
    pub len3d: f64,
    pub dz: f64,
    pub grade: Option<f64>,
    pub arc: Option<Arc>,
}
/// `segments(f)` (0.17): `[{ i, j, len, chord, len3d, dz, grade, arc }]`, arcs by their own length. (The older
/// `featureline::segments` measures every segment by its chord.)
pub fn segments_full(f: &Feature) -> Vec<SegFull> {
    let n = f.pts.len();
    let m = if f.closed { n } else { n.saturating_sub(1) };
    (0..m)
        .map(|i| {
            let j = (i + 1) % n;
            let (a, b) = (p3(f, i), p3(f, j));
            let chord = hypot(b.x - a.x, b.y - a.y);
            let arc = crate::featureline::arc_of(a, b, bulge(f, i));
            let len = arc.map_or(chord, |a| a.l);
            let dz = b.z - a.z;
            SegFull { i, j, len, chord, len3d: hypot(len, dz), dz, grade: if len > 1e-12 { Some(dz / len) } else { None }, arc }
        })
        .collect()
}

/// `setArc(f, i, r, left)`: segment i an arc of radius r turning left or right (r None or 0 = straight again).
pub fn set_arc(f: &Feature, i: usize, r: Option<f64>, left: bool) -> Feature {
    let n = f.pts.len();
    if i >= n || (!f.closed && i + 1 >= n) {
        return f.clone();
    }
    let j = (i + 1) % n;
    let mut b = 0.0;
    if let Some(r) = r.filter(|r| *r != 0.0 && !r.is_nan()) {
        match bulge_for_radius(p3(f, i), p3(f, j), r, left) {
            Some(v) => b = v,
            None => return f.clone(),
        }
    }
    let mut out = f.clone();
    let mut bs = f.bulges.clone();
    bs.resize(n, 0.0);
    if let Some(slot) = bs.get_mut(i) {
        *slot = b;
    }
    out.bulges = bs;
    out
}

/// `arcText(f, i, digits)`: '' when straight, else '50.00 L' / '50.00 R'.
pub fn arc_text(f: &Feature, i: usize, digits: usize) -> String {
    match segments_full(f).get(i).and_then(|s| s.arc) {
        Some(a) => format!("{} {}", to_fixed(a.r, digits), if a.sweep > 0.0 { "L" } else { "R" }),
        None => String::new(),
    }
}

/// `parseArc(text, left)`: '50 L', '50R', '-50' (right), '50' (left unless `left` says otherwise), '' (straight) to
/// `(r, left)`; None when it is not a radius.
pub fn parse_arc(text: Option<&str>, left: bool) -> Option<(f64, bool)> {
    let s = crate::js::upper(crate::js::trim(text.unwrap_or("")));
    if s.is_empty() || s == "0" {
        return Some((0.0, left));
    }
    let g = crate::js::exec(crate::re!("^([+-]?\\d+(?:\\.\\d*)?|[+-]?\\.\\d+)\\s*([LR])?$"), &s)?;
    let v = crate::js::str_to_number(g.get(1)?.as_deref()?);
    if !v.is_finite() || v == 0.0 {
        return if v == 0.0 { Some((0.0, left)) } else { None };
    }
    let side = match g.get(2).and_then(|x| x.as_deref()) {
        Some(c) => c == "L",
        None => {
            if v < 0.0 {
                false
            } else {
                left
            }
        }
    };
    Some((v.abs(), side))
}

/// Where a line's point nearest `(x, y)` is: segment i, fraction u, the point, its elevation and the distance.
#[derive(Clone, Copy, Debug)]
pub struct Nearest {
    pub i: usize,
    pub u: f64,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub d: f64,
}
/// `nearestOnFeature(f, x, y)` (0.10.1 suggestion 1970).
pub fn nearest_on_feature(f: &Feature, x: f64, y: f64) -> Option<Nearest> {
    let mut best: Option<Nearest> = None;
    for s in segments_full(f) {
        if !(s.len > 1e-12) {
            continue;
        }
        let (a, b) = (p3(f, s.i), p3(f, s.j));
        let u = if let Some(arc) = s.arc {
            match arc_frac(&arc, (y - arc.cy).jatan2(x - arc.cx)) {
                Some(u) => u,
                None => {
                    if hypot(x - a.x, y - a.y) <= hypot(x - b.x, y - b.y) {
                        0.0
                    } else {
                        1.0
                    }
                }
            }
        } else {
            max(0.0, min(1.0, ((x - a.x) * (b.x - a.x) + (y - a.y) * (b.y - a.y)) / (s.chord * s.chord)))
        };
        let p = point_on_seg(a, b, bulge(f, s.i), u);
        let d = hypot(p.x - x, p.y - y);
        if best.is_none_or(|bst| d < bst.d) {
            best = Some(Nearest { i: s.i, u, x: p.x, y: p.y, z: a.z + s.dz * u, d });
        }
    }
    best
}

const MAX_STROKE_PER_SEG: f64 = 20000.0;
/// `stroked(f, interval)`: the line's flat pieces with hidden vertices added along every STRAIGHT segment longer than
/// `interval`, z along the segment's grade. interval 0 or not a number: `flatten` itself.
pub fn stroked(f: &Feature, interval: f64) -> Vec<FlatPt> {
    let flat = flatten_feature(f);
    if !(interval > 0.0) || flat.is_empty() {
        return flat;
    }
    let n = i64::try_from(f.pts.len()).unwrap_or(1).max(1);
    let mut out = vec![flat[0]];
    for w in flat.windows(2) {
        let (a, b) = (w[0], w[1]);
        let a_idx = usize::try_from(a.v).ok();
        if a.v >= 0 && b.v >= 0 && b.v == (a.v + 1) % n && a_idx.is_some_and(|k| ok_bulge(Some(bulge(f, k))) == 0.0) {
            let l = hypot(b.x - a.x, b.y - a.y);
            let k = (l / interval - 1e-9).ceil().min(MAX_STROKE_PER_SEG);
            let mut s = 1.0;
            while s < k {
                let u = s / k;
                out.push(FlatPt { x: a.x + (b.x - a.x) * u, y: a.y + (b.y - a.y) * u, z: a.z + (b.z - a.z) * u, v: -1 });
                s += 1.0;
            }
        }
        out.push(b);
    }
    out
}

/// What `breaklineItem(f).patch(surf)` gives: the stretches of an open design line lying on the surface.
#[derive(Clone, Debug, PartialEq)]
pub struct BreaklinePatch {
    pub problems: Vec<String>,
    /// the breaklines `{ name, pts, feature }`: the runs
    pub runs: Vec<Vec<P3>>,
    /// how many flat points lay off the surface
    pub off: usize,
}
/// `breaklineItem(f)` (0.10.1 #1970) and its `patch(surf)`: an OPEN design line as a breakline of the proposed surface
/// (None for a closed line, another use or fewer than two vertices). `elevation_at` is the surface's `elevationAt(x, y, 1e-6)`.
pub fn breakline_item(f: &Feature, elevation_at: impl Fn(f64, f64) -> Option<f64>) -> Option<BreaklinePatch> {
    if f.use_ != "design" || f.closed || f.pts.len() < 2 {
        return None;
    }
    let flat = flatten_feature(f);
    let mut runs: Vec<Vec<P3>> = Vec::new();
    let mut run: Vec<P3> = Vec::new();
    let mut off = 0usize;
    for p in &flat {
        if elevation_at(p.x, p.y).is_none() {
            off += 1;
            if run.len() >= 2 {
                runs.push(std::mem::take(&mut run));
            } else {
                run.clear();
            }
            continue;
        }
        let keep = run.last().is_none_or(|l| hypot(p.x - l.x, p.y - l.y) > 1e-9);
        if run.is_empty() || keep {
            run.push(P3 { x: p.x, y: p.y, z: p.z });
        }
    }
    if run.len() >= 2 {
        runs.push(run);
    }
    let problems = if runs.is_empty() { vec![tr!("fl.bl.off")] } else { Vec::new() };
    Some(BreaklinePatch { problems, runs, off })
}
impl BreaklinePatch {
    /// The graded item's patch (`overlay: true`: the lines are laid into the surface as it stands; `info` = `{ line, off, inside }`).
    pub fn to_patch(&self, name: &str) -> crate::grading::Patch {
        let line: Vec<Value> =
            self.runs.iter().map(|r| Value::Array(r.iter().map(|p| json!({ "x": p.x, "y": p.y, "z": p.z })).collect())).collect();
        crate::grading::Patch {
            problems: self.problems.clone(),
            region: None,
            points: Vec::new(),
            breaklines: self
                .runs
                .iter()
                .map(|pts| crate::tin::Breakline { name: name.to_string(), pts: pts.clone(), ..crate::tin::Breakline::default() })
                .collect(),
            info: json!({ "line": line, "off": self.off, "inside": false }),
            overlay: true,
            ..crate::grading::Patch::default()
        }
    }
}
/// `breaklineItem(f).patch(surf)` on a TIN.
pub fn breakline_item_on(f: &Feature, surf: &Surface) -> Option<BreaklinePatch> {
    breakline_item(f, |x, y| surf.elevation_at(x, y, 1e-6))
}

// ---- feature lines in DXF / DWG (0.6 WL.24) ----
pub const CAD_TAG: &str = "CCFL3D 1";
pub const CAD_MAX_ARCS: usize = 500;

/// A feature line as a 3D polyline with CivilCraft's extended data.
#[derive(Clone, Debug, PartialEq)]
pub struct CadPolyline {
    pub pts: Vec<P3>,
    pub closed: bool,
    /// `xdata.CADCRAFT`: `[[code, value], ...]`
    pub xdata: Vec<Value>,
    pub arcs_left: usize,
}
/// `cadPolyline(f)`.
pub fn cad_polyline(f: &Feature) -> CadPolyline {
    let flat = flatten_feature(f);
    let mut pts: Vec<P3> = flat.iter().map(|p| P3 { x: p.x, y: p.y, z: p.z }).collect();
    if f.closed && pts.len() > 1 {
        pts.pop();
    }
    let use_ = if USES.contains(&f.use_.as_str()) { f.use_.as_str() } else { "eg" };
    let mut items: Vec<Value> = vec![
        json!([1000, CAD_TAG]),
        json!([1000, slice16(&f.name, 120)]),
        json!([1000, format!("{}|{}{}", use_, if f.closed { 1 } else { 0 }, if f.construction { "|c" } else { "" })]),
    ];
    let (mut arcs, mut left) = (0usize, 0usize);
    for (k, p) in flat.iter().enumerate() {
        let Ok(v) = usize::try_from(p.v) else { continue };
        let b = bulge(f, v);
        if ok_bulge(Some(b)) == 0.0 || k + 1 == flat.len() {
            continue;
        }
        let mut m = 0usize;
        while flat.get(k + 1 + m).is_some_and(|q| q.v < 0) {
            m += 1;
        }
        if arcs >= CAD_MAX_ARCS {
            left += 1;
            continue;
        }
        items.push(json!([1040, k]));
        items.push(json!([1040, m]));
        items.push(json!([1040, crate::js::jnum(b)]));
        arcs += 1;
    }
    CadPolyline { pts, closed: f.closed, xdata: items, arcs_left: left }
}

/// `featureFromCad(vertices, closed, xdata, units)`: a 3D polyline's vertices (`[{x, y, z}]`) and `xdata.CADCRAFT`
/// (`[[code, value], ...]`) as a feature line (checked as a project file is), or None when CivilCraft did not write it.
pub fn feature_from_cad(vertices: &Value, closed: bool, xdata: &Value, units: &str) -> Option<Feature> {
    let it = xdata.get("CADCRAFT")?.as_array()?;
    let verts = vertices.as_array()?;
    let code = |q: usize| it.get(q).and_then(|e| e.get(0)).and_then(Value::as_f64);
    if code(0) != Some(1000.0) || it.first()?.get(1).and_then(Value::as_str) != Some(CAD_TAG) || verts.len() < 2 {
        return None;
    }
    let name = if code(1) == Some(1000.0) { crate::js::string_of(it.get(1)?.get(1)) } else { String::new() };
    let third: Vec<String> =
        if code(2) == Some(1000.0) { crate::js::string_of(it.get(2)?.get(1)).split('|').map(str::to_string).collect() } else { Vec::new() };
    let (use_, cl, cons) = (third.first().cloned(), third.get(1).cloned(), third.get(2).cloned());
    let mut arcs: std::collections::HashMap<usize, (f64, f64)> = std::collections::HashMap::new();
    let mut q = 3;
    while q + 2 < it.len() {
        let num = |i: usize| if code(i) == Some(1040.0) { crate::js::number(it.get(i).and_then(|e| e.get(1))) } else { f64::NAN };
        let (k, m, b) = (num(q), num(q + 1), num(q + 2));
        if crate::js::is_integer(k) && crate::js::is_integer(m) && k >= 0.0 && m >= 0.0 && m < 10000.0 && ok_bulge(Some(b)) != 0.0 {
            if let Some(ku) = crate::js::usize_of(k) {
                arcs.insert(ku, (m, b));
            }
        }
        q += 3;
    }
    let mut pts: Vec<Value> = Vec::new();
    let mut k = 0usize;
    while k < verts.len() {
        let v = &verts[k];
        let mut p = Map::new();
        for c in ["x", "y", "z"] {
            if let Some(x) = v.get(c) {
                p.insert(c.into(), x.clone());
            }
        }
        if let Some(&(m, b)) = arcs.get(&k) {
            let mu = crate::js::usize_of(m).unwrap_or(0);
            if k + mu < verts.len() {
                p.insert("b".into(), crate::js::jnum(b));
                pts.push(Value::Object(p));
                k += mu + 1;
                continue;
            }
        }
        pts.push(Value::Object(p));
        k += 1;
    }
    let is_closed = cl.as_deref() == Some("1") || (cl.is_none() && closed);
    let mut o = Map::new();
    o.insert("name".into(), json!(name));
    o.insert("pts".into(), Value::Array(pts));
    o.insert("closed".into(), json!(is_closed));
    if let Some(u) = use_ {
        o.insert("use".into(), json!(u));
    }
    if cons.as_deref() == Some("c") {
        o.insert("construction".into(), json!(true));
    }
    clean_feature(&Value::Object(o), units)
}

// ---- crossing an alignment (0.6 WL.24) ----
/// `crossArcElement(e, A)`: where a feature line's ARC segment crosses one alignment element, `[(t along the arc, sta)]`.
pub fn cross_arc_element(e: &Element, a: &Arc) -> Vec<(f64, f64)> {
    let mut out = Vec::new();
    match e {
        Element::Line { p0, p1, sta, len, .. } => {
            let (dx, dy) = (p1.x - p0.x, p1.y - p0.y);
            let (fx, fy) = (p0.x - a.cx, p0.y - a.cy);
            let aa = dx * dx + dy * dy;
            let b = 2.0 * (fx * dx + fy * dy);
            let c = fx * fx + fy * fy - a.r * a.r;
            let disc = b * b - 4.0 * aa * c;
            if aa < 1e-24 || disc < 0.0 {
                return out;
            }
            let sq = disc.sqrt();
            let ws = if disc == 0.0 { vec![-b / (2.0 * aa)] } else { vec![(-b - sq) / (2.0 * aa), (-b + sq) / (2.0 * aa)] };
            for w in ws {
                if w < -1e-12 || w > 1.0 + 1e-12 {
                    continue;
                }
                let (x, y) = (p0.x + w * dx, p0.y + w * dy);
                if let Some(u) = arc_frac(a, (y - a.cy).jatan2(x - a.cx)) {
                    out.push((u, sta + min(1.0, max(0.0, w)) * len));
                }
            }
            out
        }
        Element::Arc(e) => {
            let (dx, dy) = (e.c.x - a.cx, e.c.y - a.cy);
            let d = hypot(dx, dy);
            if d < 1e-12 || d > a.r + e.r + 1e-12 || d < (a.r - e.r).abs() - 1e-12 {
                return out;
            }
            let along = (a.r * a.r - e.r * e.r + d * d) / (2.0 * d);
            let h = max(0.0, a.r * a.r - along * along).sqrt();
            let (mx, my) = (a.cx + (along * dx) / d, a.cy + (along * dy) / d);
            let sides: &[f64] = if h < 1e-12 { &[0.0] } else { &[-1.0, 1.0] };
            for &s in sides {
                let x = mx - (s * h * dy) / d;
                let y = my + (s * h * dx) / d;
                let Some(u) = arc_frac(a, (y - a.cy).jatan2(x - a.cx)) else { continue };
                let mut sw = (((y - e.c.y).jatan2(x - e.c.x) - e.a0) * if e.ccw { 1.0 } else { -1.0 }) % TAU;
                if sw < 0.0 {
                    sw += TAU;
                }
                if sw > e.delta + 1e-12 {
                    if TAU - sw < 1e-12 {
                        sw = 0.0;
                    } else {
                        continue;
                    }
                }
                out.push((u, e.sta + min(sw, e.delta) * e.r));
            }
            out
        }
        Element::Spiral(_) => out,
    }
}

#[allow(dead_code)]
fn _p2(_: P2) {}
