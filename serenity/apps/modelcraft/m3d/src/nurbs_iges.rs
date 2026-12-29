//! nurbs/iges.js — cc-nurbs: IGES for what cc-nurbs makes (entity 126 rational B-spline curve, 128 rational B-spline surface, 144
//! trimmed surface with its boundaries as 142, and solids as 186 → 514 → 510 → 508 → 504 → 502), written and read back. Ported from
//! `modelcraft-v0.17.0/app/nurbs/iges.js` (shipped unchanged by ModelCraft and PartCraft): `write_iges` / `write_iges_report`,
//! `read_iges` / `read_iges_report` and their helpers (`num`, `holl`, `wrap`, `rec`, `f8`, `seamed`, `free_params`, `fnum`).
//!
//! A solid that carries its exact topology is written FROM it (true edge curves, the patch's seam given to a face on a patch that
//! closes on itself); other solids are written from the sewn shell (`nurbs_step::shell_of`, polyline edges). Reading takes the file's
//! own topology when it holds, else the topology found by sewing (`nurbs_solid::derive_topology`).
//!
//! Differences from the JS: the document is taken as it is (the JS runs `cleanDoc` over it first; a `Doc` from `nurbs_doc` is
//! clean already); text is handled in characters, not UTF-16 units (the same for every character a file may hold in practice).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;

use crate::js;
use crate::nurbs_analytic::{self as an, ACurve, ASurf, FIT_TOL};
use crate::nurbs_brep::{self as br, Brep, Edge as BEdge, Face as BFace, Item as BItem, Rec};
use crate::nurbs_curve::{self as c, Curve};
use crate::nurbs_doc::{self as nd, Doc, Geom, Item as DocItem, SolidRec};
use crate::nurbs_solid as so;
use crate::nurbs_step as st;
use crate::nurbs_step_p21::{Bound, TrimOut, trim_from_loops};
use crate::nurbs_surface::{self as s, Surface};
use crate::nurbs_trim::{self as t, Fail, FailVar, Trim};

type P3 = [f64; 3];
type R<T> = Result<T, Fail>;

/// The largest text `read_iges` takes.
pub const MAX_BYTES: usize = 200 * 1024 * 1024;
/// How near a seam must pass a vertex (radians about the surface's axis) to go through it rather than cut the edge beside it.
pub const SEAM_AT_VERTEX: f64 = 1e-10;
/// How far a file's fitted edge may lie from the exact curve of its two faces to be given it (as step.readStep): max(this, UPGRADE_REL × size).
pub const UPGRADE_TOL: f64 = 1e-5;
pub const UPGRADE_REL: f64 = 1e-7;

const TAU: f64 = 2.0 * std::f64::consts::PI;

fn wrap_pi(x: f64) -> f64 {
    x - TAU * js::round(x / TAU)
}
fn sub(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn mul(a: P3, x: f64) -> P3 {
    [a[0] * x, a[1] * x, a[2] * x]
}
fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: P3, b: P3) -> P3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn dist(a: P3, b: P3) -> f64 {
    js::hypot3(a[0] - b[0], a[1] - b[1], a[2] - b[2])
}
fn cf(code: &'static str) -> Fail {
    Fail::new(code)
}

// ------------------------------------------------------------------------------------------------ text helpers (writing)

/// `num(x)`: an IGES real (`1.`, `1.5D-3`); a non-finite number is `nurbs.err.iges_number`.
pub fn num(x: f64) -> R<String> {
    if !x.is_finite() {
        return Err(cf("nurbs.err.iges_number"));
    }
    if js::is_integer(x) && x.abs() < 1e15 {
        return Ok(format!("{}.", js::num_str(x)));
    }
    Ok(js::num_str(x).to_uppercase().replacen('E', "D", 1))
}

/// `holl(s)`: a Hollerith string (`5HHello`); a character outside printable ASCII becomes `?`; empty gives no token.
pub fn holl(s: &str) -> String {
    let mut a = String::new();
    for ch in s.chars() {
        if (' '..='~').contains(&ch) {
            a.push(ch);
        } else {
            for _ in 0..ch.len_utf16() {
                a.push('?');
            }
        }
    }
    if a.is_empty() { String::new() } else { format!("{}H{}", a.chars().count(), a) }
}

/// Free-format parameters cut into records of `width` columns at delimiters.
pub fn wrap(tokens: &[String], width: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut line = String::new();
    for (k, tok) in tokens.iter().enumerate() {
        let mut tk: Vec<char> = tok.chars().collect();
        tk.push(if k == tokens.len() - 1 { ';' } else { ',' });
        while tk.len() > width {
            if !line.is_empty() {
                out.push(std::mem::take(&mut line));
            }
            out.push(tk[..width].iter().collect());
            tk = tk[width..].to_vec();
        }
        if line.chars().count() + tk.len() > width {
            out.push(std::mem::take(&mut line));
        }
        line.extend(tk.iter());
    }
    if !line.is_empty() {
        out.push(line);
    }
    out
}

fn pad_end(s: &str, n: usize) -> String {
    let l = s.chars().count();
    if l >= n { s.to_string() } else { format!("{s}{}", " ".repeat(n - l)) }
}
fn pad_start(s: &str, n: usize, fill: char) -> String {
    let l = s.chars().count();
    if l >= n { s.to_string() } else { format!("{}{s}", fill.to_string().repeat(n - l)) }
}

/// `rec(body, letter, n)`: an 80-column record.
pub fn rec(body: &str, letter: char, n: usize) -> String {
    let b: String = pad_end(body, 72).chars().take(72).collect();
    format!("{b}{letter}{}", pad_start(&n.to_string(), 7, '0'))
}

/// `f8(x)`: a Directory Entry field of 8 columns (the last 8 characters).
pub fn f8(x: &str) -> String {
    let p = pad_start(x, 8, ' ');
    let n = p.chars().count();
    p.chars().skip(n - 8).collect()
}

fn iso_time() -> String {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) as i64;
    let (days, rem) = (secs.div_euclid(86400), secs.rem_euclid(86400));
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}", rem / 3600, rem % 3600 / 60, rem % 60)
}

// ------------------------------------------------------------------------------------------------ seams

/// An edge of the written topology: a piece of an exact curve, or a patch's own seam (a NURBS curve).
#[derive(Clone, Debug)]
pub struct WEdge {
    /// The exact curve (not for a seam).
    pub c: Option<ACurve>,
    /// A seam's curve.
    pub curve: Option<Curve>,
    pub t: [f64; 2],
    pub v: [usize; 2],
    pub seam: bool,
}

/// What `seamed` gives: the topology as a 510 over a 128 needs it.
#[derive(Clone, Debug)]
pub struct Seamed {
    pub vertices: Vec<P3>,
    pub edges: Vec<WEdge>,
    pub loops: Vec<Vec<Vec<i64>>>,
    pub outer: Vec<bool>,
    pub seams: usize,
    /// `None` = not looked at (`seams: false`).
    pub seamless: Option<usize>,
}

enum Cross {
    V(usize),
    X(usize, f64),
}

struct Sm {
    vertices: Vec<P3>,
    edges: Vec<WEdge>,
    loops: Vec<Vec<Vec<i64>>>,
}

impl Sm {
    fn start_of(&self, ce: i64) -> usize {
        let e = &self.edges[br::ce_edge(ce)];
        if ce > 0 { e.v[0] } else { e.v[1] }
    }
    /// Cut edge `ei` at parameter `tt`: a new vertex, a new edge for the rest, every loop's use of the edge followed by it.
    fn cut(&mut self, ei: usize, tt: f64) -> usize {
        let nv = self.vertices.len();
        let j = (self.edges.len() + 1) as i64;
        let (cc, t1, v1) = {
            let e = &self.edges[ei];
            (e.c.clone(), e.t[1], e.v[1])
        };
        if let Some(cc) = &cc {
            self.vertices.push(an::cpoint(cc, tt));
        }
        self.edges.push(WEdge { c: cc, curve: None, t: [tt, t1], v: [nv, v1], seam: false });
        let e = &mut self.edges[ei];
        e.t = [e.t[0], tt];
        e.v = [e.v[0], nv];
        for f in self.loops.iter_mut() {
            for l in f.iter_mut() {
                let mut out: Vec<i64> = Vec::with_capacity(l.len() + 1);
                for &ce in l.iter() {
                    if br::ce_edge(ce) != ei {
                        out.push(ce);
                    } else if ce > 0 {
                        out.push(ce);
                        out.push(j);
                    } else {
                        out.push(-j);
                        out.push(ce);
                    }
                }
                *l = out;
            }
        }
        nv
    }
    fn turned(&self, k: usize, i: usize, v: usize) -> Option<Vec<i64>> {
        let l = &self.loops[k][i];
        let j = l.iter().position(|&ce| self.start_of(ce) == v)?;
        let mut o = l[j..].to_vec();
        o.extend_from_slice(&l[..j]);
        Some(o)
    }
}

/// `seamed(topo, its)`: a face over a 128 lies on a PATCH, and a loop that runs once round a patch that closes on itself is not a closed
/// curve in the patch's parameter plane, so such a face gets the patch's own seam as an edge used both ways.
pub fn seamed(topo: &Brep, its: &[BItem]) -> Seamed {
    let mut sm = Sm {
        vertices: topo.vertices.clone(),
        edges: topo.edges.iter().map(|e| WEdge { c: Some(e.c.clone()), curve: None, t: e.t, v: e.v, seam: false }).collect(),
        loops: topo.faces.iter().map(|f| f.loops.clone()).collect(),
    };
    let mut seams = 0usize;
    let mut seamless = 0usize;
    let mut outer: Vec<bool> = topo
        .faces
        .iter()
        .map(|f| matches!(&topo.surfaces[f.s], Rec::Analytic(r) if r.kind == an::SurfKind::Plane) || f.loops.len() == 1)
        .collect();
    for (k, f) in topo.faces.iter().enumerate() {
        let rec = &topo.surfaces[f.s];
        let Some(it) = its.get(k) else { continue };
        let r = match rec {
            Rec::Nurbs => continue,
            Rec::Analytic(r) => r,
        };
        if r.kind == an::SurfKind::Plane || f.loops.is_empty() {
            continue;
        }
        let sf = &it.surface;
        let (ua, ub) = s::domain_u(sf);
        let (va, vb) = s::domain_v(sf);
        let size = s::size(sf);
        let um = (ua + ub) / 2.0;
        let vm = (va + vb) / 2.0;
        let meets = |g: &dyn Fn(f64) -> f64| [0.0, 0.37, 0.71, 1.0].iter().all(|x| g(*x) < 1e-9 * size);
        let wrap_u = meets(&|x| dist(s::point(sf, ua, va + (vb - va) * x), s::point(sf, ub, va + (vb - va) * x)));
        let wrap_v = meets(&|x| dist(s::point(sf, ua + (ub - ua) * x, va), s::point(sf, ua + (ub - ua) * x, vb)));
        if !wrap_u && !wrap_v {
            continue;
        }
        let done = seam_face(&mut sm, topo, k, f, r, sf, (wrap_u, wrap_v), (ua, ub, va, vb, um, vm), size);
        if done {
            outer[k] = true;
            seams += 1;
        } else {
            seamless += 1;
            outer[k] = f.loops.len() == 1;
        }
    }
    Seamed { vertices: sm.vertices, edges: sm.edges, loops: sm.loops, outer, seams, seamless: Some(seamless) }
}

