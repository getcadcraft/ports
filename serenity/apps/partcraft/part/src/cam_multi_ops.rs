//! cam-multiaxis.js (0.17.0): the operations `opFive` (5-axis finishing: parallel passes with a ball end mill that leans as it
//! goes) and `opRotary` (4th-axis finishing: the part turns about the work X axis). Their moves carry the tool direction `a`.

use crate::cam_ctx::{Ctx, OpFn};
use crate::cam_dropper::{DropOpts, Dropper};
use crate::cam_finish::{CutDropper, cut_line};
use crate::cam_paths::Path;
use crate::cam_rotary_drop::RadialDropper;
use crate::i18n::{F, t};
use crate::js;
use crate::jv;
use serde_json::Value;
use std::cell::RefCell;

type R = Result<(), String>;
type V3 = [f64; 3];
const DEG: f64 = std::f64::consts::PI / 180.0;
const EZ: V3 = [0.0, 0.0, 1.0];

fn pn(v: &Value, k: &str) -> f64 {
    jv::n(v, k)
}
fn opt(p: &Value, k: &str) -> Option<f64> {
    match p.get(k) {
        Some(x) if !x.is_null() => jv::as_num(Some(x)),
        _ => None,
    }
}
fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn norm(v: V3) -> V3 {
    let l = js::hypot3(v[0], v[1], v[2]);
    let l = if l == 0.0 { 1.0 } else { l };
    [v[0] / l, v[1] / l, v[2] / l]
}
fn angle(a: V3, b: V3) -> f64 {
    js::acos(js::max(-1.0, js::min(1.0, dot(a, b))))
}
/// The unit vector a fraction f of the way from a to b round the great circle.
fn slerp(a: V3, b: V3, f: f64) -> V3 {
    let th = angle(a, b);
    if th < 1e-9 {
        return a;
    }
    let s = js::sin(th);
    let (w0, w1) = (js::sin((1.0 - f) * th) / s, js::sin(f * th) / s);
    norm([a[0] * w0 + b[0] * w1, a[1] * w0 + b[1] * w1, a[2] * w0 + b[2] * w1])
}
fn push(pa: &mut Path, k: &str, tip: V3, a: V3, f: Option<f64>) {
    let mut m = jv::obj(vec![("k", k.into()), ("p", jv::pt3(tip)), ("a", jv::pt3(a))]);
    if let Some(f) = f {
        jv::set(&mut m, "f", jv::num(f));
    }
    pa.moves.push(m);
    pa.pos = Some(tip);
}

#[derive(Clone)]
struct Pt {
    c: V3,
    a: V3,
    f: V3,
}

