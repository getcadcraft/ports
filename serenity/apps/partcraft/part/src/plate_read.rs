//! plate-read.js (0.17.0): a flat plate in an opened file read back as outline pieces and holes (the reading half: weld,
//! direction, faces, rims, line and arc fitting, hole walls, grouping, rounding). The building of sketch and features, the
//! check against the built mesh and the words are in [`crate::plate_read_build`].
//!
//! Float order follows the JS (sums in the same order); `Math.round` is [`js::round`], `toFixed` is [`js::fixed_num`].

use crate::js;
use crate::vec::{self, V3};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

type P2 = [f64; 2];
const DEG: f64 = core::f64::consts::PI / 180.0;

/// `NotPlate`: the body is no plate; `why` is a word the caller turns into a sentence, `vars` its numbers.
#[derive(Clone, Debug)]
pub struct NotPlate {
    pub why: String,
    pub vars: Value,
}
type R<T> = Result<T, NotPlate>;
fn no<T>(why: &str, vars: Value) -> R<T> {
    Err(NotPlate { why: why.to_string(), vars })
}

/// `tidy(v, d)`: `Number(v.toFixed(d)) + 0`.
pub fn tidy(v: f64, d: usize) -> f64 {
    js::fixed_num(v, d) + 0.0
}
fn tidy6(v: f64) -> f64 {
    tidy(v, 6)
}
/// `median(a)`.
pub fn median(a: &[f64]) -> f64 {
    if a.is_empty() {
        return 0.0;
    }
    let mut s = a.to_vec();
    s.sort_by(|x, y| x.partial_cmp(y).unwrap_or(core::cmp::Ordering::Equal));
    let m = s.len() >> 1;
    let at = |i: usize| s.get(i).copied().unwrap_or(0.0);
    if s.len() % 2 == 1 { at(m) } else { (at(m.saturating_sub(1)) + at(m)) / 2.0 }
}
fn hyp(a: f64, b: f64) -> f64 {
    js::hypot2(a, b)
}
fn g<T: Copy + Default>(v: &[T], i: usize) -> T {
    v.get(i).copied().unwrap_or_default()
}
fn v3len(a: V3) -> f64 {
    js::hypot3(a[0], a[1], a[2])
}
fn v3norm(a: V3) -> V3 {
    let l = v3len(a);
    let l = if l == 0.0 || l.is_nan() { 1.0 } else { l };
    [a[0] / l, a[1] / l, a[2] / l]
}

// ------------------------------------------------------------------------------------------------ the mesh

/// A welded triangle: points, unit normal, area, index in the source.
#[derive(Clone, Debug)]
pub struct Tri {
    pub v: [usize; 3],
    pub n: V3,
    pub area: f64,
    pub src: usize,
}
/// The welded mesh `weld(mesh)` returns.
#[derive(Clone, Debug)]
pub struct Welded {
    pub p: Vec<V3>,
    pub tris: Vec<Tri>,
    pub volume: f64,
    pub closed: bool,
    pub size: f64,
    pub lo: V3,
    pub hi: V3,
}

/// `weld(mesh)`.
pub fn weld(positions: &[f64], indices: &[u32]) -> Welded {
    let np = positions.len() / 3;
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for i in 0..np {
        for k in 0..3 {
            let x = g(positions, i * 3 + k);
            lo[k] = js::min(lo[k], x);
            hi[k] = js::max(hi[k], x);
        }
    }
    let d = vec::sub(hi, lo);
    let size = {
        let l = v3len(d);
        if l == 0.0 || l.is_nan() { 1.0 } else { l }
    };
    let q = size * 1e-6;
    let mut map: HashMap<(i64, i64, i64), usize> = HashMap::new();
    let mut p: Vec<V3> = Vec::new();
    let mut remap: Vec<usize> = Vec::with_capacity(np);
    for i in 0..np {
        let key = |k: usize| js::i64_of(js::round((g(positions, i * 3 + k) - lo[k]) / q));
        let k3 = (key(0), key(1), key(2));
        let id = *map.entry(k3).or_insert_with(|| {
            p.push([g(positions, i * 3), g(positions, i * 3 + 1), g(positions, i * 3 + 2)]);
            p.len() - 1
        });
        remap.push(id);
    }
    let mid = vec::mul(vec::add(lo, hi), 0.5);
    let mut volume = 0.0;
    let mut tris: Vec<Tri> = Vec::new();
    let mut c = 0;
    while c + 2 < indices.len() {
        let at = |k: usize| g(&remap, g(indices, c + k) as usize);
        let v = [at(0), at(1), at(2)];
        let src = c / 3;
        c += 3;
        if v[0] == v[1] || v[1] == v[2] || v[0] == v[2] {
            continue;
        }
        let (a, b, cc) = (g(&p, v[0]), g(&p, v[1]), g(&p, v[2]));
        let n = vec::cross(vec::sub(b, a), vec::sub(cc, a));
        let l = v3len(n);
        volume += vec::dot(vec::sub(a, mid), vec::cross(vec::sub(b, mid), vec::sub(cc, mid))) / 6.0;
        if l > 0.0 {
            tris.push(Tri { v, n: vec::mul(n, 1.0 / l), area: l / 2.0, src });
        }
    }
    let mut edges: HashMap<(usize, usize), i32> = HashMap::new();
    for t in &tris {
        for k in 0..3 {
            let (a, b) = (t.v[k], t.v[(k + 1) % 3]);
            let key = if a < b { (a, b) } else { (b, a) };
            *edges.entry(key).or_insert(0) += if a < b { 1 } else { -1 };
        }
    }
    let mut closed = tris.len() > 3;
    if edges.values().any(|s| *s != 0) {
        closed = false;
    }
    Welded { p, tris, volume, closed, size, lo, hi }
}

/// `mainDirection(tris)`: the direction most of the area is square to (both ways counted together).
pub fn main_direction(tris: &[Tri]) -> Option<V3> {
    let mut order: Vec<((i64, i64, i64), f64, V3)> = Vec::new();
    let mut at: HashMap<(i64, i64, i64), usize> = HashMap::new();
    for t in tris {
        let mut n = t.n;
        let mut k = 0;
        for i in 0..3 {
            if n[i].abs() > n[k].abs() {
                k = i;
            }
        }
        if n[k] < 0.0 {
            n = vec::mul(n, -1.0);
        }
        let key = (js::i64_of(js::round(n[0] * 6.0)), js::i64_of(js::round(n[1] * 6.0)), js::i64_of(js::round(n[2] * 6.0)));
        let ix = *at.entry(key).or_insert_with(|| {
            order.push((key, 0.0, [0.0; 3]));
            order.len() - 1
        });
        if let Some(b) = order.get_mut(ix) {
            b.1 += t.area;
            b.2 = vec::add(b.2, vec::mul(n, t.area));
        }
    }
    order.sort_by(|x, y| y.1.partial_cmp(&x.1).unwrap_or(core::cmp::Ordering::Equal));
    let mut best = None;
    let mut best_a = -1.0;
    for b in order.iter().take(8) {
        let mut n = v3norm(b.2);
        let mut a = 0.0;
        for it in 0..4 {
            let mut s = [0.0; 3];
            a = 0.0;
            let lim = js::cos((if it < 2 { 20.0 } else { 12.0 }) * DEG);
            for t in tris {
                let d = vec::dot(t.n, n);
                if d.abs() > lim {
                    s = vec::add(s, vec::mul(t.n, js::sign(d) * t.area));
                    a += t.area;
                }
            }
            n = v3norm(s);
        }
        if a > best_a {
            best_a = a;
            best = Some(n);
        }
    }
    best
}

/// One level of faces along the direction: its mean height, area and triangles (indices).
#[derive(Clone, Debug)]
pub struct Level {
    pub w: f64,
    pub area: f64,
    pub tris: Vec<usize>,
}
/// `levels(M, n, s, gap)`: levels along `n` of the triangles facing way `s` (+1 / -1).
pub fn levels(m: &Welded, n: V3, s: f64, gap: f64) -> Vec<Level> {
    let mut list: Vec<(usize, f64)> = Vec::new();
    for (ti, t) in m.tris.iter().enumerate() {
        if s * vec::dot(t.n, n) > 0.8 {
            let w = (vec::dot(g(&m.p, t.v[0]), n) + vec::dot(g(&m.p, t.v[1]), n) + vec::dot(g(&m.p, t.v[2]), n)) / 3.0;
            list.push((ti, w));
        }
    }
    list.sort_by(|a, b| (a.1 - b.1).partial_cmp(&0.0).unwrap_or(core::cmp::Ordering::Equal));
    struct G {
        area: f64,
        sum: f64,
        last: f64,
        tris: Vec<usize>,
    }
    let mut out: Vec<G> = Vec::new();
    for (ti, w) in list {
        let a = m.tris.get(ti).map_or(0.0, |t| t.area);
        match out.last_mut() {
            Some(gr) if w - gr.last <= gap => {
                gr.area += a;
                gr.sum += w * a;
                gr.last = w;
                gr.tris.push(ti);
            }
            _ => out.push(G { area: a, sum: w * a, last: w, tris: vec![ti] }),
        }
    }
    out.into_iter().map(|gr| Level { w: gr.sum / gr.area, area: gr.area, tris: gr.tris }).collect()
}

fn unique_points(m: &Welded, tris: &[usize]) -> Vec<usize> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for &t in tris {
        if let Some(tr) = m.tris.get(t) {
            for &i in &tr.v {
                if seen.insert(i) {
                    out.push(i);
                }
            }
        }
    }
    out
}

/// `refineNormal(M, n, faces)`: least squares of points to two parallel planes (one shared normal): the normal near `n`.
pub fn refine_normal(m: &Welded, n: V3, faces: &[&[usize]]) -> V3 {
    let u = v3norm(if n[0].abs() < 0.9 { vec::cross(n, [1.0, 0.0, 0.0]) } else { vec::cross(n, [0.0, 1.0, 0.0]) });
    let v = vec::cross(n, u);
    let (mut suu, mut suv, mut svv, mut suw, mut svw) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for f in faces {
        let pts: Vec<V3> = unique_points(m, f).iter().map(|&i| g(&m.p, i)).collect();
        if pts.len() < 3 {
            continue;
        }
        let sum = pts.iter().fold([0.0; 3], |a, p| vec::add(a, *p));
        let c = vec::mul(sum, 1.0 / pts.len() as f64);
        let ws: Vec<f64> = pts.iter().map(|p| vec::dot(vec::sub(*p, c), n)).collect();
        let mw = median(&ws);
        let dev: Vec<f64> = ws.iter().map(|w| (w - mw).abs()).collect();
        let spread = js::max(1e-6, 1.4826 * median(&dev));
        for (i, p) in pts.iter().enumerate() {
            let w = g(&ws, i);
            if (w - mw).abs() > 3.0 * spread + 1e-6 {
                continue;
            }
            let d = vec::sub(*p, c);
            let (a, b) = (vec::dot(d, u), vec::dot(d, v));
            suu += a * a;
            suv += a * b;
            svv += b * b;
            suw += a * w;
            svw += b * w;
        }
    }
    let det = suu * svv - suv * suv;
    if !(det.abs() > 1e-9) {
        return n;
    }
    let a = (suw * svv - svw * suv) / det;
    let b = (svw * suu - suw * suv) / det;
    v3norm(vec::sub(n, vec::add(vec::mul(u, a), vec::mul(v, b))))
}

// ------------------------------------------------------------------------------------------------ 2D fitting

