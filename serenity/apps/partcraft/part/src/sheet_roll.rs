//! sheet-roll.js — 0.16 MW.1430: Contour roll. An open profile of lines and arcs given the sheet's thickness and turned
//! round an axis into a sheet, alone or joined to a straight edge of a sheet that is there, and how it lies flat
//! (DOM-free).
//!
//! The meridian plane: x = distance from the axis, y = along the axis. The profile is one face of the sheet (the "drawn"
//! face), the other face is `t` beside it (side +1: to the left of the travel direction). A sharp corner becomes a bend
//! of the sheet's inside radius. The thick section is turned by `angle` round the axis.
//!
//! Ported here: the chain ([`sketch_chain`], [`to_meridian`], [`default_side`], [`fillet_chain`]), the thick section
//! ([`thick_section`]), the unrolling ([`unroll_of`]), the flat maps ([`roll_flat`], [`roll_unflat`], [`roll_circle`],
//! [`roll_key_points`]), [`roll_spot`], [`roll_matcher`] with `acrossSeam`, and [`roll_end`].
//!
//! Not ported: `installSheetRoll` (the feature's `build`, `endWalls`, `alone` and `joined`) and `axisOf`: they run on the
//! kernel's helper set of sheet-mesh.js (`sweep`, `relief`, `straightEdge`, `edit`, `store`, `newState`, `allowance`) of
//! which `sheetjoin`/`sheetseam` and the first installers exist but not the pieces a roll takes (`sweep` through a
//! `Manifold.warp` of a section with an angle, a `newState` for a roll as first feature). [`sketch_chain`] refuses a sketch
//! with block instances: `sketch-block.js` (`withDerived`) is not in the tree.

use crate::i18n::F;
use crate::js;
use crate::jv;
use crate::sketch;
use crate::spline::P2;
use crate::vec::{self as v, V3};
use serde_json::Value;

const TAU: f64 = 2.0 * core::f64::consts::PI;

fn sub2(a: P2, b: P2) -> P2 {
    [a[0] - b[0], a[1] - b[1]]
}
fn add2(a: P2, b: P2) -> P2 {
    [a[0] + b[0], a[1] + b[1]]
}
fn mul2(a: P2, s: f64) -> P2 {
    [a[0] * s, a[1] * s]
}
fn dot2(a: P2, b: P2) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}
fn cr2(a: P2, b: P2) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}
fn len2(a: P2) -> f64 {
    js::hypot2(a[0], a[1])
}
fn unit2(a: P2) -> P2 {
    let l = len2(a);
    mul2(a, 1.0 / if l == 0.0 || l.is_nan() { 1.0 } else { l })
}
fn left2(a: P2) -> P2 {
    [-a[1], a[0]]
}
fn wrap(x: f64) -> f64 {
    ((x % TAU) + TAU) % TAU
}
fn n4(x: f64) -> f64 {
    js::fixed_num(x, 4)
}
fn at(c: P2, r: f64, a: f64) -> P2 {
    [c[0] + r * js::cos(a), c[1] + r * js::sin(a)]
}
fn sign(x: f64) -> f64 {
    js::sign(x)
}

/// An error the kernel turns into a feature message: the code (`sheet.roll.err.<code>`) and its fills.
#[derive(Clone, Debug, PartialEq)]
pub struct RollErr {
    pub code: String,
    pub params: Vec<(String, F)>,
}

impl PartialEq for F {
    fn eq(&self, o: &F) -> bool {
        match (self, o) {
            (F::N(a), F::N(b)) => a == b,
            (F::S(a), F::S(b)) => a == b,
            _ => false,
        }
    }
}

fn refuse<T>(code: &str) -> Result<T, RollErr> {
    Err(RollErr { code: code.to_string(), params: vec![] })
}
fn refuse_with<T>(code: &str, params: Vec<(&str, f64)>) -> Result<T, RollErr> {
    Err(RollErr { code: code.to_string(), params: params.into_iter().map(|(k, x)| (k.to_string(), F::N(x))).collect() })
}

/// A piece of the profile: a line, or an arc.
#[derive(Clone, Debug, Default)]
pub struct Piece {
    pub arc: bool,
    pub a: P2,
    pub b: P2,
    /// arc centre
    pub c: P2,
    pub r: f64,
    /// a point of the arc between its ends (chains from [`sketch_chain`] only)
    pub mid: Option<P2>,
    /// line direction (travel pieces)
    pub d: P2,
    pub len: f64,
    pub a0: f64,
    /// the signed sweep of an arc
    pub sw: f64,
    /// a bend made at a corner
    pub corner: bool,
}

impl Piece {
    /// A piece from the JSON the JS keeps in the sheet state (`cuts[].a`).
    pub fn from_json(p: &Value) -> Piece {
        let pt = |k: &str| {
            let a = jv::arr(p.get(k));
            [
                a.first().and_then(|x| jv::as_num(Some(x))).unwrap_or(f64::NAN),
                a.get(1).and_then(|x| jv::as_num(Some(x))).unwrap_or(f64::NAN),
            ]
        };
        Piece {
            arc: jv::s(p, "type") == "arc",
            a: pt("a"),
            b: pt("b"),
            c: pt("c"),
            r: jv::n(p, "r"),
            mid: p.get("mid").map(|_| pt("mid")),
            d: pt("d"),
            len: jv::n(p, "len"),
            a0: jv::n(p, "a0"),
            sw: jv::n(p, "sw"),
            corner: jv::is_true(p.get("corner")),
        }
    }
    /// The JSON the JS builds for the stage the piece is in: `chain` (sketch / meridian chain) or `travel`.
    pub fn to_json(&self, stage: &str) -> Value {
        let mut o = jv::obj(vec![("type", if self.arc { "arc" } else { "line" }.into())]);
        let set = |o: &mut Value, k: &str, v: Value| jv::set(o, k, v);
        if self.arc {
            set(&mut o, "c", jv::pt2(self.c));
            set(&mut o, "r", jv::num(self.r));
        }
        set(&mut o, "a", jv::pt2(self.a));
        set(&mut o, "b", jv::pt2(self.b));
        match stage {
            "chain" => {
                if let Some(m) = self.mid {
                    set(&mut o, "mid", jv::pt2(m));
                }
            }
            _ => {
                if self.arc {
                    set(&mut o, "a0", jv::num(self.a0));
                    set(&mut o, "sw", jv::num(self.sw));
                } else {
                    set(&mut o, "d", jv::pt2(self.d));
                }
                set(&mut o, "len", jv::num(self.len));
                if self.corner {
                    set(&mut o, "corner", true.into());
                }
            }
        }
        o
    }
}

