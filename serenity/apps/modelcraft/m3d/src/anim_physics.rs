//! anim/physics.js — simple rigid bodies (0.7 AN.5): drop, stack and collide. The JavaScript is our own implementation of
//! extended position-based dynamics for rigid bodies (Müller, Macklin, Chentanez, Jeschke, Kim, SCA 2020): small
//! substeps, contacts solved as position constraints with static friction, then restitution and dynamic friction on the
//! velocities. Shapes: a box (the placement's bounds, 26 touch points) or a sphere. Ported one for one.
//!
//! Spec gap: `simulate` returns `ms: 0` (the JS reads `performance.now()`; this crate has no clock).

use crate::anim_math::{M16, Q4, V3, add3, cross3, dot3, len3, scale3, sub3};

pub fn qmul(a: Q4, b: Q4) -> Q4 {
    [
        a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1],
        a[3] * b[1] - a[0] * b[2] + a[1] * b[3] + a[2] * b[0],
        a[3] * b[2] + a[0] * b[1] - a[1] * b[0] + a[2] * b[3],
        a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2],
    ]
}
pub fn qnorm(q: Q4) -> Q4 {
    let l = crate::js::hypot(&q);
    let l = if l == 0.0 || l.is_nan() { 1.0 } else { l };
    [q[0] / l, q[1] / l, q[2] / l, q[3] / l]
}
pub fn qconj(q: Q4) -> Q4 {
    [-q[0], -q[1], -q[2], q[3]]
}
/// Rotate v by unit quaternion q.
pub fn rot(q: Q4, v: V3) -> V3 {
    let u = [q[0], q[1], q[2]];
    let s = q[3];
    let c = add3(cross3(u, v), scale3(v, s));
    add3(v, scale3(cross3(u, c), 2.0))
}
pub fn rot_inv(q: Q4, v: V3) -> V3 {
    rot(qconj(q), v)
}
pub fn add4(a: Q4, b: Q4) -> Q4 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2], a[3] + b[3]]
}
pub fn scl4(a: Q4, k: f64) -> Q4 {
    [a[0] * k, a[1] * k, a[2] * k, a[3] * k]
}

#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub scale: V3,
    pub c: V3,
}

/// A rigid body. `kind` is "active" or "passive", `shape` "box" or "sphere".
#[derive(Clone, Debug)]
pub struct Body {
    pub id: String,
    pub kind: String,
    pub shape: String,
    pub half: V3,
    pub r: f64,
    pub x: V3,
    pub q: Q4,
    pub v: V3,
    pub w: V3,
    pub mass: f64,
    pub friction: f64,
    pub bounce: f64,
    pub place: Option<Place>,
    // prepared
    pub dynamic: bool,
    pub inv_mass: f64,
    pub inv_i: V3,
    pub pts: Vec<V3>,
    pub bound: f64,
    pub px: V3,
    pub pq: Q4,
    pub v_prev: V3,
    pub w_prev: V3,
}

impl Body {
    /// A body as `simulate` is given it (the prepared fields are filled by `simulate`).
    pub fn new(id: &str, kind: &str, shape: &str, half: V3, x: V3, q: Q4, mass: f64, friction: f64, bounce: f64) -> Body {
        Body {
            id: id.to_string(),
            kind: kind.to_string(),
            shape: shape.to_string(),
            half,
            r: half[0].max(half[1]).max(half[2]),
            x,
            q,
            v: [0.0; 3],
            w: [0.0; 3],
            mass,
            friction,
            bounce,
            place: None,
            dynamic: false,
            inv_mass: 0.0,
            inv_i: [0.0; 3],
            pts: Vec::new(),
            bound: 0.0,
            px: x,
            pq: q,
            v_prev: [0.0; 3],
            w_prev: [0.0; 3],
        }
    }
}

#[derive(Clone, Debug)]
pub struct BodyOpts {
    pub kind: String,
    pub shape: String,
    pub mass: f64,
    pub friction: f64,
    pub bounce: f64,
}
impl Default for BodyOpts {
    fn default() -> BodyOpts {
        BodyOpts { kind: "active".into(), shape: "box".into(), mass: 1.0, friction: 0.5, bounce: 0.1 }
    }
}

