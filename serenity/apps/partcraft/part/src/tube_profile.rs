//! tube-profile.js (0.17.0): the outlines of the Tube ready shape, DOM-free. One description of each outline (round, square, hexagon, octagon,
//! polygon, ellipse, slot; an inside of the same, another profile or none), its points, thinnest wall, area, volume, the cut-by-angle loop, the
//! refusals of its sizes and the faces of its sides. Segments are JSON objects as in the JS (`{type:'line'|'arc'|'circle'|'ellipse', ...}`).
//! A `while (t1 <= t0) t1 += TAU` loop on an infinite angle hangs the JS; here it stops after 64 turns.

use crate::js;
use crate::jv;
use serde_json::{Value, json};

const TAU: f64 = 2.0 * std::f64::consts::PI;
pub const TUBE_OUTERS: [&str; 7] = ["round", "square", "hex", "oct", "poly", "ellipse", "slot"];
pub const TUBE_INNERS: [&str; 7] = ["same", "round", "square", "hex", "oct", "poly", "none"];
pub const TUBE_OVALS: [&str; 2] = ["ellipse", "slot"];
pub const TUBE_LEAST_WALL: f64 = 0.4;
pub const TUBE_MIN_SIDES: f64 = 3.0;
pub const TUBE_MAX_SIDES: f64 = 64.0;

fn n(v: &Value, k: &str) -> f64 {
    jv::n(v, k)
}
fn or0(x: f64) -> f64 {
    if x.is_nan() || x == 0.0 { 0.0 } else { x }
}
/// `f[k] ?? d` for a number.
fn nz(v: &Value, k: &str, d: f64) -> f64 {
    match v.get(k) {
        None | Some(Value::Null) => d,
        x => jv::as_num(x).unwrap_or(f64::NAN),
    }
}
fn sidecount(kind: &str) -> f64 {
    match kind {
        "square" => 4.0,
        "hex" => 6.0,
        "oct" => 8.0,
        _ => f64::NAN,
    }
}
/// `count(spec)`.
fn count(spec: &Value) -> f64 {
    if jv::s(spec, "kind") == "poly" { n(spec, "n") } else { sidecount(jv::s(spec, "kind")) }
}
fn pt(v: &Value, k: &str) -> [f64; 2] {
    let a = jv::arr(v.get(k));
    [jv::as_num(a.first()).unwrap_or(f64::NAN), jv::as_num(a.get(1)).unwrap_or(f64::NAN)]
}
fn pv(p: [f64; 2]) -> Value {
    json!([jv::num(p[0]), jv::num(p[1])])
}
fn nanmin(it: impl Iterator<Item = f64>) -> f64 {
    let mut m = f64::INFINITY;
    for x in it {
        if x.is_nan() {
            return f64::NAN;
        }
        if x < m {
            m = x;
        }
    }
    m
}
fn nanmax(it: impl Iterator<Item = f64>) -> f64 {
    let mut m = f64::NEG_INFINITY;
    for x in it {
        if x.is_nan() {
            return f64::NAN;
        }
        if x > m {
            m = x;
        }
    }
    m
}

pub fn tube_outer(f: &Value) -> String {
    match jv::as_str(f.get("outer")) {
        Some(s) if !s.is_empty() => s.to_string(),
        _ => "round".to_string(),
    }
}
pub fn tube_inner(f: &Value) -> String {
    match jv::as_str(f.get("inner")) {
        Some(s) if !s.is_empty() => s.to_string(),
        _ => "same".to_string(),
    }
}
fn is_tube(f: &Value) -> bool {
    jv::s(f, "kind") == "tube"
}
pub fn tube_oval(f: &Value) -> bool {
    is_tube(f) && TUBE_OVALS.contains(&tube_outer(f).as_str())
}
pub fn tube_profiled(f: &Value) -> bool {
    is_tube(f) && (tube_outer(f) != "round" || tube_inner(f) != "same" || tube_rounded(f))
}
pub fn tube_ends_allowed(f: &Value) -> bool {
    tube_outer(f) == "round" && (tube_inner(f) == "same" || tube_inner(f) == "round")
}
pub fn tube_rounded(f: &Value) -> bool {
    is_tube(f) && jv::is_true(f.get("roundEnds")) && tube_ends_allowed(f) && nz(f, "sweep", 360.0) < 360.0
}
pub fn tube_polygonal(f: &Value) -> bool {
    is_tube(f) && (tube_outer(f) == "poly" || tube_inner(f) == "poly")
}
pub fn tube_exact(f: &Value) -> bool {
    is_tube(f) && !tube_oval(f) && (nz(f, "sweep", 360.0) >= 360.0 || tube_polygonal(f) || tube_rounded(f))
}
pub fn tube_outer_size(f: &Value) -> f64 {
    if tube_outer(f) == "round" {
        n(f, "diameter")
    } else if tube_oval(f) {
        n(f, "length")
    } else {
        n(f, "across")
    }
}

