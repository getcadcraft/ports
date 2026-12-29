//! textrecover.js (CadCraft 0.17.0, TXTRECOVER, MW.868): lettering that was broken into loose lines, arcs, polylines and splines,
//! read back as text. No model: shapes are compared with reference letters ([`Ref`]). Objects that touch are one component; an
//! estimate of the letter height leaves long lines out; components close to each other are a line of text; its angle is the one at
//! which the letters read best; along the line a dynamic program groups neighbouring components into letters.
//!
//! `recognizeSteps` is a generator in the JavaScript (it yields between pieces of work so the page stays alive); here
//! [`recognize_steps`] calls the `tick` it is given at each of those points. Objects are shared with `Rc` (the JavaScript compares
//! them by identity).

use std::collections::HashSet;
use std::rc::Rc;

use cc_cad::js;

use crate::jsmath::JsMath;

pub const MAX_OBJECTS: usize = 4000;
pub const MAX_DIST: f64 = 0.055;
const GRID: usize = 48;
const PAD: f64 = 0.1;
const CELL: f64 = (1.0 + 2.0 * PAD) / (GRID as f64 - 1.0);
const SURE: f64 = 0.022;
const PI: f64 = std::f64::consts::PI;

pub type P = [f64; 2];
pub type Path = Vec<P>;

fn gv(v: &[f64], i: usize) -> f64 {
    v.get(i).copied().unwrap_or(f64::NAN)
}
fn hyp(a: f64, b: f64) -> f64 {
    js::hypot(a, b)
}
fn pt(p: &P, k: usize) -> f64 {
    p.get(k).copied().unwrap_or(f64::NAN)
}
/// A sort comparator that returns a number (NaN and 0: equal).
fn by(d: f64) -> std::cmp::Ordering {
    if d < 0.0 {
        std::cmp::Ordering::Less
    } else if d > 0.0 {
        std::cmp::Ordering::Greater
    } else {
        std::cmp::Ordering::Equal
    }
}

/// A bounding box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BBox {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
    pub w: f64,
    pub h: f64,
}

pub fn bbox_of(paths: &[Path]) -> BBox {
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for p in paths {
        for q in p {
            let (x, y) = (pt(q, 0), pt(q, 1));
            if x < x0 {
                x0 = x;
            }
            if x > x1 {
                x1 = x;
            }
            if y < y0 {
                y0 = y;
            }
            if y > y1 {
                y1 = y;
            }
        }
    }
    BBox { x0, y0, x1, y1, w: x1 - x0, h: y1 - y0 }
}
pub fn ink_of(paths: &[Path]) -> f64 {
    let mut n = 0.0;
    for p in paths {
        for w in p.windows(2) {
            if let [a, b] = w {
                n += hyp(pt(b, 0) - pt(a, 0), pt(b, 1) - pt(a, 1));
            }
        }
    }
    n
}
/// About `n` points spread evenly along the paths (every path keeps at least its ends).
pub fn resample(paths: &[Path], n: f64) -> Vec<P> {
    let step = js::max(ink_of(paths) / n, 1e-12);
    let mut out: Vec<P> = Vec::new();
    for p in paths {
        if p.len() == 1 {
            out.extend(p.iter().copied());
            continue;
        }
        for w in p.windows(2) {
            let (Some(a), Some(b)) = (w.first(), w.get(1)) else { continue };
            let (ax, ay, bx, by_) = (pt(a, 0), pt(a, 1), pt(b, 0), pt(b, 1));
            let m = js::max(1.0, (hyp(bx - ax, by_ - ay) / step).ceil());
            let mut k = 0.0;
            while k < m {
                out.push([ax + (bx - ax) * k / m, ay + (by_ - ay) * k / m]);
                k += 1.0;
            }
        }
        if let Some(l) = p.last() {
            out.push(*l);
        }
    }
    out
}
/// Points about the middle of their box, the larger side 1.
pub fn normalize(pts: &[P], b: &BBox) -> Vec<f64> {
    let s = 1.0 / js::max(js::max(b.w, b.h), 1e-12);
    let (mx, my) = ((b.x0 + b.x1) / 2.0, (b.y0 + b.y1) / 2.0);
    let mut out = Vec::with_capacity(pts.len() * 2);
    for p in pts {
        out.push((pt(p, 0) - mx) * s);
        out.push((pt(p, 1) - my) * s);
    }
    out
}
/// The distance to the nearest point, on a grid over the normalized square.
pub fn distance_grid(q: &[f64]) -> Vec<f64> {
    let n = GRID * GRID;
    let mut g = vec![1e9; n];
    let mut nx = vec![0.0; n];
    let mut ny = vec![0.0; n];
    let at = |i: usize| -0.5 - PAD + i as f64 * CELL;
    let put = |g: &mut Vec<f64>, nx: &mut Vec<f64>, ny: &mut Vec<f64>, c: usize, x: f64, y: f64, i: usize, j: usize| {
        let d = hyp(at(i) - x, at(j) - y);
        if d < gv(g, c) {
            if let Some(s) = g.get_mut(c) {
                *s = d;
            }
            if let Some(s) = nx.get_mut(c) {
                *s = x;
            }
            if let Some(s) = ny.get_mut(c) {
                *s = y;
            }
        }
    };
    let clamp = |v: f64| -> usize { js::max(0.0, js::min(GRID as f64 - 1.0, js::round((v + 0.5 + PAD) / CELL))) as usize };
    for k in (0..q.len()).step_by(2) {
        let (x, y) = (gv(q, k), gv(q, k + 1));
        let (i, j) = (clamp(x), clamp(y));
        put(&mut g, &mut nx, &mut ny, j * GRID + i, x, y, i, j);
    }
    // two sweeps carry each cell's nearest point to its neighbours
    let take = |g: &mut Vec<f64>, nx: &mut Vec<f64>, ny: &mut Vec<f64>, i: usize, j: usize, a: i64, b: i64| {
        let m = GRID as i64;
        if a < 0 || b < 0 || a >= m || b >= m {
            return;
        }
        let s = (b as usize) * GRID + a as usize;
        if gv(g, s) < 1e9 {
            let (x, y) = (gv(nx, s), gv(ny, s));
            put(g, nx, ny, j * GRID + i, x, y, i, j);
        }
    };
    let m = GRID as i64;
    for j in 0..m {
        for i in 0..m {
            take(&mut g, &mut nx, &mut ny, i as usize, j as usize, i - 1, j);
            take(&mut g, &mut nx, &mut ny, i as usize, j as usize, i - 1, j - 1);
            take(&mut g, &mut nx, &mut ny, i as usize, j as usize, i, j - 1);
            take(&mut g, &mut nx, &mut ny, i as usize, j as usize, i + 1, j - 1);
        }
        for i in (0..m).rev() {
            take(&mut g, &mut nx, &mut ny, i as usize, j as usize, i + 1, j);
        }
    }
    for j in (0..m).rev() {
        for i in (0..m).rev() {
            take(&mut g, &mut nx, &mut ny, i as usize, j as usize, i + 1, j);
            take(&mut g, &mut nx, &mut ny, i as usize, j as usize, i + 1, j + 1);
            take(&mut g, &mut nx, &mut ny, i as usize, j as usize, i, j + 1);
            take(&mut g, &mut nx, &mut ny, i as usize, j as usize, i - 1, j + 1);
        }
        for i in 0..m {
            take(&mut g, &mut nx, &mut ny, i as usize, j as usize, i - 1, j);
        }
    }
    g
}
fn sample(g: &[f64], x: f64, y: f64) -> f64 {
    let top = GRID as f64 - 1.000001;
    let mut u = (x + 0.5 + PAD) / CELL;
    let mut v = (y + 0.5 + PAD) / CELL;
    u = if u < 0.0 {
        0.0
    } else if u > top {
        top
    } else {
        u
    };
    v = if v < 0.0 {
        0.0
    } else if v > top {
        top
    } else {
        v
    };
    let (i, j) = (u as usize, v as usize);
    let (a, b) = (u - i as f64, v - j as f64);
    let k = j * GRID + i;
    (gv(g, k) * (1.0 - a) + gv(g, k + 1) * a) * (1.0 - b) + (gv(g, k + GRID) * (1.0 - a) + gv(g, k + GRID + 1) * a) * b
}
/// Mean and near-worst distance of the points q to the drawing behind grid g (None: over the limit).
pub fn reach(q: &[f64], g: &[f64], limit: f64) -> Option<(f64, f64)> {
    let mut sum = 0.0;
    let mut far = [0.0f64; 3];
    let n = q.len() as f64 / 2.0;
    for k in (0..q.len()).step_by(2) {
        let d = sample(g, gv(q, k), gv(q, k + 1));
        sum += d;
        if sum > limit * n {
            return None;
        }
        if d > far[2] {
            if d > far[0] {
                far[2] = far[1];
                far[1] = far[0];
                far[0] = d;
            } else if d > far[1] {
                far[2] = far[1];
                far[1] = d;
            } else {
                far[2] = d;
            }
        }
    }
    Some((sum / n, far[2]))
}
/// How different two normalized drawings are (0 = the same), or None when clearly different.
pub fn difference(aq: &[f64], ag: &[f64], bq: &[f64], bg: &[f64], limit: f64) -> Option<f64> {
    let ab = reach(aq, bg, limit)?;
    let ba = reach(bq, ag, limit)?;
    let mean = (ab.0 + ba.0) / 2.0;
    let far = js::max(ab.1, ba.1);
    let d = 0.65 * mean + 0.35 * far / 2.5;
    (d <= limit).then_some(d)
}