/// A fitted circle, or a line (`dx`, `dy`, `x`, `y` a point on it), with the largest and root-mean-square miss.
#[derive(Clone, Copy, Debug, Default)]
pub struct Fit {
    pub x: f64,
    pub y: f64,
    pub r: f64,
    pub dx: f64,
    pub dy: f64,
    pub max: f64,
    pub rms: f64,
    pub sweep: f64,
}

fn solve3(a: &[[f64; 3]; 3], b: &[f64; 3]) -> Option<[f64; 3]> {
    let mut m = [[0.0; 4]; 3];
    for i in 0..3 {
        for j in 0..3 {
            m[i][j] = a[i][j];
        }
        m[i][3] = b[i];
    }
    for c in 0..3 {
        let mut p = c;
        for r in (c + 1)..3 {
            if m[r][c].abs() > m[p][c].abs() {
                p = r;
            }
        }
        if !(m[p][c].abs() > 1e-12) {
            return None;
        }
        m.swap(c, p);
        for r in 0..3 {
            if r != c {
                let f = m[r][c] / m[c][c];
                for k in c..4 {
                    let t = m[c][k];
                    m[r][k] -= f * t;
                }
            }
        }
    }
    Some([m[0][3] / m[0][0], m[1][3] / m[1][1], m[2][3] / m[2][2]])
}

/// `fitCircle(pts)`: least-squares circle (algebraic start, then geometric steps).
pub fn fit_circle(pts: &[P2]) -> Option<Fit> {
    let n = pts.len();
    if n < 3 {
        return None;
    }
    let nf = n as f64;
    let (mut mx, mut my) = (0.0, 0.0);
    for p in pts {
        mx += p[0] / nf;
        my += p[1] / nf;
    }
    let (mut suu, mut suv, mut svv, mut su, mut sv) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for p in pts {
        let (u, v) = (p[0] - mx, p[1] - my);
        let z = u * u + v * v;
        suu += u * u;
        suv += u * v;
        svv += v * v;
        su += u * z;
        sv += v * z;
    }
    let det = suu * svv - suv * suv;
    if !(det > 1e-12 * (suu + svv) * (suu + svv)) {
        return None;
    }
    let uc = (su * svv - sv * suv) / (2.0 * det);
    let vc = (sv * suu - su * suv) / (2.0 * det);
    let (mut cx, mut cy) = (mx + uc, my + vc);
    let mut r = js::sqrt(uc * uc + vc * vc + (suu + svv) / nf);
    for _ in 0..8 {
        let mut jm = [[0.0; 3]; 3];
        let mut gv = [0.0; 3];
        for p in pts {
            let (dx, dy) = (p[0] - cx, p[1] - cy);
            let h = hyp(dx, dy);
            let d = if h == 0.0 { 1e-12 } else { h };
            let e = d - r;
            let j = [-dx / d, -dy / d, -1.0];
            for a in 0..3 {
                gv[a] += j[a] * e;
                for b in 0..3 {
                    jm[a][b] += j[a] * j[b];
                }
            }
        }
        let Some(s) = solve3(&jm, &gv) else { break };
        cx -= s[0];
        cy -= s[1];
        r -= s[2];
        if js::hypot3(s[0], s[1], s[2]) < 1e-10 {
            break;
        }
    }
    let (mut max, mut ss) = (0.0, 0.0);
    for p in pts {
        let e = (hyp(p[0] - cx, p[1] - cy) - r).abs();
        max = js::max(max, e);
        ss += e * e;
    }
    Some(Fit { x: cx, y: cy, r, max, rms: js::sqrt(ss / nf), ..Fit::default() })
}

/// `fitLine(pts)`: total least squares line (`dx`, `dy` unit, from first to last).
pub fn fit_line(pts: &[P2]) -> Fit {
    let n = pts.len();
    let nf = n as f64;
    let (mut mx, mut my) = (0.0, 0.0);
    for p in pts {
        mx += p[0] / nf;
        my += p[1] / nf;
    }
    let (mut sxx, mut sxy, mut syy) = (0.0, 0.0, 0.0);
    for p in pts {
        sxx += (p[0] - mx).powi(2);
        sxy += (p[0] - mx) * (p[1] - my);
        syy += (p[1] - my).powi(2);
    }
    let a = 0.5 * js::atan2(2.0 * sxy, sxx - syy);
    let (mut dx, mut dy) = (js::cos(a), js::sin(a));
    let (f, l) = (g(pts, 0), g(pts, n.wrapping_sub(1)));
    if dx * (l[0] - f[0]) + dy * (l[1] - f[1]) < 0.0 {
        dx = -dx;
        dy = -dy;
    }
    let (mut max, mut ss) = (0.0, 0.0);
    for p in pts {
        let e = ((p[0] - mx) * dy - (p[1] - my) * dx).abs();
        max = js::max(max, e);
        ss += e * e;
    }
    Fit { x: mx, y: my, dx, dy, max, rms: js::sqrt(ss / nf), ..Fit::default() }
}

/// `sweep(pts, c, back)`: degrees (radians here) the points go round `c`, signed; `None` when a step is too wide or turns back.
pub fn sweep(pts: &[P2], c: &Fit, back: f64) -> Option<f64> {
    let (mut total, mut widest, mut way) = (0.0, 0.0, 0.0);
    for i in 1..pts.len() {
        let (p, q) = (g(pts, i), g(pts, i - 1));
        let mut d = js::atan2(p[1] - c.y, p[0] - c.x) - js::atan2(q[1] - c.y, q[0] - c.x);
        while d > core::f64::consts::PI {
            d -= 2.0 * core::f64::consts::PI;
        }
        while d < -core::f64::consts::PI {
            d += 2.0 * core::f64::consts::PI;
        }
        if d.abs() * c.r > back {
            if way != 0.0 && js::sign(d) != way {
                return None;
            }
            way = if way != 0.0 { way } else { js::sign(d) };
        }
        total += d;
        widest = js::max(widest, d.abs());
    }
    if widest > 50.0 * DEG { None } else { Some(total) }
}

/// A piece of a loop: a line or an arc over the points `i..j`.
#[derive(Clone, Debug)]
pub struct Piece {
    pub arc: bool,
    pub i: i64,
    pub j: i64,
    pub f: Fit,
    pub pts: Vec<P2>,
    pub from: P2,
    pub to: P2,
}

/// `segmentLoop(loop, tol)`: a closed loop of points → pieces in order. Greedy: of all runs that fit a line or an arc within
/// `tol`, the longest is taken, then the longest in what is left, and so on.
pub fn segment_loop(lp: &[P2], tol: f64) -> R<Vec<Piece>> {
    let n = lp.len() as i64;
    let at = |i: i64| -> P2 { g(lp, i.rem_euclid(n.max(1)) as usize) };
    let run = |i: i64, j: i64| -> Vec<P2> { (i..=j).map(at).collect() };
    let length_of = |i: i64, j: i64| -> f64 {
        let mut s = 0.0;
        for k in i..j {
            let (a, b) = (at(k + 1), at(k));
            s += hyp(a[0] - b[0], a[1] - b[1]);
        }
        s
    };
    let line_ok = |i: i64, j: i64| -> Option<Fit> {
        let f = fit_line(&run(i, j));
        if f.max <= tol { Some(f) } else { None }
    };
    let arc_ok = |i: i64, j: i64| -> Option<Fit> {
        if j - i < 3 {
            return None;
        }
        let pts = run(i, j);
        let f = fit_circle(&pts)?;
        if f.max > tol || f.r > 1e4 {
            return None;
        }
        let s = sweep(&pts, &f, 2.0 * tol)?;
        Some(Fit { sweep: s, ..f })
    };
    let ok = |arc: bool, i: i64, j: i64| if arc { arc_ok(i, j) } else { line_ok(i, j) };
    let mut used = vec![false; lp.len()];
    let used_at = |u: &Vec<bool>, k: i64| u.get(k.rem_euclid(n.max(1)) as usize).copied().unwrap_or(false);
    let reach = |i: i64, limit: i64, arc: bool| -> Option<(i64, Fit)> {
        let (mut good, mut good_j, mut step, mut j) = (None, 0i64, 2i64, i + 1);
        while j <= limit {
            let f = ok(arc, i, j);
            if let Some(f) = f {
                good = Some(f);
                good_j = j;
            } else if j - i > 6 {
                break;
            }
            if j == limit {
                break;
            }
            j = limit.min(j + step);
            step *= 2;
        }
        let mut lo = if good_j != 0 { good_j } else { i };
        let mut hi = limit.min(j);
        while hi - lo > 1 {
            let m = (lo + hi) >> 1;
            if let Some(f) = ok(arc, i, m) {
                lo = m;
                good = Some(f);
                good_j = m;
            } else {
                hi = m;
            }
        }
        good.map(|f| (good_j, f))
    };
    struct Top {
        arc: bool,
        i: i64,
        j: i64,
        f: Fit,
        l: f64,
        score: f64,
    }
    let best = |used: &Vec<bool>| -> Option<Top> {
        let mut top: Option<Top> = None;
        let free = !used.iter().any(|u| *u);
        let stride = 1i64.max(n / 240);
        for i in 0..n {
            if used_at(used, i) {
                continue;
            }
            if i % stride != 0 && !(i == 0 || used_at(used, i - 1)) {
                continue;
            }
            let mut limit = i;
            while limit < i + n - i64::from(free) && !used_at(used, limit) {
                limit += 1;
            }
            for arc in [false, true] {
                let Some((j, f)) = reach(i, limit, arc) else { continue };
                if arc && f.sweep.abs() < 12.0 * DEG {
                    continue;
                }
                let l = length_of(i, j);
                let score = if arc { l } else { l * 1.02 };
                if top.as_ref().is_none_or(|t| score > t.score) {
                    top = Some(Top { arc, i, j, f, l, score });
                }
            }
        }
        top
    };
    let size = lp.iter().fold(0.0, |m, p| js::max(m, hyp(p[0] - g(lp, 0)[0], p[1] - g(lp, 0)[1])));
    let least = if tol > 0.01 { js::max(8.0 * tol, 0.01 * size) } else { 0.0 };
    let mut pieces: Vec<Piece> = Vec::new();
    for _ in 0..400 {
        let Some(mut b) = best(&used) else { break };
        if b.l < least {
            break;
        }
        while b.j - b.i < n - 1 && !used_at(&used, b.i - 1) {
            let Some(f) = ok(b.arc, b.i - 1, b.j) else { break };
            b.i -= 1;
            b.f = f;
        }
        for k in b.i..b.j {
            if let Some(u) = used.get_mut(k.rem_euclid(n.max(1)) as usize) {
                *u = true;
            }
        }
        let s = b.i.rem_euclid(n.max(1));
        pieces.push(Piece { arc: b.arc, i: s, j: s + (b.j - b.i), f: b.f, pts: Vec::new(), from: [0.0; 2], to: [0.0; 2] });
    }
    pieces.sort_by_key(|p| p.i);
    if pieces.is_empty() {
        return no("outline", json!({}));
    }
    for p in &mut pieces {
        let m = p.j - p.i;
        let cut = if tol > 0.01 { (m as f64 * 0.15).floor() as i64 } else { 0 };
        let pts = run(p.i + cut, p.j - cut);
        if p.arc {
            let f = fit_circle(&pts).unwrap_or(p.f);
            p.f = Fit { sweep: p.f.sweep, ..f };
        } else {
            p.f = fit_line(&pts);
        }
        p.pts = run(p.i, p.j);
        p.from = at(p.i);
        p.to = at(p.j);
    }
    Ok(pieces)
}

// ------------------------------------------------------------------------------------------------ the rim of a face

