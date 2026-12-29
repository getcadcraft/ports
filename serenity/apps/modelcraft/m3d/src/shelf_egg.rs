//! shapes-shelf-egg.js (0.17.0; 0.16 MW.1719): the egg as a shell, and as two halves that slip, click or screw together, with a
//! flat base, a string hole and a cracked edge. No solid engine: everything is meshed here. Lengths are metres.
//!
//! - [`egg_plain`]: true when the sizes are the plain solid egg (the shelf keeps its old mesh for that).
//! - [`egg_plan`]: the measures of the egg of these sizes; `problem` = `None` or [`Problem`].
//! - [`egg_solid`]: points and faces of the egg that is not plain (the caller has asked [`egg_plan`] first).
//!
//! For sizes the plan refuses, [`egg_solid`] returns `None` (the JS builds something from a half-made plan, or throws). Fields the JS leaves undefined in a plan are NaN here.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use crate::js;
use crate::jsmath::{fd_cos, fd_sin};

const TAU: f64 = std::f64::consts::PI * 2.0;
/// columns of a half
pub const EGG_SIDES: usize = 96;
/// columns of a whole egg: the plain egg's
pub const EGG_WHOLE_SIDES: usize = 48;
const MIN_COLLAR_R: f64 = 0.002;
const TURNS: f64 = 1.5;

fn clamp(v: f64, a: f64, b: f64) -> f64 {
    js::max(a, js::min(b, v))
}
fn widest_u() -> f64 {
    (1.0 - (1.0 + 4.0 * 0.44 * 0.22_f64).sqrt()) / 0.88
}
fn truthy(x: f64) -> bool {
    js::truthy(x)
}

/// The sizes the egg reads (the shelf's `egg` entry; 0 / 1 for the yes-no and choice sizes).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EggSizes {
    pub radius: f64,
    pub height: f64,
    /// 0 whole, 1 halves
    pub make: f64,
    pub hollow: f64,
    pub wall: f64,
    /// where the halves part, as a share of the height; 0 = automatic
    pub split: f64,
    /// 0 slip fit, 1 click bead, 2 thread
    pub joint: f64,
    pub clearance: f64,
    /// 0 straight, 1 cracked
    pub edge: f64,
    pub teeth: f64,
    pub toothd: f64,
    pub base: f64,
    pub basew: f64,
    pub hole: f64,
    pub holed: f64,
}
impl Default for EggSizes {
    /// The shelf's defaults.
    fn default() -> Self {
        EggSizes {
            radius: 0.35,
            height: 1.0,
            make: 0.0,
            hollow: 0.0,
            wall: 0.0016,
            split: 0.0,
            joint: 0.0,
            clearance: 0.0002,
            edge: 0.0,
            teeth: 12.0,
            toothd: 0.004,
            base: 0.0,
            basew: 0.4,
            hole: 0.0,
            holed: 0.003,
        }
    }
}

/// `eggPlain(sizes)`.
pub fn egg_plain(p: &EggSizes) -> bool {
    !truthy(p.make) && !truthy(p.hollow) && !truthy(p.base) && !truthy(p.hole)
}

/// What is refused: a code and its number (`size`, or `low` and `high` for `split`).
#[derive(Debug, Clone, PartialEq)]
pub struct Problem {
    pub code: &'static str,
    pub size: Option<f64>,
    pub low: Option<f64>,
    pub high: Option<f64>,
}
impl Problem {
    fn code(code: &'static str) -> Self {
        Problem { code, size: None, low: None, high: None }
    }
    fn size(code: &'static str, size: f64) -> Self {
        Problem { code, size: Some(size), low: None, high: None }
    }
}

// ---------------------------------------------------------------- the outline

/// `radiusAt(R, H, z)`.
fn radius_at(r: f64, h: f64, z: f64) -> f64 {
    let u = clamp((2.0 * z) / h - 1.0, -1.0, 1.0);
    r * js::max(0.0, 1.0 - u * u).sqrt() * (1.0 - 0.22 * u)
}
/// `zOfT(H, t)`.
fn z_of_t(h: f64, t: f64) -> f64 {
    (h * (1.0 + fd_sin(t))) / 2.0
}

/// `zWhere(R, H, r, z0, z1)`: the height between z0 and z1 where the outline has radius r.
fn z_where(rr: f64, h: f64, r: f64, z0: f64, z1: f64) -> f64 {
    let (mut a, mut b) = (z0, z1);
    let up = radius_at(rr, h, b) > radius_at(rr, h, a);
    for _ in 0..80 {
        let m = (a + b) / 2.0;
        if (radius_at(rr, h, m) < r) == up {
            a = m;
        } else {
            b = m;
        }
    }
    (a + b) / 2.0
}