/// `matToQuat(x, y, z)`: the turn whose columns are the three unit vectors.
pub fn mat_to_quat(x: V3, y: V3, z: V3) -> Q4 {
    let (m00, m10, m20, m01, m11, m21, m02, m12, m22) = (x[0], x[1], x[2], y[0], y[1], y[2], z[0], z[1], z[2]);
    let tr = m00 + m11 + m22;
    let q: Q4 = if tr > 0.0 {
        let s = (tr + 1.0).sqrt() * 2.0;
        [(m21 - m12) / s, (m02 - m20) / s, (m10 - m01) / s, 0.25 * s]
    } else if m00 > m11 && m00 > m22 {
        let s = (1.0 + m00 - m11 - m22).sqrt() * 2.0;
        [0.25 * s, (m01 + m10) / s, (m02 + m20) / s, (m21 - m12) / s]
    } else if m11 > m22 {
        let s = (1.0 + m11 - m00 - m22).sqrt() * 2.0;
        [(m01 + m10) / s, 0.25 * s, (m12 + m21) / s, (m02 - m20) / s]
    } else {
        let s = (1.0 + m22 - m00 - m11).sqrt() * 2.0;
        [(m02 + m20) / s, (m12 + m21) / s, 0.25 * s, (m10 - m01) / s]
    };
    qnorm(q)
}

/// A rigid body from a placement: its definition's bounds, its world matrix (whose scale goes into the size).
pub fn body_from_placement(id: &str, w: &M16, min: V3, max: V3, o: &BodyOpts) -> Body {
    let hy = crate::js::hypot;
    let (sx, sy, sz) = (hy(&[w[0], w[1], w[2]]), hy(&[w[4], w[5], w[6]]), hy(&[w[8], w[9], w[10]]));
    let c = scale3(add3(min, max), 0.5);
    let hl = scale3(sub3(max, min), 0.5);
    let half = [(hl[0] * sx).max(1e-4), (hl[1] * sy).max(1e-4), (hl[2] * sz).max(1e-4)];
    let x = [w[0] / sx, w[1] / sx, w[2] / sx];
    let y = [w[4] / sy, w[5] / sy, w[6] / sy];
    let z = [w[8] / sz, w[9] / sz, w[10] / sz];
    let q = mat_to_quat(x, y, z);
    let centre = [
        w[0] * c[0] + w[4] * c[1] + w[8] * c[2] + w[12],
        w[1] * c[0] + w[5] * c[1] + w[9] * c[2] + w[13],
        w[2] * c[0] + w[6] * c[1] + w[10] * c[2] + w[14],
    ];
    let mut b = Body::new(id, &o.kind, &o.shape, half, centre, q, o.mass, o.friction, o.bounce);
    b.place = Some(Place { scale: [sx, sy, sz], c });
    b
}

/// The placement's world matrix with its body at state (x, q), its offset from the body's centre kept.
pub fn placement_at(body: &Body, x: V3, q: Q4) -> M16 {
    let (s, c) = match &body.place {
        Some(p) => (p.scale, p.c),
        None => ([1.0; 3], [0.0; 3]),
    };
    let xx = rot(q, [1.0, 0.0, 0.0]);
    let yy = rot(q, [0.0, 1.0, 0.0]);
    let zz = rot(q, [0.0, 0.0, 1.0]);
    let off = add3(add3(scale3(xx, s[0] * c[0]), scale3(yy, s[1] * c[1])), scale3(zz, s[2] * c[2]));
    let t = sub3(x, off);
    [
        xx[0] * s[0],
        xx[1] * s[0],
        xx[2] * s[0],
        0.0,
        yy[0] * s[1],
        yy[1] * s[1],
        yy[2] * s[1],
        0.0,
        zz[0] * s[2],
        zz[1] * s[2],
        zz[2] * s[2],
        0.0,
        t[0],
        t[1],
        t[2],
        1.0,
    ]
}

