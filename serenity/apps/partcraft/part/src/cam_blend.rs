//! cam-blend.js — the Blend finishing operation (0.17.0), DOM-free: passes that turn gradually from the shape of one line
//! of edges into the shape of another. [`gather_lines`] (picked edges to lines), [`blend_passes`] (the passes in the plan),
//! [`cut_pass`] (a pass dropped onto the model), [`blend_problem`], [`edge_path`], [`near_miss`]. The three helpers of
//! flow-curve.js that it needs ([`arc_points`], [`edge_points`], [`chain`]) are here; `opBlend` is in `cam_ops`.

use crate::cam_finish::{CutDropper, cut_line, simplify};
use crate::i18n::{F, t};
use crate::js;
use serde_json::Value;

type P2 = [f64; 2];
type P3 = [f64; 3];

/// `BLEND_MAX`.
pub const BLEND_MAX_PASSES: usize = 2000;
pub const BLEND_MAX_POINTS: usize = 400_000;
pub const BLEND_MAX_LINES: usize = 200;

fn flat(p: &[f64], q: &[f64]) -> f64 {
    js::hypot2(q[0] - p[0], q[1] - p[1])
}
fn sub(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn add(a: P3, b: P3) -> P3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn mul(a: P3, s: f64) -> P3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: P3, b: P3) -> P3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn len(a: P3) -> f64 {
    js::hypot3(a[0], a[1], a[2])
}
fn unit(a: P3) -> P3 {
    let l = {
        let l = len(a);
        if l == 0.0 || l.is_nan() { 1.0 } else { l }
    };
    [a[0] / l, a[1] / l, a[2] / l]
}
fn rot(v: P3, n: P3, ang: f64) -> P3 {
    add(add(mul(v, js::cos(ang)), mul(cross(n, v), js::sin(ang))), mul(n, dot(n, v) * (1.0 - js::cos(ang))))
}
const TAU: f64 = 2.0 * std::f64::consts::PI;

/// `arcPoints(c, n, a, sweep)` (flow-curve.js): points of a circular arc about c with unit axis n from a, turning by `sweep` rad
/// (steps of at most 2 degrees).
pub fn arc_points(c: P3, n: P3, a: P3, sweep: f64) -> Vec<P3> {
    let k = js::max(2.0, (sweep.abs() / (2.0 * std::f64::consts::PI / 180.0)).ceil());
    let va = sub(a, c);
    let ki = if k.is_finite() { k as usize } else { 2 };
    (0..=ki).map(|i| add(c, rot(va, n, sweep * i as f64 / k))).collect()
}

fn p3(v: Option<&Value>) -> Option<P3> {
    let a = v?.as_array()?;
    let g = |i: usize| a.get(i).and_then(Value::as_f64);
    Some([g(0)?, g(1)?, g(2)?])
}

/// `edgePoints(e)` (flow-curve.js): the points of a model edge row `{type: line | circle | curve, a, b, at, circ?, pts?}`
/// from a to b; None when it has no shape to follow.
pub fn edge_points(e: &Value) -> Option<Vec<P3>> {
    let ty = e.get("type").and_then(Value::as_str);
    match ty {
        Some("line") => Some(vec![p3(e.get("a"))?, p3(e.get("b"))?]),
        Some("circle") if e.get("circ").is_some_and(|c| !c.is_null()) => {
            let circ = e.get("circ")?;
            let (c, n, r) = (p3(circ.get("c"))?, p3(circ.get("n"))?, circ.get("r").and_then(Value::as_f64)?);
            let nn = unit(n);
            let (a, b) = (p3(e.get("a"))?, p3(e.get("b"))?);
            let va = sub(a, c);
            if len(sub(a, b)) <= 1e-9 * js::max(1.0, r) {
                return Some(arc_points(c, nn, a, TAU));
            }
            let vm = sub(p3(e.get("at"))?, c);
            let sg = if dot(cross(va, vm), nn) >= 0.0 { 1.0 } else { -1.0 };
            let ang = js::atan2(dot(cross(va, sub(b, c)), nn) * sg, dot(va, sub(b, c)));
            Some(arc_points(c, nn, a, sg * if ang > 1e-12 { ang } else { ang + TAU }))
        }
        Some("curve") => {
            let pts = e.get("pts")?.as_array()?;
            if pts.len() > 1 { pts.iter().map(|p| p3(Some(p))).collect() } else { None }
        }
        _ => None,
    }
}