/// `rims(tris)`: the closed rims of a set of triangles, as lists of point numbers.
pub fn rims(m: &Welded, tris: &[usize]) -> Vec<Vec<usize>> {
    let mut dir: HashSet<(usize, usize)> = HashSet::new();
    for &t in tris {
        if let Some(tr) = m.tris.get(t) {
            for k in 0..3 {
                dir.insert((tr.v[k], tr.v[(k + 1) % 3]));
            }
        }
    }
    let mut order: Vec<(usize, Vec<usize>)> = Vec::new();
    let mut at: HashMap<usize, usize> = HashMap::new();
    for &t in tris {
        if let Some(tr) = m.tris.get(t) {
            for k in 0..3 {
                let (a, b) = (tr.v[k], tr.v[(k + 1) % 3]);
                if !dir.contains(&(b, a)) {
                    let ix = *at.entry(a).or_insert_with(|| {
                        order.push((a, Vec::new()));
                        order.len() - 1
                    });
                    if let Some(e) = order.get_mut(ix) {
                        e.1.push(b);
                    }
                }
            }
        }
    }
    let mut out = Vec::new();
    for e in 0..order.len() {
        let Some(start) = order.get(e).map(|o| o.0) else { break };
        while let Some(mut v) = order.get_mut(e).and_then(|o| o.1.pop()) {
            let mut lp = vec![start];
            let mut guard = 0u32;
            while v != start && guard < 1_000_000 {
                guard += 1;
                lp.push(v);
                let nx = at.get(&v).copied().and_then(|ix| order.get_mut(ix)).and_then(|o| o.1.pop());
                match nx {
                    Some(x) => v = x,
                    None => break,
                }
            }
            if v == start && lp.len() > 2 {
                out.push(lp);
            }
        }
    }
    out
}
/// `areaOf(pts)`: the signed area of a closed polygon.
pub fn area_of(pts: &[P2]) -> f64 {
    let mut a = 0.0;
    for i in 0..pts.len() {
        let (p, q) = (g(pts, i), g(pts, (i + 1) % pts.len()));
        a += p[0] * q[1] - q[0] * p[1];
    }
    a / 2.0
}
/// `distToLoop(p, loop)`.
pub fn dist_to_loop(p: &[f64], lp: &[P2]) -> f64 {
    let mut best = f64::INFINITY;
    for i in 0..lp.len() {
        let (a, b) = (g(lp, i), g(lp, (i + 1) % lp.len()));
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l = dx * dx + dy * dy;
        let u = if l != 0.0 { js::max(0.0, js::min(1.0, ((g(p, 0) - a[0]) * dx + (g(p, 1) - a[1]) * dy) / l)) } else { 0.0 };
        best = js::min(best, hyp(g(p, 0) - a[0] - u * dx, g(p, 1) - a[1] - u * dy));
    }
    best
}
/// `asCircle(pts, tol)`: the loop as a full circle within `tol`, or `None`.
pub fn as_circle(pts: &[P2], tol: f64) -> Option<Fit> {
    if pts.len() < 8 {
        return None;
    }
    let f = fit_circle(pts)?;
    let bad = if tol > 0.01 { f.rms > 0.6 * tol || f.max > 2.2 * tol } else { f.max > 0.004 };
    if bad {
        return None;
    }
    let mut closed = pts.to_vec();
    closed.push(g(pts, 0));
    let s = sweep(&closed, &f, 2.0 * tol)?;
    if ((s.abs() - 2.0 * core::f64::consts::PI).abs()) < 0.1 { Some(f) } else { None }
}

// ------------------------------------------------------------------------------------------------ holes

/// A wall triangle: points, normal in plate axes.
#[derive(Clone, Debug)]
pub struct Wall {
    pub v: [usize; 3],
    pub nu: f64,
    pub nv: f64,
    pub nw: f64,
    pub src: usize,
}
/// What the hole readers look at: the mesh, the plate's normal, every point as (u, v, height) and the wall triangles.
pub struct Plate<'a> {
    pub m: &'a Welded,
    pub n: V3,
    pub uvw: &'a [V3],
    pub walls: &'a [Wall],
}
#[derive(Clone, Copy, Debug)]
struct WallHit {
    t: usize,
    rho: f64,
    ang: f64,
}
/// `wallsAbout(W, c, reach, tol)`: the round walls about (x, y): cylinder walls and countersink cone walls.
fn walls_about(w: &Plate, c: P2, reach: f64, tol: f64) -> (Vec<WallHit>, Vec<WallHit>) {
    let (mut cyl, mut cone) = (Vec::new(), Vec::new());
    for (ti, t) in w.walls.iter().enumerate() {
        let (a, b, d) = (g(w.uvw, t.v[0]), g(w.uvw, t.v[1]), g(w.uvw, t.v[2]));
        let x = (a[0] + b[0] + d[0]) / 3.0 - c[0];
        let y = (a[1] + b[1] + d[1]) / 3.0 - c[1];
        let rho = hyp(x, y);
        if rho > reach || rho < 1e-9 {
            continue;
        }
        let h = hyp(t.nu, t.nv);
        if h < 0.3 || (t.nu * x + t.nv * y) / (h * rho) > -(if tol > 0.01 { 0.8 } else { 0.9 }) {
            continue;
        }
        let hit = WallHit { t: ti, rho, ang: js::atan2(y, x) };
        if t.nw.abs() < 0.35 { cyl.push(hit) } else { cone.push(hit) }
    }
    (cyl, cone)
}
fn round_set(items: &[WallHit]) -> bool {
    let set: HashSet<i64> =
        items.iter().map(|q| js::i64_of(js::trunc((q.ang + core::f64::consts::PI) / (core::f64::consts::PI / 6.0))) % 12).collect();
    set.len() >= 9
}

/// One round wall of a hole: the points on it, its radius, spread and span along the plate normal.
#[derive(Clone, Debug)]
pub struct WallRing {
    pub ids: Vec<usize>,
    pub r: f64,
    pub lo: f64,
    pub hi: f64,
    pub spread: f64,
}
/// The countersink cone: `r = mr + b (w - mw)`.
#[derive(Clone, Copy, Debug)]
pub struct Sink {
    pub lo: f64,
    pub hi: f64,
    pub mw: f64,
    pub mr: f64,
    pub b: f64,
    pub angle: f64,
    pub side: i32,
}
impl Sink {
    /// `sink.at(w)`.
    pub fn at(&self, w: f64) -> f64 {
        self.mr + self.b * (w - self.mw)
    }
}
/// What `holeAt` returns.
#[derive(Clone, Debug)]
pub struct HoleWalls {
    pub x: f64,
    pub y: f64,
    pub walls: Vec<WallRing>,
    pub sink: Option<Sink>,
}
/// A seed of a hole: a circle rim of one of the faces.
#[derive(Clone, Copy, Debug)]
pub struct Seed {
    pub x: f64,
    pub y: f64,
    pub r: f64,
    pub rmax: f64,
    pub from_better: bool,
}

/// `holeAt(W, seed, reach, tol)`.
pub fn hole_at(w: &Plate, seed: &Seed, reach: f64, tol: f64) -> HoleWalls {
    let mut c = [seed.x, seed.y];
    let gap = js::max(1.5 * tol, 0.06);
    let clusters = |c: P2| -> (Vec<WallRing>, Vec<WallHit>) {
        let (cyl, cone) = walls_about(w, c, reach, tol);
        let mut verts: Vec<(usize, f64)> = Vec::new();
        let mut at: HashMap<usize, usize> = HashMap::new();
        for q in &cyl {
            if let Some(t) = w.walls.get(q.t) {
                for &i in &t.v {
                    let u = g(w.uvw, i);
                    let val = hyp(u[0] - c[0], u[1] - c[1]);
                    match at.get(&i) {
                        Some(&ix) => {
                            if let Some(e) = verts.get_mut(ix) {
                                e.1 = val;
                            }
                        }
                        None => {
                            at.insert(i, verts.len());
                            verts.push((i, val));
                        }
                    }
                }
            }
        }
        let mut sorted = verts.clone();
        sorted.sort_by(|a, b| (a.1 - b.1).partial_cmp(&0.0).unwrap_or(core::cmp::Ordering::Equal));
        let mut groups: Vec<(Vec<usize>, f64)> = Vec::new();
        for (i, r) in sorted {
            match groups.last_mut() {
                Some(gr) if r - gr.1 <= gap => {
                    gr.0.push(i);
                    gr.1 = r;
                }
                _ => groups.push((vec![i], r)),
            }
        }
        let mut out = Vec::new();
        for (ids, _) in groups {
            if ids.len() < 6 {
                continue;
            }
            let set: HashSet<usize> = ids.iter().copied().collect();
            let tris: Vec<WallHit> =
                cyl.iter().filter(|q| w.walls.get(q.t).is_some_and(|t| t.v.iter().all(|i| set.contains(i)))).copied().collect();
            if !round_set(&tris) {
                continue;
            }
            let rs: Vec<f64> = ids.iter().map(|i| verts.get(*at.get(i).unwrap_or(&0)).map_or(0.0, |e| e.1)).collect();
            let ws: Vec<f64> = ids.iter().map(|i| g(w.uvw, *i)[2]).collect();
            out.push(WallRing {
                r: median(&rs),
                lo: ws.iter().fold(f64::INFINITY, |a, b| js::min(a, *b)),
                hi: ws.iter().fold(f64::NEG_INFINITY, |a, b| js::max(a, *b)),
                spread: 0.0,
                ids,
            });
        }
        (out, cone)
    };
    let (mut out, mut cone) = clusters(c);
    if let Some(first) = out.first() {
        let pts: Vec<P2> = first.ids.iter().map(|&i| [g(w.uvw, i)[0], g(w.uvw, i)[1]]).collect();
        if let Some(f) = fit_circle(&pts) {
            if hyp(f.x - c[0], f.y - c[1]) < js::max(0.5, 5.0 * tol) {
                c = [f.x, f.y];
            }
        }
        (out, cone) = clusters(c);
        for gr in &mut out {
            let d: Vec<f64> = gr.ids.iter().map(|&i| hyp(g(w.uvw, i)[0] - c[0], g(w.uvw, i)[1] - c[1])).collect();
            let m = median(&d);
            let dev: Vec<f64> = d.iter().map(|x| (x - m).abs()).collect();
            let s = js::max(1e-7, 1.4826 * median(&dev));
            let keep: Vec<f64> = d.iter().copied().filter(|x| (x - m).abs() <= 3.0 * s).collect();
            gr.r = if tol > 0.01 { keep.iter().fold(0.0, |a, b| a + b) / keep.len() as f64 } else { m };
            gr.spread = s / js::sqrt(keep.len() as f64);
        }
    }
    let mut sink = None;
    if cone.len() >= 8 && round_set(&cone) {
        let mut seen: HashSet<usize> = HashSet::new();
        let mut pts: Vec<P2> = Vec::new();
        for q in &cone {
            if let Some(t) = w.walls.get(q.t) {
                for &i in &t.v {
                    if seen.insert(i) {
                        let u = g(w.uvw, i);
                        pts.push([u[2], hyp(u[0] - c[0], u[1] - c[1])]);
                    }
                }
            }
        }
        let n = pts.len() as f64;
        let mw = pts.iter().fold(0.0, |a, p| a + p[0]) / n;
        let mr = pts.iter().fold(0.0, |a, p| a + p[1]) / n;
        let (mut sww, mut swr) = (0.0, 0.0);
        for p in &pts {
            sww += (p[0] - mw).powi(2);
            swr += (p[0] - mw) * (p[1] - mr);
        }
        if sww > 1e-8 {
            let b = swr / sww;
            let res = pts.iter().fold(f64::NEG_INFINITY, |a, p| js::max(a, (p[1] - mr - b * (p[0] - mw)).abs()));
            if b.abs() > js::tan(15.0 * DEG) && res <= js::max(5.0 * tol, 0.08) {
                let lo = pts.iter().fold(f64::INFINITY, |a, p| js::min(a, p[0]));
                let hi = pts.iter().fold(f64::NEG_INFINITY, |a, p| js::max(a, p[0]));
                sink = Some(Sink { lo, hi, mw, mr, b, angle: 2.0 * js::atan(b.abs()) / DEG, side: if b > 0.0 { 1 } else { -1 } });
            }
        }
    }
    HoleWalls { x: c[0], y: c[1], walls: out, sink }
}

