//! io/view-cut.js (0.16): cut the shown polygons of the model by section planes and close each cut solid with flat caps.
//! 64-bit. Each plane in turn clips every polygon to its kept side; the edges left open on the plane are chained into
//! loops (outer loops and holes), and the loops are triangulated into cap faces. Only closed parts of an object are
//! capped, so an open box is cut but not filled. A later plane clips the earlier caps like any other face.

use cc_m3d::earcut::earcut;
use cc_m3d::js;
use cc_m3d::omap::OMap;
use cc_m3d::vec::P3;

const EPS: f64 = 1e-7;

/// A polygon of the view: its object, corners, colour (0–255) and, for the caps this module makes, the plane, normal and
/// the part it belongs to.
#[derive(Clone, Debug, PartialEq)]
pub struct CutPoly {
    pub obj: f64,
    pub pts: Vec<P3>,
    pub col: Option<[f64; 3]>,
    pub cap: Option<usize>,
    pub n: Option<P3>,
    pub part: usize,
    pub closed: bool,
}
impl CutPoly {
    pub fn new(obj: f64, pts: Vec<P3>, col: Option<[f64; 3]>) -> CutPoly {
        CutPoly { obj, pts, col, cap: None, n: None, part: 0, closed: false }
    }
}

/// A section plane: `n` is the unit normal pointing at what is cut away; what is kept has n·p <= d.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plane {
    pub n: P3,
    pub d: f64,
}

fn q(v: f64) -> String {
    js::num_str(js::round(v * 1e6))
}
/// `vkey(p)`: the point rounded to a micrometre, as text (the order of these texts matters: they are compared as strings).
pub fn vkey(p: P3) -> String {
    format!("{},{},{}", q(p[0]), q(p[1]), q(p[2]))
}
fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: P3, b: P3) -> P3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
/// `newell(pts)`: the polygon's area vector.
pub fn newell(pts: &[P3]) -> P3 {
    let (mut x, mut y, mut z) = (0.0, 0.0, 0.0);
    for i in 0..pts.len() {
        let a = pts[i];
        let b = pts[(i + 1) % pts.len()];
        x += (a[1] - b[1]) * (a[2] + b[2]);
        y += (a[2] - b[2]) * (a[0] + b[0]);
        z += (a[0] - b[0]) * (a[1] + b[1]);
    }
    [x, y, z]
}

/// `planeBasis(n)`: the two axes of a plane with normal n, with ex × ey = n.
pub fn plane_basis(n: P3) -> (P3, P3) {
    let up = if n[2].abs() > 0.99 { [0.0, 1.0, 0.0] } else { [0.0, 0.0, 1.0] };
    let ex0 = cross(up, n);
    let l = js::or(js::hypot(&ex0), 1.0);
    let ex = [ex0[0] / l, ex0[1] / l, ex0[2] / l];
    (ex, cross(n, ex))
}

/// `area2(lp)`: the signed area of a 2D loop.
pub fn area2(lp: &[[f64; 2]]) -> f64 {
    let mut s = 0.0;
    for i in 0..lp.len() {
        let a = lp[i];
        let b = lp[(i + 1) % lp.len()];
        s += a[0] * b[1] - b[0] * a[1];
    }
    s / 2.0
}

/// `insideLoop(lp, p)`: even-odd containment.
pub fn inside_loop(lp: &[[f64; 2]], p: [f64; 2]) -> bool {
    let mut c = false;
    if lp.is_empty() {
        return c;
    }
    let mut j = lp.len() - 1;
    for i in 0..lp.len() {
        let a = lp[i];
        let b = lp[j];
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < a[0] + ((p[1] - a[1]) / (b[1] - a[1])) * (b[0] - a[0]) {
            c = !c;
        }
        j = i;
    }
    c
}

