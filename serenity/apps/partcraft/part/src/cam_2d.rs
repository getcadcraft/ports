//! cam-2d.js — Manufacture straight from a drawing (0.14 MW.275; DOM-free). A sketch becomes closed shapes the 2D
//! toolpaths can cut with no solid ([`loops_of`], [`open_chains`], [`place_loop`], [`sheet_of`]), plus the two path
//! helpers this brought: the back-and-forth pocket's scan lines ([`scan_rows`], [`zigzag`]) and the clipping that
//! leaves a detail bit only what the main bit could not reach ([`beyond`], [`clip_loops`]).
//!
//! Lines, arcs and circles stay exact; splines are flattened to [`FLAT_TOL`]. Ellipses and conics are flattened through
//! the B-spline form that sketch-curves.js builds (`ellipseCurve`, `conicCurve`), which this crate does not have: the
//! caller of [`loops_of_with`] can supply those points, [`loops_of`] leaves such an entity out as the JS does when its
//! curve cannot be made. The letters of a sketch text come from [`crate::sketch_text`] (with the 0.16 single-line and
//! along-a-curve records handled here).

use crate::cam_offset as o;
use crate::js;
use crate::jv;
use crate::sketch::{self, Ent};
use crate::sketch_text;
use crate::spline;
use serde_json::Value;
use std::collections::{HashMap, HashSet};

type P2 = [f64; 2];

/// `FLAT_TOL`: mm, how far a flattened spline or ellipse may be from the curve.
pub const FLAT_TOL: f64 = 0.005;
/// `REST_EPS`: mm, material the main bit left that is thinner than this is not worth a detail pass.
pub const REST_EPS: f64 = 0.005;
/// `MAX_LOOPS`.
pub const MAX_LOOPS: usize = 5000;

/// `idRank(id)`: the first run of digits in the id as a number, else 0.
pub fn id_rank(id: &Value) -> f64 {
    let s = js::string_of(Some(id));
    let digits: String = s.chars().skip_while(|c| !c.is_ascii_digit()).take_while(char::is_ascii_digit).collect();
    if digits.is_empty() { 0.0 } else { js::str_num(&digits) }
}
fn id_less(a: &Value, b: &Value) -> bool {
    match (a.as_f64(), b.as_f64()) {
        (Some(x), Some(y)) if a.is_number() && b.is_number() => x < y,
        _ => js::cmp16(&js::string_of(Some(a)), &js::string_of(Some(b))) == core::cmp::Ordering::Less,
    }
}
/// The sort `(a, b) => idRank(a) - idRank(b) || (a < b ? -1 : 1)` as an ordering.
fn id_cmp(a: &Value, b: &Value) -> core::cmp::Ordering {
    let d = id_rank(a) - id_rank(b);
    if d != 0.0 && !d.is_nan() {
        return if d < 0.0 { core::cmp::Ordering::Less } else { core::cmp::Ordering::Greater };
    }
    if id_less(a, b) { core::cmp::Ordering::Less } else { core::cmp::Ordering::Greater }
}
fn first_id(ids: &[Value]) -> Value {
    let mut v: Vec<&Value> = ids.iter().collect();
    v.sort_by(|a, b| id_cmp(a, b));
    v.first().map_or(Value::Null, |x| (*x).clone())
}

fn pt(v: Option<&Value>) -> P2 {
    let a = jv::arr(v);
    let g = |i: usize| a.get(i).and_then(|x| jv::as_num(Some(x))).unwrap_or(f64::NAN);
    [g(0), g(1)]
}
fn ps(p: &Value) -> P2 {
    pt(p.get("s"))
}
fn pe(p: &Value) -> P2 {
    pt(p.get("e"))
}
fn dist(a: P2, b: P2) -> f64 {
    js::hypot2(a[0] - b[0], a[1] - b[1])
}
fn rejoin(q: &Value, s: P2, e: P2) -> Value {
    if jv::s(q, "k") == "L" {
        o::line(s, e)
    } else {
        o::arc(pt(q.get("c")), jv::n(q, "r"), jv::n(q, "a0"), jv::n(q, "sw"), Some(s), Some(e))
    }
}

