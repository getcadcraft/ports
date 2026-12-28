//! cam-adaptive.js — 2D adaptive clearing (0.4 P24): passes that keep the cutter's radial engagement near a set width
//! `w` all the way, instead of the full-width cuts an offset pocket makes in corners and on its first pass.
//!
//! Method (on a raster of the region, cell h about R/12, capped in size): the distance from each cell to the walls (exact,
//! from the region's curves) says where the tool centre may go (at least R + leave). The tool enters by a helix where it is
//! farthest from the walls. Then, while material the tool can reach is left, the distance from each cell to the remaining
//! material (an exact Euclidean distance transform, Felzenszwalb–Huttenlocher) gives the next pass as the contour at R − w
//! from it (marching squares), clipped where it would come nearer the walls than R + leave. Loops that cut nothing are
//! dropped; the rest are oriented for climb milling, simplified (Douglas–Peucker, h / 4) and swept into the cleared area.
//!
//! [`adaptive_passes`] → [`Adaptive`]; [`engagement_check`] re-simulates on its own raster; [`region_passes`] makes the
//! same passes on a raster the caller gives (0.16 MW.1804, one level of a 3D roughing).

use crate::cam_offset as o;
use crate::i18n::t;
use crate::js;
use crate::jv;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

type P2 = [f64; 2];
const INF: f64 = 1e20;

/// `dt1(f, n, d, v, z)`: 1-D squared distance transform (Felzenszwalb & Huttenlocher 2012) of f into d.
fn dt1(f: &[f64], n: usize, d: &mut [f64], v: &mut [i32], z: &mut [f64]) {
    let mut k: usize = 0;
    v[0] = 0;
    z[0] = -INF;
    z[1] = INF;
    for q in 1..n {
        let qf = q as f64;
        let mut s;
        loop {
            let p = v[k] as usize;
            let pf = p as f64;
            s = ((f[q] + qf * qf) - (f[p] + pf * pf)) / (2.0 * qf - 2.0 * pf);
            if s <= z[k] && k > 0 {
                k -= 1;
            } else {
                break;
            }
        }
        if s <= z[k] {
            v[0] = q as i32;
            z[0] = -INF;
            z[1] = INF;
            k = 0;
            continue;
        }
        k += 1;
        v[k] = q as i32;
        z[k] = s;
        z[k + 1] = INF;
    }
    k = 0;
    for (q, dq) in d.iter_mut().enumerate().take(n) {
        while z[k + 1] < q as f64 {
            k += 1;
        }
        let p = v[k] as usize;
        let dd = q as f64 - p as f64;
        *dq = dd * dd + f[p];
    }
}

/// `edt(src, cols, rows)`: Euclidean distance (in cells) from every cell to the nearest cell where src is set.
pub fn edt(src: &[u8], cols: usize, rows: usize) -> Vec<f64> {
    let n = cols.max(rows);
    let mut f = vec![0.0; n];
    let mut d = vec![0.0; n];
    let mut v = vec![0i32; n.max(2)];
    let mut z = vec![0.0; n + 2];
    let mut g = vec![0.0; cols * rows];
    for x in 0..cols {
        for y in 0..rows {
            f[y] = if src[y * cols + x] != 0 { 0.0 } else { INF };
        }
        dt1(&f, rows, &mut d, &mut v, &mut z);
        for y in 0..rows {
            g[y * cols + x] = d[y];
        }
    }
    for y in 0..rows {
        for x in 0..cols {
            f[x] = g[y * cols + x];
        }
        dt1(&f, cols, &mut d, &mut v, &mut z);
        for x in 0..cols {
            g[y * cols + x] = d[x].sqrt();
        }
    }
    g
}

/// The raster of a region: cell centres at `(x0 + x h, y0 + y h)`, inside mask, exact distance to the walls.
#[derive(Clone, Debug)]
pub struct Raster {
    pub h: f64,
    pub cols: usize,
    pub rows: usize,
    pub x0: f64,
    pub y0: f64,
    pub inside: Vec<u8>,
    pub wall: Vec<f64>,
}
impl Raster {
    fn at(&self, x: usize, y: usize) -> P2 {
        [self.x0 + x as f64 * self.h, self.y0 + y as f64 * self.h]
    }
}
struct Grid {
    h: f64,
    cols: usize,
    rows: usize,
    x0: f64,
    y0: f64,
}

fn raster_of(loops: &[Vec<Value>], _r: f64, h0: f64, max_cells: f64) -> Raster {
    let [bx0, by0, bx1, by1] = o::box_of_loops(loops);
    let w = bx1 - bx0;
    let hh = by1 - by0;
    let mut h = h0;
    while (w / h + 3.0) * (hh / h + 3.0) > max_cells {
        h *= 1.25;
    }
    let cols = ((w / h).ceil() + 3.0) as usize;
    let rows = ((hh / h).ceil() + 3.0) as usize;
    let x0 = bx0 - h;
    let y0 = by0 - h;
    let mut inside = vec![0u8; cols * rows];
    let mut wall = vec![0.0; cols * rows];
    for y in 0..rows {
        for x in 0..cols {
            let q = [x0 + x as f64 * h, y0 + y as f64 * h];
            let i = y * cols + x;
            inside[i] = u8::from(o::inside(loops, q));
            wall[i] = if inside[i] != 0 { o::dist_to_loops(q, loops, f64::NEG_INFINITY) } else { 0.0 };
        }
    }
    Raster { h, cols, rows, x0, y0, inside, wall }
}