/// `floorAt(W, x, y, r0, R, near, tol)`: the level of a flat floor inside radius R about the hole (`None` when none).
pub fn floor_at(w: &Plate, x: f64, y: f64, r0: f64, rr: f64, near: f64, tol: f64) -> Option<f64> {
    let mut ws = Vec::new();
    for t in &w.m.tris {
        if vec::dot(t.n, w.n).abs() < 0.7 {
            continue;
        }
        let all = t.v.iter().all(|&i| {
            let q = g(w.uvw, i);
            let d = hyp(q[0] - x, q[1] - y);
            d <= rr + 3.0 * tol + 0.02 && d >= r0 - 3.0 * tol - 0.02 && (q[2] - near).abs() <= js::max(6.0 * tol, 0.15)
        });
        if all {
            for &i in &t.v {
                ws.push(g(w.uvw, i)[2]);
            }
        }
    }
    if ws.is_empty() { None } else { Some(median(&ws)) }
}

/// A hole as read: kind `simple`, `cbore` or `csink`, centre, sizes, how deep and which face it opens on (`side` +1 top).
#[derive(Clone, Debug)]
pub struct Hole {
    pub kind: &'static str,
    pub x: f64,
    pub y: f64,
    pub d: f64,
    pub spread: f64,
    pub depth: f64,
    pub through: bool,
    pub side: i32,
    pub cbore_d: Option<f64>,
    pub cbore_depth: Option<f64>,
    pub csink_d: Option<f64>,
    pub csink_angle: Option<f64>,
    pub one_face: bool,
    pub d_raw: Option<f64>,
}

/// `classify(W, h, T, tol)`: one hole from its walls, or `None` when it has none.
pub fn classify(w: &Plate, h: &HoleWalls, t: f64, tol: f64) -> R<Option<Hole>> {
    let near = |a: f64, b: f64| (a - b).abs() <= js::max(4.0 * tol, 0.03);
    let mut walls = h.walls.clone();
    walls.sort_by(|a, b| (a.r - b.r).partial_cmp(&0.0).unwrap_or(core::cmp::Ordering::Equal));
    let Some(bore) = walls.first().cloned() else { return Ok(None) };
    let mut out = Hole {
        kind: "simple",
        x: h.x,
        y: h.y,
        d: 2.0 * bore.r,
        spread: bore.spread,
        depth: 0.0,
        through: false,
        side: 0,
        cbore_d: None,
        cbore_depth: None,
        csink_d: None,
        csink_angle: None,
        one_face: false,
        d_raw: None,
    };
    let mut side: Option<i32> = None;
    if let Some(s) = &h.sink {
        let sd = if s.side > 0 { 1 } else { -1 };
        side = Some(sd);
        let face = if sd > 0 { t } else { 0.0 };
        if !near(if sd > 0 { s.hi } else { s.lo }, face) {
            return no("hole_odd", json!({}));
        }
        out.kind = "csink";
        out.csink_d = Some(2.0 * s.at(face));
        out.csink_angle = Some(s.angle);
    } else if walls.len() > 1 {
        let Some(big) = walls.get(1) else { return Ok(None) };
        if walls.len() > 2 {
            return no("hole_odd", json!({}));
        }
        let sd = if near(big.hi, t) {
            1
        } else if near(big.lo, 0.0) {
            -1
        } else {
            return no("hole_inside", json!({}));
        };
        side = Some(sd);
        let nr = if sd > 0 { big.lo } else { big.hi };
        let f = floor_at(w, h.x, h.y, bore.r, big.r, nr, tol).unwrap_or(nr);
        out.kind = "cbore";
        out.cbore_d = Some(2.0 * big.r);
        out.cbore_depth = Some(if sd > 0 { t - f } else { f });
    }
    let reaches_top = near(bore.hi, t);
    let reaches_bot = near(bore.lo, 0.0);
    let sd = match side {
        Some(s) => s,
        None => {
            if reaches_top {
                1
            } else if reaches_bot {
                -1
            } else {
                return no("hole_inside", json!({}));
            }
        }
    };
    let far = if sd > 0 { reaches_bot } else { reaches_top };
    if far {
        out.through = true;
        out.depth = t;
    } else {
        out.through = false;
        let nr = if sd > 0 { bore.lo } else { bore.hi };
        let floor = floor_at(w, h.x, h.y, 0.0, bore.r, nr, tol).unwrap_or(nr);
        out.depth = if sd > 0 { t - floor } else { floor };
        if !(out.depth > 0.0 && out.depth < t) {
            return no("hole_inside", json!({}));
        }
    }
    out.side = sd;
    Ok(Some(out))
}

// ------------------------------------------------------------------------------------------------ grouping

/// `sameHole(a, b, t)`: equal holes: the same kind and sizes, opening the same side.
pub fn same_hole(a: &Hole, b: &Hole, t: f64) -> bool {
    let z = |v: Option<f64>| v.unwrap_or(0.0);
    a.kind == b.kind
        && a.side == b.side
        && a.through == b.through
        && (a.d - b.d).abs() < t
        && (z(a.cbore_d) - z(b.cbore_d)).abs() < t
        && (z(a.cbore_depth) - z(b.cbore_depth)).abs() < t
        && (z(a.csink_d) - z(b.csink_d)).abs() < t
        && (z(a.csink_angle) - z(b.csink_angle)).abs() < t
        && (a.through || (a.depth - b.depth).abs() < t)
}

/// A group of equal holes: `grid`, `row`, `circle` or `single`.
#[derive(Clone, Debug, Default)]
pub struct Group {
    pub kind: &'static str,
    pub ids: Vec<usize>,
    pub rank: f64,
    pub nx: i64,
    pub ny: i64,
    pub dx: f64,
    pub dy: f64,
    pub origin: P2,
    pub cells: Vec<[i64; 2]>,
    pub step: f64,
    pub dir: P2,
    pub cx: f64,
    pub cy: f64,
    pub r: f64,
    pub start: f64,
    pub count: usize,
    pub angle: f64,
}

/// `bestGroup(pts, tol)`: the best grid, row or bolt circle among points (plate axes).
pub fn best_group(pts: &[P2], tol: f64) -> Option<Group> {
    let n = pts.len();
    let p = |i: usize| g(pts, i);
    let near = |a: P2, b: P2| hyp(a[0] - b[0], a[1] - b[1]) <= tol;
    let find = |q: P2| -> Option<usize> { (0..n).find(|&i| near(p(i), q)) };
    let mut best: Option<Group> = None;
    let mut offer = |mut gr: Group, rank: f64| {
        if best.as_ref().is_none_or(|b| gr.ids.len() > b.ids.len() || (gr.ids.len() == b.ids.len() && rank > b.rank)) {
            gr.rank = rank;
            best = Some(gr);
        }
    };
    let steps = |k: usize| -> Vec<f64> {
        let mut s: Vec<f64> = Vec::new();
        for i in 0..n {
            for j in 0..n {
                let d = p(j)[k] - p(i)[k];
                if d > tol && (p(j)[1 - k] - p(i)[1 - k]).abs() <= tol && !s.iter().any(|x| (x - d).abs() <= tol) {
                    s.push(d);
                }
            }
        }
        s.sort_by(|a, b| (a - b).partial_cmp(&0.0).unwrap_or(core::cmp::Ordering::Equal));
        s
    };
    let (sx, sy) = (steps(0), steps(1));
    for &dx in &sx {
        for &dy in &sy {
            for o in 0..n {
                let mut cells: HashMap<(i64, i64), usize> = HashMap::new();
                for q in 0..n {
                    let i = js::i64_of(js::round((p(q)[0] - p(o)[0]) / dx));
                    let j = js::i64_of(js::round((p(q)[1] - p(o)[1]) / dy));
                    if near(p(q), [p(o)[0] + i as f64 * dx, p(o)[1] + j as f64 * dy]) {
                        cells.insert((i, j), q);
                    }
                }
                if cells.len() < 4 {
                    continue;
                }
                let mut seen: Vec<(i64, i64)> = vec![(0, 0)];
                let mut seen_set: HashSet<(i64, i64)> = HashSet::from([(0, 0)]);
                let mut queue = vec![(0i64, 0i64)];
                while let Some((i, j)) = queue.pop() {
                    for (a, b) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                        let key = (i + a, j + b);
                        if cells.contains_key(&key) && !seen_set.contains(&key) {
                            seen_set.insert(key);
                            seen.push(key);
                            queue.push(key);
                        }
                    }
                }
                let i0 = seen.iter().map(|c| c.0).min().unwrap_or(0);
                let i1 = seen.iter().map(|c| c.0).max().unwrap_or(0);
                let j0 = seen.iter().map(|c| c.1).min().unwrap_or(0);
                let j1 = seen.iter().map(|c| c.1).max().unwrap_or(0);
                let (nx, ny) = (i1 - i0 + 1, j1 - j0 + 1);
                let (nxy, ns) = ((nx * ny) as f64, seen.len() as f64);
                if nx < 2 || ny < 2 || seen.len() < 4 || nxy - ns > 0.1 * nxy + 1e-9 {
                    continue;
                }
                let ids: Vec<usize> = seen.iter().filter_map(|k| cells.get(k).copied()).collect();
                let gr = Group {
                    kind: "grid",
                    ids,
                    nx,
                    ny,
                    dx,
                    dy,
                    origin: [p(o)[0] + i0 as f64 * dx, p(o)[1] + j0 as f64 * dy],
                    cells: seen.iter().map(|&(i, j)| [i - i0, j - j0]).collect(),
                    ..Group::default()
                };
                offer(gr, 3.0 + if nxy == ns { 0.5 } else { 0.0 });
            }
        }
    }
    for a in 0..n {
        for b in 0..n {
            if a == b {
                continue;
            }
            let d = [p(b)[0] - p(a)[0], p(b)[1] - p(a)[1]];
            if find([p(a)[0] - d[0], p(a)[1] - d[1]]).is_some() {
                continue;
            }
            let mut ids = vec![a, b];
            let mut k = 2usize;
            while k < 1_000_000 {
                let Some(i) = find([p(a)[0] + k as f64 * d[0], p(a)[1] + k as f64 * d[1]]) else { break };
                ids.push(i);
                k += 1;
            }
            if ids.len() >= 3 {
                let h = hyp(d[0], d[1]);
                let gr = Group { kind: "row", ids, step: h, dir: [d[0] / h, d[1] / h], origin: p(a), ..Group::default() };
                offer(gr, 2.0 + if d[0].abs() <= tol || d[1].abs() <= tol { 0.5 } else { 0.0 });
            }
        }
    }
    let mut tried: Vec<Fit> = Vec::new();
    if n <= 80 {
        for a in 0..n {
            for b in (a + 1)..n {
                for c in (b + 1)..n {
                    let Some(f) = fit_circle(&[p(a), p(b), p(c)]) else { continue };
                    if f.r > 1e4 || tried.iter().any(|q| hyp(q.x - f.x, q.y - f.y) <= tol && (q.r - f.r).abs() <= tol) {
                        continue;
                    }
                    tried.push(f);
                    let mut on: Vec<(usize, f64)> = Vec::new();
                    for i in 0..n {
                        if (hyp(p(i)[0] - f.x, p(i)[1] - f.y) - f.r).abs() <= tol {
                            on.push((i, js::atan2(p(i)[1] - f.y, p(i)[0] - f.x)));
                        }
                    }
                    if on.len() < 3 {
                        continue;
                    }
                    on.sort_by(|x, y| (x.1 - y.1).partial_cmp(&0.0).unwrap_or(core::cmp::Ordering::Equal));
                    let m = on.len();
                    let gap = |k: usize| -> f64 {
                        let mut d = on.get((k + 1) % m).map_or(0.0, |e| e.1) - on.get(k % m).map_or(0.0, |e| e.1);
                        if d <= 0.0 {
                            d += 2.0 * core::f64::consts::PI;
                        }
                        d
                    };
                    let slack = js::max(0.3 * DEG, tol / f.r * 1.5);
                    let full = (0..m).all(|k| (gap(k) - 2.0 * core::f64::consts::PI / m as f64).abs() <= slack);
                    if full {
                        let gr = Group {
                            kind: "circle",
                            ids: on.iter().map(|q| q.0).collect(),
                            cx: f.x,
                            cy: f.y,
                            r: f.r,
                            start: on[0].1,
                            count: m,
                            angle: 360.0,
                            ..Group::default()
                        };
                        offer(gr, 1.5);
                        continue;
                    }
                    for s in 0..m {
                        let gp = gap(s);
                        if gp > core::f64::consts::PI / 2.0 + slack {
                            continue;
                        }
                        if (gap(s + m - 1) - gp).abs() <= slack {
                            continue;
                        }
                        let mut k = 1usize;
                        while k < m - 1 && (gap(s + k) - gp).abs() <= slack {
                            k += 1;
                        }
                        if k + 1 >= 4 {
                            let ids: Vec<usize> = (0..=k).map(|i| on.get((s + i) % m).map_or(0, |e| e.0)).collect();
                            let gr = Group {
                                kind: "circle",
                                ids,
                                cx: f.x,
                                cy: f.y,
                                r: f.r,
                                start: on.get(s).map_or(0.0, |e| e.1),
                                count: k + 1,
                                angle: k as f64 * gp / DEG,
                                ..Group::default()
                            };
                            offer(gr, 1.0);
                        }
                    }
                }
            }
        }
    }
    best
}

