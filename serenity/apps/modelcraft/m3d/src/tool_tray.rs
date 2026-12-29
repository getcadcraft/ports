//! tool-tray-record.js and the pure half of tool-tray-solid.js (0.16 MW.1532) — the Tool tray's settings and tools as they are kept and read back
//! (`TRAY`, `clean_settings`, `clean_item`, `clean_tray`: read from model files, so untrusted), where a tool lies on the tray (`transform`), the grip
//! recesses (`point_at`, `nearest_share`, `smallest_box`, `auto_recess`, `recess_points`) and the body (`body_of`, `depth_of`, `holes_of`).
//!
//! Not here: what needs manifold-3d's outline maths and cutters (`pocketShape`, `rectCross`, `checkTray`, `extrudeTris`, `traySolid`, `boundsOfShape`,
//! `arrange`, `fitToTools`): the Rust tree has no manifold kernel (see the ledger).

use crate::gridbin::{Fit, GRID, clean_fit, foot_height};
use crate::js::{max, min, num_str, round, slice16, str_num};
use serde_json::{Map, Value, json};

pub const MAX_SIDE: f64 = 600.0;
pub const MAX_HEIGHT: f64 = 150.0;
pub const MAX_TOOLS: usize = 40;
pub const MAX_POINTS: usize = 4000;
/// the least wall left between a pocket and the outside of the body
pub const EDGE: f64 = 0.8;
/// `TRAY` starting values
pub const D_L: f64 = 220.0;
pub const D_W: f64 = 120.0;
pub const D_H: f64 = 25.0;
pub const D_RADIUS: f64 = 4.0;
pub const D_FLOOR: f64 = 2.0;
pub const D_U: f64 = 5.0;
pub const D_V: f64 = 3.0;
pub const D_N: f64 = 4.0;
pub const D_CLEARANCE: f64 = 0.5;
pub const D_DEPTH: f64 = 15.0;
pub const D_GAP: f64 = 5.0;
pub const D_RECESS_D: f64 = 22.0;
pub const D_MAGNET_D: f64 = 6.5;
pub const D_MAGNET_H: f64 = 2.4;
pub const D_SCREW_D: f64 = 3.0;
pub const D_SCREW_H: f64 = 6.0;
pub const HOLES: [&str; 4] = ["none", "magnet", "screw", "both"];

fn clamp(v: f64, lo: f64, hi: f64) -> f64 {
    min(hi, max(lo, v))
}

/// `Number(v)` of a JSON value as the JavaScript reads it.
fn to_number(v: &Value) -> f64 {
    match v {
        Value::Null => 0.0,
        Value::Bool(b) => f64::from(u8::from(*b)),
        Value::Number(n) => n.as_f64().unwrap_or(f64::NAN),
        Value::String(s) => str_num(s),
        Value::Array(a) => match a.len() {
            0 => 0.0,
            1 => str_num(&to_js_string(&a[0])),
            _ => f64::NAN,
        },
        Value::Object(_) => f64::NAN,
    }
}
/// `String(v)` of a JSON value.
fn to_js_string(v: &Value) -> String {
    match v {
        Value::Null => "null".to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => num_str(n.as_f64().unwrap_or(f64::NAN)),
        Value::String(s) => s.clone(),
        Value::Array(a) => a.iter().map(|x| if x.is_null() { String::new() } else { to_js_string(x) }).collect::<Vec<_>>().join(","),
        Value::Object(_) => "[object Object]".to_string(),
    }
}
/// `num(v, d)`: `v` as a number when it is one that is finite; not '', null or undefined.
fn num(v: Option<&Value>, d: f64) -> f64 {
    match v {
        None | Some(Value::Null) => d,
        Some(Value::String(s)) if s.is_empty() => d,
        Some(x) => {
            let n = to_number(x);
            if n.is_finite() { n } else { d }
        }
    }
}
/// `v?.[k]` of a JSON value (an array, a string's characters, or an object's own key).
fn idx(v: Option<&Value>, k: usize) -> Option<Value> {
    match v? {
        Value::Array(a) => a.get(k).cloned(),
        Value::String(s) => s.encode_utf16().nth(k).map(|u| Value::String(String::from_utf16_lossy(&[u]))),
        Value::Object(o) => o.get(&k.to_string()).cloned(),
        _ => None,
    }
}
/// `!!v`
fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}
/// `String(v ?? '').replace(/[\u0000-\u001f]/g, ' ').slice(0, n)`
fn clean_string(v: Option<&Value>, n: usize) -> String {
    let s = match v {
        None | Some(Value::Null) => String::new(),
        Some(x) => to_js_string(x),
    };
    slice16(&s.chars().map(|c| if (c as u32) < 32 { ' ' } else { c }).collect::<String>(), n)
}