/// `prepare(b)`: the solver's copy of a body.
pub fn prepare(b: &Body) -> Body {
    let mut o = b.clone();
    o.q = qnorm(b.q);
    o.dynamic = b.kind == "active";
    o.inv_mass = if o.dynamic { 1.0 / b.mass } else { 0.0 };
    o.px = o.x;
    o.pq = o.q;
    o.v_prev = o.v;
    o.w_prev = o.w;
    if b.shape == "sphere" {
        // `b.r || max(half)`
        o.r = if b.r != 0.0 && !b.r.is_nan() { b.r } else { b.half[0].max(b.half[1]).max(b.half[2]) };
        let i = 0.4 * b.mass * o.r * o.r;
        o.inv_i = if o.dynamic { [1.0 / i, 1.0 / i, 1.0 / i] } else { [0.0; 3] };
    } else {
        let (a, c, d) = (2.0 * b.half[0], 2.0 * b.half[1], 2.0 * b.half[2]);
        let m = b.mass;
        o.inv_i =
            if o.dynamic { [12.0 / (m * (c * c + d * d)), 12.0 / (m * (a * a + d * d)), 12.0 / (m * (a * a + c * c))] } else { [0.0; 3] };
        o.pts.clear();
        for i in [-1.0, 0.0, 1.0] {
            for j in [-1.0, 0.0, 1.0] {
                for k in [-1.0, 0.0, 1.0] {
                    if i != 0.0 || j != 0.0 || k != 0.0 {
                        o.pts.push([i * b.half[0], j * b.half[1], k * b.half[2]]);
                    }
                }
            }
        }
    }
    o.bound = if b.shape == "sphere" { o.r } else { len3(b.half) };
    o
}

/// World inverse inertia applied to a vector: R · I⁻¹ · Rᵀ · v.
pub fn inv_iw(b: &Body, v: V3) -> V3 {
    let l = rot_inv(b.q, v);
    rot(b.q, [l[0] * b.inv_i[0], l[1] * b.inv_i[1], l[2] * b.inv_i[2]])
}

/// How far point p (world) is inside box b, and the normal out of b there (the nearest face).
fn in_box(b: &Body, p: V3, margin: f64) -> Option<(f64, V3)> {
    let l = rot_inv(b.q, sub3(p, b.x));
    let h = b.half;
    let ex = [h[0] + margin - l[0].abs(), h[1] + margin - l[1].abs(), h[2] + margin - l[2].abs()];
    if ex[0] < 0.0 || ex[1] < 0.0 || ex[2] < 0.0 {
        return None;
    }
    let a = if ex[0] < ex[1] {
        if ex[0] < ex[2] { 0 } else { 2 }
    } else if ex[1] < ex[2] {
        1
    } else {
        2
    };
    let mut nl = [0.0; 3];
    nl[a] = if l[a] >= 0.0 { 1.0 } else { -1.0 };
    Some((ex[a] - margin, rot(b.q, nl)))
}

/// A sphere against a box: (point on the sphere, normal from the box into the sphere, depth).
pub fn sphere_box(s: &Body, bx: &Body) -> Option<(V3, V3, f64)> {
    let l = rot_inv(bx.q, sub3(s.x, bx.x));
    let h = bx.half;
    let cp = [l[0].min(h[0]).max(-h[0]), l[1].min(h[1]).max(-h[1]), l[2].min(h[2]).max(-h[2])];
    let dv = sub3(l, cp);
    let dl = len3(dv);
    if dl > 1e-9 {
        if dl >= s.r {
            return None;
        }
        let n = rot(bx.q, scale3(dv, 1.0 / dl));
        return Some((sub3(s.x, scale3(n, s.r)), n, s.r - dl));
    }
    in_box(bx, s.x, 0.0).map(|(d, n)| (sub3(s.x, scale3(n, s.r)), n, d + s.r))
}