/// `innerFn(R, H, w)`: the outline moved inward by the wall `w`: r at height z of the points at distance w from the outline,
/// that is the least of r(q) − sqrt(w² − (z − z(q))²) over the outline points q within w of z. 0 where the cavity has no room.
pub struct Inner {
    h: f64,
    w: f64,
    r: f64,
    t: Vec<f64>,
    z: Vec<f64>,
    rr: Vec<f64>,
    memo: RefCell<HashMap<u64, f64>>,
}
impl std::fmt::Debug for Inner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Inner(R {}, H {}, w {})", self.r, self.h, self.w)
    }
}
const INNER_N: usize = 1440;
impl Inner {
    fn new(r: f64, h: f64, w: f64) -> Inner {
        let n = INNER_N;
        let (mut t, mut z, mut rr) = (Vec::new(), Vec::new(), Vec::new());
        for i in 0..=n {
            let tt = -std::f64::consts::PI / 2.0 + (std::f64::consts::PI * i as f64) / n as f64;
            t.push(tt);
            z.push(z_of_t(h, tt));
            rr.push(r * fd_cos(tt) * (1.0 - 0.22 * fd_sin(tt)));
        }
        Inner { h, w, r, t, z, rr, memo: RefCell::new(HashMap::new()) }
    }
    fn val(&self, z: f64, zq: f64, rq: f64) -> f64 {
        let d = z - zq;
        let s = self.w * self.w - d * d;
        if s < 0.0 { f64::INFINITY } else { rq - s.sqrt() }
    }
    fn at_t(&self, z: f64, t: f64) -> f64 {
        self.val(z, z_of_t(self.h, t), self.r * fd_cos(t) * (1.0 - 0.22 * fd_sin(t)))
    }
    fn raw(&self, z: f64) -> f64 {
        let (w, h, n) = (self.w, self.h, INNER_N);
        if z < w || z > h - w {
            return 0.0;
        }
        let (mut best, mut at) = (f64::INFINITY, -1i64);
        for i in 0..=n {
            let v = self.val(z, self.z[i], self.rr[i]);
            if v < best {
                best = v;
                at = i as i64;
            }
        }
        // between the samples: golden section on the angle round the best one
        let lo = (at - 1).max(0) as usize;
        let hi = ((at + 1).min(n as i64)).max(0) as usize;
        let mut a = self.t.get(lo).copied().unwrap_or(f64::NAN);
        let mut b = self.t.get(hi).copied().unwrap_or(f64::NAN);
        for _ in 0..48 {
            let m1 = b - (b - a) * 0.6180339887498949;
            let m2 = a + (b - a) * 0.6180339887498949;
            if self.at_t(z, m1) < self.at_t(z, m2) {
                b = m2;
            } else {
                a = m1;
            }
        }
        js::max(0.0, js::min(best, self.at_t(z, (a + b) / 2.0)))
    }
    /// The cavity radius at height z (memoised by z).
    pub fn at(&self, z: f64) -> f64 {
        let key = z.to_bits();
        if let Some(v) = self.memo.borrow().get(&key) {
            return *v;
        }
        let v = self.raw(z);
        self.memo.borrow_mut().insert(key, v);
        v
    }
}

/// `cavity(rin, R, H, rmin)`: the lowest and highest height where the cavity radius is above `rmin`, or `None`.
fn cavity(rin: &Inner, h: f64, rmin: f64) -> Option<[f64; 2]> {
    let mid = (h * (1.0 + widest_u())) / 2.0;
    if !(rin.at(mid) > rmin) {
        return None;
    }
    let edge = |out: f64| {
        let (mut a, mut b) = (mid, out);
        for _ in 0..60 {
            let m = (a + b) / 2.0;
            if rin.at(m) > rmin {
                a = m;
            } else {
                b = m;
            }
        }
        a
    };
    Some([edge(0.0), edge(h)])
}

// ---------------------------------------------------------------- the cracked edge

/// the JS `rng(seed)`: a mulberry32 stream.
fn rng(seed: i32) -> impl FnMut() -> f64 {
    let mut seed = seed;
    move || {
        seed = seed.wrapping_add(0x6d2b79f5);
        let s = seed as u32;
        let mut x = ((seed ^ (s >> 15) as i32) as i32).wrapping_mul(1 | seed);
        x = x.wrapping_add((x ^ ((x as u32) >> 7) as i32).wrapping_mul(61 | x)) ^ x;
        f64::from((x ^ ((x as u32) >> 14) as i32) as u32) / 4294967296.0
    }
}

/// `crackLine(teeth, depth)`: the zigzag as points [angle, offset from the split], the same every time for the same count and depth.
pub fn crack_line(teeth: f64, depth: f64) -> Vec<[f64; 2]> {
    let mut rand = rng(1719);
    let step = TAU / teeth;
    let mut out: Vec<[f64; 2]> = Vec::new();
    let count = if teeth.is_finite() && teeth > 0.0 { teeth.min(1e6) as usize } else { 0 };
    for i in 0..count {
        for (at, sign) in [(0.0, -1.0), (0.5, 1.0)] {
            let a = i as f64 * step + at * step + (rand() - 0.5) * 0.25 * step;
            // the first trough is full depth so that the lowest point is the typed one; the others vary
            let k = if i == 0 { 1.0 } else { 0.65 + 0.35 * rand() };
            out.push([a, (sign * depth * k) / 2.0]);
        }
    }
    js::sort_by(&mut out, |x, y| x[0] - y[0]);
    out
}

/// `columns(sides, crack)`: the column angles and the edge's offset at each.
fn columns(sides: usize, crack: &Option<Vec<[f64; 2]>>) -> (Vec<f64>, Vec<f64>) {
    let Some(crack) = crack else {
        return ((0..sides).map(|i| (TAU * i as f64) / sides as f64).collect(), vec![0.0; sides]);
    };
    let (mut angles, mut off) = (Vec::new(), Vec::new());
    let widest = TAU / sides as f64;
    for i in 0..crack.len() {
        let [a0, v0] = crack[i];
        let next = crack[(i + 1) % crack.len()];
        let a1 = next[0] + if i + 1 == crack.len() { TAU } else { 0.0 };
        let v1 = next[1];
        let n = js::max(1.0, ((a1 - a0) / widest - 1e-9).ceil());
        let n = if n.is_finite() { n.min(1e6) as usize } else { 1 };
        for k in 0..n {
            angles.push(a0 + ((a1 - a0) * k as f64) / n as f64);
            off.push(v0 + ((v1 - v0) * k as f64) / n as f64);
        }
    }
    (angles, off)
}

