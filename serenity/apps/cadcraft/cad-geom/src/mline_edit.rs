//! mline-edit.js: the geometry of MLEDIT: where two multilines cross or meet.
//!
//! A multiline is a set of ordinary parallel lines / polylines. MLINE marks them with a shared id in extended data
//! (`e.xd.CADCRAFT_MLINE = [[1000, id], [1070, number of lines]]`, one such pair per multiline the object belongs to).
//! Objects without a mark are taken by their shape: the lines parallel to the picked one, on its layer, at the spacing of its
//! neighbors, running the same stretch.
//!
//! The JS compares objects by identity; here objects are told apart by their `id` (the picked ones must be in the pool).
//! `newMarkId` draws a random id: the caller gives the generator (`new_id`), called once per run that gets a mark, run A first.

#![allow(clippy::arithmetic_side_effects, clippy::indexing_slicing)]

use crate::edit::sub_entity;
use cc_cad::entity::{Entity, Geo, Vertex};
use serde_json::Value;

pub const APP: &str = "CADCRAFT_MLINE";
pub const KINDS: [&str; 7] = ["CC", "OC", "MC", "CT", "OT", "MT", "CO"];
/// the sine of the angle two segments may differ by and still be parallel
const PARALLEL: f64 = 1e-7;

// ---------------------------------------------------------------------------- the mark

/// `x | 0` of a JSON value (non-numbers are 0).
fn to_i32(v: &Value) -> i32 {
    let f = cc_cad::js::to_number(v);
    if f.is_finite() { cc_cad::js::int32(f) as i32 } else { 0 }
}

/// One multiline an object belongs to: its id and number of lines.
#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub id: String,
    pub n: i32,
}

/// `marksOf(e)`
pub fn marks_of(e: &Entity) -> Vec<Mark> {
    let Some(Value::Array(rows)) = e.extra.get("xd").and_then(|x| x.get(APP)) else { return Vec::new() };
    let mut out: Vec<Mark> = Vec::new();
    for (i, r) in rows.iter().enumerate() {
        let Some(row) = r.as_array() else { continue };
        let id = match (row.first().and_then(Value::as_f64), row.get(1)) {
            (Some(c), Some(Value::String(s))) if c == 1000.0 && !s.is_empty() => s.clone(),
            _ => continue,
        };
        let n = match rows.get(i + 1).and_then(Value::as_array) {
            Some(nx) if nx.first().and_then(Value::as_f64) == Some(1070.0) => nx.get(1).map_or(0, |v| to_i32(v)),
            _ => 0,
        };
        if !out.iter().any(|m| m.id == id) {
            out.push(Mark { id, n: if n > 0 && n <= 8 { n } else { 8 } });
        }
    }
    out
}

/// `withMarks(e, marks)`
pub fn with_marks(e: &Entity, marks: &[Mark]) -> Entity {
    let mut xd = match e.extra.get("xd") {
        Some(Value::Object(m)) => m.clone(),
        _ => serde_json::Map::new(),
    };
    if marks.is_empty() {
        xd.remove(APP);
    } else {
        xd.insert(
            APP.to_string(),
            Value::Array(marks.iter().flat_map(|m| [serde_json::json!([1000, m.id]), serde_json::json!([1070, m.n])]).collect()),
        );
    }
    let mut out = e.clone();
    if xd.is_empty() {
        out.extra.remove("xd");
    } else {
        out.extra.insert("xd".to_string(), Value::Object(xd));
    }
    out
}

fn shares(a: &Entity, b: &Entity) -> bool {
    let ids: Vec<String> = marks_of(b).into_iter().map(|m| m.id).collect();
    marks_of(a).iter().any(|m| ids.contains(&m.id))
}

// ---------------------------------------------------------------------------- segments and runs

#[derive(Clone, Copy, Debug, PartialEq)]
struct Pt {
    x: f64,
    y: f64,
}
fn dot(a: Pt, b: Pt) -> f64 {
    a.x * b.x + a.y * b.y
}
fn cross(a: Pt, b: Pt) -> f64 {
    a.x * b.y - a.y * b.x
}
fn sub(a: Pt, b: Pt) -> Pt {
    Pt { x: a.x - b.x, y: a.y - b.y }
}
fn along(p: Pt, u: Pt, s: f64) -> Pt {
    Pt { x: p.x + u.x * s, y: p.y + u.y * s }
}
fn hyp(a: Pt, b: Pt) -> f64 {
    cc_cad::js::hypot(a.x - b.x, a.y - b.y)
}
fn max_all(v: impl Iterator<Item = f64>) -> f64 {
    v.fold(f64::NEG_INFINITY, |a, b| if b.is_nan() || a.is_nan() { f64::NAN } else { a.max(b) })
}
fn min_all(v: impl Iterator<Item = f64>) -> f64 {
    v.fold(f64::INFINITY, |a, b| if b.is_nan() || a.is_nan() { f64::NAN } else { a.min(b) })
}