/// Closed iso-contours {F = 0} of a cell-centre field (F > 0 outside the region of interest; the border is > 0), in cell units.
fn contours(f: &[f64], cols: usize, rows: usize) -> Vec<Vec<P2>> {
    let mut pts: HashMap<i64, P2> = HashMap::new();
    let mut adj: HashMap<i64, Vec<i64>> = HashMap::new();
    let mut adj_order: Vec<i64> = Vec::new();
    let ek = |x: usize, y: usize, dir: usize| ((y * cols + x) * 2 + dir) as i64;
    let mut cross = |pts: &mut HashMap<i64, P2>, x: usize, y: usize, dir: usize| -> i64 {
        let k = ek(x, y, dir);
        pts.entry(k).or_insert_with(|| {
            let a = f[y * cols + x];
            let b = if dir == 1 { f[(y + 1) * cols + x] } else { f[y * cols + x + 1] };
            let t = a / (a - b);
            if dir == 1 { [x as f64, y as f64 + t] } else { [x as f64 + t, y as f64] }
        });
        k
    };
    let mut link = |adj: &mut HashMap<i64, Vec<i64>>, a: i64, b: i64| {
        for (key, other) in [(a, b), (b, a)] {
            match adj.entry(key) {
                std::collections::hash_map::Entry::Occupied(mut e) => e.get_mut().push(other),
                std::collections::hash_map::Entry::Vacant(e) => {
                    e.insert(vec![other]);
                    adj_order.push(key);
                }
            }
        }
    };
    for y in 0..rows.saturating_sub(1) {
        for x in 0..cols.saturating_sub(1) {
            let v = [f[y * cols + x], f[y * cols + x + 1], f[(y + 1) * cols + x + 1], f[(y + 1) * cols + x]];
            let c = usize::from(v[0] <= 0.0)
                | (usize::from(v[1] <= 0.0) << 1)
                | (usize::from(v[2] <= 0.0) << 2)
                | (usize::from(v[3] <= 0.0) << 3);
            if c == 0 || c == 15 {
                continue;
            }
            // edges: bottom, right, top, left
            let mut e = |pts: &mut HashMap<i64, P2>, i: usize| -> i64 {
                match i {
                    0 => cross(pts, x, y, 0),
                    1 => cross(pts, x + 1, y, 1),
                    2 => cross(pts, x, y + 1, 0),
                    _ => cross(pts, x, y, 1),
                }
            };
            let single: Option<(usize, usize)> = match c {
                1 => Some((3, 0)),
                2 => Some((0, 1)),
                3 => Some((3, 1)),
                4 => Some((1, 2)),
                6 => Some((0, 2)),
                7 => Some((3, 2)),
                8 => Some((2, 3)),
                9 => Some((2, 0)),
                11 => Some((2, 1)),
                12 => Some((1, 3)),
                13 => Some((1, 0)),
                14 => Some((0, 3)),
                _ => None,
            };
            if let Some((a, b)) = single {
                let ka = e(&mut pts, a);
                let kb = e(&mut pts, b);
                link(&mut adj, ka, kb);
                continue;
            }
            let mid = (v[0] + v[1] + v[2] + v[3]) / 4.0;
            let pairs: [(usize, usize); 2] = if c == 5 {
                if mid <= 0.0 { [(3, 2), (1, 0)] } else { [(3, 0), (1, 2)] }
            } else if mid <= 0.0 {
                [(0, 3), (2, 1)]
            } else {
                [(0, 1), (2, 3)]
            };
            for (a, b) in pairs {
                let ka = e(&mut pts, a);
                let kb = e(&mut pts, b);
                link(&mut adj, ka, kb);
            }
        }
    }
    let mut out = Vec::new();
    let mut seen: HashSet<i64> = HashSet::new();
    for &start in &adj_order {
        if seen.contains(&start) {
            continue;
        }
        let mut lp: Vec<P2> = Vec::new();
        let mut prev: Option<i64> = None;
        let mut cur = start;
        for _ in 0..10_000_000 {
            seen.insert(cur);
            lp.push(pts[&cur]);
            let nx = adj.get(&cur).and_then(|l| l.iter().copied().find(|&k| Some(k) != prev && !seen.contains(&k)));
            let Some(nx) = nx else { break };
            prev = Some(cur);
            cur = nx;
        }
        if lp.len() >= 3 {
            out.push(lp);
        }
    }
    out
}

fn dp(lp: &[P2], keep: &mut [bool], a: usize, b: usize, tol: f64) {
    let mut worst = -1.0;
    let mut wi = 0usize;
    let (pa, pb) = (lp[a], lp[b]);
    let dx = pb[0] - pa[0];
    let dy = pb[1] - pa[1];
    let l0 = js::hypot2(dx, dy);
    let l = if l0 == 0.0 || l0.is_nan() { 1.0 } else { l0 };
    for i in a + 1..b {
        let d = ((lp[i][0] - pa[0]) * dy - (lp[i][1] - pa[1]) * dx).abs() / l;
        if d > worst {
            worst = d;
            wi = i;
        }
    }
    if worst > tol {
        keep[wi] = true;
        dp(lp, keep, a, wi, tol);
        dp(lp, keep, wi, b, tol);
    }
}

/// `simplify(loop, tol)`: Douglas–Peucker on a closed loop.
pub fn simplify(lp: &[P2], tol: f64) -> Vec<P2> {
    if lp.len() < 4 {
        return lp.to_vec();
    }
    let mut keep = vec![false; lp.len()];
    let mut far = 0usize;
    for (i, p) in lp.iter().enumerate() {
        if js::hypot2(p[0] - lp[0][0], p[1] - lp[0][1]) > js::hypot2(lp[far][0] - lp[0][0], lp[far][1] - lp[0][1]) {
            far = i;
        }
    }
    keep[0] = true;
    keep[far] = true;
    dp(lp, &mut keep, 0, far, tol);
    let mut tail: Vec<P2> = lp[far..].to_vec();
    tail.push(lp[0]);
    let mut keep2 = vec![false; tail.len()];
    let last = tail.len() - 1;
    dp(&tail, &mut keep2, 0, last, tol);
    let mut out: Vec<P2> = lp.iter().enumerate().filter(|(i, _)| keep[*i] && *i <= far).map(|(_, p)| *p).collect();
    for i in 1..tail.len() - 1 {
        if keep2[i] {
            out.push(tail[i]);
        }
    }
    out
}

