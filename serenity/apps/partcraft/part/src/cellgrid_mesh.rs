//! cellgrid-mesh.js (0.17.0), the parts that stand on 2D outlines: `cell_outlines` (the lattice, typed block, wall, random and Voronoi layouts laid on an
//! outline, with the margin, the clip and the counts), `cell_centres`, `loops_cross`, `outline_of` (a face's loops from the triangles), the sheet helpers
//! (`sheets_before`, `panels_at`, `on_panel`, `bend_lines`) and `near_lookup`. The feature builder that cuts the part with these cells (`FEATURES.cellgrid`)
//! needs the sheet unroll (`wrapCells`) and the wall warp and is listed in the ledger.
//! A message is `fail(key, values)`; the default words come from the catalog, with the wall messages' English (`WALL_EN`) until the catalogs carry them.

use crate::cellgrid::{
    MAX_CELLS, cell_gap, cell_reach, cell_shape, has_counts, pitch_of, pointed_top, poisson_points, voronoi_polys, wall_of,
};
use crate::i18n::{F, fill, has, t};
use crate::js;
use crate::jv;
use crate::kernel::Ctx;
use crate::sheet_mesh::panel_local;
use crate::sketch::inside_loops;
use crate::vec::{self as v, V3};
use cc_manifold::{CrossSection, FillRule, JoinType};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

type P2 = [f64; 2];
const NAME_CAP: usize = 600;
const CAND_CAP: f64 = 60000.0;
/// The wall messages' English (`WALL_EN`).
const WALL_EN: [(&str, &str); 12] = [
    ("cellgrid.field.row_pitch", "Row spacing (mm)"),
    ("cellgrid.ui.row_pitch_hint", "Row spacing: center to center, up the wall. 0 = from the size and the wall."),
    ("cellgrid.ui.facts_wrap", "{around} holes around, {rows} rows, {gap} mm of wall between holes, {n} holes in all."),
    ("cellgrid.ui.facts_band", "{around} holes per row, {rows} rows, {gap} mm of wall between holes, {n} holes in all."),
    (
        "cellgrid.ui.counts_wall_note",
        "On a round wall, Holes per row sets how many go round (or across the band) and every row holds that many. Wall between cells is then the least wall kept between holes.",
    ),
    (
        "cellgrid.err.wall_around",
        "{perRow} holes of this size do not fit around the wall with {wall} mm of wall left between them. At most {max} fit around.",
    ),
    (
        "cellgrid.err.wall_across",
        "{perRow} holes of this size do not fit across the band with {wall} mm of wall left between them. At most {max} fit in a row.",
    ),
    ("cellgrid.err.wall_rows", "{rows} rows do not fit between the margins. At most {max} rows fit at this row spacing."),
    (
        "cellgrid.err.wall_row_close",
        "A row spacing of {pitch} mm leaves less than {wall} mm of wall between the rows. Use at least {min} mm.",
    ),
    (
        "cellgrid.err.wall_block",
        "The block of holes does not fit inside the band. Set Turn and the shifts to 0, or use fewer holes or a smaller size.",
    ),
    ("cellgrid.err.row_pitch_flat", "Row spacing is only used on a round wall. Set it to 0."),
    ("cellgrid.err.row_pitch", "Row spacing must be zero or more."),
];

/// `tc(key, vals)`: `t()` for keys that may not be in the language files yet.
pub fn tc(key: &str, vals: &[(&str, F)]) -> String {
    match WALL_EN.iter().find(|(k, _)| *k == key) {
        Some((_, en)) if !has(key) => fill(en, vals),
        _ => t(key, vals),
    }
}

/// How a feature problem is worded: the message for a key and its values (the JS `opts.fail`, which throws it).
pub type Fail<'a> = &'a dyn Fn(&str, &[(&str, F)]) -> String;

/// A wall of a cell: a straight piece or a cylinder (centre, radius).
#[derive(Clone, Debug, PartialEq)]
pub enum Wall {
    Seg(P2, P2),
    Cyl(P2, f64),
}

/// One cell: its place in the lattice, its centre, its outline(s), whole or cut, its walls and area.
#[derive(Clone, Debug)]
pub struct Cell {
    pub k: usize,
    pub i: f64,
    pub j: f64,
    pub c: P2,
    pub loops: Vec<Vec<P2>>,
    pub whole: bool,
    pub walls: Vec<Wall>,
    pub area: f64,
}

/// What a round wall's grid laid out: cells round, rows and the least gap between holes.
#[derive(Clone, Copy, Debug)]
pub struct Layout {
    pub around: f64,
    pub rows: f64,
    pub gap: f64,
}

/// The result of `cellOutlines`.
#[derive(Clone, Debug)]
pub struct Cells {
    pub cells: Vec<Cell>,
    pub inset_area: f64,
    pub outline_area: f64,
    pub candidates: f64,
    pub clipped: usize,
    pub inset: Vec<Vec<P2>>,
    pub layout: Option<Layout>,
}

/// `opts` of `cellOutlines`.
#[derive(Clone, Default)]
pub struct CellOpts<'a> {
    /// facets per turn (default 64)
    pub res: Option<f64>,
    /// the full circumference round a wall (0 = not a wall wrap)
    pub wrap_u: f64,
    /// a round wall (typed counts or a row spacing lay the block out by their own rule)
    pub wall: bool,
    /// more loops the area must also stay inside
    pub clip: Option<Vec<Vec<P2>>>,
    pub fail: Option<Fail<'a>>,
}

fn shoelace(p: &[P2]) -> f64 {
    let mut s = 0.0;
    for i in 0..p.len() {
        let (a, b) = (p[i], p[(i + 1) % p.len()]);
        s += a[0] * b[1] - b[0] * a[1];
    }
    s / 2.0
}