/// `opFive(op, ctx, P)`.
pub fn op_five(op: &Value, ctx: &mut Ctx, pa: &mut Path) -> R {
    let model = ctx.model.clone();
    let tool = ctx.tool.clone();
    let sp = ctx.sp.clone();
    let p = op["params"].clone();
    let td = pn(&tool, "d");
    let r = td / 2.0;
    if jv::s(&tool, "kind") != "ball" {
        return Err(t("mfg.five.tool", &[]));
    }
    let st = model.stock.max[2];
    let clearance = st + pn(&p, "clearance");
    let retract = js::min(clearance, st + pn(&p, "retract"));
    let floor = match p.get("bottom") {
        Some(Value::Null) | None => f64::NEG_INFINITY,
        Some(_) => pn(&p, "bottom"),
    };
    let dr = Dropper::new(&model, &tool, &DropOpts { leave: pn(&p, "leave"), floor, slope: [0.0, 90.0], whole: false })?;
    let s = pn(&p, "stepover") * td;
    let th = pn(&p, "angle") * DEG;
    let u = [js::cos(th), js::sin(th)];
    let v = [-js::sin(th), js::cos(th)];
    let (bmin, bmax) = (model.box_min, model.box_max);
    let cs = [[bmin[0], bmin[1]], [bmax[0], bmin[1]], [bmax[0], bmax[1]], [bmin[0], bmax[1]]];
    let us: Vec<f64> = cs.iter().map(|c| c[0] * u[0] + c[1] * u[1]).collect();
    let vs: Vec<f64> = cs.iter().map(|c| c[0] * v[0] + c[1] * v[1]).collect();
    let fold = |a: &[f64], lo: bool| {
        a.iter().fold(if lo { f64::INFINITY } else { f64::NEG_INFINITY }, |m, x| if lo { js::min(m, *x) } else { js::max(m, *x) })
    };
    let (u0, u1, v0, v1) = (fold(&us, true), fold(&us, false), fold(&vs, true), fold(&vs, false));
    let nf = js::max(1.0, ((v1 - v0) / s - 1e-9).ceil());
    if !(nf < 5.0e6) {
        return Err("Invalid array length".to_string());
    }
    let n = nf as usize;
    let tol = pn(&p, "tolerance");
    let max_tilt = pn(&p, "maxTilt") * DEG;
    let lean = pn(&p, "lean") * DEG;
    let th_max = js::sqrt((8.0 * tol) / r);
    let shank_len = js::max(pn(&tool, "fluteLen"), 4.0 * td);
    let e = js::max(0.05, r / 10.0);
    let zc = |x: f64, y: f64| dr.tip(x, y) + r;
    let reduced = RefCell::new(0usize);
    let toward = pn(&p, "towardNormal");

    let wanted = |c: V3, f: V3| -> V3 {
        let (zx0, zx1, zy0, zy1) = (zc(c[0] - e, c[1]), zc(c[0] + e, c[1]), zc(c[0], c[1] - e), zc(c[0], c[1] + e));
        let mut nrm = EZ;
        if [zx0, zx1, zy0, zy1].iter().all(|x| x.is_finite()) {
            nrm = norm([-(zx1 - zx0) / (2.0 * e), -(zy1 - zy0) / (2.0 * e), 1.0]);
        }
        let mut a = slerp(EZ, nrm, toward);
        if lean > 0.0 {
            let d = dot(f, a);
            let ft = [f[0] - d * a[0], f[1] - d * a[1], f[2] - d * a[2]];
            if js::hypot3(ft[0], ft[1], ft[2]) > 1e-9 {
                let g = norm(ft);
                let (cl, sl) = (js::cos(lean), js::sin(lean));
                a = norm([a[0] * cl + g[0] * sl, a[1] * cl + g[1] * sl, a[2] * cl + g[2] * sl]);
            }
        }
        let tl = angle(EZ, a);
        if tl > max_tilt {
            a = slerp(EZ, a, max_tilt / tl);
        }
        a
    };
    let z_top_all = model.top + pn(&p, "leave") + r;
    let clear = |c: V3, a: V3| -> bool {
        if a[2] > 1.0 - 1e-12 {
            return true;
        }
        let mut d = r / 2.0;
        while d <= shank_len + 1e-9 {
            let q = [c[0] + a[0] * d, c[1] + a[1] * d, c[2] + a[2] * d];
            if q[2] >= z_top_all {
                break;
            }
            if zc(q[0], q[1]) > q[2] + 1e-6 {
                return false;
            }
            d += r / 2.0;
        }
        true
    };
    let settle = |c: V3, f: V3| -> V3 {
        let mut a = wanted(c, f);
        let mut k = 0;
        while k < 7 && !clear(c, a) {
            a = if k == 6 { EZ } else { slerp(EZ, a, 0.5) };
            if k == 0 {
                *reduced.borrow_mut() += 1;
            }
            k += 1;
        }
        a
    };

    let mut runs: Vec<Vec<V3>> = Vec::new();
    let mut flip = false;
    for k in 0..=n {
        let vv = v0 + ((v1 - v0) * k as f64) / nf;
        let a = [u[0] * u0 + v[0] * vv, u[1] * u0 + v[1] * vv];
        let en = [u[0] * u1 + v[0] * vv, u[1] * u1 + v[1] * vv];
        let mut pcs = cut_line(&dr, a, en, tol, js::min(r, 1.0));
        if flip {
            pcs.reverse();
            for x in pcs.iter_mut() {
                x.reverse();
            }
        }
        for x in pcs {
            if x.len() > 1 {
                runs.push(x);
            }
        }
        if jv::truthy(p.get("zigzag")) {
            flip = !flip;
        }
    }
    if runs.is_empty() {
        ctx.warn(t("mfg.finish.nothing", &[]), None);
        return Ok(());
    }
    let (mut tilt_seen, mut points, mut pieces) = (0.0_f64, 0usize, 0usize);
    for run in &runs {
        let mut cen: Vec<V3> = Vec::new();
        for (q, rp) in run.iter().enumerate() {
            let c1 = [rp[0], rp[1], rp[2] + r];
            if q > 0 {
                let c0 = cen[cen.len() - 1];
                let l = js::hypot2(c1[0] - c0[0], c1[1] - c0[1]);
                let m = (l / js::max(r, 0.25)).ceil();
                let mut w = 1.0;
                while w < m {
                    let x = c0[0] + ((c1[0] - c0[0]) * w) / m;
                    let y = c0[1] + ((c1[1] - c0[1]) * w) / m;
                    cen.push([x, y, zc(x, y)]);
                    w += 1.0;
                }
            }
            cen.push(c1);
        }
        let dir_of = |q: usize| -> V3 {
            let a = cen[q.saturating_sub(1)];
            let b = cen[js::min((cen.len() - 1) as f64, (q + 1) as f64) as usize];
            norm([b[0] - a[0], b[1] - a[1], b[2] - a[2]])
        };
        let mut pts: Vec<Pt> = (0..cen.len()).map(|q| Pt { c: cen[q], a: settle(cen[q], dir_of(q)), f: dir_of(q) }).collect();
        for _ in 0..6 {
            let mut next = vec![pts[0].clone()];
            let mut added = false;
            for q in 1..pts.len() {
                let (a, b) = (&pts[q - 1], &pts[q]);
                if angle(a.a, b.a) > th_max && js::hypot2(b.c[0] - a.c[0], b.c[1] - a.c[1]) > 0.02 {
                    let (x, y) = ((a.c[0] + b.c[0]) / 2.0, (a.c[1] + b.c[1]) / 2.0);
                    let c = [x, y, zc(x, y)];
                    next.push(Pt { c, a: settle(c, a.f), f: a.f });
                    added = true;
                }
                next.push(b.clone());
            }
            pts = next;
            if !added {
                break;
            }
        }
        let mut keep: Vec<Pt> = vec![pts[0].clone()];
        for q in 1..pts.len().saturating_sub(1) {
            let a = keep[keep.len() - 1].clone();
            let (b, m) = (&pts[q + 1], &pts[q]);
            let l = js::hypot3(b.c[0] - a.c[0], b.c[1] - a.c[1], b.c[2] - a.c[2]);
            let f = if l > 0.0 {
                ((m.c[0] - a.c[0]) * (b.c[0] - a.c[0]) + (m.c[1] - a.c[1]) * (b.c[1] - a.c[1]) + (m.c[2] - a.c[2]) * (b.c[2] - a.c[2]))
                    / (l * l)
            } else {
                0.0
            };
            let off = js::hypot3(
                m.c[0] - a.c[0] - (b.c[0] - a.c[0]) * f,
                m.c[1] - a.c[1] - (b.c[1] - a.c[1]) * f,
                m.c[2] - a.c[2] - (b.c[2] - a.c[2]) * f,
            );
            if off > tol * 0.1 || angle(m.a, slerp(a.a, b.a, js::max(0.0, js::min(1.0, f)))) > 0.25 * DEG || l > 4.0 * td {
                keep.push(m.clone());
            }
        }
        if pts.len() > 1 {
            keep.push(pts[pts.len() - 1].clone());
        }
        let tip_of = |q: &Pt| [q.c[0] - r * q.a[0], q.c[1] - r * q.a[1], q.c[2] - r * q.a[2]];
        let first = keep[0].clone();
        let t0 = tip_of(&first);
        let up = |q: &Pt, z: f64| {
            let tp = tip_of(q);
            [tp[0], tp[1], js::max(z, tp[2])]
        };
        if pa.pos.is_none() {
            push(pa, "rapid", up(&first, clearance), first.a, None);
        }
        push(pa, "rapid", up(&first, retract), first.a, None);
        push(pa, "feed", t0, first.a, Some(pn(&sp, "plunge")));
        for q in keep.iter().skip(1) {
            push(pa, "feed", tip_of(q), q.a, Some(pn(&sp, "feed")));
            tilt_seen = js::max(tilt_seen, angle(EZ, q.a));
        }
        let last = keep[keep.len() - 1].clone();
        push(pa, "rapid", up(&last, retract), last.a, None);
        points += keep.len();
        pieces += 1;
    }
    let end = pa.pos.unwrap_or([f64::NAN; 3]);
    push(pa, "rapid", [end[0], end[1], clearance], EZ, None);
    ctx.path_kind = Some("multi".into());
    ctx.no_sim = true;
    ctx.info_set("lines", jv::unum(n + 1));
    ctx.info_set("pieces", jv::unum(pieces));
    ctx.info_set("points", jv::unum(points));
    ctx.info_set("stepover", jv::num(s));
    ctx.info_set("maxTilt", jv::num(tilt_seen / DEG));
    let reduced = *reduced.borrow();
    ctx.info_set("reduced", jv::unum(reduced));
    if reduced > 0 {
        ctx.warn(t("mfg.five.reduced", &[("n", F::N(reduced as f64))]), None);
    }
    Ok(())
}