/// Triangles of a polygon, as corner lists.
fn triangulate(pts: &[P3]) -> Vec<Vec<P3>> {
    if pts.len() == 3 {
        return vec![pts.to_vec()];
    }
    let n = newell(pts);
    let a = [n[0].abs(), n[1].abs(), n[2].abs()];
    let (u, v) = if a[0] >= a[1] && a[0] >= a[2] {
        (1, 2)
    } else if a[1] >= a[2] {
        (0, 2)
    } else {
        (0, 1)
    };
    let mut flat = Vec::with_capacity(pts.len() * 2);
    for p in pts {
        flat.push(p[u]);
        flat.push(p[v]);
    }
    let idx = earcut(&flat, &[]);
    let mut out = Vec::new();
    for k in (0..idx.len()).step_by(3) {
        if k + 2 >= idx.len() {
            break;
        }
        let mut t = vec![pts[idx[k]], pts[idx[k + 1]], pts[idx[k + 2]]];
        if dot(newell(&t), n) < 0.0 {
            t.reverse();
        }
        out.push(t);
    }
    out
}

fn find(parent: &mut [usize], mut i: usize) -> usize {
    while parent[i] != i {
        parent[i] = parent[parent[i]];
        i = parent[i];
    }
    i
}

/// The connected parts of each object, and whether each part is closed (every edge met the same number of times both ways).
/// → (part, closed) for each polygon.
pub fn parts(polys: &[CutPoly]) -> Vec<(usize, bool)> {
    let mut parent: Vec<usize> = (0..polys.len()).collect();
    struct E {
        first: usize,
        balance: f64,
    }
    let mut edges: OMap<String, E> = OMap::new();
    for (i, p) in polys.iter().enumerate() {
        for k in 0..p.pts.len() {
            let a = vkey(p.pts[k]);
            let b = vkey(p.pts[(k + 1) % p.pts.len()]);
            if a == b {
                continue;
            }
            let key = format!("{}#{}", js::num_str(p.obj), if a < b { format!("{a}>{b}") } else { format!("{b}>{a}") });
            let lt = a < b;
            match edges.get_mut(&key) {
                None => edges.set(key, E { first: i, balance: if lt { 1.0 } else { -1.0 } }),
                Some(e) => {
                    let (x, y) = (find(&mut parent, i), find(&mut parent, e.first));
                    parent[x] = y;
                    e.balance += if lt { 1.0 } else { -1.0 };
                }
            }
        }
    }
    let mut open = std::collections::HashSet::new();
    let firsts: Vec<(usize, f64)> = edges.iter().map(|(_, e)| (e.first, e.balance)).collect();
    for (first, bal) in firsts {
        if bal != 0.0 {
            open.insert(find(&mut parent, first));
        }
    }
    (0..polys.len())
        .map(|i| {
            let r = find(&mut parent, i);
            (r, !open.contains(&r))
        })
        .collect()
}

/// Clip one convex polygon to n·p <= d (`dist` = n·p − d of each corner).
fn clip_convex(pts: &[P3], dist: &[f64]) -> Vec<P3> {
    let mut out = Vec::new();
    for i in 0..pts.len() {
        let j = (i + 1) % pts.len();
        let (a, b, da, db) = (pts[i], pts[j], dist[i], dist[j]);
        if da <= 0.0 {
            out.push(a);
        }
        if (da < 0.0 && db > 0.0) || (da > 0.0 && db < 0.0) {
            // worked from the same end whichever way the edge is walked, so two faces sharing it get the same point to the bit
            let (p, r, dp, dr) = if vkey(a) < vkey(b) { (a, b, da, db) } else { (b, a, db, da) };
            let t = dp / (dp - dr);
            out.push([p[0] + (r[0] - p[0]) * t, p[1] + (r[1] - p[1]) * t, p[2] + (r[2] - p[2]) * t]);
        }
    }
    out
}

