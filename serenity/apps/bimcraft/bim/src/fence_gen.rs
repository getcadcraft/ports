//! `app/fence/index.js` of BimCraft 0.17.0 (the fence generator, 0.10 SU.1814b, lib/fence): host-free; units are the caller's (metres or
//! feet). Defaults are labelled usual choices, a designer sets the real ones, and local rules limit a fence's height.
//!
//! * [`defaults`], [`clean`]: the checked record of an untrusted one (a saved project).
//! * [`path_segs`], [`carry_gates`]: the path's pieces (line, arc by bulge, smooth curve) and the gates of a reshaped record (MW.377).
//! * [`build`]: the layout on the ground: posts at the ends, at every vertex (a corner post when the path turns by `cornerDeg` or more), at
//!   both edges of every gate and at equal spacing between those; raked or stepped panels, rails, pickets, gates, problems. Ground comes
//!   from `zat` (`x, y` → height, `None` = none there; no `zat` = level 0).
//! * [`schedule`], [`schedule_csv`], [`plan_items`], [`ifc_model`], [`pickets`], [`parts`]: what a host reads from a layout.
//! * [`type_from_item`], [`type_from_file`]: a record patch from a Library fence type.
//!
//! A layout is JSON (the shape of `layoutMm`'s input, in the caller's units). The Library picker's `libraryTypes` / `loadLibraryType`
//! (network fetches) are not here.

#![allow(clippy::arithmetic_side_effects)]

use std::cell::Cell;
use std::collections::HashMap;

use serde_json::{Map, Value as J, json};

use crate::js;
use crate::jsv::{get, jnum, num, sval, truthy};

pub const STYLES: [&str; 3] = ["panel", "rails", "pickets"];
pub const TERRAIN: [&str; 2] = ["raked", "stepped"];
pub const KINDS: [&str; 4] = ["end", "line", "corner", "gate"];
/// `FENCE_LAYERS`: `[layer, catalog key, colour]`
pub const FENCE_LAYERS: [(&str, &str, i64); 3] =
    [("C-FENC-POST", "fc.layer.post", 3), ("C-FENC", "fc.layer.run", 3), ("C-FENC-GATE", "fc.layer.gate", 4)];
pub const MAX_POSTS: usize = 5000;
const EPS: f64 = 1e-9;
const D2R180: f64 = 180.0;
/// the most posts a path is worked out for (the JavaScript would go on until memory ran out); `toomany` is reported past `MAX_POSTS`
const NODE_CAP: usize = 10_000_000;

fn fin(v: Option<&J>) -> Option<f64> {
    match v {
        Some(J::Number(n)) => n.as_f64().filter(|x| x.is_finite()),
        _ => None,
    }
}
/// `str(v, n)`: text with control characters made spaces, cut to n UTF-16 units
fn str_of(v: Option<&J>, n: usize) -> String {
    let s: String = match v {
        None | Some(J::Null) => String::new(),
        Some(x) => sval(Some(x)),
    };
    let s: String = s.chars().map(|c| if (c as u32) < 0x20 || c as u32 == 0x7f { ' ' } else { c }).collect();
    js::slice16(&s, n)
}
/// `Math.hypot(a, b)` as V8 computes it
fn hyp(a: f64, b: f64) -> f64 {
    crate::draw::m::hypot(a, b)
}
fn r6(v: f64) -> f64 {
    js::round(v * 1e6) / 1e6
}

/// `defaults(units)`
pub fn defaults(units: &str) -> J {
    let m = units == "m";
    let c = |a: f64, b: f64| jnum(if m { a } else { b });
    json!({
        "height": c(1.8, 6.0), "postSize": c(0.1, 0.33), "postSpacing": c(2.4, 8.0), "embed": c(0.6, 2.0), "gap": c(0.05, 0.15), "maxGap": c(0.15, 0.5),
        "panelThk": c(0.03, 0.1), "rails": 2, "railSize": c(0.05, 0.17), "picketW": c(0.09, 0.3), "picketGap": c(0.01, 0.03), "gateWidth": c(1.0, 3.5),
        "doubleFrom": c(1.8, 6.0), "cornerDeg": 20, "chordTol": c(0.03, 0.1), "terrain": "raked", "style": "panel",
    })
}
fn dnum(d: &J, k: &str) -> f64 {
    num(get(d, k))
}

