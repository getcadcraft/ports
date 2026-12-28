//! sheet-rebend.js — 0.15 MW.896 (DOM-free): give one bend of a thin solid a new inside radius, in the solid itself.
//!
//! A bend is two flat walls F and H of thickness `th` that turn through the angle `theta` about an axis `e`. Seen along
//! `e` it is a corner: the outer sharp corner Co and the inner one Ci (Ci = Co + th/(1 + cos theta) toward the metal).
//! A bend of inside radius r is that corner with the inner wedge filled and the outer wedge (arc of radius r + th about
//! the same centre) cut away; the tangent lines lie (r + th)·tan(theta/2) along each wall from Co. Going from r0 to r1
//! is four prism tools over the bend's extent: add the outer wedge of r0 + th (only when r0 > 0), cut the inner wedge of
//! r0 (same), add the inner wedge of r1, cut the outer wedge of r1 + th.

use crate::i18n::{F, t};
use crate::js;
use crate::jv;
use crate::kernel::{self, Ctx, H, Tool};
use crate::vec::{self as v, V3};
use cc_manifold::{CrossSection, FillRule};
use serde_json::Value;
use std::collections::HashMap;

/// `DEG`.
pub const DEG: f64 = core::f64::consts::PI / 180.0;
/// `BEND_MIN`: 5 degrees, radians.
pub const BEND_MIN: f64 = 5.0 * DEG;
/// `BEND_MAX`: 175 degrees, radians.
pub const BEND_MAX: f64 = 175.0 * DEG;

/// `reachOf(th, theta, r)`: how far along a wall, from the outer corner, a bend of inside radius r puts its tangent line.
pub fn reach_of(th: f64, theta: f64, r: f64) -> f64 {
    (r + th) * js::tan(theta / 2.0)
}
/// `maxRadius(th, theta, X)`: the largest inside radius whose tangent line still lies within X of the outer corner.
pub fn max_radius(th: f64, theta: f64, x: f64) -> f64 {
    x / js::tan(theta / 2.0) - th
}
/// `wedgeArea(R, theta)`: the area between the corner and the arc of radius R for a bend of angle theta.
pub fn wedge_area(r: f64, theta: f64) -> f64 {
    r * r * (js::tan(theta / 2.0) - theta / 2.0)
}

/// The bend as `frameOf` reads it: `C` the corner on the face `fi` side, `nF`/`nH` unit outward normals at the two faces,
/// `dF`/`dH` unit along each wall away from the corner, `e` the axis, `th`, `theta`, `aInner`.
#[derive(Clone, Copy, Debug)]
pub struct BendD {
    pub c: V3,
    pub nf: V3,
    pub nh: V3,
    pub df: V3,
    pub dh: V3,
    pub e: V3,
    pub th: f64,
    pub theta: f64,
    pub a_inner: bool,
}

/// What `frameOf` returns: the two corners and the normals that point into the air at the inner and outer planes.
#[derive(Clone, Copy, Debug)]
pub struct RebendFrame {
    pub ci: V3,
    pub co: V3,
    pub naf: V3,
    pub nah: V3,
    pub nof: V3,
    pub noh: V3,
    pub c: f64,
}

/// `frameOf(d)`.
pub fn frame_of(d: &BendD) -> RebendFrame {
    let c = v::dot(d.nf, d.nh);
    let k = d.th / (1.0 + c);
    let cb = v::sub(d.c, v::mul(v::add(d.nf, d.nh), k));
    let (inner, outer) = if d.a_inner { (d.c, cb) } else { (cb, d.c) };
    let s = if d.a_inner { 1.0 } else { -1.0 };
    RebendFrame { ci: inner, co: outer, naf: v::mul(d.nf, s), nah: v::mul(d.nh, s), nof: v::mul(d.nf, -s), noh: v::mul(d.nh, -s), c }
}

/// `wallReach(fr, verts, dir)`: the wall reach of a wall from Co: its farthest vertex along `dir`.
pub fn wall_reach(fr: &RebendFrame, verts: &[V3], dir: V3) -> f64 {
    js::max_of(verts.iter().map(|p| v::dot(v::sub(*p, fr.co), dir)))
}