// ---------------------------------------------------------------- the chain

/// `sketchChain(sketch)`: the sketch's lines and arcs as one open chain in travel order (sketch units). A sketch with
/// block instances is refused (code `blocks`): `sketch-block.js` is not in the tree.
pub fn sketch_chain(sk: &Value) -> Result<Vec<Piece>, RollErr> {
    if jv::arr(sk.get("blocks")).iter().next().is_some() {
        return refuse("blocks");
    }
    let mut raw: Vec<Piece> = Vec::new();
    for e in jv::arr(sk.get("entities")) {
        let ty = jv::s(e, "type");
        if jv::truthy(e.get("construction")) || ty == "point" {
            continue;
        }
        if ty == "line" {
            raw.push(Piece { a: sketch::pxy(sk, jv::s(e, "p1")), b: sketch::pxy(sk, jv::s(e, "p2")), ..Default::default() });
        } else if ty == "arc" {
            let c = sketch::pxy(sk, jv::s(e, "c"));
            let s = sketch::pxy(sk, jv::s(e, "s"));
            let en = sketch::pxy(sk, jv::s(e, "e"));
            let r = len2(sub2(s, c));
            let a0 = js::atan2(s[1] - c[1], s[0] - c[0]);
            let mut sw = wrap(js::atan2(en[1] - c[1], en[0] - c[0]) - a0);
            if sw < 1e-9 {
                sw = TAU;
            }
            raw.push(Piece { arc: true, c, r, a: s, b: en, mid: Some(at(c, r, a0 + sw / 2.0)), ..Default::default() });
        } else {
            return refuse(if ty == "spline" {
                "spline"
            } else if ty == "circle" || ty == "ellipse" {
                "closed"
            } else {
                "kind"
            });
        }
    }
    if raw.is_empty() {
        return refuse("empty");
    }
    let tol = 1e-6 * js::max(1.0, js::max_of(raw.iter().flat_map(|p| [len2(p.a), len2(p.b)])));
    let same = |a: P2, b: P2| len2(sub2(a, b)) <= tol;
    if raw.iter().any(|p| !p.arc && same(p.a, p.b)) {
        return refuse("empty");
    }
    let degree = |p: P2| raw.iter().fold(0, |k, s| k + i32::from(same(s.a, p)) + i32::from(same(s.b, p)));
    if raw.iter().any(|s| degree(s.a) > 2 || degree(s.b) > 2) {
        return refuse("branch");
    }
    let ends: Vec<P2> = raw.iter().flat_map(|s| [s.a, s.b]).filter(|p| degree(*p) == 1).collect();
    if ends.is_empty() {
        return refuse("closed");
    }
    if ends.len() != 2 {
        return refuse("pieces");
    }
    let mut cur = if len2(ends[0]) <= len2(ends[1]) + tol { ends[0] } else { ends[1] };
    let mut used = vec![false; raw.len()];
    let mut out: Vec<Piece> = Vec::new();
    while used.iter().any(|u| !u) {
        let Some(i) = raw.iter().enumerate().position(|(k, s)| !used[k] && (same(s.a, cur) || same(s.b, cur))) else {
            return refuse("pieces");
        };
        used[i] = true;
        let s = &raw[i];
        let fwd = same(s.a, cur);
        let mut p = s.clone();
        p.a = if fwd { s.a } else { s.b };
        p.b = if fwd { s.b } else { s.a };
        cur = p.b;
        out.push(p);
    }
    Ok(out)
}

/// `travel(p)`: a piece in the meridian plane with its travel data.
pub fn travel(p: &Piece) -> Piece {
    if !p.arc {
        return Piece { a: p.a, b: p.b, d: unit2(sub2(p.b, p.a)), len: len2(sub2(p.b, p.a)), ..Default::default() };
    }
    let ang = |q: P2| js::atan2(q[1] - p.c[1], q[0] - p.c[0]);
    let a0 = ang(p.a);
    let full = wrap(ang(p.b) - a0);
    let leftway = wrap(ang(p.mid.unwrap_or(p.a)) - a0) < full;
    let sw = if leftway { full } else { full - TAU };
    Piece { arc: true, c: p.c, r: p.r, a: p.a, b: p.b, a0, sw, len: p.r * sw.abs(), ..Default::default() }
}

/// `dirAt(p, f)`: the unit direction of travel at the fraction `f` of a travel piece.
pub fn dir_at(p: &Piece, f: f64) -> P2 {
    if !p.arc {
        return p.d;
    }
    mul2(left2([js::cos(p.a0 + p.sw * f), js::sin(p.a0 + p.sw * f)]), sign(p.sw))
}

/// `ptAt(p, f)`: the point at the fraction `f` of a travel piece.
pub fn pt_at(p: &Piece, f: f64) -> P2 {
    if !p.arc { add2(p.a, mul2(sub2(p.b, p.a), f)) } else { at(p.c, p.r, p.a0 + p.sw * f) }
}