type Dom = (f64, f64, f64, f64, f64, f64);

#[allow(clippy::too_many_arguments)]
fn seam_face(sm: &mut Sm, topo: &Brep, k: usize, f: &BFace, rec: &ASurf, sf: &Surface, wrap: (bool, bool), dom: Dom, size: f64) -> bool {
    let (wrap_u, wrap_v) = wrap;
    let (ua, ub, va, vb, um, vm) = dom;
    if wrap_u && wrap_v {
        return false;
    }
    let Ok(iso) = s::edge_curve(sf, if wrap_u { "u0" } else { "v0" }) else { return false };
    let (ia, ib) = c::domain(&iso);
    // the seam is a meridian of the record: one angle about its axis all along
    let ths: Vec<f64> = [0.21, 0.5, 0.83].iter().map(|x| an::chart(rec, c::point(&iso, ia + (ib - ia) * x))[0]).collect();
    let th0 = ths[1];
    if ths.iter().any(|t| wrap_pi(t - th0).abs() > 1e-9) {
        return false;
    }
    let w: Vec<[i64; 2]> = f.loops.iter().map(|l| br::winding(topo, rec, l)).collect();
    if w.iter().any(|w| w[1] != 0 || w[0].abs() > 1) {
        return false;
    }
    let round: Vec<usize> = w.iter().enumerate().filter(|(_, w)| w[0] != 0).map(|(i, _)| i).collect();
    if round.len() > 2 || (round.len() == 2 && w[round[0]][0] + w[round[1]][0] != 0) {
        return false;
    }
    // where the seam crosses a loop: at a vertex, or inside an edge (found by halving, to the last bit of the parameter)
    let g = |e: &WEdge, tt: f64| -> f64 {
        match &e.c {
            Some(cc) => wrap_pi(an::chart(rec, an::cpoint(cc, tt))[0] - th0),
            None => f64::NAN,
        }
    };
    let crossings = |sm: &Sm, l: &[i64]| -> Vec<Cross> {
        let mut at: Vec<(String, Cross)> = Vec::new();
        let mut put = |key: String, x: Cross| {
            if let Some(slot) = at.iter_mut().find(|q| q.0 == key) {
                slot.1 = x;
            } else {
                at.push((key, x));
            }
        };
        let mut n0 = 0usize;
        for &ce in l {
            let ei = br::ce_edge(ce);
            let e = &sm.edges[ei];
            let n = if matches!(e.c, Some(ACurve::Line { .. })) {
                8usize
            } else {
                js::max(16.0, ((e.t[1] - e.t[0]) / (std::f64::consts::PI / 24.0)).ceil()) as usize
            };
            let mut ta = e.t[0];
            let mut ga = g(e, ta);
            if ga.abs() <= SEAM_AT_VERTEX {
                put(format!("v{}", e.v[0]), Cross::V(e.v[0]));
            }
            for i in 1..=n {
                let tb = if i == n { e.t[1] } else { e.t[0] + (e.t[1] - e.t[0]) * i as f64 / n as f64 };
                let gb = g(e, tb);
                if gb.abs() <= SEAM_AT_VERTEX {
                    if i == n {
                        put(format!("v{}", e.v[1]), Cross::V(e.v[1]));
                    } else {
                        put(format!("x{n0}"), Cross::X(ei, tb));
                        n0 += 1;
                    }
                } else if ga * gb < 0.0 && ga.abs() < 1.0 && gb.abs() < 1.0 && ga.abs() > SEAM_AT_VERTEX {
                    let (mut lo, mut hi, mut gl) = (ta, tb, ga);
                    for _ in 0..200 {
                        let m = (lo + hi) / 2.0;
                        if m <= lo || m >= hi {
                            break;
                        }
                        let gm = g(e, m);
                        if gm == 0.0 {
                            lo = m;
                            hi = m;
                            break;
                        }
                        if (gm < 0.0) == (gl < 0.0) {
                            lo = m;
                            gl = gm;
                        } else {
                            hi = m;
                        }
                    }
                    put(format!("x{n0}"), Cross::X(ei, (lo + hi) / 2.0));
                    n0 += 1;
                }
                ta = tb;
                ga = gb;
            }
        }
        at.into_iter().map(|q| q.1).collect()
    };
    let mut xs: Vec<Vec<Cross>> = Vec::new();
    for l in &f.loops {
        xs.push(crossings(sm, l));
    }
    if xs.iter().enumerate().any(|(i, x)| x.len() != usize::from(w[i][0] != 0)) {
        return false;
    }
    // the patch's two ends along the seam: a pole (the boundary there is one point) or not
    let end = |hi: bool| -> (P3, P3) {
        if wrap_u {
            (s::point(sf, ua, if hi { vb } else { va }), s::point(sf, um, if hi { vb } else { va }))
        } else {
            (s::point(sf, if hi { ub } else { ua }, va), s::point(sf, if hi { ub } else { ua }, vm))
        }
    };
    let pole: Vec<bool> = [false, true]
        .iter()
        .map(|&hi| {
            let (a, b) = end(hi);
            dist(a, b) <= 1e-9 * size
        })
        .collect();
    if round.len() == 1 && !pole[0] && !pole[1] {
        return false;
    }
    if round.is_empty() && !(pole[0] && pole[1]) {
        return false;
    }
    // the seam's piece between two of its points, ends put on them
    let piece = |p: P3, q: P3| -> Option<Curve> {
        if iso.deg == 1 && iso.cvs.len() == 2 && iso.w.is_none() {
            return Some(c::line(p, q));
        }
        let (au, _, ad) = c::closest_param(&iso, p, None);
        let (bu, _, bd) = c::closest_param(&iso, q, None);
        if ad > 1e-8 * size || bd > 1e-8 * size || au == bu {
            return None;
        }
        let cc = if au < bu { c::segment(&iso, au, bu).ok()? } else { c::reverse(&c::segment(&iso, bu, au).ok()?) };
        let mut cvs = cc.cvs.clone();
        let n = cvs.len();
        cvs[0] = p;
        cvs[n - 1] = q;
        Some(Curve { cvs, ..cc })
    };
    let cut_at = |sm: &mut Sm, i: usize| -> usize {
        match xs[i][0] {
            Cross::V(v) => v,
            Cross::X(e, tt) => sm.cut(e, tt),
        }
    };
    let pole_vertex = |sm: &mut Sm, hi: bool| -> usize {
        sm.vertices.push(end(hi).0);
        sm.vertices.len() - 1
    };
    let (a, b);
    let mut first: Option<Vec<i64>> = None;
    let mut second: Option<Vec<i64>> = Some(Vec::new());
    if round.len() == 2 {
        a = cut_at(sm, round[0]);
        b = cut_at(sm, round[1]);
        first = sm.turned(k, round[0], a);
        second = sm.turned(k, round[1], b);
    } else if round.len() == 1 {
        a = cut_at(sm, round[0]);
        first = sm.turned(k, round[0], a);
        let Some(fl) = &first else { return false };
        // the face is on the loop's left (about the way out): the seam leaves the loop to that side, towards the pole there
        let ce = fl[0];
        let e = &sm.edges[br::ce_edge(ce)];
        let Some(ec) = &e.c else { return false };
        let tt = if ce > 0 { e.t[0] } else { e.t[1] };
        let tan = mul(an::cderiv(ec, tt), if ce > 0 { 1.0 } else { -1.0 });
        let left = cross(mul(an::normal_at(rec, sm.vertices[a]), f64::from(f.out)), tan);
        let pa = c::closest_param(&iso, sm.vertices[a], None).0;
        let h = (ib - ia) * 1e-3;
        let d = sub(c::point(&iso, js::min(ib, pa + h)), c::point(&iso, js::max(ia, pa - h)));
        let hi = dot(left, d) > 0.0;
        if !pole[usize::from(hi)] {
            return false;
        }
        b = pole_vertex(sm, hi);
    } else {
        a = pole_vertex(sm, false);
        b = pole_vertex(sm, true);
    }
    if (!round.is_empty() && first.is_none()) || (round.len() == 2 && second.is_none()) || a == b {
        return false;
    }
    let Some(curve) = piece(sm.vertices[a], sm.vertices[b]) else { return false };
    sm.edges.push(WEdge { c: None, curve: Some(curve), t: [0.0, 1.0], v: [a, b], seam: true });
    let sj = sm.edges.len() as i64;
    let rest: Vec<Vec<i64>> = sm.loops[k].iter().enumerate().filter(|(i, _)| !round.contains(i)).map(|(_, l)| l.clone()).collect();
    let mut head: Vec<i64> = first.unwrap_or_default();
    head.push(sj);
    head.extend(second.unwrap_or_default());
    head.push(-sj);
    let mut nl = vec![head];
    nl.extend(rest);
    sm.loops[k] = nl;
    true
}

// ------------------------------------------------------------------------------------------------ writing

/// One entity of the file being written.
struct Ent {
    ty: i64,
    form: i64,
    label: String,
    status: String,
    ints: usize,
    params: Vec<f64>,
}

/// The options of [`write_iges`].
#[derive(Clone, Debug)]
pub struct WriteOpts {
    pub name: String,
    pub author: String,
    pub org: String,
    /// The time stamp (`2026-01-02T03:04:05`...); the clock's when `None`.
    pub time: Option<String>,
    /// `false` writes every solid as before phase 3 (sewn shell, polyline edges).
    pub topology: bool,
    /// `false` leaves the topology's loops as they are (no seam edges).
    pub seams: bool,
}
impl Default for WriteOpts {
    fn default() -> Self {
        WriteOpts { name: "nurbs".into(), author: String::new(), org: String::new(), time: None, topology: true, seams: true }
    }
}

