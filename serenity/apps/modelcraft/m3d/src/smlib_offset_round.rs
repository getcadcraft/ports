//! kernel-smlib/offset-round.js — a body grown by `d` with round corners, written straight from its topology: each face moved
//! out by `d`, a tube of radius `d` over each sharp edge (a cylinder over a line, a torus over a circle) and a ball patch over
//! each corner. Only for a body every one of whose sharp edges is convex, with flat, spherical and cylindrical faces and
//! straight and circle edges; anything else is left alone (`None`). The result goes through the caller's own checks against
//! the source. Ported from `modelcraft-0.17.0/app/kernel-smlib/offset-round.js` (shipped unchanged by ModelCraft and PartCraft).

use crate::smlib_topo::*;

/// The point of a line or circle record at `t`, and its unit tangent there.
fn at(c: &Curve, t: f64) -> (V3, V3) {
    if c.kind == CKind::Line {
        return (add(c.p, mul(c.d, t)), unit(c.d));
    }
    let (co, si) = (cos(t), sin(t));
    (add(c.c, add(mul(c.x, c.a * co), mul(c.y, c.a * si))), unit(add(mul(c.x, -c.a * si), mul(c.y, c.a * co))))
}

/// The outward normal of a face at a point of it.
fn normal(f: &Face, p: V3) -> V3 {
    let s = &f.s;
    let n = match s.kind {
        SKind::Plane => unit(s.n.unwrap_or([f64::NAN; 3])),
        SKind::Sphere => unit(sub(p, s.o)),
        _ => {
            let z = unit(s.z);
            let q = sub(p, s.o);
            unit(sub(q, mul(z, dot(q, z))))
        }
    };
    mul(n, f.out)
}

/// A rational arc from angle `a` to `b` as quadratic pieces: `[cos, sin, weight]` control points (radius 1) and its knots.
fn arc_pieces(a: f64, b: f64) -> (Vec<[f64; 3]>, Vec<f64>) {
    let n = 1f64.max(((b - a) / (std::f64::consts::PI / 2.0) - 1e-9).ceil()) as usize;
    let h = (b - a) / n as f64;
    let w = cos(h / 2.0);
    let mut cp = vec![[cos(a), sin(a), 1.0]];
    let mut knots = vec![a, a, a];
    for i in 0..n {
        let m = a + (i as f64 + 0.5) * h;
        let e = a + (i as f64 + 1.0) * h;
        cp.push([cos(m) / w, sin(m) / w, w]);
        cp.push([cos(e), sin(e), 1.0]);
        knots.push(e);
        knots.push(e);
        if i == n - 1 {
            knots.push(e);
        }
    }
    (cp, knots)
}

/// The piece of a torus between major angles `a0..a1` and tube angles `b0..b1`, as the exact rational surface record.
#[allow(clippy::too_many_arguments)]
pub fn torus_patch(o: V3, x: V3, y: V3, z: V3, big_r: f64, r: f64, a0: f64, a1: f64, b0: f64, b1: f64) -> Surf {
    let (uu, vv) = (arc_pieces(a0, a1), arc_pieces(b0, b1));
    let mut cps = Vec::new();
    let mut w = Vec::new();
    for [cu, su, wu] in &uu.0 {
        for [cv, sv, wv] in &vv.0 {
            let radius = big_r + r * cv;
            cps.extend(add(o, add(add(mul(x, radius * cu), mul(y, radius * su)), mul(z, r * sv))));
            w.push(wu * wv);
        }
    }
    Surf { kind: SKind::Nurbs, du: 2, dv: 2, ku: uu.1, kv: vv.1, cps, w, ..Surf::default() }
}

struct Use {
    fi: usize,
    sign: i64,
}

