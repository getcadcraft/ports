//! nurbs/step.js lines 1760-1882 (0.17.0): `verifySolid` (is this solid what its faces say it is) and `cylinderWall`.

use std::collections::HashMap;

use crate::js;
use crate::nurbs_analytic::{self as an, ASurf};
use crate::nurbs_brep::{self as br, Item as BItem, Rec};
use crate::nurbs_doc::Doc;
use crate::nurbs_solid as so;
use crate::nurbs_step as st;
use crate::nurbs_step_p21::CHECK_REL;
use crate::nurbs_step_read::{P3, add, cross, dist, dot, len, mul, norm, sub};
use crate::nurbs_surface as s;
use crate::nurbs_trim::{self as tr, TessOpts};

/// What a solid's check found (`verifySolid`'s answer).
#[derive(Clone, Debug, PartialEq)]
pub struct Verify {
    pub ok: bool,
    /// `open`, `topology`, `shells`, `inside_out`, `face_area`, `area`, `volume` or `measure`.
    pub why: Option<&'static str>,
    /// The index of the worst face (`why` = `face_area`).
    pub face: Option<usize>,
    pub faces: usize,
    pub shells: usize,
    /// `exact`, `surface` or `approximate`.
    pub method: Option<&'static str>,
    pub exact: Option<(f64, f64)>,
    pub mesh: Option<(f64, f64)>,
    pub tol: Option<(f64, f64)>,
    /// Set on the check of a copy a placement made: the solid it copies.
    pub copy_of: Option<String>,
}

/// One face of the independent measure (the `detail` rows of the JS).
#[derive(Clone, Debug)]
pub struct DetailRow {
    pub face: usize,
    pub id: String,
    pub kind: &'static str,
    pub exact: Option<f64>,
    pub mesh: f64,
    pub tol: f64,
    pub volume: f64,
}

fn shoe(l: &[[f64; 2]]) -> f64 {
    let mut a = 0.0;
    for i in 0..l.len() {
        let p = l[i];
        let q = l[(i + 1) % l.len()];
        a += p[0] * q[1] - q[0] * p[1];
    }
    a / 2.0
}

