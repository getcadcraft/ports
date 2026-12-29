//! nurbs/blend.js, thickening — cc-nurbs (MW.1235 `thicken`, MW.1643 `thickenSheet`). Ported from
//! `modelcraft-v0.17.0/app/nurbs/blend.js`: `thicken` (a surface into a solid: the offsets fitted, folds and self-contact refused, a ruled
//! wall along every boundary), `thickenSheet` (a sheet of surfaces that meet edge to edge, into ONE solid), and their helpers
//! `snapEdge` (an offset's edge moved onto its neighbour's), `refineSurface` (every span halved) and `indexLine`.

use std::collections::{HashMap, HashSet};

use crate::js;
use crate::nurbs_basis::{basis_funs, find_span};
use crate::nurbs_construct as k;
use crate::nurbs_curve::{self as c, Curve};
use crate::nurbs_doc::{Doc, Geom, Item};
use crate::nurbs_sheet as sh;
use crate::nurbs_solid as so;
use crate::nurbs_solid::{AddFacesOpts, NewFace};
use crate::nurbs_surface::{self as s, Surface};
use crate::nurbs_trim::{self as t, Fail, FailVar, Trim};

type P3 = [f64; 3];
type R<T> = Result<T, Fail>;
type Uv = [f64; 2];

/// The degrees a crease (between the normals of two surfaces that meet) may have.
pub const SHEET_CREASE: f64 = 0.5;
const SHEET_JOIN: f64 = 0.05;
const SHEET_FIT: f64 = 0.003;