/// Mark every cell within r of the polyline (closed when `closed`).
fn sweep(mask: &mut [u8], ras: &Grid, poly: &[P2], r: f64, closed: bool) {
    let (h, cols, rows, x0, y0) = (ras.h, ras.cols, ras.rows, ras.x0, ras.y0);
    let rr = r * r;
    let n = poly.len();
    let m = if closed { n } else { n.saturating_sub(1) };
    for i in 0..m {
        let a = poly[i];
        let b = poly[(i + 1) % n];
        let xa = js::max(0.0, ((js::min(a[0], b[0]) - r - x0) / h).floor());
        let xb = js::min(cols as f64 - 1.0, ((js::max(a[0], b[0]) + r - x0) / h).ceil());
        let ya = js::max(0.0, ((js::min(a[1], b[1]) - r - y0) / h).floor());
        let yb = js::min(rows as f64 - 1.0, ((js::max(a[1], b[1]) + r - y0) / h).ceil());
        if xa.is_nan() || xb.is_nan() || ya.is_nan() || yb.is_nan() {
            continue;
        }
        let dx = b[0] - a[0];
        let dy = b[1] - a[1];
        let l2 = dx * dx + dy * dy;
        let (xa, xb, ya, yb) = (xa as i64, xb as i64, ya as i64, yb as i64);
        for y in ya..=yb {
            for x in xa..=xb {
                let i2 = y as usize * cols + x as usize;
                if mask[i2] != 0 {
                    continue;
                }
                let px = x0 + x as f64 * h - a[0];
                let py = y0 + y as f64 * h - a[1];
                let t = if l2 > 0.0 { js::max(0.0, js::min(1.0, (px * dx + py * dy) / l2)) } else { 0.0 };
                let ex = px - t * dx;
                let ey = py - t * dy;
                if ex * ex + ey * ey <= rr {
                    mask[i2] = 1;
                }
            }
        }
    }
}

/// One stretch of a loop that cuts: its points and whether it is closed.
#[derive(Clone, Debug)]
pub struct Run {
    pub pts: Vec<P2>,
    pub closed: bool,
}

/// `engagedRuns(lp, engaged, ext)`: the stretches of a closed loop where `engaged(p)` holds, each carried on `ext` mm
/// into the air at both ends.
pub fn engaged_runs(lp: &[P2], engaged: &dyn Fn(P2) -> bool, ext: f64) -> Vec<Run> {
    let n = lp.len();
    let e: Vec<bool> = lp.iter().map(|&p| engaged(p)).collect();
    if e.iter().all(|&b| b) {
        return vec![Run { pts: lp.to_vec(), closed: true }];
    }
    let seg_l: Vec<f64> = (0..n).map(|i| js::hypot2(lp[(i + 1) % n][0] - lp[i][0], lp[(i + 1) % n][1] - lp[i][1])).collect();
    let mut on = e.clone();
    for i in 0..n {
        if !e[i] {
            continue;
        }
        let mut d = 0.0;
        for k in 1..n {
            d += seg_l[(i + k - 1) % n];
            if d > ext {
                break;
            }
            on[(i + k) % n] = true;
        }
        let mut d = 0.0;
        for k in 1..n {
            d += seg_l[(i + n - k) % n];
            if d > ext {
                break;
            }
            on[(i + n - k) % n] = true;
        }
    }
    if on.iter().all(|&b| b) {
        return vec![Run { pts: lp.to_vec(), closed: true }];
    }
    let start = on.iter().position(|&v| !v).unwrap_or(0);
    let mut runs = Vec::new();
    let mut cur: Option<Vec<P2>> = None;
    for k in 1..=n {
        let i = (start + k) % n;
        if on[i] {
            cur.get_or_insert_with(Vec::new).push(lp[i]);
        } else if let Some(c) = cur.take() {
            if c.len() >= 2 {
                runs.push(Run { pts: c, closed: false });
            }
        }
    }
    if let Some(c) = cur {
        if c.len() >= 2 {
            runs.push(Run { pts: c, closed: false });
        }
    }
    runs
}

/// What `adaptivePasses` takes beyond the loops (`{ R, w, leave = 0, helixR = null, h = null, maxCells = 300000, entry = null }`).
#[derive(Clone, Debug)]
pub struct AdaptiveOpts {
    pub r: f64,
    pub w: f64,
    pub leave: f64,
    pub helix_r: Option<f64>,
    pub h: Option<f64>,
    pub max_cells: f64,
    /// A hole already drilled there: `(centre, radius)`.
    pub entry: Option<(P2, f64)>,
}
impl AdaptiveOpts {
    pub fn new(r: f64, w: f64) -> Self {
        AdaptiveOpts { r, w, leave: 0.0, helix_r: None, h: None, max_cells: 300_000.0, entry: None }
    }
}

/// What `adaptivePasses` answers.
#[derive(Clone, Debug)]
pub struct Adaptive {
    pub passes: Vec<Vec<P2>>,
    pub closed: Vec<bool>,
    /// `down` or `up`, before each pass but the first.
    pub links: Vec<&'static str>,
    pub first_link: Option<&'static str>,
    pub entry_c: P2,
    pub entry_r: f64,
    pub cell: f64,
    pub stats_passes: usize,
    pub stats_rows: usize,
    pub stats_cols: usize,
    pub stats_leftover: f64,
}