/// The loops left open on the plane by the kept polygons of one part, turned to face the cut-away side.
fn open_loops(kept: &[&CutPoly], on_plane: &dyn Fn(P3) -> bool) -> Vec<Vec<P3>> {
    let mut dir: OMap<String, f64> = OMap::new();
    let mut at: std::collections::HashMap<String, P3> = std::collections::HashMap::new();
    for p in kept {
        for k in 0..p.pts.len() {
            let a = p.pts[k];
            let b = p.pts[(k + 1) % p.pts.len()];
            if !on_plane(a) || !on_plane(b) {
                continue;
            }
            let (ka, kb) = (vkey(a), vkey(b));
            if ka == kb {
                continue;
            }
            at.insert(ka.clone(), a);
            at.insert(kb.clone(), b);
            let key = format!("{ka}>{kb}");
            let c = dir.get(&key).copied().unwrap_or(0.0) + 1.0;
            dir.set(key, c);
        }
    }
    let mut out: OMap<String, Vec<String>> = OMap::new();
    let entries: Vec<(String, f64)> = dir.iter().map(|(k, c)| (k.clone(), *c)).collect();
    for (k, c) in &entries {
        let Some((a, b)) = k.split_once('>') else { continue };
        let back = dir.get(&format!("{b}>{a}")).copied().unwrap_or(0.0);
        let net = c - back;
        if net <= 0.0 {
            continue;
        }
        if !out.has(b) {
            out.set(b.to_string(), Vec::new());
        }
        if let Some(l) = out.get_mut(b) {
            // reversed: the cap runs the other way along the edge
            for _ in 0..(net as usize) {
                l.push(a.to_string());
            }
        }
    }
    let mut loops = Vec::new();
    let starts: Vec<String> = out.iter().map(|(k, _)| k.clone()).collect();
    for start in starts {
        loop {
            let Some(mut cur) = out.get_mut(&start).and_then(Vec::pop) else { break };
            let mut lp: Vec<P3> = vec![at.get(&start).copied().unwrap_or([f64::NAN; 3])];
            let mut guard = 0;
            let mut closed = false;
            while guard < 200_000 {
                guard += 1;
                if cur == start {
                    closed = true;
                    break;
                }
                lp.push(at.get(&cur).copied().unwrap_or([f64::NAN; 3]));
                let Some(nxt) = out.get_mut(&cur) else { break };
                let Some(x) = nxt.pop() else { break };
                cur = x;
            }
            if closed && lp.len() >= 3 {
                loops.push(lp);
            }
        }
    }
    loops
}

struct Lp {
    pts: Vec<P3>,
    flat: Vec<[f64; 2]>,
    area: f64,
}

/// Outer loops and their holes → cap triangles facing n.
fn cap_triangles(loops: Vec<Vec<P3>>, n: P3) -> Vec<Vec<P3>> {
    let (ex, ey) = plane_basis(n);
    let all: Vec<Lp> = loops
        .into_iter()
        .map(|pts| {
            let flat: Vec<[f64; 2]> = pts.iter().map(|p| [dot(*p, ex), dot(*p, ey)]).collect();
            let area = area2(&flat);
            Lp { pts, flat, area }
        })
        .filter(|l| l.area.abs() > 1e-12)
        .collect();
    let mut outers: Vec<usize> = (0..all.len()).filter(|i| all[*i].area > 0.0).collect();
    js::sort_by(&mut outers, |a, b| all[*a].area - all[*b].area);
    let mut holes_of: Vec<Vec<usize>> = vec![Vec::new(); all.len()];
    for hi in (0..all.len()).filter(|i| all[*i].area < 0.0) {
        let h = &all[hi];
        if h.flat.len() < 2 {
            continue;
        }
        // a point just off the middle of the hole's first edge, on the solid's side
        let (a, b) = (h.flat[0], h.flat[1]);
        let len = js::or(js::hypot(&[b[0] - a[0], b[1] - a[1]]), 1.0);
        let probe = [(a[0] + b[0]) / 2.0 - ((b[1] - a[1]) / len) * 1e-6, (a[1] + b[1]) / 2.0 + ((b[0] - a[0]) / len) * 1e-6];
        if let Some(o) = outers.iter().copied().find(|x| all[*x].area > -h.area && inside_loop(&all[*x].flat, probe)) {
            holes_of[o].push(hi);
        }
    }
    let mut tris = Vec::new();
    for o in outers {
        let ol = &all[o];
        let mut pts = ol.pts.clone();
        let mut flat: Vec<f64> = ol.flat.iter().flat_map(|p| [p[0], p[1]]).collect();
        let mut hole_at = Vec::new();
        for h in &holes_of[o] {
            hole_at.push(pts.len());
            pts.extend_from_slice(&all[*h].pts);
            flat.extend(all[*h].flat.iter().flat_map(|p| [p[0], p[1]]));
        }
        let idx = earcut(&flat, &hole_at);
        for k in (0..idx.len()).step_by(3) {
            if k + 2 >= idx.len() {
                break;
            }
            let mut t = vec![pts[idx[k]], pts[idx[k + 1]], pts[idx[k + 2]]];
            if dot(newell(&t), n) < 0.0 {
                t.reverse();
            }
            tris.push(t);
        }
    }
    tris
}