/// What was written for one solid.
#[derive(Clone, Debug, Default)]
pub struct IgesSolid {
    pub id: String,
    pub name: String,
    pub closed: bool,
    /// from the topology (the JS `topology: true`)
    pub topology: bool,
    pub curves: Option<&'static str>,
    pub faces: usize,
    pub edges: usize,
    pub vertices: usize,
    pub loops: usize,
    pub euler: i64,
    pub why: Option<String>,
    pub seams: Option<usize>,
    pub seamless: Option<usize>,
    pub fitted: Option<usize>,
    pub fit_dev: Option<f64>,
    pub fitted_edges: Option<usize>,
    /// line, circle, ellipse, ssi, bspline
    pub edge_kinds: Option<[usize; 5]>,
    pub topology_why: Option<&'static str>,
}

/// `writeIgesReport`: the text and what was written for each solid.
#[derive(Clone, Debug, Default)]
pub struct IgesReport {
    pub text: String,
    pub solids: Vec<IgesSolid>,
}

struct Wr {
    ents: Vec<Ent>,
}

impl Wr {
    fn push(&mut self, e: Ent) -> f64 {
        self.ents.push(e);
        (2 * (self.ents.len() - 1) + 1) as f64
    }
    fn curve126(&mut self, cv: &Curve, label: &str, status: &str, plane: Option<[f64; 3]>) -> f64 {
        let k = cv.cvs.len() - 1;
        let w: Vec<f64> = cv.w.clone().unwrap_or_else(|| cv.cvs.iter().map(|_| 1.0).collect());
        let (a, b) = c::domain(cv);
        let mut p =
            vec![126.0, k as f64, cv.deg as f64, if plane.is_some() { 1.0 } else { 0.0 }, 0.0, if cv.w.is_some() { 0.0 } else { 1.0 }, 0.0];
        p.extend(&cv.knots);
        p.extend(&w);
        for q in &cv.cvs {
            p.extend(q);
        }
        p.push(a);
        p.push(b);
        p.extend(plane.unwrap_or([0.0, 0.0, 0.0]));
        self.push(Ent { ty: 126, form: 0, label: label.to_string(), status: status.to_string(), ints: 7, params: p })
    }
    fn surface128(&mut self, sf: &Surface, label: &str, status: &str) -> f64 {
        let k1 = sf.cvs.len() - 1;
        let k2 = sf.cvs[0].len() - 1;
        let mut w: Vec<f64> = Vec::new();
        let mut x: Vec<f64> = Vec::new();
        for j in 0..=k2 {
            for i in 0..=k1 {
                w.push(sf.w.as_ref().map_or(1.0, |w| w[i][j]));
                x.extend(sf.cvs[i][j]);
            }
        }
        let (ua, ub) = s::domain_u(sf);
        let (va, vb) = s::domain_v(sf);
        let mut p =
            vec![128.0, k1 as f64, k2 as f64, sf.deg_u as f64, sf.deg_v as f64, 0.0, 0.0, if sf.w.is_some() { 0.0 } else { 1.0 }, 0.0, 0.0];
        p.extend(&sf.knots_u);
        p.extend(&sf.knots_v);
        p.extend(&w);
        p.extend(&x);
        p.extend([ua, ub, va, vb]);
        self.push(Ent { ty: 128, form: 0, label: label.to_string(), status: status.to_string(), ints: 10, params: p })
    }
}

/// `writeIges(doc, opts)` → the text.
pub fn write_iges(doc: &Doc, o: &WriteOpts) -> R<String> {
    Ok(write_iges_report(doc, o)?.text)
}

const DEP: &str = "00010000";
const DEP2D: &str = "00010500";

fn br_item(it: &DocItem) -> Option<BItem> {
    it.surface().map(|sf| BItem { surface: sf.clone(), trim: it.trim.clone() })
}

fn edge_kind_ix(cv: &ACurve) -> usize {
    match cv {
        ACurve::Line { .. } => 0,
        ACurve::Circle { .. } => 1,
        ACurve::Ellipse { .. } => 2,
        ACurve::Ssi(_) => 3,
        ACurve::Bspline(_) => 4,
    }
}