/// `loopsCross(loops)`: two segments of the loops cross or touch other than at the shared end of neighbours (an outline that crosses itself).
pub fn loops_cross(loops: &[Vec<P2>]) -> bool {
    struct Seg {
        li: usize,
        i: usize,
        n: usize,
        a: P2,
        b: P2,
    }
    let mut segs: Vec<Seg> = Vec::new();
    for (li, l) in loops.iter().enumerate() {
        for i in 0..l.len() {
            segs.push(Seg { li, i, n: l.len(), a: l[i], b: l[(i + 1) % l.len()] });
        }
    }
    if segs.len() > 4000 {
        return false;
    }
    let eps = 1e-9;
    let orient = |p: P2, q: P2, r: P2| (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0]);
    for x in 0..segs.len() {
        for y in x + 1..segs.len() {
            let (s, u) = (&segs[x], &segs[y]);
            if s.li == u.li && (u.i == s.i + 1 || (s.i == 0 && u.i + 1 == s.n)) {
                continue;
            }
            if js::max(s.a[0], s.b[0]) < js::min(u.a[0], u.b[0]) - eps || js::max(u.a[0], u.b[0]) < js::min(s.a[0], s.b[0]) - eps {
                continue;
            }
            if js::max(s.a[1], s.b[1]) < js::min(u.a[1], u.b[1]) - eps || js::max(u.a[1], u.b[1]) < js::min(s.a[1], s.b[1]) - eps {
                continue;
            }
            let scale = js::max(1.0, js::max(js::hypot2(s.b[0] - s.a[0], s.b[1] - s.a[1]), js::hypot2(u.b[0] - u.a[0], u.b[1] - u.a[1])));
            let (d1, d2, d3, d4) = (orient(s.a, s.b, u.a), orient(s.a, s.b, u.b), orient(u.a, u.b, s.a), orient(u.a, u.b, s.b));
            let tol = eps * scale * scale;
            if ((d1 > tol && d2 < -tol) || (d1 < -tol && d2 > tol)) && ((d3 > tol && d4 < -tol) || (d3 < -tol && d4 > tol)) {
                return true;
            }
        }
    }
    false
}