/// A shape that a plain line, box or ring would make too: on its own it is not taken for lettering.
pub fn is_plain(paths: &[Path], b: &BBox) -> bool {
    let size = js::max(js::max(b.w, b.h), 1e-12);
    let tol = 0.04 * size;
    let q = resample(paths, 64.0);
    if js::min(b.w, b.h) < 0.08 * size {
        return true;
    }
    let on_box = q.iter().all(|p| js::min(js::min(pt(p, 0) - b.x0, b.x1 - pt(p, 0)), js::min(pt(p, 1) - b.y0, b.y1 - pt(p, 1))) < tol);
    if on_box {
        let mids = [[(b.x0 + b.x1) / 2.0, b.y0], [(b.x0 + b.x1) / 2.0, b.y1], [b.x0, (b.y0 + b.y1) / 2.0], [b.x1, (b.y0 + b.y1) / 2.0]];
        if mids.iter().all(|m| q.iter().any(|p| hyp(pt(p, 0) - m[0], pt(p, 1) - m[1]) < 3.0 * tol)) {
            return true;
        }
    }
    let (mx, my) = ((b.x0 + b.x1) / 2.0, (b.y0 + b.y1) / 2.0);
    let nz = |v: f64| if v == 0.0 || v.is_nan() { 1.0 } else { v };
    q.iter().all(|p| (hyp((pt(p, 0) - mx) / nz(b.w / 2.0), (pt(p, 1) - my) / nz(b.h / 2.0)) - 1.0).abs() < 0.07)
}
/// One straight stroke at any angle.
pub fn is_straight(paths: &[Path]) -> bool {
    let q: Vec<P> = paths.iter().flatten().copied().collect();
    let Some(first) = q.first().copied() else { return false };
    let mut a = first;
    let mut far = 0.0;
    for p in &q {
        let d = hyp(pt(p, 0) - pt(&first, 0), pt(p, 1) - pt(&first, 1));
        if d > far {
            far = d;
            a = *p;
        }
    }
    let mut b = a;
    far = 0.0;
    for p in &q {
        let d = hyp(pt(p, 0) - pt(&a, 0), pt(p, 1) - pt(&a, 1));
        if d > far {
            far = d;
            b = *p;
        }
    }
    far > 0.0
        && q.iter().all(|p| {
            ((pt(p, 0) - pt(&a, 0)) * (pt(&b, 1) - pt(&a, 1)) - (pt(p, 1) - pt(&a, 1)) * (pt(&b, 0) - pt(&a, 0))).abs() <= 0.02 * far * far
        })
}

pub fn aspect_of(b: &BBox) -> f64 {
    ((b.w + 0.06 * js::max(b.w, b.h)) / (b.h + 0.06 * js::max(b.w, b.h))).ln()
}

/// A reference letter: its shape in cap-height units, baseline 0.
#[derive(Clone, Debug)]
pub struct Ref {
    pub ch: String,
    pub src: String,
    pub rank: f64,
    pub q: Vec<f64>,
    pub g: Vec<f64>,
    pub x0: f64,
    pub x1: f64,
    pub y0: f64,
    pub y1: f64,
    pub w: f64,
    pub h: f64,
    pub aspect: f64,
    pub adv: f64,
    pub plain: bool,
}
/// `makeRef(ch, paths, { src, adv, rank })`: a reference letter from its paths (None when there is nothing drawn).
pub fn make_ref(ch: &str, paths: &[Path], src: &str, adv: Option<f64>, rank: f64) -> Option<Ref> {
    let clean: Vec<Path> = paths.iter().filter(|p| !p.is_empty()).cloned().collect();
    if clean.is_empty() {
        return None;
    }
    let b = bbox_of(&clean);
    if !(js::max(b.w, b.h) > 1e-6) || !(ink_of(&clean) > 1e-6) {
        return None;
    }
    let q = normalize(&resample(&clean, 110.0), &b);
    let g = distance_grid(&q);
    Some(Ref {
        ch: ch.to_string(),
        src: src.to_string(),
        rank,
        q,
        g,
        x0: b.x0,
        x1: b.x1,
        y0: b.y0,
        y1: b.y1,
        w: b.w,
        h: b.h,
        aspect: aspect_of(&b),
        adv: adv.filter(|a| !a.is_nan()).unwrap_or(b.x1 + js::max(b.x0, 0.0)),
        plain: is_plain(&clean, &b),
    })
}

// ---- components: objects that touch ----

/// One drawing object as the engine holds it.
#[derive(Debug)]
pub struct Obj {
    pub id: i64,
    pub paths: Vec<Path>,
    pub bx: BBox,
    pub segs: Vec<[f64; 4]>,
    pub ink: f64,
}
/// A component: objects that touch (or a group of them), their paths and box.
#[derive(Clone, Debug)]
pub struct Comp {
    pub objs: Vec<Rc<Obj>>,
    pub paths: Vec<Path>,
    pub bx: BBox,
}

pub fn segs_of(paths: &[Path]) -> Vec<[f64; 4]> {
    let mut s = Vec::new();
    for p in paths {
        if p.len() == 1
            && let Some(a) = p.first()
        {
            s.push([pt(a, 0), pt(a, 1), pt(a, 0), pt(a, 1)]);
        }
        for w in p.windows(2) {
            if let [a, b] = w {
                s.push([pt(a, 0), pt(a, 1), pt(b, 0), pt(b, 1)]);
            }
        }
    }
    s
}
pub fn point_seg(px: f64, py: f64, s: &[f64; 4]) -> f64 {
    let (dx, dy) = (s[2] - s[0], s[3] - s[1]);
    let l = dx * dx + dy * dy;
    let t = if l > 0.0 { js::max(0.0, js::min(1.0, ((px - s[0]) * dx + (py - s[1]) * dy) / l)) } else { 0.0 };
    hyp(px - s[0] - t * dx, py - s[1] - t * dy)
}
fn sign(x: f64) -> f64 {
    if x.is_nan() || x == 0.0 {
        x
    } else if x > 0.0 {
        1.0
    } else {
        -1.0
    }
}
fn side(ax: f64, ay: f64, bx: f64, by_: f64, px: f64, py: f64) -> f64 {
    sign((bx - ax) * (py - ay) - (by_ - ay) * (px - ax))
}
pub fn touches(a: &[[f64; 4]], b: &[[f64; 4]], tol: f64) -> bool {
    for s in a {
        for u in b {
            if js::min(s[0], s[2]) - tol > js::max(u[0], u[2])
                || js::min(u[0], u[2]) - tol > js::max(s[0], s[2])
                || js::min(s[1], s[3]) - tol > js::max(u[1], u[3])
                || js::min(u[1], u[3]) - tol > js::max(s[1], s[3])
            {
                continue;
            }
            if side(s[0], s[1], s[2], s[3], u[0], u[1]) * side(s[0], s[1], s[2], s[3], u[2], u[3]) < 0.0
                && side(u[0], u[1], u[2], u[3], s[0], s[1]) * side(u[0], u[1], u[2], u[3], s[2], s[3]) < 0.0
            {
                return true;
            }
            if point_seg(s[0], s[1], u) <= tol
                || point_seg(s[2], s[3], u) <= tol
                || point_seg(u[0], u[1], s) <= tol
                || point_seg(u[2], u[3], s) <= tol
            {
                return true;
            }
        }
    }
    false
}