/// `toMeridian(chain, o2, d2)`: the chain in the sketch's plane → in the meridian plane of the axis (`o2`, `d2` in the
/// sketch's plane): x = distance from the axis, y = along it. Refuses a chain that touches or crosses the axis.
pub fn to_meridian(chain: &[Piece], o2: P2, d2: P2) -> Result<Vec<Piece>, RollErr> {
    let d = unit2(d2);
    let perp = |p: P2| cr2(d, sub2(p, o2));
    let mut samples: Vec<P2> = Vec::new();
    for p in chain {
        let q = travel(p);
        let n = if p.arc { 65 } else { 2 };
        let div = if p.arc { 64.0 } else { 1.0 };
        for i in 0..n {
            samples.push(pt_at(&q, js::f(i) / div));
        }
    }
    let size = js::max(1.0, js::max_of(samples.iter().map(|p| len2(sub2(*p, o2)))));
    let vals: Vec<f64> = samples.iter().map(|p| perp(*p)).collect();
    let tol = 1e-6 * size;
    if vals.iter().any(|v| v.abs() <= tol) || (vals.iter().any(|v| *v > 0.0) && vals.iter().any(|v| *v < 0.0)) {
        return refuse("crosses");
    }
    let s = if vals[0] > 0.0 { 1.0 } else { -1.0 };
    let map = |p: P2| [s * perp(p), dot2(sub2(p, o2), d)];
    Ok(chain
        .iter()
        .map(|p| {
            if !p.arc {
                Piece { a: map(p.a), b: map(p.b), ..Default::default() }
            } else {
                Piece { arc: true, c: map(p.c), r: p.r, a: map(p.a), b: map(p.b), mid: p.mid.map(map), ..Default::default() }
            }
        })
        .collect())
}

/// `defaultSide(chain)`: which side the thickness goes by default: away from the axis.
pub fn default_side(chain: &[Piece]) -> f64 {
    let ps: Vec<Piece> = chain.iter().map(travel).collect();
    let (mut sx, mut sy, mut total) = (0.0, 0.0, 0.0);
    for p in &ps {
        for i in 0..8 {
            let n = left2(dir_at(p, (js::f(i) + 0.5) / 8.0));
            sx += n[0] * p.len / 8.0;
            sy += n[1] * p.len / 8.0;
            total += p.len / 8.0;
        }
    }
    if sx.abs() > 1e-6 * total {
        return sign(sx);
    }
    if sy < 0.0 { -1.0 } else { 1.0 }
}

// ---------------------------------------------------------------- the corners

/// `bendCentre(p, q, tau, rp, corner)`: where the curves of p and q, each moved by `rp` to the side `tau`, cross: the
/// centre of the corner's bend.
fn bend_centre(p: &Piece, q: &Piece, tau: f64, rp: f64, corner: P2) -> Option<P2> {
    struct Off {
        line: bool,
        o: P2,
        d: P2,
        c: P2,
        rr: f64,
    }
    let offset = |s: &Piece| -> Option<Off> {
        if !s.arc {
            return Some(Off { line: true, o: add2(s.a, mul2(left2(s.d), tau * rp)), d: s.d, c: [0.0; 2], rr: 0.0 });
        }
        let rr = s.r - tau * sign(s.sw) * rp;
        if rr > 1e-9 { Some(Off { line: false, o: [0.0; 2], d: [0.0; 2], c: s.c, rr }) } else { None }
    };
    let (a, b) = (offset(p)?, offset(q)?);
    let mut hits: Vec<P2> = Vec::new();
    let line_circle = |l: &Off, c: &Off, hits: &mut Vec<P2>| {
        let w = sub2(l.o, c.c);
        let bb = dot2(w, l.d);
        let h = bb * bb - dot2(w, w) + c.rr * c.rr;
        if h < -1e-9 {
            return;
        }
        for s in [-1.0, 1.0] {
            hits.push(add2(l.o, mul2(l.d, -bb + s * js::sqrt(js::max(0.0, h)))));
        }
    };
    if a.line && b.line {
        let den = cr2(a.d, b.d);
        if den.abs() < 1e-12 {
            return None;
        }
        hits.push(add2(a.o, mul2(a.d, cr2(sub2(b.o, a.o), b.d) / den)));
    } else if a.line {
        line_circle(&a, &b, &mut hits);
    } else if b.line {
        line_circle(&b, &a, &mut hits);
    } else {
        let d = sub2(b.c, a.c);
        let l = len2(d);
        if l < 1e-12 {
            return None;
        }
        let x = (l * l + a.rr * a.rr - b.rr * b.rr) / (2.0 * l);
        let h = a.rr * a.rr - x * x;
        if h < -1e-9 {
            return None;
        }
        let u = unit2(d);
        let m = add2(a.c, mul2(u, x));
        for s in [-1.0, 1.0] {
            hits.push(add2(m, mul2(left2(u), s * js::sqrt(js::max(0.0, h)))));
        }
    }
    hits.sort_by(|p, q| (len2(sub2(*p, corner)) - len2(sub2(*q, corner))).partial_cmp(&0.0).unwrap_or(core::cmp::Ordering::Equal));
    hits.first().copied()
}

/// `footOf(s, C)`: the foot of the centre C on a piece, as the fraction along it.
fn foot_of(s: &Piece, c: P2) -> f64 {
    if !s.arc {
        return dot2(sub2(c, s.a), s.d) / s.len;
    }
    let a = js::atan2(c[1] - s.c[1], c[0] - s.c[0]);
    let mut x = wrap((a - s.a0) * sign(s.sw));
    if x > s.sw.abs() + core::f64::consts::PI {
        x -= TAU;
    }
    x / s.sw.abs()
}