/// One contact of body `a` against body `b` (or the ground), measured again each time it is solved (`at`).
#[derive(Clone, Debug)]
pub enum Contact {
    GroundSphere { a: usize, z: f64 },
    GroundPoint { a: usize, pt: V3, z: f64 },
    SphereSphere { a: usize, b: usize },
    SphereBox { a: usize, b: usize },
    BoxSphere { a: usize, b: usize },
    BoxBox { a: usize, b: usize, pt: V3 },
}
impl Contact {
    pub fn a(&self) -> usize {
        match self {
            Contact::GroundSphere { a, .. }
            | Contact::GroundPoint { a, .. }
            | Contact::SphereSphere { a, .. }
            | Contact::SphereBox { a, .. }
            | Contact::BoxSphere { a, .. }
            | Contact::BoxBox { a, .. } => *a,
        }
    }
    pub fn b(&self) -> Option<usize> {
        match self {
            Contact::GroundSphere { .. } | Contact::GroundPoint { .. } => None,
            Contact::SphereSphere { b, .. } | Contact::SphereBox { b, .. } | Contact::BoxSphere { b, .. } | Contact::BoxBox { b, .. } => {
                Some(*b)
            }
        }
    }
    /// The contact as it is now: (p on A, n from B into A, depth), or None when it has come apart.
    pub fn at(&self, bodies: &[Body]) -> Option<(V3, V3, f64)> {
        match self {
            Contact::GroundSphere { a, z } => {
                let a = &bodies[*a];
                let d = z - (a.x[2] - a.r);
                (d > 0.0).then(|| ([a.x[0], a.x[1], a.x[2] - a.r], [0.0, 0.0, 1.0], d))
            }
            Contact::GroundPoint { a, pt, z } => {
                let a = &bodies[*a];
                let p = add3(a.x, rot(a.q, *pt));
                let d = z - p[2];
                (d > 0.0).then_some((p, [0.0, 0.0, 1.0], d))
            }
            Contact::SphereSphere { a, b } => {
                let (a, b) = (&bodies[*a], &bodies[*b]);
                let dv = sub3(a.x, b.x);
                let dl = len3(dv);
                let d = a.r + b.r - dl;
                if !(d > 0.0) || dl < 1e-12 {
                    return None;
                }
                let n = scale3(dv, 1.0 / dl);
                Some((sub3(a.x, scale3(n, a.r)), n, d))
            }
            Contact::SphereBox { a, b } => sphere_box(&bodies[*a], &bodies[*b]),
            Contact::BoxSphere { a, b } => {
                sphere_box(&bodies[*b], &bodies[*a]).map(|(p, n, d)| (add3(p, scale3(n, d)), scale3(n, -1.0), d))
            }
            Contact::BoxBox { a, b, pt } => {
                let a = &bodies[*a];
                let p = add3(a.x, rot(a.q, *pt));
                match in_box(&bodies[*b], p, 0.0) {
                    Some((d, n)) if d > 0.0 => Some((p, n, d)),
                    _ => None,
                }
            }
        }
    }
}

/// Contacts of body `ia` against body `ib` or the ground (`ground` = Some(z)).
pub fn contacts(bodies: &[Body], ia: usize, ib: Option<usize>, ground: Option<f64>) -> Vec<Contact> {
    let mut out = Vec::new();
    let a = &bodies[ia];
    if let Some(z) = ground {
        if a.shape == "sphere" {
            if a.x[2] - a.r < z + 1e-3 {
                out.push(Contact::GroundSphere { a: ia, z });
            }
        } else {
            for pt in &a.pts {
                if add3(a.x, rot(a.q, *pt))[2] >= z + 1e-3 {
                    continue;
                }
                out.push(Contact::GroundPoint { a: ia, pt: *pt, z });
            }
        }
        return out;
    }
    let Some(ib) = ib else { return out };
    let b = &bodies[ib];
    if len3(sub3(a.x, b.x)) > a.bound + b.bound + 1e-3 {
        return out;
    }
    let (sa, sb) = (a.shape == "sphere", b.shape == "sphere");
    if sa && sb {
        out.push(Contact::SphereSphere { a: ia, b: ib });
        return out;
    }
    if sa && b.shape == "box" {
        out.push(Contact::SphereBox { a: ia, b: ib });
        return out;
    }
    if a.shape == "box" && sb {
        out.push(Contact::BoxSphere { a: ia, b: ib });
        return out;
    }
    for pt in &a.pts {
        if in_box(b, add3(a.x, rot(a.q, *pt)), 1e-3).is_none() {
            continue;
        }
        out.push(Contact::BoxBox { a: ia, b: ib, pt: *pt });
    }
    out
}