/// A group with the holes (indices into the hole list) it holds.
#[derive(Clone, Debug)]
pub struct HoleGroup {
    pub group: Group,
    pub holes: Vec<usize>,
}

/// `groupHoles(holes, tol, size)`: equal holes grouped; the sizes of one kind are made one value in `holes`.
pub fn group_holes(holes: &mut [Hole], tol: f64, size: f64) -> Vec<HoleGroup> {
    let mut groups: Vec<HoleGroup> = Vec::new();
    let mut kinds: Vec<Vec<usize>> = Vec::new();
    for h in 0..holes.len() {
        let hit = kinds.iter().position(|l| l.first().is_some_and(|&f| same_hole(&holes[f], &holes[h], size)));
        match hit {
            Some(k) => {
                if let Some(l) = kinds.get_mut(k) {
                    l.push(h);
                }
            }
            None => kinds.push(vec![h]),
        }
    }
    type Get = fn(&Hole) -> Option<f64>;
    type Set = fn(&mut Hole, f64);
    let keys: [(Get, Set); 5] = [
        (|h| Some(h.d), |h, v| h.d = v),
        (|h| h.cbore_d, |h, v| h.cbore_d = Some(v)),
        (|h| h.cbore_depth, |h, v| h.cbore_depth = Some(v)),
        (|h| h.csink_d, |h, v| h.csink_d = Some(v)),
        (|h| Some(h.depth), |h, v| h.depth = v),
    ];
    for l in &kinds {
        for (get, set) in &keys {
            let Some(first) = l.first() else { continue };
            if l.len() < 2 || get(&holes[*first]).is_none() {
                continue;
            }
            let vals: Vec<f64> = l.iter().map(|&i| get(&holes[i]).unwrap_or(0.0)).collect();
            let m = vals.iter().fold(0.0, |a, b| a + b) / vals.len() as f64;
            let v = vals.iter().skip(1).fold(vals[0], |b, &x| if (x - m).abs() < (b - m).abs() { x } else { b });
            for &i in l {
                set(&mut holes[i], v);
            }
        }
    }
    for list in &kinds {
        let mut rest = list.clone();
        while rest.len() >= 3 && rest.len() <= 400 {
            let pts: Vec<P2> = rest.iter().map(|&i| [holes[i].x, holes[i].y]).collect();
            let Some(gr) = best_group(&pts, tol) else { break };
            let members: Vec<usize> = gr.ids.iter().filter_map(|&i| rest.get(i).copied()).collect();
            rest.retain(|h| !members.contains(h));
            groups.push(HoleGroup { group: gr, holes: members });
        }
        for &h in &rest {
            groups.push(HoleGroup { group: Group { kind: "single", ..Group::default() }, holes: vec![h] });
        }
    }
    groups.sort_by_key(|g| std::cmp::Reverse(g.holes.len()));
    groups
}

// ------------------------------------------------------------------------------------------------ reading

/// A measured loop: a circle, or pieces (lines and arcs).
#[derive(Clone, Debug)]
pub struct RawLoop {
    pub outer: bool,
    pub circle: Option<Fit>,
    pub pieces: Vec<Piece>,
}
/// A face of an opened STEP file: a plane (`n`, `o`), a cylinder (`d`, `o`, `r`) or another kind.
#[derive(Clone, Copy, Debug)]
pub struct Surf {
    pub kind: SurfKind,
    pub n: V3,
    pub o: V3,
    pub d: V3,
    pub r: f64,
}
/// The kinds of exact face the reader takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SurfKind {
    Plane,
    Cylinder,
    Other,
}
/// One regularized piece of a loop: a line (`x`, `y`, `dx`, `dy`) or an arc (`x`, `y`, `r`, `ccw`), with its ends.
#[derive(Clone, Debug, Default)]
pub struct RPiece {
    pub arc: bool,
    pub x: f64,
    pub y: f64,
    pub dx: f64,
    pub dy: f64,
    pub r: f64,
    pub ccw: bool,
    pub from: P2,
    pub to: P2,
    pub pts: Vec<P2>,
    pub start: P2,
    pub end: P2,
    pub tangent_end: bool,
}
/// A regularized loop.
#[derive(Clone, Debug)]
pub struct RLoop {
    pub outer: bool,
    pub circle: Option<[f64; 3]>,
    pub pieces: Vec<RPiece>,
}
/// What `regularize` returns.
#[derive(Clone, Debug)]
pub struct Shape {
    pub loops: Vec<RLoop>,
    pub holes: Vec<Hole>,
    pub t: f64,
    pub size: [f64; 2],
    pub mid: P2,
}
/// The roundings used.
#[derive(Clone, Copy, Debug)]
pub struct Rounding {
    pub step: f64,
    pub hole: f64,
    pub angle: f64,
    pub noise: f64,
}
/// What `readPlate` returns when it is a plate.
#[derive(Clone, Debug)]
pub struct PlateRead {
    pub exact: bool,
    pub scan: bool,
    pub noise: f64,
    pub tol: f64,
    pub closed: bool,
    pub coverage: [f64; 2],
    pub n: V3,
    pub frame: vec::Frame,
    pub base: f64,
    pub theta: f64,
    pub thickness: f64,
    pub raw_thickness: f64,
    pub raw_holes: Vec<(f64, f64)>,
    pub size: [f64; 2],
    pub mid: P2,
    pub loops: Vec<RLoop>,
    pub holes: Vec<Hole>,
    pub groups: Vec<HoleGroup>,
    pub rounding: Rounding,
    pub volume: f64,
    pub mesh_volume: f64,
    pub mesh_triangles: usize,
    pub mesh_size: f64,
    pub points: Vec<V3>,
}