struct Made {
    lp: Vec<P2>,
    closed: bool,
    iter: usize,
    dm: Rc<Vec<f64>>,
}

fn jround(x: f64) -> f64 {
    js::round(x)
}
fn in_grid(x: f64, y: f64, cols: usize, rows: usize) -> bool {
    x >= 0.0 && y >= 0.0 && x < cols as f64 && y < rows as f64
}

/// `adaptivePasses(loops, opts)`. Errors are the JS's messages.
pub fn adaptive_passes(loops: &[Vec<Value>], op: &AdaptiveOpts) -> Result<Adaptive, String> {
    let (r, w, leave) = (op.r, op.w, op.leave);
    if !(r > 0.0) || !(w > 0.0) || !(w < r) {
        return Err("adaptive: R > 0 and 0 < w < R.".to_string());
    }
    let h_in = match op.h {
        Some(h) if h != 0.0 && !h.is_nan() => h,
        _ => r / 12.0,
    };
    let ras = raster_of(loops, r, h_in, op.max_cells);
    let (cols, rows) = (ras.cols, ras.rows);
    let cell = ras.h;
    let reach = r + leave;
    let margin = 0.5 * cell;
    let n = cols * rows;
    let mut allowed = vec![0u8; n];
    let mut best: i64 = -1;
    for i in 0..n {
        if ras.inside[i] != 0 && ras.wall[i] >= reach + margin {
            allowed[i] = 1;
            if best < 0 || ras.wall[i] > ras.wall[best as usize] {
                best = i as i64;
            }
        }
    }
    if best < 0 {
        return Err(t("cam.adaptive.err.fit", &[]));
    }
    let bu = best as usize;
    let (c, er) = match op.entry {
        Some((c, _)) => (c, 0.0),
        None => (ras.at(bu % cols, bu / cols), js::min(op.helix_r.unwrap_or(r / 2.0), js::max(0.0, ras.wall[bu] - reach - margin))),
    };
    let grid = Grid { h: cell, cols, rows, x0: ras.x0, y0: ras.y0 };
    let mut cleared = vec![0u8; n];
    sweep(&mut cleared, &grid, &[c, c], op.entry.map(|e| e.1).unwrap_or(r + er), false);
    let d_allowed = edt(&allowed, cols, rows);
    let mut reachable = vec![0u8; n];
    for i in 0..n {
        reachable[i] = u8::from(ras.inside[i] != 0 && d_allowed[i] * cell <= r);
    }
    let mut passes: Vec<Made> = Vec::new();
    let mut fv = vec![0.0; n];
    for iter in 0..5000usize {
        let mut mat = vec![0u8; n];
        let mut left = 0usize;
        for i in 0..n {
            if reachable[i] != 0 && cleared[i] == 0 {
                mat[i] = 1;
                left += 1;
            }
        }
        if left == 0 {
            break;
        }
        let dm = Rc::new(edt(&mat, cols, rows));
        for i in 0..n {
            fv[i] = if allowed[i] != 0 { (r - w) - dm[i] * cell } else { js::max(1.0, (reach + margin) - ras.wall[i]) + cell };
        }
        let found: Vec<Vec<P2>> = contours(&fv, cols, rows)
            .into_iter()
            .map(|l| l.into_iter().map(|[x, y]| [ras.x0 + x * cell, ras.y0 + y * cell]).collect())
            .collect();
        let mut cut = 0;
        let dm2 = Rc::clone(&dm);
        let engaged_at = move |p: P2| -> bool {
            let x = jround((p[0] - ras.x0) / cell);
            let y = jround((p[1] - ras.y0) / cell);
            in_grid(x, y, cols, rows) && dm2[y as usize * cols + x as usize] * cell <= r - w + 1.5 * cell
        };
        for lp0 in found {
            let engaged = lp0.iter().filter(|&&p| engaged_at(p)).count();
            if (engaged as f64) < js::max(2.0, 0.02 * lp0.len() as f64) {
                continue;
            }
            let mut lp = simplify(&lp0, cell / 4.0);
            let a = lp[0];
            let b = lp[1];
            let nx = b[1] - a[1];
            let ny = -(b[0] - a[0]);
            let nl0 = js::hypot2(nx, ny);
            let nl = if nl0 == 0.0 || nl0.is_nan() { 1.0 } else { nl0 };
            let q = [(a[0] + b[0]) / 2.0 + nx / nl * cell, (a[1] + b[1]) / 2.0 + ny / nl * cell];
            let xi = jround((q[0] - ras.x0) / cell);
            let yi = jround((q[1] - ras.y0) / cell);
            if in_grid(xi, yi, cols, rows) && fv[yi as usize * cols + xi as usize] <= 0.0 {
                lp.reverse();
            }
            // never nearer the walls than R + leave (the raster's interpolation): nudge such points inward
            let lp: Vec<P2> = lp
                .into_iter()
                .map(|p| {
                    let d = o::dist_to_loops(p, loops, f64::NEG_INFINITY);
                    if d >= reach {
                        return p;
                    }
                    let mut near: Option<Value> = None;
                    for pr in loops.iter().flatten() {
                        let cq = o::closest_on_prim(p, pr);
                        if near.as_ref().is_none_or(|bq| jv::n(&cq, "d") < jv::n(bq, "d")) {
                            near = Some(cq);
                        }
                    }
                    let np = near.as_ref().map(|q| pk(q, "p")).unwrap_or([f64::NAN, f64::NAN]);
                    let ux = p[0] - np[0];
                    let uy = p[1] - np[1];
                    let ul0 = js::hypot2(ux, uy);
                    let ul = if ul0 == 0.0 || ul0.is_nan() { 1.0 } else { ul0 };
                    [np[0] + ux / ul * (reach + 1e-6), np[1] + uy / ul * (reach + 1e-6)]
                })
                .collect();
            for run in engaged_runs(&lp, &engaged_at, 2.0) {
                sweep(&mut cleared, &grid, &run.pts, r, run.closed);
                passes.push(Made { lp: run.pts, closed: run.closed, iter, dm: Rc::clone(&dm) });
            }
            cut += 1;
        }
        if cut == 0 {
            break;
        }
    }
    // order: pass by pass as made; within one round of passes, nearest-next; each loop starts at its point nearest the tool
    let mut order: Vec<(Vec<P2>, bool, Rc<Vec<f64>>)> = Vec::new();
    let mut used = vec![false; passes.len()];
    let mut pos = [c[0] + er, c[1]];
    while order.len() < passes.len() {
        let it = passes.iter().enumerate().filter(|(i, _)| !used[*i]).map(|(_, q)| q.iter).min().unwrap_or(0);
        let mut bi: i64 = -1;
        let mut bj = 0usize;
        let mut bd = f64::INFINITY;
        for (i, q) in passes.iter().enumerate() {
            if used[i] || q.iter != it {
                continue;
            }
            let cand: &[P2] = if q.closed { &q.lp } else { &q.lp[..1] };
            for (j, p) in cand.iter().enumerate() {
                let d = js::hypot2(p[0] - pos[0], p[1] - pos[1]);
                if d < bd {
                    bd = d;
                    bi = i as i64;
                    bj = j;
                }
            }
        }
        if bi < 0 {
            return Err("adaptive: a pass of no points".to_string());
        }
        used[bi as usize] = true;
        let q = &passes[bi as usize];
        let rot: Vec<P2> = if q.closed { q.lp[bj..].iter().chain(q.lp[..bj].iter()).copied().collect() } else { q.lp.clone() };
        pos = if q.closed { rot[0] } else { rot[rot.len() - 1] };
        order.push((rot, q.closed, Rc::clone(&q.dm)));
    }
    let mut links: Vec<&'static str> = Vec::new();
    let mut from = [c[0] + er, c[1]];
    for (pts, closed, grid_dm) in &order {
        let to = pts[0];
        let nn = js::max(1.0, (js::hypot2(to[0] - from[0], to[1] - from[1]) / (cell / 2.0)).ceil()) as usize;
        let mut down = true;
        let mut k = 1;
        while k < nn && down {
            let kf = k as f64 / nn as f64;
            let p = [from[0] + (to[0] - from[0]) * kf, from[1] + (to[1] - from[1]) * kf];
            let x = jround((p[0] - ras.x0) / cell);
            let y = jround((p[1] - ras.y0) / cell);
            if o::dist_to_loops(p, loops, f64::NEG_INFINITY) < reach - 1e-9
                || !o::inside(loops, p)
                || !in_grid(x, y, cols, rows)
                || grid_dm[y as usize * cols + x as usize] * cell < r - w
            {
                down = false;
            }
            k += 1;
        }
        links.push(if down { "down" } else { "up" });
        from = if *closed { pts[0] } else { pts[pts.len() - 1] };
    }
    let leftover = (0..n).filter(|&i| reachable[i] != 0 && cleared[i] == 0).count();
    Ok(Adaptive {
        stats_passes: order.len(),
        passes: order.iter().map(|q| q.0.clone()).collect(),
        closed: order.iter().map(|q| q.1).collect(),
        first_link: links.first().copied(),
        links: links.iter().skip(1).copied().collect(),
        entry_c: c,
        entry_r: er,
        cell,
        stats_rows: rows,
        stats_cols: cols,
        stats_leftover: leftover as f64 * cell * cell,
    })
}