/// `tubeSpecs(f)` → `{ outer, inner }` (`inner` null for a solid bar).
pub fn tube_specs(f: &Value) -> Value {
    if tube_oval(f) {
        return oval_specs(f);
    }
    let kind = tube_outer(f);
    let size = tube_outer_size(f);
    let corner = if kind == "square" { or0(n(f, "corner")) } else { 0.0 };
    let mut outer = json!({"kind": kind, "size": jv::num(size), "corner": jv::num(corner)});
    if kind == "poly" {
        jv::set(&mut outer, "n", jv::num(nz(f, "sides", 6.0)));
    }
    let ik = tube_inner(f);
    if ik == "none" {
        return json!({"outer": outer, "inner": null});
    }
    let in_kind = if ik == "same" { kind.clone() } else { ik.clone() };
    let in_size = if ik == "same" { size - 2.0 * n(f, "wall") } else { n(f, "bore") };
    let mut inner = json!({"kind": in_kind, "size": jv::num(in_size),
        "corner": jv::num(if in_kind == "square" { js::max(0.0, corner - (size - in_size) / 2.0) } else { 0.0 })});
    if in_kind == "poly" {
        let nn = if ik == "same" { n(&outer, "n") } else { nz(f, "boreSides", if kind == "poly" { n(&outer, "n") } else { 6.0 }) };
        jv::set(&mut inner, "n", jv::num(nn));
    }
    json!({"outer": outer, "inner": inner})
}

fn oval_specs(f: &Value) -> Value {
    let kind = tube_outer(f);
    let (size, size2) = (n(f, "length"), n(f, "width"));
    let outer = json!({"kind": kind, "size": jv::num(size), "size2": jv::num(size2), "corner": 0});
    if tube_inner(f) == "none" {
        return json!({"outer": outer, "inner": null});
    }
    let mut inner = outer.clone();
    if kind == "slot" {
        jv::set(&mut inner, "size", jv::num(size - 2.0 * n(f, "wall")));
        jv::set(&mut inner, "size2", jv::num(size2 - 2.0 * n(f, "wall")));
    } else {
        jv::set(&mut inner, "off", jv::num(n(f, "wall")));
    }
    json!({"outer": outer, "inner": inner})
}

/// `ellipsePerimeter(a, b)`.
pub fn ellipse_perimeter(a: f64, b: f64) -> f64 {
    let mut x = js::max(a, b);
    let mut y = js::min(a, b);
    let mut sum = x * x - (x * x - y * y) / 2.0;
    let mut k = 1.0;
    for _ in 0..40 {
        let c = (x - y) / 2.0;
        if c <= 1e-15 * x {
            break;
        }
        let (nx, ny) = ((x + y) / 2.0, js::sqrt(x * y));
        x = nx;
        y = ny;
        sum -= k * c * c;
        k *= 2.0;
    }
    TAU * sum / x
}

fn ellipse_ring(s: &Value, res: f64) -> Vec<[f64; 2]> {
    let nn = 4.0 * (res / 4.0).ceil();
    let (a, b, off) = (n(s, "a"), n(s, "b"), or0(n(s, "off")));
    let mut out = Vec::new();
    let mut i = 0.0;
    while i < nn && out.len() < 1_000_000 {
        let t = TAU * i / nn;
        let (c, k) = (js::cos(t), js::sin(t));
        let (nx, ny) = (b * c, a * k);
        let l = js::hypot2(nx, ny);
        out.push([a * c - off * nx / l, b * k - off * ny / l]);
        i += 1.0;
    }
    out
}