/// The tray's settings as kept.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub block: bool,
    pub l: f64,
    pub w: f64,
    pub h: f64,
    pub radius: f64,
    pub floor: f64,
    pub u: f64,
    pub v: f64,
    pub n: f64,
    pub clearance: f64,
    pub depth: f64,
    pub gap: f64,
    pub recess_d: f64,
    pub holes: &'static str,
    pub magnet_d: f64,
    pub magnet_h: f64,
    pub screw_d: f64,
    pub screw_h: f64,
}

/// `cleanSettings(j)`
pub fn clean_settings(j: &Value) -> Settings {
    let x = j.as_object().cloned().unwrap_or_default();
    let f = |k: &str, d: f64, lo: f64, hi: f64| clamp(num(x.get(k), d), lo, hi);
    Settings {
        block: x.get("kind").and_then(Value::as_str) == Some("block"),
        l: f("l", D_L, 20.0, MAX_SIDE),
        w: f("w", D_W, 20.0, MAX_SIDE),
        h: f("h", D_H, 3.0, MAX_HEIGHT),
        radius: f("radius", D_RADIUS, 0.0, 60.0),
        floor: f("floor", D_FLOOR, 0.4, 40.0),
        u: round(f("u", D_U, 1.0, 8.0)),
        v: round(f("v", D_V, 1.0, 8.0)),
        n: round(f("n", D_N, 2.0, 20.0)),
        clearance: f("clearance", D_CLEARANCE, 0.0, 5.0),
        depth: f("depth", D_DEPTH, 0.4, MAX_HEIGHT),
        gap: f("gap", D_GAP, 0.0, 50.0),
        recess_d: f("recessD", D_RECESS_D, 6.0, 60.0),
        holes: HOLES.iter().copied().find(|h| x.get("holes").and_then(Value::as_str) == Some(h)).unwrap_or("none"),
        magnet_d: f("magnetD", D_MAGNET_D, 2.0, 12.0),
        magnet_h: f("magnetH", D_MAGNET_H, 0.5, 6.0),
        screw_d: f("screwD", D_SCREW_D, 1.5, 6.0),
        screw_h: f("screwH", D_SCREW_H, 1.0, 12.0),
    }
}

/// One tool: its outline in its own place, and where it lies on the tray.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub name: String,
    pub pts: Vec<[f64; 2]>,
    pub x: f64,
    pub y: f64,
    pub angle: f64,
    pub mirror: bool,
    pub depth: Option<f64>,
    pub recess: u8,
    pub at: [Option<f64>; 2],
    pub cut: bool,
}