/// A gate of a record: station from the start, width, name.
#[derive(Clone, Debug, PartialEq)]
pub struct Gate {
    pub s: f64,
    pub width: f64,
    pub name: String,
}
/// A checked fence record.
#[derive(Clone, Debug, PartialEq)]
pub struct Rec {
    pub id: String,
    pub name: String,
    pub pts: Vec<[f64; 2]>,
    pub closed: bool,
    pub bulges: Vec<f64>,
    pub smooth: bool,
    pub style: String,
    pub terrain: String,
    pub height: f64,
    pub post_size: f64,
    pub post_spacing: f64,
    pub embed: f64,
    pub gap: f64,
    pub max_gap: f64,
    pub panel_thk: f64,
    pub rails: i64,
    pub rail_size: f64,
    pub picket_w: f64,
    pub picket_gap: f64,
    pub corner_deg: f64,
    pub chord_tol: f64,
    pub double_from: f64,
    pub gates: Vec<Gate>,
    pub type_name: String,
    pub type_ref: String,
}
impl Rec {
    pub fn to_json(&self) -> J {
        json!({
            "id": self.id, "name": self.name, "pts": self.pts.iter().map(|p| json!({ "x": jnum(p[0]), "y": jnum(p[1]) })).collect::<Vec<_>>(), "closed": self.closed,
            "bulges": self.bulges.iter().map(|b| jnum(*b)).collect::<Vec<_>>(), "smooth": self.smooth, "style": self.style, "terrain": self.terrain,
            "height": jnum(self.height), "postSize": jnum(self.post_size), "postSpacing": jnum(self.post_spacing), "embed": jnum(self.embed), "gap": jnum(self.gap),
            "maxGap": jnum(self.max_gap), "panelThk": jnum(self.panel_thk), "rails": self.rails, "railSize": jnum(self.rail_size), "picketW": jnum(self.picket_w),
            "picketGap": jnum(self.picket_gap), "cornerDeg": jnum(self.corner_deg), "chordTol": jnum(self.chord_tol), "doubleFrom": jnum(self.double_from),
            "gates": self.gates.iter().map(|g| json!({ "s": jnum(g.s), "width": jnum(g.width), "name": g.name })).collect::<Vec<_>>(), "type": self.type_name, "typeRef": self.type_ref,
        })
    }
}
fn is_hex_id(s: &str) -> bool {
    (8..=40).contains(&s.chars().count()) && s.chars().all(|c| c.is_ascii_hexdigit() || c == '-')
}
/// `clean(rec, units)`: a checked record or `None` (untrusted: a saved project)
pub fn clean(rec: &J, units: &str) -> Option<Rec> {
    if !rec.is_object() {
        return None;
    }
    let id = sval(get(rec, "id"));
    let digits = id.strip_prefix("fc")?;
    if !(1..=9).contains(&digits.len()) || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let pts: Vec<[f64; 2]> = get(rec, "pts")
        .and_then(J::as_array)
        .map(|a| {
            a.iter()
                .take(5000)
                .filter_map(|q| if q.is_object() { Some([fin(q.get("x"))?, fin(q.get("y"))?]) } else { None })
                .filter(|q| q[0].abs() < 1e9 && q[1].abs() < 1e9)
                .collect()
        })
        .unwrap_or_default();
    let closed = get(rec, "closed") == Some(&J::Bool(true));
    let n_seg = if closed { pts.len() as i64 } else { pts.len() as i64 - 1 };
    let smooth_in = get(rec, "smooth") == Some(&J::Bool(true));
    let bulges: Vec<f64> = match get(rec, "bulges") {
        Some(J::Array(b)) if !smooth_in => {
            (0..n_seg.max(0) as usize).map(|i| fin(b.get(i)).filter(|v| v.abs() <= 1.0).unwrap_or(0.0)).collect()
        }
        _ => vec![],
    };
    if pts.len() < if closed { 3 } else { 2 } {
        return None;
    }
    let d = defaults(units);
    let pos = |k: &str, max: f64| fin(get(rec, k)).filter(|v| *v > 0.0 && *v <= max).unwrap_or(dnum(&d, k));
    let nn = |k: &str, max: f64| fin(get(rec, k)).filter(|v| *v >= 0.0 && *v <= max).unwrap_or(dnum(&d, k));
    let mut gates: Vec<Gate> = get(rec, "gates")
        .and_then(J::as_array)
        .map(|a| {
            a.iter()
                .take(200)
                .filter(|g| g.is_object())
                .filter_map(|g| {
                    let (s, w) = (fin(g.get("s"))?, fin(g.get("width"))?);
                    if s >= 0.0 && w > 0.0 && w < 1e3 { Some(Gate { s, width: w, name: str_of(g.get("name"), 60) }) } else { None }
                })
                .collect()
        })
        .unwrap_or_default();
    gates.sort_by(|a, b| js::num_cmp(a.s, b.s));
    let name = str_of(get(rec, "name"), 120);
    let style = sval(get(rec, "style"));
    let terrain = sval(get(rec, "terrain"));
    let is_str = |k: &str| matches!(get(rec, k), Some(J::String(_)));
    let rails = match fin(get(rec, "rails")) {
        Some(v) if v == v.trunc() && (1.0..=8.0).contains(&v) => v as i64,
        _ => num(get(&d, "rails")) as i64,
    };
    let type_ref = {
        let t = match get(rec, "typeRef") {
            None | Some(J::Null) => String::new(),
            Some(v) => sval(Some(v)),
        };
        if is_hex_id(&t) { t } else { String::new() }
    };
    Some(Rec {
        name: if name.is_empty() { id.clone() } else { name },
        smooth: smooth_in && pts.len() >= 3,
        bulges: if bulges.iter().any(|b| *b != 0.0) { bulges } else { vec![] },
        style: if is_str("style") && STYLES.contains(&style.as_str()) { style } else { sval(get(&d, "style")) },
        terrain: if is_str("terrain") && TERRAIN.contains(&terrain.as_str()) { terrain } else { sval(get(&d, "terrain")) },
        height: pos("height", 100.0),
        post_size: pos("postSize", 10.0),
        post_spacing: pos("postSpacing", 1000.0),
        embed: nn("embed", 100.0),
        gap: nn("gap", 100.0),
        max_gap: nn("maxGap", 100.0),
        panel_thk: pos("panelThk", 10.0),
        rails,
        rail_size: pos("railSize", 10.0),
        picket_w: pos("picketW", 10.0),
        picket_gap: nn("picketGap", 10.0),
        corner_deg: nn("cornerDeg", 180.0),
        chord_tol: pos("chordTol", 100.0),
        double_from: pos("doubleFrom", 1000.0),
        gates,
        type_name: str_of(get(rec, "type"), 120),
        type_ref,
        pts,
        closed,
        id,
    })
}