fn slot_outline(spec: &Value, tag: &str) -> Vec<Value> {
    let (size, size2) = (n(spec, "size"), n(spec, "size2"));
    let r = size2 / 2.0;
    let h = js::max(0.0, (size - size2) / 2.0);
    let flat = h > 1e-9 * r;
    let end = |x: f64, from: f64, id: String| {
        json!({"type": "arc", "c": [jv::num(x), 0], "r": jv::num(r), "a": pv([x, r * js::sin(from)]),
            "mid": pv([x + r * js::cos(from + std::f64::consts::PI / 2.0), 0.0]), "b": pv([x, -r * js::sin(from)]), "id": id})
    };
    let mut out = Vec::new();
    if flat {
        out.push(json!({"type": "line", "a": pv([-h, -r]), "b": pv([h, -r]), "id": format!("{tag}:s0")}));
    }
    out.push(end(h, -std::f64::consts::PI / 2.0, format!("{tag}:c0")));
    if flat {
        out.push(json!({"type": "line", "a": pv([h, r]), "b": pv([-h, r]), "id": format!("{tag}:s1")}));
    }
    out.push(end(-h, std::f64::consts::PI / 2.0, format!("{tag}:c1")));
    out
}

fn at(r: f64, a: f64) -> [f64; 2] {
    [r * js::cos(a), r * js::sin(a)]
}
fn face_angle(nn: f64, k: f64) -> f64 {
    -std::f64::consts::PI / 2.0 + TAU * k / nn
}
fn corners(nn: f64, h: f64) -> Vec<[f64; 2]> {
    // `Array.from({ length: n })` takes the whole part of n (none for NaN or a negative)
    let len = if nn.is_finite() && nn > 0.0 { js::min(nn.trunc(), 100_000.0) as usize } else { 0 };
    (0..len).map(|k| at(h / js::cos(std::f64::consts::PI / nn), face_angle(nn, k as f64) + std::f64::consts::PI / nn)).collect()
}

/// `tubeOutline(spec, tag)`: the outline counter-clockwise as sketch-style segments.
pub fn tube_outline(spec: &Value, tag: &str) -> Vec<Value> {
    let kind = jv::s(spec, "kind");
    let size = n(spec, "size");
    let corner = n(spec, "corner");
    if kind == "ellipse" {
        return vec![
            json!({"type": "ellipse", "c": [0, 0], "a": jv::num(size / 2.0), "b": jv::num(n(spec, "size2") / 2.0), "off": jv::num(or0(n(spec, "off"))), "id": tag}),
        ];
    }
    if kind == "slot" {
        return slot_outline(spec, tag);
    }
    if kind == "round" {
        return vec![json!({"type": "circle", "c": [0, 0], "r": jv::num(size / 2.0), "id": tag})];
    }
    let nn = count(spec);
    let h = size / 2.0;
    let nu = if nn.is_finite() && nn > 0.0 { js::min(nn, 100_000.0) as usize } else { 0 };
    if !(corner > 0.0) {
        let p = corners(nn, h);
        // `P[(k + n - 1) % n]` with a fractional n reads past the array: undefined (null)
        return (0..p.len())
            .map(|k| {
                let i = (k as f64 + nn - 1.0) % nn;
                let a = if i.fract() == 0.0 { p.get(i as usize).map_or(Value::Null, |q| pv(*q)) } else { Value::Null };
                json!({"type": "line", "a": a, "b": pv(p[k]), "id": format!("{tag}:s{k}")})
            })
            .collect();
    }
    let c = corners(nn, h - corner);
    let off = |c: [f64; 2], a: f64| [c[0] + corner * js::cos(a), c[1] + corner * js::sin(a)];
    let mut out = Vec::new();
    let m = c.len();
    for k in 0..m {
        let kf = k as f64;
        let (a0, a1) = (face_angle(nn, kf), face_angle(nn, kf + 1.0));
        let p = off(c[(k + m - 1) % m], a0);
        let q = off(c[k], a0);
        if js::hypot2(q[0] - p[0], q[1] - p[1]) > 1e-9 * h {
            out.push(json!({"type": "line", "a": pv(p), "b": pv(q), "id": format!("{tag}:s{k}")}));
        }
        out.push(json!({"type": "arc", "c": pv(c[k]), "r": jv::num(corner), "a": pv(q), "b": pv(off(c[k], a1)), "mid": pv(off(c[k], (a0 + a1) / 2.0)), "id": format!("{tag}:c{k}")}));
    }
    let _ = nu;
    out
}