/// `cutPolys(polys, planes)`: the polygons cut by the planes, with caps added as triangles
/// (`cap` = the plane's index, `n` its normal, `col` none). Without planes the input comes back as it is.
pub fn cut_polys(input: &[CutPoly], planes: &[Plane]) -> Vec<CutPoly> {
    if planes.is_empty() {
        return input.to_vec();
    }
    let info = parts(input);
    let mut polys: Vec<CutPoly> = input.iter().zip(&info).map(|(p, i)| CutPoly { part: i.0, closed: i.1, ..p.clone() }).collect();
    for (pi, pl) in planes.iter().enumerate() {
        let n = pl.n;
        let mut kept: Vec<CutPoly> = Vec::new();
        let mut touched: OMap<String, (f64, bool)> = OMap::new();
        let scale = js::max(1.0, pl.d.abs());
        let dist_of = |p: P3| {
            let v = dot(n, p) - pl.d;
            if v.abs() <= EPS * scale { 0.0 } else { v }
        };
        let mut crossing = std::collections::HashSet::new();
        let mut away = std::collections::HashSet::new();
        for p in &polys {
            for v in &p.pts {
                let s = dist_of(*v);
                if s > 0.0 {
                    away.insert(p.part);
                } else if s < 0.0 {
                    crossing.insert(p.part);
                }
            }
        }
        for p in &polys {
            if !away.contains(&p.part) {
                kept.push(p.clone());
                continue;
            }
            if !crossing.contains(&p.part) {
                continue;
            }
            let dist: Vec<f64> = p.pts.iter().map(|v| dist_of(*v)).collect();
            let pk = p.part.to_string();
            if !touched.has(&pk) {
                touched.set(pk, (p.obj, p.closed));
            }
            if dist.iter().all(|v| *v == 0.0) {
                if dot(newell(&p.pts), n) > 0.0 {
                    kept.push(p.clone());
                }
                continue;
            }
            if dist.iter().all(|v| *v <= 0.0) {
                kept.push(p.clone());
                continue;
            }
            if dist.iter().all(|v| *v >= 0.0) {
                continue;
            }
            for tri in triangulate(&p.pts) {
                let td: Vec<f64> = tri.iter().map(|v| dist_of(*v)).collect();
                let c = clip_convex(&tri, &td);
                if c.len() >= 3 {
                    kept.push(CutPoly { pts: c, ..p.clone() });
                }
            }
        }
        let mut by_part: OMap<String, Vec<usize>> = OMap::new();
        for (i, p) in kept.iter().enumerate() {
            let pk = p.part.to_string();
            if touched.has(&pk) {
                if !by_part.has(&pk) {
                    by_part.set(pk.clone(), Vec::new());
                }
                if let Some(l) = by_part.get_mut(&pk) {
                    l.push(i);
                }
            }
        }
        let on_plane = |v: P3| dist_of(v) == 0.0;
        let groups: Vec<(String, Vec<usize>)> = by_part.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        let mut caps: Vec<CutPoly> = Vec::new();
        for (part, list) in groups {
            let Some(&(obj, closed)) = touched.get(&part) else { continue };
            if !closed {
                continue;
            }
            let refs: Vec<&CutPoly> = list.iter().map(|i| &kept[*i]).collect();
            for tri in cap_triangles(open_loops(&refs, &on_plane), n) {
                caps.push(CutPoly { obj, pts: tri, col: None, cap: Some(pi), n: Some(n), part: part.parse().unwrap_or(0), closed: true });
            }
        }
        kept.extend(caps);
        polys = kept;
    }
    polys
}