struct Seg {
    id: Value,
    s: P2,
    e: P2,
    prims: Vec<Value>,
    n0: usize,
    n1: usize,
}
struct Node {
    p: P2,
    segs: Vec<usize>,
}

fn polyline_prims(pts: &[P2]) -> Vec<Value> {
    let mut prims = Vec::new();
    for w in pts.windows(2) {
        if dist(w[0], w[1]) > 1e-9 {
            prims.push(o::line(w[0], w[1]));
        }
    }
    prims
}

/// `loopsOf(sk, tol)` without ellipses and conics (see the module text): → `{loops, open, branched, chains}`.
pub fn loops_of(sk: &Value, tol: f64) -> Value {
    loops_of_with(sk, tol, &|_| None)
}

/// `loopsOf(sk, tol)`: a sketch's closed shapes (counter-clockwise, area, parent shape, depth, box), the number of
/// open curve ends dropped (`open`), the curves of closed chains that fork (`branched`) and the open `chains`.
/// `flat` gives the flattened points and the closed flag of an ellipse or conic entity (`None`: left out).
pub fn loops_of_with(sk: &Value, tol: f64, flat: &dyn Fn(&Value) -> Option<(Vec<P2>, bool)>) -> Value {
    let join = js::max(o::JOIN, 1e-6 * js::max(1.0, sketch::extent(sk)));
    let mut closed: Vec<(Value, Vec<Value>)> = Vec::new();
    let mut segs: Vec<Seg> = Vec::new();
    let mut polyline = |id: Value, pts: &[P2], is_closed: bool, closed: &mut Vec<(Value, Vec<Value>)>, segs: &mut Vec<Seg>| {
        let mut prims = polyline_prims(pts);
        if prims.is_empty() {
            return;
        }
        let (Some(first), Some(last_pt)) = (pts.first(), pts.last()) else { return };
        if is_closed || dist(*first, *last_pt) <= join {
            let n = prims.len();
            let (last_e, last_s, first_s) = (pe(&prims[n - 1]), ps(&prims[n - 1]), ps(&prims[0]));
            if dist(last_e, first_s) > 1e-9 {
                prims.push(o::line(last_e, first_s));
            } else {
                prims[n - 1] = o::line(last_s, first_s);
            }
            if prims.len() >= 3 {
                closed.push((id, prims));
            }
        } else {
            let (s, e) = (ps(&prims[0]), pe(&prims[prims.len() - 1]));
            segs.push(Seg { id, s, e, prims, n0: 0, n1: 0 });
        }
    };
    for e in sketch::entities(sk) {
        if jv::truthy(e.get("construction")) {
            continue;
        }
        let id = e.get("id").cloned().unwrap_or(Value::Null);
        match jv::s(e, "type") {
            "circle" => {
                let r = jv::n(e, "r");
                if r > join {
                    closed.push((id, vec![o::circle(sketch::pxy(sk, jv::s(e, "c")), r, true, 0.0)]));
                }
            }
            "line" => {
                let (a, b) = (sketch::pxy(sk, jv::s(e, "p1")), sketch::pxy(sk, jv::s(e, "p2")));
                if dist(a, b) > join {
                    segs.push(Seg { id, s: a, e: b, prims: vec![o::line(a, b)], n0: 0, n1: 0 });
                }
            }
            "arc" => {
                let (c, r, a0, sweep) = sketch::arc_angles(sk, &Ent::E(e));
                if !(r > join) {
                    continue;
                }
                let (s, end) = (sketch::pxy(sk, jv::s(e, "s")), sketch::pxy(sk, jv::s(e, "e")));
                segs.push(Seg { id, s, e: end, prims: vec![o::arc(c, r, a0, sweep, Some(s), Some(end))], n0: 0, n1: 0 });
            }
            "spline" => {
                let Ok(bs) = sketch::spline_curve(sk, &Ent::E(e)) else { continue };
                let pts = spline::tessellate_tol(&bs, tol);
                polyline(id, &pts, jv::truthy(e.get("closed")) || bs.periodic, &mut closed, &mut segs);
            }
            "ellipse" | "conic" => {
                if let Some((pts, cl)) = flat(e) {
                    polyline(id, &pts, jv::truthy(e.get("closed")) || cl, &mut closed, &mut segs);
                }
            }
            _ => {}
        }
    }
    for tl in all_text_loops(sk) {
        polyline(Value::String(format!("{}.{}", tl.0, tl.1)), &tl.2, true, &mut closed, &mut segs);
    }

    // ends within `join` of each other are one node (a grid of cells keeps thousands of curves quick)
    let mut nodes: Vec<Node> = Vec::new();
    let mut cells: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    let g = join * 4.0;
    let mut node_of = |p: P2, nodes: &mut Vec<Node>| -> usize {
        let (i, j) = (js::i64_of((p[0] / g).floor()), js::i64_of((p[1] / g).floor()));
        for a in (i - 1)..=(i + 1) {
            for b in (j - 1)..=(j + 1) {
                if let Some(v) = cells.get(&(a, b)) {
                    for &k in v {
                        if dist(nodes[k].p, p) <= join * 2.0 {
                            return k;
                        }
                    }
                }
            }
        }
        nodes.push(Node { p, segs: Vec::new() });
        cells.entry((i, j)).or_default().push(nodes.len() - 1);
        nodes.len() - 1
    };
    for si in 0..segs.len() {
        let (s, e) = (segs[si].s, segs[si].e);
        let n0 = node_of(s, &mut nodes);
        let n1 = node_of(e, &mut nodes);
        segs[si].n0 = n0;
        segs[si].n1 = n1;
        nodes[n0].segs.push(si);
        nodes[n1].segs.push(si);
    }
    let mut gone: HashSet<usize> = HashSet::new();
    let degree = |n: usize, gone: &HashSet<usize>, nodes: &[Node], segs: &[Seg]| -> usize {
        nodes[n]
            .segs
            .iter()
            .map(|&si| if gone.contains(&si) { 0 } else { usize::from(segs[si].n0 == n) + usize::from(segs[si].n1 == n) })
            .sum()
    };
    let mut open = 0usize;
    let mut branched = 0usize;
    let mut loose: Vec<usize> = (0..nodes.len()).filter(|&i| degree(i, &gone, &nodes, &segs) == 1).collect();
    while let Some(n) = loose.pop() {
        let Some(&si) = nodes[n].segs.iter().find(|x| !gone.contains(x)) else { continue };
        if degree(n, &gone, &nodes, &segs) != 1 {
            continue;
        }
        gone.insert(si);
        open += 1;
        let other = if segs[si].n0 == n { segs[si].n1 } else { segs[si].n0 };
        if degree(other, &gone, &nodes, &segs) == 1 {
            loose.push(other);
        }
    }
    let mut used: HashSet<usize> = HashSet::new();
    for s0 in 0..segs.len() {
        if used.contains(&s0) || gone.contains(&s0) {
            continue;
        }
        // the whole connected chain first: one that forks anywhere is left out whole
        let mut comp: Vec<usize> = Vec::new();
        let mut todo = vec![s0];
        let mut fork = false;
        used.insert(s0);
        while let Some(s) = todo.pop() {
            comp.push(s);
            for n in [segs[s].n0, segs[s].n1] {
                if degree(n, &gone, &nodes, &segs) > 2 {
                    fork = true;
                }
                for &q in &nodes[n].segs {
                    if !used.contains(&q) && !gone.contains(&q) {
                        used.insert(q);
                        todo.push(q);
                    }
                }
            }
        }
        if fork {
            branched += comp.len();
            continue;
        }
        let mut left: HashSet<usize> = comp.iter().copied().collect();
        let mut prims: Vec<Value> = Vec::new();
        let mut cur = Some(s0);
        let mut from = segs[s0].n0;
        while let Some(s) = cur {
            left.remove(&s);
            let fwd = segs[s].n0 == from;
            let to = if fwd { segs[s].n1 } else { segs[s].n0 };
            if fwd {
                prims.extend(segs[s].prims.iter().cloned())
            } else {
                prims.extend(o::reverse_loop(&segs[s].prims))
            }
            from = to;
            cur = nodes[to].segs.iter().copied().find(|q| left.contains(q));
        }
        // make the joints exact: each curve starts where the one before it ends
        let n = prims.len();
        for k in 0..n {
            let p_e = pe(&prims[k]);
            let j = (k + 1) % n;
            let q = prims[j].clone();
            let e = if j == k { p_e } else { pe(&q) };
            prims[j] = rejoin(&q, p_e, e);
        }
        let ids: Vec<Value> = comp.iter().map(|&x| segs[x].id.clone()).collect();
        closed.push((first_id(&ids), prims));
    }

    let gone_segs: Vec<usize> = (0..segs.len()).filter(|i| gone.contains(i)).collect();
    let mut chains = open_chains(&nodes, &segs, &gone_segs);
    for ts in all_text_strokes(sk) {
        let prims = polyline_prims(&ts.2);
        if !prims.is_empty() {
            chains.push((Value::String(format!("{}.{}", ts.0, ts.1)), prims, Some(ts.0.clone())));
        }
    }
    struct L {
        id: Value,
        prims: Vec<Value>,
        area: f64,
        parent: Value,
        depth: f64,
        bx: [f64; 4],
    }
    let mut loops: Vec<L> = closed
        .into_iter()
        .take(MAX_LOOPS)
        .map(|(id, prims)| {
            let a = o::loop_area(&prims);
            let bx = o::box_of_loops(std::slice::from_ref(&prims));
            L { id, prims: if a < 0.0 { o::reverse_loop(&prims) } else { prims }, area: a.abs(), parent: Value::Null, depth: 0.0, bx }
        })
        .filter(|l| l.area > 1e-8)
        .collect();
    loops.sort_by(|a, b| {
        let d = b.area - a.area;
        if d != 0.0 && !d.is_nan() {
            return if d < 0.0 { core::cmp::Ordering::Less } else { core::cmp::Ordering::Greater };
        }
        let r = id_rank(&a.id) - id_rank(&b.id);
        if r < 0.0 {
            core::cmp::Ordering::Less
        } else if r > 0.0 {
            core::cmp::Ordering::Greater
        } else {
            core::cmp::Ordering::Equal
        }
    });
    // nesting: largest first, so a shape's parent is the last (smallest) earlier shape that holds a point of it
    for i in 0..loops.len() {
        let q = loops[i].prims.first().map_or([f64::NAN, f64::NAN], |p| o::point_at(p, 0.5));
        for j in (0..i).rev() {
            let m = &loops[j];
            if q[0] < m.bx[0] || q[0] > m.bx[2] || q[1] < m.bx[1] || q[1] > m.bx[3] || !(m.area > loops[i].area) {
                continue;
            }
            if o::inside(std::slice::from_ref(&m.prims), q) {
                let (pid, pd) = (m.id.clone(), m.depth);
                loops[i].parent = pid;
                loops[i].depth = pd + 1.0;
                break;
            }
        }
    }
    let loops_v: Vec<Value> = loops
        .iter()
        .map(|l| {
            jv::obj(vec![
                ("id", l.id.clone()),
                ("prims", Value::Array(l.prims.clone())),
                ("area", jv::num(l.area)),
                ("parent", l.parent.clone()),
                ("depth", jv::num(l.depth)),
                ("box", jv::nums(&l.bx)),
            ])
        })
        .collect();
    let chains_v: Vec<Value> = chains
        .into_iter()
        .take(MAX_LOOPS)
        .map(|(id, prims, group)| {
            let bx = o::box_of_loops(std::slice::from_ref(&prims));
            let mut pairs = vec![("id", id), ("prims", Value::Array(prims))];
            if let Some(g) = group {
                pairs.push(("group", Value::String(g)));
            }
            pairs.push(("open", Value::Bool(true)));
            pairs.push(("box", jv::nums(&bx)));
            jv::obj(pairs)
        })
        .collect();
    jv::obj(vec![
        ("loops", Value::Array(loops_v)),
        ("open", jv::unum(open)),
        ("branched", jv::unum(branched)),
        ("chains", Value::Array(chains_v)),
    ])
}

