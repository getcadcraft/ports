//! magnetmesh.js (0.17.0): a 2-D triangle mesh of sketch profiles for the magnet solver. The profiles are closed polygons (a magnet, a coil, a steel yoke,
//! an air gap) laid in a rectangular air box. The mesh conforms to every polygon edge, so a material boundary is a mesh line; the triangles are well shaped
//! (no angle under `min_angle`, 20 degrees by default, away from sharp input corners) and graded by a size field.
//!
//! Method: Delaunay refinement, J. R. Ruppert, "A Delaunay refinement algorithm for quality 2-dimensional mesh generation", J. Algorithms 18 (1995)
//! 548-585, with the segment-splitting rule of J. R. Shewchuk, "Delaunay Refinement Mesh Generation" (PhD thesis, CMU-CS-97-137, 1997) ch. 3: Bowyer-Watson
//! insertion of the polygon vertices inside a super triangle; a subsegment whose diametral circle holds another vertex is split at its midpoint; a triangle
//! whose circumradius to shortest edge ratio is over 1/(2 sin minAngle), or whose circumradius exceeds the size field, gets its circumcentre inserted (or,
//! when that would encroach a subsegment, that subsegment is split). Triangles outside the box are dropped, each triangle takes the region of the last
//! polygon that holds its centroid (paint order; the air is region 0), and the nodes are renumbered by reverse Cuthill-McKee.

use crate::js;

const EPS: f64 = 1e-14;
type P2 = [f64; 2];

fn orient(ax: f64, ay: f64, bx: f64, by: f64, cx: f64, cy: f64) -> f64 {
    (bx - ax) * (cy - ay) - (by - ay) * (cx - ax)
}
/// > 0 when d is inside the circle through counter-clockwise a, b, c.
#[allow(clippy::too_many_arguments)]
fn in_circle(ax: f64, ay: f64, bx: f64, by: f64, cx: f64, cy: f64, dx: f64, dy: f64) -> f64 {
    let (adx, ady, bdx, bdy, cdx, cdy) = (ax - dx, ay - dy, bx - dx, by - dy, cx - dx, cy - dy);
    (adx * adx + ady * ady) * (bdx * cdy - cdx * bdy)
        + (bdx * bdx + bdy * bdy) * (cdx * ady - adx * cdy)
        + (cdx * cdx + cdy * cdy) * (adx * bdy - bdx * ady)
}
fn in_poly(x: f64, y: f64, poly: &[P2]) -> bool {
    let mut c = false;
    let mut j = poly.len().wrapping_sub(1);
    for i in 0..poly.len() {
        let [xi, yi] = poly[i];
        let [xj, yj] = poly[j];
        if (yi > y) != (yj > y) && x < (xj - xi) * (y - yi) / (yj - yi) + xi {
            c = !c;
        }
        j = i;
    }
    c
}
fn seg_dist(x: f64, y: f64, a: P2, b: P2) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l2 = dx * dx + dy * dy;
    let t = if l2 > 0.0 { js::max(0.0, js::min(1.0, ((x - a[0]) * dx + (y - a[1]) * dy) / l2)) } else { 0.0 };
    js::hypot2(x - a[0] - t * dx, y - a[1] - t * dy)
}

/// A zone of a size field: a polygon or a box `[x0, y0, x1, y1]`, and the edge length wanted in it.
#[derive(Clone, Debug)]
pub struct Zone {
    pub poly: Vec<P2>,
    pub h: f64,
}
impl Zone {
    /// A zone given as a box.
    pub fn from_box(b: [f64; 4], h: f64) -> Zone {
        Zone { poly: vec![[b[0], b[1]], [b[2], b[1]], [b[2], b[3]], [b[0], b[3]]], h }
    }
}