/// `cleanItem(j)`: None when it is not a tool.
pub fn clean_item(j: &Value) -> Option<Item> {
    let o = j.as_object()?;
    let list = o.get("pts")?.as_array()?;
    if list.len() < 3 || list.len() > MAX_POINTS {
        return None;
    }
    let mut pts = Vec::with_capacity(list.len());
    for p in list {
        let a = num(idx(Some(p), 0).as_ref(), f64::NAN);
        let b = num(idx(Some(p), 1).as_ref(), f64::NAN);
        if !(a.abs() <= 2000.0 && b.abs() <= 2000.0) {
            return None;
        }
        pts.push([a, b]);
    }
    let at = [0usize, 1].map(|k| {
        let v = num(idx(o.get("at"), k).as_ref(), f64::NAN);
        if (0.0..=1.0).contains(&v) { Some(v) } else { None }
    });
    let depth = num(o.get("depth"), f64::NAN);
    let rc = to_number(o.get("recess").unwrap_or(&Value::Null));
    let has_recess = o.get("recess").is_some();
    let recess = if has_recess && (rc == 0.0 || rc == 1.0 || rc == 2.0) { rc as u8 } else { 1 };
    Some(Item {
        name: clean_string(o.get("name"), 60),
        pts,
        x: clamp(num(o.get("x"), 0.0), -2000.0, 2000.0),
        y: clamp(num(o.get("y"), 0.0), -2000.0, 2000.0),
        angle: num(o.get("angle"), 0.0) % 360.0,
        mirror: truthy(o.get("mirror")),
        depth: if depth > 0.0 { Some(min(depth, MAX_HEIGHT)) } else { None },
        recess,
        at,
        cut: truthy(o.get("cut")),
    })
}

/// The record of a placed tray (`def.made.tray`).
#[derive(Clone, Debug, PartialEq)]
pub struct Tray {
    pub settings: Settings,
    pub items: Vec<Item>,
    pub source: String,
    /// what the shape was like when it was made: `{ f, v, c }`
    pub sig: [f64; 3],
}

/// `cleanTray(j)`
pub fn clean_tray(j: &Value) -> Option<Tray> {
    let o = j.as_object()?;
    let items: Vec<Item> = o.get("items")?.as_array()?.iter().take(MAX_TOOLS).filter_map(clean_item).collect();
    if items.is_empty() {
        return None;
    }
    let sig = match o.get("sig") {
        Some(Value::Object(s)) => [num(s.get("f"), 0.0), num(s.get("v"), 0.0), num(s.get("c"), 0.0)],
        Some(Value::Array(_)) => [0.0, 0.0, 0.0],
        _ => [0.0, 0.0, 0.0],
    };
    Some(Tray {
        settings: clean_settings(o.get("settings").unwrap_or(&Value::Null)),
        items,
        source: clean_string(o.get("source"), 120),
        sig,
    })
}

/// `transform(item)(p)`: a point of the tool's own outline → where it lies on the tray top.
pub fn transform(item: &Item) -> impl Fn([f64; 2]) -> [f64; 2] + '_ {
    let a = (item.angle * std::f64::consts::PI) / 180.0;
    let (c, s) = (crate::jsmath::JsMath::jcos(a), crate::jsmath::JsMath::jsin(a));
    let m = if item.mirror { -1.0 } else { 1.0 };
    move |[x, y]| [item.x + m * x * c - y * s, item.y + m * x * s + y * c]
}

fn hyp(a: f64, b: f64) -> f64 {
    crate::js::hypot2(a, b)
}
fn perimeter(pts: &[[f64; 2]]) -> f64 {
    let n = pts.len();
    pts.iter().enumerate().fold(0.0, |s, (i, p)| {
        let q = pts[(i + 1) % n];
        s + hyp(q[0] - p[0], q[1] - p[1])
    })
}
/// `pointAt(pts, t)`: the point `t` (0 to 1) of the way round a closed outline.
pub fn point_at(pts: &[[f64; 2]], t: f64) -> [f64; 2] {
    let mut left = (((t % 1.0) + 1.0) % 1.0) * perimeter(pts);
    let n = pts.len();
    for i in 0..n {
        let (p, q) = (pts[i], pts[(i + 1) % n]);
        let d = hyp(q[0] - p[0], q[1] - p[1]);
        if left <= d && d > 0.0 {
            return [p[0] + ((q[0] - p[0]) * left) / d, p[1] + ((q[1] - p[1]) * left) / d];
        }
        left -= d;
    }
    pts.first().copied().unwrap_or([0.0, 0.0])
}
/// `nearestShare(pts, at)`: the share of the way round at the outline's point nearest to `at`.
pub fn nearest_share(pts: &[[f64; 2]], at: [f64; 2]) -> f64 {
    let (mut run, mut best, mut share) = (0.0, f64::INFINITY, 0.0);
    let p0 = perimeter(pts);
    let all = if p0 != 0.0 && !p0.is_nan() { p0 } else { 1.0 };
    let n = pts.len();
    for i in 0..n {
        let (p, q) = (pts[i], pts[(i + 1) % n]);
        let (dx, dy) = (q[0] - p[0], q[1] - p[1]);
        let d = hyp(dx, dy);
        let k = if d > 0.0 { clamp(((at[0] - p[0]) * dx + (at[1] - p[1]) * dy) / (d * d), 0.0, 1.0) } else { 0.0 };
        let off = hyp(at[0] - p[0] - dx * k, at[1] - p[1] - dy * k);
        if off < best {
            best = off;
            share = (run + d * k) / all;
        }
        run += d;
    }
    share
}