/// `filletChain(chain, { side, r, th })`: the drawn face with every sharp corner made a bend, in travel order. `side`:
/// which way the thickness goes; `r`: the sheet's inside radius.
pub fn fillet_chain(chain: &[Piece], side: f64, r: f64, th: f64) -> Result<Vec<Piece>, RollErr> {
    let ps: Vec<Piece> = chain.iter().map(travel).collect();
    let mut from = vec![0.0; ps.len()];
    let mut to = vec![1.0; ps.len()];
    struct Corner {
        c: P2,
        rp: f64,
        tau: f64,
    }
    let mut corners: Vec<Option<Corner>> = Vec::new();
    for i in 0..ps.len().saturating_sub(1) {
        let u = dir_at(&ps[i], 1.0);
        let w = dir_at(&ps[i + 1], 0.0);
        let theta = js::atan2(cr2(u, w), dot2(u, w));
        if theta.abs() < 1e-4 {
            corners.push(None);
            continue;
        }
        if (theta.abs() - core::f64::consts::PI).abs() < 1e-4 {
            return refuse("fold");
        }
        let tau = sign(theta);
        let rp = if side * tau > 0.0 { r + th } else { r };
        let Some(c) = bend_centre(&ps[i], &ps[i + 1], tau, rp, ps[i].b) else { return refuse_with("short", vec![("n", js::f(i) + 1.0)]) };
        to[i] = foot_of(&ps[i], c);
        from[i + 1] = foot_of(&ps[i + 1], c);
        corners.push(Some(Corner { c, rp, tau }));
    }
    let mut out: Vec<Piece> = Vec::new();
    for (i, p) in ps.iter().enumerate() {
        if to[i] - from[i] < -1e-7 || to[i] > 1.0 + 1e-7 || from[i] < -1e-7 {
            return refuse_with("short", vec![("n", js::f(i) + 1.0)]);
        }
        if (to[i] - from[i]) * p.len > 1e-7 {
            let a = pt_at(p, from[i]);
            let b = pt_at(p, to[i]);
            let mut q = p.clone();
            q.a = a;
            q.b = b;
            if !p.arc {
                q.len = len2(sub2(b, a));
            } else {
                q.a0 = p.a0 + p.sw * from[i];
                q.sw = p.sw * (to[i] - from[i]);
                q.len = p.len * (to[i] - from[i]);
            }
            out.push(q);
        }
        let Some(Some(c)) = corners.get(i) else { continue };
        let foot_point = |s: &Piece, f: f64| if !s.arc { pt_at(s, f) } else { add2(s.c, mul2(unit2(sub2(c.c, s.c)), s.r)) };
        let a = foot_point(p, to[i]);
        let b = foot_point(&ps[i + 1], from[i + 1]);
        let a0 = js::atan2(a[1] - c.c[1], a[0] - c.c[0]);
        let mut sw = wrap(js::atan2(b[1] - c.c[1], b[0] - c.c[0]) - a0);
        if c.tau < 0.0 {
            sw -= TAU;
        }
        out.push(Piece { arc: true, c: c.c, r: c.rp, a, b, a0, sw, len: c.rp * sw.abs(), corner: true, ..Default::default() });
    }
    Ok(out)
}

// ---------------------------------------------------------------- the thick section

/// One piece of the section: the drawn face `a`, the other face `b`, the neutral line, the developed length and start.
#[derive(Clone, Debug)]
pub struct SecPiece {
    pub a: Piece,
    pub b: Piece,
    pub neutral: Piece,
    pub len: f64,
    pub s0: f64,
    pub ri: Option<f64>,
    pub theta: f64,
    /// `{ ba, deduction, from }` of the allowance (arcs only)
    pub al: Option<Value>,
    pub nx: f64,
    pub corner: bool,
}

/// The section: the pieces, the developed length, the polygon of the section and its least x.
#[derive(Clone, Debug)]
pub struct Section {
    pub pieces: Vec<SecPiece>,
    pub total: f64,
    pub lp: Vec<P2>,
    pub min_x: f64,
}

/// `thickSection(drawn, { side, th, k, allow, res })`: the drawn face, the other face, the neutral line and the
/// developed length. `allow(theta, ri)` → `{ ba, deduction, from }`.
pub fn thick_section(drawn: &[Piece], side: f64, th: f64, k: f64, allow: &dyn Fn(f64, f64) -> Value, res: f64) -> Result<Section, RollErr> {
    let mut s0 = 0.0;
    let mut pieces: Vec<SecPiece> = Vec::new();
    for p in drawn {
        let (other, neutral, mut len, mut ri, mut theta, mut al, nx);
        len = p.len;
        ri = None;
        theta = 0.0;
        al = None;
        if !p.arc {
            let n = mul2(left2(p.d), side);
            other = Piece { a: add2(p.a, mul2(n, th)), b: add2(p.b, mul2(n, th)), ..Default::default() };
            let w = if n[0] >= -1e-12 { k * th } else { (1.0 - k) * th };
            neutral = Piece { a: add2(p.a, mul2(n, w)), b: add2(p.b, mul2(n, w)), ..Default::default() };
            nx = n[0].abs();
        } else {
            let tau = sign(p.sw);
            let rr = p.r - side * tau * th;
            if !(rr > 1e-9) {
                return refuse_with("tight", vec![("r", n4(p.r)), ("t", n4(th))]);
            }
            other = Piece {
                arc: true,
                c: p.c,
                r: rr,
                a: at(p.c, rr, p.a0),
                b: at(p.c, rr, p.a0 + p.sw),
                a0: p.a0,
                sw: p.sw,
                ..Default::default()
            };
            let r_i = js::min(p.r, rr);
            ri = Some(r_i);
            theta = p.sw.abs();
            let a = allow(theta, r_i);
            len = jv::n(&a, "ba");
            neutral = Piece { arc: true, c: p.c, r: len / theta, a0: p.a0, sw: p.sw, ..Default::default() };
            al = Some(a);
            nx = f64::NAN;
        }
        pieces.push(SecPiece { a: p.clone(), b: other, neutral, len, s0, ri, theta, al, nx, corner: p.corner });
        s0 += len;
    }
    let sample = |s: &Piece| -> Vec<P2> {
        if !s.arc {
            return vec![s.a, s.b];
        }
        let n = js::max(6.0, (s.sw.abs() / TAU * res).ceil());
        (0..=js::usize_of(js::i64_of(n))).map(|i| pt_at(s, js::f(i) / n)).collect()
    };
    let run = |pick: &dyn Fn(&SecPiece) -> &Piece| -> Vec<P2> {
        pieces.iter().enumerate().flat_map(|(i, p)| sample(pick(p)).into_iter().skip(usize::from(i > 0))).collect()
    };
    let a = run(&|p| &p.a);
    let b = run(&|p| &p.b);
    let min_x = js::min_of(a.iter().chain(b.iter()).map(|p| p[0]));
    if !(min_x > 1e-6) {
        return refuse("crosses");
    }
    let mut lp = a;
    lp.extend(b.into_iter().rev());
    Ok(Section { pieces, total: s0, lp, min_x })
}