// ---------------------------------------------------------------- the plan: every measure, and what is refused

/// What `eggPlan` returns (`measure`'s `q`): every measure of the egg; those the JS leaves undefined are NaN.
#[derive(Debug, Clone)]
pub struct EggPlan {
    pub r: f64,
    pub h: f64,
    pub halves: bool,
    pub hollow: bool,
    pub w: f64,
    pub hr: f64,
    pub joint: f64,
    pub cracked: bool,
    pub problem: Option<Problem>,
    pub z_base: f64,
    pub rin: Option<Rc<Inner>>,
    pub zi0: f64,
    pub zi1: f64,
    pub split: f64,
    pub amp: f64,
    pub z_lo: f64,
    pub z_hi: f64,
    pub c: f64,
    pub pitch: f64,
    pub depth: f64,
    pub bead: f64,
    pub collar_h: f64,
    pub top: f64,
    pub ledge: f64,
    pub tc: f64,
    pub ro: f64,
    pub rci: f64,
    pub slits: bool,
    pub z_ch: f64,
}
impl EggPlan {
    fn blank() -> EggPlan {
        let n = f64::NAN;
        EggPlan {
            r: n,
            h: n,
            halves: false,
            hollow: false,
            w: n,
            hr: n,
            joint: n,
            cracked: false,
            problem: None,
            z_base: n,
            rin: None,
            zi0: n,
            zi1: n,
            split: n,
            amp: n,
            z_lo: n,
            z_hi: n,
            c: n,
            pitch: n,
            depth: n,
            bead: n,
            collar_h: n,
            top: n,
            ledge: n,
            tc: n,
            ro: n,
            rci: n,
            slits: false,
            z_ch: n,
        }
    }
    fn fail(mut self, p: Problem) -> EggPlan {
        self.problem = Some(p);
        self
    }
}

/// `measure(p)`.
fn measure(p: &EggSizes) -> EggPlan {
    let (r, h) = (p.radius, p.height);
    let halves = truthy(p.make);
    let hollow = halves || truthy(p.hollow);
    let w = p.wall;
    let mut q = EggPlan::blank();
    q.r = r;
    q.h = h;
    q.halves = halves;
    q.hollow = hollow;
    q.w = w;
    q.hr = if truthy(p.hole) { p.holed / 2.0 } else { 0.0 };
    q.joint = p.joint;
    q.cracked = halves && truthy(p.edge);
    if q.cracked && p.joint == 2.0 {
        return q.fail(Problem::code("threadcrack"));
    }
    if hollow && w > r / 3.0 + 1e-12 {
        return q.fail(Problem::size("wall", 3.0 * w));
    }
    if truthy(q.hr) && q.hr > r / 4.0 + 1e-12 {
        let size = 4.0 * q.hr;
        return q.fail(Problem::size("hole", size));
    }
    let mid = (h * (1.0 + widest_u())) / 2.0;
    q.z_base = if truthy(p.base) { z_where(r, h, p.basew * radius_at(r, h, mid), 0.0, mid) } else { 0.0 };
    if truthy(p.base) && radius_at(r, h, q.z_base) <= q.hr + 0.0005 {
        return q.fail(Problem::code("basehole"));
    }
    if !hollow {
        return q;
    }
    let rin = Rc::new(Inner::new(r, h, w));
    q.rin = Some(rin.clone());
    let Some(cav) = cavity(&rin, h, 0.0) else {
        return q.fail(Problem::size("wall", 3.0 * w));
    };
    q.zi0 = js::max(cav[0], if truthy(p.base) { q.z_base + w } else { 0.0 });
    q.zi1 = if truthy(q.hr) { cavity(&rin, h, q.hr).unwrap_or([0.0, 0.0])[1] } else { cav[1] };
    if !(q.zi1 > q.zi0 + 0.001) {
        return q.fail(Problem::size("smallegg", 0.0));
    }
    if !halves {
        return q;
    }

    // the joint
    let ratio = if p.split > 0.0 { p.split } else { (1.0 + widest_u()) / 2.0 };
    q.split = ratio * h;
    q.amp = if q.cracked { p.toothd } else { 0.0 };
    q.z_lo = q.split - q.amp / 2.0;
    q.z_hi = q.split + q.amp / 2.0;
    q.c = p.clearance;
    q.pitch = clamp(2.0 * w, 0.002, 0.006);
    q.depth = if q.joint == 2.0 { q.pitch / 4.0 } else { 0.0 };
    q.bead = if q.joint == 1.0 { clamp(0.15 * w, 0.0003, 0.0008) } else { 0.0 };
    q.collar_h = if q.joint == 2.0 { TURNS * q.pitch } else { clamp(3.0 * w, 0.002, 0.008) };
    q.top = q.z_hi + q.collar_h;
    q.ledge = q.top + q.c;
    q.tc = js::max(w / 2.0, 0.0008);
    let skin = js::max(w / 2.0, 0.0004);
    let mut rmin = f64::INFINITY;
    for i in 0..=64 {
        rmin = js::min(rmin, radius_at(r, h, q.z_lo + ((q.ledge - q.z_lo) * f64::from(i)) / 64.0));
    }
    // ro: the collar's outer face (the thread's root), leaving a skin of the upper half outside the recess
    q.ro = rmin - q.c - skin - q.bead - q.depth;
    q.rci = q.ro - q.tc;
    q.slits = q.joint == 1.0 && w > 0.0015 + 1e-12;
    if !(q.z_lo > q.zi0 + 0.0005) || !(rin.at(q.z_lo) > q.hr) {
        return q.fail(Problem::code("splitrange"));
    }
    if !(q.ledge < q.zi1 - 0.0003) || !(rin.at(q.ledge) > q.hr) {
        return q.fail(Problem::code("splitrange"));
    }
    if !(q.rci >= MIN_COLLAR_R) || !(q.rci > q.hr + 0.0002) {
        return q.fail(Problem::code("splitrange"));
    }
    // where the 45 degree chamfer under an inward collar starts
    let reach = js::max(0.0, rin.at(q.z_lo) - q.rci);
    q.z_ch = q.z_lo - reach;
    if !(q.z_ch > q.zi0) {
        return q.fail(Problem::code("splitrange"));
    }
    q
}

