//! cam-relief.js — 0.13 MW.19: corner reliefs ("dogbone", "T-bone") in the toolpath, for the 2D contour and pocket
//! operations (DOM-free). A round tool leaves a radius in every inside corner; this overcuts the corner in the
//! TOOLPATH only: at each sharp inside corner of the tool-centre path the tool goes out to the relief position along a
//! straight line and comes back. Prims are the JSON values of [`crate::cam_offset`]; the relief lines carry `rl: true`.

use crate::cam_offset as o;
use crate::js;
use crate::jv;
use serde_json::Value;

/// `RELIEF_CHOICES`.
pub const RELIEF_CHOICES: [&str; 3] = ["none", "dogbone", "tbone"];
/// `RELIEF_SIDES`.
pub const RELIEF_SIDES: [&str; 2] = ["long", "short"];

fn pt(v: Option<&Value>) -> [f64; 2] {
    let a = jv::arr(v);
    let g = |i: usize| a.get(i).and_then(|x| jv::as_num(Some(x))).unwrap_or(f64::NAN);
    [g(0), g(1)]
}
fn sub(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [a[0] - b[0], a[1] - b[1]]
}
fn add(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [a[0] + b[0], a[1] + b[1]]
}
fn mul(a: [f64; 2], k: f64) -> [f64; 2] {
    [a[0] * k, a[1] * k]
}
fn dot(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}
fn cr(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}
fn nrm(a: [f64; 2]) -> [f64; 2] {
    let l = js::hypot2(a[0], a[1]);
    let l = if l != 0.0 && !l.is_nan() { l } else { 1.0 };
    [a[0] / l, a[1] / l]
}

/// `isVertex(q, loops)`: is q the start of some prim of the loops (within 1e-4)?
pub fn is_vertex(q: [f64; 2], loops: &[Vec<Value>]) -> bool {
    loops.iter().any(|l| {
        l.iter().any(|p| {
            let s = pt(p.get("s"));
            js::hypot2(s[0] - q[0], s[1] - q[1]) <= 1e-4
        })
    })
}

fn loops_of(v: Option<&Value>) -> Vec<Vec<Value>> {
    jv::arr(v).iter().map(|l| jv::arr(Some(l)).to_vec()).collect()
}

/// `reliefAt(a, b, opts)`: the excursion for the corner where prim a (a line) ends and prim b (a line) starts, or
/// `None`. `opts` is `{style, side, R, d, outline (region loops)}` → `{v, q, corner}`: the corner of the path, the
/// relief position (centre of the tool) and the wall corner.
pub fn relief_at(a: &Value, b: &Value, opts: &Value) -> Option<Value> {
    if jv::s(a, "k") != "L" || jv::s(b, "k") != "L" {
        return None;
    }
    let (as_, ae, bs, be) = (pt(a.get("s")), pt(a.get("e")), pt(b.get("s")), pt(b.get("e")));
    let ti = nrm(sub(ae, as_));
    let to = nrm(sub(be, bs));
    let turn = js::atan2(cr(ti, to), dot(ti, to));
    let phi = turn.abs();
    if !(phi > 5.0 * std::f64::consts::PI / 180.0 && phi < 175.0 * std::f64::consts::PI / 180.0) {
        return None;
    }
    let v = ae;
    let (r, d) = (jv::n(opts, "R"), jv::n(opts, "d"));
    let outline = loops_of(opts.get("outline"));
    for s in [1.0, -1.0] {
        let n1 = mul([-ti[1], ti[0]], s);
        let n2 = mul([-to[1], to[0]], s);
        let den = 1.0 + dot(n1, n2);
        if den < 1e-9 {
            continue;
        }
        let c = add(v, mul(add(n1, n2), d / den));
        if !is_vertex(c, &outline) {
            continue;
        }
        let t = js::min(js::min(o::length_of(a), o::length_of(b)), 2.0) * 0.5;
        if o::dist_to_loops(add(c, mul(ti, -t)), &outline, f64::NEG_INFINITY) > 1e-4
            || o::dist_to_loops(add(c, mul(to, t)), &outline, f64::NEG_INFINITY) > 1e-4
        {
            continue;
        }
        let vc = sub(c, v);
        let l = js::hypot2(vc[0], vc[1]);
        let q = if jv::s(opts, "style") == "dogbone" {
            if l <= r + 1e-9 {
                return None;
            }
            add(c, mul(nrm(sub(v, c)), r))
        } else {
            let (la, lb) = (o::length_of(a), o::length_of(b));
            let use_a = if jv::s(opts, "side") == "short" { la <= lb } else { la >= lb };
            let dir = if use_a { mul(ti, -1.0) } else { to };
            add(c, mul(dir, r / js::sin(phi)))
        };
        if js::hypot2(q[0] - v[0], q[1] - v[1]) < 1e-6 {
            return None;
        }
        return Some(jv::obj(vec![("v", jv::pt2(v)), ("q", jv::pt2(q)), ("corner", jv::pt2(c))]));
    }
    None
}

/// `relieveLoop(loop, opts, closed)`: the loop with an out-and-back line at each sharp inside corner. `closed` loops
/// also get the corner where the last prim meets the first (its excursion is appended at the end). → `(loop, count)`.
pub fn relieve_loop(loop_: &[Value], opts: Option<&Value>, closed: bool) -> (Vec<Value>, usize) {
    let Some(opts) = opts.filter(|v| jv::truthy(Some(v))) else { return (loop_.to_vec(), 0) };
    let style = jv::truthy(opts.get("style")) && !jv::is_str(opts.get("style"), "none");
    if !style {
        return (loop_.to_vec(), 0);
    }
    let mut out = Vec::new();
    let mut count = 0;
    let n = loop_.len();
    for k in 0..n {
        out.push(loop_[k].clone());
        if k + 1 == n && !closed {
            break;
        }
        let nxt = &loop_[(k + 1) % n];
        let Some(r) = relief_at(&loop_[k], nxt, opts) else { continue };
        let (v, q) = (pt(r.get("v")), pt(r.get("q")));
        let mut go = o::line(v, q);
        let mut back = o::line(q, v);
        jv::set(&mut go, "rl", Value::Bool(true));
        jv::set(&mut back, "rl", Value::Bool(true));
        out.push(go);
        out.push(back);
        count += 1;
    }
    (out, count)
}