type P2 = [f64; 2];
fn lerp(a: P2, b: P2, f: f64) -> P2 {
    [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f]
}
#[derive(Clone, Debug)]
enum Shape {
    Line { h: f64 },
    Arc { cx: f64, cy: f64, r: f64, a0: f64, th: f64 },
    Spline { tab: Vec<[f64; 3]> },
}
/// One path segment: its ends, its length along it, whether it is curved; `pt(f)` (f 0..1 of the length) and `tan(f)` (heading, radians).
#[derive(Clone, Debug)]
pub struct Seg {
    pub a: P2,
    pub b: P2,
    pub l: f64,
    pub curved: bool,
    pub s0: f64,
    shape: Shape,
}
fn line_seg(a: P2, b: P2) -> Seg {
    Seg { a, b, l: hyp(b[0] - a[0], b[1] - a[1]), curved: false, s0: 0.0, shape: Shape::Line { h: (b[1] - a[1]).atan2(b[0] - a[0]) } }
}
fn arc_seg(a: P2, b: P2, bulge: f64) -> Seg {
    let c = hyp(b[0] - a[0], b[1] - a[1]);
    let th = 4.0 * bulge.atan();
    if c < EPS || th.abs() < 1e-9 {
        return line_seg(a, b);
    }
    let r = c / (2.0 * (th / 2.0).sin().abs());
    let (ux, uy) = ((b[0] - a[0]) / c, (b[1] - a[1]) / c);
    let d = (c / 2.0) / (th / 2.0).tan();
    let cx = (a[0] + b[0]) / 2.0 - uy * d;
    let cy = (a[1] + b[1]) / 2.0 + ux * d;
    let a0 = (a[1] - cy).atan2(a[0] - cx);
    Seg { a, b, l: r * th.abs(), curved: true, s0: 0.0, shape: Shape::Arc { cx, cy, r, a0, th } }
}
fn spline_seg(p0: P2, p1: P2, p2: P2, p3: P2) -> Seg {
    const N: usize = 48;
    let q = |t: f64| -> P2 {
        let (t2, t3) = (t * t, t * t * t);
        let w = |a: f64, b: f64, c: f64, d: f64| {
            0.5 * ((2.0 * b) + (-a + c) * t + (2.0 * a - 5.0 * b + 4.0 * c - d) * t2 + (-a + 3.0 * b - 3.0 * c + d) * t3)
        };
        [w(p0[0], p1[0], p2[0], p3[0]), w(p0[1], p1[1], p2[1], p3[1])]
    };
    let mut tab: Vec<[f64; 3]> = vec![[p1[0], p1[1], 0.0]];
    for i in 1..=N {
        let p = q(i as f64 / N as f64);
        let o = tab[i - 1];
        tab.push([p[0], p[1], o[2] + hyp(p[0] - o[0], p[1] - o[1])]);
    }
    let l = tab[N][2];
    Seg { a: p1, b: p2, l, curved: true, s0: 0.0, shape: Shape::Spline { tab } }
}
impl Seg {
    fn find(tab: &[[f64; 3]], l: f64, f: f64) -> ([f64; 3], [f64; 3], f64) {
        let n = tab.len() - 1;
        let s = f * l;
        let mut i = 1;
        while i < n && tab[i][2] < s {
            i += 1;
        }
        let (a, b) = (tab[i - 1], tab[i]);
        let u = if b[2] - a[2] > 0.0 { (s - a[2]) / (b[2] - a[2]) } else { 0.0 };
        (a, b, u)
    }
    /// the point `f` (0..1) of the way along
    pub fn pt(&self, f: f64) -> P2 {
        match &self.shape {
            Shape::Line { .. } => lerp(self.a, self.b, f),
            Shape::Arc { cx, cy, r, a0, th } => {
                if f <= 0.0 {
                    self.a
                } else if f >= 1.0 {
                    self.b
                } else {
                    [cx + r * (a0 + th * f).cos(), cy + r * (a0 + th * f).sin()]
                }
            }
            Shape::Spline { tab } => {
                if f <= 0.0 {
                    self.a
                } else if f >= 1.0 {
                    self.b
                } else {
                    let (a, b, u) = Seg::find(tab, self.l, f);
                    [a[0] + (b[0] - a[0]) * u, a[1] + (b[1] - a[1]) * u]
                }
            }
        }
    }
    /// the heading (radians) `f` of the way along
    pub fn tan(&self, f: f64) -> f64 {
        match &self.shape {
            Shape::Line { h } => *h,
            Shape::Arc { a0, th, .. } => a0 + th * f + if *th > 0.0 { 1.0 } else { -1.0 } * std::f64::consts::PI / 2.0,
            Shape::Spline { tab } => {
                let (a, b, _) = Seg::find(tab, self.l, js::min(1.0, js::max(0.0, f)));
                (b[1] - a[1]).atan2(b[0] - a[0])
            }
        }
    }
    /// the arc's centre, radius, start angle and sweep (`None` for a line or a smooth piece)
    pub fn arc(&self) -> Option<(f64, f64, f64, f64, f64)> {
        match &self.shape {
            Shape::Arc { cx, cy, r, a0, th } => Some((*cx, *cy, *r, *a0, *th)),
            _ => None,
        }
    }
}
/// What `pathSegs` reads of a record: its points, whether closed, smooth, and the bulges.
pub struct PathRec {
    pub pts: Vec<P2>,
    pub closed: bool,
    pub smooth: bool,
    pub bulges: Vec<f64>,
}
impl PathRec {
    pub fn from_rec(r: &Rec) -> PathRec {
        PathRec { pts: r.pts.clone(), closed: r.closed, smooth: r.smooth, bulges: r.bulges.clone() }
    }
    /// from a record's JSON, as `pathSegs({ ...r, bulges: r.bulges || [] })` reads it
    pub fn from_json(r: &J) -> PathRec {
        PathRec {
            pts: get(r, "pts")
                .and_then(J::as_array)
                .map(|a| a.iter().map(|q| [num(q.get("x")), num(q.get("y"))]).collect())
                .unwrap_or_default(),
            closed: truthy(get(r, "closed")),
            smooth: truthy(get(r, "smooth")),
            bulges: get(r, "bulges").and_then(J::as_array).map(|a| a.iter().map(|b| num(Some(b))).collect()).unwrap_or_default(),
        }
    }
}
/// `pathSegs(r)`: the pieces of a clean record's path
pub fn path_segs(r: &PathRec) -> Vec<Seg> {
    let n = r.pts.len() as i64;
    let mut out = Vec::new();
    let cnt = if r.closed { n } else { n - 1 };
    for i in 0..cnt {
        let (a, b) = (r.pts[i as usize], r.pts[((i + 1) % n) as usize]);
        if hyp(b[0] - a[0], b[1] - a[1]) <= EPS {
            continue;
        }
        if r.smooth {
            let p = |k: i64| -> P2 { if r.closed { r.pts[(((k % n) + n) % n) as usize] } else { r.pts[k.max(0).min(n - 1) as usize] } };
            out.push(spline_seg(p(i - 1), a, b, p(i + 2)));
        } else {
            let bl = r.bulges.get(i as usize).copied().unwrap_or(0.0);
            out.push(if !r.bulges.is_empty() && bl != 0.0 && !bl.is_nan() { arc_seg(a, b, bl) } else { line_seg(a, b) });
        }
    }
    out
}

/// `carryGates(old, next, how)` (MW.377): the gates of a record that is being reshaped; each keeps its distance from the start of the
/// segment it stands on. `how`: `{ insert: k }` = a point was added as point k; `{ remove: k }` = point k was taken out.
pub fn carry_gates(old: &J, next: &J, how: &J) -> J {
    let starts = |r: &J| -> Vec<(f64, f64)> {
        let mut s = 0.0;
        path_segs(&PathRec::from_json(r))
            .iter()
            .map(|g| {
                let a = (s, g.l);
                s += g.l;
                a
            })
            .collect()
    };
    let (was, now) = (starts(old), starts(next));
    let set = |k: &str| match get(how, k) {
        None | Some(J::Null) => None,
        Some(v) => Some(num(Some(v))),
    };
    let (insert, remove) = (set("insert"), set("remove"));
    get(old, "gates")
        .and_then(J::as_array)
        .map(|gs| {
            J::Array(
                gs.iter()
                    .map(|g| {
                        let gs_ = num(get(g, "s"));
                        let mut j = 0usize;
                        while j + 1 < was.len() && gs_ >= was[j + 1].0 - 1e-7 {
                            j += 1;
                        }
                        let Some(w) = was.get(j) else { return g.clone() };
                        if now.is_empty() {
                            return g.clone();
                        }
                        let mut d = gs_ - w.0;
                        let mut k = j as f64;
                        if let Some(ins) = insert {
                            if j as f64 >= ins {
                                k = j as f64 + 1.0;
                            }
                        }
                        if let Some(rem) = remove {
                            if rem == 0.0 {
                                k = js::max(0.0, j as f64 - 1.0);
                            } else if j as f64 >= rem {
                                k = j as f64 - 1.0;
                                if j as f64 == rem {
                                    d += was.get(j.wrapping_sub(1)).map_or(f64::NAN, |x| x.1);
                                }
                            }
                        }
                        let idx = js::min(k, now.len() as f64 - 1.0);
                        let mut o: Map<String, J> = g.as_object().cloned().unwrap_or_default();
                        o.insert("s".into(), jnum(now.get(idx as usize).map_or(f64::NAN, |x| x.0) + d));
                        J::Object(o)
                    })
                    .collect(),
            )
        })
        .unwrap_or(J::Array(vec![]))
}

