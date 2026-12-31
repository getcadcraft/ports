//! landscape/areas.js (0.17.0): a closed outline with holes cut out of it, measured exactly. Used for the planted areas that clip
//! themselves around paving, walls and steps (no plant under paving) and for anything that needs "this outline minus those".
//!
//! [`clip_region`] cuts the plane into horizontal slabs at every vertex and every edge crossing, so no edge crosses inside a slab and the
//! region's width is linear in `y` there (width at mid-height times height); the boundary pieces are the outline's parts outside every
//! hole (`outline`: edging runs here) and the holes' parts inside the outline (`cut`: against paving, a wall or steps).

use crate::geo::P2;
use crate::js;
use std::cmp::Ordering;

const EPS: f64 = 1e-9;

/// `polyArea(pts)`: the signed area (positive for a counter-clockwise ring).
pub fn poly_area(pts: &[P2]) -> f64 {
    let mut a = 0.0;
    let mut j = pts.len().wrapping_sub(1);
    for (i, p) in pts.iter().enumerate() {
        if let Some(q) = pts.get(j) {
            a += (q.x + p.x) * (q.y - p.y);
        }
        j = i;
    }
    -a / 2.0
}

/// `pointIn(x, y, pts)`: even-odd.
pub fn point_in(x: f64, y: f64, pts: &[P2]) -> bool {
    let mut c = false;
    let mut j = pts.len().wrapping_sub(1);
    for (i, a) in pts.iter().enumerate() {
        if let Some(b) = pts.get(j)
            && (a.y > y) != (b.y > y)
            && x < ((b.x - a.x) * (y - a.y)) / (b.y - a.y) + a.x
        {
            c = !c;
        }
        j = i;
    }
    c
}

/// `segCross(a, b, c, d)`: where segment `ab` crosses segment `cd` (proper or touching), as `t` along `ab`, else `None`. Parallel
/// lines never cross here.
pub fn seg_cross(a: P2, b: P2, c: P2, d: P2) -> Option<f64> {
    let (rx, ry, sx, sy) = (b.x - a.x, b.y - a.y, d.x - c.x, d.y - c.y);
    let den = rx * sy - ry * sx;
    if den.abs() < EPS * (js::hypot(rx, ry) * js::hypot(sx, sy) + EPS) {
        return None;
    }
    let t = ((c.x - a.x) * sy - (c.y - a.y) * sx) / den;
    let u = ((c.x - a.x) * ry - (c.y - a.y) * rx) / den;
    (t >= -EPS && t <= 1.0 + EPS && u >= -EPS && u <= 1.0 + EPS).then(|| js::min(1.0, js::max(0.0, t)))
}

#[derive(Clone, Copy)]
struct BBox {
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
}
fn bbox(pts: &[P2]) -> BBox {
    let mut b = BBox { x0: f64::INFINITY, y0: f64::INFINITY, x1: f64::NEG_INFINITY, y1: f64::NEG_INFINITY };
    for p in pts {
        if p.x < b.x0 {
            b.x0 = p.x;
        }
        if p.y < b.y0 {
            b.y0 = p.y;
        }
        if p.x > b.x1 {
            b.x1 = p.x;
        }
        if p.y > b.y1 {
            b.y1 = p.y;
        }
    }
    b
}
fn overlaps(a: &BBox, b: &BBox) -> bool {
    a.x0 <= b.x1 + EPS && b.x0 <= a.x1 + EPS && a.y0 <= b.y1 + EPS && b.y0 <= a.y1 + EPS
}
fn seg_dist(x: f64, y: f64, a: P2, b: P2) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let l = dx * dx + dy * dy;
    let t = if l != 0.0 { js::max(0.0, js::min(1.0, ((x - a.x) * dx + (y - a.y) * dy) / l)) } else { 0.0 };
    js::hypot(x - (a.x + t * dx), y - (a.y + t * dy))
}
fn finite(p: &P2) -> bool {
    p.x.is_finite() && p.y.is_finite()
}

