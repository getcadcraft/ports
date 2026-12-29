//! pulley-mesh.js (0.17.0): the Printed hardware pulley's solid, in the hardware feature's own frame (z up from the plane, the axis on the plane's
//! point). One turned section (or the toothed outline pushed along the axis) for the wheel with its groove, discs for the thrust collars and the hub,
//! then the bore (or the bearing pocket from the top with its stop lip) and the set screw cut out; a belt drive adds the second wheel and the belt.
//! Sizes are checked before (`pulley::pulley_problem`). `tap(name)` is `screws[name].tap`.

use crate::gear_math::spline_star;
use crate::js;
use crate::jv;
use crate::pulley::{Groove, drive_facts, mate_pulley, pulley_geometry, pulley_turn_of, tooth_groove};
use cc_manifold::{CrossSection, FillRule, Manifold, OpType};
use serde_json::{Value, json};

type P2 = [f64; 2];
const PI: f64 = std::f64::consts::PI;

fn n(v: &Value, k: &str) -> f64 {
    jv::n(v, k)
}
fn hyp(a: f64, b: f64) -> f64 {
    js::hypot2(a, b)
}
fn poly(loops: Vec<Vec<P2>>) -> CrossSection {
    CrossSection::new(&loops, FillRule::Positive)
}
fn circle(r: f64, res: usize) -> Vec<P2> {
    (0..res).map(|i| [r * js::cos(2.0 * PI * i as f64 / res as f64), r * js::sin(2.0 * PI * i as f64 / res as f64)]).collect()
}
fn up(cs: &CrossSection, h: f64, z: f64) -> Manifold {
    Manifold::extrude(&cs.to_polygons(), h, 0, 0.0, [1.0, 1.0]).translate([0.0, 0.0, z])
}
fn dedupe(pts: Vec<P2>) -> Vec<P2> {
    let mut out: Vec<P2> = Vec::new();
    for p in pts {
        if out.last().is_none_or(|l| hyp(p[0] - l[0], p[1] - l[1]) > 1e-9) {
            out.push(p);
        }
    }
    out
}
fn with(f: &Value, k: &str, v: Value) -> Value {
    let mut o = f.clone();
    jv::set(&mut o, k, v);
    o
}

/// `grooveSide(f, T, res)`: the groove's +u side from the middle of its floor out to the rim, as `[u, v]` points; arcs follow `res` per full turn.
pub fn groove_side(f: &Value, t: &Groove, res: f64) -> Vec<P2> {
    let mut side: Vec<P2> = vec![[0.0, t.floor]];
    let form = jv::s(f, "toothForm");
    if form == "curved" {
        if let Some(c) = &t.chain {
            for a in &c.arcs {
                let sweep = js::abs(a.a1 - a.a0);
                let cnt = js::max(4.0, (res * sweep / (2.0 * PI)).ceil()) as usize;
                for i in 1..=cnt {
                    let ang = a.a0 + (a.a1 - a.a0) * i as f64 / cnt as f64;
                    side.push([a.cx + a.r * js::cos(ang), a.cy + a.r * js::sin(ang)]);
                }
            }
        }
        let l = side.len() - 1;
        side[l] = [t.u, t.v];
        return side;
    }
    if form == "flat" {
        side.push([n(f, "grooveBottomW") / 2.0 + n(f, "toothFit"), t.floor]);
        side.push([t.u, t.v]);
    } else {
        let top = if t.u < t.r - 1e-12 || t.v < t.cv { js::asin(js::max(-1.0, js::min(1.0, (t.v - t.cv) / t.r))) } else { 0.0 };
        let sweep = top + PI / 2.0;
        let cnt = js::max(4.0, (res * sweep / (2.0 * PI)).ceil()) as usize;
        for i in 1..=cnt {
            let a = -PI / 2.0 + sweep * i as f64 / cnt as f64;
            side.push([t.r * js::cos(a), t.cv + t.r * js::sin(a)]);
        }
        if t.v > t.cv + 1e-9 {
            side.push([t.u, t.v]);
        }
    }
    side
}