/// Move bodies apart along n by a positional correction of size c at points pa / pb (XPBD, compliance 0) → λ.
pub fn apply_positional(bodies: &mut [Body], ia: usize, ib: Option<usize>, pa: V3, pb: V3, n: V3, c: f64) -> f64 {
    let ra = sub3(pa, bodies[ia].x);
    let rb = ib.map(|b| sub3(pb, bodies[b].x));
    let ca = cross3(ra, n);
    let cb = rb.map(|r| cross3(r, n));
    let wa = bodies[ia].inv_mass + dot3(ca, inv_iw(&bodies[ia], ca));
    let wb = match (ib, cb) {
        (Some(b), Some(cb)) => bodies[b].inv_mass + dot3(cb, inv_iw(&bodies[b], cb)),
        _ => 0.0,
    };
    let w = wa + wb;
    if w <= 0.0 {
        return 0.0;
    }
    let lam = c / w;
    let p = scale3(n, lam);
    let nudge = |x: &mut Body, r: V3, pp: V3, s: f64| {
        if !x.dynamic {
            return;
        }
        x.x = add3(x.x, scale3(pp, s * x.inv_mass));
        let dw = inv_iw(x, cross3(r, scale3(pp, s)));
        x.q = qnorm(add4(x.q, scl4(qmul([dw[0], dw[1], dw[2], 0.0], x.q), 0.5)));
    };
    nudge(&mut bodies[ia], ra, p, 1.0);
    if let (Some(b), Some(rb)) = (ib, rb) {
        nudge(&mut bodies[b], rb, p, -1.0);
    }
    lam
}

/// The velocity of body `x` at point p (zero for the ground).
pub fn vel_at(x: Option<&Body>, p: V3) -> V3 {
    match x {
        Some(x) => add3(x.v, cross3(x.w, sub3(p, x.x))),
        None => [0.0; 3],
    }
}

/// The inverse mass two bodies show to a push along dir at p (their turning included).
pub fn gen_mass(a: &Body, b: Option<&Body>, p: V3, dir: V3) -> f64 {
    let ra = sub3(p, a.x);
    let ca = cross3(ra, dir);
    let mut w = a.inv_mass + dot3(ca, inv_iw(a, ca));
    if let Some(b) = b {
        let rb = sub3(p, b.x);
        let cb = cross3(rb, dir);
        w += b.inv_mass + dot3(cb, inv_iw(b, cb));
    }
    if w == 0.0 || w.is_nan() { 1e-12 } else { w }
}

/// An impulse of size j along dir at p: A gets +, B gets −.
pub fn apply_impulse(bodies: &mut [Body], ia: usize, ib: Option<usize>, p: V3, dir: V3, j: f64) {
    let jv = scale3(dir, j);
    if bodies[ia].dynamic {
        let a = &mut bodies[ia];
        a.v = add3(a.v, scale3(jv, a.inv_mass));
        let dw = inv_iw(a, cross3(sub3(p, a.x), jv));
        a.w = add3(a.w, dw);
    }
    if let Some(ib) = ib {
        if bodies[ib].dynamic {
            let b = &mut bodies[ib];
            b.v = sub3(b.v, scale3(jv, b.inv_mass));
            let dw = inv_iw(b, cross3(sub3(p, b.x), jv));
            b.w = sub3(b.w, dw);
        }
    }
}