/// `verifySolid(doc, id, { sag, shells, detail })`.
pub fn verify_solid(
    doc: &Doc,
    id: &str,
    sag: Option<&HashMap<String, f64>>,
    shells: Option<usize>,
    mut detail: Option<&mut Vec<DetailRow>>,
) -> Verify {
    let its_ref = match so::faces_of(doc, id) {
        Ok(x) => x,
        Err(_) => Vec::new(),
    };
    let br0 = so::topology_of(doc, id);
    let mut out = Verify {
        ok: false,
        why: None,
        face: None,
        faces: its_ref.len(),
        shells: 0,
        method: None,
        exact: None,
        mesh: None,
        tol: None,
        copy_of: None,
    };
    let Some(brp) = br0 else {
        let sf: Vec<so::SewFace> = its_ref
            .iter()
            .filter_map(|i| {
                i.surface().map(|sfc| so::SewFace {
                    item: BItem { surface: sfc.clone(), trim: i.trim.clone() },
                    id: i.id.clone(),
                    open_at: None,
                })
            })
            .collect();
        let closed = so::sew(&sf, &so::SewOpts::default()).map(|x| x.closed).unwrap_or(false);
        out.why = Some(if closed { "topology" } else { "open" });
        return out;
    };
    let chk = br::check(brp);
    out.shells = chk.shells;
    if !chk.ok {
        out.why = Some("topology");
        return out;
    }
    if shells.is_some_and(|n| n != chk.shells) {
        out.why = Some("shells");
        return out;
    }
    let ex = so::measure_any(doc, id);
    let Some(ex) = ex.filter(|e| e.volume > 0.0 && e.area > 0.0) else {
        out.why = Some(if so::measure_any(doc, id).is_some() { "inside_out" } else { "measure" });
        return out;
    };
    out.method = Some(ex.method);
    out.exact = Some((ex.volume, ex.area));
    if chk.shells > 1 && br::measurable(brp) {
        match st::brep_plan(brp) {
            Ok(plan) => {
                let outer = plan.shells.iter().filter(|s| !s.void && s.volume > 0.0).count();
                if outer != 1 || plan.shells.iter().any(|s| !s.void && !(s.volume > 0.0)) {
                    out.why = Some("inside_out");
                    return out;
                }
            }
            Err(_) => {
                out.why = Some("inside_out");
                return out;
            }
        }
    }
    // the independent measure, face by face
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for it in &its_ref {
        let Some(sf) = it.surface() else { continue };
        let (bmin, bmax) = s::bbox(sf);
        for k in 0..3 {
            lo[k] = js::min(lo[k], bmin[k]);
            hi[k] = js::max(hi[k], bmax[k]);
        }
    }
    let mid = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0, (lo[2] + hi[2]) / 2.0];
    let reach = dist(lo, hi) / 2.0;
    let size = js::max(1e-9, 2.0 * reach);
    let (mut mv, mut ma, mut tv, mut ta) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    let mut bad: Option<usize> = None;
    let mut worst = 0.0f64;
    let mesh_of = |it: &crate::nurbs_doc::Item, tol: f64| -> (f64, f64) {
        let Some(sf) = it.surface() else { return (0.0, 0.0) };
        let t = tr::tessellate(sf, it.trim.as_ref(), &TessOpts { tol, ..TessOpts::default() });
        let (pp, ind, nn) = (&t.positions, &t.indices, &t.normals);
        let mut a = 0.0;
        let mut v = 0.0;
        let mut i = 0;
        while i + 2 < ind.len() {
            let (i0, i1, i2) = (ind[i] as usize, ind[i + 1] as usize, ind[i + 2] as usize);
            let (Some(p0), Some(p1), Some(p2)) = (pp.get(i0), pp.get(i1), pp.get(i2)) else { break };
            let (Some(n0), Some(n1), Some(n2)) = (nn.get(i0), nn.get(i1), nn.get(i2)) else { break };
            let (ax, ay, az) = (p0[0] - mid[0], p0[1] - mid[1], p0[2] - mid[2]);
            let (bx, by, bz) = (p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2]);
            let (cx, cy, cz) = (p2[0] - p0[0], p2[1] - p0[1], p2[2] - p0[2]);
            let (nx, ny, nz) = (by * cz - bz * cy, bz * cx - bx * cz, bx * cy - by * cx);
            let way =
                if nx * (n0[0] + n1[0] + n2[0]) + ny * (n0[1] + n1[1] + n2[1]) + nz * (n0[2] + n1[2] + n2[2]) < 0.0 { -1.0 } else { 1.0 };
            a += js::hypot3(nx, ny, nz) / 2.0;
            v += way * (ax * nx + ay * ny + az * nz) / 6.0;
            i += 3;
        }
        (a, v)
    };
    // +1 when the patch's own normal Su x Sv points out of the solid
    let natural = |sf: &s::Surface, out_f: i32, rec: &Rec| -> f64 {
        let o = out_f as f64;
        let Rec::Analytic(r) = rec else { return o };
        let (ua, ub) = s::domain_u(sf);
        let (va, vb) = s::domain_v(sf);
        for (fu, fv) in [(0.37, 0.41), (0.61, 0.23), (0.19, 0.77)] {
            let u = ua + (ub - ua) * fu;
            let v = va + (vb - va) * fv;
            let d = dot(s::normal(sf, u, v), an::normal_at(r, s::point(sf, u, v)));
            if d.abs() > 0.5 {
                return if d > 0.0 { o } else { -o };
            }
        }
        o
    };
    for (k, it) in its_ref.iter().enumerate() {
        let Some(sf) = it.surface() else { continue };
        let (Some(f), true) = (brp.faces.get(k), true) else { continue };
        let rec = &brp.surfaces[f.s];
        let sg = match sag {
            Some(m) => match m.get(&it.id) {
                Some(x) if x.is_finite() => *x,
                _ => f64::INFINITY,
            },
            None => 0.0,
        };
        let fa = ex.face_area.get(k).copied();
        let (mut a, mut v, mut chord, mut est) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
        let _ = (a, v);
        let flat = sf.deg_u == 1
            && sf.deg_v == 1
            && sf.cvs.len() == 2
            && sf.cvs[0].len() == 2
            && sf.w.is_none()
            && matches!(rec, Rec::Analytic(r) if r.kind == an::SurfKind::Plane);
        let wall = if !flat && it.trim.is_none() {
            match rec {
                Rec::Analytic(r) if r.kind == an::SurfKind::Cylinder => cylinder_wall(sf, r, mid),
                _ => None,
            }
        } else {
            None
        };
        if let Some(w) = wall {
            a = w.0;
            v = w.1 * f.out as f64 / 3.0;
        } else if flat {
            let (ua, ub) = s::domain_u(sf);
            let (va, vb) = s::domain_v(sf);
            let dom = (ub - ua) * (vb - va);
            let whole = len(cross(sub(sf.cvs[1][0], sf.cvs[0][0]), sub(sf.cvs[0][1], sf.cvs[0][0])));
            let mut share = 1.0;
            if let Some(t) = &it.trim {
                share = match &t.outer {
                    Some(o) => shoe(o).abs() / dom,
                    None => 1.0,
                };
                for h in &t.holes {
                    share -= shoe(h).abs() / dom;
                }
            }
            a = whole * share;
            let n = match rec {
                Rec::Analytic(r) => r.n,
                Rec::Nurbs => [0.0; 3],
            };
            v = dot(sub(sf.cvs[0][0], mid), n) * f.out as f64 * a / 3.0;
        } else {
            let t1 = js::max(1e-7, js::min(0.05, 2e-3 * s::size(sf)));
            let m1 = mesh_of(it, t1);
            let way = natural(sf, f.out, rec);
            a = m1.0;
            v = way * m1.1;
            chord = t1;
            if fa.is_none_or(|fa| (fa - a).abs() > 1.5 * sg + CHECK_REL * a) {
                let m2 = mesh_of(it, t1 / 4.0);
                est = 2.0 * (m2.0 - m1.0).abs();
                a = m2.0;
                v = way * m2.1;
                chord = t1 / 4.0;
            }
            let mut more = 0;
            while more < 2 {
                let Some(fa) = fa else { break };
                if !((fa - a).abs() > 1.5 * sg + est + CHECK_REL * a && (fa - a).abs() <= 2e-3 * a) {
                    break;
                }
                let m3 = mesh_of(it, chord / 4.0);
                if !((fa - m3.0).abs() < (fa - a).abs()) {
                    break;
                }
                est = 2.0 * (m3.0 - a).abs();
                a = m3.0;
                v = way * m3.1;
                chord /= 4.0;
                more += 1;
            }
        }
        let ftol = 1.5 * sg + est + CHECK_REL * js::max(a, 1e-12 * size * size);
        if let Some(fa) = fa {
            if !((fa - a).abs() <= ftol) {
                let d = (fa - a).abs() / js::max(a, 1e-300);
                if d > worst {
                    worst = d;
                    bad = Some(k);
                }
            }
        }
        ma += a;
        ta += ftol;
        mv += v;
        if let Some(dt) = detail.as_deref_mut() {
            dt.push(DetailRow { face: k, id: it.id.clone(), kind: rec.kind(), exact: fa, mesh: a, tol: ftol, volume: v });
        }
        tv += reach / 3.0 * (1.5 * (if sg.is_finite() { sg } else { a }) + est)
            + (if flat || wall.is_some() { 0.0 } else { 2.0 * chord * a });
    }
    out.mesh = Some((mv, ma));
    out.tol = Some((tv + CHECK_REL * ex.volume.abs(), ta));
    if let Some(b) = bad {
        out.why = Some("face_area");
        out.face = Some(b);
        return out;
    }
    if !((ex.area - ma).abs() <= ta) {
        out.why = Some("area");
        return out;
    }
    if !((ex.volume - mv).abs() <= tv + CHECK_REL * ex.volume.abs()) {
        out.why = Some("volume");
        return out;
    }
    out.ok = true;
    out
}