fn usable(e: &Entity) -> bool {
    match &e.geo {
        Geo::Line(_) => true,
        Geo::Poly(p) => p.pts.len() > 1,
        _ => false,
    }
}
fn vertices(e: &Entity) -> Vec<Pt> {
    match &e.geo {
        Geo::Line(l) => vec![Pt { x: l.x1, y: l.y1 }, Pt { x: l.x2, y: l.y2 }],
        Geo::Poly(p) => p.pts.iter().map(|v| Pt { x: v.x, y: v.y }).collect(),
        _ => Vec::new(),
    }
}
fn is_closed_poly(e: &Entity) -> bool {
    matches!(&e.geo, Geo::Poly(p) if p.is_closed())
}
fn seg_count(e: &Entity) -> usize {
    match &e.geo {
        Geo::Line(_) => 1,
        Geo::Poly(p) if p.is_closed() => p.pts.len(),
        Geo::Poly(p) => p.pts.len().saturating_sub(1),
        _ => 0,
    }
}
fn has_arc(e: &Entity) -> bool {
    match &e.geo {
        Geo::Poly(p) => p.pts.iter().enumerate().any(|(i, v)| v.b.unwrap_or(0.0).abs() > 1e-12 && (p.is_closed() || i + 1 < p.pts.len())),
        _ => false,
    }
}

/// One segment of an object (index into the pool, segment number).
#[derive(Clone, Copy, Debug)]
struct Seg {
    ei: usize,
    k: usize,
    a: Pt,
    b: Pt,
    l: f64,
    u: Pt,
}

fn segment(pool: &[Entity], ei: usize, k: usize) -> Option<Seg> {
    let v = vertices(&pool[ei]);
    let (a, b) = (*v.get(k)?, *v.get((k + 1) % v.len())?);
    let l = cc_cad::js::hypot(b.x - a.x, b.y - a.y);
    if !(l > 0.0) {
        return None;
    }
    Some(Seg { ei, k, a, b, l, u: Pt { x: (b.x - a.x) / l, y: (b.y - a.y) / l } })
}
fn segments(pool: &[Entity], ei: usize) -> Vec<Seg> {
    (0..seg_count(&pool[ei])).filter_map(|k| segment(pool, ei, k)).collect()
}

/// The objects that can belong to the same multiline as `e` (indices into the pool).
fn kin(pool: &[Entity], ei: usize) -> Vec<usize> {
    let e = &pool[ei];
    if !marks_of(e).is_empty() {
        (0..pool.len()).filter(|&o| usable(&pool[o]) && (o == ei || shares(e, &pool[o]))).collect()
    } else {
        (0..pool.len()).filter(|&o| usable(&pool[o]) && (o == ei || (marks_of(&pool[o]).is_empty() && pool[o].layer == e.layer))).collect()
    }
}

#[derive(Clone, Debug)]
struct Found {
    seg: Seg,
    o: f64,
    lo: f64,
    hi: f64,
    lo_point: Pt,
    hi_point: Pt,
}
#[derive(Clone, Debug)]
struct Line {
    o: f64,
    segs: Vec<Found>,
    lo: f64,
    hi: f64,
}
/// The parallel lines that run with a segment, sorted by `o`, the offset across the run (along `n`).
#[derive(Clone, Debug)]
struct Bundle {
    origin: Pt,
    u: Pt,
    n: Pt,
    lines: Vec<Line>,
    spacing: f64,
    mag: f64,
}