/// An impulse that changes the relative velocity at p by dv (A gets +, B gets −).
pub fn apply_velocity(bodies: &mut [Body], ia: usize, ib: Option<usize>, p: V3, dv: V3) {
    let n = len3(dv);
    if n < 1e-12 {
        return;
    }
    let dir = scale3(dv, 1.0 / n);
    let ra = sub3(p, bodies[ia].x);
    let rb = ib.map(|b| sub3(p, bodies[b].x));
    let ca = cross3(ra, dir);
    let cb = rb.map(|r| cross3(r, dir));
    let mut w = bodies[ia].inv_mass + dot3(ca, inv_iw(&bodies[ia], ca));
    if let (Some(b), Some(cb)) = (ib, cb) {
        w += bodies[b].inv_mass + dot3(cb, inv_iw(&bodies[b], cb));
    }
    if w <= 0.0 {
        return;
    }
    let j = scale3(dir, n / w);
    if bodies[ia].dynamic {
        let a = &mut bodies[ia];
        a.v = add3(a.v, scale3(j, a.inv_mass));
        let dw = inv_iw(a, cross3(ra, j));
        a.w = add3(a.w, dw);
    }
    if let (Some(ib), Some(rb)) = (ib, rb) {
        if bodies[ib].dynamic {
            let b = &mut bodies[ib];
            b.v = sub3(b.v, scale3(j, b.inv_mass));
            let dw = inv_iw(b, cross3(rb, j));
            b.w = sub3(b.w, dw);
        }
    }
}

#[derive(Clone, Debug)]
pub struct SimOpts {
    pub gravity: V3,
    /// `ground: {on, z}`; None = no ground
    pub ground: Option<(bool, f64)>,
    pub fps: f64,
    pub from: f64,
    pub to: f64,
    pub substeps: f64,
    pub max_steps: f64,
}
impl Default for SimOpts {
    fn default() -> SimOpts {
        SimOpts { gravity: [0.0, 0.0, -9.81], ground: Some((true, 0.0)), fps: 30.0, from: 0.0, to: 3.0, substeps: 20.0, max_steps: 2e6 }
    }
}

/// One frame: every body's (id, centre, turn).
pub type Frame = Vec<(String, V3, Q4)>;

pub struct SimOut {
    pub frames: Vec<Frame>,
    pub steps: f64,
    pub ms: f64,
    pub settled: bool,
}

struct Live {
    c: Contact,
    p: V3,
    n: V3,
    lam: f64,
    target: f64,
}

