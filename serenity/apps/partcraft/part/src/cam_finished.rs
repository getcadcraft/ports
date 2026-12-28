//! cam-finished.js — 0.16 MW.1157: what the finished-part view is made of, as plain data.
//!
//! [`finished_parts`] → `{ frameHoles, raised, tabs }`: loops cut through the board's frame, for a drawing the part's
//! raised outline with its inside openings, and the bridges (tabs) from each contour's path and cut view;
//! [`pin_holes`] makes one polygon per pin; [`merge_holes`] joins holes that overlap (a pin hole that reaches over the
//! cut channel) and drops a hole inside another.

use crate::js;
use crate::jv;
use serde_json::Value;

type P2 = [f64; 2];

fn pts_of(v: Option<&Value>) -> Vec<P2> {
    jv::arr(v)
        .iter()
        .map(|p| {
            let a = jv::arr(Some(p));
            let g = |i: usize| a.get(i).and_then(|x| jv::as_num(Some(x))).unwrap_or(f64::NAN);
            [g(0), g(1)]
        })
        .collect()
}
fn loops_of(v: Option<&Value>) -> Vec<Vec<P2>> {
    jv::arr(v).iter().map(|l| pts_of(Some(l))).collect()
}
fn loop_json(l: &[P2]) -> Value {
    Value::Array(l.iter().map(|p| jv::pt2(*p)).collect())
}

/// `area(l)`: the signed area of a loop (counter-clockwise positive).
pub fn area(l: &[P2]) -> f64 {
    let mut a = 0.0;
    for i in 0..l.len() {
        let (p, q) = (l[i], l[(i + 1) % l.len()]);
        a += p[0] * q[1] - q[0] * p[1];
    }
    a / 2.0
}

/// `inLoop(l, q)`: is q inside the polygon l (even-odd)?
pub fn in_loop(l: &[P2], q: P2) -> bool {
    let mut c = false;
    if l.is_empty() {
        return c;
    }
    let mut j = l.len() - 1;
    for i in 0..l.len() {
        let (a, b) = (l[i], l[j]);
        if (a[1] > q[1]) != (b[1] > q[1]) && q[0] < ((b[0] - a[0]) * (q[1] - a[1])) / (b[1] - a[1]) + a[0] {
            c = !c;
        }
        j = i;
    }
    c
}

/// `usableView(c)`: a cut view that has a shape to show.
pub fn usable_view(c: Option<&Value>) -> bool {
    let Some(c) = c.filter(|v| jv::truthy(Some(v))) else { return false };
    (jv::truthy(c.get("grow")) || jv::truthy(c.get("inside")))
        && c.get("channel").is_some_and(|ch| ch.as_array().is_some_and(|a| !a.is_empty()))
}

/// `onLoop(v, s)`: the point and direction at share `s` of a tab view's loop (`v.pts`).
pub fn on_loop(pts: &[P2], s: f64) -> (P2, P2) {
    let mut cum = vec![0.0];
    for k in 0..pts.len() {
        let (a, b) = (pts[k], pts[(k + 1) % pts.len()]);
        let last = cum[k];
        cum.push(last + js::hypot2(b[0] - a[0], b[1] - a[1]));
    }
    let tot = cum[cum.len() - 1];
    let at = (((s % 1.0) + 1.0) % 1.0) * tot;
    let mut k = 0;
    while k + 1 < pts.len() && cum[k + 1] < at {
        k += 1;
    }
    let (a, b) = (pts[k], pts[(k + 1) % pts.len()]);
    let l0 = cum[k + 1] - cum[k];
    let l = if l0 == 0.0 || l0.is_nan() { 1.0 } else { l0 };
    let u = (at - cum[k]) / l;
    ([a[0] + (b[0] - a[0]) * u, a[1] + (b[1] - a[1]) * u], [(b[0] - a[0]) / l, (b[1] - a[1]) / l])
}