/// `pulleyOutline(f, res = 64)`: the toothed wheel's outline (counter-clockwise, about the axis).
pub fn pulley_outline(f: &Value, res: f64) -> Vec<P2> {
    let t = tooth_groove(f);
    let r = n(&t_geom_r(f), "R");
    let teeth = n(f, "beltTeeth");
    let side = groove_side(f, &t, res);
    let mut groove: Vec<P2> = side[1..].iter().rev().map(|[u, v]| [-u, *v]).collect();
    groove.extend(&side);
    let land = 2.0 * PI / teeth - 2.0 * t.beta;
    let m = 2.0 * js::max(2.0, (res * land / (4.0 * PI)).ceil());
    let mut pts: Vec<P2> = Vec::new();
    let mut k = 0.0;
    while k < teeth && k < 1e6 {
        let th = 2.0 * PI * k / teeth;
        let (c, s) = (js::cos(th), js::sin(th));
        for [u, v] in &groove {
            pts.push([v * c - u * s, v * s + u * c]);
        }
        let mut i = 1.0;
        while i < m {
            let a = th + t.beta + land * i / m;
            pts.push([r * js::cos(a), r * js::sin(a)]);
            i += 1.0;
        }
        k += 1.0;
    }
    dedupe(pts)
}
fn t_geom_r(f: &Value) -> Value {
    pulley_geometry(f, &|_| None)
}

/// `pulleySection(f, res = 64)`: the wheel's half section as `[radius, height]` points, the groove in its rim.
pub fn pulley_section(f: &Value, res: f64) -> Vec<P2> {
    let g = t_geom_r(f);
    let (r, zc) = (n(&g, "R"), n(&g, "zc"));
    let mut pts: Vec<P2> = vec![[0.0, n(&g, "z0")], [r, n(&g, "z0")]];
    if jv::s(f, "groove") == "round" {
        let rr = n(f, "ropeD") / 2.0;
        let rc = n(&g, "bottomR") + rr;
        let cnt = 2.0 * js::max(16.0, js::round(res / 4.0));
        pts.push([r, zc - rr]);
        let mut i = 0.0;
        while i <= cnt {
            let a = -PI / 2.0 - PI * i / cnt;
            pts.push([rc + rr * js::cos(a), zc + rr * js::sin(a)]);
            i += 1.0;
        }
        pts.push([r, zc + rr]);
    } else {
        let (bottom_r, bw) = (n(&g, "bottomR"), js::max(0.0, n(&g, "botW")));
        pts.push([r, zc - n(f, "vTop") / 2.0]);
        pts.push([bottom_r, zc - bw / 2.0]);
        pts.push([bottom_r, zc + bw / 2.0]);
        pts.push([r, zc + n(f, "vTop") / 2.0]);
    }
    pts.push([r, n(&g, "zTop")]);
    pts.push([0.0, n(&g, "zTop")]);
    dedupe(pts)
}

/// One segment of the belt's loop.
#[derive(Clone, Copy, Debug)]
pub struct Seg {
    pub arc: bool,
    pub c: P2,
    pub r: f64,
    pub a0: f64,
    pub sweep: f64,
    pub len: f64,
    pub a: f64,
    pub from: P2,
    pub s0: f64,
}
/// `beltPath(r1, r2, C)`'s answer.
#[derive(Clone, Debug)]
pub struct BeltPath {
    pub segs: [Seg; 4],
    pub total: f64,
    pub th1: f64,
    pub thb: f64,
    pub al: f64,
    pub s: f64,
}
impl BeltPath {
    /// `at(s)`: `[x, y, tx, ty, nx, ny, kind (0 first arc, 1 second arc, 2 straight), angle (NaN on a straight)]`.
    pub fn at(&self, s: f64) -> [f64; 8] {
        let s = ((s % self.total) + self.total) % self.total;
        let idx = self.segs.iter().position(|g| s < g.s0 + g.len + 1e-12).unwrap_or(3);
        let q = &self.segs[idx];
        let d = s - q.s0;
        if q.arc {
            let th = q.a0 + d / q.r;
            let (c, sn) = (js::cos(th), js::sin(th));
            return [q.c[0] + q.r * c, q.c[1] + q.r * sn, -sn, c, c, sn, if idx == 0 { 0.0 } else { 1.0 }, th];
        }
        let tx = js::cos(q.a + PI / 2.0);
        let ty = js::sin(q.a + PI / 2.0);
        [q.from[0] + d * tx, q.from[1] + d * ty, tx, ty, ty, -tx, 2.0, f64::NAN]
    }
}
/// `beltPath(r1, r2, C)`: the belt round two toothed pulleys (the first on the axis, the second `C` along +x), counter-clockwise.
pub fn belt_path(r1: f64, r2: f64, c: f64) -> BeltPath {
    let dr = r2 - r1;
    let al = js::asin(dr / c);
    let s = js::sqrt(c * c - dr * dr);
    let th1 = PI / 2.0 + al;
    let thb = -PI / 2.0 - al;
    let (a1, a2) = (r1 * (PI - 2.0 * al), r2 * (PI + 2.0 * al));
    let pt = |k: u8, th: f64| if k == 0 { [r1 * js::cos(th), r1 * js::sin(th)] } else { [c + r2 * js::cos(th), r2 * js::sin(th)] };
    let blank = Seg { arc: false, c: [0.0, 0.0], r: 0.0, a0: 0.0, sweep: 0.0, len: 0.0, a: 0.0, from: [0.0, 0.0], s0: 0.0 };
    let mut segs = [
        Seg { arc: true, c: [0.0, 0.0], r: r1, a0: th1, sweep: PI - 2.0 * al, len: a1, ..blank },
        Seg { len: s, a: thb, from: pt(0, thb + 2.0 * PI), ..blank },
        Seg { arc: true, c: [c, 0.0], r: r2, a0: thb, sweep: PI + 2.0 * al, len: a2, ..blank },
        Seg { len: s, a: th1, from: pt(1, th1), ..blank },
    ];
    let total = segs.iter().fold(0.0, |a, q| a + q.len);
    let mut acc = 0.0;
    for q in &mut segs {
        q.s0 = acc;
        acc += q.len;
    }
    BeltPath { segs, total, th1, thb, al, s }
}