/// The loops of every text of a sketch as `(id, n, points)`, with the 0.16 rules: a single-line text has none, a text
/// along a curve carries its placed outlines.
fn all_text_loops(sk: &Value) -> Vec<(String, usize, Vec<P2>)> {
    let mut out = Vec::new();
    for rec in jv::arr(sk.get("texts")) {
        let id = js::str_of(rec.get("id"));
        let loops: Vec<Vec<P2>> = if jv::is_str(rec.get("font"), "single") {
            Vec::new()
        } else if jv::truthy(rec.get("path")) && jv::truthy(rec.get("placed")) {
            jv::arr(rec.get("placed")).iter().map(flat_pairs).collect()
        } else {
            sketch_text::text_loops(rec)
        };
        for (i, l) in loops.into_iter().enumerate() {
            out.push((id.clone(), i, l));
        }
    }
    out
}
fn flat_pairs(flat: &Value) -> Vec<P2> {
    let a = jv::arr(Some(flat));
    let mut out = Vec::new();
    let mut i = 0;
    while i + 1 < a.len() {
        out.push([jv::as_num(a.get(i)).unwrap_or(f64::NAN), jv::as_num(a.get(i + 1)).unwrap_or(f64::NAN)]);
        i += 2;
    }
    out
}
/// `allTextStrokes(sk)`: every single-line stroke of a sketch as `(id, n, points)`.
fn all_text_strokes(sk: &Value) -> Vec<(String, usize, Vec<P2>)> {
    let mut out = Vec::new();
    for rec in jv::arr(sk.get("texts")) {
        if !jv::is_str(rec.get("font"), "single") {
            continue;
        }
        let id = js::str_of(rec.get("id"));
        let lines: Vec<Vec<P2>> = if jv::truthy(rec.get("path")) && jv::truthy(rec.get("placed")) {
            jv::arr(rec.get("placed")).iter().map(flat_pairs).collect()
        } else {
            let ang = jv::n(rec, "angle");
            let a = (if ang == 0.0 || ang.is_nan() { 0.0 } else { ang }) * std::f64::consts::PI / 180.0;
            let (c, s) = (js::cos(a), js::sin(a));
            let (x0, y0) = (jv::n(rec, "x"), jv::n(rec, "y"));
            jv::arr(rec.get("strokes"))
                .iter()
                .map(|f| flat_pairs(f).iter().map(|p| [x0 + p[0] * c - p[1] * s, y0 + p[0] * s + p[1] * c]).collect())
                .collect()
        };
        for (i, l) in lines.into_iter().enumerate() {
            out.push((id.clone(), i, l));
        }
    }
    out
}