/// One piece of the region's boundary.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClipEdge {
    pub a: P2,
    pub b: P2,
    /// `true` for `from: 'cut'` (a hole's piece inside the outline), `false` for `from: 'outline'`
    pub cut: bool,
}
impl ClipEdge {
    /// The JavaScript's `from` text.
    pub fn from(&self) -> &'static str {
        if self.cut { "cut" } else { "outline" }
    }
}

/// What `clipRegion` gives: the exact area, the boundary pieces and the two queries.
#[derive(Clone, Debug, Default)]
pub struct Region {
    pub area: f64,
    pub perimeter: f64,
    pub outline_length: f64,
    pub cut_length: f64,
    pub edges: Vec<ClipEdge>,
    /// some holes were left out because the edges passed `maxEdges`
    pub capped: bool,
    /// the outline, then the holes that took part (empty for an empty region)
    polys: Vec<Vec<P2>>,
}
impl Region {
    /// `inside(x, y)`: in the outline and in no hole.
    pub fn inside(&self, x: f64, y: f64) -> bool {
        match self.polys.split_first() {
            Some((a, holes)) => point_in(x, y, a) && !holes.iter().any(|h| point_in(x, y, h)),
            None => false,
        }
    }
    /// `near(x, y)`: the distance to the nearest edge of the region (infinity for an empty one).
    pub fn near(&self, x: f64, y: f64) -> f64 {
        let mut d = f64::INFINITY;
        for s in &self.edges {
            d = js::min(d, seg_dist(x, y, s.a, s.b));
        }
        d
    }
}

/// `maxEdges` of the JavaScript's default.
pub const MAX_EDGES: usize = 6000;

struct E {
    a: P2,
    b: P2,
    pi: usize,
    ts: Vec<f64>,
    bb: BBox,
}

fn cmp(p: f64, q: f64) -> Ordering {
    p.partial_cmp(&q).unwrap_or(Ordering::Equal)
}

