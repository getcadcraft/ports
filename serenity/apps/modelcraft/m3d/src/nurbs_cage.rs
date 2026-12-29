//! nurbs/cage.js — SubD cages that are exact NURBS (0.9 D9.8, option A). Where every vertex of a quad cage has four edges the
//! Catmull–Clark limit surface IS a uniform bicubic B-spline surface: the cage points are its control points. At a vertex with a
//! different number of edges (a corner of a cube, a pole) the limit is not a finite set of NURBS patches, so those quads are LEFT
//! OUT and reported (`pending`). Ported from `modelcraft-v0.17.0/app/nurbs/cage.js`: `grid_to_surface`, `limit_point`,
//! `catmull_clark_grid`, `quad_mesh_to_surfaces` and their helpers (`uniform_at`, `to_clamped`, `bezier_of`).

use std::collections::{HashMap, HashSet};

use crate::js;
use crate::jsmath::JsMath;
use crate::nurbs_basis as ba;
use crate::nurbs_curve::{MAX_CVS, MAX_DEG};
use crate::nurbs_surface::{self as s, Surface};
use crate::nurbs_trim::{Fail, FailVar};

type P3 = [f64; 3];

fn add(a: P3, b: P3, k: f64) -> P3 {
    [a[0] + k * b[0], a[1] + k * b[1], a[2] + k * b[2]]
}
fn scale(a: P3, k: f64) -> P3 {
    [a[0] * k, a[1] * k, a[2] * k]
}
fn finite3(p: &P3) -> bool {
    p.iter().all(|x| x.is_finite())
}

/// `cleanSurface(x)` of a cubic grid: the `nurbs.err.*` code with its variables.
pub(crate) fn clean(sf: Surface) -> Result<Surface, Fail> {
    s::clean_surface(sf.deg_u as i64, sf.deg_v as i64, &sf.knots_u, &sf.knots_v, &sf.cvs, sf.w.as_deref(), MAX_CVS, MAX_DEG).map_err(
        |code| {
            if code == "nurbs.err.too_many" { Fail::with(code, vec![("max", FailVar::Num(MAX_CVS as f64))]) } else { Fail::new(code) }
        },
    )
}

fn clean_grid(grid: &[Vec<P3>]) -> Result<Vec<Vec<P3>>, Fail> {
    if grid.len() < 4 || grid[0].len() < 4 {
        return Err(Fail::with("nurbs.err.cv_count", vec![("min", FailVar::Num(4.0))]));
    }
    let m = grid[0].len();
    let mut out = Vec::with_capacity(grid.len());
    for row in grid {
        if row.len() != m {
            return Err(Fail::new("nurbs.err.cv_grid"));
        }
        for p in row {
            if !finite3(p) {
                return Err(Fail::new("nurbs.err.cv_value"));
            }
        }
        out.push(row.clone());
    }
    Ok(out)
}

fn clamped_knots(n: usize) -> Vec<f64> {
    let mut k = vec![0.0, 0.0, 0.0, 0.0];
    for i in 1..n.saturating_sub(3) {
        k.push(i as f64);
    }
    let e = n as f64 - 3.0;
    k.extend_from_slice(&[e, e, e, e]);
    k
}

/// The uniform cubic B-spline (knots …, −1, 0, 1, 2, …) with control points `c`, at `u` in `[0, n − 3]`.
pub fn uniform_at(c: &[P3], u: f64) -> P3 {
    let n = c.len() as f64;
    let i = js::min(u.floor(), n - 4.0);
    let t = u - i;
    let b = [
        (1.0 - t).jpow(3.0) / 6.0,
        (3.0 * t.jpow(3.0) - 6.0 * t.jpow(2.0) + 4.0) / 6.0,
        (-3.0 * t.jpow(3.0) + 3.0 * t.jpow(2.0) + 3.0 * t + 1.0) / 6.0,
        t.jpow(3.0) / 6.0,
    ];
    let mut p = [0.0, 0.0, 0.0];
    for (k, bk) in b.iter().enumerate() {
        let q = c.get(i as usize + k).copied().unwrap_or([f64::NAN; 3]);
        p = add(p, q, *bk);
    }
    p
}