/// `edgePath(e)`: the points of an edge record from a to b, or None when it has no shape to follow.
pub fn edge_path(e: &Value) -> Option<Vec<P3>> {
    edge_points(e)
}

/// The result of [`chain`]: the joined points and whether the chain closes on itself.
#[derive(Clone, Debug)]
pub struct Chained {
    pub pts: Vec<P3>,
    pub closed: bool,
}

/// `chain(pieces)` (flow-curve.js): pieces (each from its first to its last point, in any order and either way round) joined end
/// to end. Err = `(language key, what to show)`: `deform.err.flow_none`, `flow_branch` (`at`), `flow_gap` (`n`).
pub fn chain(pieces: &[Vec<P3>]) -> Result<Chained, (&'static str, String)> {
    let raw: Vec<&Vec<P3>> = pieces.iter().filter(|p| p.len() > 1).collect();
    if raw.is_empty() {
        return Err(("deform.err.flow_none", String::new()));
    }
    let mut sc = 1.0_f64;
    for p in &raw {
        sc = js::max(sc, js::max(len(p[0]), len(p[p.len() - 1])));
    }
    let tol = 1e-6 * sc;
    let same = |p: P3, q: P3| len(sub(p, q)) <= tol;
    let first_of = |p: &Vec<P3>| p[0];
    let last_of = |p: &Vec<P3>| p[p.len() - 1];
    let degree = |q: P3| -> usize { raw.iter().map(|p| usize::from(same(first_of(p), q)) + usize::from(same(last_of(p), q))).sum() };
    for p in &raw {
        for e in [first_of(p), last_of(p)] {
            if degree(e) > 2 && raw.len() != 1 {
                let at: Vec<String> = e.iter().map(|v| js::num_str(js::fixed_num(*v, 3))).collect();
                return Err(("deform.err.flow_branch", at.join(", ")));
            }
        }
    }
    let self_closed = |p: &Vec<P3>| same(first_of(p), last_of(p));
    let mut free: Vec<(usize, bool)> = Vec::new();
    for (i, p) in raw.iter().enumerate() {
        if self_closed(p) {
            continue;
        }
        if degree(first_of(p)) == 1 {
            free.push((i, false));
        }
        if degree(last_of(p)) == 1 {
            free.push((i, true));
        }
    }
    let closed = free.is_empty();
    let (first, rev) = if closed { (0, false) } else { free[0] };
    let flip = |p: &Vec<P3>| -> Vec<P3> { p.iter().rev().copied().collect() };
    let mut order: Vec<Vec<P3>> = vec![if rev { flip(raw[first]) } else { raw[first].clone() }];
    let mut used = vec![false; raw.len()];
    used[first] = true;
    while order.len() < raw.len() {
        let tip = match order.last().and_then(|p| p.last()) {
            Some(t) => *t,
            None => break,
        };
        let k = raw.iter().enumerate().position(|(i, p)| !used[i] && (same(first_of(p), tip) || same(last_of(p), tip)));
        let Some(k) = k else { return Err(("deform.err.flow_gap", (raw.len() - order.len()).to_string())) };
        used[k] = true;
        order.push(if same(first_of(raw[k]), tip) { raw[k].clone() } else { flip(raw[k]) });
    }
    if closed {
        let (a, b) = (order.last().and_then(|p| p.last()), order.first().map(|p| p[0]));
        if let (Some(a), Some(b)) = (a, b) {
            if !same(*a, b) {
                return Err(("deform.err.flow_gap", "1".to_string()));
            }
        }
    }
    let mut pts: Vec<P3> = Vec::new();
    for p in &order {
        for q in p {
            if pts.is_empty() || len(sub(*q, pts[pts.len() - 1])) > 1e-9 * sc {
                pts.push(*q);
            }
        }
    }
    let one_closed = order.len() == 1 && self_closed(&order[0]);
    Ok(Chained { pts, closed: closed || one_closed })
}