// ---------------------------------------------------------------- unrolling

/// `neutralSamples(sec)`: the neutral line's samples → `[x, developed length]`.
pub fn neutral_samples(sec: &Section) -> Vec<[f64; 2]> {
    sec.pieces.iter().flat_map(|p| (0..33).map(move |i| [pt_at(&p.neutral, js::f(i) / 32.0)[0], p.s0 + p.len * js::f(i) / 32.0])).collect()
}

/// `exactLine(sec)`: the single leaning or axial line of an exact roll, or none.
pub fn exact_line(sec: &Section) -> Option<&SecPiece> {
    if sec.pieces.len() == 1 && !sec.pieces[0].a.arc { Some(&sec.pieces[0]) } else { None }
}

/// How the section lies flat: `kind` `cyl`, `cone` or `rect`, the radius `R` the turned angle is multiplied by, and the
/// rest of `unrollOf`'s answer.
#[derive(Clone, Debug, Default)]
pub struct Unroll {
    pub kind: String,
    pub r: f64,
    pub sin_a: f64,
    pub s1: f64,
    pub s2: f64,
    pub ri: Option<f64>,
    pub ba: Option<f64>,
    pub stretch: f64,
    pub shrink: f64,
    pub mark_r: f64,
    pub ends: [f64; 2],
}

impl Unroll {
    /// The JSON `unrollOf` returns.
    pub fn to_json(&self) -> Value {
        let mut o = jv::obj(vec![("kind", self.kind.as_str().into()), ("R", jv::num(self.r))]);
        if self.kind == "cyl" {
            jv::set(&mut o, "ri", jv::num(self.ri.unwrap_or(f64::NAN)));
            jv::set(&mut o, "ba", jv::num(self.ba.unwrap_or(f64::NAN)));
        }
        if self.kind == "cone" {
            jv::set(&mut o, "sinA", jv::num(self.sin_a));
            jv::set(&mut o, "s1", jv::num(self.s1));
            jv::set(&mut o, "s2", jv::num(self.s2));
        }
        jv::set(&mut o, "stretch", jv::num(self.stretch));
        jv::set(&mut o, "shrink", jv::num(self.shrink));
        jv::set(&mut o, "markR", jv::num(self.mark_r));
        jv::set(&mut o, "ends", jv::nums(&self.ends));
        o
    }
}

/// `unrollOf(sec, { mode, unrollR, unrollL, theta, th, allow })`: how the section lies flat. `mode` is `middle`,
/// `radius` or `length`.
#[allow(clippy::too_many_arguments)]
pub fn unroll_of(
    sec: &Section,
    mode: &str,
    unroll_r: f64,
    unroll_l: f64,
    theta: f64,
    th: f64,
    allow: &dyn Fn(f64, f64) -> Value,
) -> Result<Unroll, RollErr> {
    if let Some(one) = exact_line(sec) {
        let (a, b) = (&one.a, &one.b);
        let n = unit2(sub2(b.a, a.a));
        let (xa, xb) = (a.a[0], a.b[0]);
        let slope = (xb - xa).abs() / a.len;
        if slope < 1e-9 {
            let ri = js::min(xa, xa + n[0] * th);
            let al = allow(theta, ri);
            let ba = jv::n(&al, "ba");
            let r = ba / theta;
            return Ok(Unroll { kind: "cyl".into(), r, ri: Some(ri), ba: Some(ba), mark_r: ri, ends: [r, r], ..Default::default() });
        }
        let mid = (xa + xb) / 2.0 + js::min(0.0, n[0] * th);
        let al = allow(theta, mid);
        let k = js::max(0.0, js::min(1.0, (jv::n(&al, "ba") / theta - mid) / th));
        let w = if n[0] >= -1e-12 { k * th } else { (1.0 - k) * th };
        let x1 = xa + n[0] * w;
        let x2 = xb + n[0] * w;
        let sin_a = js::min(1.0, (x2 - x1).abs() / a.len);
        return Ok(Unroll {
            kind: "cone".into(),
            r: js::min(x1, x2),
            sin_a,
            s1: x1 / sin_a,
            s2: x2 / sin_a,
            mark_r: js::min(xa, xb) + js::min(0.0, n[0] * th),
            ends: [x1, x2],
            ..Default::default()
        });
    }
    let samples = neutral_samples(sec);
    let r = if mode == "radius" {
        unroll_r
    } else if mode == "length" {
        unroll_l / theta
    } else {
        let half = sec.total / 2.0;
        let p = sec.pieces.iter().find(|q| half <= q.s0 + q.len).or(sec.pieces.last());
        match p {
            Some(p) => pt_at(&p.neutral, if p.len > 0.0 { js::max(0.0, js::min(1.0, (half - p.s0) / p.len)) } else { 0.0 })[0],
            None => f64::NAN,
        }
    };
    if !(r > 1e-9) {
        return refuse("unroll");
    }
    let hi = js::max_of(samples.iter().map(|s| s[0]));
    let lo = js::min_of(samples.iter().map(|s| s[0]));
    Ok(Unroll {
        kind: "rect".into(),
        r,
        stretch: js::max(0.0, hi / r - 1.0) * 100.0,
        shrink: js::max(0.0, 1.0 - lo / r) * 100.0,
        mark_r: r,
        ends: [r, r],
        ..Default::default()
    })
}