/// Pairs of boxes that lie within `gap` of each other, found through a sweep along x.
pub fn near_pairs(boxes: &[BBox], gap: f64) -> Vec<(usize, usize)> {
    let mut order: Vec<usize> = (0..boxes.len()).collect();
    let x0 = |i: usize| boxes.get(i).map_or(f64::NAN, |b| b.x0);
    order.sort_by(|a, b| by(x0(*a) - x0(*b)));
    let mut out = Vec::new();
    for i in 0..order.len() {
        let Some(a) = order.get(i).and_then(|k| boxes.get(*k)) else { continue };
        let mut j = i + 1;
        while let Some(&oj) = order.get(j) {
            let Some(b) = boxes.get(oj) else { break };
            if !(b.x0 <= a.x1 + gap) {
                break;
            }
            if b.y0 <= a.y1 + gap && a.y0 <= b.y1 + gap {
                out.push((order.get(i).copied().unwrap_or(0), oj));
            }
            j += 1;
        }
    }
    out
}
pub fn groups_by(n: usize, pairs: &[(usize, usize)]) -> Vec<Vec<usize>> {
    let mut up: Vec<usize> = (0..n).collect();
    fn root(up: &mut [usize], mut i: usize) -> usize {
        while up.get(i).copied() != Some(i) {
            let p = up.get(i).copied().unwrap_or(i);
            let gp = up.get(p).copied().unwrap_or(p);
            if let Some(s) = up.get_mut(i) {
                *s = gp;
            }
            i = gp;
        }
        i
    }
    for (a, b) in pairs {
        let (ra, rb) = (root(&mut up, *a), root(&mut up, *b));
        if let Some(s) = up.get_mut(ra) {
            *s = rb;
        }
    }
    let mut keys: Vec<usize> = Vec::new();
    let mut out: Vec<Vec<usize>> = Vec::new();
    for i in 0..n {
        let r = root(&mut up, i);
        match keys.iter().position(|k| *k == r) {
            Some(p) => {
                if let Some(v) = out.get_mut(p) {
                    v.push(i);
                }
            }
            None => {
                keys.push(r);
                out.push(vec![i]);
            }
        }
    }
    out
}
fn comp_of(objs: Vec<Rc<Obj>>) -> Comp {
    let paths: Vec<Path> = objs.iter().flat_map(|o| o.paths.iter().cloned()).collect();
    let bx = bbox_of(&paths);
    Comp { objs, paths, bx }
}
pub fn components(objs: &[Rc<Obj>], tol: f64) -> Vec<Comp> {
    let boxes: Vec<BBox> = objs.iter().map(|o| o.bx).collect();
    let mut pairs = Vec::new();
    for (a, b) in near_pairs(&boxes, tol) {
        if let (Some(x), Some(y)) = (objs.get(a), objs.get(b))
            && touches(&x.segs, &y.segs, tol)
        {
            pairs.push((a, b));
        }
    }
    groups_by(objs.len(), &pairs).into_iter().map(|ix| comp_of(ix.iter().filter_map(|i| objs.get(*i).cloned()).collect())).collect()
}
pub fn percentile(values: &[f64], p: f64) -> f64 {
    let mut s: Vec<f64> = values.to_vec();
    s.sort_by(|a, b| by(a - b));
    if s.is_empty() {
        return 0.0;
    }
    let k = js::min((s.len() - 1) as f64, (p * s.len() as f64).floor()) as usize;
    gv(&s, k)
}
fn median(values: &[f64]) -> f64 {
    percentile(values, 0.5)
}

// ---- angle candidates ----

fn turn(paths: &[Path], c: f64, s: f64) -> Vec<Path> {
    paths.iter().map(|p| p.iter().map(|q| [pt(q, 0) * c + pt(q, 1) * s, -pt(q, 0) * s + pt(q, 1) * c]).collect()).collect()
}
fn wrap(mut a: f64) -> f64 {
    while a > PI {
        a -= 2.0 * PI;
    }
    while a <= -PI {
        a += 2.0 * PI;
    }
    a
}

pub fn angle_candidates(comps: &[Comp]) -> Vec<f64> {
    const BINS: usize = 360;
    let mut hist = vec![0.0f64; BINS];
    let mut seg: Vec<(f64, f64)> = Vec::new();
    for k in comps {
        for o in &k.objs {
            for s in &o.segs {
                let len = hyp(s[2] - s[0], s[3] - s[1]);
                if !(len > 0.0) {
                    continue;
                }
                let a = (((s[3] - s[1]).jatan2(s[2] - s[0]) % (PI / 2.0)) + PI / 2.0) % (PI / 2.0);
                seg.push((a, len));
                let bin = ((a / (PI / 2.0) * BINS as f64).floor() % BINS as f64) as usize;
                if let Some(h) = hist.get_mut(bin) {
                    *h += len * len;
                }
            }
        }
    }
    let mut peaks: Vec<f64> = Vec::new();
    let smooth = |i: usize| gv(&hist, (i + BINS - 1) % BINS) + 2.0 * gv(&hist, i) + gv(&hist, (i + 1) % BINS);
    let mut order: Vec<usize> = (0..BINS).collect();
    order.sort_by(|a, b| by(smooth(*b) - smooth(*a)));
    for i in order {
        if peaks.len() >= 3 || !(smooth(i) > 0.0) {
            break;
        }
        let mid = (i as f64 + 0.5) * (PI / 2.0) / BINS as f64;
        let off = |a: f64| {
            let mut d = a - mid;
            if d > PI / 4.0 {
                d -= PI / 2.0;
            }
            if d < -PI / 4.0 {
                d += PI / 2.0;
            }
            d
        };
        if peaks.iter().any(|p| off(*p).abs() < 0.05) {
            continue;
        }
        let (mut w, mut sum) = (0.0, 0.0);
        for (a, len) in &seg {
            let d = off(*a);
            if d.abs() < 0.012 {
                w += len * len;
                sum += d * len * len;
            }
        }
        peaks.push(mid + if w != 0.0 { sum / w } else { 0.0 });
    }
    let mut out: Vec<f64> = Vec::new();
    let add = |out: &mut Vec<f64>, a: f64| {
        let a = wrap(a);
        if !out.iter().any(|b| wrap(a - b).abs() < 0.012) {
            out.push(a);
        }
    };
    add(&mut out, 0.0);
    for p in &peaks {
        for q in 0..4 {
            add(&mut out, p + q as f64 * PI / 2.0);
        }
    }
    if comps.len() > 1 {
        let c: Vec<(f64, f64)> = comps.iter().map(|k| ((k.bx.x0 + k.bx.x1) / 2.0, (k.bx.y0 + k.bx.y1) / 2.0)).collect();
        let n = c.len() as f64;
        let mx = c.iter().fold(0.0, |s, p| s + p.0) / n;
        let my = c.iter().fold(0.0, |s, p| s + p.1) / n;
        let (mut xx, mut yy, mut xy) = (0.0, 0.0, 0.0);
        for (x, y) in &c {
            xx += (x - mx) * (x - mx);
            yy += (y - my) * (y - my);
            xy += (x - mx) * (y - my);
        }
        let run = 0.5 * (2.0 * xy).jatan2(xx - yy);
        for a in [run, run + PI] {
            if !out.iter().any(|b| wrap(a - b).abs() < 0.06) {
                add(&mut out, a);
            }
        }
    }
    out
}

// ---- reading a line at one angle ----

const UNDER: &str = "gpqyj,;_Qç";

struct Row {
    y0: f64,
    y1: f64,
    items: Vec<Comp>,
}
fn rows_of(items: &[Comp], h: f64) -> Vec<Row> {
    let mut tall: Vec<&Comp> = items.iter().filter(|k| k.bx.h > 0.5 * h).collect();
    tall.sort_by(|a, b| by(b.bx.h - a.bx.h));
    let mut rows: Vec<Row> = Vec::new();
    for k in tall {
        let cy = (k.bx.y0 + k.bx.y1) / 2.0;
        match rows.iter_mut().find(|r| cy > r.y0 - 0.15 * h && cy < r.y1 + 0.15 * h) {
            Some(r) => r.items.push(k.clone()),
            None => rows.push(Row { y0: k.bx.y0, y1: k.bx.y1, items: vec![k.clone()] }),
        }
    }
    for k in items {
        if k.bx.h > 0.5 * h {
            continue;
        }
        let cy = (k.bx.y0 + k.bx.y1) / 2.0;
        let mut best: Option<usize> = None;
        let mut bd = 0.55 * h;
        for (i, r) in rows.iter().enumerate() {
            let d = if cy < r.y0 {
                r.y0 - cy
            } else if cy > r.y1 {
                cy - r.y1
            } else {
                0.0
            };
            if d < bd {
                best = Some(i);
                bd = d;
            }
        }
        match best.and_then(|i| rows.get_mut(i)) {
            Some(r) => r.items.push(k.clone()),
            None => rows.push(Row { y0: k.bx.y0 - 0.3 * h, y1: k.bx.y1 + 0.3 * h, items: vec![k.clone()] }),
        }
    }
    rows
}