/// A picked edge: its index and its points.
#[derive(Clone, Debug)]
pub struct Piece {
    pub i: i64,
    pub pts: Vec<P3>,
}

/// A line of edges joined end to end.
#[derive(Clone, Debug)]
pub struct GLine {
    pub pts: Vec<P3>,
    pub closed: bool,
    pub rev: bool,
    pub edges: Vec<i64>,
    pub length: f64,
    pub error: Option<&'static str>,
}

/// `gatherLines(pieces, prefs)`: picked edges to lines, lines named by `prefs` (`(edge index, rev)`) first, in that order, the
/// others after them in pick order.
pub fn gather_lines(pieces: &[Piece], prefs: &[(i64, bool)]) -> Vec<GLine> {
    let n = pieces.len();
    let mut size = 1.0_f64;
    for p in pieces {
        for q in &p.pts {
            size = js::max(size, len(*q));
        }
    }
    let tol = 1e-6 * size + 1e-6;
    let mut up: Vec<usize> = (0..n).collect();
    fn root(up: &mut [usize], mut i: usize) -> usize {
        while up[i] != i {
            let g = up[up[i]];
            up[i] = g;
            i = g;
        }
        i
    }
    let ends: Vec<Vec<P3>> = pieces
        .iter()
        .map(|p| match (p.pts.first(), p.pts.last()) {
            (Some(a), Some(b)) => vec![*a, *b],
            _ => vec![],
        })
        .collect();
    for i in 0..n {
        for j in i + 1..n {
            let touch = ends[i].iter().any(|a| ends[j].iter().any(|b| len(sub(*a, *b)) <= tol));
            if touch {
                let rj = root(&mut up, j);
                let ri = root(&mut up, i);
                up[rj] = ri;
            }
        }
    }
    let mut groups: Vec<(usize, Vec<usize>)> = Vec::new();
    for i in 0..n {
        let r = root(&mut up, i);
        match groups.iter_mut().find(|g| g.0 == r) {
            Some(g) => g.1.push(i),
            None => groups.push((r, vec![i])),
        }
    }
    let mut lines: Vec<GLine> = groups
        .iter()
        .map(|(_, list)| {
            let c = chain(&list.iter().map(|k| pieces[*k].pts.clone()).collect::<Vec<_>>());
            let (pts, closed, error) = match &c {
                Ok(c) => (c.pts.clone(), c.closed, None),
                Err(_) => (list.iter().flat_map(|k| pieces[*k].pts.clone()).collect(), false, Some("branch")),
            };
            let mut length = 0.0;
            for k in list {
                let p = &pieces[*k].pts;
                for q in 1..p.len() {
                    length += len(sub(p[q], p[q - 1]));
                }
            }
            GLine { pts, closed, rev: false, edges: list.iter().map(|k| pieces[*k].i).collect(), length, error }
        })
        .collect();
    let mut first: Vec<GLine> = Vec::new();
    for (i, rev) in prefs {
        let Some(k) = lines.iter().position(|l| l.edges.contains(i)) else { continue };
        let mut l = lines.remove(k);
        l.rev = *rev;
        first.push(l);
    }
    first.extend(lines);
    first
}

/// `nearMiss(lines, gap)`: two lines whose ends nearly touch (a missed edge between them) as indices, or None.
pub fn near_miss(lines: &[GLine], gap: f64) -> Option<(usize, usize)> {
    let ends: Vec<Vec<P3>> = lines.iter().map(|l| if l.closed { vec![] } else { vec![l.pts[0], l.pts[l.pts.len() - 1]] }).collect();
    for i in 0..lines.len() {
        for j in i + 1..lines.len() {
            for a in &ends[i] {
                for b in &ends[j] {
                    if len(sub(*a, *b)) <= gap {
                        return Some((i, j));
                    }
                }
            }
        }
    }
    None
}

// ---- lines read by the share of their length

struct Measured {
    pts: Vec<P2>,
    f: Vec<f64>,
    length: f64,
}