fn pk(v: &Value, k: &str) -> P2 {
    let a = jv::arr(v.get(k));
    let g = |i: usize| a.get(i).and_then(|x| jv::as_num(Some(x))).unwrap_or(f64::NAN);
    [g(0), g(1)]
}

/// What `engagementCheck` takes: `{ R, entry, passes, closed, links, leave, finish }` and the raster cell `h`.
#[derive(Clone, Debug)]
pub struct CheckIn<'a> {
    pub r: f64,
    pub entry_c: P2,
    pub entry_r: f64,
    pub passes: &'a [Vec<P2>],
    pub closed: Option<&'a [bool]>,
    pub links: Option<&'a [&'a str]>,
    pub leave: f64,
    pub finish: &'a [Vec<Value>],
    /// `h`: the raster cell (the JS default is R / 20).
    pub h: Option<f64>,
}

/// What `engagementCheck` answers.
#[derive(Clone, Debug)]
pub struct Check {
    pub angle: f64,
    pub width: f64,
    pub mean_angle: f64,
    pub uncut: f64,
    pub gouge: f64,
    /// `{ pass, p }` of the largest engagement.
    pub at: Option<(usize, P2)>,
    pub path_len: f64,
    pub in_cut: f64,
}

struct Sim<'a> {
    cols: usize,
    rows: usize,
    x0: f64,
    y0: f64,
    cell: f64,
    r: f64,
    mat: Vec<u8>,
    rim: &'a [P2],
    rr: f64,
    angle: f64,
    sum_a: f64,
    n_a: f64,
    at: Option<(usize, P2)>,
    in_cut: f64,
    path_len: f64,
}
impl Sim<'_> {
    fn clear_disk(&mut self, p: P2, r: f64) -> f64 {
        let mut n = 0usize;
        let xa = js::max(0.0, ((p[0] - r - self.x0) / self.cell).floor());
        let xb = js::min(self.cols as f64 - 1.0, ((p[0] + r - self.x0) / self.cell).ceil());
        let ya = js::max(0.0, ((p[1] - r - self.y0) / self.cell).floor());
        let yb = js::min(self.rows as f64 - 1.0, ((p[1] + r - self.y0) / self.cell).ceil());
        if xa.is_nan() || xb.is_nan() || ya.is_nan() || yb.is_nan() {
            return 0.0;
        }
        for y in ya as i64..=yb as i64 {
            for x in xa as i64..=xb as i64 {
                let i = y as usize * self.cols + x as usize;
                if self.mat[i] == 0 {
                    continue;
                }
                let dx = self.x0 + x as f64 * self.cell - p[0];
                let dy = self.y0 + y as f64 * self.cell - p[1];
                if dx * dx + dy * dy <= r * r {
                    self.mat[i] = 0;
                    n += 1;
                }
            }
        }
        n as f64 * self.cell * self.cell
    }
    fn in_mat(&self, q: P2) -> bool {
        let x = jround((q[0] - self.x0) / self.cell);
        let y = jround((q[1] - self.y0) / self.cell);
        in_grid(x, y, self.cols, self.rows) && self.mat[y as usize * self.cols + x as usize] == 1
    }
    fn along(&mut self, a: P2, b: P2, pi: usize) {
        let l = js::hypot2(b[0] - a[0], b[1] - a[1]);
        let n = js::max(1.0, (l / self.cell).ceil()) as usize;
        for k in 1..=n {
            let kf = k as f64 / n as f64;
            let p = [a[0] + (b[0] - a[0]) * kf, a[1] + (b[1] - a[1]) * kf];
            let mut m = 0usize;
            for i in 0..self.rim.len() {
                let q = [p[0] + self.rim[i][0] * self.rr, p[1] + self.rim[i][1] * self.rr];
                if self.in_mat(q) {
                    m += 1;
                }
            }
            let ang = 360.0 * m as f64 / self.rim.len() as f64;
            if ang > self.angle {
                self.angle = ang;
                self.at = Some((pi, p));
            }
            self.sum_a += ang;
            self.n_a += 1.0;
            if ang > 0.0 {
                self.in_cut += l / n as f64;
            }
            self.path_len += l / n as f64;
            let r = self.r;
            self.clear_disk(p, r);
        }
    }
}