/// A candidate letter: a reference and how far its shape is from the group's.
#[derive(Clone, Debug)]
pub struct Found<'a> {
    pub r: &'a Ref,
    pub d: f64,
}
/// Every ref the group could be, nearest first.
fn matches<'a>(group: &Comp, refs: &'a [Ref]) -> Vec<Found<'a>> {
    let b = &group.bx;
    let q = normalize(&resample(&group.paths, 90.0), b);
    let g = distance_grid(&q);
    let aspect = aspect_of(b);
    let mut out: Vec<Found<'a>> = Vec::new();
    for r in refs {
        if (r.aspect - aspect).abs() > 0.34 {
            continue;
        }
        if let Some(d) = difference(&q, &g, &r.q, &r.g, MAX_DIST) {
            out.push(Found { r, d: d + 0.0005 * r.rank });
        }
    }
    out.sort_by(|x, y| by(x.d - y.d));
    out
}

struct Back<'a> {
    len: usize,
    group: Comp,
    found: Vec<Found<'a>>,
}
/// A letter of a row: its group and the refs it could be.
#[derive(Clone, Debug)]
pub struct Letter<'a> {
    pub group: Comp,
    pub found: Vec<Found<'a>>,
    pub scored: Vec<Scored<'a>>,
}
/// A candidate with its score against the row's size and baseline.
#[derive(Clone, Debug)]
pub struct Scored<'a> {
    pub m: Found<'a>,
    pub score: f64,
    pub dh: f64,
    pub dy: f64,
}

fn read_row<'a>(row: &Row, refs: &'a [Ref], h: f64, tick: &mut dyn FnMut()) -> Vec<Letter<'a>> {
    let mut k: Vec<&Comp> = row.items.iter().collect();
    k.sort_by(|a, b| by(a.bx.x0 + a.bx.x1 - b.bx.x0 - b.bx.x1));
    let n = k.len();
    let mut best = vec![0.0f64; n + 1];
    let mut back: Vec<Option<Back<'a>>> = (0..=n).map(|_| None).collect();
    for i in 1..=n {
        let prev = gv(&best, i - 1);
        if let Some(s) = best.get_mut(i) {
            *s = prev;
        }
        let mut len = 1;
        while len <= 6 && len <= i {
            let part = k.get(i - len..i).unwrap_or(&[]);
            let x0 = js::min_of(part.iter().map(|p| p.bx.x0));
            let x1 = js::max_of(part.iter().map(|p| p.bx.x1));
            let y0 = js::min_of(part.iter().map(|p| p.bx.y0));
            let y1 = js::max_of(part.iter().map(|p| p.bx.y1));
            if len > 1 && (x1 - x0 > 1.6 * h || y1 - y0 > 1.75 * h) {
                break;
            }
            let group = Comp {
                objs: part.iter().flat_map(|p| p.objs.iter().cloned()).collect(),
                paths: part.iter().flat_map(|p| p.paths.iter().cloned()).collect(),
                bx: BBox { x0, y0, x1, y1, w: x1 - x0, h: y1 - y0 },
            };
            if !(js::max(group.bx.w, group.bx.h) > 0.0) {
                len += 1;
                continue;
            }
            if len > 1 {
                let big = js::max(group.bx.w, group.bx.h);
                let shapes: Vec<&&Comp> = part
                    .iter()
                    .filter(|p| {
                        js::max(p.bx.w, p.bx.h) >= 0.25 * big
                            && js::min(p.bx.w, p.bx.h) >= 0.25 * js::max(p.bx.w, p.bx.h)
                            && is_plain(&p.paths, &p.bx)
                    })
                    .collect();
                if shapes.len() > 1
                    && shapes.len() == part.len()
                    && shapes.iter().enumerate().any(|(ai, a)| {
                        shapes
                            .iter()
                            .enumerate()
                            .any(|(bi, b)| bi > ai && (a.bx.x1 < b.bx.x0 || b.bx.x1 < a.bx.x0 || a.bx.y1 < b.bx.y0 || b.bx.y1 < a.bx.y0))
                    })
                {
                    len += 1;
                    continue;
                }
            }
            let mut found = matches(&group, refs);
            let mut used = group.clone();
            let mut cut = false;
            if found.is_empty() && len == 1 && group.objs.len() > 1 {
                let mut long: Vec<&Rc<Obj>> = group.objs.iter().collect();
                long.sort_by(|a, b| by(b.ink - a.ink));
                for drop in long.into_iter().take(3) {
                    let rest: Vec<Rc<Obj>> = group.objs.iter().filter(|o| !Rc::ptr_eq(o, drop)).cloned().collect();
                    let bits = components(&rest, 0.03 * h);
                    if bits.len() > 3 {
                        continue;
                    }
                    let c = comp_of(rest);
                    let m = matches(&c, refs);
                    if let Some(f) = m.first()
                        && f.d < SURE
                        && !f.r.plain
                    {
                        found = m;
                        used = c;
                        cut = true;
                        break;
                    }
                }
            }
            let Some(top) = found.first() else {
                len += 1;
                continue;
            };
            let q = 1.0 - top.d / (MAX_DIST * 1.25);
            let worth = gv(&best, i - len)
                + q * q * ink_of(&used.paths) * (if cut { 0.8 } else { 1.0 }) * (if top.r.plain { 0.85 } else { 1.0 })
                - 0.1 * h;
            if worth > gv(&best, i) {
                if let Some(s) = best.get_mut(i) {
                    *s = worth;
                }
                if let Some(s) = back.get_mut(i) {
                    *s = Some(Back { len, group: used, found });
                }
            }
            len += 1;
        }
        tick();
    }
    let mut letters: Vec<Letter<'a>> = Vec::new();
    let mut i = n;
    while i > 0 {
        let take = back.get(i).is_some_and(Option::is_some) && gv(&best, i) != gv(&best, i - 1);
        if take {
            if let Some(Some(b)) = back.get_mut(i).map(Option::take) {
                i -= b.len;
                letters.push(Letter { group: b.group, found: b.found, scored: Vec::new() });
            }
        } else {
            i -= 1;
        }
    }
    letters.reverse();
    letters
}

/// The row's cap height and baseline from its letters, then the character of each.
fn settle<'a>(letters: Vec<Letter<'a>>, h0: f64) -> (f64, f64, Vec<Letter<'a>>) {
    let mut sizes: Vec<(f64, f64)> = Vec::new();
    let mut loose: Vec<f64> = Vec::new();
    for l in &letters {
        let Some(top) = l.found.first() else { continue };
        let near: Vec<&Found<'a>> = l.found.iter().filter(|m| m.d <= top.d + 0.006).collect();
        let est: Vec<f64> = near.iter().map(|m| js::max(l.group.bx.w, l.group.bx.h) / js::max(m.r.w, m.r.h)).collect();
        let lo = js::min_of(est.iter().copied());
        let hi = js::max_of(est.iter().copied());
        if hi / lo < 1.09 {
            sizes.push((median(&est), l.group.bx.h));
        } else {
            loose.push(hi);
        }
    }
    let tall: Vec<f64> = sizes.iter().filter(|(_, h)| *h > 0.45 * h0).map(|(s, _)| *s).collect();
    let pick: Vec<f64> = if !tall.is_empty() {
        tall
    } else if !sizes.is_empty() {
        sizes.iter().map(|(s, _)| *s).collect()
    } else {
        loose
    };
    let m = median(&pick);
    let h = if m == 0.0 || m.is_nan() { h0 } else { m };
    let full: Vec<&Letter<'a>> = letters.iter().filter(|l| l.group.bx.h > 0.55 * h).collect();
    let src: Vec<&Letter<'a>> = if !full.is_empty() { full } else { letters.iter().collect() };
    let base = median(&src.iter().map(|l| l.group.bx.y0 - l.found.first().map_or(f64::NAN, |f| f.r.y0) * h).collect::<Vec<_>>());
    let out: Vec<Letter<'a>> = letters
        .into_iter()
        .map(|l| {
            let b = l.group.bx;
            let size = js::max(b.w, b.h);
            let mut scored: Vec<Scored<'a>> = l
                .found
                .iter()
                .map(|m| {
                    let dh = (js::max(m.r.w, m.r.h) * h - size).abs() / h;
                    let dy = ((b.y0 - base) / h - m.r.y0).abs();
                    Scored { m: m.clone(), score: m.d + 0.16 * js::max(0.0, dh - 0.02) + 0.09 * js::max(0.0, dy - 0.04), dh, dy }
                })
                .collect();
            scored.sort_by(|x, y| by(x.score - y.score));
            Letter { group: l.group, found: l.found, scored }
        })
        .collect();
    (h, base, out)
}