/// `tubePoints(segs, res)`.
pub fn tube_points(segs: &[Value], res: f64) -> Vec<[f64; 2]> {
    let mut pts: Vec<[f64; 2]> = Vec::new();
    fn push(pts: &mut Vec<[f64; 2]>, p: [f64; 2]) {
        if let Some(l) = pts.last() {
            if !(js::hypot2(p[0] - l[0], p[1] - l[1]) > 1e-9) {
                return;
            }
        }
        pts.push(p);
    }
    for s in segs {
        match jv::s(s, "type") {
            "ellipse" => {
                for p in ellipse_ring(s, res) {
                    push(&mut pts, p);
                }
            }
            "line" => {
                push(&mut pts, pt(s, "a"));
                push(&mut pts, pt(s, "b"));
            }
            "circle" => {
                let (c, r) = (pt(s, "c"), n(s, "r"));
                let mut i = 0.0;
                while i < res && pts.len() < 1_000_000 {
                    push(&mut pts, [c[0] + r * js::cos(TAU * i / res), c[1] + r * js::sin(TAU * i / res)]);
                    i += 1.0;
                }
            }
            _ => {
                let (a, b, c, r) = (pt(s, "a"), pt(s, "b"), pt(s, "c"), n(s, "r"));
                let a0 = js::atan2(a[1] - c[1], a[0] - c[0]);
                let mut turn = js::atan2(b[1] - c[1], b[0] - c[0]) - a0;
                turn -= TAU * (turn / TAU).floor();
                if jv::is_true(s.get("cw")) {
                    turn -= TAU;
                }
                let q = js::max(2.0, (res * js::abs(turn) / TAU - 1e-9).ceil());
                push(&mut pts, a);
                let mut i = 1.0;
                while i < q && pts.len() < 1_000_000 {
                    push(&mut pts, [c[0] + r * js::cos(a0 + turn * i / q), c[1] + r * js::sin(a0 + turn * i / q)]);
                    i += 1.0;
                }
                push(&mut pts, b);
            }
        }
    }
    if pts.len() > 1 {
        let (a, z) = (pts[0], pts[pts.len() - 1]);
        if js::hypot2(a[0] - z[0], a[1] - z[1]) <= 1e-9 {
            pts.pop();
        }
    }
    pts
}

struct Core {
    pts: Vec<[f64; 2]>,
    r: f64,
}
fn core(spec: &Value) -> Core {
    let (kind, size, corner) = (jv::s(spec, "kind"), n(spec, "size"), n(spec, "corner"));
    if kind == "round" {
        return Core { pts: vec![[0.0, 0.0]], r: size / 2.0 };
    }
    Core { pts: corners(count(spec), size / 2.0 - corner), r: corner }
}

/// `tubeWall(f)`: the thinnest wall (mm) between the outside and the inside.
pub fn tube_wall(f: &Value) -> f64 {
    let specs = tube_specs(f);
    let inner = &specs["inner"];
    if inner.is_null() {
        return f64::INFINITY;
    }
    if tube_oval(f) {
        return n(f, "wall");
    }
    let outer = &specs["outer"];
    let (o, i) = (core(outer), core(inner));
    let h = |c: &Core, a: f64| nanmax(c.pts.iter().map(|p| p[0] * js::cos(a) + p[1] * js::sin(a))) + c.r;
    let mut dirs = Vec::new();
    for s in [outer, inner] {
        if jv::s(s, "kind") != "round" {
            let c = count(s);
            let mut k = 0.0;
            while k < c && dirs.len() < 100_000 {
                dirs.push(face_angle(c, k));
                k += 1.0;
            }
        }
    }
    let ip: Vec<[f64; 2]> = i.pts.iter().copied().chain([[0.0, 0.0]]).collect();
    let op: Vec<[f64; 2]> = o.pts.iter().copied().chain([[0.0, 0.0]]).collect();
    for v in &ip {
        for w in &op {
            let (x, y) = (v[0] - w[0], v[1] - w[1]);
            if js::hypot2(x, y) > 1e-12 {
                dirs.push(js::atan2(y, x));
            }
        }
    }
    if dirs.is_empty() {
        dirs.push(0.0);
    }
    nanmin(dirs.iter().map(|&a| h(&o, a) - h(&i, a)))
}