#[derive(Clone, Copy, Default)]
struct Mand {
    vertex: Option<i64>,
    gate: bool,
}
fn zero_stats(length: f64) -> J {
    json!({ "length": jnum(length), "spans": 0, "steps": 0, "postsByKind": {}, "panelArea": 0, "railLength": 0, "pickets": 0, "maxGap": 0, "minGap": 0 })
}
fn p3(x: f64, y: f64, z: f64) -> J {
    json!({ "x": jnum(x), "y": jnum(y), "z": jnum(z) })
}
struct Panel {
    id: String,
    a: [f64; 3],
    b: [f64; 3],
    height: f64,
    len: f64,
    plan: f64,
    gap_max: f64,
    gap_min: f64,
    curve: Option<Vec<[f64; 3]>>,
}
/// The ground under (x, y): a height, or `None` (none there).
pub type ZAt<'a> = Option<&'a dyn Fn(f64, f64) -> Option<f64>>;

/// `build(rec, { zAt, units })`: the fence of one record on the ground (see the header). Never fails on a clean record; the layout is JSON
/// `{ posts, panels, rails, gates, stats, problems }`.
pub fn build(rec: &J, zat: ZAt, units: &str) -> J {
    let mut problems: Vec<J> = Vec::new();
    let Some(r) = clean(rec, units) else {
        problems.push(json!({ "code": "record" }));
        return json!({ "posts": [], "panels": [], "rails": [], "gates": [], "stats": zero_stats(0.0), "problems": problems });
    };
    let mut segs = path_segs(&PathRec::from_rec(&r));
    let mut total = 0.0;
    for g in segs.iter_mut() {
        g.s0 = total;
        total += g.l;
    }
    let big_l = total;
    if segs.is_empty() {
        problems.push(json!({ "code": "short" }));
        return json!({ "posts": [], "panels": [], "rails": [], "gates": [], "stats": zero_stats(0.0), "problems": problems });
    }
    let at = |s: f64| -> P2 {
        let g = segs.iter().find(|q| s <= q.s0 + q.l + 1e-7).unwrap_or(&segs[segs.len() - 1]);
        g.pt(js::min(1.0, js::max(0.0, (s - g.s0) / g.l)))
    };
    let nsegs = segs.len();
    let defl = |i: usize| -> f64 {
        let (a, b) = (&segs[(i + nsegs - 1) % nsegs], &segs[i % nsegs]);
        let (t1, t2) = (a.tan(1.0), b.tan(0.0));
        let mut d = (t2 - t1).abs() * D2R180 / std::f64::consts::PI % 360.0;
        if d > 180.0 {
            d = 360.0 - d;
        }
        d
    };
    // mandatory stations: ends, vertices, gate edges
    let mut mand: HashMap<u64, Mand> = HashMap::new();
    let key = |s: f64| (r6(s) + 0.0).to_bits();
    let mut mark = |s: f64, vertex: Option<i64>, gate: bool| {
        let e = mand.entry(key(s)).or_default();
        if vertex.is_some() {
            e.vertex = vertex;
        }
        if gate {
            e.gate = true;
        }
    };
    mark(0.0, Some(0), false);
    mark(big_l, Some(if r.closed { 0 } else { nsegs as i64 }), false);
    for (i, g) in segs.iter().enumerate() {
        if i > 0 {
            mark(g.s0, Some(i as i64), false);
        }
    }
    let mut gates: Vec<Gate> = Vec::new();
    for g in &r.gates {
        let seg = segs.iter().find(|q| g.s >= q.s0 - 1e-7 && g.s + g.width <= q.s0 + q.l + 1e-7);
        let Some(seg) = seg else {
            let cv = segs.iter().any(|q| g.s < q.s0 + q.l - 1e-7 && g.s + g.width > q.s0 + 1e-7 && q.curved);
            problems.push(json!({ "code": if cv { "gate.curve" } else { "gate.span" }, "s": jnum(g.s), "name": g.name }));
            continue;
        };
        if seg.curved {
            problems.push(json!({ "code": "gate.curve", "s": jnum(g.s), "name": g.name }));
            continue;
        }
        if gates.iter().any(|o| g.s < o.s + o.width - 1e-7 && o.s < g.s + g.width - 1e-7) {
            problems.push(json!({ "code": "gate.overlap", "s": jnum(g.s), "name": g.name }));
            continue;
        }
        gates.push(g.clone());
        mark(g.s, None, true);
        mark(g.s + g.width, None, true);
    }
    let mut st: Vec<f64> = mand.keys().map(|k| f64::from_bits(*k)).collect();
    st.sort_by(|a, b| js::num_cmp(*a, *b));
    // posts at stations, with equal bays between the mandatory ones (never a gate span)
    let gate_at = |a: f64, b: f64| gates.iter().position(|g| (g.s - a).abs() < 1e-6 && (g.s + g.width - b).abs() < 1e-6);
    let kind_of = |s: f64| -> &'static str {
        let Some(m) = mand.get(&key(s)) else { return "line" };
        if m.gate {
            return "gate";
        }
        if let Some(v) = m.vertex {
            if !r.closed && (v == 0 || v == nsegs as i64) {
                return "end";
            }
            let i = if v == nsegs as i64 { 0 } else { v as usize };
            return if defl(i) >= r.corner_deg { "corner" } else { "line" };
        }
        "line"
    };
    struct Span {
        s0: f64,
        s1: f64,
        gate: Option<usize>,
    }
    let mut nodes: Vec<f64> = Vec::new();
    let mut spans: Vec<Span> = Vec::new();
    let dev_of = |s0: f64, s1: f64| -> f64 {
        let (a, b) = (at(s0), at(s1));
        let c0 = hyp(b[0] - a[0], b[1] - a[1]);
        let c = if c0 == 0.0 || c0.is_nan() { 1.0 } else { c0 };
        let mut m = 0.0;
        for k in 1..4 {
            let p = at(s0 + (s1 - s0) * k as f64 / 4.0);
            m = js::max(m, ((p[0] - a[0]) * (b[1] - a[1]) - (p[1] - a[1]) * (b[0] - a[0])).abs() / c);
        }
        m
    };
    let dev = |a: f64, b: f64, n: usize| -> f64 {
        let mut m = 0.0;
        for k in 0..n {
            m = js::max(m, dev_of(a + (b - a) * k as f64 / n as f64, a + (b - a) * (k + 1) as f64 / n as f64));
        }
        m
    };
    for w in st.windows(2) {
        let (a, b) = (w[0], w[1]);
        if b - a < EPS {
            continue;
        }
        if let Some(gi) = gate_at(a, b) {
            nodes.push(a);
            spans.push(Span { s0: a, s1: b, gate: Some(gi) });
            continue;
        }
        let nf = js::max(1.0, ((b - a) / r.post_spacing - 1e-9).ceil());
        if !(nf.is_finite()) || nodes.len() as f64 + nf > NODE_CAP as f64 {
            nodes.resize(NODE_CAP, 0.0);
            break;
        }
        let mut n = nf as usize;
        if r.style == "panel" && segs.iter().any(|q| q.curved && a >= q.s0 - 1e-7 && b <= q.s0 + q.l + 1e-7) {
            let n0 = n;
            while n < 400 && dev(a, b, n) > r.chord_tol + 1e-9 {
                n += 1;
            }
            if n > n0 {
                problems.push(json!({ "code": "chord.tight", "s": jnum(a), "from": n0, "to": n, "tol": jnum(r.chord_tol) }));
            }
        }
        for k in 0..n {
            nodes.push(a + ((b - a) * k as f64) / n as f64);
            spans.push(Span { s0: a + ((b - a) * k as f64) / n as f64, s1: a + ((b - a) * (k + 1) as f64) / n as f64, gate: None });
        }
    }
    nodes.push(big_l);
    if nodes.len() > MAX_POSTS {
        problems.push(json!({ "code": "toomany", "posts": nodes.len() }));
        return json!({ "posts": [], "panels": [], "rails": [], "gates": [], "stats": zero_stats(big_l), "problems": problems });
    }
    let off = Cell::new(0usize);
    let z_of = |x: f64, y: f64| -> Option<f64> {
        let z = match zat {
            Some(f) => f(x, y),
            None => Some(0.0),
        };
        match z {
            Some(v) if v.is_finite() => Some(v),
            _ => {
                off.set(off.get() + 1);
                None
            }
        }
    };
    let ground_raw: Vec<Option<f64>> = nodes
        .iter()
        .map(|n| {
            let p = at(*n);
            z_of(p[0], p[1])
        })
        .collect();
    let mut last = ground_raw.iter().find_map(|z| *z).unwrap_or(0.0);
    let ground: Vec<f64> = ground_raw
        .iter()
        .map(|z| match z {
            Some(v) => {
                last = *v;
                *v
            }
            None => last,
        })
        .collect();
    if off.get() > 0 {
        problems.push(json!({ "code": "ground.off", "count": off.get() }));
    }
    let closed_last: i64 = if r.closed { nodes.len() as i64 - 1 } else { -1 };
    let (mut max_gap, mut min_gap, mut steps, mut rail_len, mut pickets_n, mut area) = (0.0f64, f64::INFINITY, 0usize, 0.0, 0.0f64, 0.0);
    let mut top: Vec<f64> = vec![f64::NEG_INFINITY; nodes.len()];
    let mut panels: Vec<Panel> = Vec::new();
    let mut rails: Vec<J> = Vec::new();
    let mut gates_out: Vec<J> = Vec::new();
    for (i, sp) in spans.iter().enumerate() {
        let (a, b) = (at(sp.s0), at(sp.s1));
        let (za, zb) = (ground[i], ground[i + 1]);
        let len = sp.s1 - sp.s0;
        let gr: Vec<f64> = (0..=6)
            .map(|k| {
                let p = at(sp.s0 + (sp.s1 - sp.s0) * k as f64 / 6.0);
                z_of(p[0], p[1]).unwrap_or(za + (zb - za))
            })
            .collect();
        if let Some(gi) = sp.gate {
            let bz = js::max(za, zb) + r.gap;
            let (nx, ny) = (-(b[1] - a[1]) / len, (b[0] - a[0]) / len);
            let gname = gates.get(gi).map(|g| g.name.clone()).unwrap_or_default();
            gates_out.push(json!({
                "id": format!("{}-g{}", r.id, gates_out.len() + 1), "name": gname, "a": p3(a[0], a[1], bz), "b": p3(b[0], b[1], bz), "width": jnum(len), "height": jnum(r.height),
                "leaves": if len >= r.double_from { 2 } else { 1 }, "normal": { "x": jnum(nx), "y": jnum(ny) },
            }));
            top[i] = js::max(top[i], bz + r.height);
            top[i + 1] = js::max(top[i + 1], bz + r.height);
            continue;
        }
        let (ba, bb) = if r.terrain == "stepped" {
            let m = gr.iter().fold(f64::NEG_INFINITY, |m, v| js::max(m, *v)) + r.gap;
            (m, m)
        } else {
            (za + r.gap, zb + r.gap)
        };
        let gaps: Vec<f64> = gr.iter().enumerate().map(|(k, g)| (ba + (bb - ba) * (k as f64 / 6.0)) - g).collect();
        let g_max = gaps.iter().fold(f64::NEG_INFINITY, |m, v| js::max(m, *v));
        let g_min = gaps.iter().fold(f64::INFINITY, |m, v| js::min(m, *v));
        max_gap = js::max(max_gap, g_max);
        min_gap = js::min(min_gap, g_min);
        let slope = hyp(len, bb - ba);
        let pid = format!("{}-n{}", r.id, panels.len() + 1);
        panels.push(Panel {
            id: pid.clone(),
            a: [a[0], a[1], ba],
            b: [b[0], b[1], bb],
            height: r.height,
            len: slope,
            plan: len,
            gap_max: g_max,
            gap_min: g_min,
            curve: None,
        });
        let mut bend: Option<Vec<[f64; 3]>> = None;
        if r.style != "panel" && segs.iter().any(|q| q.curved && sp.s0 >= q.s0 - 1e-7 && sp.s1 <= q.s0 + q.l + 1e-7) {
            let mut k = 1usize;
            while k < 64 && dev_of(sp.s0, sp.s1) > 0.0 && dev(sp.s0, sp.s1, k) > r.chord_tol / 4.0 + 1e-9 {
                k += 1;
            }
            let mut v = Vec::new();
            for j in 0..=k {
                let p = at(sp.s0 + len * j as f64 / k as f64);
                v.push([p[0], p[1], j as f64 / k as f64]);
            }
            if let Some(pn) = panels.last_mut() {
                pn.curve = Some(v.clone());
            }
            bend = Some(v);
        }
        area += slope * r.height;
        if g_max > r.max_gap + 1e-9 {
            problems.push(json!({ "code": "gap.wide", "panel": pid, "gap": jnum(g_max), "limit": jnum(r.max_gap) }));
        }
        if g_min < -1e-9 {
            problems.push(json!({ "code": "gap.ground", "panel": pid, "by": jnum(-g_min) }));
        }
        top[i] = js::max(top[i], ba + r.height);
        top[i + 1] = js::max(top[i + 1], bb + r.height);
        if r.style == "rails" {
            for k in 0..r.rails {
                let f = if r.rails == 1 { 0.5 } else { k as f64 / (r.rails - 1) as f64 };
                let h = r.rail_size / 2.0 + f * (r.height - r.rail_size);
                if let Some(bd) = &bend {
                    for j in 0..bd.len() - 1 {
                        let (p, q) = (bd[j], bd[j + 1]);
                        let (z0, z1) = (ba + h + (bb - ba) * p[2], ba + h + (bb - ba) * q[2]);
                        rails.push(json!({ "id": format!("{}-r{}", r.id, rails.len() + 1), "a": p3(p[0], p[1], z0), "b": p3(q[0], q[1], z1), "size": jnum(r.rail_size) }));
                        rail_len += js::hypot3(q[0] - p[0], q[1] - p[1], z1 - z0);
                    }
                } else {
                    rails.push(json!({ "id": format!("{}-r{}", r.id, rails.len() + 1), "a": p3(a[0], a[1], ba + h), "b": p3(b[0], b[1], bb + h), "size": jnum(r.rail_size) }));
                    rail_len += slope;
                }
            }
        }
        if r.style == "pickets" {
            pickets_n += js::max(0.0, ((len + r.picket_gap) / (r.picket_w + r.picket_gap) + 1e-9).floor());
        }
    }
    // stepped panels: a step at each post where the neighbours' bottoms differ
    if r.terrain == "stepped" {
        for i in 1..panels.len() {
            if (panels[i].a[2] - panels[i - 1].b[2]).abs() > 1e-6 {
                steps += 1;
            }
        }
    }
    let mut kinds: Map<String, J> = Map::new();
    let mut posts: Vec<J> = Vec::new();
    let mut post_tops: Vec<f64> = Vec::new();
    for (i, n) in nodes.iter().enumerate() {
        if i as i64 == closed_last {
            continue;
        }
        let p = at(*n);
        let kind = kind_of(*n);
        let t = if top[i].is_finite() { top[i] } else { ground[i] + r.height };
        posts.push(json!({ "id": format!("{}-p{}", r.id, posts.len() + 1), "kind": kind, "x": jnum(p[0]), "y": jnum(p[1]), "ground": jnum(ground[i]), "base": jnum(ground[i] - r.embed), "top": jnum(t), "size": jnum(r.post_size) }));
        post_tops.push(t);
        let c = kinds.get(kind).and_then(J::as_i64).unwrap_or(0) + 1;
        kinds.insert(kind.to_string(), json!(c));
    }
    if r.closed && !posts.is_empty() && closed_last >= 0 && top[closed_last as usize].is_finite() {
        let t = js::max(post_tops[0], top[closed_last as usize]);
        posts[0]["top"] = jnum(t);
    }
    let panels_json: Vec<J> = panels
        .iter()
        .map(|p| {
            let mut o = json!({ "id": p.id, "a": p3(p.a[0], p.a[1], p.a[2]), "b": p3(p.b[0], p.b[1], p.b[2]), "height": jnum(p.height), "len": jnum(p.len), "plan": jnum(p.plan), "gapMax": jnum(p.gap_max), "gapMin": jnum(p.gap_min) });
            if let Some(c) = &p.curve {
                o["curve"] = J::Array(c.iter().map(|q| json!({ "x": jnum(q[0]), "y": jnum(q[1]), "f": jnum(q[2]) })).collect());
            }
            o
        })
        .collect();
    let has_panels = !panels.is_empty();
    json!({
        "posts": posts, "panels": panels_json, "rails": rails, "gates": gates_out,
        "stats": { "length": jnum(big_l), "spans": spans.len(), "steps": steps, "postsByKind": kinds, "panelArea": jnum(area), "railLength": jnum(rail_len), "pickets": jnum(pickets_n),
                   "maxGap": jnum(if has_panels { max_gap } else { 0.0 }), "minGap": jnum(if has_panels { min_gap } else { 0.0 }) },
        "problems": problems,
    })
}