pub fn simulate(input: &[Body], o: &SimOpts) -> SimOut {
    let mut b: Vec<Body> = input.iter().map(prepare).collect();
    let dyn_idx: Vec<usize> = (0..b.len()).filter(|i| b[*i].dynamic).collect();
    let n_frames = (crate::js::round((o.to - o.from) * o.fps) + 1.0).max(1.0);
    let h = 1.0 / o.fps / o.substeps;
    let snap = |b: &[Body]| -> Frame { b.iter().map(|x| (x.id.clone(), x.x, x.q)).collect() };
    let mut frames = vec![snap(&b)];
    let mut steps = 0.0;
    let g = o.gravity;
    let mut f = 1.0;
    while f < n_frames && steps < o.max_steps {
        let mut s = 0.0;
        while s < o.substeps {
            for &i in &dyn_idx {
                let x = &mut b[i];
                x.px = x.x;
                x.pq = x.q;
                x.v = add3(x.v, scale3(g, h));
                x.x = add3(x.x, scale3(x.v, h));
                x.q = qnorm(add4(x.q, scl4(qmul([x.w[0], x.w[1], x.w[2], 0.0], x.q), 0.5 * h)));
            }
            // contacts
            let mut cs: Vec<Contact> = Vec::new();
            for i in 0..b.len() {
                if !b[i].dynamic {
                    continue;
                }
                if let Some((true, z)) = o.ground {
                    cs.extend(contacts(&b, i, None, Some(z)));
                }
                for j in 0..b.len() {
                    if j == i {
                        continue;
                    }
                    if b[j].dynamic && j < i {
                        continue;
                    }
                    cs.extend(contacts(&b, i, Some(j), None));
                    if b[j].dynamic {
                        cs.extend(contacts(&b, j, Some(i), None));
                    }
                }
            }
            // positions: push out, then hold still where friction can
            let mut live: Vec<Live> = Vec::new();
            for c in cs {
                let (ia, ib) = (c.a(), c.b());
                let Some((gp, gn, gd)) = c.at(&b) else { continue };
                let (pa, pb) = (gp, gp);
                let lam = apply_positional(&mut b, ia, ib, pa, pb, gn, gd);
                let a = &b[ia];
                let ra = rot_inv(a.pq, sub3(gp, a.px));
                let p_prev = add3(a.px, rot(a.pq, ra));
                let p_now = gp;
                let mut slide = sub3(p_now, p_prev);
                if let Some(ib) = ib {
                    let o2 = &b[ib];
                    if o2.dynamic {
                        let rb = rot_inv(o2.pq, sub3(gp, o2.px));
                        slide = sub3(slide, sub3(add3(o2.x, rot(o2.q, rb)), add3(o2.px, rot(o2.pq, rb))));
                    }
                }
                let st = sub3(slide, scale3(gn, dot3(slide, gn)));
                let stl = len3(st);
                let mu = match ib {
                    Some(ib) => (b[ia].friction * b[ib].friction).sqrt(),
                    None => b[ia].friction,
                };
                if stl > 1e-12 && stl < mu * lam.abs() * 1.5 + 1e-9 {
                    apply_positional(&mut b, ia, ib, pa, pb, scale3(st, -1.0 / stl), stl);
                }
                live.push(Live { c, p: gp, n: gn, lam, target: 0.0 });
            }
            // velocities from positions
            for &i in &dyn_idx {
                let x = &mut b[i];
                x.v_prev = x.v;
                x.w_prev = x.w;
                x.v = scale3(sub3(x.x, x.px), 1.0 / h);
                let dq = qmul(x.q, qconj(x.pq));
                x.w = scale3([dq[0], dq[1], dq[2]], (2.0 / h) * if dq[3] >= 0.0 { 1.0 } else { -1.0 });
            }
            // dynamic friction, then the normal speeds
            live.retain(|c| c.lam != 0.0 && !c.lam.is_nan());
            for c in live.iter_mut() {
                let (ia, ib) = (c.c.a(), c.c.b());
                let vr = sub3(vel_at(Some(&b[ia]), c.p), vel_at(ib.map(|i| &b[i]), c.p));
                let vn = dot3(vr, c.n);
                let vt = sub3(vr, scale3(c.n, vn));
                let vtl = len3(vt);
                let mu = match ib {
                    Some(ib) => (b[ia].friction * b[ib].friction).sqrt(),
                    None => b[ia].friction,
                };
                if vtl > 1e-9 {
                    let dir = scale3(vt, -1.0 / vtl);
                    let gm = gen_mass(&b[ia], ib.map(|i| &b[i]), c.p, dir);
                    apply_impulse(&mut b, ia, ib, c.p, dir, ((mu * c.lam.abs()) / h).min(vtl / gm));
                }
                let a = &b[ia];
                let va = add3(a.v_prev, cross3(a.w_prev, sub3(c.p, a.x)));
                let vb = match ib {
                    Some(ib) => {
                        let o2 = &b[ib];
                        add3(o2.v_prev, cross3(o2.w_prev, sub3(c.p, o2.x)))
                    }
                    None => [0.0; 3],
                };
                let v_prev_n = dot3(sub3(va, vb), c.n);
                let e = if v_prev_n.abs() < 2.0 * dot3(g, c.n).abs() * h {
                    0.0
                } else {
                    match ib {
                        Some(ib) => b[ia].bounce.max(b[ib].bounce),
                        None => b[ia].bounce,
                    }
                };
                c.target = -e * v_prev_n.min(0.0);
            }
            for _ in 0..4 {
                for c in live.iter() {
                    let (ia, ib) = (c.c.a(), c.c.b());
                    let vn = dot3(sub3(vel_at(Some(&b[ia]), c.p), vel_at(ib.map(|i| &b[i]), c.p)), c.n);
                    if (c.target - vn).abs() > 1e-9 {
                        apply_velocity(&mut b, ia, ib, c.p, scale3(c.n, c.target - vn));
                    }
                }
            }
            s += 1.0;
            steps += 1.0;
        }
        frames.push(snap(&b));
        f += 1.0;
    }
    let settled = dyn_idx.iter().all(|&i| len3(b[i].v) < 0.02 && len3(b[i].w) < 0.05);
    SimOut { frames, steps, ms: 0.0, settled }
}