/// `sizeField({ base, grow, zones })`: the edge length wanted at a point: near a zone `h`, growing by `grow` per unit distance up to `base`.
pub fn size_field(base: f64, grow: f64, zones: Vec<Zone>) -> impl Fn(f64, f64) -> f64 {
    move |x, y| {
        let mut h = base;
        for z in &zones {
            let mut d = 0.0;
            if !in_poly(x, y, &z.poly) {
                d = f64::INFINITY;
                for i in 0..z.poly.len() {
                    d = js::min(d, seg_dist(x, y, z.poly[i], z.poly[(i + 1) % z.poly.len()]));
                }
            }
            h = js::min(h, z.h + grow * d);
        }
        h
    }
}

/// A closed polygon of one region.
#[derive(Clone, Debug)]
pub struct Loop {
    pub region: i32,
    pub poly: Vec<P2>,
}

/// The size wanted: a number (the edge length everywhere), a field, or nothing (a thirtieth of the box's diagonal).
pub enum Size<'a> {
    None,
    Number(f64),
    Field(&'a dyn Fn(f64, f64) -> f64),
}

/// The mesh's numbers.
#[derive(Clone, Debug, PartialEq)]
pub struct Stats {
    pub points: usize,
    pub tris: usize,
    pub min_angle: f64,
    pub max_angle: f64,
    pub bandwidth: usize,
    pub steiner: usize,
    pub truncated: bool,
}

/// `meshProfile(...)`'s result: node coordinates (x, y per node), counter-clockwise triangles, the region of each triangle.
#[derive(Clone, Debug)]
pub struct ProfileMesh {
    pub nodes: Vec<f64>,
    pub tris: Vec<i32>,
    pub region: Vec<i32>,
    pub stats: Stats,
}

struct Mesher {
    x: Vec<f64>,
    y: Vec<f64>,
    tv: Vec<usize>,
    tn: Vec<i64>,
    dead: Vec<bool>,
    last: usize,
    diag: f64,
}

struct Placed {
    v: usize,
    made: Vec<usize>,
}