fn measured(pts: &[P3]) -> Measured {
    let mut out: Vec<P2> = vec![[pts[0][0], pts[0][1]]];
    let mut s = vec![0.0];
    for k in 1..pts.len() {
        let d = flat(&out[out.len() - 1], &pts[k]);
        if d > 1e-9 {
            out.push([pts[k][0], pts[k][1]]);
            let l = s[s.len() - 1];
            s.push(l + d);
        }
    }
    let length = s[s.len() - 1];
    let f = s.iter().map(|v| if length > 0.0 { v / length } else { 0.0 }).collect();
    Measured { pts: out, f, length }
}

fn at(m: &Measured, u: f64) -> P2 {
    let (pts, f) = (&m.pts, &m.f);
    if u <= 0.0 {
        return pts[0];
    }
    if u >= 1.0 {
        return pts[pts.len() - 1];
    }
    let (mut lo, mut hi) = (0usize, f.len() - 1);
    while hi - lo > 1 {
        let mid = (lo + hi) >> 1;
        if f[mid] <= u {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let den = f[hi] - f[lo];
    let q = (u - f[lo]) / if den == 0.0 || den.is_nan() { 1.0 } else { den };
    [pts[lo][0] + (pts[hi][0] - pts[lo][0]) * q, pts[lo][1] + (pts[hi][1] - pts[lo][1]) * q]
}
fn wrap(u: f64) -> f64 {
    u - u.floor()
}

struct Ln {
    m: Measured,
    closed: bool,
    dir: f64,
    off: f64,
}
fn place(l: &Ln, u: f64) -> P2 {
    at(
        &l.m,
        if l.closed {
            wrap(l.off + l.dir * u)
        } else if l.dir > 0.0 {
            u
        } else {
            1.0 - u
        },
    )
}
fn sample(l: &Ln, n: usize) -> Vec<P2> {
    (0..n).map(|k| place(l, if l.closed { k as f64 / n as f64 } else { k as f64 / (n as f64 - 1.0) })).collect()
}
fn apart(a: &[P2], b: &[P2]) -> f64 {
    a.iter().enumerate().fold(0.0, |s, (k, p)| s + flat(p, &b[k]))
}
fn area(pts: &[P2]) -> f64 {
    pts.iter().enumerate().fold(0.0, |s, (k, p)| {
        let q = pts[(k + 1) % pts.len()];
        s + p[0] * q[1] - q[0] * p[1]
    }) / 2.0
}
const COARSE: usize = 96;

fn start_near(l: &mut Ln, rf: &[P2]) {
    let mut st = (0.0_f64, f64::INFINITY);
    fn try_at(l: &mut Ln, rf: &[P2], st: &mut (f64, f64), off: f64) {
        l.off = off;
        let d = apart(rf, &sample(l, COARSE));
        if d < st.1 {
            *st = (off, d);
        }
    }
    for k in 0..256 {
        try_at(l, rf, &mut st, k as f64 / 256.0);
    }
    let mut step = 1.0 / 256.0;
    for _ in 0..12 {
        step /= 2.0;
        let b = st.0;
        try_at(l, rf, &mut st, wrap(b - step));
        try_at(l, rf, &mut st, wrap(b + step));
    }
    l.off = st.0;
}

/// A line given to [`blend_passes`].
#[derive(Clone, Debug)]
pub struct BlendIn {
    pub pts: Vec<P3>,
    pub closed: bool,
    pub rev: bool,
}

/// The answer of [`blend_passes`].
#[derive(Clone, Debug, Default)]
pub struct Blended {
    pub passes: Vec<Vec<P2>>,
    pub closed: bool,
    pub spacing: f64,
    pub twisted: Vec<usize>,
    pub error: Option<&'static str>,
    /// With `stacked`: the two lines (from 0).
    pub lines: Option<(usize, usize)>,
    /// With `cap` on the pass count: how many were asked for.
    pub count: Option<usize>,
}

fn fail(error: &'static str) -> Blended {
    Blended { error: Some(error), ..Default::default() }
}

/// `blendPasses(lines, {stepover, along, ds})`: the passes of a blend (see the JS header). `ds` is the longest step along (JS
/// default 1).
pub fn blend_passes(input: &[BlendIn], stepover: f64, along: bool, ds: f64) -> Blended {
    if input.len() < 2 || input.len() > BLEND_MAX_LINES || !(stepover > 0.0) {
        return fail("few");
    }
    let closed = input[0].closed;
    if input.iter().any(|l| l.closed != closed) {
        return fail("mixed");
    }
    if input.iter().any(|l| l.pts.is_empty()) {
        return fail("point");
    }
    let mut lns: Vec<Ln> = input.iter().map(|l| Ln { m: measured(&l.pts), closed, dir: 1.0, off: 0.0 }).collect();
    if lns.iter().any(|l| l.m.pts.len() < 2) {
        return fail("point");
    }
    let mut twisted: Vec<(usize, usize)> = Vec::new();
    let n0 = COARSE;
    for i in 0..lns.len() {
        let rev = input[i].rev;
        if i == 0 {
            if rev {
                lns[0].dir = -1.0;
            }
            continue;
        }
        let prev = sample(&lns[i - 1], n0);
        if closed {
            let turn_of = |l: &Ln| {
                let s = js::sign(area(&sample(l, n0)));
                if s == 0.0 || s.is_nan() { 1.0 } else { s }
            };
            lns[i].dir = 1.0;
            if turn_of(&lns[i]) != turn_of(&lns[i - 1]) {
                lns[i].dir = -1.0;
            }
            if input[i - 1].rev {
                lns[i].dir = -lns[i].dir;
            }
            if rev {
                lns[i].dir = -lns[i].dir;
            }
            start_near(&mut lns[i], &prev);
            if turn_of(&lns[i]) != turn_of(&lns[i - 1]) {
                twisted.push((i - 1, i));
            }
        } else {
            let plain: Vec<P2> = if input[i - 1].rev { prev.iter().rev().copied().collect() } else { prev.clone() };
            lns[i].dir = 1.0;
            let straight = apart(&plain, &sample(&lns[i], n0));
            lns[i].dir = -1.0;
            let back = apart(&plain, &sample(&lns[i], n0));
            lns[i].dir = if straight <= back { 1.0 } else { -1.0 };
            if rev {
                lns[i].dir = -lns[i].dir;
            }
            let s = sample(&lns[i], n0);
            let now = apart(&prev, &s);
            let rprev: Vec<P2> = prev.iter().rev().copied().collect();
            let other = apart(&rprev, &s);
            if now > other * (1.0 + 1e-9) + 1e-6 {
                twisted.push((i - 1, i));
            }
        }
    }
    let mut culprits: Vec<usize> = Vec::new();
    for (a, b) in &twisted {
        let c = if input[*b].rev != input[*a].rev && input[*a].rev { *a } else { *b };
        if !culprits.contains(&c) {
            culprits.push(c);
        }
    }
    let longest = lns.iter().fold(f64::NEG_INFINITY, |m, l| js::max(m, l.m.length));
    let even = js::min(2000.0, js::max(8.0, (longest / ds).ceil()));
    let evn = even as usize;
    let mut shares: Vec<f64> = (0..=evn).map(|k| k as f64 / even).collect();
    for l in &lns {
        for f in &l.m.f {
            let u = if closed {
                wrap((f - l.off) * l.dir)
            } else if l.dir > 0.0 {
                *f
            } else {
                1.0 - f
            };
            shares.push(u);
        }
    }
    shares.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let ff: Vec<f64> = shares.iter().enumerate().filter(|(k, u)| *k == 0 || **u - shares[*k - 1] > 1e-9).map(|(_, u)| *u).collect();
    if ff.len() * lns.len() > BLEND_MAX_POINTS {
        return fail("cap");
    }
    let r: Vec<Vec<P2>> = lns.iter().map(|l| ff.iter().map(|u| place(l, *u)).collect()).collect();
    let mut gaps: Vec<f64> = Vec::new();
    for i in 0..r.len() - 1 {
        let g = r[i].iter().enumerate().fold(f64::NEG_INFINITY, |m, (k, p)| js::max(m, flat(p, &r[i + 1][k])));
        if g < 0.01 {
            return Blended { lines: Some((i, i + 1)), ..fail("stacked") };
        }
        gaps.push(g);
    }
    let mut passes: Vec<Vec<P2>> = Vec::new();
    let mut spacing = 0.0;
    if along {
        let counts: Vec<usize> = gaps.iter().map(|g| js::max(1.0, (g / stepover - 1e-9).ceil()) as usize).collect();
        let total: usize = counts.iter().sum::<usize>() + 1;
        if total > BLEND_MAX_PASSES || total * ff.len() > BLEND_MAX_POINTS {
            return Blended { count: Some(total), ..fail("cap") };
        }
        for i in 0..counts.len() {
            spacing = js::max(spacing, gaps[i] / counts[i] as f64);
            for k in usize::from(i != 0)..=counts[i] {
                let w = k as f64 / counts[i] as f64;
                passes.push(
                    r[i].iter()
                        .enumerate()
                        .map(|(j, p)| [p[0] * (1.0 - w) + r[i + 1][j][0] * w, p[1] * (1.0 - w) + r[i + 1][j][1] * w])
                        .collect(),
                );
            }
        }
    } else {
        let steps = js::max(1.0, (longest / stepover - 1e-9).ceil());
        let count = if closed { js::max(3.0, steps) } else { steps + 1.0 };
        if count > BLEND_MAX_PASSES as f64 || count * lns.len() as f64 > BLEND_MAX_POINTS as f64 {
            return Blended { count: Some(count as usize), ..fail("cap") };
        }
        for k in 0..count as usize {
            let u = if closed { k as f64 / count } else { k as f64 / (count - 1.0) };
            passes.push(lns.iter().map(|l| place(l, u)).collect());
        }
        spacing = longest / if closed { count } else { count - 1.0 };
    }
    Blended { passes, closed: closed && along, spacing, twisted: culprits, error: None, lines: None, count: None }
}

/// `blendProblem(error, info)`: the sentence for an error of [`blend_passes`] (or a branched line); `lines` is the pair of a
/// `stacked` answer, `line` the number (from 0) of a branched line.
pub fn blend_problem(error: &str, lines: Option<(usize, usize)>, line: usize) -> String {
    match error {
        "few" => t("mfg.blend.few", &[]),
        "mixed" => t("mfg.blend.mixed", &[]),
        "point" => t("mfg.blend.point", &[]),
        "stacked" => {
            let (a, b) = lines.unwrap_or((0, 1));
            t("mfg.blend.stacked", &[("a", F::N((a + 1) as f64)), ("b", F::N((b + 1) as f64))])
        }
        "cap" => t("mfg.blend.cap", &[("max", F::N(BLEND_MAX_PASSES as f64))]),
        "branch" => t("mfg.blend.branch", &[("n", F::N((line + 1) as f64))]),
        other => other.to_string(),
    }
}

/// `cutPass(dr, pts, tol)`: one pass (a polyline in the plan) dropped onto the model: the pieces that can be finished, joined
/// where they meet and simplified.
pub fn cut_pass(dr: &dyn CutDropper, pts: &[P2], tol: f64) -> Vec<Vec<P3>> {
    let mut out: Vec<Vec<P3>> = Vec::new();
    let mut cur: Option<Vec<P3>> = None;
    fn close(cur: &mut Option<Vec<P3>>, out: &mut Vec<Vec<P3>>, tol: f64) {
        if let Some(c) = cur.take() {
            if c.len() > 1 {
                out.push(simplify(&c, tol * 0.25));
            }
        }
    }
    for k in 1..pts.len() {
        if flat(&pts[k - 1], &pts[k]) < 1e-7 {
            continue;
        }
        for piece in cut_line(dr, pts[k - 1], pts[k], tol, 0.0) {
            let s = piece[0];
            let joins = cur.as_ref().is_some_and(|c| flat(&c[c.len() - 1], &s) <= js::max(1e-3, tol * 0.1));
            if joins {
                if let Some(c) = cur.as_mut() {
                    c.extend_from_slice(&piece[1..]);
                }
            } else {
                close(&mut cur, &mut out, tol);
                cur = Some(piece);
            }
        }
    }
    close(&mut cur, &mut out, tol);
    out
}