/// `smallestHeight(p)`: the smallest height, keeping the proportions, at which the sizes work; 0 when none is found.
fn smallest_height(p: &EggSizes) -> f64 {
    let at = |f: f64| measure(&EggSizes { radius: p.radius * f, height: p.height * f, split: 0.0, ..*p });
    let (mut lo, mut hi) = (1.0_f64, 1.0_f64);
    while at(hi).problem.is_some() {
        lo = hi;
        hi *= 1.5;
        if hi > 4096.0 {
            return 0.0;
        }
    }
    if hi == 1.0 {
        return p.height;
    }
    for _ in 0..30 {
        let m = (lo + hi) / 2.0;
        if at(m).problem.is_some() {
            lo = m;
        } else {
            hi = m;
        }
    }
    p.height * hi
}

/// `eggPlan(p)`: the measures of the egg of these sizes; `problem` = `None` or what is refused.
pub fn egg_plan(p: &EggSizes) -> EggPlan {
    if egg_plain(p) {
        return EggPlan::blank();
    }
    let mut q = measure(p);
    let code = q.problem.as_ref().map(|b| b.code);
    if matches!(code, Some("splitrange") | Some("smallegg")) {
        let auto = code == Some("splitrange") && measure(&EggSizes { split: 0.0, ..*p }).problem.is_none();
        if auto {
            let mut ok: Vec<f64> = Vec::new();
            for i in 2..=180 {
                if measure(&EggSizes { split: f64::from(i) / 200.0, ..*p }).problem.is_none() {
                    ok.push(f64::from(i) / 200.0);
                }
            }
            if let (Some(first), Some(last)) = (ok.first(), ok.last()) {
                q.problem =
                    Some(Problem { code: "split", size: None, low: Some((first * 100.0).ceil()), high: Some((last * 100.0).floor()) });
            }
        } else {
            q.problem = Some(Problem::size("small", smallest_height(p)));
        }
    }
    q
}

// ---------------------------------------------------------------- the mesher

/// A face: indices into the points.
pub type Face = Vec<usize>;

/// The points and faces of an egg (`{pts, faces, sharp: true}`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct EggMesh {
    pub pts: Vec<[f64; 3]>,
    pub faces: Vec<Face>,
    pub sharp: bool,
}

fn kbits(x: f64) -> u64 {
    if x == 0.0 {
        0
    } else if x.is_nan() {
        1
    } else {
        x.to_bits()
    }
}

#[derive(Default)]
struct Builder {
    pts: Vec<[f64; 3]>,
    faces: Vec<Face>,
    seen: HashMap<(u64, u64, u64), usize>,
}
impl Builder {
    fn v(&mut self, a: f64, r: f64, z: f64) -> usize {
        let axis = r <= 1e-12;
        let key = if axis { (u64::MAX, u64::MAX, kbits(z)) } else { (kbits(a), kbits(r), kbits(z)) };
        if let Some(i) = self.seen.get(&key) {
            return *i;
        }
        let i = self.pts.len();
        self.seen.insert(key, i);
        self.pts.push(if axis { [0.0, 0.0, z] } else { [r * fd_cos(a), r * fd_sin(a), z] });
        i
    }
    fn tri(&mut self, a: usize, b: usize, c: usize) {
        if a != b && b != c && a != c {
            self.faces.push(vec![a, b, c]);
        }
    }
    fn face(&mut self, lp: &[usize]) {
        let n = lp.len();
        let f: Vec<usize> = lp.iter().enumerate().filter(|(i, q)| **q != lp[(i + 1) % n]).map(|(_, q)| *q).collect();
        let set: HashSet<usize> = f.iter().copied().collect();
        if f.len() >= 3 && set.len() == f.len() {
            self.faces.push(f);
        }
    }
    /// Flat four-cornered faces are kept; twisted ones become two triangles.
    fn quad(&mut self, a: usize, c: usize, d: usize, e: usize) {
        let l = [a, c, d, e];
        let lp: Vec<usize> = l.iter().enumerate().filter(|(i, q)| **q != l[(i + 1) % 4]).map(|(_, q)| *q).collect();
        let set: HashSet<usize> = lp.iter().copied().collect();
        if lp.len() < 3 || set.len() != lp.len() {
            return;
        }
        if lp.len() == 3 {
            self.faces.push(lp);
            return;
        }
        let g = |i: usize| self.pts.get(i).copied().unwrap_or([f64::NAN; 3]);
        let (p0, p1, p2, p3) = (g(lp[0]), g(lp[1]), g(lp[2]), g(lp[3]));
        let s = |x: [f64; 3], y: [f64; 3]| [x[0] - y[0], x[1] - y[1], x[2] - y[2]];
        let u = s(p1, p0);
        let w = s(p2, p0);
        let n = [u[1] * w[2] - u[2] * w[1], u[2] * w[0] - u[0] * w[2], u[0] * w[1] - u[1] * w[0]];
        let l = js::hypot3(n[0], n[1], n[2]);
        let o = s(p3, p0);
        if l > 0.0 && (n[0] * o[0] + n[1] * o[1] + n[2] * o[2]).abs() / l < 1e-10 {
            self.faces.push(lp);
        } else {
            self.tri(lp[0], lp[1], lp[2]);
            self.tri(lp[0], lp[2], lp[3]);
        }
    }
}