impl Mesher {
    fn add_v(&mut self, px: f64, py: f64) -> usize {
        self.x.push(px);
        self.y.push(py);
        self.x.len() - 1
    }
    fn new_tri(&mut self, a: usize, b: usize, c: usize) -> usize {
        self.tv.extend([a, b, c]);
        self.tn.extend([-1, -1, -1]);
        self.dead.push(false);
        self.dead.len() - 1
    }
    fn tri(&self, t: usize) -> [usize; 3] {
        [self.tv[3 * t], self.tv[3 * t + 1], self.tv[3 * t + 2]]
    }
    fn locate(&self, px: f64, py: f64) -> usize {
        let mut t = if self.dead[self.last] { self.dead.iter().rposition(|d| !*d).unwrap_or(0) } else { self.last };
        for guard in 0..(4 * self.dead.len() + 100) {
            let mut moved = false;
            for k in 0..3 {
                let i = (k + guard) % 3;
                let (a, b) = (self.tv[3 * t + (i + 1) % 3], self.tv[3 * t + (i + 2) % 3]);
                if orient(self.x[a], self.y[a], self.x[b], self.y[b], px, py) < 0.0 && self.tn[3 * t + i] >= 0 {
                    t = self.tn[3 * t + i] as usize;
                    moved = true;
                    break;
                }
            }
            if !moved {
                return t;
            }
        }
        for t2 in 0..self.dead.len() {
            if self.dead[t2] {
                continue;
            }
            let [a, b, c] = self.tri(t2);
            if orient(self.x[a], self.y[a], self.x[b], self.y[b], px, py) >= 0.0
                && orient(self.x[b], self.y[b], self.x[c], self.y[c], px, py) >= 0.0
                && orient(self.x[c], self.y[c], self.x[a], self.y[a], px, py) >= 0.0
            {
                return t2;
            }
        }
        t
    }
    /// Insert a point; an existing vertex when the point coincides with one (no triangles made).
    fn place(&mut self, px: f64, py: f64) -> Placed {
        let t0 = self.locate(px, py);
        for v in self.tri(t0) {
            if js::hypot2(self.x[v] - px, self.y[v] - py) < EPS * self.diag * 1e3 {
                return Placed { v, made: Vec::new() };
            }
        }
        let mut cav: Vec<usize> = vec![t0];
        let mut queue: Vec<usize> = vec![t0];
        struct Edge {
            a: usize,
            b: usize,
            nb: i64,
            from: usize,
        }
        let mut boundary: Vec<Edge> = Vec::new();
        while let Some(t) = queue.pop() {
            for i in 0..3 {
                let nb = self.tn[3 * t + i];
                let (a, b) = (self.tv[3 * t + (i + 1) % 3], self.tv[3 * t + (i + 2) % 3]);
                if nb >= 0 && cav.contains(&(nb as usize)) {
                    continue;
                }
                if nb >= 0 {
                    let [p, q, r] = self.tri(nb as usize);
                    if in_circle(self.x[p], self.y[p], self.x[q], self.y[q], self.x[r], self.y[r], px, py) > 0.0 {
                        cav.push(nb as usize);
                        queue.push(nb as usize);
                        continue;
                    }
                }
                boundary.push(Edge { a, b, nb, from: t });
            }
        }
        let v = self.add_v(px, py);
        // the triangle whose boundary edge starts at a vertex (the last one set wins, as a `Map.set` does)
        let mut start_at: Vec<(usize, usize)> = Vec::new();
        let mut made: Vec<usize> = Vec::new();
        for e in &boundary {
            let k = self.new_tri(e.a, e.b, v);
            made.push(k);
            match start_at.iter_mut().find(|(a, _)| *a == e.a) {
                Some(s) => s.1 = k,
                None => start_at.push((e.a, k)),
            }
            self.tn[3 * k + 2] = e.nb;
            if e.nb >= 0 {
                for i in 0..3 {
                    if self.tn[3 * e.nb as usize + i] == e.from as i64 {
                        self.tn[3 * e.nb as usize + i] = k as i64;
                    }
                }
            }
        }
        for (idx, e) in boundary.iter().enumerate() {
            let k = made[idx];
            self.tn[3 * k] = start_at.iter().find(|(a, _)| *a == e.b).map_or(-1, |(_, k)| *k as i64);
            self.tn[3 * k + 1] = boundary.iter().position(|o| o.b == e.a).map_or(-1, |i| made[i] as i64);
        }
        for t in cav {
            self.dead[t] = true;
        }
        self.last = made.first().copied().unwrap_or(self.last);
        Placed { v, made }
    }
    /// The circumcircle of a triangle: centre, radius, shortest edge and centroid.
    fn circ(&self, t: usize) -> Option<Circ> {
        let [a, b, c] = self.tri(t);
        let (ax, ay) = (self.x[a], self.y[a]);
        let (bx, by, cx, cy) = (self.x[b] - ax, self.y[b] - ay, self.x[c] - ax, self.y[c] - ay);
        let d = 2.0 * (bx * cy - by * cx);
        if js::abs(d) < 1e-300 {
            return None;
        }
        let ux = (cy * (bx * bx + by * by) - by * (cx * cx + cy * cy)) / d;
        let uy = (bx * (cx * cx + cy * cy) - cx * (bx * bx + by * by)) / d;
        let sh = js::min(js::min(js::hypot2(bx, by), js::hypot2(cx, cy)), js::hypot2(bx - cx, by - cy));
        Some(Circ {
            x: ax + ux,
            y: ay + uy,
            r: js::hypot2(ux, uy),
            sh,
            gx: (self.x[a] + self.x[b] + self.x[c]) / 3.0,
            gy: (self.y[a] + self.y[b] + self.y[c]) / 3.0,
        })
    }
    fn real(&self, t: usize) -> bool {
        self.tv[3 * t] > 2 && self.tv[3 * t + 1] > 2 && self.tv[3 * t + 2] > 2
    }
}

struct Circ {
    x: f64,
    y: f64,
    r: f64,
    sh: f64,
    gx: f64,
    gy: f64,
}