/// `writeIgesReport(doc, opts)`: the text plus what was written for each solid.
pub fn write_iges_report(doc: &Doc, o: &WriteOpts) -> R<IgesReport> {
    let when: String = o
        .time
        .clone()
        .filter(|t| !t.is_empty())
        .unwrap_or_else(iso_time)
        .chars()
        .filter(|ch| *ch != '-' && *ch != ':')
        .collect::<String>()
        .replacen('T', ".", 1)
        .chars()
        .take(15)
        .collect();
    let start = [
        "CadCraft cc-nurbs patch set: B-spline curves (126), B-spline surfaces (128), trimmed surfaces (144, 142), solids (186, 514, 510, 508, 504, 502).",
    ];
    let mut maxc = 1.0f64;
    for it in &doc.items {
        match &it.geom {
            Geom::Curve(cv) => {
                for q in &cv.cvs {
                    for x in q {
                        maxc = js::max(maxc, x.abs());
                    }
                }
            }
            Geom::Surface(sf) => {
                for row in &sf.cvs {
                    for q in row {
                        for x in q {
                            maxc = js::max(maxc, x.abs());
                        }
                    }
                }
            }
        }
    }
    let global: Vec<String> = vec![
        "1H,".into(),
        "1H;".into(),
        holl("CadCraft"),
        holl(&format!("{}.igs", o.name)),
        holl("CadCraft cc-nurbs"),
        holl("cc-nurbs 0.8"),
        "32".into(),
        "38".into(),
        "6".into(),
        "308".into(),
        "15".into(),
        holl(&o.name),
        "1.".into(),
        "2".into(),
        "2HMM".into(),
        "1".into(),
        "1.".into(),
        holl(&when),
        "1.D-6".into(),
        num(maxc).unwrap_or_default(),
        holl(&o.author),
        holl(&o.org),
        "11".into(),
        "0".into(),
        holl(&when),
    ];
    // (a non-finite largest coordinate cannot occur in a clean document)
    let mut w = Wr { ents: Vec::new() };
    let mut in_solid: HashSet<String> = HashSet::new();
    let mut solids_out: Vec<IgesSolid> = Vec::new();
    for b in so::solids(doc) {
        let its_doc: Vec<&DocItem> = b.faces.iter().filter_map(|f| doc.items.iter().find(|i| i.id == *f)).collect();
        let its: Vec<BItem> = its_doc.iter().filter_map(|i| br_item(i)).collect();
        let mut topo_why: Option<&'static str> = None;
        let topo: Option<&Brep> = b.brep.as_ref().filter(|t| {
            o.topology
                && t.sig.is_some()
                && its_doc.len() == t.faces.len()
                && its.len() == its_doc.len()
                && br::check(t).ok
                && t.sig.as_ref().is_some_and(|sg| its.iter().enumerate().all(|(k, it)| sg.get(k) == Some(&br::sig_of(it))))
        });
        if let Some(topo) = topo {
            if topo.faces.iter().any(|f| f.loops.is_empty()) {
                topo_why = Some("face_without_edges");
            } else if br::check(topo).shells != 1 {
                topo_why = Some("shells");
            }
            if topo_why.is_none() {
                let wd = if o.seams {
                    seamed(topo, &its)
                } else {
                    Seamed {
                        vertices: topo.vertices.clone(),
                        edges: topo
                            .edges
                            .iter()
                            .map(|e| WEdge { c: Some(e.c.clone()), curve: None, t: e.t, v: e.v, seam: false })
                            .collect(),
                        loops: topo.faces.iter().map(|f| f.loops.clone()).collect(),
                        outer: topo
                            .faces
                            .iter()
                            .map(|f| matches!(&topo.surfaces[f.s], Rec::Analytic(r) if r.kind == an::SurfKind::Plane) || f.loops.len() == 1)
                            .collect(),
                        seams: 0,
                        seamless: None,
                    }
                };
                let mut vp = vec![502.0, wd.vertices.len() as f64];
                for q in &wd.vertices {
                    vp.extend(q);
                }
                let vl = w.push(Ent { ty: 502, form: 1, label: b.id.clone(), status: "00010000".into(), ints: 2, params: vp });
                let mut kinds = [0usize; 5];
                let mut fitted = 0usize;
                let mut fit_dev = 0.0f64;
                let mut crv: Vec<f64> = Vec::new();
                for e in &wd.edges {
                    if e.seam {
                        let Some(cv) = &e.curve else { continue };
                        crv.push(w.curve126(cv, &b.id, DEP, None));
                        continue;
                    }
                    let Some(ec) = &e.c else { continue };
                    kinds[edge_kind_ix(ec)] += 1;
                    if !matches!(ec, ACurve::Ssi(_)) {
                        let cv = an::to_nurbs(ec, e.t[0], e.t[1]).map_err(cf)?;
                        crv.push(w.curve126(&cv, &b.id, DEP, None));
                        continue;
                    }
                    let (cv, dev) = an::fit_ssi(ec, e.t[0], e.t[1], FIT_TOL).map_err(cf)?;
                    fitted += 1;
                    fit_dev = js::max(fit_dev, dev);
                    crv.push(w.curve126(&cv, &b.id, DEP, None));
                }
                let mut ep = vec![504.0, wd.edges.len() as f64];
                for (i, e) in wd.edges.iter().enumerate() {
                    ep.extend([crv[i], vl, (e.v[0] + 1) as f64, vl, (e.v[1] + 1) as f64]);
                }
                let el = w.push(Ent {
                    ty: 504,
                    form: 1,
                    label: b.id.clone(),
                    status: "00010001".into(),
                    ints: 2 + 5 * wd.edges.len(),
                    params: ep,
                });
                let mut senses: Vec<bool> = Vec::new();
                let mut face_de: Vec<f64> = Vec::new();
                for (k, f) in topo.faces.iter().enumerate() {
                    let (Some(itd), Some(bi)) = (its_doc.get(k), its.get(k)) else { continue };
                    let sf = &bi.surface;
                    let recd = &topo.surfaces[f.s];
                    let sde = w.surface128(sf, &itd.id, DEP);
                    // the 128's own normal (Su × Sv) against the solid's way out of this face
                    let mut sense = f.out > 0;
                    if let Rec::Analytic(r) = recd {
                        let (ua, ub) = s::domain_u(sf);
                        let (va, vb) = s::domain_v(sf);
                        let u = ua + (ub - ua) * 0.37;
                        let v = va + (vb - va) * 0.41;
                        if dot(s::normal(sf, u, v), an::normal_at(r, s::point(sf, u, v))) < 0.0 {
                            sense = !sense;
                        }
                    }
                    senses.push(sense);
                    // the loop that reaches furthest first; a loop with the patch's seam in it is the patch's outline and stays first
                    let fl = &wd.loops[k];
                    let has_seam = |l: &Vec<i64>| l.iter().any(|ce| wd.edges[br::ce_edge(*ce)].seam);
                    let ext: Vec<f64> = fl
                        .iter()
                        .map(|l| {
                            if has_seam(l) {
                                return f64::INFINITY;
                            }
                            let mut bx =
                                [f64::INFINITY, f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
                            for ce in l {
                                let e = &wd.edges[br::ce_edge(*ce)];
                                let Some(ec) = &e.c else { continue };
                                let q = an::cbox(ec, e.t[0], e.t[1]);
                                for j in 0..3 {
                                    bx[j] = js::min(bx[j], q[j]);
                                    bx[j + 3] = js::max(bx[j + 3], q[j + 3]);
                                }
                            }
                            dist([bx[0], bx[1], bx[2]], [bx[3], bx[4], bx[5]])
                        })
                        .collect();
                    let mx = ext.iter().fold(f64::NEG_INFINITY, |a, b| js::max(a, *b));
                    let first = ext.iter().position(|x| *x == mx).unwrap_or(0);
                    let mut order = vec![first];
                    order.extend((0..fl.len()).filter(|i| *i != first));
                    let mut loop_de: Vec<f64> = Vec::new();
                    for li in order {
                        let l = &fl[li];
                        let uses: Vec<(usize, bool)> = if sense {
                            l.iter().map(|ce| (br::ce_edge(*ce), br::ce_fwd(*ce))).collect()
                        } else {
                            l.iter().rev().map(|ce| (br::ce_edge(*ce), !br::ce_fwd(*ce))).collect()
                        };
                        let mut params = vec![508.0, uses.len() as f64];
                        for (e, fwd) in &uses {
                            params.extend([0.0, el, (*e + 1) as f64, if *fwd { 1.0 } else { 0.0 }, 0.0]);
                        }
                        let n = params.len();
                        loop_de.push(w.push(Ent { ty: 508, form: 1, label: itd.id.clone(), status: DEP.into(), ints: n, params }));
                    }
                    let of = if wd.outer[k] { 1.0 } else { 0.0 };
                    let mut fp = vec![510.0, sde, loop_de.len() as f64, of];
                    fp.extend(&loop_de);
                    face_de.push(w.push(Ent {
                        ty: 510,
                        form: 1,
                        label: itd.id.clone(),
                        status: DEP.into(),
                        ints: 4 + loop_de.len(),
                        params: fp,
                    }));
                }
                let mut sp = vec![514.0, face_de.len() as f64];
                for (i, fd) in face_de.iter().enumerate() {
                    sp.extend([*fd, if senses[i] { 1.0 } else { 0.0 }]);
                }
                let shell =
                    w.push(Ent { ty: 514, form: 1, label: b.id.clone(), status: DEP.into(), ints: 2 + 2 * face_de.len(), params: sp });
                w.push(Ent {
                    ty: 186,
                    form: 0,
                    label: b.id.clone(),
                    status: "00000000".into(),
                    ints: 4,
                    params: vec![186.0, shell, 1.0, 0.0],
                });
                for f in &b.faces {
                    in_solid.insert(f.clone());
                }
                let n_l: usize = wd.loops.iter().map(|f| f.len()).sum();
                let (nv, ne, nf) = (wd.vertices.len() as i64, wd.edges.len() as i64, topo.faces.len() as i64);
                solids_out.push(IgesSolid {
                    id: b.id.clone(),
                    name: b.name.clone(),
                    closed: true,
                    topology: true,
                    curves: Some(if kinds[4] > 0 { "fitted" } else { "exact" }),
                    faces: topo.faces.len(),
                    edges: wd.edges.len(),
                    vertices: wd.vertices.len(),
                    loops: n_l,
                    euler: nv - ne + nf - (n_l as i64 - nf),
                    seams: Some(wd.seams),
                    seamless: wd.seamless,
                    fitted: Some(fitted),
                    fit_dev: Some(fit_dev),
                    fitted_edges: Some(kinds[4]),
                    edge_kinds: Some(kinds),
                    ..Default::default()
                });
                continue;
            }
        }
        let sh = st::shell_of(&its, so::TOL);
        let out = match sh {
            Ok(x) => x,
            Err(why) => {
                solids_out.push(IgesSolid { id: b.id.clone(), name: b.name.clone(), closed: false, why: Some(why), ..Default::default() });
                continue;
            }
        };
        let shell = &out.shell;
        let mut vp = vec![502.0, shell.verts.len() as f64];
        for q in &shell.verts {
            vp.extend(q);
        }
        let vl = w.push(Ent { ty: 502, form: 1, label: b.id.clone(), status: "00010000".into(), ints: 2, params: vp });
        let mut crv: Vec<f64> = Vec::new();
        for e in &shell.edges {
            // no zero-length step (two equal points make a repeated knot)
            let mut pts: Vec<P3> = Vec::new();
            for q in &e.pts {
                if pts.last().is_none_or(|l| js::hypot3(q[0] - l[0], q[1] - l[1], q[2] - l[2]) > 1e-9) {
                    pts.push(*q);
                }
            }
            if pts.len() <= 1 {
                pts = vec![e.pts[0], e.pts[e.pts.len() - 1]];
            }
            let cv = c::polyline(&pts).map_err(cf)?;
            crv.push(w.curve126(&cv, &b.id, DEP, None));
        }
        let mut ep = vec![504.0, shell.edges.len() as f64];
        for (i, e) in shell.edges.iter().enumerate() {
            ep.extend([crv[i], vl, (e.v0 + 1) as f64, vl, (e.v1 + 1) as f64]);
        }
        let el =
            w.push(Ent { ty: 504, form: 1, label: b.id.clone(), status: "00010001".into(), ints: 2 + 5 * shell.edges.len(), params: ep });
        let mut face_de: Vec<f64> = Vec::new();
        for (k, f) in shell.faces.iter().enumerate() {
            let Some(itd) = its_doc.get(k) else { continue };
            let sde = w.surface128(&f.item.surface, &itd.id, DEP);
            // loops relative to the surface's own normal: a face whose surface points inward has them turned round
            let mut loop_de: Vec<f64> = Vec::new();
            for l in &f.loops {
                let uses: Vec<(usize, bool)> =
                    if f.sense { l.iter().map(|oe| (oe.e, oe.fwd)).collect() } else { l.iter().rev().map(|oe| (oe.e, !oe.fwd)).collect() };
                let mut params = vec![508.0, uses.len() as f64];
                for (e, fwd) in &uses {
                    params.extend([0.0, el, (*e + 1) as f64, if *fwd { 1.0 } else { 0.0 }, 0.0]);
                }
                let n = params.len();
                loop_de.push(w.push(Ent { ty: 508, form: 1, label: itd.id.clone(), status: DEP.into(), ints: n, params }));
            }
            let mut fp = vec![510.0, sde, loop_de.len() as f64, 1.0];
            fp.extend(&loop_de);
            face_de.push(w.push(Ent { ty: 510, form: 1, label: itd.id.clone(), status: DEP.into(), ints: 4 + loop_de.len(), params: fp }));
        }
        let mut sp = vec![514.0, face_de.len() as f64];
        for (i, fd) in face_de.iter().enumerate() {
            sp.extend([*fd, if shell.faces[i].sense { 1.0 } else { 0.0 }]);
        }
        let shell_de = w.push(Ent { ty: 514, form: 1, label: b.id.clone(), status: DEP.into(), ints: 2 + 2 * face_de.len(), params: sp });
        w.push(Ent { ty: 186, form: 0, label: b.id.clone(), status: "00000000".into(), ints: 4, params: vec![186.0, shell_de, 1.0, 0.0] });
        for f in &b.faces {
            in_solid.insert(f.clone());
        }
        solids_out.push(IgesSolid {
            id: b.id.clone(),
            name: b.name.clone(),
            closed: true,
            curves: Some("polyline"),
            faces: out.stats.faces,
            edges: out.stats.edges,
            vertices: out.stats.vertices,
            loops: out.stats.loops,
            euler: out.stats.euler,
            topology_why: topo_why,
            ..Default::default()
        });
    }
    for it in &doc.items {
        if in_solid.contains(&it.id) {
            continue;
        }
        match &it.geom {
            Geom::Curve(cv) => {
                w.curve126(cv, &it.id, "00000000", None);
            }
            Geom::Surface(sf) => {
                let Some(tr) = &it.trim else {
                    w.surface128(sf, &it.id, "00000000");
                    continue;
                };
                let sde = w.surface128(sf, &it.id, DEP);
                let on_surface = |w: &mut Wr, l: &Vec<[f64; 2]>| -> R<f64> {
                    let mut ring: Vec<P3> = l.iter().map(|q| [q[0], q[1], 0.0]).collect();
                    if let Some(f0) = l.first() {
                        ring.push([f0[0], f0[1], 0.0]);
                    }
                    let bcv = c::polyline(&ring).map_err(cf)?;
                    let b = w.curve126(&bcv, &it.id, DEP2D, Some([0.0, 0.0, 1.0]));
                    let size = s::size(sf);
                    let mut p3: Vec<P3> = Vec::new();
                    // each (u, v) step followed on the surface; no zero-length step where two (u, v) points are one point in space
                    let mut pts: Vec<P3> = t::on_surface(sf, l, 1e-3, 512).iter().map(|q| q.p).collect();
                    if let Some(f0) = l.first() {
                        pts.push(s::point(sf, f0[0], f0[1]));
                    }
                    for p in pts {
                        if p3.last().is_none_or(|q| js::hypot3(p[0] - q[0], p[1] - q[1], p[2] - q[2]) > 1e-9 * size) {
                            p3.push(p);
                        }
                    }
                    if p3.len() <= 1 {
                        let p0 = p3.first().copied().unwrap_or([0.0; 3]);
                        p3 = vec![p0, p0];
                    }
                    let mcv = c::polyline(&p3).map_err(cf)?;
                    let m = w.curve126(&mcv, &it.id, DEP, None);
                    // CRTN 0 (unspecified), SPTR, BPTR, CPTR, PREF 1 (the (u, v) curve on the surface is the one to use)
                    Ok(w.push(Ent {
                        ty: 142,
                        form: 0,
                        label: it.id.clone(),
                        status: DEP.into(),
                        ints: 6,
                        params: vec![142.0, 0.0, sde, b, m, 1.0],
                    }))
                };
                let outer = match &tr.outer {
                    Some(l) => on_surface(&mut w, l)?,
                    None => 0.0,
                };
                let mut holes: Vec<f64> = Vec::new();
                for h in &tr.holes {
                    holes.push(on_surface(&mut w, h)?);
                }
                let mut p = vec![144.0, sde, if outer != 0.0 { 1.0 } else { 0.0 }, holes.len() as f64, outer];
                p.extend(&holes);
                w.push(Ent { ty: 144, form: 0, label: it.id.clone(), status: "00000000".into(), ints: 5 + holes.len(), params: p });
            }
        }
    }
    let mut dir: Vec<String> = Vec::new();
    let mut par: Vec<String> = Vec::new();
    for (k, e) in w.ents.iter().enumerate() {
        let de = 2 * k + 1;
        let mut toks: Vec<String> = Vec::with_capacity(e.params.len());
        for (i, x) in e.params.iter().enumerate() {
            toks.push(if i < e.ints { js::num_str(*x) } else { num(*x)? });
        }
        let lines = wrap(&toks, 64);
        let first = par.len() + 1;
        for ln in &lines {
            par.push(format!("{} {}", pad_end(ln, 64), pad_start(&de.to_string(), 7, ' ')));
        }
        let lbl: String = e.label.chars().take(8).collect();
        let ty = e.ty.to_string();
        dir.push([f8(&ty), f8(&first.to_string()), f8("0"), f8("0"), f8("0"), f8("0"), f8("0"), f8("0")].concat() + &e.status);
        dir.push(
            [
                f8(&ty),
                f8("0"),
                f8("0"),
                f8(&lines.len().to_string()),
                f8(&e.form.to_string()),
                f8(""),
                f8(""),
                pad_start(&lbl, 8, ' '),
                f8("0"),
            ]
            .concat(),
        );
    }
    let s1: Vec<String> = start.iter().enumerate().map(|(i, t)| rec(t, 'S', i + 1)).collect();
    let g1: Vec<String> = wrap(&global, 72).iter().enumerate().map(|(i, t)| rec(t, 'G', i + 1)).collect();
    let d1: Vec<String> = dir.iter().enumerate().map(|(i, t)| rec(t, 'D', i + 1)).collect();
    let p1: Vec<String> = par.iter().enumerate().map(|(i, t)| rec(t, 'P', i + 1)).collect();
    let tl = rec(
        &format!(
            "S{}G{}D{}P{}",
            pad_start(&s1.len().to_string(), 7, '0'),
            pad_start(&g1.len().to_string(), 7, '0'),
            pad_start(&d1.len().to_string(), 7, '0'),
            pad_start(&p1.len().to_string(), 7, '0')
        ),
        'T',
        1,
    );
    let mut all: Vec<String> = Vec::new();
    all.extend(s1);
    all.extend(g1);
    all.extend(d1);
    all.extend(p1);
    all.push(tl);
    Ok(IgesReport { text: all.join("\n") + "\n", solids: solids_out })
}

// ------------------------------------------------------------------------------------------------ reading

/// One free-format parameter: a number or text, or a Hollerith string.
#[derive(Clone, Debug, PartialEq)]
pub enum Param {
    Text(String),
    Holl(String),
}

/// `freeParams(text, pd, rd)`: free-format parameters, Hollerith strings kept whole.
pub fn free_params(text: &[char], pd: char, rd: char) -> Vec<Param> {
    let mut out: Vec<Param> = Vec::new();
    let mut i = 0usize;
    let mut cur = String::new();
    while i < text.len() {
        let ch = text[i];
        if ch.is_ascii_digit() && js::trim(&cur).is_empty() {
            let mut j = i;
            while j < text.len() && text[j].is_ascii_digit() {
                j += 1;
            }
            if text.get(j) == Some(&'H') {
                let n: usize = text[i..j].iter().collect::<String>().parse().unwrap_or(usize::MAX);
                let a = (j + 1).min(text.len());
                let b = j.saturating_add(1).saturating_add(n).min(text.len());
                out.push(Param::Holl(text[a..b].iter().collect()));
                i = j.saturating_add(1).saturating_add(n);
                while i < text.len() && text[i] == ' ' {
                    i += 1;
                }
                if text.get(i) == Some(&pd) || text.get(i) == Some(&rd) {
                    if text.get(i) == Some(&rd) {
                        return out;
                    }
                    i += 1;
                }
                cur.clear();
                continue;
            }
        }
        if ch == pd || ch == rd {
            out.push(Param::Text(js::trim(&cur).to_string()));
            cur.clear();
            if ch == rd {
                return out;
            }
            i += 1;
            continue;
        }
        cur.push(ch);
        i += 1;
    }
    if !js::trim(&cur).is_empty() {
        out.push(Param::Text(js::trim(&cur).to_string()));
    }
    out
}

/// `fnum(s)`: a real (`1.5D-3` too); empty is 0; a non-finite one is `nurbs.err.iges_number`.
pub fn fnum(s: &str) -> R<f64> {
    if s.is_empty() {
        return Ok(0.0);
    }
    let v = js::str_num(&s.replacen(['D', 'd'], "E", 1));
    if !v.is_finite() {
        return Err(cf("nurbs.err.iges_number"));
    }
    Ok(v)
}

fn unit_scale(flag: i64) -> f64 {
    match flag {
        1 => 25.4,
        2 => 1.0,
        3 => 25.4 * 12.0,
        4 => 1609344.0,
        5 => 1e6,
        6 => 1000.0,
        7 => 1e6,
        8 => 1e-3,
        9 => 1e-3,
        10 => 10.0,
        11 => 25.4e-6,
        _ => 1.0,
    }
}

/// What reading found for one solid.
#[derive(Clone, Debug, Default)]
pub struct IgesSolidRead {
    pub id: String,
    pub name: String,
    pub faces: usize,
    /// `file`, `derived` or `none`
    pub topology: &'static str,
    pub curves: Option<&'static str>,
    pub edges: Option<usize>,
    pub upgraded: Option<usize>,
    pub upgrade_off: Option<f64>,
    pub fitted_edges: Option<usize>,
    pub fit_dev: Option<f64>,
    pub relaid: Option<bool>,
    pub file_why: Option<String>,
}

/// `readIgesReport(text)`.
#[derive(Clone, Debug)]
pub struct ReadReport {
    pub doc: Doc,
    pub solids: Vec<IgesSolidRead>,
}

struct Ents {
    ty: i64,
    p: Vec<String>,
    label: String,
}

struct Rd<'a> {
    p: &'a [String],
    at: usize,
}
impl<'a> Rd<'a> {
    fn new(e: &'a Ents) -> Rd<'a> {
        Rd { p: &e.p, at: 1 }
    }
    fn take(&mut self, n: f64) -> R<Vec<f64>> {
        if n < 0.0 || (self.at as f64) + n > self.p.len() as f64 || n > 5e6 {
            return Err(cf("nurbs.err.iges_entity"));
        }
        let n = n as usize;
        let mut o = Vec::with_capacity(n);
        for x in &self.p[self.at..self.at + n] {
            o.push(fnum(x)?);
        }
        self.at += n;
        Ok(o)
    }
}

fn is_int(x: f64) -> bool {
    js::is_integer(x)
}
fn key_of(de: f64) -> Option<i64> {
    if is_int(de) && de.abs() < 1e15 { Some(de as i64) } else { None }
}

struct Use {
    key: (i64, i64),
    ed: f64,
    curve: f64,
    flag: f64,
}

struct FFace {
    s: Rc<Surface>,
    trim: Option<Trim>,
    flag: f64,
    loops: Vec<Vec<Use>>,
}

struct Src {
    name: String,
    faces: Vec<FFace>,
    sof: f64,
}

struct Ig {
    ents: BTreeMap<i64, Rc<Ents>>,
    used: HashSet<i64>,
    scale: f64,
}

impl Ig {
    fn get(&mut self, de: f64, types: &[i64]) -> R<Rc<Ents>> {
        let e = key_of(de).and_then(|k| self.ents.get(&k).map(|e| (k, e.clone())));
        match e {
            Some((k, e)) if types.contains(&e.ty) => {
                self.used.insert(k);
                Ok(e)
            }
            _ => Err(cf("nurbs.err.iges_pointer")),
        }
    }
    fn curve_of(&self, e: &Ents, sc: f64) -> R<Curve> {
        let mut rd = Rd::new(e);
        let h = rd.take(6.0)?;
        let (k, m, poly) = (h[0], h[1], h[4]);
        if !is_int(k) || !is_int(m) || k < 1.0 || m < 1.0 {
            return Err(cf("nurbs.err.iges_entity"));
        }
        let ku = k as usize;
        let knots = rd.take(k + m + 2.0)?;
        let w = rd.take(k + 1.0)?;
        let xyz = rd.take(3.0 * (k + 1.0))?;
        let cvs: Vec<P3> = (0..=ku).map(|i| [xyz[3 * i] * sc, xyz[3 * i + 1] * sc, xyz[3 * i + 2] * sc]).collect();
        c::clean_curve(m as i64, &knots, &cvs, if poly == 1.0 { None } else { Some(&w) }, c::MAX_CVS, c::MAX_DEG).map_err(cf)
    }
    fn surface_of(&self, e: &Ents) -> R<Surface> {
        let mut rd = Rd::new(e);
        let h = rd.take(9.0)?;
        let (k1, k2, m1, m2, poly) = (h[0], h[1], h[2], h[3], h[6]);
        if ![k1, k2, m1, m2].iter().all(|x| is_int(*x) && *x >= 1.0) {
            return Err(cf("nurbs.err.iges_entity"));
        }
        if (k1 + 1.0) * (k2 + 1.0) > 2e6 {
            return Err(Fail::with("nurbs.err.too_many", vec![("max", FailVar::Num(2e6))]));
        }
        let ku = rd.take(k1 + m1 + 2.0)?;
        let kv = rd.take(k2 + m2 + 2.0)?;
        let ww = rd.take((k1 + 1.0) * (k2 + 1.0))?;
        let x = rd.take(3.0 * (k1 + 1.0) * (k2 + 1.0))?;
        let (n1, n2) = (k1 as usize + 1, k2 as usize + 1);
        let mut cvs: Vec<Vec<P3>> = vec![vec![[0.0; 3]; n2]; n1];
        let mut w: Vec<Vec<f64>> = vec![vec![0.0; n2]; n1];
        let mut n = 0usize;
        for j in 0..n2 {
            for i in 0..n1 {
                cvs[i][j] = [x[3 * n] * self.scale, x[3 * n + 1] * self.scale, x[3 * n + 2] * self.scale];
                w[i][j] = ww[n];
                n += 1;
            }
        }
        s::clean_surface(m1 as i64, m2 as i64, &ku, &kv, &cvs, if poly == 1.0 { None } else { Some(&w) }, c::MAX_CVS, c::MAX_DEG)
            .map_err(cf)
    }
    /// Points of a (u, v) curve (126, or a 102 of 126s): parameter space is never scaled.
    fn uv_points(&mut self, de: f64, depth: usize) -> R<Vec<[f64; 2]>> {
        let e = self.get(de, &[126, 102])?;
        if e.ty == 102 {
            if depth > 2 {
                return Err(cf("nurbs.err.iges_entity"));
            }
            let n = Rd::new(&e).take(1.0)?[0];
            if !is_int(n) || !(1.0..=10000.0).contains(&n) {
                return Err(cf("nurbs.err.iges_entity"));
            }
            let mut out = Vec::new();
            let list = Rd::new(&e).take(1.0 + n)?;
            for p in &list[1..] {
                out.extend(self.uv_points(*p, depth + 1)?);
            }
            return Ok(out);
        }
        let cv = self.curve_of(&e, 1.0)?;
        if cv.deg == 1 && cv.w.is_none() {
            return Ok(cv.cvs.iter().map(|q| [q[0], q[1]]).collect());
        }
        let (a, b) = c::domain(&cv);
        let n = js::min(1024.0, js::max(32.0, cv.cvs.len() as f64 * 8.0)) as usize;
        Ok((0..=n)
            .map(|i| {
                let q = c::point(&cv, a + (b - a) * i as f64 / n as f64);
                [q[0], q[1]]
            })
            .collect())
    }
    fn model_points(&mut self, de: f64, depth: usize) -> R<Vec<P3>> {
        let e = self.get(de, &[126, 102])?;
        if e.ty == 102 {
            if depth > 2 {
                return Err(cf("nurbs.err.iges_entity"));
            }
            let n = Rd::new(&e).take(1.0)?[0];
            if !is_int(n) || !(1.0..=10000.0).contains(&n) {
                return Err(cf("nurbs.err.iges_entity"));
            }
            let list = Rd::new(&e).take(1.0 + n)?;
            let mut out = Vec::new();
            for p in &list[1..] {
                out.extend(self.model_points(*p, depth + 1)?);
            }
            return Ok(out);
        }
        let cv = self.curve_of(&e, self.scale)?;
        if cv.deg == 1 && cv.w.is_none() {
            return Ok(cv.cvs.clone());
        }
        let (a, b) = c::domain(&cv);
        let n = js::min(1024.0, js::max(32.0, cv.cvs.len() as f64 * 8.0)) as usize;
        Ok((0..=n).map(|i| c::point(&cv, a + (b - a) * i as f64 / n as f64)).collect())
    }
    /// One boundary (a 142) → a loop in the surface's (u, v) plane.
    fn loop_of(&mut self, de: f64, sf: &Surface) -> R<Vec<[f64; 2]>> {
        let e = self.get(de, &[142])?;
        let h = Rd::new(&e).take(5.0)?;
        let (bp, cp) = (h[2], h[3]);
        if cp > 0.0 {
            if let Some(k) = key_of(cp) {
                if self.ents.contains_key(&k) {
                    self.used.insert(k);
                }
            }
        }
        if bp > 0.0 {
            return self.uv_points(bp, 0);
        }
        if cp <= 0.0 || cp.is_nan() {
            return Err(cf("nurbs.err.iges_entity"));
        }
        let mut uv0: Option<(f64, f64)> = None;
        let mut out = Vec::new();
        for p in self.model_points(cp, 0)? {
            let r = s::closest_point(sf, p, uv0);
            uv0 = Some((r.0, r.1));
            out.push([r.0, r.1]);
        }
        Ok(out)
    }
}

fn label_of(e: &Ents) -> Option<String> {
    if !e.label.is_empty() && e.label.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '.' || ch == '-') {
        Some(e.label.clone())
    } else {
        None
    }
}