/// A letter with its character chosen.
#[derive(Clone, Debug)]
pub struct Picked<'a> {
    pub group: Comp,
    pub scored: Vec<Scored<'a>>,
    pub r: &'a Ref,
    pub conf: f64,
    pub fits: bool,
}
type Want = Box<dyn Fn(&str) -> bool>;
fn is_digit(c: &str) -> bool {
    ("0"..="9").contains(&c)
}
/// Between letters that look alike, the neighbours decide.
fn pick_chars<'a>(letters: Vec<Letter<'a>>) -> Vec<Picked<'a>> {
    let first: Vec<&str> = letters.iter().map(|l| l.scored.first().map_or("", |s| s.m.r.ch.as_str())).collect();
    let mut out = Vec::new();
    for (i, l) in letters.iter().enumerate() {
        let Some(top) = l.scored.first() else { continue };
        let alike: Vec<&Scored<'a>> = l.scored.iter().filter(|s| s.score <= top.score + 0.004).collect();
        let mut chosen = top;
        if alike.len() > 1 {
            let at = |d: i64| -> Option<&str> { usize::try_from(i as i64 + d).ok().and_then(|k| first.get(k)).copied() };
            let around: Vec<&str> =
                [at(-1), at(1), at(-2), at(2)].into_iter().flatten().filter(|c| !c.is_empty() && !"Il|O0o".contains(*c)).collect();
            let digits = around.iter().filter(|c| is_digit(c)).count();
            let upper = around.iter().filter(|c| **c != c.to_lowercase()).count();
            let lower = around.iter().filter(|c| **c != c.to_uppercase()).count();
            let want: Option<Want> = if digits > upper + lower {
                Some(Box::new(is_digit))
            } else if upper >= lower && upper != 0 {
                Some(Box::new(|c: &str| c != c.to_lowercase()))
            } else if lower != 0 {
                Some(Box::new(|c: &str| c != c.to_uppercase()))
            } else {
                None
            };
            if let Some(w) = want {
                chosen = alike.iter().find(|s| w(&s.m.r.ch)).copied().unwrap_or(top);
            }
        }
        let other = l.scored.iter().find(|s| s.m.r.ch != chosen.m.r.ch);
        let mut conf = 1.0 - js::max(0.0, chosen.m.d - 0.006) / (MAX_DIST - 0.006);
        if let Some(o) = other
            && o.score - chosen.score < 0.004
        {
            conf = js::min(conf, 0.55);
        }
        conf = js::max(0.05, js::min(1.0, conf - js::max(0.0, chosen.dh - 0.08) - js::max(0.0, chosen.dy - 0.1)));
        out.push(Picked {
            group: l.group.clone(),
            scored: l.scored.clone(),
            r: chosen.m.r,
            conf,
            fits: chosen.dh < 0.22 && chosen.dy < 0.25,
        });
    }
    out
}

/// One character of a word.
#[derive(Clone, Debug, PartialEq)]
pub struct CharOut {
    pub ch: String,
    pub conf: f64,
    pub ids: Vec<i64>,
}
/// A run of letters on the baseline.
#[derive(Clone, Debug)]
pub struct Run<'a> {
    pub chars: Vec<CharOut>,
    pub letters: Vec<Picked<'a>>,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub h: f64,
}
/// The row's words: letters that follow each other on the baseline; a wide gap is a space, a very wide one a new text.
fn texts_of<'a>(letters: &[Picked<'a>], h: f64, base: f64) -> Vec<Run<'a>> {
    let mut runs: Vec<(Vec<CharOut>, Vec<Picked<'a>>)> = Vec::new();
    let mut open = false;
    let mut prev: Option<&Picked<'a>> = None;
    for l in letters {
        let b = &l.group.bx;
        if let Some(p) = prev {
            let usual = js::max(0.0, p.r.adv - p.r.x1 + l.r.x0) * h;
            let gap = b.x0 - p.group.bx.x1 - usual;
            if gap > 1.6 * h {
                open = false;
            } else if gap > 0.24 * h
                && let Some(r) = runs.last_mut()
            {
                r.0.push(CharOut { ch: " ".into(), conf: 1.0, ids: Vec::new() });
            }
        }
        if !open {
            runs.push((Vec::new(), Vec::new()));
            open = true;
        }
        if let Some(r) = runs.last_mut() {
            r.0.push(CharOut { ch: l.r.ch.clone(), conf: l.conf, ids: l.group.objs.iter().map(|o| o.id).collect() });
            r.1.push(l.clone());
        }
        prev = Some(l);
    }
    runs.into_iter()
        .filter_map(|(chars, ls)| {
            let f = ls.first()?;
            let last = ls.last()?;
            let x = f.group.bx.x0 - f.r.x0 * h;
            let bases: Vec<f64> = ls
                .iter()
                .filter(|l| !UNDER.contains(l.r.ch.as_str()) && l.group.bx.h > 0.55 * h)
                .map(|l| l.group.bx.y0 - l.r.y0 * h)
                .collect();
            let y = if bases.is_empty() { base } else { median(&bases) };
            let width = last.group.bx.x1 - f.group.bx.x0;
            Some(Run { chars, letters: ls.clone(), x, y, width, h })
        })
        .collect()
}

struct ReadAt<'a> {
    score: f64,
    runs: Vec<Run<'a>>,
    theta: f64,
}
/// Read a chain of components at angle theta.
fn read_at<'a>(comps: &[Comp], theta: f64, refs: &'a [Ref], h0: f64, tick: &mut dyn FnMut()) -> ReadAt<'a> {
    let (c, s) = (theta.jcos(), theta.jsin());
    let turned: Vec<Comp> = comps
        .iter()
        .map(|k| {
            let paths = turn(&k.paths, c, s);
            let bx = bbox_of(&paths);
            Comp { objs: k.objs.clone(), paths, bx }
        })
        .collect();
    let p75 = percentile(&turned.iter().map(|k| k.bx.h).collect::<Vec<_>>(), 0.75);
    let hh = if p75 == 0.0 || p75.is_nan() { h0 } else { p75 };
    let mut score = 0.0;
    let mut runs: Vec<Run<'a>> = Vec::new();
    for row in rows_of(&turned, hh) {
        let found = read_row(&row, refs, hh, tick);
        if found.is_empty() {
            continue;
        }
        let (h, base, letters) = settle(found, hh);
        let picked: Vec<Picked<'a>> = pick_chars(letters).into_iter().filter(|l| l.fits).collect();
        if picked.is_empty() {
            continue;
        }
        for mut run in texts_of(&picked, h, base) {
            if run
                .letters
                .iter()
                .all(|l| l.r.src != "taught" && (l.r.plain || is_plain(&l.group.paths, &l.group.bx) || is_straight(&l.group.paths)))
            {
                continue;
            }
            for l in &run.letters {
                let Some(t) = l.scored.first() else { continue };
                let q = 1.0 - t.m.d / (MAX_DIST * 1.25);
                score += q
                    * q
                    * ink_of(&l.group.paths)
                    * (if l.r.plain { 0.5 } else { 1.0 })
                    * (if t.score - t.m.d < 0.004 { 1.0 } else { 0.8 });
            }
            run.h = h;
            runs.push(run);
        }
    }
    score *= 1.0 - 0.01 * js::min(20.0, js::max(0.0, runs.len() as f64 - 1.0));
    if theta.abs() > PI / 2.0 + 0.01 {
        score *= 0.995;
    } else if theta.abs() < 0.001 {
        score *= 1.001;
    }
    ReadAt { score, runs, theta }
}