/// A run: the outline points (r, z); along a helix `u` is the helix coordinate that says which points belong together.
#[derive(Debug, Clone)]
struct Run {
    pts: Vec<[f64; 2]>,
    u: Option<Vec<f64>>,
}
fn run(pts: Vec<[f64; 2]>) -> Run {
    Run { pts, u: None }
}

/// `zip(b, A, a0, B, a1, turn)`: join column A (angle a0) to column B (angle a1, the next one round).
fn zip(b: &mut Builder, a_runs: &[Run], a0: f64, b_runs: &[Run], a1: f64, turn: f64) {
    for (s, ar) in a_runs.iter().enumerate() {
        let Some(br) = b_runs.get(s) else { continue };
        let pp: Vec<usize> = ar.pts.iter().map(|[r, z]| b.v(a0, *r, *z)).collect();
        let qq: Vec<usize> = br.pts.iter().map(|[r, z]| b.v(a1, *r, *z)).collect();
        let Some(up) = &ar.u else {
            // point by point; a face's order (i, k), (i, k+1), (i+1, k+1), (i+1, k) is outward for a counter-clockwise outline
            for i in 0..pp.len().saturating_sub(1) {
                if let (Some(p0), Some(q0), Some(q1), Some(p1)) = (pp.get(i), qq.get(i), qq.get(i + 1), pp.get(i + 1)) {
                    b.quad(*p0, *q0, *q1, *p1);
                } else {
                    // a missing point is undefined in the JS: the face is dropped there
                }
            }
            continue;
        };
        let Some(uq0) = &br.u else { continue };
        let uq: Vec<f64> = if turn != 0.0 { uq0.iter().map(|u| u - turn).collect() } else { uq0.clone() };
        // zip along the helix: run direction is the same in both columns (u rising or falling)
        let dir = if up.last().copied().unwrap_or(0.0) >= up.first().copied().unwrap_or(0.0) { 1.0 } else { -1.0 };
        let (mut i, mut j) = (0usize, 0usize);
        while i + 1 < pp.len() || j + 1 < qq.len() {
            let step_p = j + 1 >= qq.len()
                || (i + 1 < pp.len()
                    && dir * (up.get(i + 1).copied().unwrap_or(f64::NAN) - uq.get(j + 1).copied().unwrap_or(f64::NAN)) <= 0.0);
            let (Some(pi), Some(qj)) = (pp.get(i).copied(), qq.get(j).copied()) else { break };
            if step_p {
                let Some(pn) = pp.get(i + 1).copied() else { break };
                b.tri(pi, qj, pn);
                i += 1;
            } else {
                let Some(qn) = qq.get(j + 1).copied() else { break };
                b.tri(pi, qj, qn);
                j += 1;
            }
        }
    }
}

// ---------------------------------------------------------------- outlines

/// `outer(R, H, z0, z1, steps)`: the outer outline from z0 up to z1: the sample rings of `steps` between, the ends exact.
fn outer(r: f64, h: f64, z0: f64, z1: f64, steps: usize) -> Vec<[f64; 2]> {
    let mut out = vec![[radius_at(r, h, z0), z0]];
    for i in 1..steps {
        let t = -std::f64::consts::PI / 2.0 + (std::f64::consts::PI * i as f64) / steps as f64;
        let z = z_of_t(h, t);
        if z > z0 + 1e-7 && z < z1 - 1e-7 {
            out.push([r * fd_cos(t) * (1.0 - 0.22 * fd_sin(t)), z]);
        }
    }
    out.push([radius_at(r, h, z1), z1]);
    out
}
/// `spaced(f, z0, z1, n)`: a fixed number of rings from z0 to z1, closer at the ends.
fn spaced(f: &Inner, z0: f64, z1: f64, n: usize) -> Vec<[f64; 2]> {
    (0..=n)
        .map(|i| {
            let z = if i == 0 {
                z0
            } else if i == n {
                z1
            } else {
                z0 + ((z1 - z0) * (1.0 - fd_cos((std::f64::consts::PI * i as f64) / n as f64))) / 2.0
            };
            [f.at(z), z]
        })
        .collect()
}

fn last<T: Copy>(v: &[T]) -> Option<T> {
    v.last().copied()
}
fn set_last(v: &mut [[f64; 2]], x: [f64; 2]) {
    if let Some(l) = v.last_mut() {
        *l = x;
    }
}

// ---------------------------------------------------------------- a whole egg: hollow, or solid with a base or a hole