/// `clipRegion(outline, holes, { maxEdges })`. Points that are not finite are dropped first, as the JavaScript does.
pub fn clip_region(outline: &[P2], holes: &[Vec<P2>], max_edges: usize) -> Region {
    let a: Vec<P2> = outline.iter().filter(|p| finite(p)).copied().collect();
    if a.len() < 3 {
        return Region::default();
    }
    let boxa = bbox(&a);
    // only holes that reach the outline's box take part
    let hs: Vec<Vec<P2>> = holes
        .iter()
        .map(|h| h.iter().filter(|p| finite(p)).copied().collect::<Vec<P2>>())
        .filter(|h| h.len() >= 3 && poly_area(h).abs() > EPS && overlaps(&bbox(h), &boxa))
        .collect();
    let mut polys: Vec<Vec<P2>> = Vec::with_capacity(hs.len() + 1);
    polys.push(a);
    polys.extend(hs);
    let mut total: usize = polys.iter().map(Vec::len).sum();
    let mut capped = false;
    if total > max_edges {
        capped = true;
        while polys.len() > 1 && total > max_edges {
            if let Some(p) = polys.pop() {
                total = total.saturating_sub(p.len());
            }
        }
    }
    // every edge, with where it is crossed by the others
    let mut edges: Vec<E> = Vec::new();
    for (pi, p) in polys.iter().enumerate() {
        for (i, a) in p.iter().enumerate() {
            let Some(b) = p.get((i + 1) % p.len()) else { continue };
            if js::hypot(b.x - a.x, b.y - a.y) > EPS {
                edges.push(E { a: *a, b: *b, pi, ts: vec![0.0, 1.0], bb: bbox(&[*a, *b]) });
            }
        }
    }
    let mut ys: Vec<f64> = Vec::new();
    for p in polys.iter().flatten() {
        ys.push(p.y);
    }
    for i in 0..edges.len() {
        for j in (i + 1)..edges.len() {
            let (t, u) = {
                let (Some(e), Some(f)) = (edges.get(i), edges.get(j)) else { continue };
                if !overlaps(&e.bb, &f.bb) {
                    continue;
                }
                let Some(t) = seg_cross(e.a, e.b, f.a, f.b) else { continue };
                (t, seg_cross(f.a, f.b, e.a, e.b))
            };
            let y = match edges.get_mut(i) {
                Some(e) => {
                    e.ts.push(t);
                    e.a.y + t * (e.b.y - e.a.y)
                }
                None => continue,
            };
            if let (Some(u), Some(f)) = (u, edges.get_mut(j)) {
                f.ts.push(u);
            }
            ys.push(y);
        }
    }
    // the area, slab by slab
    ys.sort_by(|p, q| cmp(*p, *q));
    ys.dedup();
    let mut area = 0.0;
    for w2 in ys.windows(2) {
        let (Some(y0), Some(y1)) = (w2.first().copied(), w2.get(1).copied()) else { continue };
        let h = y1 - y0;
        if h < EPS {
            continue;
        }
        let ym = (y0 + y1) / 2.0;
        let mut xs: Vec<(f64, usize)> = Vec::new();
        for e in &edges {
            if (e.a.y > ym) == (e.b.y > ym) {
                continue;
            }
            xs.push((e.a.x + ((ym - e.a.y) * (e.b.x - e.a.x)) / (e.b.y - e.a.y), e.pi));
        }
        xs.sort_by(|p, q| cmp(p.0, q.0));
        let mut par = vec![false; polys.len()];
        let mut holes_in: i64 = 0;
        let mut w = 0.0;
        for (k, (x, pi)) in xs.iter().enumerate() {
            let on = par.get(*pi).copied().unwrap_or(false);
            if *pi > 0 {
                holes_in = holes_in.saturating_add(if on { -1 } else { 1 });
            }
            if let Some(slot) = par.get_mut(*pi) {
                *slot = !on;
            }
            if let Some(next) = xs.get(k + 1)
                && par.first().copied().unwrap_or(false)
                && holes_in == 0
            {
                w += next.0 - x;
            }
        }
        area += w * h;
    }
    // the boundary pieces
    let in_hole = |x: f64, y: f64, skip: Option<usize>| polys.iter().enumerate().skip(1).any(|(k, h)| Some(k) != skip && point_in(x, y, h));
    let mut out: Vec<ClipEdge> = Vec::new();
    let (mut outline_length, mut cut_length) = (0.0, 0.0);
    let outline_poly = polys.first().map(Vec::as_slice).unwrap_or(&[]);
    for e in &edges {
        let mut ts: Vec<f64> = e.ts.iter().map(|t| js::round(t * 1e9) / 1e9).collect();
        ts.sort_by(|p, q| cmp(*p, *q));
        ts.dedup();
        for w2 in ts.windows(2) {
            let (Some(t0), Some(t1)) = (w2.first().copied(), w2.get(1).copied()) else { continue };
            if t1 - t0 < 1e-9 {
                continue;
            }
            let tm = (t0 + t1) / 2.0;
            let (mx, my) = (e.a.x + tm * (e.b.x - e.a.x), e.a.y + tm * (e.b.y - e.a.y));
            let keep = if e.pi == 0 { !in_hole(mx, my, None) } else { point_in(mx, my, outline_poly) && !in_hole(mx, my, Some(e.pi)) };
            if !keep {
                continue;
            }
            let pa = P2 { x: e.a.x + t0 * (e.b.x - e.a.x), y: e.a.y + t0 * (e.b.y - e.a.y) };
            let pb = P2 { x: e.a.x + t1 * (e.b.x - e.a.x), y: e.a.y + t1 * (e.b.y - e.a.y) };
            let l = js::hypot(pb.x - pa.x, pb.y - pa.y);
            if e.pi == 0 {
                outline_length += l;
            } else {
                cut_length += l;
            }
            out.push(ClipEdge { a: pa, b: pb, cut: e.pi != 0 });
        }
    }
    Region { area, perimeter: outline_length + cut_length, outline_length, cut_length, edges: out, capped, polys }
}