/// One recognized text.
#[derive(Clone, Debug)]
pub struct Word {
    pub text: String,
    pub chars: Vec<CharOut>,
    pub ids: Vec<i64>,
    pub taught: bool,
    pub x: f64,
    pub y: f64,
    pub h: f64,
    pub rot: f64,
    pub ref_width: f64,
    pub width: f64,
    pub conf: f64,
}
/// A run read at theta → the text to place, its angle corrected by a straight fit through its letters' baselines.
fn word_of(run: &Run<'_>, theta: f64) -> Word {
    let (mut th, x, mut y) = (theta, run.x, run.y);
    let pts: Vec<(f64, f64)> = run
        .letters
        .iter()
        .filter(|l| !UNDER.contains(l.r.ch.as_str()) && l.group.bx.h > 0.55 * run.h)
        .map(|l| ((l.group.bx.x0 + l.group.bx.x1) / 2.0, l.group.bx.y0 - l.r.y0 * run.h))
        .collect();
    if pts.len() >= 3 {
        let n = pts.len() as f64;
        let mx = pts.iter().fold(0.0, |s, p| s + p.0) / n;
        let my = pts.iter().fold(0.0, |s, p| s + p.1) / n;
        let (mut xx, mut xy) = (0.0, 0.0);
        for (px, py) in &pts {
            xx += (px - mx) * (px - mx);
            xy += (px - mx) * (py - my);
        }
        let slope = if xx > 0.0 { xy / xx } else { 0.0 };
        if slope.abs() < 0.03 {
            y = my + slope * (x - mx);
        }
        if slope.abs() > 0.004 && slope.abs() < 0.03 && xx > (4.0 * run.h) * (4.0 * run.h) {
            th += slope.jatan();
        }
    }
    let (c, s) = (theta.jcos(), theta.jsin());
    let mut rot = wrap(th);
    if rot.abs() < 2e-4 {
        rot = 0.0;
    }
    let chars = run.chars.clone();
    let mut ids: Vec<i64> = Vec::new();
    for k in &chars {
        for i in &k.ids {
            if !ids.contains(i) {
                ids.push(*i);
            }
        }
    }
    let (Some(f), Some(l)) = (run.letters.first(), run.letters.last()) else {
        return Word {
            text: String::new(),
            chars,
            ids,
            taught: false,
            x: f64::NAN,
            y: f64::NAN,
            h: run.h,
            rot,
            ref_width: f64::NAN,
            width: run.width,
            conf: f64::INFINITY,
        };
    };
    let mut want = 0.0;
    for p in run.letters.iter().take(run.letters.len().saturating_sub(1)) {
        want += p.r.adv;
    }
    want += chars.iter().filter(|k| k.ch == " ").count() as f64 * 0.4 + l.r.x1 - f.r.x0;
    Word {
        text: chars.iter().map(|k| k.ch.as_str()).collect(),
        ids,
        taught: run.letters.iter().any(|l| l.r.src == "taught"),
        x: x * c - y * s,
        y: x * s + y * c,
        h: run.h,
        rot,
        ref_width: want * run.h,
        width: run.width,
        conf: js::min_of(chars.iter().map(|k| k.conf)),
        chars,
    }
}

/// The commonest letter size: the holes of letters (a ring inside one not much larger) do not count.
pub fn letter_size(comps: &[Comp]) -> f64 {
    let size = |b: &BBox| js::max(b.w, b.h);
    let mut hole: HashSet<usize> = HashSet::new();
    let boxes: Vec<BBox> = comps.iter().map(|k| k.bx).collect();
    for (i, j) in near_pairs(&boxes, 0.0) {
        let (Some(a), Some(b)) = (boxes.get(i), boxes.get(j)) else { continue };
        let (inner, outer, at) = if size(a) < size(b) { (a, b, i) } else { (b, a, j) };
        if size(outer) <= 3.5 * size(inner) && inner.x0 >= outer.x0 && inner.x1 <= outer.x1 && inner.y0 >= outer.y0 && inner.y1 <= outer.y1
        {
            hole.insert(at);
        }
    }
    let sizes: Vec<f64> =
        comps.iter().enumerate().filter(|(i, _)| !hole.contains(i)).map(|(_, k)| size(&k.bx)).filter(|v| *v > 0.0).collect();
    percentile(&sizes, 0.7)
}

/// The objects that may be lettering: not the long ones, and not the rest of a shape a long one is a side of.
pub fn without_long(objs: &[Rc<Obj>], exact: &[Comp], long: &dyn Fn(&Obj) -> bool, tol: f64) -> Vec<Rc<Obj>> {
    let mut out: Vec<Rc<Obj>> = objs.iter().filter(|o| !long(o)).cloned().collect();
    for comp in exact {
        let small: Vec<&Rc<Obj>> = comp.objs.iter().filter(|o| !long(o)).collect();
        if small.len() == comp.objs.len() || small.is_empty() {
            continue;
        }
        let joined = |x: f64, y: f64| small.iter().any(|o| o.segs.iter().any(|s| point_seg(x, y, s) <= tol));
        if comp.objs.iter().any(|o| {
            long(o) && o.paths.len() == 1 && o.paths.first().is_some_and(|p| p.len() == 2 && p.iter().all(|q| joined(pt(q, 0), pt(q, 1))))
        }) {
            for o in &small {
                out.retain(|x| !Rc::ptr_eq(x, o));
            }
        }
    }
    out
}

/// A closed four-sided figure with square corners (at any angle): a rectangle is never a letter.
pub fn is_rectangle(comp: &Comp) -> bool {
    let segs: Vec<[f64; 4]> = comp.objs.iter().flat_map(|o| o.segs.iter().copied()).collect();
    if comp.objs.iter().any(|o| o.paths.iter().any(|p| p.len() > 5)) || segs.len() != 4 {
        return false;
    }
    let v: Vec<[f64; 2]> = segs.iter().map(|g| [g[2] - g[0], g[3] - g[1]]).collect();
    let l: Vec<f64> = v.iter().map(|x| hyp(x[0], x[1])).collect();
    if l.iter().any(|x| !(*x > 0.0)) {
        return false;
    }
    let pts: Vec<P> = comp.paths.iter().flatten().copied().collect();
    let xs = pts.iter().map(|q| pt(q, 0));
    let ys = pts.iter().map(|q| pt(q, 1));
    let diag = hyp(js::max_of(xs.clone()) - js::min_of(xs), js::max_of(ys.clone()) - js::min_of(ys));
    let tol = 0.01 * (if diag == 0.0 || diag.is_nan() { 1.0 } else { diag });
    let shared = |x: f64, y: f64, k: usize| {
        segs.iter().enumerate().any(|(j, g)| j != k && (hyp(g[0] - x, g[1] - y) < tol || hyp(g[2] - x, g[3] - y) < tol))
    };
    if !segs.iter().enumerate().all(|(k, g)| shared(g[0], g[1], k) && shared(g[2], g[3], k)) {
        return false;
    }
    let vv = |i: usize, k: usize| v.get(i).map_or(f64::NAN, |x| x.get(k).copied().unwrap_or(f64::NAN));
    let ll = |i: usize| gv(&l, i);
    let par = |i: usize, j: usize| (vv(i, 0) * vv(j, 1) - vv(i, 1) * vv(j, 0)).abs() / (ll(i) * ll(j)) < 0.02;
    let perp = |i: usize, j: usize| (vv(i, 0) * vv(j, 0) + vv(i, 1) * vv(j, 1)).abs() / (ll(i) * ll(j)) < 0.02;
    for i in 0..4 {
        for j in (i + 1)..4 {
            if !(par(i, j) || perp(i, j)) {
                return false;
            }
        }
    }
    let pairs = [[0, 1, 2, 3], [0, 2, 1, 3], [0, 3, 1, 2]];
    pairs.iter().any(|[a, b, c, d]| {
        par(*a, *b) && par(*c, *d) && perp(*a, *c) && (ll(*a) - ll(*b)).abs() < 0.03 * diag && (ll(*c) - ll(*d)).abs() < 0.03 * diag
    }) && diag > 0.0
}

/// One drawing object to read: its id and its paths (curves already sampled).
#[derive(Clone, Debug)]
pub struct Item {
    pub id: i64,
    pub paths: Vec<Path>,
}
/// What `recognize` returns.
#[derive(Clone, Debug)]
pub struct Recognized {
    pub words: Vec<Word>,
    pub used: Vec<i64>,
    pub capped: bool,
    pub looked: usize,
}