/// `readPlate(mesh, { surfs, triSurf })`: `exact` = the file gave its exact faces (`surfs`).
pub fn read_plate(positions: &[f64], indices: &[u32], surfs: Option<&[Surf]>) -> R<PlateRead> {
    let m = weld(positions, indices);
    if m.tris.len() < 8 {
        return no("empty", json!({}));
    }
    let Some(mut n) = main_direction(&m.tris) else { return no("empty", json!({})) };
    let exact = surfs.is_some();
    if let Some(ss) = surfs {
        if let Some(p) = ss.iter().find(|q| q.kind == SurfKind::Plane && vec::dot(q.n, n).abs() > js::cos(1.0 * DEG)) {
            n = vec::mul(p.n, js::sign(vec::dot(p.n, n)));
        }
    }
    let gap0 = js::max(0.3, m.size * 1e-3);
    let pick = |n: V3, dir: f64, gap: f64| -> R<Vec<Level>> {
        let mut l = levels(&m, n, dir, gap);
        l.sort_by(|a, b| (b.area - a.area).partial_cmp(&0.0).unwrap_or(core::cmp::Ordering::Equal));
        if l.is_empty() { no("one_face", json!({})) } else { Ok(l) }
    };
    let mut ups = pick(n, 1.0, gap0)?;
    let mut downs = pick(n, -1.0, gap0)?;
    if !exact {
        for _ in 0..2 {
            let (a, b) = (g_lv(&ups), g_lv(&downs));
            n = refine_normal(&m, n, &[&a, &b]);
            ups = pick(n, 1.0, gap0)?;
            downs = pick(n, -1.0, gap0)?;
        }
    }
    let k = (0..3).find(|&i| n[i].abs() > js::cos(0.3 * DEG));
    let key = match k {
        Some(k) => n[k],
        None => {
            if n[1].abs() > 0.1 {
                n[1]
            } else if n[2].abs() > 0.1 {
                n[2]
            } else {
                n[0]
            }
        }
    };
    if key < 0.0 {
        n = vec::mul(n, -1.0);
        core::mem::swap(&mut ups, &mut downs);
    }
    let mut residual = Vec::new();
    for f in [&ups[0], &downs[0]] {
        let ws: Vec<f64> =
            f.tris.iter().flat_map(|&t| m.tris.get(t).map_or([0usize; 3], |t| t.v)).map(|i| vec::dot(g(&m.p, i), n)).collect();
        let md = median(&ws);
        for w in &ws {
            residual.push((w - md).abs());
        }
    }
    let mut noise = 1.4826 * median(&residual);
    if noise > 0.002 {
        let clip: Vec<f64> = residual.iter().copied().filter(|r| *r <= 3.0 * noise).collect();
        noise = 1.4826 * median(&clip);
    }
    if noise < 0.002 {
        noise = 0.0;
    }
    let scan = noise > 0.0;
    if let Some(k) = k {
        if !scan || n[k].abs() > js::cos(0.1 * DEG) {
            let s = js::sign(n[k]);
            n = [0, 1, 2].map(|i| if i == k { s } else { 0.0 });
        }
    }
    let tol = if scan { js::max(0.01, 3.0 * noise) } else { 0.004 };
    let tw = if scan { js::max(0.02, 4.8 * noise) } else { 0.004 };
    let w: Vec<f64> = m.p.iter().map(|p| vec::dot(*p, n)).collect();
    let face_level = |lv: &Level| -> f64 {
        let mids: Vec<f64> =
            lv.tris.iter().map(|&t| m.tris.get(t).map_or(0.0, |t| (g(&w, t.v[0]) + g(&w, t.v[1]) + g(&w, t.v[2])) / 3.0)).collect();
        let md = median(&mids);
        if !scan {
            return md;
        }
        let (mut sum, mut n2) = (0.0, 0.0);
        for x in &w {
            if (x - md).abs() <= 3.0 * noise {
                sum += x;
                n2 += 1.0;
            }
        }
        if n2 != 0.0 { sum / n2 } else { md }
    };
    let w_top = face_level(&ups[0]);
    let w_bot = face_level(&downs[0]);
    let t = w_top - w_bot;
    if !(t > 0.0) {
        return no("not_flat", json!({}));
    }
    let mut above = 0.0;
    for x in &w {
        above = js::max(js::max(above, x - w_top), w_bot - x);
    }
    if above > js::max(tw * 1.5, 0.02) {
        let big = |list: &[Level]| list.iter().filter(|gr| gr.area > 0.15 * list[0].area).count() > 1;
        let why = if big(&ups) || big(&downs) { "steps" } else { "not_flat" };
        return no(why, json!({ "height": tidy(above, 2) }));
    }

    let f = vec::frame_for(n, vec::mul(n, w_bot));
    let u0: Vec<V3> =
        m.p.iter().map(|p| [vec::dot(vec::sub(*p, f.o), f.x), vec::dot(vec::sub(*p, f.o), f.y), vec::dot(*p, n) - w_bot]).collect();
    let on_face = |level: f64| -> Vec<usize> {
        (0..m.tris.len()).filter(|&ti| m.tris[ti].v.iter().all(|&i| (g(&u0, i)[2] - level).abs() <= tw)).collect()
    };
    let faces = [on_face(t), on_face(0.0)];
    let areas: Vec<f64> = faces.iter().map(|fc| fc.iter().fold(0.0, |a, &ti| a + m.tris[ti].area)).collect();
    struct L {
        pts: Vec<P2>,
        area: f64,
    }
    let loops_of = |tris: &[usize]| -> Vec<L> {
        let mut v: Vec<L> = rims(&m, tris)
            .iter()
            .map(|l| {
                let pts: Vec<P2> = l.iter().map(|&i| [g(&u0, i)[0], g(&u0, i)[1]]).collect();
                let area = area_of(&pts);
                L { pts, area }
            })
            .filter(|l| l.area.abs() > 1e-6)
            .collect();
        v.sort_by(|a, b| (b.area.abs() - a.area.abs()).partial_cmp(&0.0).unwrap_or(core::cmp::Ordering::Equal));
        v
    };
    let mut both = [loops_of(&faces[0]), loops_of(&faces[1])];
    if both[0].is_empty() && both[1].is_empty() {
        return no("one_face", json!({}));
    }
    let better = if areas[0] >= areas[1] * 0.999 { 0 } else { 1 };
    if both[better].is_empty() {
        return no("outline", json!({}));
    }
    let other = 1 - better;
    let mut bl = core::mem::take(&mut both[better]);
    let outer = bl.remove(0);
    let inner: Vec<L> = bl.into_iter().filter(|l| !scan || l.area.abs() > js::max(1.0, 30.0 * tol * tol)).collect();
    let circles: Vec<Option<Fit>> = inner.iter().map(|l| as_circle(&l.pts, tol)).collect();
    let outline_area = outer.area.abs();
    let open_area = inner.iter().fold(0.0, |a, l| a + l.area.abs());
    for a in &areas {
        if *a < 0.5 * (outline_area - open_area) {
            return no("half", json!({ "pct": js::round(100.0 * a / js::max(1e-9, outline_area - open_area)) }));
        }
    }

    let mut walls: Vec<Wall> = Vec::new();
    for tr in &m.tris {
        let nw = vec::dot(tr.n, n);
        let hh: Vec<f64> = tr.v.iter().map(|&i| g(&u0, i)[2]).collect();
        if nw.abs() > 0.97 || hh.iter().all(|h| (h - t).abs() <= 1.2 * tw) || hh.iter().all(|h| h.abs() <= 1.2 * tw) {
            continue;
        }
        let mid = (hh[0] + hh[1] + hh[2]) / 3.0;
        let band = js::min(2.0 * tw, 0.15 * t);
        if mid < band || mid > t - band {
            continue;
        }
        walls.push(Wall { v: tr.v, nu: vec::dot(tr.n, f.x), nv: vec::dot(tr.n, f.y), nw, src: tr.src });
    }
    let pl = Plate { m: &m, n, uvw: &u0, walls: &walls };

    let mut seeds: Vec<Seed> = Vec::new();
    let mut offer = |c: Option<Fit>, from_better: bool| {
        let Some(c) = c else { return };
        let hit = seeds.iter().position(|s| hyp(s.x - c.x, s.y - c.y) < js::max(0.3 * js::min(s.r, c.r), 4.0 * tol));
        match hit {
            None => seeds.push(Seed { x: c.x, y: c.y, r: c.r, rmax: c.r, from_better }),
            Some(ix) => {
                if let Some(s) = seeds.get_mut(ix) {
                    s.r = js::min(s.r, c.r);
                    s.rmax = js::max(s.rmax, c.r);
                }
            }
        }
    };
    for c in &circles {
        offer(*c, true);
    }
    for l in both[other].iter().skip(1) {
        offer(as_circle(&l.pts, tol), false);
    }
    let mut holes: Vec<Hole> = Vec::new();
    for (si, s) in seeds.iter().enumerate() {
        let others: Vec<f64> =
            seeds.iter().enumerate().filter(|(i, _)| *i != si).map(|(_, q)| hyp(q.x - s.x, q.y - s.y) - q.rmax).collect();
        let mut lim = js::min(s.rmax * 3.0 + 1.0, dist_to_loop(&[s.x, s.y], &outer.pts) - 2.0 * tol);
        for d in &others {
            lim = js::min(lim, d - 2.0 * tol);
        }
        let reach = js::max(s.rmax * 1.15 + 4.0 * tol + 0.05, lim);
        let h = hole_at(&pl, s, reach, tol);
        let hole = match classify(&pl, &h, t, tol)? {
            Some(x) => x,
            None => {
                if !s.from_better || (m.closed && !scan) {
                    continue;
                }
                Hole {
                    kind: "simple",
                    x: s.x,
                    y: s.y,
                    d: 2.0 * s.r,
                    spread: 0.0,
                    depth: t,
                    through: true,
                    side: 1,
                    cbore_d: None,
                    cbore_depth: None,
                    csink_d: None,
                    csink_angle: None,
                    one_face: true,
                    d_raw: None,
                }
            }
        };
        holes.push(hole);
    }
    let mut windows: Vec<&L> = Vec::new();
    for (i, l) in inner.iter().enumerate() {
        let c = circles.get(i).copied().flatten();
        if let Some(c) = c {
            if holes.iter().any(|h| hyp(h.x - c.x, h.y - c.y) < js::max(0.3 * c.r, 4.0 * tol)) {
                continue;
            }
            return no("hole_odd", json!({}));
        }
        windows.push(l);
    }

    let slack = js::max(4.0 * tol, 0.03);
    let rims_all: Vec<&Vec<P2>> = core::iter::once(&outer.pts).chain(windows.iter().map(|l| &l.pts)).collect();
    let mut lean = 0.0;
    let mut wall_pts: Vec<V3> = Vec::new();
    {
        let mut seen = HashSet::new();
        for tw_ in &walls {
            for &i in &tw_.v {
                if seen.insert(i) {
                    wall_pts.push(g(&u0, i));
                }
            }
        }
    }
    for tw_ in &walls {
        let (a, b, c) = (g(&u0, tw_.v[0]), g(&u0, tw_.v[1]), g(&u0, tw_.v[2]));
        wall_pts.push([0, 1, 2].map(|k| (a[k] + b[k] + c[k]) / 3.0));
    }
    for p in &wall_pts {
        let inside = holes.iter().any(|h| {
            hyp(p[0] - h.x, p[1] - h.y) <= js::max(js::max(h.d, h.cbore_d.unwrap_or(0.0)), h.csink_d.unwrap_or(0.0)) / 2.0 + slack
        });
        if inside {
            continue;
        }
        let mut d = f64::INFINITY;
        for l in &rims_all {
            d = js::min(d, dist_to_loop(&[p[0], p[1]], l));
            if d <= slack {
                break;
            }
        }
        if d > slack {
            lean = js::max(lean, d);
        }
    }
    if lean > js::max(slack, t * js::tan((if scan { 5.0 } else { 2.0 }) * DEG) * 0.5) {
        return no("leaning", json!({ "off": tidy(lean, 2) }));
    }

    let mut loops: Vec<RawLoop> = Vec::new();
    for (i, l) in core::iter::once(&outer).chain(windows.iter().copied()).enumerate() {
        if let Some(c) = as_circle(&l.pts, tol) {
            loops.push(RawLoop { outer: i == 0, circle: Some(c), pieces: Vec::new() });
            continue;
        }
        let pts: Vec<P2> = if l.pts.len() > 2400 {
            let step = (l.pts.len() as f64 / 2400.0).ceil() as usize;
            l.pts.iter().enumerate().filter(|(j, _)| j % step == 0).map(|(_, p)| *p).collect()
        } else {
            l.pts.clone()
        };
        let xs = pts.iter().map(|p| p[0]);
        let ys = pts.iter().map(|p| p[1]);
        let narrow = js::min(
            xs.clone().fold(f64::NEG_INFINITY, js::max) - xs.fold(f64::INFINITY, js::min),
            ys.clone().fold(f64::NEG_INFINITY, js::max) - ys.fold(f64::INFINITY, js::min),
        );
        let tl = if scan { js::min(1.5 * tol, js::max(0.7 * tol, 0.04 * narrow)) } else { tol };
        loops.push(RawLoop { outer: i == 0, circle: None, pieces: segment_loop(&pts, tl)? });
    }
    if let Some(ss) = surfs {
        snap_to_surfaces(ss, &f, n, &mut loops, &mut holes);
    }

    let (mut theta, mut longest) = (0.0, 0.0);
    for p in &loops[0].pieces {
        if p.arc {
            continue;
        }
        let l = hyp(p.to[0] - p.from[0], p.to[1] - p.from[1]);
        if l > longest {
            longest = l;
            theta = js::atan2(p.f.dy, p.f.dx);
        }
    }
    let hp = core::f64::consts::PI / 2.0;
    theta = ((theta % hp) + hp) % hp;
    if theta > core::f64::consts::PI / 4.0 {
        theta -= hp;
    }
    {
        let snapped = js::round(theta / (0.5 * DEG)) * 0.5 * DEG;
        if (theta - snapped).abs() < 0.05 * DEG {
            theta = snapped;
        }
    }

    let rounding = Rounding { step: if exact { 0.01 } else { 0.05 }, hole: 0.1, angle: 0.5, noise };
    let mut shape = regularize(&loops, &holes, theta, t, &rounding, tol, exact)?;
    let big = js::max(shape.size[0], shape.size[1]);
    let small = js::min(shape.size[0], shape.size[1]);
    if shape.t < js::max(0.3, 0.02 * big) - 1e-6 {
        return no("too_thin", json!({ "t": shape.t }));
    }
    if shape.t > small / 3.0 + 1e-6 {
        return no("too_thick", json!({ "t": shape.t, "side": tidy(small, 2) }));
    }
    let groups = group_holes(&mut shape.holes, js::max(0.06, 2.0 * tol), js::max(0.051, 2.5 * noise));
    let volume = shape_volume(&shape);
    let denom = js::max(1e-9, outline_area - open_area);
    Ok(PlateRead {
        exact,
        scan,
        noise,
        tol,
        closed: m.closed,
        coverage: [tidy(areas[0] / denom, 3), tidy(areas[1] / denom, 3)],
        n,
        frame: f,
        base: w_bot,
        theta,
        thickness: shape.t,
        raw_thickness: t,
        raw_holes: holes.iter().map(|h| (h.d, h.depth)).collect(),
        size: shape.size,
        mid: shape.mid,
        loops: shape.loops,
        holes: shape.holes,
        groups,
        rounding,
        volume,
        mesh_volume: m.volume,
        mesh_triangles: m.tris.len(),
        mesh_size: m.size,
        points: m.p,
    })
}
fn g_lv(l: &[Level]) -> Vec<usize> {
    l.first().map(|x| x.tris.clone()).unwrap_or_default()
}