/// `openChains(nodes, list)` (0.16 MW.1777): the curves of open chains as paths: each runs from an end or a fork to
/// the next one. → `(id, prims, group)`.
fn open_chains(nodes: &[Node], segs: &[Seg], list: &[usize]) -> Vec<(Value, Vec<Value>, Option<String>)> {
    let _ = nodes;
    // an insertion-ordered map node → segments
    let mut order: Vec<usize> = Vec::new();
    let mut at: HashMap<usize, Vec<usize>> = HashMap::new();
    for &s in list {
        for n in [segs[s].n0, segs[s].n1] {
            if !at.contains_key(&n) {
                order.push(n);
            }
            at.entry(n).or_default().push(s);
        }
    }
    let mut used: HashSet<usize> = HashSet::new();
    let mut out: Vec<(Value, Vec<Value>, Option<String>)> = Vec::new();
    let mut walk = |s0: usize, from0: usize, used: &mut HashSet<usize>| {
        let mut prims: Vec<Value> = Vec::new();
        let mut ids: Vec<Value> = Vec::new();
        let mut cur = Some(s0);
        let mut from = from0;
        while let Some(s) = cur {
            if used.contains(&s) {
                break;
            }
            used.insert(s);
            let fwd = segs[s].n0 == from;
            let to = if fwd { segs[s].n1 } else { segs[s].n0 };
            if fwd {
                prims.extend(segs[s].prims.iter().cloned())
            } else {
                prims.extend(o::reverse_loop(&segs[s].prims))
            }
            ids.push(segs[s].id.clone());
            from = to;
            let next = at.get(&to).map_or(&[][..], Vec::as_slice);
            cur = if next.len() == 2 { next.iter().copied().find(|q| !used.contains(q)) } else { None };
        }
        // each curve starts where the one before it ends
        for k in 1..prims.len() {
            let p_e = pe(&prims[k - 1]);
            let q = prims[k].clone();
            let e = pe(&q);
            prims[k] = rejoin(&q, p_e, e);
        }
        out.push((first_id(&ids), prims, None));
    };
    for n in &order {
        let ss = at.get(n).cloned().unwrap_or_default();
        if ss.len() != 2 {
            for s in ss {
                if !used.contains(&s) {
                    walk(s, *n, &mut used);
                }
            }
        }
    }
    for &s in list {
        if !used.contains(&s) {
            walk(s, segs[s].n0, &mut used);
        }
    }
    out
}

