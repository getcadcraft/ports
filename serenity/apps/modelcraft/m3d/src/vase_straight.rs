//! vase-solid.js 0.15+ — the straight pieces at the two ends of a vase (a foot piece and a mouth piece over which the skin is
//! upright), what the dialog says under the two lengths (`straightFacts`), the ring of the skin with them (`makeRing`) and the
//! checks shared by the solids (`checkCommon`). The vase solid of `vase.rs` is the 0.13 one and does not use these yet.

use std::cell::Cell;

use serde_json::Value;

use crate::error::{Error, Res};
use crate::js;
use crate::vase::{MIN_WALL, VaseOpts, controls, monotone, offset_ring, section, seg_dist};

const TAU: f64 = core::f64::consts::TAU;

fn refuse(code: &str, msg: &str) -> Error {
    Error::Msg(format!("{code}: {msg}"))
}

/// `shapedMin(height)`: the shaped part keeps at least this much of the height: a fifth, and never under 5 mm.
pub fn shaped_min(height: f64) -> f64 {
    js::max(height / 5.0, 5.0)
}

/// The height fraction of the body (0 foot, 1 mouth) remapped round the two straight pieces.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub a: f64,
    pub b: f64,
    /// the fractions where a ring must sit
    pub cuts: Vec<f64>,
    lo: f64,
    span: f64,
    hi: f64,
    on: bool,
}
impl Part {
    const E: f64 = 1e-9;
    fn low(&self, f: f64) -> bool {
        self.a > 0.0 && f <= self.lo + Self::E
    }
    fn high(&self, f: f64) -> bool {
        self.b > 0.0 && f >= self.hi - Self::E
    }
    /// The fraction of the shaped part (0 over the foot piece, 1 over the mouth piece).
    pub fn u(&self, f: f64) -> f64 {
        if !self.on {
            return f;
        }
        if self.low(f) {
            0.0
        } else if self.high(f) {
            1.0
        } else {
            (f - self.lo) / self.span
        }
    }
    /// The way back.
    pub fn at(&self, u: f64) -> f64 {
        if self.on { self.lo + u * self.span } else { u }
    }
    /// True on a piece (its end ring included).
    pub fn flat(&self, f: f64) -> bool {
        self.on && (self.low(f) || self.high(f))
    }
}

/// `straightParts(o)`: the two lengths (mm) checked against the height. Refused ('straight') when together they are more
/// than the height less the foot and the shaped part's minimum.
pub fn straight_parts(foot_straight: f64, mouth_straight: f64, height: f64, foot_height: f64) -> Res<Part> {
    let n = |x: f64| if x.is_nan() { 0.0 } else { x };
    let a = js::max(0.0, n(foot_straight));
    let b = js::max(0.0, n(mouth_straight));
    if !(a > 0.0 || b > 0.0) {
        return Ok(Part { a: 0.0, b: 0.0, cuts: Vec::new(), lo: 0.0, span: 1.0, hi: 1.0, on: false });
    }
    let foot_h = js::max(0.0, foot_height);
    let max = js::max(0.0, height - foot_h - shaped_min(height));
    if !(a + b <= max + 1e-9) {
        return Err(refuse("straight", &format!("the two straight pieces together can be at most {} mm at this height", js::num_str(max))));
    }
    let body_h = height - foot_h;
    let (fa, fb) = (a / body_h, b / body_h);
    let (lo, hi) = (fa, 1.0 - fb);
    let mut cuts = Vec::new();
    if a > 0.0 {
        cuts.push(lo);
    }
    if b > 0.0 {
        cuts.push(hi);
    }
    Ok(Part { a, b, cuts, lo, span: hi - lo, hi, on: true })
}

/// A vase's options with the two straight lengths.
#[derive(Clone, Debug)]
pub struct StraightOpts {
    pub vase: VaseOpts,
    pub foot_straight: f64,
    pub mouth_straight: f64,
}

/// `profileFn(o, wall)`: the radius at a height fraction (the body's curve over the shaped part, never under wall + 1).
pub struct Profile {
    g: Box<dyn Fn(f64) -> f64>,
    pub c: Vec<[f64; 2]>,
    pub part: Part,
    pub min_r: f64,
    held: Cell<bool>,
}
impl Profile {
    pub fn new(o: &StraightOpts, wall: f64) -> Res<Profile> {
        let c = controls(&o.vase.body_opts())?;
        let min_r = wall + 1.0;
        let g = monotone(&c.iter().map(|q| q[0]).collect::<Vec<_>>(), &c.iter().map(|q| q[1]).collect::<Vec<_>>());
        let part = straight_parts(o.foot_straight, o.mouth_straight, o.vase.height, o.vase.foot_height)?;
        let held = c.iter().any(|q| q[1] < min_r);
        Ok(Profile { g, c, part, min_r, held: Cell::new(held) })
    }
    pub fn r(&self, f: f64) -> f64 {
        let v = (self.g)(self.part.u(f));
        if v < self.min_r {
            self.held.set(true);
            self.min_r
        } else {
            v
        }
    }
    pub fn held(&self) -> bool {
        self.held.get()
    }
}

/// `checkCommon(o)`: the checks every solid shares: the wall (hollow) and the twist.
pub fn check_common(hollow: bool, wall: f64, twist: f64) -> Res<()> {
    if hollow && !(wall >= MIN_WALL) {
        return Err(refuse("wall", &format!("the wall must be at least {} mm", js::num_str(MIN_WALL))));
    }
    let twist = if twist.is_nan() { 0.0 } else { twist };
    if !(twist.abs() <= 720.0) {
        return Err(refuse("twist", "the twist must be 720 degrees or less"));
    }
    Ok(())
}