fn arr<'a>(v: &'a J, k: &str) -> &'a [J] {
    get(v, k).and_then(J::as_array).map_or(&[], |a| a.as_slice())
}
/// `schedule(layout, units)`: `{ rows: [{ item, kind, qty, length, size }], totals }`: posts by kind, panels, rails, pickets, gates
pub fn schedule(layout: &J, units: &str) -> J {
    let m = units == "m";
    let mut rows: Vec<J> = Vec::new();
    for k in KINDS {
        let ps: Vec<&J> = arr(layout, "posts").iter().filter(|p| get(p, "kind").and_then(J::as_str) == Some(k)).collect();
        if let Some(first) = ps.first() {
            let length = ps.iter().fold(0.0, |s, p| s + (num(get(p, "top")) - num(get(p, "base"))));
            rows.push(json!({ "item": "post", "kind": k, "qty": ps.len(), "length": jnum(length), "size": jnum(num(get(first, "size"))) }));
        }
    }
    let stats = get(layout, "stats").cloned().unwrap_or(J::Null);
    let panels = arr(layout, "panels");
    if let Some(first) = panels.first() {
        rows.push(json!({ "item": "panel", "kind": "", "qty": panels.len(), "length": jnum(panels.iter().fold(0.0, |s, p| s + num(get(p, "len")))), "size": jnum(num(get(first, "height"))), "area": jnum(num(get(&stats, "panelArea"))) }));
    }
    let rails = arr(layout, "rails");
    if let Some(first) = rails.first() {
        rows.push(json!({ "item": "rail", "kind": "", "qty": rails.len(), "length": jnum(num(get(&stats, "railLength"))), "size": jnum(num(get(first, "size"))) }));
    }
    let pk = get(&stats, "pickets");
    if truthy(pk) {
        let n = num(pk);
        rows.push(json!({ "item": "picket", "kind": "", "qty": jnum(n), "length": jnum(panels.first().map_or(0.0, |p| num(get(p, "height")) * n)), "size": 0 }));
    }
    for g in arr(layout, "gates") {
        rows.push(json!({ "item": "gate", "kind": if num(get(g, "leaves")) == 2.0 { "double" } else { "single" }, "qty": 1, "length": jnum(num(get(g, "width"))), "size": jnum(num(get(g, "height"))), "name": get(g, "name").cloned().unwrap_or(J::Null) }));
    }
    json!({ "rows": rows, "totals": { "length": jnum(num(get(&stats, "length"))), "posts": arr(layout, "posts").len(), "panels": panels.len(), "gates": arr(layout, "gates").len(), "unit": if m { "m" } else { "ft" } } })
}
/// A CSV cell the way `scheduleCsv` quotes it: a formula-looking text gets a leading apostrophe.
fn csv_q(v: &str) -> String {
    let mut s = v.to_string();
    let body = s.trim_start_matches('\'');
    let starts = body.chars().next().is_some_and(|c| matches!(c, '=' | '+' | '-' | '@' | '\t' | '\r'));
    if starts && !is_plain_number(&s) {
        s = format!("'{s}");
    }
    format!("\"{}\"", s.replace('"', "\"\""))
}
/// `/^-?\d+([.,]\d+)?([eE][+-]?\d+)?$/`
fn is_plain_number(s: &str) -> bool {
    let b = s.as_bytes();
    let mut i = 0;
    if b.get(i) == Some(&b'-') {
        i += 1;
    }
    let d0 = i;
    while b.get(i).is_some_and(u8::is_ascii_digit) {
        i += 1;
    }
    if i == d0 {
        return false;
    }
    if matches!(b.get(i), Some(b'.') | Some(b',')) {
        let j0 = i + 1;
        let mut j = j0;
        while b.get(j).is_some_and(u8::is_ascii_digit) {
            j += 1;
        }
        if j > j0 {
            i = j;
        }
    }
    if matches!(b.get(i), Some(b'e') | Some(b'E')) {
        let mut j = i + 1;
        if matches!(b.get(j), Some(b'+') | Some(b'-')) {
            j += 1;
        }
        let k0 = j;
        while b.get(j).is_some_and(u8::is_ascii_digit) {
            j += 1;
        }
        if j > k0 {
            i = j;
        }
    }
    i == b.len()
}
fn csv_n(v: Option<&J>) -> String {
    match v {
        None | Some(J::Null) => String::new(),
        Some(x) => js::num_str(js::round(num(Some(x)) * 1000.0) / 1000.0),
    }
}
fn cell(v: Option<&J>) -> String {
    match v {
        None | Some(J::Null) => String::new(),
        Some(x) => sval(Some(x)),
    }
}
/// `scheduleCsv(layout, units)`
pub fn schedule_csv(layout: &J, units: &str) -> String {
    let s = schedule(layout, units);
    let head = ["item", "kind", "name", "qty", &format!("length_{units}"), &format!("size_{units}"), &format!("area_{units}2")];
    let mut lines: Vec<String> = vec![head.iter().map(|h| csv_q(h)).collect::<Vec<_>>().join(",")];
    for r in arr(&s, "rows") {
        let name = match get(r, "name") {
            Some(v) if truthy(Some(v)) => cell(Some(v)),
            _ => String::new(),
        };
        let cells = [
            cell(get(r, "item")),
            cell(get(r, "kind")),
            name,
            cell(get(r, "qty")),
            csv_n(get(r, "length")),
            csv_n(get(r, "size")),
            csv_n(get(r, "area")),
        ];
        lines.push(cells.iter().map(|c| csv_q(c)).collect::<Vec<_>>().join(","));
    }
    let tot = get(&s, "totals").and_then(|t| get(t, "length"));
    let cells = ["total".to_string(), String::new(), String::new(), String::new(), csv_n(tot), String::new(), String::new()];
    lines.push(cells.iter().map(|c| csv_q(c)).collect::<Vec<_>>().join(","));
    lines.join("\n") + "\n"
}
fn xy(p: Option<&J>) -> P2 {
    [num(p.and_then(|q| q.get("x"))), num(p.and_then(|q| q.get("y")))]
}
fn pj(p: P2) -> J {
    json!({ "x": jnum(p[0]), "y": jnum(p[1]) })
}
/// `planItems(layout)`: plan symbols: a square per post, the run line, each gate's leaves open 90 degrees with their swing arcs
pub fn plan_items(layout: &J) -> J {
    let mut items: Vec<J> = Vec::new();
    for p in arr(layout, "posts") {
        let h = num(get(p, "size")) / 2.0;
        let (x, y) = (num(get(p, "x")), num(get(p, "y")));
        items.push(json!({ "layer": "C-FENC-POST", "kind": "poly", "closed": true, "pts": [pj([x - h, y - h]), pj([x + h, y - h]), pj([x + h, y + h]), pj([x - h, y + h])] }));
    }
    for n in arr(layout, "panels") {
        items.push(json!({ "layer": "C-FENC", "kind": "poly", "pts": [pj(xy(get(n, "a"))), pj(xy(get(n, "b")))] }));
    }
    for g in arr(layout, "gates") {
        let leaves = num(get(g, "leaves"));
        let width = num(get(g, "width"));
        let w = width / leaves;
        let (ga, gb, gn) = (xy(get(g, "a")), xy(get(g, "b")), xy(get(g, "normal")));
        let mut k = 0.0;
        while k < leaves {
            let (hinge, dir) = if k == 0.0 { (ga, 1.0) } else { (gb, -1.0) };
            let (ux, uy) = ((gb[0] - ga[0]) / width * dir, (gb[1] - ga[1]) / width * dir);
            let tip = [hinge[0] + gn[0] * w, hinge[1] + gn[1] * w];
            items.push(json!({ "layer": "C-FENC-GATE", "kind": "poly", "pts": [pj(hinge), pj(tip)] }));
            let mut arc: Vec<J> = Vec::new();
            for i in 0..=8 {
                let t = (i as f64 / 8.0) * std::f64::consts::PI / 2.0;
                arc.push(pj([hinge[0] + (ux * t.cos() + gn[0] * t.sin()) * w, hinge[1] + (uy * t.cos() + gn[1] * t.sin()) * w]));
            }
            items.push(json!({ "layer": "C-FENC-GATE", "kind": "poly", "pts": arc }));
            k += 1.0;
        }
    }
    J::Array(items)
}
/// `ifcModel(layout, units)`: `{ posts, panels, rails, gates }` for the host's IFC writer, `null` when there are none
pub fn ifc_model(layout: &J) -> J {
    if arr(layout, "posts").is_empty() && arr(layout, "panels").is_empty() {
        return J::Null;
    }
    json!({ "posts": arr(layout, "posts"), "panels": arr(layout, "panels"), "rails": arr(layout, "rails"), "gates": arr(layout, "gates") })
}
/// `pickets(layout, rec)`: one element per picket: stand on a panel's bottom line (raked: parallel to the ground; stepped: level), each
/// picketW wide, picketGap apart, the leftover split at both ends of the bay
pub fn pickets(layout: &J, rec: &J) -> J {
    let units = match get(rec, "units") {
        Some(v) if truthy(Some(v)) => sval(Some(v)),
        _ => "ft".to_string(),
    };
    let Some(r) = clean(rec, &units) else { return J::Array(vec![]) };
    if r.style != "pickets" {
        return J::Array(vec![]);
    }
    let mut out: Vec<J> = Vec::new();
    for p in arr(layout, "panels") {
        let (a, b) = (get(p, "a"), get(p, "b"));
        let pa = |k: &str| num(a.and_then(|q| q.get(k)));
        let pb = |k: &str| num(b.and_then(|q| q.get(k)));
        let cv: Option<&[J]> = get(p, "curve").and_then(J::as_array).filter(|c| c.len() > 2).map(|c| c.as_slice());
        let mut l = hyp(pb("x") - pa("x"), pb("y") - pa("y"));
        let mut cum: Vec<f64> = vec![];
        if let Some(c) = cv {
            cum.push(0.0);
            for i in 1..c.len() {
                let prev = cum[i - 1];
                cum.push(prev + hyp(num(c[i].get("x")) - num(c[i - 1].get("x")), num(c[i].get("y")) - num(c[i - 1].get("y"))));
            }
            l = cum[cum.len() - 1];
        }
        let n = js::max(0.0, ((l + r.picket_gap) / (r.picket_w + r.picket_gap) + 1e-9).floor());
        if n == 0.0 || n.is_nan() || out.len() as f64 + n > 20000.0 {
            continue;
        }
        let used = n * r.picket_w + (n - 1.0) * r.picket_gap;
        let lead = (l - used) / 2.0;
        let pid = sval(get(p, "id"));
        for i in 0..n as usize {
            let t = (lead + r.picket_w / 2.0 + i as f64 * (r.picket_w + r.picket_gap)) / l;
            if let Some(c) = cv {
                let d = t * l;
                let mut j = 1usize;
                while j < cum.len() - 1 && cum[j] < d {
                    j += 1;
                }
                let (ca, cb) = (&c[j - 1], &c[j]);
                let (ax, ay, bx, by) = (num(ca.get("x")), num(ca.get("y")), num(cb.get("x")), num(cb.get("y")));
                let u = if cum[j] > cum[j - 1] { (d - cum[j - 1]) / (cum[j] - cum[j - 1]) } else { 0.0 };
                let sl0 = hyp(bx - ax, by - ay);
                let sl = if sl0 == 0.0 || sl0.is_nan() { 1.0 } else { sl0 };
                let f = num(ca.get("f")) + (num(cb.get("f")) - num(ca.get("f"))) * u;
                out.push(json!({
                    "id": format!("{}-k{}", pid, i + 1), "x": jnum(r6(ax + (bx - ax) * u)), "y": jnum(r6(ay + (by - ay) * u)), "w": jnum(r.picket_w),
                    "z": jnum(r6(pa("z") + (pb("z") - pa("z")) * f)), "height": get(p, "height").cloned().unwrap_or(J::Null), "panel": pid, "dx": jnum((bx - ax) / sl), "dy": jnum((by - ay) / sl),
                }));
                continue;
            }
            out.push(json!({
                "id": format!("{}-k{}", pid, i + 1), "x": jnum(r6(pa("x") + (pb("x") - pa("x")) * t)), "y": jnum(r6(pa("y") + (pb("y") - pa("y")) * t)), "w": jnum(r.picket_w),
                "z": jnum(r6(pa("z") + (pb("z") - pa("z")) * t)), "height": get(p, "height").cloned().unwrap_or(J::Null), "panel": pid, "dx": jnum((pb("x") - pa("x")) / l), "dy": jnum((pb("y") - pa("y")) / l),
            }));
        }
    }
    J::Array(out)
}
fn merged(base: &J, extra: &[(&str, J)]) -> J {
    let mut o: Map<String, J> = base.as_object().cloned().unwrap_or_default();
    for (k, v) in extra {
        o.insert((*k).to_string(), v.clone());
    }
    J::Object(o)
}
/// `parts(layout, rec)`: one element per part, for a BIM host: `{ id, part: post|panel|rail|picket|gate, ifc, name, …geometry as the layout gives it }`. A
/// panel of a `pickets` fence is not also listed as one solid element: its pickets are the elements (the panel row stays for the schedule, flagged `virtual`).
pub fn parts(layout: &J, rec: &J) -> J {
    let pk = pickets(layout, rec);
    let pk = pk.as_array().cloned().unwrap_or_default();
    let mut list: Vec<J> = Vec::new();
    for p in arr(layout, "posts") {
        list.push(merged(
            p,
            &[("part", json!("post")), ("ifc", json!("IfcMember")), ("name", json!(format!("Post {}", sval(get(p, "id")))))],
        ));
    }
    for p in arr(layout, "panels") {
        let id = sval(get(p, "id"));
        let v = pk.iter().any(|k| sval(get(k, "panel")) == id);
        list.push(merged(
            p,
            &[("part", json!("panel")), ("ifc", json!("IfcRailing")), ("name", json!(format!("Panel {id}"))), ("virtual", json!(v))],
        ));
    }
    for p in arr(layout, "rails") {
        list.push(merged(
            p,
            &[("part", json!("rail")), ("ifc", json!("IfcMember")), ("name", json!(format!("Rail {}", sval(get(p, "id")))))],
        ));
    }
    for k in &pk {
        list.push(merged(
            k,
            &[("part", json!("picket")), ("ifc", json!("IfcMember")), ("name", json!(format!("Picket {}", sval(get(k, "id")))))],
        ));
    }
    for g in arr(layout, "gates") {
        let name = match get(g, "name") {
            Some(v) if truthy(Some(v)) => sval(Some(v)),
            _ => format!("Gate {}", sval(get(g, "id"))),
        };
        list.push(merged(g, &[("part", json!("gate")), ("ifc", json!("IfcDoor")), ("name", json!(name))]));
    }
    J::Array(list)
}