/// `snapToSurfaces(surfs, F, n, loops, holes)`: a STEP file's cylinders give the true radius and centre of every arc and hole on one.
pub fn snap_to_surfaces(surfs: &[Surf], f: &vec::Frame, n: V3, loops: &mut [RawLoop], holes: &mut [Hole]) {
    let cyl: Vec<[f64; 3]> = surfs
        .iter()
        .filter(|q| q.kind == SurfKind::Cylinder && vec::dot(q.d, n).abs() > js::cos(0.1 * DEG))
        .map(|q| [vec::dot(vec::sub(q.o, f.o), f.x), vec::dot(vec::sub(q.o, f.o), f.y), q.r])
        .collect();
    let find = |x: f64, y: f64, r: f64| -> Option<[f64; 3]> {
        cyl.iter().find(|c| (c[2] - r).abs() <= js::max(0.02, 0.01 * r) && hyp(c[0] - x, c[1] - y) <= js::max(0.05, 0.01 * r)).copied()
    };
    for h in holes.iter_mut() {
        if let Some(c) = find(h.x, h.y, h.d / 2.0) {
            h.x = c[0];
            h.y = c[1];
            h.d = 2.0 * c[2];
        }
        if let Some(cd) = h.cbore_d.filter(|v| *v != 0.0) {
            if let Some(b) = find(h.x, h.y, cd / 2.0) {
                h.cbore_d = Some(2.0 * b[2]);
            }
        }
    }
    for l in loops.iter_mut() {
        for p in l.pieces.iter_mut().filter(|p| p.arc) {
            if let Some(c) = find(p.f.x, p.f.y, p.f.r) {
                p.f = Fit { x: c[0], y: c[1], r: c[2], ..p.f };
            }
        }
    }
}

/// `regularize(loops, holes, theta, T, R, tol, exact)`: the measured pieces made exact and rounded, in the plate's own axes.
pub fn regularize(loops: &[RawLoop], holes: &[Hole], theta: f64, t: f64, rr: &Rounding, tol: f64, exact: bool) -> R<Shape> {
    let (c, s) = (js::cos(theta), js::sin(theta));
    let turn = |x: f64, y: f64| -> P2 { [c * x + s * y, -s * x + c * y] };
    let to = |v: f64, step: f64| tidy6(js::round(v / step) * step);
    let mut all: Vec<P2> = Vec::new();
    let outer = &loops[0];
    if let Some(oc) = &outer.circle {
        let [x, y] = turn(oc.x, oc.y);
        all.push([x - oc.r, y - oc.r]);
        all.push([x + oc.r, y + oc.r]);
    } else {
        for p in &outer.pieces {
            for q in &p.pts {
                all.push(turn(q[0], q[1]));
            }
        }
    }
    let mut lo = [all.iter().fold(f64::INFINITY, |a, q| js::min(a, q[0])), all.iter().fold(f64::INFINITY, |a, q| js::min(a, q[1]))];
    let mut hi = [all.iter().fold(f64::NEG_INFINITY, |a, q| js::max(a, q[0])), all.iter().fold(f64::NEG_INFINITY, |a, q| js::max(a, q[1]))];
    if outer.circle.is_none() {
        for p in outer.pieces.iter().filter(|p| !p.arc) {
            let [dx, dy] = turn(p.f.dx, p.f.dy);
            let [x, y] = turn(p.f.x, p.f.y);
            let k: i32 = if dx.abs() > 0.9999 {
                1
            } else if dy.abs() > 0.9999 {
                0
            } else {
                -1
            };
            if k < 0 {
                continue;
            }
            let k = k as usize;
            let v = if k == 1 { y } else { x };
            if (v - lo[k]).abs() <= js::max(3.0 * tol, 0.01) {
                lo[k] = v;
            }
            if (v - hi[k]).abs() <= js::max(3.0 * tol, 0.01) {
                hi[k] = v;
            }
        }
    }
    let size = [to(hi[0] - lo[0], rr.step), to(hi[1] - lo[1], rr.step)];
    let mut mid = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0];
    if exact || rr.noise == 0.0 {
        mid = mid.map(|v| {
            let r = to(v, 0.01);
            if (r - v).abs() < 0.003 { r } else { v }
        });
    }
    let local = |x: f64, y: f64| -> P2 {
        let [a, b] = turn(x, y);
        [a - mid[0], b - mid[1]]
    };
    let off = |v: f64, k: usize| tidy6(to(v + size[k] / 2.0, rr.step) - size[k] / 2.0);
    let mut out: Vec<RLoop> = Vec::new();
    for l in loops {
        if let Some(lc) = &l.circle {
            let [x, y] = local(lc.x, lc.y);
            out.push(RLoop { outer: l.outer, circle: Some([off(x, 0), off(y, 1), to(2.0 * lc.r, rr.step) / 2.0]), pieces: Vec::new() });
            continue;
        }
        let mut pieces: Vec<RPiece> = Vec::new();
        for p in &l.pieces {
            let from = local(p.from[0], p.from[1]);
            let end = local(p.to[0], p.to[1]);
            if !p.arc {
                let [mut dx, mut dy] = turn(p.f.dx, p.f.dy);
                let a = to(js::atan2(dy, dx) / DEG, rr.angle) * DEG;
                dx = tidy(js::cos(a), 12);
                dy = tidy(js::sin(a), 12);
                let [mut x, mut y] = local(p.f.x, p.f.y);
                if dy == 0.0 {
                    y = off(y, 1);
                } else if dx == 0.0 {
                    x = off(x, 0);
                } else {
                    let h = x * -dy + y * dx;
                    let r = to(h, rr.step);
                    x += (r - h) * -dy;
                    y += (r - h) * dx;
                }
                pieces.push(RPiece { arc: false, x, y, dx, dy, from, to: end, ..RPiece::default() });
            } else {
                let [x, y] = local(p.f.x, p.f.y);
                pieces.push(RPiece {
                    arc: true,
                    x,
                    y,
                    r: p.f.r,
                    ccw: p.f.sweep > 0.0,
                    from,
                    to: end,
                    pts: p.pts.iter().map(|q| local(q[0], q[1])).collect(),
                    ..RPiece::default()
                });
            }
        }
        let np = pieces.len();
        if rr.noise != 0.0 {
            for i in 0..np {
                if !pieces[i].arc {
                    continue;
                }
                let (lp, mp) = (pieces[(i + np - 1) % np].clone(), pieces[(i + 1) % np].clone());
                if lp.arc || mp.arc || (lp.dx * mp.dy - lp.dy * mp.dx).abs() < 0.2 {
                    continue;
                }
                let a = pieces[i].clone();
                let center_for = |r: f64| -> P2 {
                    let off1 = |ln: &RPiece| {
                        let h = (a.x - ln.x) * -ln.dy + (a.y - ln.y) * ln.dx;
                        let s0 = js::sign(h);
                        let sg = if s0 == 0.0 || s0.is_nan() { 1.0 } else { s0 };
                        (-ln.dy * sg, ln.dx * sg, (ln.x * -ln.dy + ln.y * ln.dx) * sg + r)
                    };
                    let (pnx, pny, pc) = off1(&lp);
                    let (qnx, qny, qc) = off1(&mp);
                    let det = pnx * qny - pny * qnx;
                    [(pc * qny - pny * qc) / det, (pnx * qc - pc * qnx) / det]
                };
                let miss = |r: f64| -> f64 {
                    let [cx, cy] = center_for(r);
                    a.pts.iter().fold(0.0, |t, q| t + (hyp(q[0] - cx, q[1] - cy) - r).powi(2))
                };
                let (mut lo2, mut hi2) = (a.r * 0.6, a.r * 1.6);
                for _ in 0..50 {
                    let u = lo2 + (hi2 - lo2) / 3.0;
                    let v = hi2 - (hi2 - lo2) / 3.0;
                    if miss(u) < miss(v) { hi2 = v } else { lo2 = u }
                }
                let r = (lo2 + hi2) / 2.0;
                if js::sqrt(miss(r) / a.pts.len() as f64) <= 2.0 * tol {
                    let [cx, cy] = center_for(r);
                    pieces[i].r = r;
                    pieces[i].x = cx;
                    pieces[i].y = cy;
                }
            }
        }
        for p in pieces.iter_mut().filter(|p| p.arc) {
            p.r = to(p.r, rr.step);
            p.pts.clear();
        }
        let arcs: Vec<usize> = (0..np).filter(|&i| pieces[i].arc).collect();
        for &ai in &arcs {
            let ar = pieces[ai].r;
            let lim = js::max(js::max(0.051, 2.0 * tol), if rr.noise != 0.0 { 0.04 * ar } else { 0.0 });
            let grp: Vec<usize> = arcs.iter().copied().filter(|&bi| (pieces[bi].r - ar).abs() <= lim).collect();
            let r = to(grp.iter().fold(0.0, |t, &bi| t + pieces[bi].r) / grp.len() as f64, rr.step);
            for &bi in &grp {
                pieces[bi].r = r;
            }
        }
        out.push(RLoop { outer: l.outer, circle: None, pieces: join(pieces, tol)? });
    }
    let mut hs: Vec<Hole> = Vec::new();
    for h in holes {
        let [x, y] = local(h.x, h.y);
        let mut o = h.clone();
        o.x = off(x, 0);
        o.y = off(y, 1);
        o.d = to(h.d, rr.hole);
        o.d_raw = Some(h.d);
        if let Some(cd) = h.cbore_d.filter(|v| *v != 0.0) {
            o.cbore_d = Some(to(cd, rr.hole));
            o.cbore_depth = Some(to(h.cbore_depth.unwrap_or(f64::NAN), rr.step));
        }
        if let Some(sd) = h.csink_d.filter(|v| *v != 0.0) {
            o.csink_d = Some(to(sd, rr.hole));
            let ang = h.csink_angle.unwrap_or(f64::NAN);
            let Some(a) = [90.0, 82.0].into_iter().find(|v| (v - ang).abs() <= 3.0) else {
                return no("sink_angle", json!({ "angle": to(ang, rr.angle) }));
            };
            o.csink_angle = Some(a);
        }
        hs.push(o);
    }
    let tr = to(t, rr.step);
    for h in &mut hs {
        h.depth = if h.through { tr } else { to(h.depth, rr.step) };
    }
    Ok(Shape { loops: out, holes: hs, t: tr, size, mid })
}