fn bundle(pool: &[Entity], seed: &Seg, family: &[usize]) -> Option<Bundle> {
    let (u, origin) = (seed.u, seed.a);
    let n = Pt { x: -u.y, y: u.x };
    let marked = !marks_of(&pool[seed.ei]).is_empty();
    let mag = origin.x.abs().max(origin.y.abs()).max(seed.l);
    let same = mag * 1e-11;
    let mut found: Vec<Found> = Vec::new();
    for &e in family {
        for s in segments(pool, e) {
            if cross(u, s.u).abs() > PARALLEL {
                continue;
            }
            let t0 = dot(sub(s.a, origin), u);
            let t1 = dot(sub(s.b, origin), u);
            let forward = dot(s.u, u) > 0.0;
            found.push(Found {
                seg: s,
                o: (dot(sub(s.a, origin), n) + dot(sub(s.b, origin), n)) / 2.0,
                lo: t0.min(t1),
                hi: t0.max(t1),
                lo_point: if forward { s.a } else { s.b },
                hi_point: if forward { s.b } else { s.a },
            });
        }
    }
    found.sort_by(|a, b| (a.o - b.o).partial_cmp(&0.0).unwrap_or(core::cmp::Ordering::Equal));
    let mut lines: Vec<Line> = Vec::new();
    for f in found {
        if lines.last().is_none_or(|l| f.o - l.o > same) {
            lines.push(Line { o: f.o, segs: Vec::new(), lo: f64::INFINITY, hi: f64::NEG_INFINITY });
        }
        if let Some(l) = lines.last_mut() {
            l.lo = l.lo.min(f.lo);
            l.hi = l.hi.max(f.hi);
            l.segs.push(f);
        }
    }
    let home = lines.iter().position(|l| l.segs.iter().any(|f| f.seg.ei == seed.ei && f.seg.k == seed.k))?;
    let (hlo, hhi) = (lines[home].lo, lines[home].hi);
    let stretch = |l: &Line| l.hi.min(hhi) - l.lo.max(hlo);
    let near: Vec<usize> =
        (0..lines.len()).filter(|&i| i == home || stretch(&lines[i]) >= 0.5 * (lines[i].hi - lines[i].lo).min(hhi - hlo)).collect();
    let at = near.iter().position(|&i| i == home)? as isize;
    let nl = |i: isize| -> Option<usize> { if i < 0 { None } else { near.get(i as usize).copied() } };
    let mut d = f64::INFINITY;
    let mut next: Option<usize> = None;
    for l in [nl(at - 1), nl(at + 1)].into_iter().flatten() {
        if (lines[l].o - lines[home].o).abs() < d {
            d = (lines[l].o - lines[home].o).abs();
            next = Some(l);
        }
    }
    let mut picked: std::collections::VecDeque<usize> = std::collections::VecDeque::new();
    picked.push_back(home);
    // by shape only, lines further apart than half their common length are not one multiline
    let fits = next.is_some_and(|nx| marked || d <= 0.5 * stretch(&lines[nx]));
    if fits {
        let max = if marked { marks_of(&pool[seed.ei]).iter().map(|m| m.n).max().unwrap_or(8) as usize } else { 8 };
        let (mut down, mut up) = (at - 1, at + 1);
        while picked.len() < max {
            let gd = nl(down).map_or(f64::INFINITY, |i| lines[near[(down + 1) as usize]].o - lines[i].o);
            let gu = nl(up).map_or(f64::INFINITY, |i| lines[i].o - lines[near[(up - 1) as usize]].o);
            if gd.min(gu) > d * 1.25 {
                break;
            }
            if gd <= gu {
                if let Some(i) = nl(down) {
                    picked.push_front(i);
                }
                down -= 1;
            } else {
                if let Some(i) = nl(up) {
                    picked.push_back(i);
                }
                up += 1;
            }
        }
    }
    let lines: Vec<Line> = picked.into_iter().map(|i| lines[i].clone()).collect();
    Some(Bundle { origin, u, n, lines, spacing: if fits { d } else { 0.0 }, mag })
}

/// `entitiesOf(b)`: the objects of a bundle, each once, in order of first appearance.
fn entities_of(b: &Bundle) -> Vec<usize> {
    let mut out: Vec<usize> = Vec::new();
    for l in &b.lines {
        for f in &l.segs {
            if !out.contains(&f.seg.ei) {
                out.push(f.seg.ei);
            }
        }
    }
    out
}

/// `runOf(e, pool)`: the ids of the objects of the multiline `e` belongs to (all its legs that `e` runs along).
pub fn run_of(e: &Entity, pool: &[Entity]) -> Vec<u64> {
    let Some(ei) = pool.iter().position(|o| o.id == e.id) else { return Vec::new() };
    if !usable(e) {
        return Vec::new();
    }
    let family = kin(pool, ei);
    let mut ids: Vec<usize> = vec![ei];
    for s in segments(pool, ei) {
        if let Some(b) = bundle(pool, &s, &family) {
            for o in entities_of(&b) {
                if !ids.contains(&o) {
                    ids.push(o);
                }
            }
        }
    }
    ids.into_iter().filter_map(|i| pool[i].id).collect()
}

// ---------------------------------------------------------------------------- one crossing