fn ray_psi(s: &Value, th: f64) -> f64 {
    let (c, r) = (pt(s, "c"), n(s, "r"));
    let (ux, uy) = (js::cos(th), js::sin(th));
    let along = c[0] * ux + c[1] * uy;
    let side = c[0] * uy - c[1] * ux;
    let rho = along + js::sqrt(js::max(0.0, r * r - side * side));
    js::atan2(rho * uy - c[1], rho * ux - c[0])
}

/// `tubeArea(segs, a0 = 0, sweep = TAU)`: the area (mm²) inside an outline between the rays at a0 and a0 + sweep.
pub fn tube_area(segs: &[Value], a0: f64, sweep: f64) -> f64 {
    let whole = sweep >= TAU - 1e-12;
    let mut area = 0.0;
    for s in segs {
        let ty = jv::s(s, "type");
        if ty == "ellipse" {
            let (a, b, off) = (n(s, "a"), n(s, "b"), n(s, "off"));
            area += std::f64::consts::PI * a * b - ellipse_perimeter(a, b) * off + std::f64::consts::PI * off * off;
            continue;
        }
        if ty == "circle" {
            let r = n(s, "r");
            area += r * r * (if whole { TAU } else { sweep }) / 2.0;
            continue;
        }
        let (sa, sb) = (pt(s, "a"), pt(s, "b"));
        let t0 = js::atan2(sa[1], sa[0]);
        let mut t1 = js::atan2(sb[1], sb[0]);
        let mut guard = 0;
        while t1 <= t0 && guard < 64 {
            t1 += TAU;
            guard += 1;
        }
        let mut clips: Vec<[f64; 2]> = Vec::new();
        if whole {
            clips.push([t0, t1]);
        } else {
            let b0 = a0 - TAU * (a0 / TAU).floor();
            for k in [-2.0, -1.0, 0.0, 1.0] {
                let lo = js::max(t0, b0 + k * TAU);
                let hi = js::min(t1, b0 + sweep + k * TAU);
                if hi > lo {
                    clips.push([lo, hi]);
                }
            }
        }
        for [lo, hi] in clips {
            if ty == "line" {
                let (dx, dy) = (sb[0] - sa[0], sb[1] - sa[1]);
                let l = js::hypot2(dx, dy);
                let (nx, ny) = (dy / l, -dx / l);
                let d = sa[0] * nx + sa[1] * ny;
                let phi = js::atan2(ny, nx);
                area += d * d / 2.0 * (js::tan(hi - phi) - js::tan(lo - phi));
            } else {
                let (c, r) = (pt(s, "c"), n(s, "r"));
                let p = ray_psi(s, lo);
                let mut q = ray_psi(s, hi);
                let mut g = 0;
                while q < p - 1e-9 && g < 64 {
                    q += TAU;
                    g += 1;
                }
                area += (r * r * (q - p) + c[0] * r * (js::sin(q) - js::sin(p)) - c[1] * r * (js::cos(q) - js::cos(p))) / 2.0;
            }
        }
    }
    area
}

fn ray_point(s: &Value, th: f64) -> [f64; 2] {
    let (ux, uy) = (js::cos(th), js::sin(th));
    let rho = match jv::s(s, "type") {
        "circle" => n(s, "r"),
        "line" => {
            let (a, b) = (pt(s, "a"), pt(s, "b"));
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let (nx, ny) = (dy, -dx);
            (a[0] * nx + a[1] * ny) / (ux * nx + uy * ny)
        }
        _ => {
            let (c, r) = (pt(s, "c"), n(s, "r"));
            let along = c[0] * ux + c[1] * uy;
            let side = c[0] * uy - c[1] * ux;
            along + js::sqrt(js::max(0.0, r * r - side * side))
        }
    };
    [rho * ux, rho * uy]
}