/// `join(pieces, tol)`: neighbouring pieces meet: the corner is where the fitted shapes cross, or where they touch when tangent.
pub fn join(mut pieces: Vec<RPiece>, tol: f64) -> R<Vec<RPiece>> {
    let n = pieces.len();
    if n < 2 {
        return no("outline", json!({}));
    }
    let slack = |r: f64| js::max(js::max(6.0 * tol, 0.03), 0.02 * r);
    for i in 0..n {
        if !pieces[i].arc {
            continue;
        }
        let ls: Vec<RPiece> = [(i + n - 1) % n, (i + 1) % n].iter().map(|&k| pieces[k].clone()).filter(|p| !p.arc).collect();
        let a = &mut pieces[i];
        let tan: Vec<&RPiece> =
            ls.iter().filter(|l| (((a.x - l.x) * -l.dy + (a.y - l.y) * l.dx).abs() - a.r).abs() <= slack(a.r)).collect();
        for l in tan {
            let h = (a.x - l.x) * -l.dy + (a.y - l.y) * l.dx;
            let want = js::sign(h) * a.r;
            a.x += (want - h) * -l.dy;
            a.y += (want - h) * l.dx;
        }
    }
    for i in 0..n {
        if !pieces[i].arc {
            continue;
        }
        let (l, m) = (pieces[(i + n - 1) % n].clone(), pieces[(i + 1) % n].clone());
        if l.arc || m.arc || (l.dx * m.dy - l.dy * m.dx).abs() > 1e-6 {
            continue;
        }
        let a = &mut pieces[i];
        let h = (m.x - l.x) * -l.dy + (m.y - l.y) * l.dx;
        if (h.abs() / 2.0 - a.r).abs() > slack(a.r) {
            continue;
        }
        a.r = tidy6(h.abs() / 2.0);
        let cur = (a.x - l.x) * -l.dy + (a.y - l.y) * l.dx;
        a.x += (h / 2.0 - cur) * -l.dy;
        a.y += (h / 2.0 - cur) * l.dx;
    }
    let nearest = |list: [P2; 2], p: P2| -> P2 {
        let mut b = list[0];
        if hyp(list[1][0] - p[0], list[1][1] - p[1]) < hyp(b[0] - p[0], b[1] - p[1]) {
            b = list[1];
        }
        b
    };
    for i in 0..n {
        let j = (i + 1) % n;
        let (a, b) = (pieces[i].clone(), pieces[j].clone());
        let mid = [(a.to[0] + b.from[0]) / 2.0, (a.to[1] + b.from[1]) / 2.0];
        let (p, tangent): (P2, bool);
        if !a.arc && !b.arc {
            let d = a.dx * b.dy - a.dy * b.dx;
            if d.abs() < 1e-3 {
                return no("outline", json!({}));
            }
            let tt = ((b.x - a.x) * b.dy - (b.y - a.y) * b.dx) / d;
            p = [a.x + tt * a.dx, a.y + tt * a.dy];
            tangent = false;
        } else if !a.arc || !b.arc {
            let (l, cc) = if !a.arc { (&a, &b) } else { (&b, &a) };
            let t0 = (cc.x - l.x) * l.dx + (cc.y - l.y) * l.dy;
            let foot = [l.x + t0 * l.dx, l.y + t0 * l.dy];
            let h = hyp(cc.x - foot[0], cc.y - foot[1]);
            let near = hyp(foot[0] - mid[0], foot[1] - mid[1]) <= js::max(12.0 * tol, 0.35 * cc.r);
            if near && (h - cc.r).abs() <= slack(cc.r) {
                p = foot;
                tangent = true;
            } else if h < cc.r {
                let d = js::sqrt(cc.r * cc.r - h * h);
                p = nearest([[foot[0] + d * l.dx, foot[1] + d * l.dy], [foot[0] - d * l.dx, foot[1] - d * l.dy]], mid);
                tangent = false;
            } else {
                p = mid;
                tangent = false;
            }
        } else {
            let (dx, dy) = (b.x - a.x, b.y - a.y);
            let d = hyp(dx, dy);
            if d < 1e-9 {
                return no("outline", json!({}));
            }
            let x = (a.r * a.r - b.r * b.r + d * d) / (2.0 * d);
            let h = js::sqrt(js::max(0.0, a.r * a.r - x * x));
            let f = [a.x + x * dx / d, a.y + x * dy / d];
            p = nearest([[f[0] - h * dy / d, f[1] + h * dx / d], [f[0] + h * dy / d, f[1] - h * dx / d]], mid);
            tangent = h < js::sqrt(2.0 * a.r * js::max(tol, 0.01));
        }
        let q = [tidy6(p[0]), tidy6(p[1])];
        pieces[i].end = q;
        pieces[j].start = q;
        pieces[i].tangent_end = tangent;
    }
    Ok(pieces)
}

/// `shapeVolume(S)`: the volume the features will have.
pub fn shape_volume(s: &Shape) -> f64 {
    let loop_area = |l: &RLoop| -> f64 {
        if let Some(c) = &l.circle {
            return core::f64::consts::PI * c[2].powi(2);
        }
        let mut a = 0.0;
        for p in &l.pieces {
            a += (p.start[0] * p.end[1] - p.end[0] * p.start[1]) / 2.0;
            if p.arc {
                let mut th = js::atan2(p.end[1] - p.y, p.end[0] - p.x) - js::atan2(p.start[1] - p.y, p.start[0] - p.x);
                while p.ccw && th <= 0.0 {
                    th += 2.0 * core::f64::consts::PI;
                }
                while !p.ccw && th >= 0.0 {
                    th -= 2.0 * core::f64::consts::PI;
                }
                a += p.r * p.r / 2.0 * (th - js::sin(th));
            }
        }
        a.abs()
    };
    let mut v = s.loops.first().map_or(0.0, loop_area) * s.t;
    for l in s.loops.iter().skip(1) {
        v -= loop_area(l) * s.t;
    }
    for h in &s.holes {
        let r = h.d / 2.0;
        v -= core::f64::consts::PI * r * r * h.depth;
        if h.kind == "cbore" {
            v -= core::f64::consts::PI * ((h.cbore_d.unwrap_or(0.0) / 2.0).powi(2) - r * r) * h.cbore_depth.unwrap_or(0.0);
        }
        if h.kind == "csink" {
            let rr = h.csink_d.unwrap_or(0.0) / 2.0;
            let hc = (rr - r) / js::tan(h.csink_angle.unwrap_or(0.0) * DEG / 2.0);
            v -= core::f64::consts::PI * hc / 3.0 * (rr * rr + rr * r + r * r) - core::f64::consts::PI * r * r * hc;
        }
    }
    v
}

// ------------------------------------------------------------------------------------------------ as JSON

impl Fit {
    /// The circle `{ x, y, r, max, rms }` (and `sweep` for an arc) or line `{ x, y, dx, dy, max, rms }` as JS holds it.
    pub fn to_json(&self, arc: bool, circle: bool) -> Value {
        let mut o = json!({ "x": self.x, "y": self.y, "max": self.max, "rms": self.rms });
        if let Some(m) = o.as_object_mut() {
            if arc || circle {
                m.insert("r".into(), json!(self.r));
            } else {
                m.insert("dx".into(), json!(self.dx));
                m.insert("dy".into(), json!(self.dy));
            }
            if arc {
                m.insert("sweep".into(), json!(self.sweep));
            }
        }
        o
    }
}
impl Hole {
    /// The hole as the JS object holds it.
    pub fn to_json(&self) -> Value {
        let mut o = json!({ "x": self.x, "y": self.y, "d": self.d, "spread": self.spread, "kind": self.kind });
        if let Some(m) = o.as_object_mut() {
            if let (Some(a), Some(b)) = (self.cbore_d, self.cbore_depth) {
                m.insert("cboreD".into(), json!(a));
                m.insert("cboreDepth".into(), json!(b));
            }
            if let (Some(a), Some(b)) = (self.csink_d, self.csink_angle) {
                m.insert("csinkD".into(), json!(a));
                m.insert("csinkAngle".into(), json!(b));
            }
            m.insert("through".into(), json!(self.through));
            m.insert("depth".into(), json!(self.depth));
            m.insert("side".into(), json!(self.side));
            if self.one_face {
                m.insert("oneFace".into(), json!(true));
            }
            if let Some(r) = self.d_raw {
                m.insert("dRaw".into(), json!(r));
            }
        }
        o
    }
}
impl Group {
    /// The group as the JS object holds it, with `holes` as indices.
    pub fn to_json(&self, holes: &[usize]) -> Value {
        let mut o = json!({ "type": self.kind, "holes": holes });
        if let Some(m) = o.as_object_mut() {
            match self.kind {
                "grid" => {
                    m.insert("ids".into(), json!(self.ids));
                    m.insert("nx".into(), json!(self.nx));
                    m.insert("ny".into(), json!(self.ny));
                    m.insert("dx".into(), json!(self.dx));
                    m.insert("dy".into(), json!(self.dy));
                    m.insert("origin".into(), json!(self.origin));
                    m.insert("cells".into(), json!(self.cells));
                    m.insert("rank".into(), json!(self.rank));
                }
                "row" => {
                    m.insert("ids".into(), json!(self.ids));
                    m.insert("step".into(), json!(self.step));
                    m.insert("dir".into(), json!(self.dir));
                    m.insert("origin".into(), json!(self.origin));
                    m.insert("rank".into(), json!(self.rank));
                }
                "circle" => {
                    m.insert("ids".into(), json!(self.ids));
                    m.insert("cx".into(), json!(self.cx));
                    m.insert("cy".into(), json!(self.cy));
                    m.insert("r".into(), json!(self.r));
                    m.insert("start".into(), json!(self.start));
                    m.insert("count".into(), json!(self.count));
                    m.insert("angle".into(), json!(self.angle));
                    m.insert("rank".into(), json!(self.rank));
                }
                _ => {}
            }
        }
        o
    }
}
impl RLoop {
    /// The loop as the JS object holds it.
    pub fn to_json(&self) -> Value {
        if let Some(c) = &self.circle {
            return json!({ "outer": self.outer, "circle": { "x": c[0], "y": c[1], "r": c[2] } });
        }
        let pieces: Vec<Value> = self
            .pieces
            .iter()
            .map(|p| {
                if p.arc {
                    json!({ "type": "arc", "x": p.x, "y": p.y, "r": p.r, "ccw": p.ccw, "start": p.start, "end": p.end, "tangentEnd": p.tangent_end })
                } else {
                    json!({ "type": "line", "x": p.x, "y": p.y, "dx": p.dx, "dy": p.dy, "start": p.start, "end": p.end, "tangentEnd": p.tangent_end })
                }
            })
            .collect();
        json!({ "outer": self.outer, "pieces": pieces })
    }
}
impl PlateRead {
    /// The read as the JS object holds it (`points` as their count).
    pub fn to_json(&self) -> Value {
        json!({
            "ok": true, "exact": self.exact, "scan": self.scan, "noise": self.noise, "tol": self.tol, "closed": self.closed,
            "coverage": self.coverage, "n": self.n, "frame": self.frame.to_json(), "base": self.base, "theta": self.theta,
            "thickness": self.thickness,
            "raw": { "thickness": self.raw_thickness, "holes": self.raw_holes.iter().map(|(d, dp)| json!({ "d": d, "depth": dp })).collect::<Vec<_>>() },
            "size": self.size, "mid": self.mid,
            "loops": self.loops.iter().map(RLoop::to_json).collect::<Vec<_>>(),
            "holes": self.holes.iter().map(Hole::to_json).collect::<Vec<_>>(),
            "groups": self.groups.iter().map(|g| g.group.to_json(&g.holes)).collect::<Vec<_>>(),
            "rounding": { "step": self.rounding.step, "hole": self.rounding.hole, "angle": self.rounding.angle, "noise": self.rounding.noise },
            "volume": self.volume, "meshVolume": self.mesh_volume,
            "mesh": { "triangles": self.mesh_triangles, "size": self.mesh_size }, "points": self.points.len(),
        })
    }
}
impl NotPlate {
    /// `{ ok: false, why, vars }`.
    pub fn to_json(&self) -> Value {
        json!({ "ok": false, "why": self.why, "vars": self.vars })
    }
}