#[derive(Clone, Copy)]
struct Rp {
    x: f64,
    th: f64,
    r: f64,
    a: V3,
    tip: V3,
}

struct Rot {
    d: RefCell<RadialDropper>,
    ay: f64,
    az: f64,
    r: f64,
    tol: f64,
    r_safe: f64,
}

impl Rot {
    fn at(&self, x: f64, th: f64) -> Option<Rp> {
        let mut r = self.d.borrow_mut().drop(x, th);
        if r == f64::NEG_INFINITY {
            return None;
        }
        r = js::max(r, self.r);
        let u = [0.0, -js::sin(th), js::cos(th)];
        Some(Rp { x, th, r, a: u, tip: [x, self.ay + (r - self.r) * u[1], self.az + (r - self.r) * u[2]] })
    }
    fn safe(&self, x: f64, th: f64) -> (V3, V3) {
        let u = [0.0, -js::sin(th), js::cos(th)];
        ([x, self.ay + (self.r_safe - self.r) * u[1], self.az + (self.r_safe - self.r) * u[2]], u)
    }
    fn between(&self, a: &Rp, b: &Rp, depth: u32) -> Option<Vec<Rp>> {
        let (xm, tm) = ((a.x + b.x) / 2.0, (a.th + b.th) / 2.0);
        let m = self.at(xm, tm)?;
        let tol = self.tol;
        let flat = (m.r - (a.r + b.r) / 2.0).abs() <= tol / 2.0
            && (b.th - a.th).abs() * js::max(a.r, b.r) <= 2.0 * js::sqrt(2.0 * tol * js::max(js::max(a.r, b.r), 1e-6)) + 1e-12;
        if depth >= 12 || flat || ((b.x - a.x).abs() < 0.02 && (b.th - a.th).abs() * js::max(a.r, 1.0) < 0.02) {
            return Some(vec![*b]);
        }
        let l = self.between(a, &m, depth + 1);
        let r = self.between(&m, b, depth + 1);
        match (l, r) {
            (Some(mut l), Some(r)) => {
                l.extend(r);
                Some(l)
            }
            _ => None,
        }
    }
    fn pass_of(&self, stations: &[(f64, f64)]) -> Vec<Vec<Rp>> {
        let mut pcs: Vec<Vec<Rp>> = Vec::new();
        let mut cur: Vec<Rp> = Vec::new();
        for &(x, th) in stations {
            let Some(q) = self.at(x, th) else {
                if cur.len() > 1 {
                    pcs.push(std::mem::take(&mut cur));
                }
                cur.clear();
                continue;
            };
            if let Some(last) = cur.last().copied() {
                match self.between(&last, &q, 0) {
                    Some(mid) => cur.extend(mid),
                    None => {
                        if cur.len() > 1 {
                            pcs.push(std::mem::take(&mut cur));
                        }
                        cur = vec![q];
                    }
                }
            } else {
                cur.push(q);
            }
        }
        if cur.len() > 1 {
            pcs.push(cur);
        }
        pcs
    }
}