fn between(segs: &[Value], a0: f64, phi: f64) -> Vec<Value> {
    let mut out: Vec<(f64, Value)> = Vec::new();
    let b0 = a0 - TAU * (a0 / TAU).floor();
    for s in segs {
        let circle = jv::s(s, "type") == "circle";
        let (mut t0, mut t1) = (b0, b0 + phi);
        if !circle {
            let (a, b) = (pt(s, "a"), pt(s, "b"));
            t0 = js::atan2(a[1], a[0]);
            t1 = js::atan2(b[1], b[0]);
            let mut g = 0;
            while t1 <= t0 && g < 64 {
                t1 += TAU;
                g += 1;
            }
        }
        let ks: &[f64] = if circle { &[0.0] } else { &[-2.0, -1.0, 0.0, 1.0, 2.0] };
        for &k in ks {
            let lo = js::max(t0 + k * TAU, b0);
            let hi = js::min(t1 + k * TAU, b0 + phi);
            if !(hi - lo > 1e-9) {
                continue;
            }
            let is_line = jv::s(s, "type") == "line";
            let mut piece = json!({"type": if is_line { "line" } else { "arc" }, "a": pv(ray_point(s, lo)), "b": pv(ray_point(s, hi)), "id": s.get("id").cloned().unwrap_or(Value::Null)});
            if !is_line {
                jv::set(&mut piece, "c", s.get("c").cloned().unwrap_or(Value::Null));
                jv::set(&mut piece, "r", s.get("r").cloned().unwrap_or(Value::Null));
                jv::set(&mut piece, "mid", pv(ray_point(s, (lo + hi) / 2.0)));
            }
            out.push((lo, piece));
        }
    }
    out.sort_by(|x, y| x.0.partial_cmp(&y.0).unwrap_or(std::cmp::Ordering::Equal));
    out.into_iter().map(|x| x.1).collect()
}

fn back(s: &Value) -> Value {
    let mut o = s.clone();
    jv::set(&mut o, "a", s.get("b").cloned().unwrap_or(Value::Null));
    jv::set(&mut o, "b", s.get("a").cloned().unwrap_or(Value::Null));
    if jv::s(s, "type") == "arc" {
        jv::set(&mut o, "cw", json!(true));
    }
    o
}

/// `tubeLoop(f, sweep, start)`: a tube cut by angle as one closed outline, counter-clockwise.
pub fn tube_loop(f: &Value, sweep: Option<f64>, start: Option<f64>) -> Vec<Value> {
    let sweep = sweep.unwrap_or_else(|| nz(f, "sweep", 360.0));
    let start = start.unwrap_or_else(|| or0(n(f, "start")));
    let specs = tube_specs(f);
    let (outer, inner) = (&specs["outer"], &specs["inner"]);
    let a0 = start * std::f64::consts::PI / 180.0;
    let phi = sweep * std::f64::consts::PI / 180.0;
    let a1 = a0 + phi;
    if tube_rounded(f) {
        let (rr, r) = (n(outer, "size") / 2.0, n(inner, "size") / 2.0);
        let m = (rr + r) / 2.0;
        let h = (rr - r) / 2.0;
        let arc = |c: [f64; 2], rad: f64, from: f64, to: f64, id: &str, cw: bool| {
            let mut o = json!({"type": "arc", "c": pv(c), "r": jv::num(rad),
                "a": pv([c[0] + rad * js::cos(from), c[1] + rad * js::sin(from)]),
                "mid": pv([c[0] + rad * js::cos((from + to) / 2.0), c[1] + rad * js::sin((from + to) / 2.0)]),
                "b": pv([c[0] + rad * js::cos(to), c[1] + rad * js::sin(to)]), "id": id});
            if cw {
                jv::set(&mut o, "cw", json!(true));
            }
            o
        };
        return vec![
            arc([0.0, 0.0], rr, a0, a1, "side", false),
            arc(at(m, a1), h, a1, a1 + std::f64::consts::PI, "cut1", false),
            arc([0.0, 0.0], r, a1, a0, "inner", true),
            arc(at(m, a0), h, a0 + std::f64::consts::PI, a0 + TAU, "cut0", false),
        ];
    }
    let out = between(&tube_outline(outer, "side"), a0, phi);
    let hole: Vec<Value> =
        if inner.is_null() { Vec::new() } else { between(&tube_outline(inner, "inner"), a0, phi).iter().rev().map(back).collect() };
    let line = |a: [f64; 2], b: [f64; 2], id: &str| json!({"type": "line", "a": pv(a), "b": pv(b), "id": id});
    // the JS reads out[0] and throws on an empty outline; here none is made
    let (Some(f0), Some(l0)) = (out.first(), out.last()) else { return Vec::new() };
    let (first, last) = (pt(f0, "a"), pt(l0, "b"));
    let mut res = out.clone();
    if hole.is_empty() {
        res.push(line(last, [0.0, 0.0], "cut1"));
        res.push(line([0.0, 0.0], first, "cut0"));
        return res;
    }
    res.push(line(last, pt(&hole[0], "a"), "cut1"));
    let hl = pt(&hole[hole.len() - 1], "b");
    res.extend(hole);
    res.push(line(hl, first, "cut0"));
    res
}