// ---------------------------------------------------------------- the flat (used by sheet-unfold.js)

/// A roll piece of the sheet state as the flat maps read it.
#[derive(Clone, Debug)]
pub struct RollPiece {
    pub un: Unroll,
    pub fo: P2,
    pub turn: f64,
    pub across: P2,
    pub along: P2,
    pub y0: f64,
    pub yd: f64,
    pub total: f64,
    pub phi: f64,
    pub cut_s0: Vec<f64>,
}

impl RollPiece {
    /// From the JSON of a roll piece (`k: 'roll'`).
    pub fn from_json(pc: &Value) -> RollPiece {
        let u = pc.get("un").cloned().unwrap_or(Value::Null);
        let fr = pc.get("frame").cloned().unwrap_or(Value::Null);
        let p2 = |v: &Value, k: &str| {
            let a = jv::arr(v.get(k));
            [
                a.first().and_then(|x| jv::as_num(Some(x))).unwrap_or(f64::NAN),
                a.get(1).and_then(|x| jv::as_num(Some(x))).unwrap_or(f64::NAN),
            ]
        };
        RollPiece {
            un: Unroll {
                kind: jv::s(&u, "kind").to_string(),
                r: jv::n(&u, "R"),
                sin_a: jv::n(&u, "sinA"),
                s1: jv::n(&u, "s1"),
                s2: jv::n(&u, "s2"),
                ..Default::default()
            },
            fo: p2(&fr, "fo"),
            turn: jv::n(&fr, "turn"),
            across: p2(&fr, "across"),
            along: p2(&fr, "along"),
            y0: jv::n(&fr, "y0"),
            yd: jv::n(&fr, "yd"),
            total: jv::n(pc, "total"),
            phi: jv::n(pc, "phi"),
            cut_s0: jv::arr(pc.get("cuts")).iter().map(|c| jv::n(c, "s0")).collect(),
        }
    }
}

/// `rollFlat(pc, phi, y)`: the flat point at the turned angle `phi` and the developed length `y` of a roll piece.
pub fn roll_flat(pc: &RollPiece, phi: f64, y: f64) -> P2 {
    let u = &pc.un;
    if u.kind == "cone" {
        let s = u.s1 + (u.s2 - u.s1) * (if pc.total > 0.0 { y / pc.total } else { 0.0 });
        let ang = pc.turn * phi * u.sin_a;
        return [pc.fo[0] + s * js::cos(ang), pc.fo[1] + s * js::sin(ang)];
    }
    let yy = pc.y0 + pc.yd * y;
    let x = phi * u.r;
    [pc.fo[0] + pc.across[0] * x + pc.along[0] * yy, pc.fo[1] + pc.across[1] * x + pc.along[1] * yy]
}

/// `rollUnflat(pc, p)`: the inverse of [`roll_flat`]: a flat point → `[the turned angle phi, the developed length y]`.
pub fn roll_unflat(pc: &RollPiece, p: P2) -> [f64; 2] {
    let u = &pc.un;
    let (dx, dy) = (p[0] - pc.fo[0], p[1] - pc.fo[1]);
    if u.kind == "cone" {
        let s = js::hypot2(dx, dy);
        let slack = js::max(0.0, TAU - pc.phi * u.sin_a) / 2.0;
        let ang = wrap(pc.turn * js::atan2(dy, dx) + slack) - slack;
        return [ang / u.sin_a, (s - u.s1) / (u.s2 - u.s1) * pc.total];
    }
    [(dx * pc.across[0] + dy * pc.across[1]) / u.r, (dx * pc.along[0] + dy * pc.along[1] - pc.y0) / pc.yd]
}

/// `rollKeyPoints(pc)`: the points of the flat that are exact: the ends of the roll at every boundary of the section.
pub fn roll_key_points(pc: &RollPiece) -> Vec<P2> {
    let mut ys: Vec<f64> = vec![0.0];
    for y in pc.cut_s0.iter().copied().chain([pc.total]) {
        if !ys.iter().any(|x| *x == y) {
            ys.push(y);
        }
    }
    ys.into_iter().flat_map(|y| [roll_flat(pc, 0.0, y), roll_flat(pc, pc.phi, y)]).collect()
}

/// `rollCircle(pc, p, q)`: the circle a flat edge of a cone roll lies on (both ends at one slant distance), or none.
pub fn roll_circle(pc: &RollPiece, p: P2, q: P2) -> Option<(P2, f64)> {
    let tol = 1e-4 * js::max(1.0, pc.total);
    if pc.un.kind != "cone" || (p[1] - q[1]).abs() > tol {
        return None;
    }
    if p[1] > tol && p[1] < pc.total - tol {
        return None;
    }
    let s = pc.un.s1 + (pc.un.s2 - pc.un.s1) * (p[1] / pc.total);
    Some((pc.fo, s))
}