fn whole(q: &EggPlan, p: &EggSizes, b: &mut Builder) -> Option<()> {
    let (r, h, hr, z_base) = (q.r, q.h, q.hr, q.z_base);
    let n = EGG_WHOLE_SIDES;
    let mid = (h * (1.0 + widest_u())) / 2.0;
    let z_top = if truthy(hr) { z_where(r, h, hr, mid, h) } else { h };
    let mut out = outer(r, h, z_base, z_top, 24);
    if !truthy(hr) {
        set_last(&mut out, [0.0, h]);
    }
    // a hollow egg's hole is in the top only; a solid one's goes right through
    if !truthy(p.base) {
        out[0] = if truthy(hr) && !q.hollow { [hr, z_where(r, h, hr, 0.0, mid)] } else { [0.0, 0.0] };
    }
    let bottom_z = out.first()?[1];
    let mut runs = vec![run(vec![[if q.hollow { 0.0 } else { hr }, bottom_z], out[0]]), run(out.clone())];
    let out_last = last(&out)?;
    if q.hollow {
        let rin = q.rin.as_ref()?;
        let mut cav = spaced(rin, q.zi0, q.zi1, 32);
        cav.reverse();
        cav[0] = [hr, q.zi1];
        if !truthy(p.base) {
            set_last(&mut cav, [0.0, q.zi0]);
        }
        let cl = last(&cav)?;
        runs.push(run(vec![out_last, cav[0]]));
        runs.push(run(cav.clone()));
        runs.push(run(vec![cl, [0.0, q.zi0]]));
        runs.push(run(vec![[0.0, q.zi0], [0.0, bottom_z]]));
    } else {
        runs.push(run(vec![out_last, [hr, z_top]]));
        runs.push(run(vec![[hr, z_top], [hr, bottom_z]]));
    }
    let angles: Vec<f64> = (0..n).map(|i| (TAU * i as f64) / n as f64).collect();
    for k in 0..n {
        zip(b, &runs, angles[k], &runs, angles[(k + 1) % n], 0.0);
    }
    Some(())
}

// ---------------------------------------------------------------- the thread

/// `threadRun(q, a, female, z1)`: the thread's faces at angle `a`, between z0 and z1, going up. `female` is the recess that goes over it.
fn thread_run(q: &EggPlan, a: f64, female: bool, z1: f64) -> Run {
    let (pitch, d, ro, c, split, top) = (q.pitch, q.depth, q.ro, q.c, q.split, q.top);
    let shift = (pitch * a) / TAU;
    let slope = c * std::f64::consts::SQRT_2; // a 45 degree flank c away, measured square to it
    let full = |phi: f64| {
        let t = (3.0 * pitch / 8.0 - phi.abs()) / (pitch / 4.0) * d;
        if female { ro + clamp(t + slope, c, d + c) } else { ro + clamp(t, 0.0, d) }
    };
    let phi_of = |z: f64| {
        let x = (z - split - shift) / pitch;
        (x - js::round(x)) * pitch
    };
    let taper = |z: f64| clamp(js::min((z - split) / (pitch / 4.0), (top - z) / (pitch / 4.0)), 0.0, 1.0);
    let rest = if female { ro + d + c } else { ro }; // where both ridges have faded away
    let at = |z: f64| rest + (full(phi_of(z)) - rest) * taper(z);
    // the corners of the profile, in heights from a crest: where the face leaves a flat
    let bends: [f64; 2] = if female {
        [(3.0 * pitch) / 8.0 - ((c - slope) / d) * (pitch / 4.0), (3.0 * pitch) / 8.0 - ((d + c - slope) / d) * (pitch / 4.0)]
    } else {
        [pitch / 8.0, (3.0 * pitch) / 8.0]
    };
    let mut zs = vec![split, split + pitch / 4.0, top - pitch / 4.0, top];
    let jmax = TURNS.ceil() as i64 + 2;
    for j in -2..=jmax {
        for s in bends {
            for phi in [-s, s] {
                zs.push(split + shift + j as f64 * pitch + phi);
            }
        }
    }
    if z1 > top {
        zs.push(z1);
    }
    let mut list: Vec<f64> = Vec::new();
    for z in zs {
        let c = clamp(z, split, z1);
        if !list.iter().any(|x| *x == c || (x.is_nan() && c.is_nan())) {
            list.push(c);
        }
    }
    js::sort_by(&mut list, |x, y| x - y);
    Run { pts: list.iter().map(|z| [at(*z), *z]).collect(), u: Some(list.iter().map(|z| z - shift).collect()) }
}

// ---------------------------------------------------------------- the halves

/// `beadRing(r, zc, bead)`: the bead: a half round standing `bead` out of radius `r`, round the height zc.
fn bead_ring(r: f64, zc: f64, bead: f64) -> Vec<[f64; 2]> {
    (0..9)
        .map(|i| {
            let f = -std::f64::consts::PI / 2.0 + (std::f64::consts::PI * f64::from(i)) / 8.0;
            [if i % 8 != 0 { r + bead * fd_cos(f) } else { r }, zc + bead * fd_sin(f)]
        })
        .collect()
}
/// `grooveRing(r, zc, bead, c)`: the groove `c` away from that bead all round, meeting the wall at r + c.
fn groove_ring(r: f64, zc: f64, bead: f64, c: f64) -> Vec<[f64; 2]> {
    let big = (bead + c) / fd_cos(std::f64::consts::PI / 32.0);
    let end = js::min(1.0, c / big).acos();
    (0..17)
        .map(|i| {
            let f = -end + (2.0 * end * f64::from(i)) / 16.0;
            [if i % 16 != 0 { r + big * fd_cos(f) } else { r + c }, zc + big * fd_sin(f)]
        })
        .collect()
}

struct Parts<'a> {
    q: &'a EggPlan,
    p: &'a EggSizes,
    angles: Vec<f64>,
    off: Vec<f64>,
    zc: f64,
    z_top: f64,
    turn: f64,
}