/// `opRotary(op, ctx, P)`.
pub fn op_rotary(op: &Value, ctx: &mut Ctx, pa: &mut Path) -> R {
    let tool = ctx.tool.clone();
    let sp = ctx.sp.clone();
    let model = ctx.main_model.clone();
    let p = op["params"].clone();
    let r = pn(&tool, "d") / 2.0;
    if jv::s(&tool, "kind") != "ball" {
        return Err(t("mfg.rotary.tool", &[]));
    }
    let st = &model.stock0;
    let ay = opt(&p, "axisY").unwrap_or((st.min[1] + st.max[1]) / 2.0);
    let az = opt(&p, "axisZ").unwrap_or((st.min[2] + st.max[2]) / 2.0);
    let mut r_stock = f64::NEG_INFINITY;
    for y in [st.min[1], st.max[1]] {
        for z in [st.min[2], st.max[2]] {
            r_stock = js::max(r_stock, js::hypot2(y - ay, z - az));
        }
    }
    let r_safe = r_stock + pn(&p, "clearance") + r;
    let mut xa = opt(&p, "xFrom").unwrap_or(model.box_min[0]);
    let mut xb = opt(&p, "xTo").unwrap_or(model.box_max[0]);
    if xa > xb {
        std::mem::swap(&mut xa, &mut xb);
    }
    if !(xb - xa > 1e-6) {
        return Err(t("mfg.rotary.range", &[]));
    }
    if (pn(&p, "angleTo") - pn(&p, "angleFrom")).abs() < 1e-6 {
        return Err(t("mfg.rotary.angles", &[]));
    }
    let d = RadialDropper::new(&model.mesh.positions, &model.mesh.indices, ay, az, r + pn(&p, "leave"));
    let (th0, th1) = (pn(&p, "angleFrom") * DEG, pn(&p, "angleTo") * DEG);
    let full = ((pn(&p, "angleTo") - pn(&p, "angleFrom")).abs() - 360.0).abs() < 1e-6;
    let s = pn(&p, "stepover") * pn(&tool, "d");
    let tol = pn(&p, "tolerance");
    let rot = Rot { d: RefCell::new(d), ay, az, r, tol, r_safe };
    let zig = jv::truthy(p.get("zigzag"));
    let mut passes: Vec<Vec<Rp>> = Vec::new();
    if jv::s(&p, "pattern") == "around" {
        let n_ring = js::max(1.0, ((xb - xa) / s - 1e-9).ceil());
        let nth = js::max(8.0, ((th1 - th0).abs() / (5.0 * DEG)).ceil()) as usize;
        for k in 0..=(n_ring as usize) {
            let x = xa + ((xb - xa) * k as f64) / n_ring;
            let mut st2: Vec<(f64, f64)> = (0..=nth).map(|q| (x, th0 + ((th1 - th0) * q as f64) / nth as f64)).collect();
            if zig && k % 2 == 1 {
                st2.reverse();
            }
            passes.extend(rot.pass_of(&st2));
        }
        ctx.info_set("rings", jv::num(n_ring + 1.0));
    } else {
        let dth = js::min(15.0 * DEG, s / js::max(r_stock, 1e-6));
        let nl = js::max(1.0, ((th1 - th0).abs() / dth - 1e-9).ceil());
        let dx = js::min(r / 2.0, 2.0);
        let nxs = js::max(1.0, ((xb - xa) / dx).ceil()) as usize;
        let count = nl as usize + if full { 0 } else { 1 };
        for k in 0..count {
            let th = th0 + ((th1 - th0) * k as f64) / nl;
            let mut st2: Vec<(f64, f64)> = (0..=nxs).map(|q| (xa + ((xb - xa) * q as f64) / nxs as f64, th)).collect();
            if zig && k % 2 == 1 {
                st2.reverse();
            }
            passes.extend(rot.pass_of(&st2));
        }
        ctx.info_set("lines", jv::num(count as f64));
    }
    if passes.is_empty() {
        ctx.warn(t("mfg.finish.nothing", &[]), None);
        return Ok(());
    }
    let (mut points, mut links) = (0usize, 0usize);
    let mut end: Option<Rp> = None;
    for pc in &passes {
        let first = pc[0];
        let mut linked = false;
        if let Some(e) = end {
            if (first.x - e.x).abs() <= 1.5 * s + 1e-9 && (first.th - e.th).abs() * r_stock <= 1.5 * s + 1e-9 {
                if let Some(mid) = rot.between(&e, &first, 0) {
                    for q in &mid {
                        push(pa, "feed", q.tip, q.a, Some(pn(&sp, "feed")));
                    }
                    linked = true;
                    links += 1;
                }
            }
        }
        if !linked {
            if let Some(e) = end {
                let (t_, a) = rot.safe(e.x, e.th);
                push(pa, "rapid", t_, a, None);
            }
            let (t_, a) = rot.safe(first.x, first.th);
            push(pa, "rapid", t_, a, None);
            push(pa, "feed", first.tip, first.a, Some(pn(&sp, "plunge")));
        }
        for q in pc.iter().skip(1) {
            push(pa, "feed", q.tip, q.a, Some(pn(&sp, "feed")));
        }
        points += pc.len();
        end = pc.last().copied();
    }
    if let Some(e) = end {
        let (t_, a) = rot.safe(e.x, e.th);
        push(pa, "rapid", t_, a, None);
    }
    ctx.path_kind = Some("multi".into());
    ctx.no_sim = true;
    ctx.info_set("passes", jv::unum(passes.len()));
    ctx.info_set("points", jv::unum(points));
    ctx.info_set("links", jv::unum(links));
    ctx.info_set("safeRadius", jv::num(r_safe - r));
    ctx.info_set("axis", Value::Array(vec![jv::num(ay), jv::num(az)]));
    let machine = ctx.setup.get("machine").cloned().filter(|m| jv::truthy(Some(m)));
    if let Some(m) = machine {
        let pv = if jv::truthy(m.get("pivot")) {
            let a = jv::arr(m.get("pivot"));
            let g = |k: usize| a.get(k).and_then(|x| jv::as_num(Some(x))).unwrap_or(f64::NAN);
            [g(0), g(1), g(2)]
        } else {
            [0.0, 0.0, 0.0]
        };
        if !jv::truthy(m.get("tcp")) && ((pv[1] - ay).abs() > 1e-6 || (pv[2] - az).abs() > 1e-6) {
            ctx.warn(
                t("mfg.rotary.pivot", &[("y", F::S(js::num_str(js::fixed_num(ay, 3)))), ("z", F::S(js::num_str(js::fixed_num(az, 3))))]),
                None,
            );
        }
    }
    Ok(())
}

/// `MULTI_OPS`.
pub fn multi_ops() -> Vec<(&'static str, OpFn)> {
    vec![("five", op_five), ("rotary", op_rotary)]
}