/// The same curve as clamped control points: the clamped B-spline with the same spans passes through the uniform one's values at its
/// Greville points, which fixes its `n` control points exactly (dense elimination with pivoting, one solve per coordinate).
pub fn to_clamped(c: &[P3]) -> Vec<P3> {
    let n = c.len();
    let u_knots = clamped_knots(n);
    let gre = ba::greville(&u_knots, 3, n);
    let mut a = vec![vec![0.0f64; n]; n];
    let rhs: Vec<P3> = gre.iter().map(|&u| uniform_at(c, js::min(js::max(u, 0.0), n as f64 - 3.0))).collect();
    for (r, &u) in gre.iter().enumerate() {
        let span = ba::find_span(n - 1, 3, u, &u_knots);
        let nb = ba::basis_funs(span, u, 3, &u_knots);
        for k in 0..=3 {
            if let (Some(cell), Some(v)) = (a.get_mut(r).and_then(|row| row.get_mut((span + k).wrapping_sub(3))), nb.get(k)) {
                *cell = *v;
            }
        }
    }
    let mut out = vec![[0.0f64; 3]; n];
    for d in 0..3 {
        let mut m: Vec<Vec<f64>> = a
            .iter()
            .enumerate()
            .map(|(r, row)| {
                let mut x = row.clone();
                x.push(rhs[r][d]);
                x
            })
            .collect();
        for i in 0..n {
            let mut pv = i;
            for r in (i + 1)..n {
                if m[r][i].abs() > m[pv][i].abs() {
                    pv = r;
                }
            }
            m.swap(i, pv);
            for r in (i + 1)..n {
                let f = m[r][i] / m[i][i];
                if js::truthy(f) {
                    for k in i..=n {
                        let t = f * m[i][k];
                        m[r][k] -= t;
                    }
                }
            }
        }
        for i in (0..n).rev() {
            let mut v = m[i][n];
            for k in (i + 1)..n {
                v -= m[i][k] * out[k][d];
            }
            out[i][d] = v / m[i][i];
        }
    }
    out
}

/// How a grid's ends are treated.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ends {
    /// the Catmull–Clark limit over the inner `(n−3) × (m−3)` quads, stored as the clamped surface with the same spans
    Open,
    /// knots repeated at the ends: the surface runs from the first row/column to the last
    Clamped,
}

/// `gridToSurface(grid, { ends })`: the uniform bicubic B-spline surface of a cage grid (≥ 4 × 4).
pub fn grid_to_surface(grid: &[Vec<P3>], ends: Ends) -> Result<Surface, Fail> {
    let g = clean_grid(grid)?;
    let (n, m) = (g.len(), g[0].len());
    let mut cvs = g.clone();
    if ends != Ends::Clamped {
        let rows: Vec<Vec<P3>> = g.iter().map(|row| to_clamped(row)).collect();
        let cols: Vec<Vec<P3>> = (0..m).map(|j| to_clamped(&rows.iter().map(|r| r[j]).collect::<Vec<_>>())).collect();
        cvs = (0..n).map(|i| cols.iter().map(|c| c[i]).collect()).collect();
    }
    clean(Surface { deg_u: 3, deg_v: 3, knots_u: clamped_knots(n), knots_v: clamped_knots(m), cvs, w: None })
}

/// `limitPoint(g, i, j)`: the limit position of the regular vertex `g[i][j]`: (16 v + 4 Σ edges + Σ diagonals) / 36. `None` where a
/// neighbour is missing (the JavaScript reads `undefined` there and throws).
pub fn limit_point(g: &[Vec<P3>], i: usize, j: usize) -> Option<P3> {
    let at = |a: i64, b: i64| -> Option<P3> {
        let r = g.get(usize::try_from(i as i64 + a).ok()?)?;
        r.get(usize::try_from(j as i64 + b).ok()?).copied()
    };
    let mut p = scale(at(0, 0)?, 16.0);
    for (a, b) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
        p = add(p, at(a, b)?, 4.0);
    }
    for (a, b) in [(1, 1), (1, -1), (-1, 1), (-1, -1)] {
        p = add(p, at(a, b)?, 1.0);
    }
    Some(scale(p, 1.0 / 36.0))
}