/// `tubeVolume(f, sweep = 360, start = 0)`.
pub fn tube_volume(f: &Value, sweep: f64, start: f64) -> f64 {
    let specs = tube_specs(f);
    let (outer, inner) = (&specs["outer"], &specs["inner"]);
    if tube_rounded(f) {
        let (rr, r) = (n(outer, "size") / 2.0, n(inner, "size") / 2.0);
        let h = (rr - r) / 2.0;
        return ((sweep * std::f64::consts::PI / 180.0) * (rr - r) * (rr + r) / 2.0 + std::f64::consts::PI * h * h) * n(f, "height");
    }
    let a = |spec: &Value, tag: &str| {
        tube_area(&tube_outline(spec, tag), start * std::f64::consts::PI / 180.0, sweep * std::f64::consts::PI / 180.0)
    };
    (a(outer, "side") - if inner.is_null() { 0.0 } else { a(inner, "inner") }) * n(f, "height")
}

fn pos(v: f64) -> bool {
    v.is_finite() && v > 0.0
}
fn sides_ok(x: f64) -> bool {
    js::is_integer(x) && x >= TUBE_MIN_SIDES && x <= TUBE_MAX_SIDES
}

/// `tubeProblem(f)`: a `shape.err.*` key when a profiled tube's sizes cannot make it.
pub fn tube_problem(f: &Value) -> Option<&'static str> {
    if !TUBE_OUTERS.contains(&tube_outer(f).as_str()) || !TUBE_INNERS.contains(&tube_inner(f).as_str()) {
        return Some("shape.err.kind");
    }
    let size = tube_outer_size(f);
    if !(pos(size) && pos(n(f, "height"))) {
        return Some("shape.err.positive");
    }
    if tube_oval(f) {
        return oval_problem(f);
    }
    if tube_outer(f) == "poly" && !sides_ok(nz(f, "sides", 6.0)) {
        return Some("shape.err.tube_sides");
    }
    if tube_inner(f) == "poly" && !sides_ok(n(&tube_specs(f)["inner"], "n")) {
        return Some("shape.err.tube_sides");
    }
    let corner = or0(n(f, "corner"));
    if tube_outer(f) == "square" && !(corner.is_finite() && corner >= 0.0 && 2.0 * corner <= size) {
        return Some("shape.err.tube_corner");
    }
    if tube_inner(f) == "none" {
        return None;
    }
    if tube_inner(f) == "same" {
        if !pos(n(f, "wall")) {
            return Some("shape.err.positive");
        }
        if !(2.0 * n(f, "wall") < size) {
            return Some("shape.err.tube_inside");
        }
    } else if !pos(n(f, "bore")) {
        return Some("shape.err.positive");
    }
    let wall = tube_wall(f);
    if !(wall > 0.0) {
        return Some("shape.err.tube_inside");
    }
    if wall < TUBE_LEAST_WALL - 1e-9 {
        return Some("shape.err.tube_thin");
    }
    if tube_rounded(f) {
        let gap = (360.0 - n(f, "sweep")) * std::f64::consts::PI / 180.0;
        let specs = tube_specs(f);
        let isz = n(&specs["inner"], "size");
        let h = (size - isz) / 4.0;
        let m = (size + isz) / 4.0;
        if gap < std::f64::consts::PI && m * js::sin(gap / 2.0) <= h * (1.0 + 1e-9) {
            return Some("shape.err.tube_ends");
        }
    }
    None
}