/// `finishedParts(paths, stock, sheet)`.
pub fn finished_parts(paths: &[Value], stock: &Value, sheet: bool) -> Value {
    let mut frame_holes: Vec<Value> = Vec::new();
    let mut raised: Vec<Value> = Vec::new();
    let mut tabs: Vec<Value> = Vec::new();
    let mut grows: Vec<&Value> = Vec::new();
    let mut insides: Vec<&Value> = Vec::new();
    let cut_views = |p: &Value| -> Vec<Value> {
        p.get("info").and_then(|i| i.get("cutView")).filter(|v| jv::truthy(Some(v))).map(|v| jv::arr(Some(v)).to_vec()).unwrap_or_default()
    };
    let views: Vec<Vec<Value>> = paths.iter().map(cut_views).collect();
    for cvs in &views {
        for c in cvs {
            if usable_view(Some(c)) {
                if jv::truthy(c.get("grow")) {
                    grows.push(c);
                } else {
                    insides.push(c);
                }
            }
        }
    }
    let free = |lp: &[P2]| {
        !grows.iter().any(|g| loops_of(g.get("channel")).iter().any(|ch| in_loop(ch, lp.first().copied().unwrap_or([f64::NAN, f64::NAN]))))
    };
    for g in &grows {
        frame_holes.extend(jv::arr(g.get("channel")).iter().cloned());
    }
    for c in &insides {
        for o in jv::arr(c.get("outline")) {
            if free(&pts_of(Some(o))) {
                frame_holes.push(o.clone());
            }
        }
    }
    if sheet {
        for g in &grows {
            for o in jv::arr(g.get("outline")) {
                let ol = pts_of(Some(o));
                let mut holes: Vec<Value> = Vec::new();
                for c in &insides {
                    for h in jv::arr(c.get("outline")) {
                        let hl = pts_of(Some(h));
                        if in_loop(&ol, hl.first().copied().unwrap_or([f64::NAN, f64::NAN])) {
                            holes.push(h.clone());
                        }
                    }
                }
                raised.push(jv::obj(vec![
                    ("outline", o.clone()),
                    ("holes", Value::Array(holes)),
                    ("z", g.get("z").cloned().unwrap_or(Value::Null)),
                ]));
            }
        }
    }
    let z0 = jv::arr(stock.get("min")).get(2).and_then(|v| jv::as_num(Some(v))).unwrap_or(f64::NAN);
    for (pi, p) in paths.iter().enumerate() {
        let cvs = &views[pi];
        let tv = p.get("info").and_then(|i| i.get("tabView")).filter(|v| jv::truthy(Some(v)));
        for v in tv.map(|v| jv::arr(Some(v))).unwrap_or(&[]) {
            let cvn = jv::n(v, "cv");
            let idx = if v.get("cv").is_some_and(|x| !x.is_null()) && cvn >= 0.0 { cvn as usize } else { 0 };
            let cv = cvs.get(idx);
            if !usable_view(cv) {
                continue;
            }
            let Some(cv) = cv else { continue };
            let half = jv::n(cv, "tabW") / 2.0;
            let r = jv::n(cv, "R");
            let vp = pts_of(v.get("pts"));
            for x in jv::arr(v.get("tabs")) {
                if jv::truthy(x.get("why")) {
                    continue;
                }
                let (cp, dir) = on_loop(&vp, jv::n(x, "s"));
                let nrm = [-dir[1], dir[0]];
                let q = |a: f64, b: f64| -> Value { jv::pt2([cp[0] + dir[0] * a + nrm[0] * b, cp[1] + dir[1] * a + nrm[1] * b]) };
                let top = jv::n(cv, "tabTop");
                let mut o = jv::obj(vec![
                    ("poly", Value::Array(vec![q(-half, -r), q(half, -r), q(half, r), q(-half, r)])),
                    ("z0", jv::num(js::max(z0, top - jv::n(cv, "tabH")))),
                    ("z1", jv::num(top)),
                ]);
                if jv::truthy(cv.get("tri")) {
                    jv::set(&mut o, "ridge", Value::Array(vec![q(0.0, -r), q(0.0, r)]));
                }
                tabs.push(o);
            }
        }
    }
    jv::obj(vec![("frameHoles", Value::Array(frame_holes)), ("raised", Value::Array(raised)), ("tabs", Value::Array(tabs))])
}

const PHASE: f64 = 0.0137;

/// `pinHoles(pins, dia, n)`: one polygon of n >= 32 sides per pin.
pub fn pin_holes(pins: &[P2], dia: f64, n: f64) -> Vec<Vec<P2>> {
    let ni = if n.is_finite() { (n.trunc() as i64) as i32 } else { 0 };
    let nn = js::max(32.0, f64::from(ni)) as usize;
    let r = dia / 2.0;
    pins.iter()
        .map(|&[x, y]| {
            (0..nn)
                .map(|i| {
                    let a = (2.0 * std::f64::consts::PI * i as f64) / nn as f64 + PHASE;
                    [x + r * a.cos(), y + r * a.sin()]
                })
                .collect()
        })
        .collect()
}

fn ccw(l: &[P2]) -> Vec<P2> {
    if area(l) < 0.0 { l.iter().rev().copied().collect() } else { l.to_vec() }
}

struct Hit {
    t: f64,
    p: P2,
}
fn seg_hit(p: P2, p2: P2, q: P2, q2: P2) -> Option<Hit> {
    let d = (p2[0] - p[0]) * (q2[1] - q[1]) - (p2[1] - p[1]) * (q2[0] - q[0]);
    if d.abs() < 1e-14 {
        return None;
    }
    let t = ((q[0] - p[0]) * (q2[1] - q[1]) - (q[1] - p[1]) * (q2[0] - q[0])) / d;
    let u = ((q[0] - p[0]) * (p2[1] - p[1]) - (q[1] - p[1]) * (p2[0] - p[0])) / d;
    if t > 1e-9 && t < 1.0 - 1e-9 && u > 1e-9 && u < 1.0 - 1e-9 {
        Some(Hit { t, p: [p[0] + t * (p2[0] - p[0]), p[1] + t * (p2[1] - p[1])] })
    } else {
        None
    }
}