/// `engagementCheck(loops, {...}, {h})`: re-simulate the passes on a separate, finer raster: the engagement (material
/// area removed per mm of path) and what is left.
pub fn engagement_check(loops: &[Vec<Value>], c: &CheckIn) -> Check {
    let r = c.r;
    let ras = raster_of(loops, r, c.h.unwrap_or(r / 20.0), 2e6);
    let (cols, rows) = (ras.cols, ras.rows);
    let cell = ras.h;
    let n = cols * rows;
    let mut allowed = vec![0u8; n];
    for i in 0..n {
        allowed[i] = u8::from(ras.inside[i] != 0 && ras.wall[i] >= r + c.leave);
    }
    let da = edt(&allowed, cols, rows);
    let mat: Vec<u8> = (0..n).map(|i| u8::from(ras.inside[i] != 0)).collect();
    const NR: usize = 360;
    let rim: Vec<P2> = (0..NR)
        .map(|k| [(2.0 * std::f64::consts::PI * k as f64 / NR as f64).cos(), (2.0 * std::f64::consts::PI * k as f64 / NR as f64).sin()])
        .collect();
    let mut sim = Sim {
        cols,
        rows,
        x0: ras.x0,
        y0: ras.y0,
        cell,
        r,
        mat,
        rim: &rim,
        rr: r - cell,
        angle: 0.0,
        sum_a: 0.0,
        n_a: 0.0,
        at: None,
        in_cut: 0.0,
        path_len: 0.0,
    };
    sim.clear_disk(c.entry_c, r + c.entry_r);
    let mut gouge = f64::INFINITY;
    let mut pos = [c.entry_c[0] + c.entry_r, c.entry_c[1]];
    for (pi, lp) in c.passes.iter().enumerate() {
        let is_closed = c.closed.map(|cl| cl.get(pi).copied().unwrap_or(false)).unwrap_or(true);
        let up = c.links.is_some_and(|l| pi > 0 && l.get(pi - 1).copied() == Some("up"));
        if !up {
            sim.along(pos, lp[0], pi);
        } else {
            sim.clear_disk(lp[0], r);
        }
        let cnt = if is_closed { lp.len() } else { lp.len() - 1 };
        for i in 0..cnt {
            let a = lp[i];
            let b = lp[(i + 1) % lp.len()];
            gouge = js::min(gouge, o::dist_to_loops(a, loops, f64::NEG_INFINITY) - r - c.leave);
            sim.along(a, b, pi);
        }
        pos = if is_closed { lp[0] } else { lp[lp.len() - 1] };
    }
    for wl in c.finish {
        for pr in wl {
            let nn = js::max(1.0, (o::length_of(pr) / (cell / 2.0)).ceil()) as usize;
            for k in 0..=nn {
                sim.clear_disk(o::point_at(pr, k as f64 / nn as f64), r);
            }
        }
    }
    let uncut = (0..n).filter(|&i| sim.mat[i] != 0 && da[i] * cell <= r - 1.5 * cell).count();
    Check {
        angle: sim.angle,
        width: r * (1.0 - (js::min(180.0, sim.angle) * std::f64::consts::PI / 180.0).cos()),
        mean_angle: if sim.n_a != 0.0 { sim.sum_a / sim.n_a } else { 0.0 },
        uncut: uncut as f64 * cell * cell,
        gouge,
        at: sim.at,
        path_len: sim.path_len,
        in_cut: sim.in_cut,
    }
}