#[derive(Clone, Copy, Debug)]
struct Cross {
    p: Pt,
    a: f64,
    b: f64,
}
/// Where line i of A crosses line j of B: the point, and its place along each.
fn grid(a: &Bundle, b: &Bundle) -> Vec<Vec<Cross>> {
    let den = cross(a.u, b.u);
    a.lines
        .iter()
        .map(|la| {
            b.lines
                .iter()
                .map(|lb| {
                    let pa = along(a.origin, a.n, la.o);
                    let pb = along(b.origin, b.n, lb.o);
                    let p = along(pa, a.u, cross(sub(pb, pa), b.u) / den);
                    Cross { p, a: dot(sub(p, a.origin), a.u), b: dot(sub(p, b.origin), b.u) }
                })
                .collect()
        })
        .collect()
}
fn span(v: impl Iterator<Item = f64> + Clone) -> [f64; 2] {
    [min_all(v.clone()), max_all(v)]
}

/// The piece of a line that runs right across [s0, s1].
fn across(line: &Line, s0: f64, s1: f64, tol: f64) -> Option<&Found> {
    line.segs.iter().find(|f| f.lo <= s0 + tol && f.hi >= s1 - tol)
}

/// A crossing: place along the run and the point.
#[derive(Clone, Copy, Debug)]
struct Cr {
    s: f64,
    p: Pt,
}

/// One cut of an object.
#[derive(Clone, Copy, Debug)]
enum Op {
    /// the stretch `gap` (parameters of the segment, in its direction) is cut out; `p0`, `p1` its ends
    Gap { seg: Seg, gap: [f64; 2], p0: Pt, p1: Pt },
    /// the line ends at parameter `end` of the segment and keeps the side `keep`
    End { seg: Seg, end: f64, keep: f64, p: Pt },
}
impl Op {
    fn seg(&self) -> &Seg {
        match self {
            Op::Gap { seg, .. } | Op::End { seg, .. } => seg,
        }
    }
}

fn gap_op(line: &Line, c0: Cr, c1: Cr, tol: f64) -> Option<Op> {
    let f = across(line, c0.s, c1.s, tol)?;
    let s = f.seg;
    let local = |p: Pt| dot(sub(p, s.a), s.u) / s.l;
    let mut ends = [(local(c0.p), c0.p), (local(c1.p), c1.p)];
    ends.sort_by(|a, b| (a.0 - b.0).partial_cmp(&0.0).unwrap_or(core::cmp::Ordering::Equal));
    Some(Op::Gap { seg: s, gap: [ends[0].0, ends[1].0], p0: ends[0].1, p1: ends[1].1 })
}

fn sign(x: f64) -> f64 {
    if x.is_nan() || x == 0.0 { x } else { x.signum() }
}

/// The line ends at c and keeps the side `dir` (+1 = larger s). A short line is lengthened by up to `reach`.
fn end_op(pool: &[Entity], line: &Line, c: Cr, dir: f64, reach: f64, tol: f64) -> Result<Op, &'static str> {
    let mut best: Option<&Found> = None;
    let mut gap_best = f64::INFINITY;
    for f in &line.segs {
        let (near, far, at) = if dir > 0.0 { (f.lo, f.hi, c.s * dir) } else { (-f.hi, -f.lo, c.s * dir) };
        if far <= at + tol {
            continue;
        }
        let gap = (near - at).max(0.0);
        if gap <= reach + tol && gap < gap_best {
            best = Some(f);
            gap_best = gap;
        }
    }
    let Some(best) = best else { return Err("nocross") };
    let s = best.seg;
    if is_closed_poly(&pool[s.ei]) {
        return Err("closed");
    }
    let t = dot(sub(c.p, s.a), s.u) / s.l;
    let keep = dir * sign(dot(s.u, sub(best.hi_point, best.lo_point)));
    let last = seg_count(&pool[s.ei]) - 1;
    // only a free end can be lengthened
    if if keep > 0.0 { t < -tol / s.l && s.k != 0 } else { t > 1.0 + tol / s.l && s.k != last } {
        return Err("nocross");
    }
    Ok(Op::End { seg: s, end: t, keep, p: c.p })
}

/// Which side of the crossing the pick keeps: +1 or -1 along the run.
fn kept_side(run: &Bundle, point: Pt, c0: f64, c1: f64) -> f64 {
    let at = dot(sub(point, run.origin), run.u);
    let mid = (c0 + c1) / 2.0;
    if at > c1 {
        return 1.0;
    }
    if at < c0 {
        return -1.0;
    }
    let lo = min_all(run.lines.iter().flat_map(|l| l.segs.iter().map(|f| f.lo)));
    let hi = max_all(run.lines.iter().flat_map(|l| l.segs.iter().map(|f| f.hi)));
    if hi - c1 > c0 - lo {
        return 1.0;
    }
    if hi - c1 < c0 - lo {
        return -1.0;
    }
    if at >= mid { 1.0 } else { -1.0 }
}