fn half_parts<'a>(q: &'a EggPlan, p: &'a EggSizes) -> Parts<'a> {
    let turn = if q.joint == 2.0 { q.pitch } else { 0.0 };
    let crack = if q.cracked { Some(crack_line(js::round(p.teeth), q.amp)) } else { None };
    let (angles, off) = columns(EGG_SIDES, &crack);
    let zc = q.z_hi + q.collar_h * 0.6;
    let mid = (q.h * (1.0 + widest_u())) / 2.0;
    let flat = if truthy(p.base) { js::max(if truthy(q.hr) { 2.0 * q.hr + 0.002 } else { 0.0 }, 0.003) / 2.0 } else { 0.0 };
    let z_top = if truthy(p.base) {
        z_where(q.r, q.h, flat, mid, q.h)
    } else if truthy(q.hr) {
        z_where(q.r, q.h, q.hr, mid, q.h)
    } else {
        q.h
    };
    Parts { q, p, angles, off, zc, z_top, turn }
}

impl Parts<'_> {
    /// lower half: axis, base, outer up to the edge, rim in to the collar, up it, over, down inside, chamfer, cavity
    fn lower(&self, k: usize, slit: bool) -> Option<Vec<Run>> {
        let (q, p) = (self.q, self.p);
        let (r, h, ro, rci, top, z_lo, z_ch, joint) = (q.r, q.h, q.ro, q.rci, q.top, q.z_lo, q.z_ch, q.joint);
        let rin = q.rin.as_ref()?;
        let zs = q.split + self.off.get(k).copied().unwrap_or(f64::NAN);
        let bz = if truthy(p.base) { q.z_base } else { 0.0 };
        let mut out = if q.cracked {
            let mut o = outer(r, h, bz, z_lo, 48);
            for i in 1..=4 {
                let z = z_lo + ((zs - z_lo) * f64::from(i)) / 4.0;
                o.push([radius_at(r, h, z), z]);
            }
            o
        } else {
            outer(r, h, bz, zs, 48)
        };
        if !truthy(p.base) {
            out[0] = [0.0, 0.0];
        }
        let a = [ro, zs];
        let b = [rci, zs];
        let edge = last(&out)?;
        let mut runs = vec![run(vec![[0.0, bz], out[0]]), run(out)];
        if joint == 2.0 {
            let male = thread_run(q, self.angles.get(k).copied().unwrap_or(f64::NAN), false, top);
            let (m0, ml) = (*male.pts.first()?, *male.pts.last()?);
            runs.push(run(vec![edge, m0]));
            runs.push(male);
            runs.push(run(vec![ml, [rci, top]]));
            runs.push(run(vec![[rci, top], [rci, z_lo]]));
        } else {
            runs.push(run(vec![edge, a]));
            if slit {
                runs.push(run(vec![a, b]));
                runs.push(run(vec![b, [rci, z_lo]]));
            } else {
                let face: Vec<[f64; 2]> = if joint == 1.0 {
                    let mut f = vec![a];
                    f.extend(bead_ring(ro, self.zc, q.bead));
                    f.push([ro, top]);
                    f
                } else {
                    vec![a, [ro, top]]
                };
                runs.push(run(face));
                runs.push(run(vec![[ro, top], [rci, top]]));
                runs.push(run(vec![[rci, top], b]));
                runs.push(run(vec![b, [rci, z_lo]]));
            }
        }
        let mut cav = spaced(rin, q.zi0, z_ch, 32);
        cav.reverse();
        let cl = last(&cav)?;
        set_last(&mut cav, [if truthy(p.base) { cl[0] } else { 0.0 }, q.zi0]);
        let cl = last(&cav)?;
        runs.push(run(vec![[rci, z_lo], *cav.first()?]));
        runs.push(run(cav));
        runs.push(run(vec![cl, [0.0, q.zi0]]));
        runs.push(run(vec![[0.0, q.zi0], [0.0, bz]]));
        Some(runs)
    }

    /// upper half: rim at the edge (the gap of a crack above it), outer up, top, cavity down to the recess, the recess down
    fn upper(&self, k: usize) -> Option<Vec<Run>> {
        let (q, p) = (self.q, self.p);
        let (r, h, hr, ro, c, ledge, joint) = (q.r, q.h, q.hr, q.ro, q.c, q.ledge, q.joint);
        let rin = q.rin.as_ref()?;
        let zs = q.split + self.off.get(k).copied().unwrap_or(f64::NAN) + if q.cracked { c } else { 0.0 };
        let mut out: Vec<[f64; 2]> = if q.cracked {
            let mut o: Vec<[f64; 2]> = (0..4)
                .map(|i| {
                    let z = zs + ((q.z_hi + c - zs) * f64::from(i)) / 4.0;
                    [radius_at(r, h, z), z]
                })
                .collect();
            o.extend(outer(r, h, q.z_hi + c, self.z_top, 48));
            o
        } else {
            outer(r, h, zs, self.z_top, 48)
        };
        if !truthy(p.base) && !truthy(hr) {
            set_last(&mut out, [0.0, h]);
        }
        let lastp = last(&out)?;
        let first = *out.first()?;
        let mut runs = vec![run(out)];
        let mut cav = spaced(rin, ledge, q.zi1, 32);
        cav.reverse();
        cav[0] = [hr, q.zi1];
        runs.push(run(vec![lastp, [hr, lastp[1]]]));
        runs.push(run(vec![[hr, lastp[1]], cav[0]]));
        let cav_last = last(&cav)?;
        runs.push(run(cav));
        // the recess, going down from its ledge to the rim
        if joint == 2.0 {
            let f = thread_run(q, self.angles.get(k).copied().unwrap_or(f64::NAN), true, ledge);
            let mut pts = f.pts.clone();
            pts.reverse();
            let mut u = f.u.clone().unwrap_or_default();
            u.reverse();
            let d0 = *pts.first()?;
            runs.push(run(vec![cav_last, d0]));
            runs.push(Run { pts, u: Some(u) });
        } else if joint == 1.0 {
            let mut groove = groove_ring(ro, self.zc, q.bead, c);
            groove.reverse();
            let (g0, gl) = (*groove.first()?, *groove.last()?);
            runs.push(run(vec![cav_last, [ro + c, ledge]]));
            runs.push(run(vec![[ro + c, ledge], g0]));
            runs.push(run(groove));
            runs.push(run(vec![gl, [ro + c, zs]]));
        } else {
            runs.push(run(vec![cav_last, [ro + c, ledge]]));
            runs.push(run(vec![[ro + c, ledge], [ro + c, zs]]));
        }
        let inner_last = last(&runs.last()?.pts)?;
        runs.push(run(vec![inner_last, first]));
        Some(runs)
    }
}