/// The raster `regionPasses` is given: point (i, j) is at `(x0 + i cell, y0 + j cell)`; `allowed` = where the tool
/// CENTRE may be; `cleared` = where there is nothing to cut.
#[derive(Clone, Debug)]
pub struct RegionRaster {
    pub cols: usize,
    pub rows: usize,
    pub cell: f64,
    pub x0: f64,
    pub y0: f64,
    pub allowed: Vec<u8>,
    pub cleared: Vec<u8>,
}

/// One connected region's passes.
#[derive(Clone, Debug)]
pub struct Region {
    pub passes: Vec<Vec<P2>>,
    pub closed: Vec<bool>,
    pub down: Vec<bool>,
    /// None: the tool can go down in the open; else the centre and the helix radius there (0: none).
    pub entry: Option<(P2, f64)>,
    /// `[cx0, cy0, W, H]` in cells of the caller's raster.
    pub box_: [i64; 4],
}

/// A region too narrow to work in this way (fewer than two cells of room).
#[derive(Clone, Debug)]
pub struct Tight {
    pub box_: [i64; 4],
    pub mask: Vec<u8>,
    pub area: f64,
}

/// What `regionPasses` answers.
#[derive(Clone, Debug)]
pub struct Regions {
    pub regions: Vec<Region>,
    pub tight: Vec<Tight>,
    pub leftover: f64,
}