fn pulley_one(f: &Value, res: usize, e: f64, tap: &dyn Fn(&str) -> Option<f64>) -> Manifold {
    let g = pulley_geometry(f, tap);
    let cyl = |r: f64, h: f64, z: f64| up(&poly(vec![circle(r, res)]), h, z);
    let teeth = jv::s(f, "groove") == "teeth";
    let collar = jv::s(f, "collar");
    let low_e = if teeth && collar == "both" { e } else { 0.0 };
    let top_e = if teeth && collar != "none" { e } else { 0.0 };
    let join_e = if teeth { 0.0 } else { e };
    let (z0, z_top) = (n(&g, "z0"), n(&g, "zTop"));
    let mut list: Vec<Manifold> = Vec::new();
    list.push(if teeth {
        up(&poly(vec![pulley_outline(f, res as f64)]), n(f, "width") + low_e + top_e, z0 - low_e)
    } else {
        Manifold::revolve(&poly(vec![pulley_section(f, res as f64)]).to_polygons(), res as i32, 360.0)
    });
    if collar == "both" {
        list.push(cyl(n(f, "collarD") / 2.0, n(f, "collarH") + join_e, 0.0));
    }
    if collar != "none" {
        list.push(cyl(n(f, "collarD") / 2.0, n(f, "collarH") + join_e, z_top - join_e));
    }
    if n(&g, "hub") > 0.0 {
        list.push(cyl(n(f, "hubOd") / 2.0, n(&g, "hub") + e, z_top - e));
    }
    let mut cutters: Vec<Manifold> = Vec::new();
    if jv::s(f, "centre") == "bearing" {
        cutters.push(cyl(n(&g, "seatR"), n(f, "seatW") + e, n(&g, "height") - n(f, "seatW")));
        cutters.push(cyl(n(&g, "lipHoleR"), n(&g, "height") + 2.0 * e, -e));
    } else {
        let h = n(&g, "height") + 2.0 * e;
        let b_r = n(&g, "bR");
        let turn = pulley_turn_of(f);
        let turned = |m: Manifold| if jv::truthy(Some(&json!(turn))) { m.rotate(0.0, 0.0, turn) } else { m };
        match jv::s(f, "shaft") {
            "round" => cutters.push(cyl(b_r, h, -e)),
            "spline" => {
                let star = spline_star(
                    &json!({"bore": f.get("bore"), "boreClear": f.get("clearance"), "splines": f.get("splines"), "splineRoot": f.get("splineRoot"), "boreTurn": turn}),
                );
                cutters.push(up(&poly(vec![star.iter().map(|q| [q[0], q[1]]).collect()]), h, -e));
            }
            "hex" => {
                let hex: Vec<P2> = (0..6)
                    .map(|k| [b_r * js::cos(PI / 6.0 + k as f64 * PI / 3.0), b_r * js::sin(PI / 6.0 + k as f64 * PI / 3.0)])
                    .collect();
                cutters.push(turned(up(&poly(vec![hex]), h, -e)));
            }
            _ => {
                let half = CrossSection::square([2.0 * b_r + 2.0, 2.0 * b_r + 2.0], true)
                    .translate([-n(f, "bore") / 2.0 + n(f, "flat") - (b_r + 1.0), 0.0]);
                cutters.push(turned(up(&poly(vec![circle(b_r, res)]).intersect(&half), h, -e)));
            }
        }
        if jv::s(f, "setScrew") != "none" {
            let screw = Manifold::extrude(
                &poly(vec![circle(n(&g, "setD") / 2.0, res)]).to_polygons(),
                n(f, "hubOd") / 2.0 + 1.0,
                0,
                0.0,
                [1.0, 1.0],
            )
            .rotate(0.0, 90.0, 0.0);
            cutters.push(turned(screw).translate([0.0, 0.0, z_top + n(f, "setH")]));
        }
    }
    let wheel = if list.len() == 1 { list.remove(0) } else { Manifold::union(&list) };
    let cut = if cutters.len() == 1 { cutters.remove(0) } else { Manifold::union(&cutters) };
    wheel.subtract(&cut)
}

