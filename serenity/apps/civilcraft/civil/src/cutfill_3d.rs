//! cutfill-3d.js (FX.1092): the 3D view's "Cut and fill" colors, exact to the two surfaces — the pure helpers: [`RegionTester`]
//! (point-in-polygons with the edges bucketed by row), [`outside_of`] (the part of a convex polygon outside a triangle, as convex
//! pieces) and [`half_plane`] (Sutherland–Hodgman against one edge), with the limits of the exact way. `cutFillMeshes` itself walks
//! the pieces of the Volume tool ([`crate::surface_volume::walk_pieces`]: the prism method with a callback per piece) and is
//! [`cut_fill_meshes`].

use crate::js::{max, min};
use crate::tin::Surface;

/// The exact way is used only up to this many triangles in the two surfaces together.
pub const EXACT_MAX_TRIANGLES: usize = 400_000;
/// ... and up to this many pieces (a piece is one triangle laid over one triangle).
pub const EXACT_MAX_PIECES: usize = 1_200_000;
/// The depth written where a vertex has no color.
pub const OUTSIDE: f64 = 1e9;

struct Poly {
    x0: f64,
    x1: f64,
    y0: f64,
    y1: f64,
    n: usize,
    h: f64,
    rows: Vec<Vec<f64>>,
}
/// `regionTester(regions)`: point-in-polygons with the edges bucketed by row (regions = `[[(x, y)…]…]`).
pub struct RegionTester {
    polys: Vec<Poly>,
}
/// `regionTester(regions)`.
pub fn region_tester(regions: &[Vec<(f64, f64)>]) -> RegionTester {
    RegionTester::new(regions)
}
impl RegionTester {
    pub fn new(regions: &[Vec<(f64, f64)>]) -> RegionTester {
        let polys = regions
            .iter()
            .filter(|r| r.len() >= 3)
            .map(|r| {
                let (mut y0, mut y1, mut x0, mut x1) = (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
                for p in r {
                    y0 = min(y0, p.1);
                    y1 = max(y1, p.1);
                    x0 = min(x0, p.0);
                    x1 = max(x1, p.0);
                }
                let n = max(1.0, min(512.0, (r.len() as f64 / 4.0).ceil())) as usize;
                let hh = (y1 - y0) / n as f64;
                let h = if hh == 0.0 || hh.is_nan() { 1.0 } else { hh };
                let mut rows: Vec<Vec<f64>> = vec![Vec::new(); n];
                let mut j = r.len() - 1;
                for i in 0..r.len() {
                    let (a, b) = (r[i], r[j]);
                    let lo = max(0.0, ((min(a.1, b.1) - y0) / h).floor());
                    let hi = min(n as f64 - 1.0, ((max(a.1, b.1) - y0) / h).floor());
                    if lo.is_finite() && hi.is_finite() {
                        let mut k = lo as usize;
                        while (k as f64) <= hi {
                            rows[k].extend_from_slice(&[a.0, a.1, b.0, b.1]);
                            k += 1;
                        }
                    }
                    j = i;
                }
                Poly { x0, x1, y0, y1, n, h, rows }
            })
            .collect();
        RegionTester { polys }
    }
    /// Whether (x, y) is inside any of the regions.
    pub fn contains(&self, x: f64, y: f64) -> bool {
        for p in &self.polys {
            if x < p.x0 || x > p.x1 || y < p.y0 || y > p.y1 {
                continue;
            }
            let k = min(p.n as f64 - 1.0, ((y - p.y0) / p.h).floor());
            if !k.is_finite() || k < 0.0 {
                continue;
            }
            let Some(row) = p.rows.get(k as usize) else { continue };
            let mut o = false;
            for e in row.as_chunks::<4>().0 {
                let (ax, ay, bx, by) = (e[0], e[1], e[2], e[3]);
                if (ay > y) != (by > y) && x < ((bx - ax) * (y - ay)) / (by - ay) + ax {
                    o = !o;
                }
            }
            if o {
                return true;
            }
        }
        false
    }
}

/// `halfPlane(poly, ax, ay, bx, by, keepLeft)`: Sutherland–Hodgman against one edge a→b: the part on its left (`keep_left`) or right,
/// `None` when fewer than three corners are left. `poly` is `[x, y, …]`.
pub fn half_plane(poly: &[f64], ax: f64, ay: f64, bx: f64, by: f64, keep_left: bool) -> Option<Vec<f64>> {
    let (ex, ey) = (bx - ax, by - ay);
    let n = poly.len() / 2;
    let sg = if keep_left { 1.0 } else { -1.0 };
    let mut out: Vec<f64> = Vec::new();
    for i in 0..n {
        let j = (i + 1) % n;
        let (px, py, qx, qy) = (poly[2 * i], poly[2 * i + 1], poly[2 * j], poly[2 * j + 1]);
        let fp = sg * (ex * (py - ay) - ey * (px - ax));
        let fq = sg * (ex * (qy - ay) - ey * (qx - ax));
        if fp >= 0.0 {
            out.push(px);
            out.push(py);
        }
        if (fp > 0.0 && fq < 0.0) || (fp < 0.0 && fq > 0.0) {
            let u = fp / (fp - fq);
            out.push(px + (qx - px) * u);
            out.push(py + (qy - py) * u);
        }
    }
    (out.len() >= 6).then_some(out)
}

/// `outsideOf(poly, tri)`: the part of convex polygon `poly` (`[x, y, …]`) outside the counter-clockwise triangle `tri`, as convex
/// pieces (one per edge: outside it, inside the edges before).
pub fn outside_of(poly: &[f64], tri: &[f64; 6]) -> Vec<Vec<f64>> {
    let mut parts: Vec<Vec<f64>> = Vec::new();
    let mut cur: Option<Vec<f64>> = Some(poly.to_vec());
    for e in 0..3 {
        let Some(c) = cur.take().filter(|c| c.len() >= 6) else { break };
        let (ax, ay, bx, by) = (tri[2 * e], tri[2 * e + 1], tri[2 * ((e + 1) % 3)], tri[2 * ((e + 1) % 3) + 1]);
        if let Some(out) = half_plane(&c, ax, ay, bx, by, false) {
            parts.push(out);
        }
        cur = half_plane(&c, ax, ay, bx, by, true);
    }
    parts
}

/// One surface's drawn mesh: `positions`, `normals`, `colors` (3 per vertex), `depth` ([`OUTSIDE`] where no color) and `indices`.
#[derive(Debug, Clone, Default)]
pub struct CutFillMesh {
    pub positions: Vec<f32>,
    pub normals: Vec<f32>,
    pub colors: Vec<f32>,
    pub depth: Vec<f32>,
    pub indices: Vec<u32>,
}
/// What `cutFillMeshes` returns when it works.
#[derive(Debug, Clone)]
pub struct CutFillResult {
    pub eg: CutFillMesh,
    pub fg: CutFillMesh,
    pub pieces: usize,
    pub triangles: usize,
    pub cut: f64,
    pub fill: f64,
}
/// The options of `cutFillMeshes`: `origin` (the scene's local origin), `exag`, `regions` (the daylight outlines; empty = the whole
/// overlap is colored), `normals_eg` / `normals_fg` (9 numbers per triangle, [`crate::site3d_normals`]-style; `None` = straight up) and
/// `color_at` (depth → `[r, g, b]`).
pub struct CutFillOpts<'a> {
    pub origin: (f64, f64, f64),
    pub exag: f64,
    pub regions: &'a [Vec<(f64, f64)>],
    pub normals_eg: Option<&'a [f64]>,
    pub normals_fg: Option<&'a [f64]>,
    pub color_at: Option<&'a dyn Fn(f64) -> [f64; 3]>,
}
/// Why `cutFillMeshes` gave up (the caller then falls back to the grid picture).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CutFillWhy {
    NoSurface,
    Large(usize),
    Empty,
    Outline,
    Pieces(usize),
}
impl CutFillWhy {
    /// The JavaScript's `why` word.
    pub fn word(&self) -> &'static str {
        match self {
            CutFillWhy::NoSurface => "nosurface",
            CutFillWhy::Large(_) => "large",
            CutFillWhy::Empty => "empty",
            CutFillWhy::Outline => "outline",
            CutFillWhy::Pieces(_) => "pieces",
        }
    }
}