/// `n.toLocaleString('en-US')` for a whole number.
fn locale(x: f64) -> String {
    if !x.is_finite() {
        return js::num_str(x);
    }
    let neg = x < 0.0;
    let digits = js::to_fixed(js::abs(js::round(x)), 0);
    let mut out = String::new();
    for (k, ch) in digits.chars().enumerate() {
        if k > 0 && (digits.len() - k) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    if neg { format!("-{out}") } else { out }
}

fn np(f: &Value, k: &str) -> f64 {
    jv::n(f, k)
}
/// `f.k || 0`.
fn or0(f: &Value, k: &str) -> f64 {
    let x = np(f, k);
    if x.is_nan() || x == 0.0 { 0.0 } else { x }
}
/// `f.k ?? d`.
fn dflt(f: &Value, k: &str, d: f64) -> f64 {
    if jv::nullish(f.get(k)) { d } else { np(f, k) }
}
fn gt0(f: &Value, k: &str) -> bool {
    np(f, k) > 0.0
}
fn bounds_of(cs: &CrossSection) -> ([f64; 2], [f64; 2]) {
    cs.bounds()
}
fn min_all(xs: &[f64]) -> f64 {
    xs.iter().copied().fold(f64::INFINITY, js::min)
}
fn max_all(xs: &[f64]) -> f64 {
    xs.iter().copied().fold(f64::NEG_INFINITY, js::max)
}

fn walls_of(shape: &[Value], c: P2, ca: f64, sa: f64) -> Vec<Wall> {
    let to_world = |p: P2| [c[0] + p[0] * ca - p[1] * sa, c[1] + p[0] * sa + p[1] * ca];
    let pt = |x: Option<&Value>| -> P2 {
        let a = jv::arr(x);
        [jv::as_num(a.first()).unwrap_or(f64::NAN), jv::as_num(a.get(1)).unwrap_or(f64::NAN)]
    };
    shape
        .iter()
        .map(|w| match w.get("seg") {
            Some(s) => {
                let a = jv::arr(Some(s));
                Wall::Seg(to_world(pt(a.first())), to_world(pt(a.get(1))))
            }
            None => Wall::Cyl(to_world(pt(w.get("cyl"))), jv::n(w, "r")),
        })
        .collect()
}

fn seg_walls(lp: &[P2]) -> Vec<Wall> {
    (0..lp.len()).map(|q| Wall::Seg(lp[q], lp[(q + 1) % lp.len()])).collect()
}

/// `cellOutlines(M, loops, f, opts)`: the cells of a grid on an outline (even-odd loops: islands and holes), counter-clockwise outer loop first.
/// Fails through `opts.fail` (the margin eats the outline, no cell fits, more than `MAX_CELLS`).
#[allow(clippy::too_many_lines, clippy::cognitive_complexity)]
pub fn cell_outlines(loops: &[Vec<P2>], f: &Value, opts: &CellOpts) -> Result<Cells, String> {
    let res = js::max(8.0, js::min(720.0, js::round(opts.res.filter(|r| *r != 0.0 && !r.is_nan()).unwrap_or(64.0))));
    let fail_fn: Fail = opts.fail.unwrap_or(&tc);
    let fail = |key: &str, vals: &[(&str, F)]| -> String { fail_fn(key, vals) };
    let ri = res as i32;
    let outline = CrossSection::new(loops, FillRule::EvenOdd);
    let outline_area = outline.area();
    if outline.is_empty() || !(outline_area > 1e-12) {
        return Err(fail("cellgrid.err.no_outline", &[]));
    }
    let margin = np(f, "margin");
    let mut inset = if margin > 0.0 { outline.offset(-margin, JoinType::Miter, 2.0, ri) } else { outline.clone() };
    if let Some(clip) = &opts.clip {
        if !inset.is_empty() {
            let face = CrossSection::new(clip, FillRule::EvenOdd);
            inset = inset.intersect(&if margin > 0.0 { face.offset(-margin, JoinType::Miter, 2.0, ri) } else { face });
        }
    }
    let inset_area = if inset.is_empty() { 0.0 } else { inset.area() };
    if !(inset_area > 1e-9 * outline_area) {
        return Err(fail("cellgrid.err.margin_eats", &[("margin", F::N(js::prec_num(margin, 6)))]));
    }
    let polys = inset.to_polygons();
    let pv_ = pitch_of(f);
    let (mut pu, pv, mut off) = (jv::n(&pv_, "pu"), jv::n(&pv_, "pv"), jv::n(&pv_, "off"));
    let rc = cell_reach(f);
    let wrap_u = opts.wrap_u;
    let wrap_n = if wrap_u != 0.0 { js::trunc((wrap_u / pu + 1e-9).floor()) } else { 0.0 };
    if wrap_u != 0.0 {
        if wrap_n < 1.0 {
            return Err(fail("cellgrid.err.wrap_small", &[]));
        }
        let lay = jv::s(f, "layout");
        if lay == "random" || lay == "voronoi" {
            return Err(fail("cellgrid.err.wrap_layout", &[]));
        }
        if or0(f, "angle") % 360.0 != 0.0 {
            return Err(fail("cellgrid.err.wrap_angle", &[]));
        }
        let k = wrap_u / wrap_n / pu;
        pu *= k;
        off *= k;
    }
    let typed = has_counts(f);
    let walled = opts.wall && (typed || gt0(f, "rowPitch"));
    if !opts.wall && gt0(f, "rowPitch") {
        return Err(fail("cellgrid.err.row_pitch_flat", &[]));
    }
    let est = if wrap_u != 0.0 || typed || walled { 0.0 } else { js::round(inset_area / (pu * pv)) };
    if est > 4.0 * MAX_CELLS {
        return Err(fail("cellgrid.err.too_many", &[("n", F::S(locale(est))), ("max", F::S(locale(MAX_CELLS)))]));
    }
    let (bmin, bmax) = bounds_of(&inset);
    let ang = or0(f, "angle") * std::f64::consts::PI / 180.0;
    let (ca, sa) = (js::cos(ang), js::sin(ang));
    let at = jv::arr(f.get("at"));
    let at_n = |i: usize| jv::as_num(at.get(i)).unwrap_or(f64::NAN);
    let ax = (bmin[0] + bmax[0]) / 2.0 + at_n(0);
    let ay = (bmin[1] + bmax[1]) / 2.0 + at_n(1);
    let (mut x0, mut x1, mut y0, mut y1) = (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
    let mut edges: Vec<(P2, P2)> = Vec::new();
    for p in &polys {
        for i in 0..p.len() {
            let (a, b) = (p[i], p[(i + 1) % p.len()]);
            edges.push((a, b));
            let (dx, dy) = (a[0] - ax, a[1] - ay);
            let (lx, ly) = (dx * ca + dy * sa, -dx * sa + dy * ca);
            x0 = js::min(x0, lx);
            x1 = js::max(x1, lx);
            y0 = js::min(y0, ly);
            y1 = js::max(y1, ly);
        }
    }
    let jlo = ((y0 - rc) / pv).ceil();
    let jhi = ((y1 + rc) / pv).floor();
    let row_off = |j: f64| if (((j % 2.0) + 2.0) % 2.0) != 0.0 { off } else { 0.0 };
    let mut n_cand = 0.0;
    if walled {
        n_cand = 0.0;
    } else if wrap_u != 0.0 {
        n_cand = wrap_n * js::max(0.0, jhi - jlo + 1.0);
    } else if !typed {
        let mut j = jlo;
        while j <= jhi {
            let o = row_off(j);
            n_cand += js::max(0.0, ((x1 + rc - o) / pu).floor() - ((x0 - rc - o) / pu).ceil() + 1.0);
            if n_cand > CAND_CAP {
                break;
            }
            j += 1.0;
        }
    }
    if n_cand > CAND_CAP {
        return Err(fail("cellgrid.err.too_many", &[("n", F::S(locale(js::max(est, n_cand)))), ("max", F::S(locale(MAX_CELLS)))]));
    }
    // classification by distance to the edge
    let place = |cx: f64, cy: f64| -> (bool, f64) {
        let mut d2 = f64::INFINITY;
        let mut par = false;
        for &([px, py], [qx, qy]) in &edges {
            let (vx, vy) = (qx - px, qy - py);
            let (wx, wy) = (cx - px, cy - py);
            let l2 = vx * vx + vy * vy;
            let mut s = if l2 > 0.0 { (wx * vx + wy * vy) / l2 } else { 0.0 };
            s = if s < 0.0 {
                0.0
            } else if s > 1.0 {
                1.0
            } else {
                s
            };
            let (dx, dy) = (wx - s * vx, wy - s * vy);
            let q = dx * dx + dy * dy;
            if q < d2 {
                d2 = q;
            }
            if (py > cy) != (qy > cy) && cx < px + (cy - py) / (qy - py) * vx {
                par = !par;
            }
        }
        (par, js::sqrt(d2))
    };
    let (shape_poly, shape_walls) = cell_shape(f, res);
    let shape_area = js::abs(shoelace(&shape_poly));
    let tol_r = 1e-9 * js::max(1.0, rc);
    let thr = js::min(wall_of(f), np(f, "size") / 2.0);
    let to_world = |c: P2, p: P2| -> P2 { [c[0] + p[0] * ca - p[1] * sa, c[1] + p[0] * sa + p[1] * ca] };
    let whole_cell = |i: f64, j: f64, c: P2| Cell {
        k: 0,
        i,
        j,
        c,
        loops: vec![shape_poly.iter().map(|p| to_world(c, *p)).collect()],
        whole: true,
        walls: walls_of(&shape_walls, c, ca, sa),
        area: shape_area,
    };
    let edge_clip = jv::s(f, "edge") == "clip";
    let try_cell = |i: f64, j: f64, c: P2| -> (Vec<Cell>, usize) {
        let (inside, dist) = place(c[0], c[1]);
        if !inside && dist >= rc + tol_r {
            return (vec![], 0);
        }
        if inside && dist >= rc + tol_r {
            return (vec![whole_cell(i, j, c)], 0);
        }
        let poly: Vec<P2> = shape_poly.iter().map(|p| to_world(c, *p)).collect();
        let cs = CrossSection::new(&[poly], FillRule::Positive);
        let inter = cs.intersect(&inset);
        let a = if inter.is_empty() { 0.0 } else { inter.area() };
        let mut out = Vec::new();
        let mut clipped = 0;
        if a >= shape_area * (1.0 - 1e-9) {
            out.push(whole_cell(i, j, c));
        } else if a > 1e-9 * shape_area && edge_clip {
            for piece in inter.decompose() {
                let er = piece.offset(-thr / 2.0, JoinType::Miter, 2.0, ri);
                if !er.is_empty() {
                    let pp = piece.to_polygons();
                    let mut walls = Vec::new();
                    for lp in &pp {
                        walls.extend(seg_walls(lp));
                    }
                    out.push(Cell { k: 0, i, j, c, loops: pp, whole: false, walls, area: piece.area() });
                    clipped += 1;
                }
            }
        }
        (out, clipped)
    };
    let up_dir = dflt(f, "point", 90.0) + or0(f, "angle");
    let mut cells: Vec<Cell> = Vec::new();
    let mut clipped = 0usize;
    let mut layout: Option<Layout> = None;
    let layout_kind = jv::s(f, "layout");
    let pointed = jv::truthy(f.get("pointed"));
    let overhang = dflt(f, "overhang", 45.0);
    if walled {
        let wall = wall_of(f);
        let tol = 1e-9 * js::max(1.0, rc);
        let stag = off > 0.0;
        let wrap = wrap_u != 0.0;
        let xs: Vec<f64> = shape_poly.iter().map(|p| p[0]).collect();
        let ys: Vec<f64> = shape_poly.iter().map(|p| p[1]).collect();
        let (xmin, xmax, ymin, ymax) = (min_all(&xs), max_all(&xs), min_all(&ys), max_all(&ys));
        let (wc, hc) = (xmax - xmin, ymax - ymin);
        let (wi, hi) = (bmax[0] - bmin[0], bmax[1] - bmin[1]);
        let p0 = if gt0(f, "perRow") { np(f, "perRow") } else { 0.0 };
        let r0 = if gt0(f, "rowCount") { np(f, "rowCount") } else { 0.0 };
        let typed_pv = gt0(f, "rowPitch");
        let row_step = if typed_pv { np(f, "rowPitch") } else { pv };
        let fits_gap = |dx: f64, dy: f64| cell_gap(f, dx, dy, res) >= wall - tol;
        let step_for = |n: f64| if wrap { wrap_u / n } else { wi / (n + if stag { 0.5 } else { 0.0 }) };
        let row_ok = |u: f64| fits_gap(u, 0.0);
        let most_in_row = || {
            let mut n = js::min(MAX_CELLS, ((if wrap { wrap_u } else { wi }) / wc + 1e-9).floor());
            while n >= 1.0 {
                if row_ok(step_for(n)) {
                    return n;
                }
                n -= 1.0;
            }
            0.0
        };
        let mut p = p0;
        let mut step = pu;
        if p0 != 0.0 {
            step = step_for(p0);
            if !row_ok(step) {
                let key = if wrap { "cellgrid.err.wall_around" } else { "cellgrid.err.wall_across" };
                return Err(fail(key, &[("perRow", F::N(p0)), ("wall", F::N(js::prec_num(wall, 6))), ("max", F::N(most_in_row()))]));
            }
        } else if wrap {
            p = wrap_n;
        } else {
            p = js::max(0.0, ((wi - wc - if stag { step / 2.0 } else { 0.0 }) / step + 1e-9).floor() + 1.0);
        }
        let shift = if stag { step / 2.0 } else { 0.0 };
        let rows_fit = if hi + tol >= hc { ((hi - hc) / row_step + 1e-9).floor() + 1.0 } else { 0.0 };
        let r = if r0 != 0.0 { r0 } else { rows_fit };
        if !(p >= 1.0 && r >= 1.0) {
            return Err(fail("cellgrid.err.none_fit", &[]));
        }
        if r > rows_fit {
            return Err(fail("cellgrid.err.wall_rows", &[("rows", F::N(r)), ("max", F::N(rows_fit))]));
        }
        if p * r > MAX_CELLS {
            return Err(fail("cellgrid.err.too_many", &[("n", F::S(locale(p * r))), ("max", F::S(locale(MAX_CELLS)))]));
        }
        let mut between: Vec<(f64, f64)> = Vec::new();
        if r > 1.0 {
            if stag {
                between.push((shift, row_step));
                between.push((shift - step, row_step));
                if r > 2.0 {
                    between.push((0.0, 2.0 * row_step));
                }
            } else {
                between.push((0.0, row_step));
            }
        }
        let rows_ok = |vv: f64| between.iter().all(|&(dx, dy)| fits_gap(dx, dy * vv / row_step));
        if !rows_ok(row_step) {
            let mut lo = row_step;
            let mut hi2 = 2.0 * (hc + wall);
            for _ in 0..50 {
                let m = (lo + hi2) / 2.0;
                if rows_ok(m) {
                    hi2 = m;
                } else {
                    lo = m;
                }
            }
            return Err(fail(
                "cellgrid.err.wall_row_close",
                &[
                    ("pitch", F::N(js::prec_num(row_step, 6))),
                    ("wall", F::N(js::prec_num(wall, 6))),
                    ("min", F::N(js::fixed_num((hi2 * 1000.0).ceil() / 1000.0, 3))),
                ],
            ));
        }
        let in_band = |q: P2| q[0] >= bmin[0] - 1e-6 && q[0] <= bmax[0] + 1e-6 && q[1] >= bmin[1] - 1e-6 && q[1] <= bmax[1] + 1e-6;
        let mut j = 0.0;
        while j < r {
            let mut i = 0.0;
            while i < p {
                let sh = if j % 2.0 != 0.0 { shift } else { 0.0 };
                let x = if wrap {
                    i * step + sh
                } else if p0 != 0.0 {
                    -wi / 2.0 + step * (i + 0.5) + sh - (xmin + xmax) / 2.0
                } else {
                    (i - (p - 1.0) / 2.0) * step - shift / 2.0 + sh - (xmin + xmax) / 2.0
                };
                let y = (j - (r - 1.0) / 2.0) * row_step - (ymin + ymax) / 2.0;
                let c = [ax + x * ca - y * sa, ay + x * sa + y * ca];
                let cell = whole_cell(i, j, c);
                let ok = cell.loops[0].iter().all(|q| if wrap { q[1] >= bmin[1] - 1e-6 && q[1] <= bmax[1] + 1e-6 } else { in_band(*q) });
                if !ok {
                    return Err(fail("cellgrid.err.wall_block", &[]));
                }
                cells.push(cell);
                i += 1.0;
            }
            j += 1.0;
        }
        let mut gaps: Vec<(f64, f64)> = Vec::new();
        if p > 1.0 || wrap {
            gaps.push((step, 0.0));
        }
        gaps.extend(between.iter().copied());
        let gs: Vec<f64> = gaps.iter().map(|&(dx, dy)| cell_gap(f, dx, dy, res)).collect();
        layout = Some(Layout { around: p, rows: r, gap: if gs.is_empty() { wall } else { min_all(&gs) } });
    } else if layout_kind == "voronoi" {
        let d = np(f, "size") + wall_of(f);
        let w2 = wall_of(f) / 2.0;
        let seeds =
            poisson_points(dflt(f, "seed", 1.0), [bmin[0], bmax[0], bmin[1], bmax[1]], d, &|q| place(q[0], q[1]).0, Some(MAX_CELLS), None);
        if seeds.len() as f64 > MAX_CELLS {
            return Err(fail(
                "cellgrid.err.too_many",
                &[("n", F::S(format!("{}+", locale(seeds.len() as f64)))), ("max", F::S(locale(MAX_CELLS)))],
            ));
        }
        let outer = inset.offset(w2, JoinType::Miter, 2.0, ri);
        for vp in voronoi_polys(&seeds, d) {
            if vp.len() < 3 {
                continue;
            }
            let cs = CrossSection::new(&[vp], FillRule::Positive);
            let piece0 = cs.intersect(&outer);
            let pieces = if piece0.is_empty() { vec![] } else { piece0.decompose() };
            for pc in pieces {
                let small = pc.offset(-w2, JoinType::Miter, 2.0, ri);
                let thin = small.is_empty() || small.offset(-w2, JoinType::Miter, 2.0, ri).is_empty();
                if thin {
                    continue;
                }
                let cur = if np(f, "round") > 0.0 {
                    let e = small.offset(-np(f, "round"), JoinType::Miter, 2.0, ri);
                    if e.is_empty() { None } else { Some(e.offset(np(f, "round"), JoinType::Round, 2.0, ri)) }
                } else {
                    Some(small)
                };
                for pp in cur.map(|c| c.to_polygons()).unwrap_or_default() {
                    let mut lp = pp;
                    if pointed {
                        lp = pointed_top(&lp, up_dir, overhang);
                    }
                    if lp.len() < 3 || js::abs(shoelace(&lp)) < 1e-9 * d * d {
                        continue;
                    }
                    let walls = seg_walls(&lp);
                    let c = lp.iter().fold([0.0, 0.0], |a2, p| [a2[0] + p[0] / lp.len() as f64, a2[1] + p[1] / lp.len() as f64]);
                    let area = js::abs(shoelace(&lp));
                    cells.push(Cell { k: 0, i: c[0], j: c[1], c, loops: vec![lp], whole: true, walls, area });
                }
            }
        }
    } else if layout_kind == "random" {
        let d = 2.0 * rc + wall_of(f);
        let fits = |q: P2| {
            let (inside, dist) = place(q[0], q[1]);
            if edge_clip { inside || dist < rc } else { inside && dist >= rc + tol_r }
        };
        let pts = poisson_points(dflt(f, "seed", 1.0), [bmin[0], bmax[0], bmin[1], bmax[1]], d, &fits, Some(MAX_CELLS), None);
        if pts.len() as f64 > MAX_CELLS {
            return Err(fail(
                "cellgrid.err.too_many",
                &[("n", F::S(format!("{}+", locale(pts.len() as f64)))), ("max", F::S(locale(MAX_CELLS)))],
            ));
        }
        for c in pts {
            let (cs, cl) = try_cell(c[0], c[1], c);
            cells.extend(cs);
            clipped += cl;
        }
        if pointed {
            for q in cells.iter_mut().filter(|q| q.whole) {
                q.loops = q.loops.iter().map(|lp| pointed_top(lp, up_dir, overhang)).collect();
                q.walls = q.loops.first().map(|l| seg_walls(l)).unwrap_or_default();
                q.area = js::abs(shoelace(q.loops.first().map_or(&[][..], Vec::as_slice)));
            }
        }
    } else if typed {
        let stag = off > 0.0;
        let cap = |a: f64, b: f64| js::max(1.0, ((b - a) / js::min(pu, pv)).floor() + 3.0);
        let spots = |p: f64, r: f64| -> Vec<(f64, f64, f64, f64)> {
            let mut out = Vec::new();
            let mut j = 0.0;
            while j < r {
                let n = if stag && j % 2.0 != 0.0 { p - 1.0 } else { p };
                let mut i = 0.0;
                while i < n {
                    out.push((i, j, (i - (n - 1.0) / 2.0) * pu, (j - (r - 1.0) / 2.0) * pv));
                    i += 1.0;
                }
                j += 1.0;
            }
            out
        };
        let world = |s: &(f64, f64, f64, f64)| -> P2 { [ax + s.2 * ca - s.3 * sa, ay + s.2 * sa + s.3 * ca] };
        let whole = |c: P2| -> bool {
            let (inside, dist) = place(c[0], c[1]);
            if !inside {
                return false;
            }
            if dist >= rc + tol_r {
                return true;
            }
            let poly: Vec<P2> = shape_poly.iter().map(|p| to_world(c, *p)).collect();
            let inter = CrossSection::new(&[poly], FillRule::Positive).intersect(&inset);
            let a = if inter.is_empty() { 0.0 } else { inter.area() };
            a >= shape_area * (1.0 - 1e-9)
        };
        let ok = |p: f64, r: f64| p * r <= MAX_CELLS && spots(p, r).iter().all(|s| whole(world(s)));
        let want_p = if gt0(f, "perRow") { np(f, "perRow") } else { 0.0 };
        let want_r = if gt0(f, "rowCount") { np(f, "rowCount") } else { 0.0 };
        if want_p * want_r > MAX_CELLS {
            return Err(fail("cellgrid.err.too_many", &[("n", F::S(locale(want_p * want_r))), ("max", F::S(locale(MAX_CELLS)))]));
        }
        let or1 = |x: f64| if x == 0.0 { 1.0 } else { x };
        let biggest = |fixed: f64, by_row: bool| -> f64 {
            let mut best = 0.0;
            let lim = if by_row { cap(x0, x1) } else { cap(y0, y1) };
            let mut n = 1.0;
            while n <= lim && n * js::max(1.0, fixed) <= MAX_CELLS {
                let good = if by_row { ok(n, or1(fixed)) } else { ok(or1(fixed), n) };
                if good {
                    best = n;
                } else {
                    break;
                }
                n += 1.0;
            }
            best
        };
        let mut p = want_p;
        let mut r = want_r;
        if p == 0.0 {
            p = biggest(r, true);
        }
        if r == 0.0 {
            r = biggest(p, false);
        }
        if !(p >= 1.0 && r >= 1.0) || !ok(p, r) {
            let in_row = biggest(1.0, true);
            let rows = biggest(1.0, false);
            return Err(fail(
                "cellgrid.err.count_fit",
                &[
                    ("perRow", F::N(if want_p != 0.0 { want_p } else { p })),
                    ("rows", F::N(if want_r != 0.0 { want_r } else { r })),
                    ("inRow", F::N(in_row)),
                    ("nRows", F::N(rows)),
                ],
            ));
        }
        for s in spots(p, r) {
            let c = world(&s);
            let (cs, cl) = try_cell(s.0, s.1, c);
            cells.extend(cs);
            clipped += cl;
        }
    } else {
        let mut j = jlo;
        while j <= jhi {
            let o = row_off(j);
            let (i0, i1) = if wrap_n != 0.0 { (0.0, wrap_n - 1.0) } else { (((x0 - rc - o) / pu).ceil(), ((x1 + rc - o) / pu).floor()) };
            let mut i = i0;
            while i <= i1 {
                let (lx, ly) = (i * pu + o, j * pv);
                let (cs, cl) = try_cell(i, j, [ax + lx * ca - ly * sa, ay + lx * sa + ly * ca]);
                cells.extend(cs);
                clipped += cl;
                i += 1.0;
            }
            j += 1.0;
        }
    }
    cells.sort_by(|p, q| {
        let d = p.j - q.j;
        let d = if d != 0.0 && !d.is_nan() { d } else { p.i - q.i };
        d.partial_cmp(&0.0).unwrap_or(core::cmp::Ordering::Equal)
    });
    for (k, q) in cells.iter_mut().enumerate() {
        q.k = k;
    }
    if cells.is_empty() {
        return Err(fail("cellgrid.err.none_fit", &[]));
    }
    if cells.len() as f64 > MAX_CELLS {
        return Err(fail("cellgrid.err.too_many", &[("n", F::S(locale(cells.len() as f64))), ("max", F::S(locale(MAX_CELLS)))]));
    }
    if wrap_u != 0.0 && !walled && !cells.is_empty() {
        let mut rows: Vec<u64> = cells.iter().map(|q| (q.j + 0.0).to_bits()).collect();
        rows.sort_unstable();
        rows.dedup();
        let mut g = vec![cell_gap(f, pu, 0.0, res)];
        if rows.len() > 1 {
            g.push(cell_gap(f, off, pv, res));
            g.push(cell_gap(f, off - pu, pv, res));
        }
        layout = Some(Layout { around: wrap_n, rows: rows.len() as f64, gap: min_all(&g) });
    }
    Ok(Cells { cells, inset_area, outline_area, candidates: n_cand, clipped, inset: polys, layout })
}

/// `cellCentres(M, loops, f, opts)`: just the centres, in order of row then column.
pub fn cell_centres(loops: &[Vec<P2>], f: &Value, opts: &CellOpts) -> Result<Vec<P2>, String> {
    Ok(cell_outlines(loops, f, opts)?.cells.iter().map(|c| c.c).collect())
}

/// What `outlineOf` found: the loops (outer and holes), the outward normal, the axes and a point surely on the face.
#[derive(Clone, Debug)]
pub struct Outline {
    pub real: Vec<Vec<P2>>,
    pub n: Option<V3>,
    pub x: Option<V3>,
    pub y: Option<V3>,
    pub sample: Option<V3>,
}

/// `outlineOf(B, mine, o, axes)`: the closed outline loops of the triangles of the faces in `mine` (all in one plane through `o`), in 2D axes of that plane.
pub fn outline_of(positions: &[f64], indices: &[u32], tri_face: &[i32], mine: &HashSet<i32>, o: V3, axes: Option<(V3, V3)>) -> Outline {
    let vert = |i: u32| -> V3 {
        let b = i as usize * 3;
        [
            positions.get(b).copied().unwrap_or(f64::NAN),
            positions.get(b + 1).copied().unwrap_or(f64::NAN),
            positions.get(b + 2).copied().unwrap_or(f64::NAN),
        ]
    };
    let mut nn = [0.0; 3];
    let mut big3 = 0.0;
    let mut sample = None;
    let mut cnt: HashMap<(u32, u32), i32> = HashMap::new();
    let mut dir: HashMap<(u32, u32), (u32, u32)> = HashMap::new();
    let mut order: Vec<(u32, u32)> = Vec::new();
    for ti in 0..indices.len() / 3 {
        if !tri_face.get(ti).is_some_and(|f| mine.contains(f)) {
            continue;
        }
        let (ia, ib, ic) = (indices[ti * 3], indices[ti * 3 + 1], indices[ti * 3 + 2]);
        let (a, b, c) = (vert(ia), vert(ib), vert(ic));
        let cr = v::cross(v::sub(b, a), v::sub(c, a));
        nn = v::add(nn, cr);
        if v::len(cr) > big3 {
            big3 = v::len(cr);
            sample = Some(v::mul(v::add(v::add(a, b), c), 1.0 / 3.0));
        }
        for k in 0..3 {
            let (u, w) = (indices[ti * 3 + k], indices[ti * 3 + (k + 1) % 3]);
            let key = if u < w { (u, w) } else { (w, u) };
            if !cnt.contains_key(&key) {
                order.push(key);
            }
            *cnt.entry(key).or_insert(0) += 1;
            dir.insert(key, (u, w));
        }
    }
    if v::len(nn) < 1e-12 {
        return Outline { real: vec![], n: None, x: None, y: None, sample: None };
    }
    let n = v::norm(nn);
    let (x, y) = match axes {
        Some((x, y)) => (x, y),
        None => {
            let x = v::norm(if js::abs(n[0]) < 0.9 { v::cross(n, [1.0, 0.0, 0.0]) } else { v::cross(n, [0.0, 1.0, 0.0]) });
            (x, v::cross(n, x))
        }
    };
    // the map keeps insertion order of its keys in JS: a later set of an existing key keeps the first position
    let mut next: Vec<(u32, u32)> = Vec::new();
    let mut pos: HashMap<u32, usize> = HashMap::new();
    for key in &order {
        if cnt.get(key) == Some(&1) {
            if let Some(&(u, w)) = dir.get(key) {
                match pos.get(&u) {
                    Some(&p) => next[p].1 = w,
                    None => {
                        pos.insert(u, next.len());
                        next.push((u, w));
                    }
                }
            }
        }
    }
    let mut loops: Vec<Vec<P2>> = Vec::new();
    let mut used: HashSet<u32> = HashSet::new();
    for &(st, _) in &next {
        if used.contains(&st) {
            continue;
        }
        let mut lp: Vec<P2> = Vec::new();
        let mut cur = Some(st);
        let mut g = 0;
        while let Some(vv) = cur {
            if used.contains(&vv) || g >= next.len() + 1 {
                break;
            }
            used.insert(vv);
            let w = v::sub(vert(vv), o);
            lp.push([v::dot(w, x), v::dot(w, y)]);
            cur = pos.get(&vv).map(|&p| next[p].1);
            g += 1;
        }
        if lp.len() >= 3 {
            loops.push(lp);
        }
    }
    let big = loops.iter().map(|l| js::abs(shoelace(l))).fold(0.0, js::max);
    let real = loops.into_iter().filter(|l| js::abs(shoelace(l)) > 1e-6 * big).collect();
    Outline { real, n: Some(n), x: Some(x), y: Some(y), sample }
}

fn v3(x: Option<&Value>) -> V3 {
    let a = jv::arr(x);
    let g = |i: usize| jv::as_num(a.get(i)).unwrap_or(f64::NAN);
    [g(0), g(1), g(2)]
}

/// `sheetsBefore(ctx, f)`: the sheets as the features before `f` left them (one state per base flange).
pub fn sheets_before(ctx: &Ctx, f: &Value) -> Vec<Value> {
    let mut out: Vec<(Value, Value)> = Vec::new();
    for g in jv::arr(ctx.part.get("features")) {
        let id = jv::s(g, "id");
        if id == jv::s(f, "id") {
            break;
        }
        let st = ctx.sheetmetal.get(id);
        let ok = ctx.results.get(id).is_some_and(|r| jv::s(r, "status") == "ok");
        if let (Some(st), true) = (st, ok) {
            let base = st.get("baseId").cloned().unwrap_or(Value::Null);
            match out.iter_mut().find(|(b, _)| *b == base) {
                Some(slot) => slot.1 = st.clone(),
                None => out.push((base, st.clone())),
            }
        }
    }
    out.into_iter().map(|(_, s)| s).collect()
}

/// `panelsAt(st, frame)`: the flat pieces of a sheet lying in the plane of the frame: `(panels, into)`, or none.
pub fn panels_at(st: &Value, frame_n: V3, frame_o: V3) -> Option<(Vec<Value>, V3)> {
    let th = jv::n(st, "t");
    let tol = 1e-4 * js::max(1.0, th);
    let mut panels = Vec::new();
    let mut into: Option<V3> = None;
    for p in jv::arr(st.get("pieces")) {
        if jv::s(p, "k") != "panel" || js::abs(js::abs(v::dot(v3(p.get("nB")), frame_n)) - 1.0) > 1e-5 {
            continue;
        }
        let h = panel_local(p, frame_o)[2];
        let nb = v3(p.get("nB"));
        let dir = if js::abs(h) <= tol {
            Some(nb)
        } else if js::abs(h - th) <= tol {
            Some(v::mul(nb, -1.0))
        } else {
            None
        };
        let Some(dir) = dir else { continue };
        if into.is_some_and(|i| v::dot(i, dir) < 0.0) {
            continue;
        }
        into = Some(dir);
        panels.push(p.clone());
    }
    into.filter(|_| !panels.is_empty()).map(|i| (panels, i))
}

/// `onPanel(panels, q)`: the point lies on one of the panels' regions.
pub fn on_panel(panels: &[Value], q: V3) -> bool {
    panels.iter().any(|p| {
        let l = panel_local(p, q);
        let region: Vec<Vec<P2>> = jv::arr(p.get("region"))
            .iter()
            .map(|lp| {
                jv::arr(Some(lp))
                    .iter()
                    .map(|pt| {
                        let a = jv::arr(Some(pt));
                        [jv::as_num(a.first()).unwrap_or(f64::NAN), jv::as_num(a.get(1)).unwrap_or(f64::NAN)]
                    })
                    .collect()
            })
            .collect();
        inside_loops(&region, [l[0], l[1]])
    })
}

/// A straight bend's start line: the two ends and the unit direction from the flat face into the bend.
#[derive(Clone, Copy, Debug)]
pub struct BendLine {
    pub a: V3,
    pub b: V3,
    pub into: V3,
}

/// `bendLines(b)`: the two lines a straight bend starts at.
pub fn bend_lines(b: &Value) -> [BendLine; 2] {
    let sec = b.get("sec").unwrap_or(&Value::Null);
    let (o, e, u, vv) = (v3(sec.get("o")), v3(sec.get("e")), v3(sec.get("u")), v3(sec.get("v")));
    let theta = jv::n(b, "theta");
    let r3 = jv::n(b, "r3");
    let radial = v::sub(v::mul(u, js::sin(theta)), v::mul(vv, js::cos(theta)));
    let tan = v::add(v::mul(u, js::cos(theta)), v::mul(vv, js::sin(theta)));
    let end = v::add(v::add(o, v::mul(vv, r3)), v::mul(radial, r3));
    let (s0, s1) = (jv::n(b, "s0"), jv::n(b, "s1"));
    [(o, u), (end, v::mul(tan, -1.0))].map(|(q, into)| BendLine { a: v::add(q, v::mul(e, s0)), b: v::add(q, v::mul(e, s1)), into })
}

/// `nearLookup(cells, frame, reach)`: which of a large grid's wall surfaces can hold a point (their indexes, in the order they were pushed), so that
/// naming thousands of walls does not try every surface on every triangle. Surfaces pushed after the walls are always offered.
pub struct NearLookup {
    size: f64,
    buckets: HashMap<(i64, i64), Vec<usize>>,
    walls: usize,
    o: V3,
    x: V3,
    y: V3,
}

/// `nearLookup(cells, frame, reach)`.
pub fn near_lookup(cells: &[Cell], frame: &crate::vec::Frame, reach: f64) -> NearLookup {
    let size = js::max(2.0 * reach, 1e-6);
    let pad = 1e-3 * size;
    let mut buckets: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    let mut idx = 0usize;
    for c in cells {
        for w in &c.walls {
            let (x0, x1, y0, y1);
            match w {
                Wall::Seg(a, b) => {
                    if !(js::hypot2(b[0] - a[0], b[1] - a[1]) > 1e-9) {
                        continue;
                    }
                    x0 = js::min(a[0], b[0]);
                    x1 = js::max(a[0], b[0]);
                    y0 = js::min(a[1], b[1]);
                    y1 = js::max(a[1], b[1]);
                }
                Wall::Cyl(cc, r) => {
                    x0 = cc[0] - r;
                    x1 = cc[0] + r;
                    y0 = cc[1] - r;
                    y1 = cc[1] + r;
                }
            }
            let (i0, i1) = (((x0 - pad) / size).floor() as i64, ((x1 + pad) / size).floor() as i64);
            let (j0, j1) = (((y0 - pad) / size).floor() as i64, ((y1 + pad) / size).floor() as i64);
            for i in i0..=i1 {
                for j in j0..=j1 {
                    buckets.entry((i, j)).or_default().push(idx);
                }
            }
            idx += 1;
        }
    }
    NearLookup { size, buckets, walls: idx, o: frame.o, x: frame.x, y: frame.y }
}

impl NearLookup {
    /// The surface indexes that can hold the point `q`, `total` being the surfaces there are.
    pub fn at(&self, q: V3, total: usize) -> Vec<usize> {
        let d = v::sub(q, self.o);
        let (u, vv) = (v::dot(d, self.x), v::dot(d, self.y));
        let key = ((u / self.size).floor() as i64, (vv / self.size).floor() as i64);
        let mut out: Vec<usize> = self.buckets.get(&key).cloned().unwrap_or_default();
        out.extend(self.walls..total);
        out
    }
}

/// How many wall surfaces a grid may name before they are left unnamed.
pub const WALL_NAME_CAP: usize = NAME_CAP;