struct Solved {
    ops: Vec<Op>,
    joins: Vec<Pt>,
}

#[allow(clippy::too_many_lines)]
fn solve(pool: &[Entity], kind: &str, a: &Bundle, b: &Bundle, pick_a: Pt, pick_b: Pt, g: &[Vec<Cross>]) -> Result<Solved, &'static str> {
    let (m, k) = (a.lines.len(), b.lines.len());
    let mut ops: Vec<Op> = Vec::new();
    let mut joins: Vec<Pt> = Vec::new();
    let spacing = a.spacing.max(b.spacing);
    let tol = (spacing * 1e-6).max(a.mag.max(b.mag) * 1e-11);
    let a_range = |i: usize| span((0..k).map(|j| g[i][j].a));
    let b_range = |j: usize| span((0..m).map(|i| g[i][j].b));
    let a_band = span(g.iter().flatten().map(|c| c.a));
    let b_band = span(g.iter().flatten().map(|c| c.b));
    let reach = (a_band[1] - a_band[0]) + (b_band[1] - b_band[0]) + spacing;
    let on_a = |i: usize, j: usize| Cr { s: g[i][j].a, p: g[i][j].p };
    let on_b = |j: usize, i: usize| Cr { s: g[i][j].b, p: g[i][j].p };
    let j_of = |i: usize, s: f64| (0..k).find(|&j| g[i][j].a == s);
    let i_of = |j: usize, s: f64| (0..m).find(|&i| g[i][j].b == s);
    let outer = |n: usize| -> Vec<usize> { if n > 1 { vec![0, n - 1] } else { vec![0] } };

    // cut line i of A over the B lines; line j of B over the A lines
    let gap_a = |i: usize, ops: &mut Vec<Op>| -> bool {
        let r = a_range(i);
        let (Some(j0), Some(j1)) = (j_of(i, r[0]), j_of(i, r[1])) else { return false };
        match gap_op(&a.lines[i], on_a(i, j0), on_a(i, j1), tol) {
            Some(op) => {
                ops.push(op);
                true
            }
            None => false,
        }
    };
    let gap_b = |j: usize, ops: &mut Vec<Op>| -> bool {
        let r = b_range(j);
        let (Some(i0), Some(i1)) = (i_of(j, r[0]), i_of(j, r[1])) else { return false };
        match gap_op(&b.lines[j], on_b(j, i0), on_b(j, i1), tol) {
            Some(op) => {
                ops.push(op);
                true
            }
            None => false,
        }
    };
    let passes_a = || {
        a.lines.iter().enumerate().all(|(i, l)| {
            let r = a_range(i);
            across(l, r[0], r[1], tol).is_some()
        })
    };
    let passes_b = || {
        b.lines.iter().enumerate().all(|(j, l)| {
            let r = b_range(j);
            across(l, r[0], r[1], tol).is_some()
        })
    };

    if matches!(kind, "CC" | "OC" | "MC") {
        if !passes_a() || !passes_b() {
            return Err("nocross");
        }
        // a multiline of one line has no width: what crosses it is split where they meet
        for i in 0..m {
            if (kind != "MC" || outer(m).contains(&i)) && !gap_a(i, &mut ops) {
                return Err("nocross");
            }
        }
        if kind != "CC" {
            for j in outer(k) {
                if !gap_b(j, &mut ops) {
                    return Err("nocross");
                }
            }
        }
        if kind == "MC" && m > 1 && k > 1 {
            for i in outer(m) {
                for j in outer(k) {
                    joins.push(g[i][j].p);
                }
            }
        }
        return if ops.is_empty() { Err("nocross") } else { Ok(Solved { ops, joins }) };
    }

    let da = kept_side(a, pick_a, a_band[0], a_band[1]);
    let near_b = |i: usize| {
        let r = a_range(i);
        if da > 0.0 { r[1] } else { r[0] }
    };
    let end_a = |i: usize, j: usize, ops: &mut Vec<Op>| -> Result<(), &'static str> {
        ops.push(end_op(pool, &a.lines[i], on_a(i, j), da, reach, tol)?);
        Ok(())
    };

    if kind == "CO" {
        let db = kept_side(b, pick_b, b_band[0], b_band[1]);
        // outside in: the line furthest from the other run's kept side first
        let order = |run: &Bundle, other: &Bundle, dir: f64| -> Vec<usize> {
            let mut v: Vec<usize> = (0..run.lines.len()).collect();
            v.sort_by(|&x, &y| {
                ((run.lines[x].o - run.lines[y].o) * dot(run.n, other.u) * dir).partial_cmp(&0.0).unwrap_or(core::cmp::Ordering::Equal)
            });
            v
        };
        let oa = order(a, b, db);
        let ob = order(b, a, da);
        let pairs = m.min(k);
        for r in 0..m {
            end_a(oa[r], ob[r.min(k - 1)], &mut ops)?;
        }
        for r in 0..k {
            let (j, i) = (ob[r], oa[r.min(m - 1)]);
            ops.push(end_op(pool, &b.lines[j], on_b(j, i), db, reach, tol)?);
        }
        for r in 0..pairs {
            joins.push(g[oa[r]][ob[r]].p);
        }
        return Ok(Solved { ops, joins });
    }

    // tees: the stem (A) ends at the second run (B), which passes
    if !passes_b() {
        return Err("nocross");
    }
    let jn = j_of(0, near_b(0)).ok_or("nocross")?;
    let mut inner: Vec<usize> = (0..k).filter(|&j| j > 0 && j + 1 < k).collect();
    // nearest the kept side first
    inner.sort_by(|&x, &y| ((g[0][y].a - g[0][x].a) * da).partial_cmp(&0.0).unwrap_or(core::cmp::Ordering::Equal));
    for i in 0..m {
        let merged_inner = kind == "MT" && i > 0 && i + 1 < m && !inner.is_empty();
        end_a(i, if merged_inner { inner[0] } else { jn }, &mut ops)?;
    }
    if kind != "CT" && m > 1 {
        if !gap_b(jn, &mut ops) {
            return Err("nocross");
        }
        if kind == "MT" {
            for i in outer(m) {
                joins.push(g[i][jn].p);
            }
        }
    }
    Ok(Solved { ops, joins })
}