fn make_objs(items: &[Item], max: usize) -> Vec<Obj> {
    items
        .iter()
        .take(max)
        .filter_map(|it| {
            let paths: Vec<Path> = it
                .paths
                .iter()
                .filter(|p| !p.is_empty() && p.iter().all(|q| pt(q, 0).is_finite() && pt(q, 1).is_finite()))
                .cloned()
                .collect();
            if paths.is_empty() {
                return None;
            }
            Some(Obj { id: it.id, bx: bbox_of(&paths), segs: segs_of(&paths), ink: ink_of(&paths), paths })
        })
        .collect()
}
fn shift_objs(objs: &[Obj], ox: f64, oy: f64) -> Vec<Rc<Obj>> {
    objs.iter()
        .map(|o| {
            let paths: Vec<Path> = o.paths.iter().map(|p| p.iter().map(|q| [pt(q, 0) - ox, pt(q, 1) - oy]).collect()).collect();
            Rc::new(Obj { id: o.id, bx: bbox_of(&paths), segs: segs_of(&paths), ink: o.ink, paths })
        })
        .collect()
}
fn all_bbox(objs: &[Rc<Obj>]) -> BBox {
    let paths: Vec<Path> = objs.iter().flat_map(|o| o.paths.iter().cloned()).collect();
    bbox_of(&paths)
}

/// `recognizeSteps(items, refs, { max })`: recognize, a piece at a time: `tick` is called where the generator yields.
pub fn recognize_steps(items: &[Item], refs: &[Ref], max: usize, tick: &mut dyn FnMut()) -> Recognized {
    let capped = items.len() > max;
    let first = make_objs(items, max);
    let looked = first.len();
    let rcs: Vec<Rc<Obj>> = first.into_iter().map(Rc::new).collect();
    let all = all_bbox(&rcs);
    let (ox, oy) = if rcs.is_empty() { (0.0, 0.0) } else { (all.x0, all.y0) };
    let plain: Vec<Obj> =
        rcs.iter().map(|o| Obj { id: o.id, paths: o.paths.clone(), bx: o.bx, segs: o.segs.clone(), ink: o.ink }).collect();
    let mut objs = shift_objs(&plain, ox, oy);
    let mut words: Vec<Word> = Vec::new();
    let mut used: Vec<i64> = Vec::new();
    if refs.is_empty() {
        return Recognized { words, used, capped, looked };
    }
    for _pass in 0..3 {
        if objs.is_empty() {
            break;
        }
        let size = |b: &BBox| js::max(b.w, b.h);
        let exact = components(&objs, 1e-6 * size(&all_bbox(&objs)));
        let h0 = letter_size(&exact);
        if !(h0 > 0.0) {
            break;
        }
        tick();
        for k in &exact {
            if js::max(k.bx.w, k.bx.h) >= 0.5 * h0 && js::min(k.bx.w, k.bx.h) >= 0.3 * js::max(k.bx.w, k.bx.h) && is_rectangle(k) {
                objs.retain(|o| !k.objs.iter().any(|g| Rc::ptr_eq(g, o)));
            }
        }
        if objs.is_empty() {
            break;
        }
        let tiny = 1e-6 * size(&all_bbox(&objs));
        let small = without_long(&objs, &exact, &|o: &Obj| size(&o.bx) > 2.1 * h0, tiny);
        let comps = components(&small, 0.006 * h0);
        tick();
        let boxes: Vec<BBox> = comps.iter().map(|k| k.bx).collect();
        let pairs = near_pairs(&boxes, 1.25 * h0);
        let mut got = 0usize;
        for ix in groups_by(comps.len(), &pairs) {
            let mut chain: Vec<Comp> = ix.iter().filter_map(|i| comps.get(*i).cloned()).collect();
            chain.sort_by(|a, b| {
                let d = a.bx.x0 - b.bx.x0;
                if d != 0.0 && !d.is_nan() { by(d) } else { by(a.bx.y0 - b.bx.y0) }
            });
            let angles = angle_candidates(&chain);
            let probe: Vec<Comp> = chain.iter().take(18).cloned().collect();
            let mut best: Option<ReadAt<'_>> = None;
            for th in angles {
                let r = read_at(&probe, th, refs, h0, tick);
                if !r.runs.is_empty() && best.as_ref().is_none_or(|b| r.score > b.score) {
                    best = Some(r);
                }
            }
            let Some(mut best) = best else { continue };
            if chain.len() > probe.len() {
                best = read_at(&chain, best.theta, refs, h0, tick);
            }
            for run in &best.runs {
                let mut w = word_of(run, best.theta);
                w.x += ox;
                w.y += oy;
                for id in &w.ids {
                    if !used.contains(id) {
                        used.push(*id);
                    }
                }
                got += w.ids.len();
                words.push(w);
            }
        }
        if got == 0 {
            break;
        }
        objs.retain(|o| !used.contains(&o.id));
    }
    words.sort_by(|a, b| {
        let d = b.y - a.y;
        if d != 0.0 && !d.is_nan() { by(d) } else { by(a.x - b.x) }
    });
    Recognized { words, used, capped, looked }
}
/// `recognize(items, refs, opts)`.
pub fn recognize(items: &[Item], refs: &[Ref], max: usize) -> Recognized {
    recognize_steps(items, refs, max, &mut || {})
}

// ---- the lines of lettering, for text recognition (MW.958) ----

/// The angle (of theta and theta + 180 degrees, the one within +-90 degrees) at which the chain's shapes take the least height.
pub fn level_angle(chain: &[Comp]) -> f64 {
    let (mut best, mut bh) = (0.0, f64::INFINITY);
    for th in angle_candidates(chain) {
        if th > PI / 2.0 + 1e-9 || th <= -PI / 2.0 + 1e-9 {
            continue;
        }
        let (c, s) = (th.jcos(), th.jsin());
        let mut spans: Vec<(f64, f64)> = chain
            .iter()
            .map(|k| {
                let b = bbox_of(&turn(&k.paths, c, s));
                (b.y0, b.y1)
            })
            .collect();
        spans.sort_by(|a, b| by(a.0 - b.0));
        let (mut sum, mut end) = (0.0, f64::NEG_INFINITY);
        for (a, b) in spans {
            if b > end {
                sum += b - js::max(a, end);
                end = b;
            }
        }
        sum *= 1.0 + 0.004 * th.abs();
        if sum < bh {
            bh = sum;
            best = th;
        }
    }
    best
}