/// `roundGrown(t, d)`: the body of topology `t` grown by `d` with round corners, or `None`.
pub fn round_grown(t: &Topo, d: f64) -> Option<Topo> {
    if !(d > 0.0) {
        return None;
    }
    if t.faces.iter().any(|f| !matches!(f.s.kind, SKind::Plane | SKind::Sphere | SKind::Cylinder)) {
        return None;
    }
    if t.edges.iter().any(|e| !(e.c.kind == CKind::Line || (e.c.kind == CKind::Circle && (e.c.a - e.c.b).abs() <= 1e-12 * e.c.a))) {
        return None;
    }
    let first = *t.vertices.first()?;
    let size = t.vertices.iter().map(|p| len(sub(*p, first))).fold(d, f64::max);
    let same = |a: V3, b: V3| len(sub(a, b)) <= 1e-7 * size;
    let mut uses: Vec<Vec<Use>> = t.edges.iter().map(|_| Vec::new()).collect();
    for (fi, f) in t.faces.iter().enumerate() {
        for l in &f.loops {
            for &ce in l {
                uses.get_mut((ce.unsigned_abs() as usize).wrapping_sub(1))?.push(Use { fi, sign: ce.signum() });
            }
        }
    }
    if uses.iter().any(|u| u.len() != 2) {
        return None;
    }

    // a hole the growth just closes (radius d): its wall is gone, the rounds over its rims meet on its axis
    let gone: Vec<bool> = t.faces.iter().map(|f| f.s.kind == SKind::Cylinder && (f.s.r + d * f.out).abs() <= 1e-9 * size).collect();
    let mut vertices: Vec<V3> = Vec::new();
    let mut edges: Vec<Edge> = Vec::new();
    let mut faces: Vec<Face> = Vec::new();
    fn vertex_of(vertices: &mut Vec<V3>, same: &dyn Fn(V3, V3) -> bool, p: V3) -> usize {
        match vertices.iter().position(|q| same(p, *q)) {
            Some(i) => i,
            None => {
                vertices.push(p);
                vertices.len() - 1
            }
        }
    }
    // the edge of face fi beside source edge ei: the source's curve carried d along that face's normal
    let beside = |vertices: &mut Vec<V3>, ei: usize, fi: usize| -> Option<Edge> {
        let e = &t.edges[ei];
        let f = &t.faces[fi];
        let mid = at(&e.c, (e.t[0] + e.t[1]) / 2.0).0;
        let n = normal(f, mid);
        let c = if e.c.kind == CKind::Line {
            Curve { p: add(e.c.p, mul(n, d)), ..e.c.clone() }
        } else if f.s.kind == SKind::Plane {
            Curve { c: add(e.c.c, mul(n, d)), ..e.c.clone() }
        } else if f.s.kind == SKind::Sphere {
            let k = (f.s.r + d * f.out) / f.s.r;
            if !(k > 0.0) {
                return None;
            }
            Curve { c: add(f.s.o, mul(sub(e.c.c, f.s.o), k)), a: e.c.a * k, b: e.c.b * k, ..e.c.clone() }
        } else {
            // a circle round a cylinder's axis, or a straight line along it
            let z = unit(f.s.z);
            let axis = unit(cross(e.c.x, e.c.y));
            if len(cross(z, axis)) > 1e-9 {
                return None;
            }
            let k = (f.s.r + d * f.out) / f.s.r;
            if !(k > 0.0) {
                return None;
            }
            Curve { a: e.c.a * k, b: e.c.b * k, ..e.c.clone() }
        };
        // the ends must lie d out along the face's normal there
        let ends: Vec<V3> =
            e.t.iter()
                .map(|u| {
                    let p = at(&e.c, *u).0;
                    add(p, mul(normal(f, p), d))
                })
                .collect();
        if !e.t.iter().enumerate().all(|(j, u)| same(at(&c, *u).0, ends[j])) {
            return None;
        }
        let v0 = vertex_of(vertices, &same, ends[0]);
        let v1 = vertex_of(vertices, &same, ends[1]);
        Some(Edge { c, t: e.t, v: [v0, v1], ..Edge::default() })
    };
    // the little arc of radius d about a corner from one face's normal to another's
    struct Arc {
        p: V3,
        n1: V3,
        n2: V3,
        i: usize,
    }
    let mut arcs: Vec<Arc> = Vec::new();
    let arc = |vertices: &mut Vec<V3>, edges: &mut Vec<Edge>, arcs: &mut Vec<Arc>, p: V3, n1: V3, n2: V3| -> i64 {
        if let Some(got) = arcs.iter().find(|a| same(a.p, p) && len(sub(a.n1, n1)) < 1e-7 && len(sub(a.n2, n2)) < 1e-7) {
            return got.i as i64 + 1;
        }
        if let Some(back) = arcs.iter().find(|a| same(a.p, p) && len(sub(a.n1, n2)) < 1e-7 && len(sub(a.n2, n1)) < 1e-7) {
            return -(back.i as i64 + 1);
        }
        let c = dot(n1, n2).clamp(-1.0, 1.0);
        let y = unit(sub(n2, mul(n1, c)));
        let v0 = vertex_of(vertices, &same, add(p, mul(n1, d)));
        let v1 = vertex_of(vertices, &same, add(p, mul(n2, d)));
        edges.push(Edge { c: Curve::circle(p, n1, y, d, d), t: [0.0, libm::acos(c)], v: [v0, v1], ..Edge::default() });
        let i = edges.len() - 1;
        arcs.push(Arc { p, n1, n2, i });
        i as i64 + 1
    };

    // face index -> signed-free new edge number (1-based)
    let mut new_edge: Vec<Vec<(usize, i64)>> = t.edges.iter().map(|_| Vec::new()).collect();
    // the arcs at each source vertex, as the ball patch runs them
    let mut corners: Vec<Vec<i64>> = t.vertices.iter().map(|_| Vec::new()).collect();
    for ei in 0..t.edges.len() {
        let e = &t.edges[ei];
        let (u1, u2) = (&uses[ei][0], &uses[ei][1]);
        let (f1, f2) = (&t.faces[u1.fi], &t.faces[u2.fi]);
        let m = at(&e.c, (e.t[0] + e.t[1]) / 2.0);
        let (n1, n2) = (normal(f1, m.0), normal(f2, m.0));
        if gone[u1.fi] && gone[u2.fi] {
            continue;
        }
        let a = if gone[u1.fi] { None } else { Some(beside(&mut vertices, ei, u1.fi)?) };
        if len(sub(n1, n2)) < 1e-6 {
            let a = a?;
            edges.push(a);
            let id = edges.len() as i64;
            new_edge[ei].push((u1.fi, id));
            new_edge[ei].push((u2.fi, id));
            continue;
        }
        // convex: the other face's normal leans away from this face's own side of the edge
        let into = cross(n1, mul(m.1, u1.sign as f64));
        if !(dot(n2, into) < -1e-9) || u1.sign == u2.sign {
            return None;
        }
        let b = if gone[u2.fi] { None } else { Some(beside(&mut vertices, ei, u2.fi)?) };
        // (a side whose wall is gone is one point on the axis: no edge there)
        let i1 = match a {
            Some(x) => {
                edges.push(x);
                edges.len() as i64
            }
            None => 0,
        };
        let i2 = match b {
            Some(x) => {
                edges.push(x);
                edges.len() as i64
            }
            None => 0,
        };
        new_edge[ei].push((u1.fi, i1));
        new_edge[ei].push((u2.fi, i2));
        // the faces' normals at the two ends, P where the first face starts along this edge and Q where it ends
        let (vp, vq) = if u1.sign > 0 { (e.v[0], e.v[1]) } else { (e.v[1], e.v[0]) };
        let (tp, tq) = if u1.sign > 0 { (e.t[0], e.t[1]) } else { (e.t[1], e.t[0]) };
        let pp = at(&e.c, tp).0;
        let qq = at(&e.c, tq).0;
        let ap = arc(&mut vertices, &mut edges, &mut arcs, pp, normal(f1, pp), normal(f2, pp));
        let aq = arc(&mut vertices, &mut edges, &mut arcs, qq, normal(f1, qq), normal(f2, qq));
        let s = if e.c.kind == CKind::Line {
            // (its seam on the far side from the strip between the two faces' normals: a seam along the strip's own edge
            // leaves a piece of no length)
            let z = unit(e.c.d);
            let x = mul(unit(add(n1, n2)), -1.0);
            Surf { kind: SKind::Cylinder, o: e.c.p, z, x, y: cross(z, x), r: d, ..Surf::default() }
        } else {
            if !(e.c.a >= d * (1.0 - 1e-9)) {
                return None;
            }
            let z = unit(cross(e.c.x, e.c.y));
            // written as the exact rational patch over just the angles used (a closed torus would put its seams across it)
            let span = e.t[1] - e.t[0];
            let turn = |p: V3| -> [f64; 2] {
                let radial = unit(sub(p, e.c.c));
                let n = normal(f1, p);
                let m2 = normal(f2, p);
                let a1 = libm::atan2(dot(n, z), dot(n, radial));
                let mut a2 = libm::atan2(dot(m2, z), dot(m2, radial));
                while a2 - a1 > std::f64::consts::PI {
                    a2 -= 2.0 * std::f64::consts::PI;
                }
                while a1 - a2 > std::f64::consts::PI {
                    a2 += 2.0 * std::f64::consts::PI;
                }
                [a1.min(a2), a1.max(a2)]
            };
            let [lo, hi] = turn(m.0);
            let pad: f64 = 0.08;
            let axis_x = unit(e.c.x);
            let axis_y = unit(cross(z, axis_x));
            // (an end on the axis stops there: past it the patch would pass through itself)
            let pole = |v: f64| e.c.a + d * cos(v) <= 1e-9 * size;
            let room = pad.min((TAU - span) / 3.0);
            torus_patch(
                e.c.c,
                axis_x,
                axis_y,
                z,
                e.c.a,
                d,
                e.t[0] - room,
                e.t[1] + room,
                if pole(lo) { lo } else { lo - pad },
                if pole(hi) { hi } else { hi + pad },
            )
        };
        let lp: Vec<i64> = [-i1 * u1.sign, ap, i2 * -u2.sign, -aq].into_iter().filter(|x| *x != 0).collect();
        faces.push(Face { name: format!("round.edge#{ei}"), s, out: 1.0, loops: vec![lp], ..Face::default() });
        corners.get_mut(vp)?.push(-ap);
        corners.get_mut(vq)?.push(aq);
    }
    for (fi, f) in t.faces.iter().enumerate() {
        if gone[fi] {
            continue;
        }
        let mut s = f.s.clone();
        if s.kind == SKind::Plane {
            s.o = add(s.o, mul(unit(s.n.unwrap_or([f64::NAN; 3])), d * f.out));
        } else {
            s.r += d * f.out;
        }
        let loops = f
            .loops
            .iter()
            .map(|l| {
                l.iter()
                    .map(|&ce| {
                        let id = new_edge
                            .get((ce.unsigned_abs() as usize).wrapping_sub(1))
                            .and_then(|v| v.iter().find(|(k, _)| *k == fi))
                            .map(|(_, id)| *id)
                            .unwrap_or(0);
                        ce.signum() * id
                    })
                    .collect()
            })
            .collect();
        faces.push(Face { name: f.name.clone(), s, out: f.out, loops, ..Face::default() });
    }
    for vi in 0..t.vertices.len() {
        // two tubes meeting head on share one arc, run once each way
        let mut list: Vec<i64> = corners[vi].iter().copied().filter(|x| !corners[vi].contains(&-x)).collect();
        if list.is_empty() {
            continue;
        }
        if list.len() < 3 {
            return None;
        }
        let ends = |x: i64, edges: &[Edge]| -> Option<[usize; 2]> {
            let v = edges.get((x.unsigned_abs() as usize).wrapping_sub(1))?.v;
            Some(if x > 0 { v } else { [v[1], v[0]] })
        };
        let mut lp = vec![list.remove(0)];
        while !list.is_empty() {
            let last = ends(*lp.last()?, &edges)?[1];
            let k = list.iter().position(|x| ends(*x, &edges).is_some_and(|e| e[0] == last))?;
            lp.push(list.remove(k));
        }
        let o = t.vertices[vi];
        let mut sum = [0.0; 3];
        for x in &lp {
            sum = add(sum, sub(*vertices.get(ends(*x, &edges)?[0])?, o));
        }
        let z = unit(sum);
        let x = perpendicular(z);
        faces.push(Face {
            name: format!("round.corner#{vi}"),
            s: Surf { kind: SKind::Sphere, o, x, y: cross(z, x), z, r: d, ..Surf::default() },
            out: 1.0,
            loops: vec![lp],
            ..Face::default()
        });
    }
    Some(Topo { vertices, edges, faces })
}