fn hull(pts: &[[f64; 2]]) -> Vec<[f64; 2]> {
    let mut p: Vec<[f64; 2]> = pts.to_vec();
    p.sort_by(|a, b| {
        a[0].partial_cmp(&b[0]).unwrap_or(std::cmp::Ordering::Equal).then(a[1].partial_cmp(&b[1]).unwrap_or(std::cmp::Ordering::Equal))
    });
    let cross = |o: [f64; 2], a: [f64; 2], b: [f64; 2]| (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0]);
    let half = |list: &[[f64; 2]]| -> Vec<[f64; 2]> {
        let mut h: Vec<[f64; 2]> = Vec::new();
        for &q in list {
            while h.len() > 1 && cross(h[h.len() - 2], h[h.len() - 1], q) <= 0.0 {
                h.pop();
            }
            h.push(q);
        }
        h.pop();
        h
    };
    let mut rev = p.clone();
    rev.reverse();
    let mut out = half(&p);
    out.extend(half(&rev));
    out
}

/// The smallest box round an outline, at whatever turn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoxOf {
    pub area: f64,
    pub c: [f64; 2],
    /// the long direction
    pub u: [f64; 2],
    pub long: f64,
    pub short: f64,
}
/// `smallestBox(pts)`
pub fn smallest_box(pts: &[[f64; 2]]) -> BoxOf {
    let h = hull(pts);
    let mut best: Option<BoxOf> = None;
    for i in 0..h.len() {
        let (p, q) = (h[i], h[(i + 1) % h.len()]);
        let d = hyp(q[0] - p[0], q[1] - p[1]);
        if d == 0.0 || d.is_nan() {
            continue;
        }
        let (ux, uy) = ((q[0] - p[0]) / d, (q[1] - p[1]) / d);
        let (mut a0, mut a1, mut b0, mut b1) = (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
        for &[x, y] in &h {
            let (a, b) = (x * ux + y * uy, y * ux - x * uy);
            a0 = min(a0, a);
            a1 = max(a1, a);
            b0 = min(b0, b);
            b1 = max(b1, b);
        }
        let area = (a1 - a0) * (b1 - b0);
        if best.is_none_or(|b| area < b.area - 1e-6) {
            let (am, bm) = ((a0 + a1) / 2.0, (b0 + b1) / 2.0);
            let c = [am * ux - bm * uy, am * uy + bm * ux];
            let along = a1 - a0 >= b1 - b0;
            best = Some(BoxOf {
                area,
                c,
                u: if along { [ux, uy] } else { [-uy, ux] },
                long: max(a1 - a0, b1 - b0),
                short: min(a1 - a0, b1 - b0),
            });
        }
    }
    best.unwrap_or(BoxOf { area: 0.0, c: [0.0, 0.0], u: [1.0, 0.0], long: 0.0, short: 0.0 })
}

/// `autoRecess(pts, n)`: one recess at the middle of a long side, two at the middles of both: shares of the way round.
pub fn auto_recess(pts: &[[f64; 2]], n: usize) -> Vec<f64> {
    let b = smallest_box(pts);
    let (nx, ny) = (-b.u[1], b.u[0]);
    [1.0_f64, -1.0]
        .iter()
        .take(n)
        .map(|side| {
            let (dx, dy) = (nx * side, ny * side);
            let mut far = f64::NEG_INFINITY;
            let mut hit: Option<[f64; 2]> = None;
            let m = pts.len();
            for i in 0..m {
                let (p, q) = (pts[i], pts[(i + 1) % m]);
                let (ex, ey) = (q[0] - p[0], q[1] - p[1]);
                let den = dx * ey - dy * ex;
                if den.abs() < 1e-12 {
                    continue;
                }
                let t = ((p[0] - b.c[0]) * ey - (p[1] - b.c[1]) * ex) / den;
                let k = ((p[0] - b.c[0]) * dy - (p[1] - b.c[1]) * dx) / den;
                if (-1e-9..=1.0 + 1e-9).contains(&k) && t > far {
                    far = t;
                    hit = Some([b.c[0] + dx * t, b.c[1] + dy * t]);
                }
            }
            nearest_share(pts, hit.unwrap_or(pts.first().copied().unwrap_or([0.0, 0.0])))
        })
        .collect()
}

/// `recessPoints(item)`: the recesses of one tool where they lie on the tray.
pub fn recess_points(item: &Item) -> Vec<[f64; 2]> {
    if item.recess == 0 {
        return Vec::new();
    }
    let auto = auto_recess(&item.pts, usize::from(item.recess));
    let t = transform(item);
    auto.iter().enumerate().map(|(k, a)| t(point_at(&item.pts, item.at.get(k).copied().flatten().unwrap_or(*a)))).collect()
}

/// The body: its size, corner radius, the floor's height and the deepest a pocket may go.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Body {
    pub w: f64,
    pub d: f64,
    pub h: f64,
    pub r: f64,
    pub floor_z: f64,
    pub max_depth: f64,
}
/// `bodyOf(S)`
pub fn body_of(s: &Settings) -> Body {
    let fit = Fit::default();
    let w = if s.block { GRID.pitch * s.u - 2.0 * fit.clearance } else { s.l };
    let d = if s.block { GRID.pitch * s.v - 2.0 * fit.clearance } else { s.w };
    let h = if s.block { s.n * GRID.unit } else { s.h };
    let r = if s.block { GRID.bin_r } else { min(min(s.radius, w / 2.0 - 0.01), d / 2.0 - 0.01) };
    // under a block the feet stand apart up to FOOT_HEIGHT, so the floor is counted from there
    let floor_z = (if s.block { foot_height() } else { 0.0 }) + s.floor;
    Body { w, d, h, r, floor_z, max_depth: h - floor_z }
}
/// `depthOf(S, item)`
pub fn depth_of(s: &Settings, item: &Item) -> f64 {
    item.depth.unwrap_or(s.depth)
}