/// `catmullClarkGrid(grid)`: one Catmull–Clark step of a regular grid (interior rules; the border is held by repeating the edge
/// row): `n × m → (2n − 1) × (2m − 1)`.
pub fn catmull_clark_grid(grid: &[Vec<P3>]) -> Result<Vec<Vec<P3>>, Fail> {
    let g = clean_grid(grid)?;
    let (n, m) = (g.len() as i64, g[0].len() as i64);
    let at = |i: i64, j: i64| -> P3 { g[i.clamp(0, n - 1) as usize][j.clamp(0, m - 1) as usize] };
    let (nn, mm) = ((2 * n - 1) as usize, (2 * m - 1) as usize);
    let mut out = vec![vec![[0.0f64; 3]; mm]; nn];
    for i in 0..n {
        for j in 0..m {
            let mut p = scale(at(i, j), 36.0);
            for (a, b) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                p = add(p, at(i + a, j + b), 6.0);
            }
            for (a, b) in [(1, 1), (1, -1), (-1, 1), (-1, -1)] {
                p = add(p, at(i + a, j + b), 1.0);
            }
            out[2 * i as usize][2 * j as usize] = scale(p, 1.0 / 64.0);
        }
    }
    for i in 0..n {
        for j in 0..(m - 1) {
            let mut p = scale(add(at(i, j), at(i, j + 1), 1.0), 6.0);
            for a in [1, -1] {
                p = add(add(p, at(i + a, j), 1.0), at(i + a, j + 1), 1.0);
            }
            out[2 * i as usize][(2 * j + 1) as usize] = scale(p, 1.0 / 16.0);
        }
    }
    for i in 0..(n - 1) {
        for j in 0..m {
            let mut p = scale(add(at(i, j), at(i + 1, j), 1.0), 6.0);
            for b in [1, -1] {
                p = add(add(p, at(i, j + b), 1.0), at(i + 1, j + b), 1.0);
            }
            out[(2 * i + 1) as usize][2 * j as usize] = scale(p, 1.0 / 16.0);
        }
    }
    for i in 0..(n - 1) {
        for j in 0..(m - 1) {
            out[(2 * i + 1) as usize][(2 * j + 1) as usize] =
                scale(add(add(at(i, j), at(i + 1, j), 1.0), add(at(i, j + 1), at(i + 1, j + 1), 1.0), 1.0), 0.25);
        }
    }
    Ok(out)
}

/// The cubic B-spline segment with control points c0…c3 as a Bézier segment.
pub fn bezier_of(c: &[P3; 4]) -> [P3; 4] {
    let a = |wp: f64, wq: f64, wr: f64, ws: f64| -> P3 {
        scale(add(add(scale(c[0], wp), scale(c[1], wq), 1.0), add(scale(c[2], wr), scale(c[3], ws), 1.0), 1.0), 1.0 / (wp + wq + wr + ws))
    };
    [a(1.0, 4.0, 1.0, 0.0), a(0.0, 2.0, 1.0, 0.0), a(0.0, 1.0, 2.0, 0.0), a(0.0, 1.0, 4.0, 1.0)]
}

/// A quad mesh: vertices and quads (vertex indices; the JavaScript's own checks apply to every index).
#[derive(Clone, Debug)]
pub struct QuadMesh {
    pub verts: Vec<P3>,
    pub quads: Vec<Vec<i64>>,
}

/// Why a quad was left out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    Boundary,
    Valence,
    Open,
}

impl Why {
    pub fn name(self) -> &'static str {
        match self {
            Why::Boundary => "boundary",
            Why::Valence => "valence",
            Why::Open => "open",
        }
    }
}

/// `quadMeshToSurfaces` result.
#[derive(Clone, Debug)]
pub struct CagePatches {
    pub patches: Vec<(usize, Surface)>,
    pub pending: Vec<(usize, Why)>,
    pub interior: usize,
}