/// `readIges(text)` → the patch set (every 144 as a trimmed surface; every 126 and 128 no 144 uses; units converted to mm).
pub fn read_iges(text: &str) -> R<Doc> {
    Ok(read_iges_report(text)?.doc)
}

fn br_items(its: &[DocItem]) -> Vec<BItem> {
    its.iter().filter_map(br_item).collect()
}

/// An edge of the file's topology while it is built.
struct FEdge {
    i: usize,
    c: ACurve,
    t: [f64; 2],
    v: [usize; 2],
    rev: bool,
}

struct FileTopo {
    brep: Brep,
    upgraded: usize,
    upgrade_off: f64,
}

struct VList {
    n: f64,
    xyz: Vec<f64>,
}
struct EList {
    a: Vec<f64>,
}

/// The file's own vertices, edges and loops as the solid's topology (the way step.readStep reads STEP's).
fn file_topology(ig: &mut Ig, b: &Src, its: &[DocItem]) -> R<Option<FileTopo>> {
    if b.sof != 1.0 {
        return Ok(None);
    }
    let scale = ig.scale;
    let mut vlists: HashMap<i64, VList> = HashMap::new();
    let mut elists: HashMap<i64, EList> = HashMap::new();
    let mut v_of: HashMap<(i64, i64), usize> = HashMap::new();
    let mut vertices: Vec<P3> = Vec::new();
    let mut e_of: HashMap<(i64, i64), usize> = HashMap::new();
    let mut edges: Vec<FEdge> = Vec::new();
    let mut users: Vec<Vec<usize>> = Vec::new();
    let mut faces: Vec<BFace> = Vec::new();
    let mut surfaces: Vec<Rec> = Vec::new();
    for (k, it) in its.iter().enumerate() {
        let Some(f) = b.faces.get(k) else { return Ok(None) };
        let Some(sf) = it.surface() else { return Ok(None) };
        if f.flag != 0.0 && f.flag != 1.0 {
            return Ok(None);
        }
        let g = an::recognise(sf);
        let recd = match (&g.rec, &g.map) {
            (Some(r), Some(_)) => Rec::Analytic(*r),
            _ => Rec::Nurbs,
        };
        let mut loops: Vec<Vec<i64>> = Vec::new();
        for uses in &f.loops {
            let mut ces: Vec<i64> = Vec::new();
            for u in uses {
                if u.flag != 0.0 && u.flag != 1.0 {
                    return Ok(None);
                }
                // the edge of this use
                let ei = match e_of.get(&u.key) {
                    Some(i) => *i,
                    None => {
                        let ed_key = u.key.0;
                        if !elists.contains_key(&ed_key) {
                            let ee = ig.get(u.ed, &[504])?;
                            let mut tk = Rd::new(&ee);
                            let cnt = tk.take(1.0)?[0];
                            if !is_int(cnt) || cnt < 1.0 || cnt > br::MAX_EDGES as f64 {
                                return Err(cf("nurbs.err.iges_entity"));
                            }
                            let a = tk.take(5.0 * cnt)?;
                            elists.insert(ed_key, EList { a });
                        }
                        let l = elists.get(&ed_key).ok_or_else(|| cf("nurbs.err.iges_entity"))?;
                        let o = 5 * (u.key.1 as usize - 1);
                        if edges.len() >= br::MAX_EDGES {
                            return Err(Fail::with("nurbs.err.too_many", vec![("max", FailVar::Num(br::MAX_EDGES as f64))]));
                        }
                        let (cde, v0de, v0nx, v1de, v1nx) = (l.a[o], l.a[o + 1], l.a[o + 2], l.a[o + 3], l.a[o + 4]);
                        let ce = ig.get(cde, &[126])?;
                        let cv = ig.curve_of(&ce, scale)?;
                        let mut vid = |ig: &mut Ig, de: f64, ndx: f64| -> R<usize> {
                            let kk = (de as i64, ndx as i64);
                            if let Some(i) = v_of.get(&kk) {
                                return Ok(*i);
                            }
                            let dk = key_of(de).unwrap_or(i64::MIN);
                            if !vlists.contains_key(&dk) {
                                let ve = ig.get(de, &[502])?;
                                let mut r = Rd::new(&ve);
                                let n = r.take(1.0)?[0];
                                if !is_int(n) || n < 1.0 || n > br::MAX_VERTICES as f64 {
                                    return Err(cf("nurbs.err.iges_entity"));
                                }
                                let mut r2 = Rd::new(&ve);
                                let xyz = r2.take(1.0 + 3.0 * n)?;
                                vlists.insert(dk, VList { n, xyz });
                            }
                            let l = vlists.get(&dk).ok_or_else(|| cf("nurbs.err.iges_pointer"))?;
                            if !is_int(ndx) || ndx < 1.0 || ndx > l.n || vertices.len() >= br::MAX_VERTICES {
                                return Err(cf("nurbs.err.iges_pointer"));
                            }
                            let nx = ndx as usize;
                            let i = vertices.len();
                            vertices.push([l.xyz[3 * nx - 2] * scale, l.xyz[3 * nx - 1] * scale, l.xyz[3 * nx] * scale]);
                            v_of.insert(kk, i);
                            Ok(i)
                        };
                        let a = vid(ig, v0de, v0nx)?;
                        let z = vid(ig, v1de, v1nx)?;
                        // the curve runs from the start vertex to the end vertex; one written the other way round is taken as it lies
                        let (da, db) = c::domain(&cv);
                        let fwd = dist(c::point(&cv, da), vertices[a]) <= dist(c::point(&cv, db), vertices[a]);
                        let i = edges.len();
                        edges.push(FEdge {
                            i,
                            c: an::bspline_curve(cv, 0.0),
                            t: [da, db],
                            v: if fwd { [a, z] } else { [z, a] },
                            rev: !fwd,
                        });
                        users.push(Vec::new());
                        e_of.insert(u.key, i);
                        i
                    }
                };
                ces.push((ei as i64 + 1) * if (u.flag == 1.0) != edges[ei].rev { 1 } else { -1 });
            }
            if f.flag == 0.0 {
                ces = ces.iter().rev().map(|x| -x).collect();
            }
            let all: HashSet<i64> = ces.iter().copied().collect();
            let ces: Vec<i64> = ces.into_iter().filter(|x| !all.contains(&-x)).collect();
            let be: Vec<BEdge> = edges.iter().map(|e| BEdge { c: e.c.clone(), t: e.t, v: e.v }).collect();
            for part in br::split_loops(&ces, &be) {
                for x in &part {
                    users[br::ce_edge(*x)].push(k);
                }
                loops.push(part);
            }
        }
        // which way is out: along the 128's own normal when the shell uses the face as it is; the topology says it about the record's
        let mut out: i32 = if f.flag == 1.0 { 1 } else { -1 };
        if let Rec::Analytic(r) = &recd {
            let (ua, ub) = s::domain_u(sf);
            let (va, vb) = s::domain_v(sf);
            let u = ua + (ub - ua) * 0.37;
            let v = va + (vb - va) * 0.41;
            if dot(s::normal(sf, u, v), an::normal_at(r, s::point(sf, u, v))) < 0.0 {
                out = -out;
            }
        }
        surfaces.push(recd);
        faces.push(BFace { s: k, out, loops });
    }
    let mut size = 0.0f64;
    for it in its {
        if let Some(sf) = it.surface() {
            size = js::max(size, s::size(sf));
        }
    }
    let mut upgraded = 0usize;
    let mut upgrade_off = 0.0f64;
    for ei in 0..edges.len() {
        if users[ei].len() != 2 {
            continue;
        }
        let (fa, fb) = (users[ei][0], users[ei][1]);
        let (ra, rb) = (&surfaces[fa], &surfaces[fb]);
        let ACurve::Bspline(sp) = &edges[ei].c else { continue };
        let cv = sp.curve.clone();
        let (da, db) = c::domain(&cv);
        // points of the file's curve: a polyline's own corners (they are the points its writer put on the edge), else 25 along it
        let pts: Vec<P3> = if cv.deg == 1 && cv.w.is_none() {
            let n = cv.cvs.len() - 1;
            let m = n.min(96);
            (0..=m).map(|i| cv.cvs[js::round(n as f64 * i as f64 / m as f64) as usize]).collect()
        } else {
            (0..25).map(|i| c::point(&cv, da + (db - da) * i as f64 / 24.0)).collect()
        };
        let x = match (ra, rb) {
            (Rec::Analytic(a), Rec::Analytic(bb)) if fa != fb => {
                br::exact_edge(a, bb, &pts, 1e-9 * size, js::max(UPGRADE_TOL, UPGRADE_REL * size))
            }
            _ => None,
        };
        let Some(x) = x else {
            // kept as the file's curve, marked fitted: its measured distance from its two faces
            let mut dev = 0.0f64;
            for p in &pts {
                for fk in [fa, fb] {
                    let d = match &surfaces[fk] {
                        Rec::Nurbs => its[fk].surface().map_or(0.0, |sf| s::closest_point(sf, *p, None).3),
                        Rec::Analytic(r) => an::sdist(r, *p),
                    };
                    dev = js::max(dev, d);
                }
            }
            edges[ei].c = an::bspline_curve(cv, dev);
            continue;
        };
        // the exact curve's own direction may be the other way: the co-edges follow
        if x.rev {
            edges[ei].v = [edges[ei].v[1], edges[ei].v[0]];
            for fk in [fa, fb] {
                for l in faces[fk].loops.iter_mut() {
                    for ce in l.iter_mut() {
                        if br::ce_edge(*ce) == edges[ei].i {
                            *ce = -*ce;
                        }
                    }
                }
            }
        }
        // its range ends at the file's own vertices (their parameters on it; the check below holds them to the curve)
        let per = an::period(&x.c);
        let near = |p: P3, tt: f64| -> f64 {
            let mut q = an::cparam(&x.c, p);
            if js::truthy(per) {
                q += per * js::round((tt - q) / per);
            }
            q
        };
        let (v0, v1) = (edges[ei].v[0], edges[ei].v[1]);
        let mut tt = if v0 == v1 && js::truthy(per) {
            [near(vertices[v0], x.t[0]), 0.0]
        } else {
            [near(vertices[v0], x.t[0]), near(vertices[v1], x.t[1])]
        };
        if v0 == v1 && js::truthy(per) {
            tt[1] = tt[0] + per;
        }
        if !(tt[1] > tt[0]) {
            tt = x.t;
        }
        edges[ei].c = x.c;
        edges[ei].t = tt;
        upgraded += 1;
        upgrade_off = js::max(upgrade_off, x.off);
    }
    let used: HashSet<usize> = faces.iter().flat_map(|f| f.loops.iter().flat_map(|l| l.iter().map(|ce| br::ce_edge(*ce)))).collect();
    let mut emap: HashMap<usize, usize> = HashMap::new();
    let mut vmap: HashMap<usize, usize> = HashMap::new();
    let mut e2: Vec<BEdge> = Vec::new();
    let mut v2: Vec<P3> = Vec::new();
    for ed in &edges {
        if !used.contains(&ed.i) {
            continue;
        }
        emap.insert(ed.i, e2.len());
        let mut vn = [0usize; 2];
        for (j, vv) in ed.v.iter().enumerate() {
            vn[j] = *vmap.entry(*vv).or_insert_with(|| {
                v2.push(vertices[*vv]);
                v2.len() - 1
            });
        }
        e2.push(BEdge { c: ed.c.clone(), t: ed.t, v: vn });
    }
    for f in faces.iter_mut() {
        for l in f.loops.iter_mut() {
            for ce in l.iter_mut() {
                let m = emap.get(&br::ce_edge(*ce)).copied().unwrap_or(0) as i64;
                *ce = (m + 1) * ce.signum();
            }
        }
    }
    let raw = Brep { surfaces, vertices: v2, edges: e2, faces, sig: None, tol: None };
    let items = br_items(its);
    let json = br::brep_to_json(&br::with_sig(&raw, &items));
    Ok(br::clean_brep(&json, &items).map(|brep| FileTopo { brep, upgraded, upgrade_off }))
}