/// `BARRIER_CATEGORY`
pub const BARRIER_CATEGORY: &str = "types/barriers";
/// `typeFromItem(item, units)`: a record patch from a Library fence type (SU.1814b), or `None`. Two shapes are read: the Library's (0.11): kind
/// `type`, category `types/barriers`, `type { element: 'barrier', barrier { subtype: 'fence', … } }` in MILLIMETRES (item format 1); and the older item
/// file: kind `fence-type`, `params { the same keys }` in METRES. The patch is in the caller's units; unknown or out of range values are dropped.
pub fn type_from_item(item: &J, units: &str) -> Option<J> {
    if !item.is_object() {
        return None;
    }
    let (pr, mm): (&J, bool) = if get(item, "kind").and_then(J::as_str) == Some("fence-type") {
        match get(item, "params") {
            Some(p) if p.is_object() || p.is_array() => (p, false),
            _ => return None,
        }
    } else {
        let b = if get(item, "kind").and_then(J::as_str) == Some("type") {
            get(item, "type")
                .filter(|t| t.is_object() && get(t, "element").and_then(J::as_str) == Some("barrier"))
                .and_then(|t| get(t, "barrier"))
        } else {
            None
        };
        match b {
            Some(b) if b.is_object() && get(b, "subtype").and_then(J::as_str) == Some("fence") => (b, true),
            _ => return None,
        }
    };
    let f = (if units == "ft" { 1.0 / 0.3048 } else { 1.0 }) * if mm { 0.001 } else { 1.0 };
    let mut patch: Map<String, J> = Map::new();
    patch.insert("type".into(), json!(str_of(get(item, "name"), 120)));
    let uuid = match get(item, "uuid") {
        None | Some(J::Null) => String::new(),
        Some(v) => sval(Some(v)),
    };
    if is_hex_id(&uuid) {
        patch.insert("typeRef".into(), json!(uuid));
    }
    if let Some(s) = get(pr, "style").and_then(J::as_str).filter(|s| STYLES.contains(s)) {
        patch.insert("style".into(), json!(s));
    }
    if let Some(s) = get(pr, "terrain").and_then(J::as_str).filter(|s| TERRAIN.contains(s)) {
        patch.insert("terrain".into(), json!(s));
    }
    for k in ["height", "postSize", "postSpacing", "railSize", "picketW", "picketGap", "panelThk", "gap", "maxGap", "embed"] {
        if let Some(v) = fin(get(pr, k)).filter(|v| *v >= 0.0 && *v < if mm { 1e6 } else { 1e3 }) {
            patch.insert(k.into(), jnum(r6(v * f)));
        }
    }
    if let Some(v) = fin(get(pr, "rails")).filter(|v| *v == v.trunc() && (1.0..=8.0).contains(v)) {
        patch.insert("rails".into(), json!(v as i64));
    }
    Some(J::Object(patch))
}
/// `typeFromFile(text)`: a Library item file (format 1 JSON): a fence Barriers type, or the older kind `fence-type`; `None` when it is not one
pub fn type_from_file(text: &str) -> Option<J> {
    let t = text.strip_prefix('\u{feff}').unwrap_or(text);
    let it: J = serde_json::from_str(t).ok()?;
    if !it.is_object() {
        return None;
    }
    if let Some(f) = get(&it, "format") {
        if f.as_str() != Some("cadcraft-library-item") {
            return None;
        }
    }
    type_from_item(&it, "m").map(|_| it)
}