fn smooth(s: f64) -> f64 {
    s * s * (3.0 - 2.0 * s)
}

/// `makeRing(o, n, pf, secA, secB)`: the plan ring (x, y points) of the outer skin at height fraction f (twist applied), with
/// the radius held at the profile's minimum.
pub struct MakeRing<'a> {
    o: &'a VaseOpts,
    n: usize,
    pf: &'a Profile,
    sec_a: &'a [f64],
    sec_b: &'a [f64],
    held: Cell<bool>,
}
impl<'a> MakeRing<'a> {
    pub fn new(o: &'a VaseOpts, n: usize, pf: &'a Profile, sec_a: &'a [f64], sec_b: &'a [f64]) -> Self {
        MakeRing { o, n, pf, sec_a, sec_b, held: Cell::new(false) }
    }
    pub fn held(&self) -> bool {
        self.held.get()
    }
    pub fn ring(&self, f: f64, shrink: f64) -> Vec<[f64; 2]> {
        let twist = self.o.twist * core::f64::consts::PI / 180.0;
        let depth = js::max(0.0, self.o.pat_depth);
        let cnt = js::max(1.0, js::round(self.o.pat_count));
        let u = self.pf.part.u(f);
        let bare = self.pf.part.flat(f); // a straight piece carries no pattern
        let r = self.pf.r(f);
        let s = smooth(js::min(1.0, js::max(0.0, u)));
        let ta = twist * u;
        let (ca, sa) = (ta.cos(), ta.sin());
        let n = self.n as f64;
        let mut pts = Vec::with_capacity(self.n);
        for j in 0..self.n {
            let th = TAU * j as f64 / n;
            let p = if bare {
                0.0
            } else {
                match self.o.pattern.as_str() {
                    "ribs" => (1.0 + (cnt * th).cos()) / 2.0,
                    "rings" => (1.0 + (TAU * cnt * u).cos()) / 2.0,
                    "diamond" => {
                        let ph = core::f64::consts::PI * cnt * u * 0.5;
                        ((1.0 + (cnt * th + ph).cos()) / 2.0) * ((1.0 + (cnt * th - ph).cos()) / 2.0)
                    }
                    _ => 0.0,
                }
            };
            let a = self.sec_a.get(j).copied().unwrap_or(f64::NAN);
            let b = self.sec_b.get(j).copied().unwrap_or(f64::NAN);
            let mut rho = r * (a * (1.0 - s) + b * s) - depth * p - shrink;
            if rho < self.pf.min_r {
                rho = self.pf.min_r;
                self.held.set(true);
            }
            pts.push([rho * th.cos() * ca - rho * th.sin() * sa, rho * th.cos() * sa + rho * th.sin() * ca]);
        }
        pts
    }
}

/// One end's facts: the piece's length, the outside width at that end, the inside width (outside less two walls; None for a
/// solid) and the widest round part that goes in.
#[derive(Clone, Debug, PartialEq)]
pub struct EndFacts {
    pub length: f64,
    pub outside: f64,
    pub inside: Option<f64>,
    pub fits: Option<f64>,
}

/// `straightFacts(o)` → (foot, mouth), each None or the facts of the line under that length.
pub fn straight_facts(o: &StraightOpts) -> Res<(Option<EndFacts>, Option<EndFacts>)> {
    let v = &o.vase;
    let (hollow, wall) = (v.hollow, v.wall);
    let n = js::max(24.0, js::round(v.n / 4.0) * 4.0) as usize;
    let pf = Profile::new(o, wall)?;
    let (a, b) = (pf.part.a, pf.part.b);
    if !(a > 0.0 || b > 0.0) {
        return Ok((None, None));
    }
    let null = Value::Null;
    let sec_a = section(&v.section, n, if v.section_opt.is_null() { &null } else { &v.section_opt })?;
    let sec_b = if !v.top.is_empty() && v.top != "same" {
        section(&v.top, n, if v.top_opt.is_null() { &null } else { &v.top_opt })?
    } else {
        sec_a.clone()
    };
    let mk = MakeRing::new(v, n, &pf, &sec_a, &sec_b);
    let end = |f: f64, length: f64| -> Option<EndFacts> {
        if !(length > 0.0) {
            return None;
        }
        let outside = 2.0 * pf.r(f);
        let mut facts = EndFacts { length, outside, inside: None, fits: None };
        if !hollow {
            return Some(facts);
        }
        let inside = outside - 2.0 * wall;
        facts.inside = Some(inside);
        let ring = offset_ring(&mk.ring(f, 0.0), -wall);
        let mut r = f64::INFINITY;
        for i in 0..ring.len() {
            let (p, q) = (ring[i], ring[(i + 1) % ring.len()]);
            r = js::min(r, seg_dist([0.0, 0.0, 0.0], [p[0], p[1], 0.0], [q[0], q[1], 0.0]));
        }
        let sec = if f < 0.5 { &sec_a } else { &sec_b };
        let round = sec.iter().all(|x| *x > 1.0 - 1e-9);
        facts.fits = Some(if round { inside } else { js::min(inside, 2.0 * r) });
        Some(facts)
    };
    Ok((end(0.0, a), end(1.0, b)))
}