// ---------------------------------------------------------------------------- cutting the objects

fn set_end(e: &Entity, last: bool, p: Pt) -> Entity {
    let mut out = e.clone();
    match &mut out.geo {
        Geo::Line(l) => {
            if last {
                l.x2 = p.x;
                l.y2 = p.y;
            } else {
                l.x1 = p.x;
                l.y1 = p.y;
            }
        }
        Geo::Poly(poly) => {
            let i = if last { poly.pts.len().saturating_sub(1) } else { 0 };
            if let Some(v) = poly.pts.get_mut(i) {
                v.x = p.x;
                v.y = p.y;
            }
        }
        _ => {}
    }
    out
}

/// The pieces left of an object after one cut; the cut ends land exactly on the crossing points.
fn cut(pool: &[Entity], op: &Op) -> Vec<Entity> {
    let seg = op.seg();
    let e = &pool[seg.ei];
    let n = seg_count(e) as f64;
    let k = seg.k as f64;
    match op {
        Op::Gap { gap, p0, p1, .. } => {
            let (p, q) = (k + gap[0], k + gap[1]);
            if let (true, Geo::Poly(poly)) = (is_closed_poly(e), &e.geo) {
                let mut open = e.clone();
                if let Geo::Poly(op_) = &mut open.geo {
                    let mut pts: Vec<Vertex> = poly.pts.clone();
                    pts.extend(poly.pts.iter().cloned());
                    pts.extend(poly.pts.first().cloned());
                    op_.pts = pts;
                    op_.closed = Some(false);
                }
                let Some(piece) = sub_entity(&open, q, p + n) else { return Vec::new() };
                return vec![set_end(&set_end(&piece, false, *p1), true, *p0)];
            }
            let mut out = Vec::new();
            let head = if p > 1e-9 { sub_entity(e, 0.0, p) } else { None };
            let tail = if q < n - 1e-9 { sub_entity(e, q, n) } else { None };
            if let Some(h) = head {
                out.push(set_end(&h, true, *p0));
            }
            if let Some(t) = tail {
                out.push(set_end(&t, false, *p1));
            }
            out
        }
        Op::End { end, keep, p: pt, .. } => {
            let p = k + end;
            if *keep > 0.0 {
                if p <= 1e-9 {
                    return if p < 0.0 || seg.k == 0 { vec![set_end(e, false, *pt)] } else { sub_entity(e, 0.0, n).into_iter().collect() };
                }
                return sub_entity(e, p, n).map(|pc| set_end(&pc, false, *pt)).into_iter().collect();
            }
            if p >= n - 1e-9 {
                return vec![set_end(e, true, *pt)];
            }
            sub_entity(e, 0.0, p).map(|pc| set_end(&pc, true, *pt)).into_iter().collect()
        }
    }
}