#[derive(Clone, Copy)]
struct Node {
    p: P2,
    x: bool,
}

/// `unionOfTwo(A, B)`: the union of two simple loops (any orientation) when their outlines cross: one loop; None when
/// they do not cross (one holds the other, or they are apart).
pub fn union_of_two(a0: &[P2], b0: &[P2]) -> Option<Vec<P2>> {
    let a = ccw(a0);
    let b = ccw(b0);
    let with_cuts = |l: &[P2], other: &[P2]| -> Vec<Node> {
        let mut out = Vec::new();
        for i in 0..l.len() {
            let (pa, pb) = (l[i], l[(i + 1) % l.len()]);
            let mut hits: Vec<Hit> = Vec::new();
            for j in 0..other.len() {
                if let Some(h) = seg_hit(pa, pb, other[j], other[(j + 1) % other.len()]) {
                    hits.push(h);
                }
            }
            hits.sort_by(|x, y| x.t.partial_cmp(&y.t).unwrap_or(std::cmp::Ordering::Equal));
            out.push(Node { p: pa, x: false });
            for h in hits {
                out.push(Node { p: h.p, x: true });
            }
        }
        out
    };
    let la = with_cuts(&a, &b);
    let lb = with_cuts(&b, &a);
    if !la.iter().any(|q| q.x) {
        return None;
    }
    let start_i = la.iter().position(|q| !q.x && !in_loop(&b, q.p))?;
    let mut out: Vec<P2> = Vec::new();
    // which loop `list` is: 0 = LA, 1 = LB
    let lists = [&la, &lb];
    let mut li = 0usize;
    let mut i = start_i as i64;
    let mut on_a = true;
    let mut guard = 0;
    let pos = |l: &[Node], p: P2| -> i64 {
        l.iter().position(|q| q.x && (q.p[0] - p[0]).abs() < 1e-9 && (q.p[1] - p[1]).abs() < 1e-9).map(|k| k as i64).unwrap_or(-1)
    };
    while guard < 20000 {
        guard += 1;
        let list = lists[li];
        let q = list[i as usize];
        out.push(q.p);
        let nxt = (i as usize + 1) % list.len();
        let nq = list[nxt];
        if nq.x {
            out.push(nq.p);
            let j = pos(lists[1 - li], nq.p);
            if j < 0 {
                return None;
            }
            li = 1 - li;
            on_a = !on_a;
            i = j;
            let after = lists[li][(i as usize + 1) % lists[li].len()].p;
            let probe = [(nq.p[0] + after[0]) / 2.0, (nq.p[1] + after[1]) / 2.0];
            let outside = if on_a { !in_loop(&b, probe) } else { !in_loop(&a, probe) };
            if !outside {
                li = 1 - li;
                on_a = !on_a;
                i = pos(lists[li], nq.p);
            }
        }
        let len = lists[li].len() as i64;
        i = (i + 1).rem_euclid(len);
        if li == 0 && i == start_i as i64 {
            break;
        }
        if out.len() > 20000 {
            return None;
        }
    }
    if out.len() >= 3 { Some(out) } else { None }
}

/// `mergeHoles(holes)`: holes that overlap are one hole; a hole inside another is dropped. Keeps the rest as they are.
pub fn merge_holes(holes: &[Vec<P2>]) -> Vec<Vec<P2>> {
    let mut list: Vec<Vec<P2>> = holes.to_vec();
    for _round in 0..50 {
        let mut changed = false;
        'outer: for i in 0..list.len() {
            for j in i + 1..list.len() {
                if let Some(u) = union_of_two(&list[i], &list[j]) {
                    list.remove(j);
                    list[i] = u;
                    changed = true;
                    break 'outer;
                }
                let first = |l: &Vec<P2>| l.first().copied().unwrap_or([f64::NAN, f64::NAN]);
                if in_loop(&list[i], first(&list[j])) && list[j].iter().all(|&q| in_loop(&list[i], q)) {
                    list.remove(j);
                    changed = true;
                    break 'outer;
                }
                if in_loop(&list[j], first(&list[i])) && list[i].iter().all(|&q| in_loop(&list[j], q)) {
                    list.remove(i);
                    changed = true;
                    break 'outer;
                }
            }
        }
        if !changed {
            break;
        }
    }
    list
}

/// A list of loops as the JSON the oracle compares.
pub fn loops_json(ls: &[Vec<P2>]) -> Value {
    Value::Array(ls.iter().map(|l| loop_json(l)).collect())
}