/// `placeLoop(prims, {o, u, v})`: prims moved into another plane frame: p' = o + u·x + v·y (u, v unit and square; a
/// mirrored frame turns arcs over).
pub fn place_loop(prims: &[Value], org: P2, u: P2, v: P2) -> Vec<Value> {
    let m = |p: P2| [org[0] + u[0] * p[0] + v[0] * p[1], org[1] + u[1] * p[0] + v[1] * p[1]];
    let turn = if u[0] * v[1] - u[1] * v[0] < 0.0 { -1.0 } else { 1.0 };
    prims
        .iter()
        .map(|p| {
            if jv::s(p, "k") == "L" {
                return o::line(m(pt(p.get("s"))), m(pt(p.get("e"))));
            }
            let (c, s, e) = (m(pt(p.get("c"))), m(pt(p.get("s"))), m(pt(p.get("e"))));
            o::arc(c, jv::n(p, "r"), js::atan2(s[1] - c[1], s[0] - c[0]), jv::n(p, "sw") * turn, Some(s), Some(e))
        })
        .collect()
}

fn d3(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn p3(v: Option<&Value>) -> [f64; 3] {
    let a = jv::arr(v);
    let g = |i: usize| a.get(i).and_then(|x| jv::as_num(Some(x))).unwrap_or(f64::NAN);
    [g(0), g(1), g(2)]
}

/// `sheetOf(sketches)`: the box of a job with no solid: X and Y as the first drawing's plane has them, Z its normal. →
/// `None` when no drawing has a closed shape. `sketches` = `[{id, sketch, frame: {o, x, y, n}}]`; drawings in planes
/// square to the first one count.
pub fn sheet_of(sketches: &[Value]) -> Option<Value> {
    let mut axes: Option<([f64; 3], [f64; 3], [f64; 3])> = None;
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    for s in sketches {
        let found = loops_of_with(s.get("sketch").unwrap_or(&Value::Null), FLAT_TOL, &|_| None);
        let words: Vec<&Value> = jv::arr(found.get("chains")).iter().filter(|c| jv::truthy(c.get("group"))).collect();
        let fl = jv::arr(found.get("loops"));
        let loops: Vec<&Value> = if !fl.is_empty() || !words.is_empty() {
            fl.iter().chain(words.iter().copied()).collect()
        } else {
            jv::arr(found.get("chains")).iter().collect()
        };
        if loops.is_empty() {
            continue;
        }
        let f = s.get("frame").unwrap_or(&Value::Null);
        let (fo, fx, fy, fnn) = (p3(f.get("o")), p3(f.get("x")), p3(f.get("y")), p3(f.get("n")));
        if axes.is_none() {
            axes = Some((fx, fy, fnn));
        }
        let Some((ax, ay, az)) = axes else { continue };
        if (d3(fnn, az).abs() - 1.0).abs() > 1e-9 {
            continue;
        }
        let org = [d3(fo, ax), d3(fo, ay)];
        let u = [d3(fx, ax), d3(fx, ay)];
        let v = [d3(fy, ax), d3(fy, ay)];
        for l in loops {
            let b = o::box_of_loops(&[place_loop(jv::arr(l.get("prims")), org, u, v)]);
            min[0] = js::min(min[0], b[0]);
            min[1] = js::min(min[1], b[1]);
            max[0] = js::max(max[0], b[2]);
            max[1] = js::max(max[1], b[3]);
        }
        let z = d3(fo, az);
        min[2] = js::min(min[2], z);
        max[2] = js::max(max[2], z);
    }
    let (ax, ay, az) = axes?;
    if !(min[0] <= max[0]) {
        return None;
    }
    Some(jv::obj(vec![
        ("axes", jv::obj(vec![("x", jv::nums(&ax)), ("y", jv::nums(&ay)), ("z", jv::nums(&az))])),
        ("min", jv::nums(&min)),
        ("max", jv::nums(&max)),
    ]))
}

// ---------------------------------------------------------------- back and forth

/// A scan piece `[a, b]`.
pub type Piece = [P2; 2];

/// `scanRows(region, step, deg)`: scan lines at `deg` degrees across a region (loops oriented region-on-left, arcs
/// exact), no more than `step` apart and strictly between its two sides. → rows of `[a, b]` pieces, a → b along the angle.
pub fn scan_rows(region: &[Vec<Value>], step: f64, deg: f64) -> Vec<Vec<Piece>> {
    let a = (deg * std::f64::consts::PI) / 180.0;
    let u = [js::cos(a), js::sin(a)];
    let v = [-js::sin(a), js::cos(a)];
    let (mut u0, mut u1, mut v0, mut v1) = (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
    for l in region {
        for p in l {
            for q in o::sample_prim(p, 1e-4, f64::INFINITY) {
                let s = q[0] * u[0] + q[1] * u[1];
                let t = q[0] * v[0] + q[1] * v[1];
                u0 = js::min(u0, s);
                u1 = js::max(u1, s);
                v0 = js::min(v0, t);
                v1 = js::max(v1, t);
            }
        }
    }
    if !(v1 > v0) {
        return Vec::new();
    }
    let n = js::count(js::max(1.0, ((v1 - v0) / step - 1e-9).ceil()), 5_000_000);
    let mut rows = Vec::new();
    for i in 1..n {
        let t = v0 + ((v1 - v0) * js::f(i)) / js::f(n);
        let at = |s: f64| [u[0] * s + v[0] * t, u[1] * s + v[1] * t];
        let scan = o::line(at(u0 - 1.0), at(u1 + 1.0));
        let mut cuts: Vec<f64> = Vec::new();
        for l in region {
            for p in l {
                for x in o::intersect(&scan, p) {
                    cuts.push(x.ta);
                }
            }
        }
        cuts.sort_by(|x, y| x.partial_cmp(y).unwrap_or(core::cmp::Ordering::Equal));
        let mut row: Vec<Piece> = Vec::new();
        let mut prev: Option<f64> = None;
        for c in cuts {
            if prev.is_some_and(|p| c - p < 1e-10) {
                continue;
            }
            if let Some(p) = prev {
                let m = o::point_at(&scan, (p + c) / 2.0);
                if o::inside(region, m) {
                    let from = o::point_at(&scan, p);
                    let to = o::point_at(&scan, c);
                    match row.last_mut() {
                        Some(last) if dist(last[1], from) < 1e-7 => last[1] = to,
                        _ if dist(from, to) > 1e-6 => row.push([from, to]),
                        _ => {}
                    }
                }
            }
            prev = Some(c);
        }
        rows.push(row);
    }
    rows
}

/// `zigzag(rows, canLink)`: link scan pieces alternately into runs the tool can cut without lifting.
pub fn zigzag(rows: &[Vec<Piece>], can_link: &dyn Fn(P2, P2) -> bool) -> Vec<Vec<Piece>> {
    let mut done: Vec<Vec<bool>> = rows.iter().map(|r| vec![false; r.len()]).collect();
    let mut runs = Vec::new();
    for i in 0..rows.len() {
        for k in 0..rows[i].len() {
            if done[i][k] {
                continue;
            }
            done[i][k] = true;
            let mut dir = 1;
            let mut run: Vec<Piece> = vec![rows[i][k]];
            for j in (i + 1)..rows.len() {
                let end = run[run.len() - 1][1];
                let mut best: Option<usize> = None;
                let mut bd = f64::INFINITY;
                for (m, seg) in rows[j].iter().enumerate() {
                    if done[j][m] {
                        continue;
                    }
                    let start = if dir > 0 { seg[1] } else { seg[0] };
                    let d = dist(end, start);
                    if d < bd && can_link(end, start) {
                        bd = d;
                        best = Some(m);
                    }
                }
                let Some(b) = best else { break };
                done[j][b] = true;
                dir = -dir;
                run.push(if dir > 0 { rows[j][b] } else { [rows[j][b][1], rows[j][b][0]] });
            }
            runs.push(run);
        }
    }
    runs
}

// ---------------------------------------------------------------- the detail bit

/// `beyond(passes, core, reach, keep)`: the parts of the closed `passes` (detail bit) whose distance from the main
/// bit's pass `core` is more than `reach` (main radius − detail radius); an empty core means the main bit fitted
/// nowhere. `keep(point)` may refuse more. → `[{prims, closed}]` in the passes' own direction.
pub fn beyond(passes: &[Vec<Value>], core: &[Vec<Value>], reach: f64, keep: Option<&dyn Fn(P2) -> bool>) -> Vec<Value> {
    let far = reach + REST_EPS;
    let level: Vec<Value> = if core.is_empty() {
        Vec::new()
    } else {
        let mut v: Vec<Value> = o::offset_region(core, -far, o::TOL).into_iter().flatten().collect();
        v.extend(o::offset_region(core, far, o::TOL).into_iter().flatten());
        v
    };
    let wanted = |m: P2| (core.is_empty() || o::dist_to_loops(m, core, far) > far - 1e-6) && keep.is_none_or(|k| k(m));
    clip_loops(passes, &level, &wanted, true)
}

/// `clipLoops(loops, cutters, wanted, closed)`: loops (or, with `closed` false, open runs) cut where they meet
/// `cutters`, keeping the pieces whose middle passes `wanted`. → `[{prims, closed}]`.
pub fn clip_loops(loops: &[Vec<Value>], cutters: &[Value], wanted: &dyn Fn(P2) -> bool, closed: bool) -> Vec<Value> {
    let mut out = Vec::new();
    let run = |prims: Vec<Value>, closed: bool| jv::obj(vec![("prims", Value::Array(prims)), ("closed", Value::Bool(closed))]);
    for lp in loops {
        let mut pieces: Vec<(Value, bool)> = Vec::new();
        for p in lp {
            let l = o::length_of(p);
            let mut ts: Vec<f64> = Vec::new();
            for c in cutters {
                for x in o::intersect(p, c) {
                    if x.ta * l > 1e-6 && (1.0 - x.ta) * l > 1e-6 {
                        ts.push(x.ta);
                    }
                }
            }
            ts.sort_by(|x, y| x.partial_cmp(y).unwrap_or(core::cmp::Ordering::Equal));
            ts.push(1.0);
            let (mut t0, mut s) = (0.0, ps(p));
            for t in ts {
                if (t - t0) * l <= 1e-6 && t != 1.0 {
                    continue;
                }
                let e = if t == 1.0 { pe(p) } else { o::point_at(p, t) };
                let q = o::sub_prim(p, t0, t, Some(s), Some(e));
                let w = wanted(o::point_at(&q, 0.5));
                pieces.push((q, w));
                t0 = t;
                s = e;
            }
        }
        if pieces.is_empty() {
            continue;
        }
        let cut: Option<usize> = if closed { pieces.iter().position(|x| !x.1) } else { Some(pieces.len() - 1) };
        let Some(cut) = cut.filter(|_| closed || !pieces.iter().all(|x| x.1)) else {
            out.push(run(pieces.into_iter().map(|x| x.0).collect(), closed));
            continue;
        };
        let mut cur: Vec<Value> = Vec::new();
        let n = pieces.len();
        for i in 1..=n {
            let x = &pieces[(cut + i) % n];
            if x.1 {
                cur.push(x.0.clone());
            } else {
                if !cur.is_empty() && o::loop_length(&cur) > 0.05 {
                    out.push(run(std::mem::take(&mut cur), false));
                }
                cur.clear();
            }
        }
        if !cur.is_empty() && o::loop_length(&cur) > 0.05 {
            out.push(run(cur, false));
        }
    }
    out
}