fn encroaches(m: &Mesher, s: [usize; 2], px: f64, py: f64) -> bool {
    let [a, b] = s;
    if px == m.x[a] && py == m.y[a] {
        return false;
    }
    if px == m.x[b] && py == m.y[b] {
        return false;
    }
    let (mx, my) = ((m.x[a] + m.x[b]) / 2.0, (m.y[a] + m.y[b]) / 2.0);
    let r2 = ((m.x[a] - m.x[b]) * (m.x[a] - m.x[b]) + (m.y[a] - m.y[b]) * (m.y[a] - m.y[b])) / 4.0;
    (px - mx) * (px - mx) + (py - my) * (py - my) < r2 * (1.0 - 1e-12)
}

/// `meshProfile({ box, loops, size, minAngle, maxPoints })`.
pub fn mesh_profile(bx: [f64; 4], loops: &[Loop], size: &Size, min_angle: f64, max_points: usize) -> Result<ProfileMesh, String> {
    let [x0, y0, x1, y1] = bx;
    if !(x1 > x0 && y1 > y0) {
        return Err("The air box needs a positive width and height.".to_string());
    }
    let diag = js::hypot2(x1 - x0, y1 - y0);
    let h = |x: f64, y: f64| -> f64 {
        match size {
            Size::Field(f) => f(x, y),
            Size::Number(s) if s.is_finite() && *s > 0.0 => *s,
            _ => diag / 30.0,
        }
    };
    let ratio = 1.0 / (2.0 * js::sin(min_angle * std::f64::consts::PI / 180.0));
    let mut m = Mesher { x: Vec::new(), y: Vec::new(), tv: Vec::new(), tn: Vec::new(), dead: Vec::new(), last: 0, diag };
    let (cx0, cy0, big) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0, 1000.0 * diag);
    m.add_v(cx0 - 2.0 * big, cy0 - big);
    m.add_v(cx0 + 2.0 * big, cy0 - big);
    m.add_v(cx0, cy0 + 2.0 * big);
    m.last = m.new_tri(0, 1, 2);
    // the input: box and polygons as segments
    let mut segs: Vec<[usize; 2]> = Vec::new();
    let mut vertex_of: Vec<(String, usize)> = Vec::new();
    let mut vert = |m: &mut Mesher, x: f64, y: f64| -> usize {
        let key = format!("{:.14e},{:.14e}", x + 0.0, y + 0.0);
        if let Some((_, v)) = vertex_of.iter().find(|(k, _)| *k == key) {
            return *v;
        }
        let v = m.place(x, y).v;
        vertex_of.push((key, v));
        v
    };
    let mut ring = |m: &mut Mesher, poly: &[P2], segs: &mut Vec<[usize; 2]>| {
        let ids: Vec<usize> = poly.iter().map(|[x, y]| vert(m, *x, *y)).collect();
        for i in 0..ids.len() {
            if ids[i] != ids[(i + 1) % ids.len()] {
                segs.push([ids[i], ids[(i + 1) % ids.len()]]);
            }
        }
    };
    ring(&mut m, &[[x0, y0], [x1, y0], [x1, y1], [x0, y1]], &mut segs);
    for l in loops {
        ring(&mut m, &l.poly, &mut segs);
    }
    let input_points = m.x.len();
    let mut truncated = false;
    let mut work: Vec<usize> = Vec::new();
    let split = |m: &mut Mesher, segs: &mut Vec<[usize; 2]>, work: &mut Vec<usize>, truncated: &mut bool, i: usize| -> Option<usize> {
        let [a, b] = segs[i];
        if m.x.len() >= max_points {
            *truncated = true;
            return None;
        }
        let r = m.place((m.x[a] + m.x[b]) / 2.0, (m.y[a] + m.y[b]) / 2.0);
        segs[i] = [a, r.v];
        segs.push([r.v, b]);
        work.extend(r.made.iter().copied());
        Some(r.v)
    };
    // every subsegment a new vertex encroaches is split, recursively
    let split_encroached = |m: &mut Mesher, segs: &mut Vec<[usize; 2]>, work: &mut Vec<usize>, truncated: &mut bool, px: f64, py: f64| {
        let mut again = true;
        while again && !*truncated {
            again = false;
            for i in 0..segs.len() {
                if encroaches(m, segs[i], px, py) && split(m, segs, work, truncated, i).is_some() {
                    again = true;
                    break;
                }
            }
        }
    };
    let mut changed = true;
    let mut round = 0;
    while changed && round < 200 && !truncated {
        changed = false;
        let mut i = 0;
        while i < segs.len() {
            let [a, b] = segs[i];
            let mut hit = false;
            let (mx, my) = ((m.x[a] + m.x[b]) / 2.0, (m.y[a] + m.y[b]) / 2.0);
            let r2 = ((m.x[a] - m.x[b]) * (m.x[a] - m.x[b]) + (m.y[a] - m.y[b]) * (m.y[a] - m.y[b])) / 4.0;
            let mut v = 3;
            while v < m.x.len() && !hit {
                if v != a && v != b && (m.x[v] - mx) * (m.x[v] - mx) + (m.y[v] - my) * (m.y[v] - my) < r2 * (1.0 - 1e-12) {
                    hit = true;
                }
                v += 1;
            }
            if hit && split(&mut m, &mut segs, &mut work, &mut truncated, i).is_some() {
                changed = true;
            }
            i += 1;
        }
        round += 1;
    }
    // refinement
    let inside_box = |x: f64, y: f64| x > x0 - 1e-12 * diag && x < x1 + 1e-12 * diag && y > y0 - 1e-12 * diag && y < y1 + 1e-12 * diag;
    let bad = |m: &Mesher, t: usize| -> Option<Circ> {
        if m.dead[t] || !m.real(t) {
            return None;
        }
        let c = m.circ(t)?;
        if !inside_box(c.gx, c.gy) {
            return None;
        }
        let want = h(c.gx, c.gy);
        if c.r / c.sh > ratio * (1.0 + 1e-9) || c.r > want / js::sqrt(3.0) * 1.1 { Some(c) } else { None }
    };
    for t in 0..m.dead.len() {
        if !m.dead[t] {
            work.push(t);
        }
    }
    let mut guard = 0usize;
    while !work.is_empty() && !truncated && guard < 50 * max_points {
        guard += 1;
        let Some(t) = work.pop() else { break };
        let Some(c) = bad(&m, t) else { continue };
        let mut hit: Option<usize> = (0..segs.len()).find(|&i| encroaches(&m, segs[i], c.x, c.y));
        if hit.is_none() && !inside_box(c.x, c.y) {
            let mut best = f64::INFINITY;
            for (i, [a, b]) in segs.iter().enumerate() {
                let d = seg_dist(c.x, c.y, [m.x[*a], m.y[*a]], [m.x[*b], m.y[*b]]);
                if d < best {
                    best = d;
                    hit = Some(i);
                }
            }
        }
        if let Some(hi) = hit {
            if let Some(v) = split(&mut m, &mut segs, &mut work, &mut truncated, hi) {
                let (vx, vy) = (m.x[v], m.y[v]);
                split_encroached(&mut m, &mut segs, &mut work, &mut truncated, vx, vy);
                work.push(t);
            }
            continue;
        }
        if m.x.len() >= max_points {
            truncated = true;
            break;
        }
        let r = m.place(c.x, c.y);
        work.extend(r.made.iter().copied());
        let (vx, vy) = (m.x[r.v], m.y[r.v]);
        split_encroached(&mut m, &mut segs, &mut work, &mut truncated, vx, vy);
    }
    // collect: triangles inside the box, regions by paint order, nodes renumbered
    let mut keep: Vec<usize> = Vec::new();
    for t in 0..m.dead.len() {
        if m.dead[t] || !m.real(t) {
            continue;
        }
        if let Some(c) = m.circ(t) {
            if inside_box(c.gx, c.gy) {
                keep.push(t);
            }
        }
    }
    let mut used: Vec<Option<usize>> = vec![None; m.x.len()];
    let mut order: Vec<usize> = Vec::new();
    for &t in &keep {
        for v in m.tri(t) {
            if used[v].is_none() {
                used[v] = Some(order.len());
                order.push(v);
            }
        }
    }
    let n = order.len();
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); n];
    let add = |adj: &mut Vec<Vec<usize>>, p: usize, q: usize| {
        if !adj[p].contains(&q) {
            adj[p].push(q);
        }
    };
    let ids = |t: usize| -> [usize; 3] {
        let [a, b, c] = m.tri(t);
        [used[a].unwrap_or(0), used[b].unwrap_or(0), used[c].unwrap_or(0)]
    };
    for &t in &keep {
        let [a, b, c] = ids(t);
        for (p, q) in [(a, b), (a, c), (b, a), (b, c), (c, a), (c, b)] {
            add(&mut adj, p, q);
        }
    }
    // reverse Cuthill-McKee
    let mut seen = vec![false; n];
    let mut perm: Vec<usize> = Vec::new();
    let mut by_deg: Vec<usize> = (0..n).collect();
    by_deg.sort_by_key(|&i| adj[i].len());
    for s in by_deg {
        if seen[s] {
            continue;
        }
        seen[s] = true;
        let mut q = vec![s];
        let mut h0 = 0;
        while h0 < q.len() {
            let u = q[h0];
            perm.push(u);
            let mut nb = adj[u].clone();
            nb.sort_by_key(|&i| adj[i].len());
            for w in nb {
                if !seen[w] {
                    seen[w] = true;
                    q.push(w);
                }
            }
            h0 += 1;
        }
    }
    perm.reverse();
    let mut new_idx = vec![0usize; n];
    for (k, old) in perm.iter().enumerate() {
        new_idx[*old] = k;
    }
    let mut nodes = vec![0.0; 2 * n];
    for (old, v) in order.iter().enumerate() {
        let k = new_idx[old];
        nodes[2 * k] = m.x[*v];
        nodes[2 * k + 1] = m.y[*v];
    }
    let mut tris = vec![0i32; 3 * keep.len()];
    let mut region = vec![0i32; keep.len()];
    let (mut min_a, mut max_a, mut bw) = (180.0f64, 0.0f64, 0usize);
    for (i, &t) in keep.iter().enumerate() {
        let [a0, b0, c0] = ids(t);
        let (a, b, c) = (new_idx[a0], new_idx[b0], new_idx[c0]);
        tris[3 * i] = a as i32;
        tris[3 * i + 1] = b as i32;
        tris[3 * i + 2] = c as i32;
        let d = |p: usize, q: usize| if p > q { p - q } else { q - p };
        bw = bw.max(d(a, b)).max(d(b, c)).max(d(a, c));
        let gx = (nodes[2 * a] + nodes[2 * b] + nodes[2 * c]) / 3.0;
        let gy = (nodes[2 * a + 1] + nodes[2 * b + 1] + nodes[2 * c + 1]) / 3.0;
        let mut rg = 0;
        for l in loops {
            if in_poly(gx, gy, &l.poly) {
                rg = l.region;
            }
        }
        region[i] = rg;
        let pts = [[nodes[2 * a], nodes[2 * a + 1]], [nodes[2 * b], nodes[2 * b + 1]], [nodes[2 * c], nodes[2 * c + 1]]];
        for k in 0..3 {
            let (p, q, r) = (pts[k], pts[(k + 1) % 3], pts[(k + 2) % 3]);
            let (ux, uy, vx, vy) = (q[0] - p[0], q[1] - p[1], r[0] - p[0], r[1] - p[1]);
            let ang = js::atan2(js::abs(ux * vy - uy * vx), ux * vx + uy * vy) * 180.0 / std::f64::consts::PI;
            min_a = js::min(min_a, ang);
            max_a = js::max(max_a, ang);
        }
    }
    let stats = Stats {
        points: n,
        tris: keep.len(),
        min_angle: min_a,
        max_angle: max_a,
        bandwidth: bw,
        steiner: (m.x.len() as i64 - 3 - input_points as i64).max(0) as usize,
        truncated,
    };
    Ok(ProfileMesh { nodes, tris, region, stats })
}