/// `quadMeshToSurfaces({ verts, quads })`: one single-span bicubic surface (Bézier form, exact) per quad whose four corners all have
/// four edges and whose whole 4 × 4 neighbourhood exists.
pub fn quad_mesh_to_surfaces(mesh: &QuadMesh) -> Result<CagePatches, Fail> {
    let v = &mesh.verts;
    if mesh.verts.iter().any(|p| !finite3(p)) {
        return Err(Fail::new("nurbs.err.cv_value"));
    }
    let mut quads: Vec<[usize; 4]> = Vec::with_capacity(mesh.quads.len());
    for q in &mesh.quads {
        let ok = q.len() == 4 && q.iter().all(|&i| i >= 0 && (i as usize) < v.len()) && q.iter().collect::<HashSet<_>>().len() == 4;
        if !ok {
            return Err(Fail::new("nurbs.err.cv_grid"));
        }
        quads.push([q[0] as usize, q[1] as usize, q[2] as usize, q[3] as usize]);
    }
    let mut around: Vec<Vec<usize>> = vec![Vec::new(); v.len()];
    let mut edge: HashMap<(usize, usize), Vec<usize>> = HashMap::new();
    for (qi, q) in quads.iter().enumerate() {
        for (k, &a) in q.iter().enumerate() {
            around[a].push(qi);
            let w = q[(k + 1) % 4];
            edge.entry((a.min(w), a.max(w))).or_default().push(qi);
        }
    }
    let mut neighbours: Vec<HashSet<usize>> = vec![HashSet::new(); v.len()];
    for q in &quads {
        for (k, &a) in q.iter().enumerate() {
            neighbours[a].insert(q[(k + 1) % 4]);
            neighbours[a].insert(q[(k + 3) % 4]);
        }
    }
    let mut border = vec![false; v.len()];
    for (&(a, b), qs) in &edge {
        if qs.len() == 1 {
            border[a] = true;
            border[b] = true;
        }
    }
    let regular = |x: usize| !border[x] && neighbours[x].len() == 4 && around[x].len() == 4;
    // the quad across the directed edge a → b, returned rotated so it reads [b, a, p, q]
    let across = |qi: usize, a: usize, b: usize| -> Option<[usize; 4]> {
        let qs = edge.get(&(a.min(b), a.max(b)))?;
        let other = *qs.iter().find(|&&x| x != qi)?;
        if qs.len() != 2 {
            return None;
        }
        let q = quads[other];
        let k = q.iter().position(|&x| x == b)?;
        if q[(k + 1) % 4] != a {
            return None;
        }
        Some([q[k], q[(k + 1) % 4], q[(k + 2) % 4], q[(k + 3) % 4]])
    };
    let fourth = |a: usize, e1: usize, e2: usize, not: &[usize]| -> Option<usize> {
        for &qi in &around[a] {
            if not.contains(&qi) {
                continue;
            }
            let q = quads[qi];
            if q.contains(&e1) && q.contains(&e2) {
                return q.iter().copied().find(|&x| x != a && x != e1 && x != e2);
            }
        }
        None
    };
    let mut patches = Vec::new();
    let mut pending = Vec::new();
    for (qi, q) in quads.iter().enumerate() {
        let [a, b, c, d] = *q;
        if !q.iter().all(|&x| !border[x]) {
            pending.push((qi, Why::Boundary));
            continue;
        }
        if !q.iter().all(|&x| regular(x)) {
            pending.push((qi, Why::Valence));
            continue;
        }
        let (t, r, bt, l) = (across(qi, a, b), across(qi, b, c), across(qi, c, d), across(qi, d, a));
        let (Some(t), Some(r), Some(bt), Some(l)) = (t, r, bt, l) else {
            pending.push((qi, Why::Open));
            continue;
        };
        let used = [qi];
        let mut id: [[Option<usize>; 4]; 4] = [[None; 4]; 4];
        id[1][1] = Some(a);
        id[1][2] = Some(b);
        id[2][1] = Some(d);
        id[2][2] = Some(c);
        id[0][1] = Some(t[2]);
        id[0][2] = Some(t[3]);
        id[1][3] = Some(r[2]);
        id[2][3] = Some(r[3]);
        id[3][2] = Some(bt[2]);
        id[3][1] = Some(bt[3]);
        id[2][0] = Some(l[2]);
        id[1][0] = Some(l[3]);
        id[0][0] = fourth(a, t[2], l[3], &used);
        id[0][3] = fourth(b, t[3], r[2], &used);
        id[3][3] = fourth(c, r[3], bt[2], &used);
        id[3][0] = fourth(d, bt[3], l[2], &used);
        if id.iter().flatten().any(|x| x.is_none()) {
            pending.push((qi, Why::Open));
            continue;
        }
        let pts: Vec<[P3; 4]> = id
            .iter()
            .map(|row| {
                let mut o = [[0.0; 3]; 4];
                for (c2, x) in row.iter().enumerate() {
                    o[c2] = x.map_or([f64::NAN; 3], |i| v[i]);
                }
                o
            })
            .collect();
        let rows: Vec<[P3; 4]> = pts.iter().map(bezier_of).collect();
        let cvs: Vec<[P3; 4]> = (0..4).map(|c2| bezier_of(&[rows[0][c2], rows[1][c2], rows[2][c2], rows[3][c2]])).collect();
        let grid: Vec<Vec<P3>> = (0..4).map(|r2| (0..4).map(|c2| cvs[c2][r2]).collect()).collect();
        let kn = vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0];
        patches.push((qi, clean(Surface { deg_u: 3, deg_v: 3, knots_u: kn.clone(), knots_v: kn, cvs: grid, w: None })?));
    }
    let boundary = pending.iter().filter(|p| p.1 == Why::Boundary).count();
    Ok(CagePatches { patches, pending, interior: quads.len() - boundary })
}