/// A refusal's words key and its fill.
#[derive(Clone, Debug)]
pub struct Refusal {
    pub key: &'static str,
    pub p: Vec<(&'static str, F)>,
}

/// `refusal(d, fr, r1, names, XF, XH)`: why a bend cannot be given the radius r1, or none. `names` = the two wall names.
pub fn refusal(d: &BendD, fr: &RebendFrame, r1: f64, names: (&str, &str), xf: f64, xh: f64) -> Option<Refusal> {
    if !(d.theta >= BEND_MIN && d.theta <= BEND_MAX) {
        return Some(Refusal { key: "sheet.rebend.err.angle", p: vec![("a", F::N(js::fixed_num(d.theta / DEG, 2)))] });
    }
    let x = reach_of(d.th, d.theta, r1);
    let tol = 1e-6 * js::max(1.0, x);
    for (big_x, wall) in [(xf, names.0), (xh, names.1)] {
        if x > big_x + tol {
            return Some(Refusal {
                key: "sheet.rebend.err.reach",
                p: vec![
                    ("wall", F::S(wall.to_string())),
                    ("r", F::N(js::fixed_num(js::max(0.0, max_radius(d.th, d.theta, big_x)), 4))),
                    ("x", F::N(js::fixed_num(r1, 4))),
                ],
            });
        }
    }
    None
}

fn area2(p: &[[f64; 2]]) -> f64 {
    let mut a = 0.0;
    for i in 0..p.len() {
        let q = p[(i + 1) % p.len()];
        a += p[i][0] * q[1] - q[0] * p[i][1];
    }
    a / 2.0
}
fn ccw(mut p: Vec<[f64; 2]>) -> Vec<[f64; 2]> {
    if area2(&p) < 0.0 {
        p.reverse();
    }
    p
}

/// `prism(ctx, d, pts, s0, s1)`: the 3D polygon `pts` (all in the plane square to `e`) extruded along `e` from absolute
/// position `s0` to `s1` (positions: dot(p, e)).
fn prism(ctx: &mut Ctx, d: &BendD, pts: &[V3], s0: f64, s1: f64) -> H {
    let x = d.df;
    let y = v::cross(d.e, d.df);
    let z = v::cross(x, y);
    let a = d.c;
    let a0 = v::dot(a, d.e);
    let poly = ccw(pts
        .iter()
        .map(|p| {
            let q = v::sub(*p, a);
            [v::dot(q, x), v::dot(q, y)]
        })
        .collect());
    let cs = CrossSection::new(&[poly], FillRule::Positive);
    let same = v::dot(z, d.e) > 0.0;
    let lo = s0 - a0;
    let hi = s1 - a0;
    let origin = v::add(a, v::mul(d.e, if same { lo } else { hi }));
    let straight = ctx.t(kernel::cs_extrude(&cs, hi - lo, 0, 0.0, [1.0, 1.0]));
    ctx.t(kernel::xf(&straight, &v::basis_matrix(x, y, z, origin)))
}

fn arc_points(cc: V3, r: f64, na: V3, nb: V3, theta: f64, n: usize, sg: f64) -> Vec<V3> {
    let sn = js::sin(theta);
    (0..=n)
        .map(|i| {
            let s = js::f(i) / js::f(n);
            v::add(cc, v::mul(v::add(v::mul(na, js::sin((1.0 - s) * theta)), v::mul(nb, js::sin(s * theta))), sg * r / sn))
        })
        .collect()
}

/// The names `rebendTools` gives its planes and round faces (`None` leaves a plane unnamed).
#[derive(Clone, Debug, Default)]
pub struct RebendNames {
    pub fin: Option<String>,
    pub fout: Option<String>,
    pub hin: Option<String>,
    pub hout: Option<String>,
    pub cap_lo: Option<String>,
    pub cap_hi: Option<String>,
    pub arc_in: String,
    pub arc_out: String,
}

/// `rebendTools(ctx, d, fr, r0, r1, nm, ext, res)`: the tools that turn the bend from r0 into r1 (r0 = 0: a sharp
/// corner), in the order to apply. `ext = [s0, s1]` is the bend's extent along `e` (positions); `res` the resolution (64).
#[allow(clippy::too_many_arguments)]
pub fn rebend_tools(ctx: &mut Ctx, d: &BendD, fr: &RebendFrame, r0: f64, r1: f64, nm: &RebendNames, ext: [f64; 2], res: f64) -> Vec<Tool> {
    let th = d.th;
    let theta = d.theta;
    let h = 1e-3 * js::max(1.0, th);
    let lap = 0.25 * th;
    let n = js::max(6.0, (theta / (2.0 * core::f64::consts::PI) * js::max(8.0, res)).ceil());
    let n = js::usize_of(js::i64_of(n));
    let RebendFrame { ci, co, naf, nah, nof, noh, c } = *fr;
    let k = 1.0 / (1.0 + c);
    let mut tools: Vec<Tool> = Vec::new();
    let center = |r: f64| v::add(ci, v::mul(v::add(naf, nah), r * k));
    let inner_pts = |r: f64| {
        let cc = center(r);
        let tl = r * js::tan(theta / 2.0);
        (v::add(ci, v::mul(d.df, tl)), v::add(ci, v::mul(d.dh, tl)), arc_points(cc, r, naf, nah, theta, n, -1.0), cc)
    };
    let outer_pts = |big_r: f64, rr: f64| {
        let cc = center(big_r - th);
        let tl = big_r * js::tan(theta / 2.0);
        (v::add(co, v::mul(d.df, tl)), v::add(co, v::mul(d.dh, tl)), arc_points(cc, rr, nof, noh, theta, n, 1.0), cc)
    };
    let mut planes: Vec<Value> = Vec::new();
    if let Some(s) = &nm.fin {
        planes.push(kernel::surf_plane(s, naf, ci));
    }
    if let Some(s) = &nm.hin {
        planes.push(kernel::surf_plane(s, nah, ci));
    }
    if let Some(s) = &nm.fout {
        planes.push(kernel::surf_plane(s, nof, co));
    }
    if let Some(s) = &nm.hout {
        planes.push(kernel::surf_plane(s, noh, co));
    }
    if let Some(s) = &nm.cap_lo {
        planes.push(kernel::surf_plane(s, d.e, v::add(d.c, v::mul(d.e, ext[0] - v::dot(d.c, d.e)))));
    }
    if let Some(s) = &nm.cap_hi {
        planes.push(kernel::surf_plane(s, d.e, v::add(d.c, v::mul(d.e, ext[1] - v::dot(d.c, d.e)))));
    }
    let mut push = |ctx: &mut Ctx, pts: Vec<V3>, op: &str, extra: Vec<Value>| {
        let m = prism(ctx, d, &pts, ext[0], ext[1]);
        let mut surfs = planes.clone();
        surfs.extend(extra);
        tools.push(Tool { m, op: op.to_string(), surfs: Some(Value::Array(surfs)) });
    };
    if r0 > 1e-9 {
        let big_r0 = r0 + th;
        let (t1, t2, arc, _) = outer_pts(big_r0, big_r0 - lap);
        let mut pts = vec![co, t1];
        pts.extend(arc);
        pts.push(t2);
        push(ctx, pts, "add", vec![]);
        let (t1, t2, _, _) = inner_pts(r0);
        let both = v::add(naf, nah);
        push(ctx, vec![v::add(ci, v::mul(both, h)), v::add(t1, v::mul(naf, h)), t1, t2, v::add(t2, v::mul(nah, h))], "cut", vec![]);
    }
    let (t1, t2, arc, cc) = inner_pts(r1);
    let both = v::add(naf, nah);
    let mut pts = vec![v::sub(ci, v::mul(both, h)), v::sub(t1, v::mul(naf, h)), t1];
    pts.extend(arc);
    pts.push(t2);
    pts.push(v::sub(t2, v::mul(nah, h)));
    push(ctx, pts, "add", vec![kernel::surf_cylinder(&nm.arc_in, cc, d.e, r1)]);
    let big_r1 = r1 + th;
    let (t1, t2, arc, cc) = outer_pts(big_r1, big_r1);
    let both = v::add(nof, noh);
    let mut pts = vec![v::add(co, v::mul(both, h)), v::add(t1, v::mul(nof, h)), t1];
    pts.extend(arc);
    pts.push(t2);
    pts.push(v::add(t2, v::mul(noh, h)));
    push(ctx, pts, "cut", vec![kernel::surf_cylinder(&nm.arc_out, cc, d.e, big_r1)]);
    tools
}

/// `applyTools(ctx, tools, fid)`: apply the tools to the body (each made an original with its surfaces, so its faces
/// are named). `origin` is the rebuild's id → feature map. False when a step fails or leaves nothing.
pub fn apply_tools(ctx: &mut Ctx, origin: &mut HashMap<i32, String>, tools: &[Tool], fid: &str) -> bool {
    for tl in tools {
        let m = ctx.t(tl.m.as_original());
        let oid = m.original_id();
        if let Some(s) = &tl.surfs {
            ctx.tool_surfs.insert(oid, s.clone());
        }
        origin.insert(oid, fid.to_string());
        let Some(body) = ctx.body.clone() else { return false };
        let next = ctx.t(if tl.op == "add" { body.add(&m) } else { body.subtract(&m) });
        if next.status() != cc_manifold::Status::NoError || next.is_empty() {
            return false;
        }
        ctx.body = Some(next);
    }
    true
}

/// `zoneIsClean(ctx, d, fr, r0, Xz, ext)`: is the metal near the bend what a bend of radius r0 should hold (no hole,
/// cut-out or other bend within the reach `Xz` of the corner)? Compared as volume over the bend's extent.
pub fn zone_is_clean(ctx: &mut Ctx, d: &BendD, fr: &RebendFrame, r0: f64, xz: f64, ext: [f64; 2]) -> bool {
    let (co, nof, noh, th, ci) = (fr.co, fr.nof, fr.noh, d.th, fr.ci);
    let p1 = v::add(co, v::mul(d.df, xz));
    let p2 = v::sub(p1, v::mul(nof, th));
    let p5 = v::add(co, v::mul(d.dh, xz));
    let p4 = v::sub(p5, v::mul(noh, th));
    let tl = r0 * js::tan(d.theta / 2.0);
    let pts: Vec<V3> = if r0 > 1e-9 {
        vec![co, p1, p2, v::add(ci, v::mul(d.df, tl)), v::add(ci, v::mul(d.dh, tl)), p4, p5]
    } else {
        vec![co, p1, p2, ci, p4, p5]
    };
    let x = d.df;
    let y = v::cross(d.e, d.df);
    let flat: Vec<[f64; 2]> = [co, p1, p2, ci, p4, p5]
        .iter()
        .map(|p| {
            let q = v::sub(*p, co);
            [v::dot(q, x), v::dot(q, y)]
        })
        .collect();
    let mut a = area2(&flat).abs();
    if r0 > 1e-9 {
        a += wedge_area(r0, d.theta) - wedge_area(r0 + th, d.theta);
    }
    let width = ext[1] - ext[0];
    let zone = prism(ctx, d, &pts, ext[0], ext[1]);
    let Some(body) = ctx.body.clone() else { return false };
    let got = ctx.t(body.intersect(&zone)).volume();
    (got - a * width).abs() <= 6e-3 * a * width + 1e-9
}

/// `roundNames(fid, a, b)`: the new names of a bend's round faces, from the two wall names (sorted, so adding a bend
/// elsewhere never renames them): `(arcIn, arcOut)`.
pub fn round_names(fid: &str, a: &str, b: &str) -> (String, String) {
    let (x, y) = if js::cmp16(a, b) == core::cmp::Ordering::Greater { (b, a) } else { (a, b) };
    (format!("{fid}.rb:{x}~{y}.i"), format!("{fid}.rb:{x}~{y}.o"))
}

/// `sayRefusal(r)`: the refusal in words.
pub fn say_refusal(r: &Refusal) -> String {
    t(r.key, &r.p)
}