struct RTri {
    tri: [f64; 6],
    bx0: f64,
    bx1: f64,
    by0: f64,
    by1: f64,
}

fn g(v: &[f64], i: usize) -> f64 {
    v.get(i).copied().unwrap_or(f64::NAN)
}

/// `cutFillMeshes(eg, fg, opts)`: both surfaces as meshes colored by the exact cut and fill of every piece where one lies over the other.
/// Where a drawn triangle is not wholly covered by the other surface the whole triangle is drawn as it was, uncolored.
pub fn cut_fill_meshes(eg: Option<&Surface>, fg: Option<&Surface>, o: &CutFillOpts<'_>) -> Result<CutFillResult, CutFillWhy> {
    use crate::geo::P2;
    use crate::surface_volume::{PieceVisit, clip_tri, mesh_of, poly_area, triangulate_outline, walk_pieces};
    let (Some(eg), Some(fg)) = (eg, fg) else { return Err(CutFillWhy::NoSurface) };
    let n_t = eg.n_t + fg.n_t;
    if n_t > EXACT_MAX_TRIANGLES {
        return Err(CutFillWhy::Large(n_t));
    }
    let has_regions = !o.regions.is_empty();
    let mut rtris: Option<Vec<RTri>> = None;
    let mut middle: Option<RegionTester> = None;
    let mut store: Vec<f64> = Vec::new();
    let mut cov_a = vec![0.0f64; eg.n_t];
    let mut cov_b = vec![0.0f64; fg.n_t];
    let mut pieces = 0usize;
    let mut over = false;
    let regions = o.regions;
    let mut visit = |pc: &PieceVisit<'_>| {
        if over {
            return;
        }
        pieces += 1;
        if pieces > EXACT_MAX_PIECES {
            over = true;
            return;
        }
        if let Some(c) = cov_a.get_mut(pc.ta) {
            *c += pc.area;
        }
        if let Some(c) = cov_b.get_mut(pc.tb) {
            *c += pc.area;
        }
        let (cx, cy) = (pc.cx, pc.cy);
        let mut put = |poly: &[f64], ins: bool| {
            let n = poly.len() / 2;
            store.push(pc.ta as f64);
            store.push(pc.tb as f64);
            store.push(n as f64);
            for i in 0..n {
                let (x, y) = (g(poly, 2 * i), g(poly, 2 * i + 1));
                let za = pc.pa.z0 + pc.pa.gx * x + pc.pa.gy * y;
                let zb = pc.pb.z0 + pc.pb.gx * x + pc.pb.gy * y;
                store.push(x + cx);
                store.push(y + cy);
                store.push(if ins { zb - za } else { OUTSIDE });
                store.push(za);
                store.push(zb);
            }
        };
        let xy = pc.xy;
        if !has_regions {
            put(xy, true);
            return;
        }
        if rtris.is_none() {
            let mut rt: Vec<RTri> = Vec::new();
            let mut mid: Vec<Vec<(f64, f64)>> = Vec::new();
            let (mut a, mut b, mut c, mut d) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
            for poly in regions {
                for q in poly {
                    a = min(a, q.0);
                    b = min(b, q.1);
                    c = max(c, q.0);
                    d = max(d, q.1);
                }
            }
            let scale = max(1.0, max(c - a, d - b));
            for poly in regions {
                let pts: Vec<P2> = poly.iter().map(|q| P2 { x: q.0 - cx, y: q.1 - cy }).collect();
                match triangulate_outline(&pts, scale) {
                    None => mid.push(poly.clone()),
                    Some(tr) => {
                        for t in tr {
                            rt.push(RTri {
                                bx0: min(t[0], min(t[2], t[4])),
                                bx1: max(t[0], max(t[2], t[4])),
                                by0: min(t[1], min(t[3], t[5])),
                                by1: max(t[1], max(t[3], t[5])),
                                tri: t,
                            });
                        }
                    }
                }
            }
            middle = if mid.is_empty() { None } else { Some(region_tester(&mid)) };
            rtris = Some(rt);
        }
        let (mut x0, mut x1, mut y0, mut y1) = (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
        for i in (0..xy.len()).step_by(2) {
            x0 = min(x0, g(xy, i));
            x1 = max(x1, g(xy, i));
            y0 = min(y0, g(xy, i + 1));
            y1 = max(y1, g(xy, i + 1));
        }
        let mut rest: Vec<Vec<f64>> = vec![xy.to_vec()];
        let tiny = 1e-12 * max(1.0, (x1 - x0) * (y1 - y0));
        let mut touched = false;
        for t in rtris.iter().flatten() {
            if t.bx1 < x0 || t.bx0 > x1 || t.by1 < y0 || t.by0 > y1 {
                continue;
            }
            let mut next: Vec<Vec<f64>> = Vec::new();
            for q in rest {
                let ins = clip_tri(&q, &t.tri);
                let Some(ins) = ins.filter(|i| poly_area(i).abs() > tiny) else {
                    next.push(q);
                    continue;
                };
                touched = true;
                put(&ins, true);
                if poly_area(&ins).abs() >= poly_area(&q).abs() * (1.0 - 1e-9) {
                    continue;
                }
                for r in outside_of(&q, &t.tri) {
                    if poly_area(&r).abs() > tiny {
                        next.push(r);
                    }
                }
            }
            rest = next;
            if rest.is_empty() {
                break;
            }
        }
        if !touched && let Some(m) = middle.as_ref() {
            let n = xy.len() / 2;
            let (mut mx, mut my) = (0.0, 0.0);
            for i in 0..n {
                mx += g(xy, 2 * i);
                my += g(xy, 2 * i + 1);
            }
            let inside = m.contains(mx / n as f64 + cx, my / n as f64 + cy);
            put(xy, inside);
            return;
        }
        for q in &rest {
            put(q, false);
        }
    };
    let totals = walk_pieces(Some(eg), Some(fg), &mut visit, None).map_err(|w| match w {
        "nosurface" => CutFillWhy::NoSurface,
        "outline" => CutFillWhy::Outline,
        _ => CutFillWhy::Empty,
    })?;
    if over {
        return Err(CutFillWhy::Pieces(pieces));
    }
    let rgb = |d: f64| o.color_at.map_or([0.85, 0.85, 0.85], |f| f(d));
    let (ma, mb) = (mesh_of(eg), mesh_of(fg));
    let zs = (eg.z.to_vec(), fg.z.to_vec());
    let build = |surf: &Surface, mx: &[f64], my: &[f64], sz: &[f64], cov: &[f64], nrm_in: Option<&[f64]>, which: usize| -> CutFillMesh {
        let mut m = MeshAcc { pos: Vec::new(), nor: Vec::new(), dep: Vec::new(), col: Vec::new(), idx: Vec::new() };
        let default_n: Vec<f64> = (0..surf.tris.len() * 3).map(|i| if i % 3 == 2 { 1.0 } else { 0.0 }).collect();
        let nrm: &[f64] = nrm_in.unwrap_or(&default_n);
        let tv = |t: usize, k: usize| surf.tris.get(3 * t + k).copied().unwrap_or(0) as usize;
        let tri_area = |t: usize| {
            let (a, b, c) = (tv(t, 0), tv(t, 1), tv(t, 2));
            ((g(mx, b) - g(mx, a)) * (g(my, c) - g(my, a)) - (g(mx, c) - g(mx, a)) * (g(my, b) - g(my, a))).abs() / 2.0
        };
        let whole: Vec<bool> = (0..cov.len())
            .map(|t| {
                let a = tri_area(t);
                a > 0.0 && g(cov, t) >= a * (1.0 - 1e-7)
            })
            .collect();
        let mut q = 0usize;
        while q < store.len() {
            let (ta, tb, n) = (g(&store, q) as usize, g(&store, q + 1) as usize, g(&store, q + 2) as usize);
            let base = q + 3;
            q = base + 5 * n;
            let t = if which == 0 { ta } else { tb };
            if !whole.get(t).copied().unwrap_or(false) {
                continue;
            }
            let (v0, v1, v2) = (tv(t, 0), tv(t, 1), tv(t, 2));
            let (x0, y0, x1, y1, x2, y2) = (g(mx, v0), g(my, v0), g(mx, v1), g(my, v1), g(mx, v2), g(my, v2));
            let den = (y1 - y2) * (x0 - x2) + (x2 - x1) * (y0 - y2);
            let den = if den == 0.0 || den.is_nan() { 1.0 } else { den };
            let mut ids: Vec<u32> = Vec::new();
            for i in 0..n {
                let (x, y) = (g(&store, base + 5 * i), g(&store, base + 5 * i + 1));
                let w0 = ((y1 - y2) * (x - x2) + (x2 - x1) * (y - y2)) / den;
                let w1 = ((y2 - y0) * (x - x2) + (x0 - x2) * (y - y2)) / den;
                let w2 = 1.0 - w0 - w1;
                let o9 = 9 * t;
                let nn = |k: usize| w0 * g(nrm, o9 + k) + w1 * g(nrm, o9 + 3 + k) + w2 * g(nrm, o9 + 6 + k);
                let (z, d) = (g(&store, base + 5 * i + 3 + which), g(&store, base + 5 * i + 2));
                ids.push(m.emit(o, &rgb, [x, y, z], [nn(0), nn(1), nn(2)], d));
            }
            for k in 1..n.saturating_sub(1) {
                m.tri(ids[0], ids[k], ids[k + 1]);
            }
        }
        for t in 0..cov.len() {
            if whole.get(t).copied().unwrap_or(false) {
                continue;
            }
            let mut ids = [0u32; 3];
            for (k, id) in ids.iter_mut().enumerate() {
                let v = tv(t, k);
                let off = 9 * t + 3 * k;
                *id = m.emit(o, &rgb, [g(mx, v), g(my, v), g(sz, v)], [g(nrm, off), g(nrm, off + 1), g(nrm, off + 2)], OUTSIDE);
            }
            m.tri(ids[0], ids[1], ids[2]);
        }
        CutFillMesh {
            positions: m.pos.iter().map(|v| *v as f32).collect(),
            normals: m.nor.iter().map(|v| *v as f32).collect(),
            colors: m.col.iter().map(|v| *v as f32).collect(),
            depth: m.dep.iter().map(|v| *v as f32).collect(),
            indices: m.idx,
        }
    };
    let a = build(eg, &ma.x, &ma.y, &zs.0, &cov_a, o.normals_eg, 0);
    let b = build(fg, &mb.x, &mb.y, &zs.1, &cov_b, o.normals_fg, 1);
    Ok(CutFillResult { eg: a, fg: b, pieces, triangles: n_t, cut: totals.cut, fill: totals.fill })
}
struct MeshAcc {
    pos: Vec<f64>,
    nor: Vec<f64>,
    dep: Vec<f64>,
    col: Vec<f64>,
    idx: Vec<u32>,
}
impl MeshAcc {
    fn emit(&mut self, o: &CutFillOpts<'_>, rgb: &dyn Fn(f64) -> [f64; 3], p: [f64; 3], n: [f64; 3], d: f64) -> u32 {
        self.pos.extend_from_slice(&[p[0] - o.origin.0, p[1] - o.origin.1, (p[2] - o.origin.2) * o.exag]);
        let l = crate::js::hypot3(n[0], n[1], n[2]);
        let l = if l == 0.0 || l.is_nan() { 1.0 } else { l };
        self.nor.extend_from_slice(&[n[0] / l, n[1] / l, n[2] / l]);
        self.dep.push(d);
        self.col.extend_from_slice(&rgb(d));
        (self.pos.len() / 3 - 1) as u32
    }
    fn tri(&mut self, i0: u32, i1: u32, i2: u32) {
        let at = |i: u32, c: usize| g(&self.pos, 3 * i as usize + c);
        let (ux, uy) = (at(i1, 0) - at(i0, 0), at(i1, 1) - at(i0, 1));
        let (vx, vy) = (at(i2, 0) - at(i0, 0), at(i2, 1) - at(i0, 1));
        if ux * vy - uy * vx >= 0.0 {
            self.idx.extend_from_slice(&[i0, i1, i2]);
        } else {
            self.idx.extend_from_slice(&[i0, i2, i1]);
        }
    }
}