fn drive_solid(f: &Value, first: Manifold, res: usize, e: f64, tap: &dyn Fn(&str) -> Option<f64>) -> Manifold {
    let fa = drive_facts(f);
    let g = pulley_geometry(f, tap);
    let c = n(&fa, "centre");
    let p = n(f, "beltPitch");
    let (teeth, mate_teeth) = (n(f, "beltTeeth"), n(f, "mateTeeth"));
    let r1 = teeth * p / (2.0 * PI);
    let r2 = mate_teeth * p / (2.0 * PI);
    let path = belt_path(r1, r2, c);
    let b = n(f, "beltT");
    let th0 = path.th1;
    let m0 = (th0 * teeth / (2.0 * PI) - 1e-9).ceil();
    let s0 = r1 * (2.0 * PI * m0 / teeth - th0);
    let toothed = jv::is_true(fa.get("toothed"));
    let mut psi = 0.0;
    if toothed {
        let s2 = path.segs[2].s0;
        let k = ((s2 - s0) / p + 1e-6).ceil();
        let q = path.at(s0 + k * p);
        let th = q[7];
        let step = 2.0 * PI / mate_teeth;
        psi = th - step * (th / step).floor();
    }
    let second = pulley_one(&mate_pulley(f), res, e, tap).rotate(0.0, 0.0, psi * 180.0 / PI).translate([c, 0.0, 0.0]);
    let loop_of = |off: f64| -> Vec<P2> {
        let mut pts = Vec::new();
        for q in &path.segs {
            if q.arc {
                let cnt = js::max(4.0, (res as f64 * q.sweep / (2.0 * PI)).ceil()) as usize;
                for i in 0..=cnt {
                    let a = q.a0 + q.sweep * i as f64 / cnt as f64;
                    pts.push([q.c[0] + (q.r + off) * js::cos(a), q.c[1] + (q.r + off) * js::sin(a)]);
                }
            }
        }
        pts
    };
    let band = poly(vec![loop_of(b)]).subtract(&poly(vec![loop_of(0.0)]));
    let mut parts = vec![band];
    if toothed {
        let f0 = with(f, "toothFit", json!(0));
        let t0 = tooth_groove(&f0);
        let side = groove_side(&f0, &t0, res as f64);
        let last = side[side.len() - 1];
        let top = r1 + 0.3 * b;
        let mut tooth: Vec<P2> = side[1..].iter().rev().map(|[u, v]| [-u, v - r1]).collect();
        tooth.extend(side.iter().map(|[u, v]| [*u, v - r1]));
        tooth.push([last[0], top - r1]);
        tooth.push([-last[0], top - r1]);
        let mut polys: Vec<Vec<P2>> = Vec::new();
        let cnt = n(&fa, "n");
        let mut k = 0.0;
        while k < cnt && k < 1e6 {
            let q = path.at(s0 + k * p);
            let mut o: Vec<P2> = tooth.iter().map(|[u, w]| [q[0] + u * q[2] + w * q[4], q[1] + u * q[3] + w * q[5]]).collect();
            let area = (0..o.len()).fold(0.0, |a, i| a + (o[i][0] * o[(i + 1) % o.len()][1] - o[(i + 1) % o.len()][0] * o[i][1]));
            if area < 0.0 {
                o.reverse();
            }
            polys.push(o);
            k += 1.0;
        }
        parts.push(poly(polys));
    }
    let cs = if parts.len() == 1 { parts.remove(0) } else { CrossSection::batch_boolean(&parts, OpType::Add) };
    let belt = up(&cs, n(f, "width") - 2.0 * n(f, "toothFit"), n(&g, "z0") + n(f, "toothFit"));
    Manifold::union(&[first, second, belt])
}

/// `pulleySolid(f, { M, T, res, E, ..., screws })`: `res` = the Curves setting, `e` = the overshoot of a cutter, `tap(name)` = `screws[name].tap`.
pub fn pulley_solid(f: &Value, res: usize, e: f64, tap: &dyn Fn(&str) -> Option<f64>) -> Manifold {
    let first = pulley_one(f, res, e, tap);
    if !(jv::is_true(f.get("drive")) && jv::s(f, "groove") == "teeth") {
        return first;
    }
    drive_solid(f, first, res, e, tap)
}