/// The holes under a grid block's feet.
#[derive(Clone, Debug, PartialEq)]
pub struct HolesOf {
    pub kind: &'static str,
    pub fit: Fit,
    pub magnets: f64,
    pub screws: f64,
    pub deep: f64,
}
/// `holesOf(S)`: only a grid block has feet. The sizes go through the grid bin's own clamps. A screw hole no deeper than the magnet hole is inside
/// it, so it is not counted.
pub fn holes_of(s: &Settings) -> Option<HolesOf> {
    if !s.block || s.holes == "none" {
        return None;
    }
    let mut o = Map::new();
    for (k, v) in
        [("clearance", s.clearance), ("magnetD", s.magnet_d), ("magnetH", s.magnet_h), ("screwD", s.screw_d), ("screwH", s.screw_h)]
    {
        o.insert(k.to_string(), json!(v));
    }
    let fit = clean_fit(&Value::Object(o));
    let feet = 4.0 * s.u * s.v;
    let kind = s.holes;
    let magnets = if kind == "screw" { 0.0 } else { feet };
    let screws = if kind == "magnet" || (kind == "both" && fit.screw_h <= fit.magnet_h) { 0.0 } else { feet };
    let deep = max(if magnets != 0.0 { fit.magnet_h } else { 0.0 }, if screws != 0.0 { fit.screw_h } else { 0.0 });
    Some(HolesOf { kind, fit, magnets, screws, deep })
}