/// `ellipseWallMax(f)`.
pub fn ellipse_wall_max(f: &Value) -> f64 {
    let w = n(f, "width") / 2.0;
    w * w / (n(f, "length") / 2.0)
}

fn oval_problem(f: &Value) -> Option<&'static str> {
    if !(pos(n(f, "length")) && pos(n(f, "width"))) {
        return Some("shape.err.positive");
    }
    if n(f, "length") < n(f, "width") {
        return Some("shape.err.oval_length");
    }
    if nz(f, "sweep", 360.0) < 360.0 {
        return Some("shape.err.oval_sweep");
    }
    if tube_inner(f) == "none" {
        return None;
    }
    if tube_inner(f) != "same" {
        return Some("shape.err.oval_inner");
    }
    if !pos(n(f, "wall")) {
        return Some("shape.err.positive");
    }
    if n(f, "wall") < TUBE_LEAST_WALL - 1e-9 {
        return Some("shape.err.tube_thin");
    }
    if tube_outer(f) == "slot" {
        return if 2.0 * n(f, "wall") < n(f, "width") { None } else { Some("shape.err.tube_inside") };
    }
    if n(f, "wall") < ellipse_wall_max(f) { None } else { Some("shape.err.ellipse_wall") }
}

/// `tubeFitBore(f)`.
pub fn tube_fit_bore(f: &Value) -> f64 {
    let w = n(f, "wall");
    let wall = if w >= TUBE_LEAST_WALL { w } else { TUBE_LEAST_WALL };
    let mut b = tube_outer_size(f) - 2.0 * wall;
    let mut i = 0;
    while i < 80 && b > 0.0 {
        let mut g = f.clone();
        jv::set(&mut g, "bore", jv::num(b));
        if !(tube_wall(&g) < wall - 1e-9) {
            break;
        }
        b *= 0.97;
        i += 1;
    }
    js::prec_num(js::max(b, 0.001), 3)
}

/// `tubeSides(f, { O, ex, ey, n }, dir)`: the flat and round faces of a profiled tube's sides.
pub fn tube_sides(f: &Value, o: [f64; 3], ex: [f64; 3], ey: [f64; 3], nrm: [f64; 3], dir: f64) -> Vec<Value> {
    let specs = tube_specs(f);
    let w = |p: [f64; 2], z: f64| -> Value { json!([0, 1, 2].map(|i| o[i] + ex[i] * p[0] + ey[i] * p[1] + nrm[i] * z)) };
    let d = |x: f64, y: f64| -> Value { json!([0, 1, 2].map(|i| ex[i] * x + ey[i] * y)) };
    let mut out = Vec::new();
    for (spec, tag, sign) in [(&specs["inner"], "inner", -1.0), (&specs["outer"], "side", 1.0)] {
        if spec.is_null() {
            continue;
        }
        for seg in tube_outline(spec, tag) {
            let id = jv::s(&seg, "id").to_string();
            let mut face =
                json!({"name": id, "seg": seg, "outer": tag == "side", "entity": id.split(':').nth(1).map_or(Value::Null, |s| json!(s))});
            match jv::s(&seg, "type") {
                "line" => {
                    let (a, b) = (pt(&seg, "a"), pt(&seg, "b"));
                    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                    let l = js::hypot2(dx, dy);
                    jv::set(
                        &mut face,
                        "plane",
                        json!({"n": d(sign * dy / l, -sign * dx / l), "p": w([(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0], dir * n(f, "height") / 2.0)}),
                    );
                }
                "ellipse" => {}
                _ => jv::set(&mut face, "axis", json!({"o": w(pt(&seg, "c"), 0.0), "r": seg.get("r").cloned().unwrap_or(Value::Null)})),
            }
            out.push(face);
        }
    }
    out
}