fn fresh_doc_with_solids(doc: &Doc, list: Vec<SolidRec>) -> R<Doc> {
    let d = Doc { solids: Some(list), ..doc.clone() };
    let j = nd::to_json(&d);
    nd::clean_doc(&j, &nd::CAPS)
}

/// `readIgesReport(text)`: the patch set and how each solid's topology was found.
pub fn read_iges_report(text: &str) -> R<ReadReport> {
    if text.len() > MAX_BYTES {
        return Err(cf("nurbs.err.too_big"));
    }
    let mut sec: [Vec<Vec<char>>; 4] = [Vec::new(), Vec::new(), Vec::new(), Vec::new()];
    for l in text.split('\n') {
        let l = l.strip_suffix('\r').unwrap_or(l);
        let ch: Vec<char> = l.chars().collect();
        if ch.len() < 73 {
            continue;
        }
        let ix = match ch[72] {
            'S' => 0,
            'G' => 1,
            'D' => 2,
            'P' => 3,
            _ => continue,
        };
        sec[ix].push(ch[..72].to_vec());
    }
    let [_, sg, sd, sp] = sec;
    if sg.is_empty() || sd.is_empty() {
        return Err(cf("nurbs.err.iges_not"));
    }
    let gtext: Vec<char> = sg.iter().flatten().copied().collect();
    let mut pd = ',';
    let mut rd = ';';
    if gtext.len() >= 3 && gtext[0] == '1' && gtext[1] == 'H' {
        pd = gtext[2];
    }
    let g0 = free_params(&gtext, pd, '\u{0}');
    if let Some(Param::Holl(h)) = g0.get(1) {
        if let Some(ch) = h.chars().next() {
            rd = ch;
        }
    }
    let gp = free_params(&gtext, pd, rd);
    let unit_flag = js::round(fnum(match gp.get(13) {
        Some(Param::Text(s)) => s,
        _ => "2",
    })?);
    let scale = unit_scale(unit_flag as i64);
    // every entity by its Directory Entry number first
    let want = [102, 126, 128, 142, 144, 186, 502, 504, 508, 510, 514];
    let mut ents: BTreeMap<i64, Rc<Ents>> = BTreeMap::new();
    let mut k = 0usize;
    while k + 1 < sd.len() {
        let a = &sd[k];
        let b = &sd[k + 1];
        let sl = |l: &Vec<char>, x: usize, y: usize| -> String { l.iter().skip(x).take(y - x).collect() };
        let ty = js::str_num(&sl(a, 0, 8));
        let ptr = js::str_num(&sl(a, 8, 16));
        let cnt = js::str_num(&sl(b, 24, 32));
        let label = js::trim(&sl(b, 56, 64)).to_string();
        k += 2;
        if !is_int(ty) || !want.contains(&(ty as i64)) {
            continue;
        }
        if !(ptr >= 1.0) || !(cnt >= 1.0) || ptr.trunc() - 1.0 + cnt.trunc() > sp.len() as f64 {
            return Err(cf("nurbs.err.iges_pointer"));
        }
        let (p0, pc) = (ptr.trunc() as usize - 1, cnt.trunc() as usize);
        let body: Vec<char> = sp[p0..p0 + pc].iter().flat_map(|l| l.iter().take(64).copied()).collect();
        let p: Vec<String> = free_params(&body, pd, rd)
            .into_iter()
            .map(|x| match x {
                Param::Text(s) => s,
                Param::Holl(_) => "0".to_string(),
            })
            .collect();
        if js::str_num(p.first().map_or("", |s| s.as_str())) != ty {
            return Err(cf("nurbs.err.iges_entity"));
        }
        ents.insert(k as i64 - 1, Rc::new(Ents { ty: ty as i64, p, label }));
    }
    let mut ig = Ig { ents, used: HashSet::new(), scale };
    let mut report: Vec<IgesSolidRead> = Vec::new();
    let mut doc = nd::new_doc();
    let keys: Vec<i64> = ig.ents.keys().copied().collect();
    for de in &keys {
        let e = ig.ents[de].clone();
        if e.ty != 144 {
            continue;
        }
        let h = Rd::new(&e).take(4.0)?;
        let (spd, n1, n2, po) = (h[0], h[1], h[2], h[3]);
        if !is_int(n2) || n2 < 0.0 || n2 > t::MAX_LOOPS as f64 {
            return Err(cf("nurbs.err.iges_entity"));
        }
        let holes_de: Vec<f64> = Rd::new(&e).take(4.0 + n2)?[4..].to_vec();
        let se = ig.get(spd, &[128])?;
        let sf = ig.surface_of(&se)?;
        let outer = if n1 == 1.0 && po > 0.0 { Some(ig.loop_of(po, &sf)?) } else { None };
        let mut holes: Vec<Vec<[f64; 2]>> = Vec::new();
        for hd in &holes_de {
            holes.push(ig.loop_of(*hd, &sf)?);
        }
        let trim = t::clean_trim(outer.as_deref(), Some(&holes), &sf)?;
        ig.used.insert(*de);
        let (d1, id) = nd::add(&doc, Geom::Surface(sf), "", label_of(&e).as_deref());
        doc = match trim {
            Some(tr) => nd::set_trim_to(&d1, &id, Some(tr))?,
            None => d1,
        };
    }
    // solids: each 186 -> its closed shell -> faces (over a 128) -> loops of edge uses -> edge lists -> curves
    let mut surf_of_de: HashMap<i64, Rc<Surface>> = HashMap::new();
    let mut solid_list: Vec<Src> = Vec::new();
    for de in &keys {
        let e = ig.ents[de].clone();
        if e.ty != 186 {
            continue;
        }
        let h = Rd::new(&e).take(2.0)?;
        let (sh_de, sof) = (h[0], h[1]);
        let sh = ig.get(sh_de, &[514])?;
        let n = Rd::new(&sh).take(1.0)?[0];
        if !is_int(n) || n < 1.0 || n > 1e6 {
            return Err(cf("nurbs.err.iges_entity"));
        }
        let fl: Vec<f64> = Rd::new(&sh).take(1.0 + 2.0 * n)?[1..].to_vec();
        let mut faces: Vec<FFace> = Vec::new();
        for i in 0..n as usize {
            let fe = ig.get(fl[2 * i], &[510])?;
            let hh = Rd::new(&fe).take(3.0)?;
            let (sd_, nl, of) = (hh[0], hh[1], hh[2]);
            if !is_int(nl) || nl < 1.0 || nl > t::MAX_LOOPS as f64 {
                return Err(cf("nurbs.err.iges_entity"));
            }
            let loop_de: Vec<f64> = Rd::new(&fe).take(3.0 + nl)?[3..].to_vec();
            let sk = key_of(sd_);
            let sf: Rc<Surface> = match sk.and_then(|k| surf_of_de.get(&k)) {
                Some(x) => x.clone(),
                None => {
                    let se = ig.get(sd_, &[128])?;
                    let x = Rc::new(ig.surface_of(&se)?);
                    if let Some(k) = sk {
                        surf_of_de.insert(k, x.clone());
                    }
                    x
                }
            };
            let mut loop_uses: Vec<Vec<Use>> = Vec::new();
            let mut list: Vec<Bound> = Vec::new();
            for (kk, ld) in loop_de.iter().enumerate() {
                let le = ig.get(*ld, &[508])?;
                let mut take = Rd::new(&le);
                let m = take.take(1.0)?[0];
                if !is_int(m) || m < 1.0 || m > 1e6 {
                    return Err(cf("nurbs.err.iges_entity"));
                }
                let mut uses: Vec<Use> = Vec::new();
                for _ in 0..m as usize {
                    let q = take.take(5.0)?;
                    let (ty, ed, ndx, flag, kq) = (q[0], q[1], q[2], q[3], q[4]);
                    if !is_int(kq) || kq < 0.0 {
                        return Err(cf("nurbs.err.iges_entity"));
                    }
                    take.take(2.0 * kq)?;
                    if ty != 0.0 {
                        continue; // a pole (a vertex use): no curve
                    }
                    let el = ig.get(ed, &[504])?;
                    let mut tk = Rd::new(&el);
                    let cnt = tk.take(1.0)?[0];
                    if !is_int(ndx) || ndx < 1.0 || ndx > cnt {
                        return Err(cf("nurbs.err.iges_pointer"));
                    }
                    let a = tk.take(5.0 * cnt)?;
                    uses.push(Use { key: (ed as i64, ndx as i64), ed, curve: a[5 * (ndx as usize - 1)], flag });
                }
                // a loop on a closed surface walks its seam twice: it is read from the seam
                let seam = uses.iter().enumerate().position(|(i, u)| uses.iter().enumerate().any(|(j, v)| j != i && v.key == u.key));
                if let Some(sm) = seam {
                    if sm > 0 {
                        uses.rotate_left(sm);
                    }
                }
                let mut pts3: Vec<P3> = Vec::new();
                for u in &uses {
                    let mut pts = ig.model_points(u.curve, 0)?;
                    if u.flag == 0.0 {
                        pts.reverse();
                    }
                    for q in pts {
                        if pts3.last().is_none_or(|l| js::hypot3(q[0] - l[0], q[1] - l[1], q[2] - l[2]) > 1e-12) {
                            pts3.push(q);
                        }
                    }
                }
                if !uses.is_empty() {
                    loop_uses.push(uses);
                }
                if pts3.len() >= 3 {
                    list.push(Bound { pts3, reverse: false, outer: kk == 0 && of == 1.0 });
                }
            }
            let trim = match trim_from_loops(&sf, &list, None, 0)? {
                TrimOut::Trim(tr) => Some(tr),
                _ => None,
            };
            faces.push(FFace { s: sf, trim, flag: fl[2 * i + 1], loops: loop_uses });
        }
        solid_list.push(Src { name: e.label.clone(), faces, sof });
    }
    struct Sol {
        id: String,
        name: String,
        faces: Vec<String>,
        src: usize,
    }
    let mut sols: Vec<Sol> = Vec::new();
    for (si, b) in solid_list.iter().enumerate() {
        let mut ids: Vec<String> = Vec::new();
        for f in &b.faces {
            let (d1, id) = nd::add(&doc, Geom::Surface((*f.s).clone()), "", None);
            doc = match &f.trim {
                Some(tr) => nd::set_trim_to(&d1, &id, Some(tr.clone()))?,
                None => d1,
            };
            ids.push(id);
        }
        if !ids.is_empty() {
            sols.push(Sol {
                id: format!("b{}", sols.len() + 1),
                name: if b.name.is_empty() { String::new() } else { b.name.clone() },
                faces: ids,
                src: si,
            });
        }
    }
    if !sols.is_empty() {
        let mut taken: HashSet<String> = doc.items.iter().map(|i| i.id.clone()).collect();
        for b in sols.iter_mut() {
            let mut n = 1;
            while taken.contains(&format!("b{n}")) {
                n += 1;
            }
            b.id = format!("b{n}");
            taken.insert(b.id.clone());
        }
        let recs: Vec<SolidRec> = sols
            .iter()
            .map(|b| SolidRec { id: b.id.clone(), name: b.name.clone(), faces: b.faces.clone(), brep: None, brep_json: None })
            .collect();
        doc = fresh_doc_with_solids(&doc, recs)?;
        for b in &sols {
            let mut info =
                IgesSolidRead { id: b.id.clone(), name: b.name.clone(), faces: b.faces.len(), topology: "none", ..Default::default() };
            let now_faces: Option<Vec<String>> = so::solid(&doc, &b.id).map(|x| x.faces.clone());
            let Some(now_faces) = now_faces.filter(|f| f.len() == b.faces.len()) else {
                report.push(info);
                continue;
            };
            let its: Vec<DocItem> = now_faces.iter().filter_map(|f| doc.items.iter().find(|i| i.id == *f).cloned()).collect();
            // the file's own topology, when it holds as the topology of these faces
            let mut ft: Option<FileTopo> = None;
            match file_topology(&mut ig, &solid_list[b.src], &its) {
                Ok(Some(x)) => ft = Some(x),
                Ok(None) => info.file_why = Some("invalid".into()),
                Err(e) => info.file_why = Some(e.code.to_string()),
            }
            // topology found from the faces by sewing: taken when the file's own does not hold, or leaves an edge fitted that the sewing
            // gives its exact curve
            let mut dv: Option<Doc> = None;
            if ft.as_ref().is_none_or(|f| br::not_analytic(&f.brep).is_some()) {
                if let Ok((d1, rp)) = so::derive_topology(&doc, &b.id, so::TOL) {
                    if rp.ok {
                        dv = Some(d1);
                    }
                }
            }
            let dv_ok = dv.as_ref().is_some_and(|d1| {
                ft.is_none() || so::solid(d1, &b.id).and_then(|x| x.brep.as_ref()).is_some_and(|bp| br::not_analytic(bp).is_none())
            });
            if dv_ok {
                if ft.is_some() {
                    info.file_why = Some("edge_off_faces".into());
                }
                if let Some(d1) = dv {
                    doc = d1;
                }
                info.topology = "derived";
            } else if let Some(ft) = ft {
                let mut brep = ft.brep;
                info.topology = "file";
                info.upgraded = Some(ft.upgraded);
                info.upgrade_off = Some(ft.upgrade_off);
                info.relaid = Some(false);
                // every face analytic: the faces are laid out again from the topology
                if !brep.surfaces.iter().any(|r| matches!(r, Rec::Nurbs)) {
                    if let Ok(laid) = br::to_faces(&brep, so::TOL, None) {
                        let mut fresh: HashMap<String, DocItem> = HashMap::new();
                        let mut fresh_list: Vec<DocItem> = Vec::new();
                        for (kq, it) in its.iter().enumerate() {
                            let mut o = it.clone();
                            if let Some(li) = laid.items.get(kq) {
                                o.geom = Geom::Surface(li.surface.clone());
                                o.trim = li.trim.clone();
                            }
                            fresh.insert(it.id.clone(), o.clone());
                            fresh_list.push(o);
                        }
                        let fi = br_items(&fresh_list);
                        brep = Brep { tol: Some(so::TOL), ..br::with_sig(&laid.brep, &fi) };
                        for it in doc.items.iter_mut() {
                            if let Some(f) = fresh.get(&it.id) {
                                *it = f.clone();
                            }
                        }
                        info.relaid = Some(true);
                    }
                }
                let bj = br::brep_to_json(&brep);
                if let Some(sl) = doc.solids.as_mut() {
                    for x in sl.iter_mut().filter(|x| x.id == b.id) {
                        x.brep = Some(brep.clone());
                        x.brep_json = Some(bj.clone());
                    }
                }
            }
            if let Some(got) = so::solid(&doc, &b.id).and_then(|x| x.brep.as_ref()) {
                let fe = got.edges.iter().filter(|e| matches!(e.c, ACurve::Bspline(_))).count();
                info.edges = Some(got.edges.len());
                info.fitted_edges = Some(fe);
                info.fit_dev = Some(got.edges.iter().fold(0.0, |m, e| match &e.c {
                    ACurve::Bspline(q) => js::max(m, q.dev),
                    _ => m,
                }));
                info.curves = Some(if fe > 0 { "fitted" } else { "exact" });
            }
            report.push(info);
        }
    }
    for de in &keys {
        let e = ig.ents[de].clone();
        if ig.used.contains(de) || (e.ty != 126 && e.ty != 128) {
            continue;
        }
        if e.ty == 126 {
            let cv = ig.curve_of(&e, scale)?;
            doc = nd::add(&doc, Geom::Curve(cv), "", label_of(&e).as_deref()).0;
        } else {
            let sf = ig.surface_of(&e)?;
            doc = nd::add(&doc, Geom::Surface(sf), "", label_of(&e).as_deref()).0;
        }
    }
    if doc.items.is_empty() {
        return Err(cf("nurbs.err.iges_empty"));
    }
    Ok(ReadReport { doc, solids: report })
}