/// One part of a line of lettering, turned level.
#[derive(Clone, Debug)]
pub struct LinePart {
    pub ids: Vec<i64>,
    pub paths: Vec<Path>,
    pub bx: BBox,
}
/// One row of lettering-like shapes.
#[derive(Clone, Debug)]
pub struct TextLine {
    pub theta: f64,
    pub h: f64,
    pub ids: Vec<i64>,
    pub origin: [f64; 2],
    pub parts: Vec<LinePart>,
}
/// `textLines(items, { max, known })`: every row of lettering-like shapes among `items`. `known`: the angle per object id.
pub fn text_lines(items: &[Item], max: usize, known: Option<&dyn Fn(i64) -> Option<f64>>) -> Vec<TextLine> {
    let first = make_objs(items, max);
    if first.is_empty() {
        return Vec::new();
    }
    let rcs: Vec<Rc<Obj>> = first.into_iter().map(Rc::new).collect();
    let all = all_bbox(&rcs);
    let (ox, oy) = (all.x0, all.y0);
    let plain: Vec<Obj> =
        rcs.iter().map(|o| Obj { id: o.id, paths: o.paths.clone(), bx: o.bx, segs: o.segs.clone(), ink: o.ink }).collect();
    let mut objs = shift_objs(&plain, ox, oy);
    let mut lines: Vec<TextLine> = Vec::new();
    let size = |b: &BBox| js::max(b.w, b.h);
    for _pass in 0..3 {
        if objs.is_empty() {
            break;
        }
        let tiny = 1e-6 * size(&all_bbox(&objs));
        let exact = components(&objs, tiny);
        let h0 = letter_size(&exact);
        if !(h0 > 0.0) {
            break;
        }
        for k in &exact {
            if size(&k.bx) >= 0.5 * h0 && js::min(k.bx.w, k.bx.h) >= 0.3 * size(&k.bx) && is_rectangle(k) {
                objs.retain(|o| !k.objs.iter().any(|g| Rc::ptr_eq(g, o)));
            }
        }
        if objs.is_empty() {
            break;
        }
        let small = without_long(&objs, &exact, &|o: &Obj| size(&o.bx) > 2.1 * h0, tiny);
        let comps = components(&small, 0.006 * h0);
        let mut used: Vec<i64> = Vec::new();
        let boxes: Vec<BBox> = comps.iter().map(|k| k.bx).collect();
        for ix in groups_by(comps.len(), &near_pairs(&boxes, 1.25 * h0)) {
            let chain: Vec<Comp> = ix.iter().filter_map(|i| comps.get(*i).cloned()).collect();
            let hint = known.and_then(|f| chain.iter().flat_map(|k| k.objs.iter()).find_map(|o| f(o.id)));
            let theta = hint.unwrap_or_else(|| level_angle(&chain));
            let (c, s) = (theta.jcos(), theta.jsin());
            let turned: Vec<Comp> = chain
                .iter()
                .map(|k| {
                    let paths = turn(&k.paths, c, s);
                    let bx = bbox_of(&paths);
                    Comp { objs: k.objs.clone(), paths, bx }
                })
                .collect();
            let p75 = percentile(&turned.iter().map(|k| k.bx.h).collect::<Vec<_>>(), 0.75);
            let h = if p75 == 0.0 || p75.is_nan() { h0 } else { p75 };
            for row in rows_of(&turned, h) {
                let mut parts: Vec<&Comp> = row.items.iter().collect();
                parts.sort_by(|a, b| by(a.bx.x0 - b.bx.x0));
                let mut run: Vec<&Comp> = Vec::new();
                let mut right = f64::NEG_INFINITY;
                let flush = |run: &mut Vec<&Comp>, lines: &mut Vec<TextLine>, used: &mut Vec<i64>| {
                    if !run.is_empty() {
                        let ids: Vec<i64> = run.iter().flat_map(|k| k.objs.iter().map(|o| o.id)).collect();
                        lines.push(TextLine {
                            theta,
                            h,
                            ids: ids.clone(),
                            origin: [ox, oy],
                            parts: run
                                .iter()
                                .map(|k| LinePart { ids: k.objs.iter().map(|o| o.id).collect(), paths: k.paths.clone(), bx: k.bx })
                                .collect(),
                        });
                        for id in ids {
                            if !used.contains(&id) {
                                used.push(id);
                            }
                        }
                    }
                    run.clear();
                };
                for k in parts {
                    if k.bx.x0 - right > 1.8 * h {
                        flush(&mut run, &mut lines, &mut used);
                    }
                    run.push(k);
                    right = js::max(right, k.bx.x1);
                }
                flush(&mut run, &mut lines, &mut used);
            }
        }
        if used.is_empty() {
            break;
        }
        objs.retain(|o| !used.contains(&o.id));
    }
    lines
}

/// `letteringCount(items, { max })`: how many small closed outlines of `items` stand together in lines, as letters drawn as
/// outlines do (0 = it does not look like lettering).
pub fn lettering_count(items: &[Item], max: usize) -> usize {
    let lines = text_lines(items, max, None);
    let mut n = 0usize;
    for l in &lines {
        let tall = l.parts.iter().filter(|p| p.bx.h > 0.55 * l.h && p.bx.h < 1.6 * l.h && p.bx.w < 1.8 * l.h).count();
        if tall >= 4 {
            n += l.ids.len();
        }
    }
    if n >= 12 { n } else { 0 }
}

// ---- textrecover-refs.js: reference letters from fonts and from taught letters ----

/// The characters TXTRECOVER knows (`CHARS`).
pub const CHARS: &str =
    "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789.,:;-_'\"()[]/\\+=<>#&%!?*°Ø±@$ÀÁÂÄÇÈÉÊËÍÎÏÑÓÔÖÚÛÜàáâäçèéêëíîïñóôöúûü";
/// Loaded SHX fonts looked at.
pub const MAX_SHX: usize = 4;

/// One TrueType contour `[x, y, onCurve]` as a closed path `[x, y]`, curves in chords (`contourPath`).
pub fn contour_path(contour: &[[f64; 3]], k: f64) -> Path {
    let n = contour.len();
    if n < 2 {
        return Vec::new();
    }
    #[derive(Clone, Copy)]
    struct Q {
        x: f64,
        y: f64,
        on: bool,
    }
    let pts: Vec<Q> = contour.iter().map(|c| Q { x: c[0] * k, y: c[1] * k, on: c[2] != 0.0 && !c[2].is_nan() }).collect();
    let mid = |a: Q, b: Q| Q { x: (a.x + b.x) / 2.0, y: (a.y + b.y) / 2.0, on: true };
    let at = |i: usize| pts.get(i % n).copied().unwrap_or(Q { x: f64::NAN, y: f64::NAN, on: false });
    let mut start = pts.iter().position(|q| q.on);
    let mut seq: Vec<Q> = Vec::new();
    if start.is_none() {
        seq.push(mid(at(0), at(1)));
        start = Some(1);
    }
    let start = start.unwrap_or(1);
    for i in 0..n {
        seq.push(at(start + i));
    }
    let m = seq.len();
    let sq = |i: usize| seq.get(i % m).copied().unwrap_or(Q { x: f64::NAN, y: f64::NAN, on: false });
    let mut out: Path = vec![[sq(0).x, sq(0).y]];
    let mut cur = sq(0);
    let mut i = 1;
    while i <= m {
        let q = sq(i);
        if q.on {
            if sq(i - 1).on {
                out.push([q.x, q.y]);
                cur = q;
            }
            i += 1;
            continue;
        }
        let next = sq(i + 1);
        let e = if next.on { next } else { mid(q, next) };
        for s in 1..=8 {
            let t = f64::from(s) / 8.0;
            let u = 1.0 - t;
            out.push([u * u * cur.x + 2.0 * u * t * q.x + t * t * e.x, u * u * cur.y + 2.0 * u * t * q.y + t * t * e.y]);
        }
        cur = e;
        if next.on {
            i += 1;
        }
        i += 1;
    }
    out
}

/// A letter taught from the drawing, to keep.
#[derive(Clone, Debug, PartialEq)]
pub struct Taught {
    pub ch: String,
    pub paths: Vec<Path>,
    pub adv: f64,
}
/// `x.toFixed(6)` read back as a number.
fn fixed6(x: f64) -> f64 {
    if !x.is_finite() || x.abs() >= 1e21 {
        return x;
    }
    let s = format!("{x:.6}");
    let v: f64 = s.parse().unwrap_or(x);
    if v == 0.0 { 0.0 } else { v }
}
/// `teachLetter(ch, paths, std)`: the paths sized and seated like `std` (a capital's height and baseline when there is none);
/// None when nothing is drawn.
pub fn teach_letter(ch: &str, paths: &[Path], std: Option<&Ref>) -> Option<Taught> {
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for p in paths {
        for q in p {
            let (x, y) = (pt(q, 0), pt(q, 1));
            x0 = js::min(x0, x);
            x1 = js::max(x1, x);
            y0 = js::min(y0, y);
            y1 = js::max(y1, y);
        }
    }
    let size = js::max(x1 - x0, y1 - y0);
    if !(size > 0.0) {
        return None;
    }
    let tall = std.map_or(y1 - y0 >= x1 - x0, |s| s.h >= s.w);
    let num = std.map_or(1.0, |s| if tall { s.h } else { s.w });
    let den = if tall { y1 - y0 } else { x1 - x0 };
    let k = num / (if den == 0.0 || den.is_nan() { size } else { den });
    let (bx, by_) = std.map_or((0.0, 0.0), |s| (s.x0, s.y0));
    let out: Vec<Path> =
        paths.iter().map(|p| p.iter().map(|q| [fixed6(bx + (pt(q, 0) - x0) * k), fixed6(by_ + (pt(q, 1) - y0) * k)]).collect()).collect();
    let w = (x1 - x0) * k;
    Some(Taught { ch: ch.to_string(), paths: out, adv: std.map_or(w + 0.2, |s| s.adv) })
}
/// `taughtRefs(list)`.
pub fn taught_refs(list: &[Taught]) -> Vec<Ref> {
    list.iter().filter_map(|t| make_ref(&t.ch, &t.paths, "taught", Some(t.adv), 0.0)).collect()
}