/// `slitWall(b, angle, runs, flip)`: the slit's two walls in the lower half: the collar's section at column k.
fn slit_wall(b: &mut Builder, angle: f64, runs: &[Run], flip: bool) -> Option<()> {
    // runs 3 (the outer face with its bead), 4 (top), 5 (inner face): from A round to B
    let mut pts: Vec<[f64; 2]> = runs.get(3)?.pts.clone();
    pts.extend(runs.get(4)?.pts.iter().skip(1).copied());
    pts.extend(runs.get(5)?.pts.iter().skip(1).copied());
    let mut lp: Vec<usize> = pts.iter().map(|[r, z]| b.v(angle, *r, *z)).collect();
    if flip {
        lp.reverse();
    }
    b.face(&lp);
    Some(())
}

fn halves(q: &EggPlan, p: &EggSizes, b: &mut Builder) -> Option<()> {
    let part = half_parts(q, p);
    let angles = &part.angles;
    let n = angles.len();
    let mut parts: Vec<Builder> = Vec::new();
    // lower
    {
        let mut m = Builder::default();
        let slit_at: HashSet<usize> = if q.slits {
            (0..3).map(|i| (js::round((f64::from(i) * n as f64) / 3.0 + n as f64 / 12.0) as usize) % n.max(1)).collect()
        } else {
            HashSet::new()
        };
        let mut cache: Vec<Option<Vec<Run>>> = vec![None; n];
        let mut full = |k: usize| -> Option<Vec<Run>> {
            if cache.get(k)?.is_none() {
                cache[k] = Some(part.lower(k, false)?);
            }
            cache.get(k)?.clone()
        };
        for k in 0..n {
            let j = (k + 1) % n;
            let (a, z) = (angles[k], angles[j]);
            if slit_at.contains(&k) {
                let pp = part.lower(k, true)?;
                let qq = part.lower(j, true)?;
                // the cut face B to rci, zLo is run 4 in the slit outline and run 6 in the full one
                zip(&mut m, &pp, a, &qq, z, 0.0);
                slit_wall(&mut m, a, &full(k)?, true)?;
                slit_wall(&mut m, z, &full(j)?, false)?;
            } else {
                let fk = full(k)?;
                let fj = full(j)?;
                zip(&mut m, &fk, a, &fj, z, if j != 0 { 0.0 } else { part.turn });
            }
        }
        parts.push(m);
    }
    // upper
    {
        let mut m = Builder::default();
        let mut cache: Vec<Option<Vec<Run>>> = vec![None; n];
        let mut at = |k: usize| -> Option<Vec<Run>> {
            if cache.get(k)?.is_none() {
                cache[k] = Some(part.upper(k)?);
            }
            cache.get(k)?.clone()
        };
        for k in 0..n {
            let j = (k + 1) % n;
            let (ak, aj) = (at(k)?, at(j)?);
            zip(&mut m, &ak, angles[k], &aj, angles[j], if j != 0 { 0.0 } else { part.turn });
        }
        parts.push(m);
    }
    // side by side, open side up: the upper one turned over about the x axis (turned, not mirrored)
    let gap = js::max(0.003, 0.2 * q.r);
    let wide = q.r * 1.03;
    for (i, m) in parts.iter().enumerate() {
        let pts: Vec<[f64; 3]> = if i != 0 { m.pts.iter().map(|[x, y, z]| [*x, -*y, -*z]).collect() } else { m.pts.clone() };
        let mut low = f64::INFINITY;
        for pt in &pts {
            low = js::min(low, pt[2]);
        }
        let dx = (if i != 0 { 1.0 } else { -1.0 }) * (wide + gap / 2.0);
        let from = b.pts.len();
        for [x, y, z] in pts {
            b.pts.push([x + dx, y, z - low]);
        }
        for f in &m.faces {
            b.faces.push(f.iter().map(|v| v + from).collect());
        }
    }
    Some(())
}

/// `eggSolid(p)`: the points and faces of the egg that is not plain. The JS says the caller has asked `eggPlan` first: for
/// sizes the plan refuses the JS meshes whatever the half-made plan holds (with `undefined` heights, or it throws); here that
/// gives `None`.
pub fn egg_solid(p: &EggSizes) -> Option<EggMesh> {
    let q = measure(p);
    if q.problem.is_some() {
        return None;
    }
    let mut b = Builder::default();
    if q.halves {
        halves(&q, p, &mut b)?;
    } else {
        whole(&q, p, &mut b)?;
        let mut low = f64::INFINITY; // on the ground: the flat base, or the lower mouth of a hole
        for pt in &b.pts {
            low = js::min(low, pt[2]);
        }
        for pt in &mut b.pts {
            pt[2] -= low;
        }
    }
    Some(EggMesh { pts: b.pts, faces: b.faces, sharp: true })
}