/// The frame of a roll piece's turn: `o`, the axis `a`, the radial `er` and tangential `et` unit vectors.
#[derive(Clone, Copy, Debug)]
pub struct RollG {
    pub o: V3,
    pub a: V3,
    pub er: V3,
    pub et: V3,
}

impl RollG {
    /// From `pc.g`.
    pub fn from_json(g: &Value) -> RollG {
        let p3 = |k: &str| {
            let a = jv::arr(g.get(k));
            [0, 1, 2].map(|i| a.get(i).and_then(|x| jv::as_num(Some(x))).unwrap_or(f64::NAN))
        };
        RollG { o: p3("o"), a: p3("a"), er: p3("er"), et: p3("et") }
    }
}

/// `spin(g, phi)`: the radial and tangential unit vectors of a roll piece's frame at the angle `phi`.
pub fn spin(g: &RollG, phi: f64) -> (V3, V3) {
    (v::add(v::mul(g.er, js::cos(phi)), v::mul(g.et, js::sin(phi))), v::add(v::mul(g.et, js::cos(phi)), v::mul(g.er, -js::sin(phi))))
}

/// `space(g, phi, x, y)`: the point of the meridian plane (x, y) turned to `phi`.
pub fn space(g: &RollG, phi: f64, x: f64, y: f64) -> V3 {
    v::add(v::add(g.o, v::mul(g.a, y)), v::mul(spin(g, phi).0, x))
}

/// `rollSpot(pc)`: a point on a roll, for showing where it is: half way round, at the middle of its first piece.
pub fn roll_spot(pc: &Value) -> V3 {
    let g = RollG::from_json(pc.get("g").unwrap_or(&Value::Null));
    let first = jv::arr(pc.get("cuts")).first().and_then(|c| c.get("a")).map(Piece::from_json).unwrap_or_default();
    let [x, y] = pt_at(&travel_of(&first), 0.5);
    space(&g, jv::n(pc, "phi") / 2.0, x, y)
}

/// `travelOf(p)`: a line as `{ a, b }`, an arc as is.
fn travel_of(p: &Piece) -> Piece {
    p.clone()
}

/// What a roll matcher answers for a triangle: one triangle in (phi, y), or several (a tube cut at its rip).
#[derive(Clone, Debug, PartialEq)]
pub enum RollTri {
    One(Vec<P2>),
    Many(Vec<Vec<P2>>),
}

/// The matcher of sheet-unfold.js for a roll piece (`rollMatcher(pc, th, tol)`).
#[derive(Clone, Debug)]
pub struct RollMatcher {
    g: RollG,
    phi: f64,
    delta: f64,
    side: f64,
    a_drawn: bool,
    closed: bool,
    th: f64,
    tol: f64,
    sag: f64,
    faces: Vec<(f64, f64, Piece)>,
}

/// `rollMatcher(pc, th, tol)`: the matcher of sheet-unfold.js: a triangle of the built body that lies on face A →
/// `[[phi, developed y] ×3]`, else none. `pc` is the roll piece of the sheet state.
pub fn roll_matcher(pc: &Value, th: f64, tol: f64) -> RollMatcher {
    let g = RollG::from_json(pc.get("g").unwrap_or(&Value::Null));
    let phi = jv::n(pc, "phi");
    let delta = phi / jv::n(pc, "nseg");
    let a_drawn = jv::is_true(pc.get("aDrawn"));
    let faces: Vec<(f64, f64, Piece)> = jv::arr(pc.get("cuts"))
        .iter()
        .map(|c| (jv::n(c, "s0"), jv::n(c, "len"), Piece::from_json(c.get(if a_drawn { "a" } else { "b" }).unwrap_or(&Value::Null))))
        .collect();
    let x_max = js::max_of(faces.iter().flat_map(|(_, _, s)| if !s.arc { vec![s.a[0], s.b[0]] } else { vec![s.c[0] + s.r] }));
    let sag = x_max * (1.0 - js::cos(delta / 2.0))
        + js::max_of(
            std::iter::once(0.0)
                .chain(faces.iter().map(|(_, _, s)| if s.arc { s.r * (1.0 - js::cos(core::f64::consts::PI / 64.0)) } else { 0.0 })),
        );
    RollMatcher { g, phi, delta, side: jv::n(pc, "side"), a_drawn, closed: jv::is_true(pc.get("closed")), th, tol, sag, faces }
}

struct Near {
    d: f64,
    f: f64,
    idx: usize,
}

impl RollMatcher {
    fn near(&self, x: f64, y: f64) -> Option<Near> {
        let mut best: Option<Near> = None;
        for (idx, (_, _, s)) in self.faces.iter().enumerate() {
            let (f, d);
            if !s.arc {
                let vv = sub2(s.b, s.a);
                f = js::max(0.0, js::min(1.0, dot2(sub2([x, y], s.a), vv) / dot2(vv, vv)));
                d = len2(sub2([x, y], add2(s.a, mul2(vv, f))));
            } else {
                let mut w = wrap((js::atan2(y - s.c[1], x - s.c[0]) - s.a0) * sign(s.sw));
                if w > s.sw.abs() + core::f64::consts::PI {
                    w -= TAU;
                }
                f = js::max(0.0, js::min(1.0, w / s.sw.abs()));
                d = len2(sub2([x, y], pt_at(s, f)));
            }
            if best.as_ref().is_none_or(|b| d < b.d) {
                best = Some(Near { d, f, idx });
            }
        }
        best
    }

    fn coords(&self, q: V3) -> (f64, f64, f64) {
        let g = &self.g;
        let d = v::sub(q, g.o);
        let y = v::dot(d, g.a);
        let rad = v::sub(d, v::mul(g.a, y));
        let x = v::len(rad);
        let mut phi = js::atan2(v::dot(rad, g.et), v::dot(rad, g.er));
        if phi < -js::min(0.05, (TAU - self.phi) / 2.0) {
            phi += TAU;
        }
        (x, y, phi)
    }