/// The keys that tell two objects' looks apart (`LOOK`); with the extended data but this app's, they must agree to join.
fn look(e: &Entity) -> String {
    const LOOK: [&str; 16] = [
        "layer",
        "color",
        "lt",
        "ltype",
        "linetype",
        "lts",
        "ltscale",
        "lw",
        "lineweight",
        "w",
        "width",
        "thickness",
        "z",
        "transparency",
        "alpha",
        "plotStyle",
    ];
    let v = e.to_value();
    let keys: Vec<Value> = LOOK.iter().map(|k| v.get(*k).cloned().unwrap_or(Value::Null)).collect();
    let mut xd: Vec<(String, Value)> = match v.get("xd") {
        Some(Value::Object(m)) => m.iter().filter(|(k, _)| k.as_str() != APP).map(|(k, v)| (k.clone(), v.clone())).collect(),
        _ => Vec::new(),
    };
    xd.sort_by(|a, b| a.0.cmp(&b.0));
    serde_json::to_string(&Value::Array(vec![Value::Array(keys), serde_json::json!(xd)])).unwrap_or_default()
}

/// Two open pieces meeting at `p` as one polyline, or None when their properties differ.
fn join(a: &Entity, b: &Entity, p: Pt) -> Option<Entity> {
    if look(a) != look(b) {
        return None;
    }
    let tol = 1e-9 * 1f64.max(p.x.abs()).max(p.y.abs());
    let at_p = |q: Pt| cc_cad::js::hypot(q.x - p.x, q.y - p.y) <= tol;
    let run = |e: &Entity, end_at_p: bool| -> Option<Vec<Pt>> {
        let mut v = vertices(e);
        if at_p(*v.last()?) {
            return Some(if end_at_p {
                v
            } else {
                v.reverse();
                v
            });
        }
        if at_p(*v.first()?) {
            return Some(if end_at_p {
                v.reverse();
                v
            } else {
                v
            });
        }
        None
    };
    let x = run(a, true)?;
    let y = run(b, false)?;
    let mut marks = marks_of(a);
    for m in marks_of(b) {
        if !marks.iter().any(|o| o.id == m.id) {
            marks.push(m);
        }
    }
    let mut out = a.clone();
    let pts: Vec<Vertex> = x.iter().chain(y.iter().skip(1)).map(|q| Vertex::new(q.x, q.y, 0.0)).collect();
    out.geo = Geo::Poly(cc_cad::entity::Poly { pts, closed: Some(false) });
    Some(with_marks(&out, &marks))
}

// ---------------------------------------------------------------------------- the whole thing

/// A pick: the object (by id, one of the pool) and the point picked.
#[derive(Clone, Copy, Debug)]
pub struct Pick {
    pub id: u64,
    pub x: f64,
    pub y: f64,
}

/// What `planMledit` gives: the objects to change (by id), erase and add.
#[derive(Clone, Debug, Default)]
pub struct Plan {
    pub update: Vec<(u64, Entity)>,
    pub remove: Vec<u64>,
    pub add: Vec<Entity>,
}