fn sub(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn add(a: P3, b: P3) -> P3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn dist(a: P3, b: P3) -> f64 {
    let d = sub(a, b);
    (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
}
fn kf(e: &'static str) -> Fail {
    Fail::new(e)
}
fn r4(x: f64) -> f64 {
    js::round(x * 1e4) / 1e4
}
fn at2(p: P3) -> String {
    p.iter().map(|x| js::num_str(js::round(x * 100.0) / 100.0)).collect::<Vec<_>>().join(", ")
}
fn txt(x: &str) -> FailVar {
    FailVar::Text(x.to_string())
}
fn nm_of(name: &str, id: &str) -> String {
    if name.is_empty() { id.to_string() } else { name.to_string() }
}
fn sgn(x: f64) -> f64 {
    js::sign(x)
}
fn finite_pos(x: f64) -> bool {
    x.is_finite() && x > 0.0
}

/// What `thicken` and `thickenSheet` report.
#[derive(Clone, Debug)]
pub struct ThickenReport {
    pub thickness: f64,
    pub side: f64,
    pub second: f64,
    pub symmetric: bool,
    pub sides: Option<Vec<f64>>,
    pub fit: f64,
    pub offset: f64,
    pub min_radius: Option<f64>,
    pub volume: f64,
    pub area: f64,
    pub closed: bool,
    pub faces: usize,
    pub tol: f64,
    /// `thickenSheet`: the number of surfaces, the largest angle across a join, the thickness measured on the result.
    pub sheet: Option<usize>,
    pub angle: Option<f64>,
    pub least: Option<f64>,
    pub most: Option<f64>,
}

/// The options of both.
#[derive(Clone, Debug)]
pub struct ThickenOpts {
    pub thickness: f64,
    pub side: f64,
    pub second: f64,
    pub symmetric: bool,
    pub tol: f64,
    pub fit_tol: Option<f64>,
    pub name: String,
}
impl Default for ThickenOpts {
    fn default() -> Self {
        ThickenOpts { thickness: 2.0, side: 1.0, second: 0.0, symmetric: false, tol: so::TOL, fit_tol: None, name: String::new() }
    }
}

/// What they return.
#[derive(Clone, Debug)]
pub struct Thickened {
    pub doc: Doc,
    pub id: String,
    pub report: ThickenReport,
}

/// `indexLine(pts)`: a degree 1 curve through the points, parametrised by index.
fn index_line(pts: &[P3]) -> Curve {
    let n = pts.len();
    let mut kn = vec![0.0, 0.0];
    for i in 1..n.saturating_sub(1) {
        kn.push(i as f64 / (n - 1) as f64);
    }
    kn.push(1.0);
    kn.push(1.0);
    Curve { deg: 1, knots: kn, cvs: pts.to_vec(), w: None }
}

/// `refineSurface(s, dir)`: every span of a surface halved along one direction (the shape is unchanged).
pub fn refine_surface(sf: &Surface, dir: char) -> R<Surface> {
    let (kn, deg) = if dir == 'v' { (&sf.knots_v, sf.deg_v) } else { (&sf.knots_u, sf.deg_u) };
    let mut ks: Vec<f64> = Vec::new();
    for x in kn {
        if !ks.contains(x) {
            ks.push(*x);
        }
    }
    let xs: Vec<f64> = ks.windows(2).map(|w| (w[0] + w[1]) / 2.0).collect();
    let rows: Vec<Vec<P3>> =
        if dir == 'v' { sf.cvs.clone() } else { (0..sf.cvs[0].len()).map(|j| sf.cvs.iter().map(|r| r[j]).collect()).collect() };
    let mut out: Vec<Curve> = Vec::new();
    for cvs in rows {
        out.push(c::refine(&Curve { deg, knots: kn.clone(), cvs, w: None }, &xs).map_err(kf)?);
    }
    Ok(if dir == 'v' {
        Surface { knots_v: out[0].knots.clone(), cvs: out.iter().map(|q| q.cvs.clone()).collect(), ..sf.clone() }
    } else {
        Surface {
            knots_u: out[0].knots.clone(),
            cvs: (0..out[0].cvs.len()).map(|i| out.iter().map(|q| q.cvs[i]).collect()).collect(),
            ..sf.clone()
        }
    })
}

/// `snapEdge(O, edge, Q)`: move one patch edge of offset surface O onto the neighbour's offset surface Q (where the two edges should be
/// one): the edge's row of control points is corrected by least squares, after refining it along the edge if the correction does not
/// reach. Only that edge curve (and the strip next to it) changes.
pub fn snap_edge(o: &Surface, edge: &str, q: &Surface) -> R<Surface> {
    let eb = edge.as_bytes();
    let along = if eb[0] == b'u' { 'v' } else { 'u' };
    let mut sf = o.clone();
    for _round in 0..4 {
        let (deg, kn) = if along == 'v' { (sf.deg_v, sf.knots_v.clone()) } else { (sf.deg_u, sf.knots_u.clone()) };
        let last = (if along == 'v' { sf.cvs.len() } else { sf.cvs[0].len() }) - 1;
        let i0 = if eb[1] == b'0' { 0 } else { last };
        let row: Vec<P3> = if along == 'v' { sf.cvs[i0].clone() } else { sf.cvs.iter().map(|r| r[i0]).collect() };
        let n = row.len();
        let (a, b) = (kn[deg], kn[n]);
        let m = js::max(65.0, (n * 6) as f64) as usize;
        let curve = Curve { deg, knots: kn.clone(), cvs: row.clone(), w: None };
        let mut am = vec![vec![0.0; n]; n];
        let mut rhs = vec![[0.0; 3]; n];
        let mut uv: Option<(f64, f64)> = None;
        let mut worst = 0.0f64;
        for kk in 0..m {
            let tt = a + (b - a) * kk as f64 / (m - 1) as f64;
            let p = c::point(&curve, tt);
            let r = s::closest_point(q, p, uv);
            uv = Some((r.0, r.1));
            let res = sub(r.2, p);
            let span = find_span(n - 1, deg, tt, &kn);
            let nn = basis_funs(span, tt, deg, &kn);
            let wt = if kk == 0 || kk == m - 1 { 50.0 } else { 1.0 };
            worst = js::max(worst, r.3);
            for i in 0..=deg {
                for j in 0..=deg {
                    am[span - deg + i][span - deg + j] += wt * nn[i] * nn[j];
                }
                for cc in 0..3 {
                    rhs[span - deg + i][cc] += wt * nn[i] * res[cc];
                }
            }
        }
        if worst < 1e-7 {
            return Ok(sf);
        }
        for i in 0..n {
            am[i][i] += 1e-9;
        }
        for i in 0..n {
            for kk in i + 1..n {
                let f = am[kk][i] / am[i][i];
                if f == 0.0 {
                    continue;
                }
                for j in i..n {
                    am[kk][j] -= f * am[i][j];
                }
                for cc in 0..3 {
                    rhs[kk][cc] -= f * rhs[i][cc];
                }
            }
        }
        for i in (0..n).rev() {
            for cc in 0..3 {
                let mut x = rhs[i][cc];
                for j in i + 1..n {
                    x -= am[i][j] * rhs[j][cc];
                }
                rhs[i][cc] = x / am[i][i];
            }
        }
        let moved: Vec<P3> = row.iter().enumerate().map(|(i, p)| add(*p, rhs[i])).collect();
        sf = if along == 'v' {
            Surface { cvs: sf.cvs.iter().enumerate().map(|(i, r)| if i == i0 { moved.clone() } else { r.clone() }).collect(), ..sf.clone() }
        } else {
            Surface {
                cvs: sf
                    .cvs
                    .iter()
                    .enumerate()
                    .map(|(i, r)| r.iter().enumerate().map(|(j, p)| if j == i0 { moved[i] } else { *p }).collect())
                    .collect(),
                ..sf.clone()
            }
        };
        let after = Curve { deg, knots: kn.clone(), cvs: moved, w: None };
        let mut left = 0.0f64;
        let mut kk = 0;
        while kk < m {
            left = js::max(left, s::closest_point(q, c::point(&after, a + (b - a) * kk as f64 / (m - 1) as f64), None).3);
            kk += 2;
        }
        if left < 2e-4 {
            return Ok(sf);
        }
        sf = refine_surface(&sf, along)?;
    }
    Ok(sf)
}

fn pick_trim(tr: &Option<Trim>, to: &dyn Fn(f64, f64) -> Uv) -> Option<Trim> {
    tr.as_ref().map(|x| Trim {
        outer: x.outer.as_ref().map(|l| l.iter().map(|p| to(p[0], p[1])).collect()),
        holes: x.holes.iter().map(|l| l.iter().map(|p| to(p[0], p[1])).collect()).collect(),
    })
}

struct Side {
    o: Surface,
    ua: f64,
    ub: f64,
    va: f64,
    vb: f64,
    oa: f64,
    ob: f64,
    oc: f64,
    od: f64,
    off_dev: f64,
    fit: f64,
}
impl Side {
    fn to_o(&self, u: f64, v: f64) -> Uv {
        [
            self.oa + (self.ob - self.oa) * (u - self.ua) / (self.ub - self.ua),
            self.oc + (self.od - self.oc) * (v - self.va) / (self.vb - self.va),
        ]
    }
    fn at(&self, uv: Uv) -> P3 {
        let q = self.to_o(uv[0], uv[1]);
        s::point(&self.o, q[0], q[1])
    }
}

fn lines_of(pts: &[P3]) -> Curve {
    index_line(pts)
}

fn set_of(doc: &Doc, surface_id: &str) -> R<Item> {
    match doc.items.iter().find(|i| i.id == surface_id) {
        Some(it) if matches!(it.geom, Geom::Surface(_)) => Ok(it.clone()),
        _ => Err(Fail::with("nurbs.err.no_item", vec![("id", txt(surface_id))])),
    }
}

/// `thicken(doc, surfaceId, opts)`: a surface into a solid.
pub fn thicken(doc: &Doc, surface_id: &str, o: &ThickenOpts) -> R<Thickened> {
    let it = set_of(doc, surface_id)?;
    let (thickness, second, symmetric, tol) = (o.thickness, o.second, o.symmetric, o.tol);
    if !finite_pos(thickness) {
        return Err(kf("nurbs.err.thicken_size"));
    }
    if !symmetric && !(second.is_finite() && second >= 0.0) {
        return Err(kf("nurbs.err.thicken_second"));
    }
    if let Some(b) = so::solid_of(doc, surface_id) {
        return Err(Fail::with("nurbs.err.solid_taken", vec![("id", txt(surface_id)), ("solid", txt(&nm_of(&b.name, &b.id)))]));
    }
    let sf = it.surface().cloned().ok_or_else(|| kf("nurbs.err.no_item"))?;
    let trim = it.trim.clone();
    let nm = nm_of(&it.name, &it.id);
    let sg = if o.side < 0.0 { -1.0 } else { 1.0 };
    let moves: Vec<f64> = if symmetric {
        vec![thickness / 2.0, -thickness / 2.0]
    } else if second > 0.0 {
        vec![sg * thickness, -sg * second]
    } else {
        vec![sg * thickness]
    };
    let reach = |sign: f64| -> f64 { moves.iter().find(|x| sgn(**x) == sign).map_or(0.0, |m| m.abs()) };
    let far = moves.iter().fold(f64::NEG_INFINITY, |m, x| js::max(m, x.abs()));
    let (ua, ub) = s::domain_u(&sf);
    let (va, vb) = s::domain_v(&sf);
    let size = s::size(&sf);
    let inside = |u: f64, v: f64| t::contains(&sf, trim.as_ref(), u, v);
    // 1. an offset folds where the surface bends towards it tighter than its distance
    const G: usize = 32;
    let mut min_radius = f64::INFINITY;
    for d in &moves {
        let mut low = f64::INFINITY;
        let mut where_: Option<P3> = None;
        for i in 0..=G {
            for j in 0..=G {
                let u = ua + (ub - ua) * i as f64 / G as f64;
                let v = va + (vb - va) * j as f64 / G as f64;
                if !inside(u, v) {
                    continue;
                }
                let kc = s::curvature(&sf, u, v);
                let kk = if *d > 0.0 { kc.k1 } else { -kc.k2 };
                if kk > 1e-12 && 1.0 / kk < low {
                    low = 1.0 / kk;
                    where_ = Some(s::point(&sf, u, v));
                }
            }
        }
        if low <= d.abs() * (1.0 + 1e-9) {
            return Err(Fail::with(
                "nurbs.err.thicken_fold",
                vec![
                    ("name", txt(&nm)),
                    ("radius", FailVar::Num(r4(low))),
                    ("thickness", FailVar::Num(d.abs())),
                    ("at", txt(&at2(where_.unwrap_or([0.0; 3])))),
                ],
            ));
        }
        min_radius = js::min(min_radius, low);
    }
    // points of the surface in a grid, for the closeness check
    struct Pt {
        p: P3,
        u: f64,
        v: f64,
    }
    let mut pts: Vec<Pt> = Vec::new();
    const NS: usize = 64;
    for i in 0..=NS {
        for j in 0..=NS {
            let u = ua + (ub - ua) * i as f64 / NS as f64;
            let v = va + (vb - va) * j as f64 / NS as f64;
            if inside(u, v) {
                pts.push(Pt { p: s::point(&sf, u, v), u, v });
            }
        }
    }
    let mut spacing = 0.0f64;
    for i in 0..NS {
        for (a, b) in [(1.0, 0.0), (0.0, 1.0)] {
            let u = ua + (ub - ua) * i as f64 / NS as f64;
            let v = va + (vb - va) * i as f64 / NS as f64;
            spacing =
                js::max(spacing, dist(s::point(&sf, u, v), s::point(&sf, u + (ub - ua) * a / NS as f64, v + (vb - va) * b / NS as f64)));
        }
    }
    let h = far + spacing;
    let gk = |p: P3| -> (i64, i64, i64) { ((p[0] / h).floor() as i64, (p[1] / h).floor() as i64, (p[2] / h).floor() as i64) };
    let mut grid: HashMap<(i64, i64, i64), Vec<usize>> = HashMap::new();
    for (i, p) in pts.iter().enumerate() {
        grid.entry(gk(p.p)).or_default().push(i);
    }
    let mut sides: Vec<Side> = Vec::new();
    for d in &moves {
        let thick = d.abs();
        // 2. the offset surface (fitted), measured independently between its fitting samples
        let (osf, dev) = k::offset(&sf, *d, o.fit_tol.unwrap_or(js::min(tol / 5.0, 0.01)), 60).map_err(kf)?;
        let (oa, ob) = s::domain_u(&osf);
        let (oc, od) = s::domain_v(&osf);
        let mut sd = Side { o: osf, ua, ub, va, vb, oa, ob, oc, od, off_dev: 0.0, fit: dev };
        let m2 = 41usize;
        struct Smp {
            q: P3,
            u: f64,
            v: f64,
        }
        let mut samples: Vec<Smp> = Vec::new();
        for i in 0..=m2 {
            for j in 0..=m2 {
                let u = ua + (ub - ua) * (i as f64 + 0.37) / (m2 + 1) as f64;
                let v = va + (vb - va) * (j as f64 + 0.61) / (m2 + 1) as f64;
                if !inside(u, v) {
                    continue;
                }
                let q = sd.at([u, v]);
                let r = s::closest_point(&sf, q, Some((u, v)));
                sd.off_dev = js::max(sd.off_dev, (r.3 - thick).abs());
                samples.push(Smp { q, u, v });
            }
        }
        // 3. another part of the surface closer than the thickness: the offset would run into it
        for sm in &samples {
            let foot = s::point(&sf, sm.u, sm.v);
            let cc = [(sm.q[0] / h).floor() as i64, (sm.q[1] / h).floor() as i64, (sm.q[2] / h).floor() as i64];
            let mut worst: Option<(f64, usize)> = None;
            for dx in -1..=1 {
                for dy in -1..=1 {
                    for dz in -1..=1 {
                        if let Some(l) = grid.get(&(cc[0] + dx, cc[1] + dy, cc[2] + dz)) {
                            for pi in l {
                                let p = &pts[*pi];
                                let dd = dist(p.p, sm.q);
                                if dd < far + spacing && dist(p.p, foot) > 1.5 * far + spacing && worst.is_none_or(|w| dd < w.0) {
                                    worst = Some((dd, *pi));
                                }
                            }
                        }
                    }
                }
            }
            let Some((_, wi)) = worst else { continue };
            let r = s::closest_point(&sf, sm.q, Some((pts[wi].u, pts[wi].v)));
            if !inside(r.0, r.1) {
                continue;
            }
            let mut limit = thick;
            if moves.len() > 1 {
                let side = if dot(sub(sm.q, r.2), s::normal(&sf, r.0, r.1)) < 0.0 { -1.0 } else { 1.0 };
                limit = js::max(thick, reach(side));
            }
            if r.3 < limit * (1.0 - 1e-3) - tol {
                return Err(Fail::with(
                    "nurbs.err.thicken_self",
                    vec![("name", txt(&nm)), ("gap", FailVar::Num(r4(r.3))), ("thickness", FailVar::Num(thick)), ("at", txt(&at2(r.2)))],
                ));
            }
        }
        sides.push(sd);
    }
    // 4. the faces
    let moved = |w: &Side| -> NewFace {
        NewFace { surface: w.o.clone(), trim: pick_trim(&trim, &|u, v| w.to_o(u, v)), name: Some(nm.clone()), aka: Vec::new() }
    };
    let two = sides.len() > 1;
    let (a_side, z_side) = (if two { Some(&sides[1]) } else { None }, &sides[0]);
    let mut list: Vec<NewFace> = vec![
        match a_side {
            Some(a) => moved(a),
            None => NewFace { surface: sf.clone(), trim: trim.clone(), name: Some(nm.clone()), aka: Vec::new() },
        },
        moved(z_side),
    ];
    let closed_dir = |dir: char| -> bool {
        [0.0, 0.37, 0.71, 1.0].iter().all(|x| {
            (if dir == 'u' {
                dist(s::point(&sf, ua, va + (vb - va) * x), s::point(&sf, ub, va + (vb - va) * x))
            } else {
                dist(s::point(&sf, ua + (ub - ua) * x, va), s::point(&sf, ua + (ub - ua) * x, vb))
            }) < 1e-9 * size
        })
    };
    let wall = |l: &[Uv]| -> R<NewFace> {
        let on = t::on_surface(&sf, l, js::min(1e-3, tol / 20.0), 512);
        let mut keep: Vec<(Uv, P3)> = Vec::new();
        for q in &on {
            if keep.last().is_none_or(|k| dist(k.1, q.p) > 1e-9 * size) {
                keep.push((q.uv, q.p));
            }
        }
        if keep.len() > 1 && dist(keep[0].1, keep[keep.len() - 1].1) <= 1e-9 * size {
            keep.pop();
        }
        keep.push(keep[0]);
        let first: Vec<P3> = keep
            .iter()
            .map(|q| match a_side {
                Some(a) => a.at(q.0),
                None => q.1,
            })
            .collect();
        let second: Vec<P3> = keep.iter().map(|q| z_side.at(q.0)).collect();
        Ok(NewFace { surface: k::ruled(&index_line(&first), &index_line(&second)).map_err(kf)?, trim: None, name: None, aka: Vec::new() })
    };
    match trim.as_ref().and_then(|x| x.outer.as_ref()) {
        None => {
            let (cu, cv) = (closed_dir('u'), closed_dir('v'));
            for e in ["u0", "u1", "v0", "v1"] {
                let eb = e.as_bytes()[0];
                if (eb == b'u' && cu) || (eb == b'v' && cv) {
                    continue;
                }
                let a = s::edge_curve(&sf, e).map_err(kf)?;
                if c::arc_length(&a, None, None) <= 1e-9 * size {
                    continue;
                }
                let first = match a_side {
                    Some(x) => s::edge_curve(&x.o, e).map_err(kf)?,
                    None => a,
                };
                list.push(NewFace {
                    surface: k::ruled(&first, &s::edge_curve(&z_side.o, e).map_err(kf)?).map_err(kf)?,
                    trim: None,
                    name: None,
                    aka: Vec::new(),
                });
            }
        }
        Some(outer) => list.push(wall(outer)?),
    }
    if let Some(tr) = &trim {
        for hl in &tr.holes {
            list.push(wall(hl)?);
        }
    }
    let faces = list.len();
    let (md, mid, rep) = match so::add_faces(
        doc,
        &list,
        &if o.name.is_empty() { nm.clone() } else { o.name.clone() },
        tol,
        &AddFacesOpts { topology: true, look: so::look_from(doc, Some(&it)), ..AddFacesOpts::default() },
    ) {
        Ok(x) => x,
        Err(e) if e.code == "nurbs.err.solid_open" => return Err(Fail::with("nurbs.err.thicken_open", vec![("name", txt(&nm))])),
        Err(e) => return Err(e),
    };
    let mut out = md;
    out.items.retain(|i| i.id != surface_id);
    out.links.retain(|l| l.a != surface_id && l.b != surface_id);
    Ok(Thickened {
        doc: out,
        id: mid,
        report: ThickenReport {
            thickness,
            side: sg,
            second: if symmetric { 0.0 } else { second },
            symmetric,
            sides: if two { Some(moves.iter().map(|x| x.abs()).collect()) } else { None },
            fit: sides.iter().fold(f64::NEG_INFINITY, |m, w| js::max(m, w.fit)),
            offset: sides.iter().fold(f64::NEG_INFINITY, |m, w| js::max(m, w.off_dev)),
            min_radius: if min_radius.is_finite() { Some(min_radius) } else { None },
            volume: rep.sew.volume,
            area: rep.sew.area,
            closed: rep.sew.closed,
            faces,
            tol,
            sheet: None,
            angle: None,
            least: None,
            most: None,
        },
    })
}

struct Fc {
    s: Surface,
    trim: Option<Trim>,
    ua: f64,
    ub: f64,
    va: f64,
    vb: f64,
    lo: P3,
    hi: P3,
    name: String,
}

/// `thickenSheet(doc, ids, opts)` (MW.1643): a sheet of several surfaces that meet edge to edge and smoothly, thickened into ONE solid.
pub fn thicken_sheet(doc: &Doc, ids: &[String], o: &ThickenOpts) -> R<Thickened> {
    let (thickness, second, symmetric, tol) = (o.thickness, o.second, o.symmetric, o.tol);
    let mut seen: HashSet<&str> = HashSet::new();
    let mut picked: Vec<sh::SheetItem> = Vec::new();
    for id in ids {
        if !seen.insert(id.as_str()) {
            continue;
        }
        let it = set_of(doc, id)?;
        if let Some(b) = so::solid_of(doc, id) {
            return Err(Fail::with("nurbs.err.solid_taken", vec![("id", txt(id)), ("solid", txt(&nm_of(&b.name, &b.id)))]));
        }
        picked.push(sh::SheetItem::new(it.surface().cloned().ok_or_else(|| kf("nurbs.err.no_item"))?, it.trim.clone(), &it.name, &it.id));
    }
    let all: Vec<sh::SheetItem> =
        doc.items.iter().filter_map(|i| i.surface().map(|sf| sh::SheetItem::new(sf.clone(), i.trim.clone(), &i.name, &i.id))).collect();
    let items = sh::mark_open(&picked, so::shells(doc), 0.05, Some(&all));
    if !finite_pos(thickness) {
        return Err(kf("nurbs.err.thicken_size"));
    }
    if !symmetric && !(second.is_finite() && second >= 0.0) {
        return Err(kf("nurbs.err.thicken_second"));
    }
    let sg = if o.side < 0.0 { -1.0 } else { 1.0 };
    let nm = |i: usize| nm_of(&items[i].name, &items[i].id);
    let join_tol = js::min(tol, SHEET_JOIN);
    let crease = |sheet: &sh::SheetOut| -> R<()> {
        for e in &sheet.shared {
            if e.angle > SHEET_CREASE {
                return Err(Fail::with(
                    "nurbs.err.thicken_crease",
                    vec![
                        ("a", txt(&nm(e.a))),
                        ("b", txt(&nm(e.b))),
                        ("angle", FailVar::Num(js::round(e.angle * 100.0) / 100.0)),
                        ("limit", FailVar::Num(SHEET_CREASE)),
                    ],
                ));
            }
        }
        Ok(())
    };
    crease(&sh::sheet_of(&items, &sh::SheetOpts { tol: join_tol, orient: false })?)?;
    let sheet = sh::sheet_of(&items, &sh::SheetOpts { tol: join_tol, orient: true })?;
    crease(&sheet)?;
    let moves: Vec<f64> = if symmetric {
        vec![thickness / 2.0, -thickness / 2.0]
    } else if second > 0.0 {
        vec![sg * thickness, -sg * second]
    } else {
        vec![sg * thickness]
    };
    let name0 = (0..items.len()).map(&nm).collect::<Vec<_>>().join(" + ");
    let flip: Vec<f64> = sheet.flip.clone().unwrap_or_default().iter().map(|x| *x as f64).collect();
    let side_of = |q: P3, j: usize, r: &(f64, f64, P3, f64)| -> f64 {
        if dot(sub(q, r.2), s::normal(&items[j].surface, r.0, r.1)) * flip[j] < 0.0 { -1.0 } else { 1.0 }
    };
    let faces: Vec<Fc> = items
        .iter()
        .enumerate()
        .map(|(i, it)| {
            let sf = &it.surface;
            let (ua, ub) = s::domain_u(sf);
            let (va, vb) = s::domain_v(sf);
            let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
            for a in 0..=24 {
                for b in 0..=24 {
                    let p = s::point(sf, ua + (ub - ua) * a as f64 / 24.0, va + (vb - va) * b as f64 / 24.0);
                    for kk in 0..3 {
                        lo[kk] = js::min(lo[kk], p[kk]);
                        hi[kk] = js::max(hi[kk], p[kk]);
                    }
                }
            }
            Fc { s: sf.clone(), trim: it.trim.clone(), ua, ub, va, vb, lo, hi, name: nm(i) }
        })
        .collect();
    let inside = |f: &Fc, u: f64, v: f64| t::contains(&f.s, f.trim.as_ref(), u, v);
    // 1. folds, then the offsets (each with its face's sign), and their edges made one where faces meet
    let mut min_radius = f64::INFINITY;
    let mut sides: Vec<Vec<Side>> = Vec::new();
    for d in &moves {
        let mut list: Vec<Side> = Vec::new();
        for (i, f) in faces.iter().enumerate() {
            let own = d * flip[i];
            for a in 0..=32 {
                for b in 0..=32 {
                    let u = f.ua + (f.ub - f.ua) * a as f64 / 32.0;
                    let v = f.va + (f.vb - f.va) * b as f64 / 32.0;
                    if !inside(f, u, v) {
                        continue;
                    }
                    let kc = s::curvature(&f.s, u, v);
                    let kk = if own > 0.0 { kc.k1 } else { -kc.k2 };
                    if kk > 1e-12 {
                        min_radius = js::min(min_radius, 1.0 / kk);
                        if 1.0 / kk <= own.abs() * (1.0 + 1e-9) {
                            return Err(Fail::with(
                                "nurbs.err.thicken_fold",
                                vec![
                                    ("name", txt(&f.name)),
                                    ("radius", FailVar::Num(r4(1.0 / kk))),
                                    ("thickness", FailVar::Num(d.abs())),
                                    ("at", txt(&at2(s::point(&f.s, u, v)))),
                                ],
                            ));
                        }
                    }
                }
            }
            let (osf, dev) = k::offset(&f.s, own, o.fit_tol.unwrap_or(js::min(tol / 5.0, SHEET_FIT)), 60).map_err(kf)?;
            let (oa, ob) = s::domain_u(&osf);
            let (oc, od) = s::domain_v(&osf);
            list.push(Side { o: osf, ua: f.ua, ub: f.ub, va: f.va, vb: f.vb, oa, ob, oc, od, off_dev: 0.0, fit: dev });
        }
        sides.push(list);
    }
    for list in sides.iter_mut() {
        let mut done: HashSet<String> = HashSet::new();
        for e in &sheet.shared {
            let sh::Piece::Edge(edge) = &e.piece else { continue };
            if !e.whole || done.contains(&format!("{}/{}", e.b, e.a)) {
                continue;
            }
            let q = list[e.b].o.clone();
            list[e.a].o = snap_edge(&list[e.a].o, edge, &q)?;
            done.insert(format!("{}/{}", e.a, e.b));
        }
    }
    // 2. nothing of the sheet closer to an offset than its own distance
    let mut off_dev = 0.0f64;
    let mut measured: Vec<(f64, f64)> = moves.iter().map(|_| (f64::INFINITY, 0.0)).collect();
    for (m, list) in sides.iter().enumerate() {
        let d = moves[m].abs();
        for (i, w) in list.iter().enumerate() {
            let f = &faces[i];
            const N: usize = 17;
            for a in 0..N {
                for b in 0..N {
                    let u = f.ua + (f.ub - f.ua) * (a as f64 + 0.37) / N as f64;
                    let v = f.va + (f.vb - f.va) * (b as f64 + 0.61) / N as f64;
                    if !inside(f, u, v) {
                        continue;
                    }
                    let q = w.at([u, v]);
                    let own = s::closest_point(&f.s, q, Some((u, v)));
                    off_dev = js::max(off_dev, (own.3 - d).abs());
                    measured[m].0 = js::min(measured[m].0, own.3);
                    measured[m].1 = js::max(measured[m].1, own.3);
                    for (j, g) in faces.iter().enumerate() {
                        let reach = moves.iter().fold(f64::NEG_INFINITY, |mm, x| js::max(mm, x.abs()));
                        if (0..3).any(|kk| q[kk] < g.lo[kk] - reach || q[kk] > g.hi[kk] + reach) {
                            continue;
                        }
                        let r = s::closest_point(&g.s, q, None);
                        if !inside(g, r.0, r.1) {
                            continue;
                        }
                        let sd = side_of(q, j, &r);
                        let there = moves.iter().find(|x| sgn(**x) == sd);
                        let limit = js::max(d, if moves.len() > 1 { there.map_or(0.0, |x| x.abs()) } else { 0.0 });
                        if r.3 < limit * (1.0 - 1e-3) - tol {
                            return Err(Fail::with(
                                "nurbs.err.thicken_self",
                                vec![
                                    ("name", txt(&if i == j { f.name.clone() } else { format!("{} + {}", f.name, g.name) })),
                                    ("gap", FailVar::Num(r4(r.3))),
                                    ("thickness", FailVar::Num(d)),
                                    ("at", txt(&at2(r.2))),
                                ],
                            ));
                        }
                    }
                }
            }
        }
    }
    // 3. the faces: the sheet (or its offset) on each side, and ruled walls along the free boundary only
    let two = sides.len() > 1;
    let mut list: Vec<NewFace> = Vec::new();
    for (i, f) in faces.iter().enumerate() {
        let moved = |w: &Side| NewFace {
            surface: w.o.clone(),
            trim: pick_trim(&f.trim, &|u, v| w.to_o(u, v)),
            name: Some(f.name.clone()),
            aka: Vec::new(),
        };
        list.push(if two {
            moved(&sides[1][i])
        } else {
            NewFace { surface: f.s.clone(), trim: f.trim.clone(), name: Some(f.name.clone()), aka: Vec::new() }
        });
        list.push(moved(&sides[0][i]));
    }
    for run in &sheet.runs {
        let i = run.face;
        let f = &faces[i];
        let z = &sides[0][i];
        let a = if two { Some(&sides[1][i]) } else { None };
        match &run.piece {
            sh::Piece::Edge(e) => {
                let p = s::edge_params(&f.s, e).map_err(kf)?;
                let span = p.b - p.a;
                let cut = |surf: &Surface| -> R<Curve> {
                    let cv = s::edge_curve(surf, e).map_err(kf)?;
                    let (ca, cb) = c::domain(&cv);
                    let tt = |x: f64| ca + (cb - ca) * (x - p.a) / span;
                    c::segment(&cv, if run.whole { ca } else { tt(run.t0) }, if run.whole { cb } else { tt(run.t1) }).map_err(kf)
                };
                let first = cut(match a {
                    Some(x) => &x.o,
                    None => &f.s,
                })?;
                list.push(NewFace { surface: k::ruled(&first, &cut(&z.o)?).map_err(kf)?, trim: None, name: None, aka: Vec::new() });
            }
            sh::Piece::Loop { pts, .. } => {
                let mut uv: Vec<Uv> = Vec::new();
                if run.whole {
                    let on = t::on_surface(&f.s, pts, js::min(1e-3, tol / 20.0), 512);
                    uv.extend(on.iter().map(|q| q.uv));
                    if let Some(f0) = on.first() {
                        uv.push(f0.uv);
                    }
                } else {
                    let n = js::max(8.0, js::min(1024.0, ((run.t1 - run.t0) * 8.0).ceil())) as usize;
                    for kk in 0..=n {
                        uv.push(sh::piece_uv(&items[i], &run.piece, run.t0 + (run.t1 - run.t0) * kk as f64 / n as f64));
                    }
                }
                let line_of = |w: Option<&Side>| -> Curve {
                    let ps: Vec<P3> = uv
                        .iter()
                        .map(|q| match w {
                            Some(w) => w.at(*q),
                            None => s::point(&f.s, q[0], q[1]),
                        })
                        .collect();
                    lines_of(&ps)
                };
                list.push(NewFace {
                    surface: k::ruled(&line_of(a), &line_of(Some(z))).map_err(kf)?,
                    trim: None,
                    name: None,
                    aka: Vec::new(),
                });
            }
        }
    }
    let faces_n = list.len();
    let (md, mid, rep) = match so::add_faces(
        doc,
        &list,
        &if o.name.is_empty() { name0.clone() } else { o.name.clone() },
        tol,
        &AddFacesOpts { topology: true, ..AddFacesOpts::default() },
    ) {
        Ok(x) => x,
        Err(e) if e.code == "nurbs.err.solid_open" => return Err(Fail::with("nurbs.err.thicken_open", vec![("name", txt(&name0))])),
        Err(e) => return Err(e),
    };
    let drop: HashSet<&str> = items.iter().map(|i| i.id.as_str()).collect();
    let mut out = md;
    out.items.retain(|i| !drop.contains(i.id.as_str()));
    out.links.retain(|l| !drop.contains(l.a.as_str()) && !drop.contains(l.b.as_str()));
    Ok(Thickened {
        doc: out,
        id: mid,
        report: ThickenReport {
            thickness,
            side: sg,
            second: if symmetric { 0.0 } else { second },
            symmetric,
            sides: if two { Some(moves.iter().map(|x| x.abs()).collect()) } else { None },
            fit: sides.iter().flatten().fold(f64::NEG_INFINITY, |m, w| js::max(m, w.fit)),
            offset: off_dev,
            min_radius: if min_radius.is_finite() { Some(min_radius) } else { None },
            volume: rep.sew.volume,
            area: rep.sew.area,
            closed: rep.sew.closed,
            faces: faces_n,
            tol,
            sheet: Some(items.len()),
            angle: Some(sheet.angle),
            least: Some(measured.iter().map(|m| m.0).sum()),
            most: Some(measured.iter().map(|m| m.1).sum()),
        },
    })
}