    /// `tri(ps, n, cen)`: the three (phi, developed y) pairs of a triangle on face A, or none.
    pub fn tri(&self, ps: &[V3], n: Option<V3>, cen: V3) -> Option<RollTri> {
        let mut raw: Vec<P2> = Vec::new();
        for q in ps {
            let (x, y, phi) = self.coords(*q);
            let slack = js::min(self.delta / 2.0, (self.tol + self.sag) * 4.0 / js::max(x, 1e-6));
            if phi < -slack || phi > self.phi + slack {
                return None;
            }
            let h = self.near(x, y)?;
            if h.d > self.tol + self.sag {
                return None;
            }
            let p = js::max(0.0, js::min(self.phi, if phi.abs() * x <= 2.0 * self.tol { 0.0 } else { phi }));
            let (s0, len, _) = &self.faces[h.idx];
            raw.push([if (p - self.phi).abs() * x <= 2.0 * self.tol { self.phi } else { p }, s0 + len * h.f]);
        }
        let (x, y, phi) = self.coords(cen);
        let h = self.near(x, y)?;
        if h.d > self.tol + self.sag + 0.02 * self.th {
            return None;
        }
        if let Some(n) = n {
            let s = &self.faces[h.idx].2;
            let tan = if !s.arc { unit2(sub2(s.b, s.a)) } else { dir_at(s, h.f) };
            let nl = mul2(left2(tan), if self.a_drawn { -self.side } else { self.side });
            let out = v::add(v::mul(spin(&self.g, phi).0, nl[0]), v::mul(self.g.a, nl[1]));
            if v::dot(n, out) < js::cos(js::min(1.0, self.delta * 1.2 + 0.25)) {
                return None;
            }
        }
        Some(if self.closed { across_seam(raw) } else { RollTri::One(raw) })
    }
}

/// `acrossSeam(raw)` (MW.1523): a triangle of a closed tube that reaches over its rip is cut there: many triangles in
/// (phi, y).
pub fn across_seam(raw: Vec<P2>) -> RollTri {
    let phis: Vec<f64> = raw.iter().map(|q| q[0]).collect();
    if js::max_of(phis.iter().copied()) - js::min_of(phis.iter().copied()) <= core::f64::consts::PI {
        return RollTri::One(raw);
    }
    let tri: Vec<P2> = raw.iter().map(|[p, y]| [if *p < core::f64::consts::PI { p + TAU } else { *p }, *y]).collect();
    let clip = |keep: &dyn Fn(f64) -> bool| -> Vec<P2> {
        let mut out: Vec<P2> = Vec::new();
        for (i, a) in tri.iter().enumerate() {
            let b = tri[(i + 1) % 3];
            let ia = keep(a[0] - TAU);
            let ib = keep(b[0] - TAU);
            if ia {
                out.push(*a);
            }
            if ia != ib && a[0] != TAU && b[0] != TAU {
                out.push([TAU, a[1] + (b[1] - a[1]) * (TAU - a[0]) / (b[0] - a[0])]);
            }
        }
        out
    };
    let fan = |l: &[P2]| -> Vec<Vec<P2>> { (0..l.len().saturating_sub(2)).map(|i| vec![l[0], l[i + 1], l[i + 2]]).collect() };
    let mut many = fan(&clip(&|d| d <= 0.0));
    let second: Vec<P2> = clip(&|d| d >= 0.0).into_iter().map(|[p, y]| [p - TAU, y]).collect();
    many.extend(fan(&second));
    RollTri::Many(many)
}

/// `rollEnd(state, a, b, tol)`: a straight edge at an end of an alone or joined roll → the tangent wall there, as
/// `straightEdge` gives it, or none: `{ panel, A, B, e, u, v, len }`.
pub fn roll_end(state: &Value, a: V3, b: V3, tol: f64) -> Option<Value> {
    let p3 = |x: Option<&Value>| {
        let t = jv::arr(x);
        [0, 1, 2].map(|i| t.get(i).and_then(|y| jv::as_num(Some(y))).unwrap_or(f64::NAN))
    };
    for pc in jv::arr(state.get("pieces")) {
        if jv::s(pc, "k") != "roll" {
            continue;
        }
        for w in jv::arr(pc.get("ends")) {
            let (p0, p1, wv) = (p3(w.get("p0")), p3(w.get("p1")), p3(w.get("v")));
            let d = v::sub(p1, p0);
            let l = v::len(d);
            let e = v::mul(d, 1.0 / l);
            for (h, vv) in [(0.0, wv), (jv::n(state, "t"), v::mul(wv, -1.0))] {
                let on = |q: V3| {
                    let s = v::dot(v::sub(q, p0), e);
                    let off = v::sub(v::sub(q, v::add(p0, v::mul(e, s))), v::mul(wv, -h));
                    s >= -tol && s <= l + tol && v::len(off) <= tol
                };
                if !on(a) || !on(b) {
                    continue;
                }
                let s1 = v::dot(v::sub(a, p0), e);
                let s2 = v::dot(v::sub(b, p0), e);
                let (from, to_pt) = if s1 <= s2 { (a, b) } else { (b, a) };
                return Some(jv::obj(vec![
                    ("panel", w.get("panel").cloned().unwrap_or(Value::Null)),
                    ("A", jv::pt3(from)),
                    ("B", jv::pt3(to_pt)),
                    ("e", jv::pt3(e)),
                    ("u", w.get("u").cloned().unwrap_or(Value::Null)),
                    ("v", jv::pt3(vv)),
                    ("len", jv::num((s2 - s1).abs())),
                ]));
            }
        }
    }
    None
}