/// `cylinderWall(s, rec, mid)`: an untrimmed patch on a cylinder: (area, flux = the integral of (P - mid) . rho-hat dA with rho-hat
/// pointing away from the axis), or `None` when the patch is not a plain theta x h rectangle of the record.
pub fn cylinder_wall(sf: &s::Surface, rec: &ASurf, mid: P3) -> Option<(f64, f64)> {
    let tw = 2.0 * std::f64::consts::PI;
    let (ua, ub) = s::domain_u(sf);
    let (va, vb) = s::domain_v(sf);
    let um = (ua + ub) / 2.0;
    let vm = (va + vb) / 2.0;
    let ch = |u: f64, v: f64| an::chart(rec, s::point(sf, u, v));
    let (c00, c10, c01, cm0, c0m, c11) = (ch(ua, va), ch(ub, va), ch(ua, vb), ch(um, va), ch(ua, vm), ch(ub, vb));
    let turns = |a: [f64; 2], b: [f64; 2]| ((a[0] - b[0]) / 2.0).sin().abs() > 1e-9;
    let rises = |a: [f64; 2], b: [f64; 2]| (a[1] - b[1]).abs() > 1e-9 * (1.0 + a[1].abs() + b[1].abs());
    let along_u = turns(c00, cm0) && !rises(c00, c10) && !turns(c00, c0m) && rises(c00, c01);
    let along_v = turns(c00, c0m) && !rises(c00, c01) && !turns(c00, cm0) && rises(c00, c10);
    if along_u == along_v {
        return None;
    }
    let t0 = c00[0];
    let tm = if along_u { cm0 } else { c0m }[0];
    let t1 = if along_u { c10 } else { c01 }[0];
    let h0 = c00[1];
    let h1 = if along_u { c01 } else { c10 }[1];
    if (c11[1] - h1).abs() > 1e-9 * (1.0 + h1.abs()) {
        return None;
    }
    let pos = |x: f64| x - tw * (x / tw).floor();
    let mut de = pos(t1 - t0);
    let dm = pos(tm - t0);
    if de < 1e-9 || de > tw - 1e-9 {
        de = tw;
    }
    let (mut from, mut span) = (t0, de);
    if de < tw && !(dm > 0.0 && dm < de) {
        from = t1;
        span = tw - de;
    }
    let q = sub(rec.o, mid);
    let trig = |t: f64| sub(mul(rec.x, t.sin()), mul(rec.y, t.cos()));
    let dh = (h1 - h0).abs();
    Some((rec.r * span * dh, rec.r * dh * (rec.r * span + dot(q, sub(trig(from + span), trig(from))))))
}

#[allow(dead_code)]
fn _keep(_: P3) -> P3 {
    norm(add([0.0; 3], [0.0; 3]))
}