/// `planMledit(kind, first, second, pool)`; the error is one of `type`, `arc`, `same`, `nocross`, `closed`.
#[allow(clippy::too_many_lines)]
pub fn plan_mledit(
    kind: &str,
    first: Pick,
    second: Pick,
    pool: &[Entity],
    new_id: &mut dyn FnMut() -> String,
) -> Result<Plan, &'static str> {
    if !KINDS.contains(&kind) {
        return Err("type");
    }
    let find = |id: u64| pool.iter().position(|e| e.id == Some(id));
    let (Some(fe), Some(se)) = (find(first.id), find(second.id)) else { return Err("type") };
    if !usable(&pool[fe]) || !usable(&pool[se]) {
        return Err("type");
    }
    let fam_a = kin(pool, fe);
    let fam_b = kin(pool, se);
    let as_: Vec<Bundle> = segments(pool, fe).iter().filter_map(|s| bundle(pool, s, &fam_a)).collect();
    let bs: Vec<Bundle> = segments(pool, se).iter().filter_map(|s| bundle(pool, s, &fam_b)).collect();
    struct Try {
        a: usize,
        b: usize,
        g: Vec<Vec<Cross>>,
        d: f64,
    }
    let (p1, p2) = (Pt { x: first.x, y: first.y }, Pt { x: second.x, y: second.y });
    let mut tries: Vec<Try> = Vec::new();
    let mut same = false;
    for (ia, a) in as_.iter().enumerate() {
        for (ib, b) in bs.iter().enumerate() {
            if cross(a.u, b.u).abs() <= 1e-6 {
                if entities_of(a).contains(&se) {
                    same = true;
                }
                continue;
            }
            let g = grid(a, b);
            let cnt = (g.len() * g[0].len()) as f64;
            let c = g.iter().flatten().fold(Pt { x: 0.0, y: 0.0 }, |s, q| Pt { x: s.x + q.p.x / cnt, y: s.y + q.p.y / cnt });
            let d = hyp(c, p1) + hyp(c, p2);
            tries.push(Try { a: ia, b: ib, g, d });
        }
    }
    if fe == se {
        return Err("same");
    }
    let mut every: Vec<usize> = vec![fe, se];
    for b in as_.iter().chain(bs.iter()) {
        every.extend(entities_of(b));
    }
    if every.iter().any(|&i| has_arc(&pool[i])) {
        return Err("arc");
    }
    if tries.is_empty() {
        return Err(if same { "same" } else { "nocross" });
    }
    tries.sort_by(|a, b| (a.d - b.d).partial_cmp(&0.0).unwrap_or(core::cmp::Ordering::Equal));
    let mut found: Option<(Solved, usize, usize)> = None;
    let mut why: Option<&'static str> = None;
    for c in &tries {
        // the two runs must be two sets of lines
        if entities_of(&as_[c.a]).contains(&se) && entities_of(&bs[c.b]).contains(&fe) {
            why.get_or_insert("same");
            continue;
        }
        match solve(pool, kind, &as_[c.a], &bs[c.b], p1, p2, &c.g) {
            Err(e) => {
                why.get_or_insert(e);
            }
            Ok(r) => {
                found = Some((r, c.a, c.b));
                break;
            }
        }
    }
    let Some((found, fa, fb)) = found else { return Err(why.unwrap_or("nocross")) };

    // one cut per object
    let mut cuts: Vec<(usize, Op)> = Vec::new();
    for op in &found.ops {
        let ei = op.seg().ei;
        if cuts.iter().any(|(i, _)| *i == ei) {
            return Err("nocross");
        }
        cuts.push((ei, *op));
    }
    // runs found by their shape get a mark, on every one of their objects, when any of them changes
    let mut marks: Vec<(usize, Vec<Mark>)> = Vec::new();
    for run in [&as_[fa], &bs[fb]] {
        let ents = entities_of(run);
        if ents.len() < 2 || !ents.iter().any(|e| cuts.iter().any(|(i, _)| i == e)) || ents.iter().any(|&e| !marks_of(&pool[e]).is_empty())
        {
            continue;
        }
        let m = Mark { id: new_id(), n: run.lines.len() as i32 };
        for e in ents {
            match marks.iter_mut().find(|(i, _)| *i == e) {
                Some(slot) => slot.1 = vec![m.clone()],
                None => marks.push((e, vec![m.clone()])),
            }
        }
    }
    struct Piece {
        from: usize,
        e: Entity,
    }
    let mut pieces: Vec<Piece> = Vec::new();
    for (ei, op) in &cuts {
        for e in cut(pool, op) {
            let e = match marks.iter().find(|(i, _)| i == ei) {
                Some((_, ms)) => with_marks(&e, ms),
                None => e,
            };
            pieces.push(Piece { from: *ei, e });
        }
    }
    for p in &found.joins {
        let tol = 1e-9 * 1f64.max(p.x.abs()).max(p.y.abs());
        let at = |x: &Piece| {
            let v = vertices(&x.e);
            let n = v.len();
            v.iter().enumerate().any(|(i, q)| (i == 0 || i + 1 == n) && hyp(*q, *p) <= tol)
        };
        let two: Vec<usize> = (0..pieces.len()).filter(|&i| at(&pieces[i])).collect();
        if two.len() != 2 || pieces[two[0]].from == pieces[two[1]].from {
            continue;
        }
        if let Some(e) = join(&pieces[two[0]].e, &pieces[two[1]].e, *p) {
            pieces[two[0]].e = e;
            pieces.remove(two[1]);
        }
    }
    let mut out = Plan::default();
    let mut used: Vec<usize> = Vec::new();
    for p in pieces {
        let mut x = p.e;
        x.id = None;
        if used.contains(&p.from) {
            out.add.push(x);
        } else {
            used.push(p.from);
            x.id = pool[p.from].id;
            out.update.push((pool[p.from].id.unwrap_or(0), x));
        }
    }
    for (ei, _) in &cuts {
        if !used.contains(ei) {
            out.remove.push(pool[*ei].id.unwrap_or(0));
        }
    }
    for (ei, ms) in &marks {
        if !cuts.iter().any(|(i, _)| i == ei) {
            out.update.push((pool[*ei].id.unwrap_or(0), with_marks(&pool[*ei], ms)));
        }
    }
    Ok(out)
}