/// `regionPasses(ras, { R, w, helixR })`; `helix_r` None = R / 2.
pub fn region_passes(ras: &RegionRaster, r: f64, w: f64, helix_r: Option<f64>) -> Result<Regions, String> {
    if !(r > 0.0) || !(w > 0.0) || !(w < r) {
        return Err("adaptive: R > 0 and 0 < w < R.".to_string());
    }
    let helix_r = helix_r.unwrap_or(r / 2.0);
    let (cols, rows, cell) = (ras.cols as i64, ras.rows as i64, ras.cell);
    let n = (cols * rows) as usize;
    let mut seen = vec![0u8; n];
    let mut out = Regions { regions: Vec::new(), tight: Vec::new(), leftover: 0.0 };
    let rk = (r / cell).ceil() as i64;
    let pad = rk + 3;
    for s in 0..n {
        if seen[s] != 0 || ras.allowed[s] == 0 {
            continue;
        }
        let mut cells: Vec<usize> = vec![s];
        seen[s] = 1;
        let (mut ax, mut ay, mut bx, mut by) = (cols, rows, 0i64, 0i64);
        let mut q = 0;
        while q < cells.len() {
            let k = cells[q] as i64;
            let i = k % cols;
            let j = (k - i) / cols;
            ax = ax.min(i);
            bx = bx.max(i);
            ay = ay.min(j);
            by = by.max(j);
            for dj in -1..=1 {
                for di in -1..=1 {
                    let a = i + di;
                    let b = j + dj;
                    if a >= 0 && b >= 0 && a < cols && b < rows {
                        let m = (b * cols + a) as usize;
                        if seen[m] == 0 && ras.allowed[m] != 0 {
                            seen[m] = 1;
                            cells.push(m);
                        }
                    }
                }
            }
            q += 1;
        }
        let cx0 = ax - pad;
        let cy0 = ay - pad;
        let ww = bx - ax + 1 + 2 * pad;
        let hh = by - ay + 1 + 2 * pad;
        let nn = (ww * hh) as usize;
        let mut mine = vec![0u8; nn];
        let mut done = vec![0u8; nn];
        for &k in &cells {
            let k = k as i64;
            let i = k % cols;
            let j = (k - i) / cols;
            mine[((j - cy0) * ww + (i - cx0)) as usize] = 1;
        }
        for y in 0..hh {
            for x in 0..ww {
                let i = x + cx0;
                let j = y + cy0;
                done[(y * ww + x) as usize] =
                    u8::from(i < 0 || j < 0 || i >= cols || j >= rows || ras.cleared[(j * cols + i) as usize] != 0);
            }
        }
        let d_mine = edt(&mine, ww as usize, hh as usize);
        let mut reach = vec![0u8; nn];
        let mut todo = 0usize;
        for k in 0..nn {
            if done[k] == 0 && d_mine[k] * cell <= r - 0.5 * cell {
                reach[k] = 1;
                todo += 1;
            }
        }
        if todo == 0 {
            continue;
        }
        let not: Vec<u8> = mine.iter().map(|&m| u8::from(m == 0)).collect();
        let room = edt(&not, ww as usize, hh as usize);
        let mut best: i64 = -1;
        for k in 0..nn {
            if mine[k] != 0 && (best < 0 || room[k] > room[best as usize]) {
                best = k as i64;
            }
        }
        let box_ = [cx0, cy0, ww, hh];
        let bu = best.max(0) as usize;
        if room[bu] < 2.0 {
            out.tight.push(Tight { box_, mask: mine, area: todo as f64 * cell * cell });
            continue;
        }
        let local = Grid { h: cell, cols: ww as usize, rows: hh as usize, x0: ras.x0 + cx0 as f64 * cell, y0: ras.y0 + cy0 as f64 * cell };
        let at = |k: usize| -> P2 { [local.x0 + (k % ww as usize) as f64 * cell, local.y0 + (k / ww as usize) as f64 * cell] };
        let mut mat = vec![0u8; nn];
        let mat_now = |mat: &mut Vec<u8>, done: &[u8]| -> usize {
            let mut left = 0;
            for k in 0..nn {
                mat[k] = u8::from(reach[k] != 0 && done[k] == 0);
                left += mat[k] as usize;
            }
            left
        };
        mat_now(&mut mat, &done);
        let mut dm = edt(&mat, ww as usize, hh as usize);
        let mut open: i64 = -1;
        let mut k = 0;
        while k < nn && open < 0 {
            if mine[k] != 0 && dm[k] * cell > r + cell {
                open = k as i64;
            }
            k += 1;
        }
        let mut entry: Option<(P2, f64)> = None;
        let mut pos: P2;
        if open < 0 {
            let er = js::max(0.0, js::min(helix_r, (room[bu] - 1.5) * cell));
            let ec = at(bu);
            entry = Some((ec, er));
            sweep(&mut done, &local, &[ec, ec], r + er, false);
            pos = [ec[0] + er, ec[1]];
        } else {
            pos = at(open as usize);
        }
        struct MadeR {
            pts: Vec<P2>,
            closed: bool,
            down: bool,
        }
        let mut made: Vec<MadeR> = Vec::new();
        let mut f = vec![0.0; nn];
        let mut last = f64::INFINITY;
        let mut still = 0;
        for _iter in 0..5000 {
            let left = mat_now(&mut mat, &done);
            if left == 0 {
                break;
            }
            if left as f64 >= last {
                still += 1;
                if still > 3 {
                    break;
                }
            } else {
                still = 0;
            }
            last = left as f64;
            dm = edt(&mat, ww as usize, hh as usize);
            for k in 0..nn {
                f[k] = if mine[k] != 0 { (r - w) - dm[k] * cell } else { 1.0 };
            }
            for x in 0..ww as usize {
                f[x] = 1.0 + f[x].abs();
                let l = (hh as usize - 1) * ww as usize + x;
                f[l] = 1.0 + f[l].abs();
            }
            let dmr = &dm;
            let near_at = |p: P2| -> bool {
                let x = jround((p[0] - local.x0) / cell);
                let y = jround((p[1] - local.y0) / cell);
                in_grid(x, y, ww as usize, hh as usize) && dmr[y as usize * ww as usize + x as usize] * cell <= r - w + 1.5 * cell
            };
            let mut cut = 0;
            let mut round: Vec<Run> = Vec::new();
            for l in contours(&f, ww as usize, hh as usize) {
                let lp0: Vec<P2> = l.into_iter().map(|[x, y]| [local.x0 + x * cell, local.y0 + y * cell]).collect();
                let engaged = lp0.iter().filter(|&&p| near_at(p)).count();
                if (engaged as f64) < js::max(2.0, 0.02 * lp0.len() as f64) {
                    continue;
                }
                let mut lp = simplify(&lp0, cell / 4.0);
                if lp.len() < 2 {
                    continue;
                }
                let a = lp[0];
                let b = lp[1];
                let nx = b[1] - a[1];
                let ny = -(b[0] - a[0]);
                let nl0 = js::hypot2(nx, ny);
                let nl = if nl0 == 0.0 || nl0.is_nan() { 1.0 } else { nl0 };
                let xi = jround((((a[0] + b[0]) / 2.0 + nx / nl * cell) - local.x0) / cell);
                let yi = jround((((a[1] + b[1]) / 2.0 + ny / nl * cell) - local.y0) / cell);
                if in_grid(xi, yi, ww as usize, hh as usize) && f[yi as usize * ww as usize + xi as usize] <= 0.0 {
                    lp.reverse();
                }
                for run in engaged_runs(&lp, &near_at, 2.0) {
                    round.push(run);
                }
                cut += 1;
            }
            if cut == 0 {
                break;
            }
            while !round.is_empty() {
                let mut bi = 0usize;
                let mut bj = 0usize;
                let mut bd = f64::INFINITY;
                for (i, q) in round.iter().enumerate() {
                    let cand: &[P2] = if q.closed { &q.pts } else { &q.pts[..1] };
                    for (j, p) in cand.iter().enumerate() {
                        let d = js::hypot2(p[0] - pos[0], p[1] - pos[1]);
                        if d < bd {
                            bd = d;
                            bi = i;
                            bj = j;
                        }
                    }
                }
                let q = round.remove(bi);
                let pts: Vec<P2> = if q.closed { q.pts[bj..].iter().chain(q.pts[..bj].iter()).copied().collect() } else { q.pts.clone() };
                let to = pts[0];
                let steps = js::max(1.0, (js::hypot2(to[0] - pos[0], to[1] - pos[1]) / (cell / 2.0)).ceil()) as usize;
                let mut down = true;
                let mut k = 1;
                while k <= steps && down {
                    let kf = k as f64 / steps as f64;
                    let x = jround((pos[0] + (to[0] - pos[0]) * kf - local.x0) / cell);
                    let y = jround((pos[1] + (to[1] - pos[1]) * kf - local.y0) / cell);
                    if !in_grid(x, y, ww as usize, hh as usize)
                        || mine[y as usize * ww as usize + x as usize] == 0
                        || dmr[y as usize * ww as usize + x as usize] * cell < r - w
                    {
                        down = false;
                    }
                    k += 1;
                }
                sweep(&mut done, &local, &pts, r, q.closed);
                pos = if q.closed { pts[0] } else { pts[pts.len() - 1] };
                made.push(MadeR { pts, closed: q.closed, down });
            }
        }
        out.leftover += mat_now(&mut mat, &done) as f64 * cell * cell;
        out.regions.push(Region {
            passes: made.iter().map(|q| q.pts.clone()).collect(),
            closed: made.iter().map(|q| q.closed).collect(),
            down: made.iter().map(|q| q.down).collect(),
            entry,
            box_,
        });
    }
    Ok(out)
}
