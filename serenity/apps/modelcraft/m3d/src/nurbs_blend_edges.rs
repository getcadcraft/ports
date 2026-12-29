//! nurbs/blend.js, several edges at once — cc-nurbs (0.9 SU.747c, MW.1137, MW.1330, MW.1660). Ported from
//! `modelcraft-v0.17.0/app/nurbs/blend.js`: `filletEdges` (with its retry that puts the sphere corner in by trimming), `filletAll`,
//! `setbackJobs`, `setbackCorners`, `cornersOf` and `cornerTool`, and `nodes-solid.js` `setEngine` / `engine` (the host's mesh
//! engine, held here as [`Engine`]).
//!
//! The mesh Boolean goes through the host's [`MeshEngine`]; a surface is "the same surface" when it is equal by value.

use std::collections::HashSet;

use crate::js;
use crate::nurbs_blend::RadiusPoint;
use crate::nurbs_blend_prep::{
    self as bp, ChainSpec, FilletOpts, FilletOut, FilletReport, JointSpec, LawInfo, Prep, add, dist, dot, mul, norm, sub,
};
use crate::nurbs_construct as k;
use crate::nurbs_curve as c;
use crate::nurbs_doc::{Doc, Item as DocItem};
use crate::nurbs_setback as sb;
use crate::nurbs_solid as so;
use crate::nurbs_solid::{AddFacesOpts, NewFace, TopologyReport};
use crate::nurbs_solid_mesh::{self as sm, BoolReport, BooleanOpts, MeshEngine};
use crate::nurbs_surface::{self as s, Surface};
use crate::nurbs_trim::{Fail, FailVar};

type P3 = [f64; 3];
type R<T> = Result<T, Fail>;

fn txt(x: &str) -> FailVar {
    FailVar::Text(x.to_string())
}
fn nm_of(name: &str, id: &str) -> String {
    if name.is_empty() { id.to_string() } else { name.to_string() }
}
fn kf(e: &'static str) -> Fail {
    Fail::new(e)
}
fn fail<T>(code: &'static str, vars: Vec<(&'static str, FailVar)>) -> R<T> {
    Err(Fail::with(code, vars))
}
fn r4(x: f64) -> f64 {
    js::round(x * 1e4) / 1e4
}

/// `nodes-solid.js` `setEngine(m)` / `engine()`: the host's mesh engine, held for the node definitions (the nodes themselves are the
/// node editor's library data, not ported).
#[derive(Default)]
pub struct Engine<'a> {
    engine: Option<&'a dyn MeshEngine>,
}
impl<'a> Engine<'a> {
    /// `setEngine(m)`.
    pub fn set_engine(&mut self, m: Option<&'a dyn MeshEngine>) {
        self.engine = m;
    }
    /// `engine()`.
    pub fn engine(&self) -> Option<&'a dyn MeshEngine> {
        self.engine
    }
}

/// An edge handed to `filletEdges`: the two faces, and the options this edge overrides.
#[derive(Clone, Debug, Default)]
pub struct EdgeSpec {
    pub a: String,
    pub b: String,
    pub radius: Option<f64>,
    pub radius2: Option<f64>,
    pub section: Option<String>,
    pub rho: Option<f64>,
    pub weight: Option<f64>,
    pub distance2: Option<f64>,
    pub points: Option<Vec<RadiusPoint>>,
    pub law: Option<String>,
    pub width: Option<f64>,
    pub joint: Option<[bool; 2]>,
    pub chain: Option<ChainSpec>,
}
impl EdgeSpec {
    pub fn new(a: &str, b: &str) -> EdgeSpec {
        EdgeSpec { a: a.to_string(), b: b.to_string(), ..EdgeSpec::default() }
    }
}

/// A set-back asked for at a corner: the three faces, one distance for every edge or one per edge (by `pairKey`).
#[derive(Clone, Debug, Default)]
pub struct SetbackWant {
    pub faces: Vec<String>,
    pub distance: Option<f64>,
    pub each: Vec<(String, f64)>,
}

/// The options of `filletEdges` / `filletAll` (the JS defaults).
#[derive(Clone, Debug)]
pub struct EdgesOpts {
    pub sphere_by_trim: bool,
    pub radius: f64,
    pub radius2: Option<f64>,
    pub tol: f64,
    pub name: String,
    pub corners: bool,
    pub section: String,
    pub rho: f64,
    pub weight: f64,
    pub distance2: Option<f64>,
    pub points: Option<Vec<RadiusPoint>>,
    pub law: String,
    pub width: Option<f64>,
    pub chain: bool,
    pub joints: Option<Vec<JointSpec>>,
    pub chamfer: bool,
    pub setbacks: Option<Vec<SetbackWant>>,
}
impl Default for EdgesOpts {
    fn default() -> Self {
        EdgesOpts {
            sphere_by_trim: false,
            radius: 5.0,
            radius2: None,
            tol: so::TOL,
            name: String::new(),
            corners: true,
            section: "circular".into(),
            rho: 0.5,
            weight: 1.0,
            distance2: None,
            points: None,
            law: "smooth".into(),
            width: None,
            chain: false,
            joints: None,
            chamfer: false,
            setbacks: None,
        }
    }
}

/// A corner in the report (`cornerReports`).
#[derive(Clone, Debug, Default)]
pub struct CornerRep {
    pub kind: String,
    pub edges: usize,
    pub point: P3,
    pub radius: f64,
    pub taken: Option<f64>,
    pub face: Option<Vec<String>>,
    pub setbacks: Option<[f64; 3]>,
    pub gap: Option<f64>,
    pub angle: Option<f64>,
    pub flat: Option<bool>,
    pub patches: Option<usize>,
    pub folded: Option<bool>,
}

/// The run's report (`report.chain`).
#[derive(Clone, Debug)]
pub struct RunReport {
    pub edges: usize,
    pub closed: bool,
    pub length: f64,
    /// `(t, radius, measured, joint)`.
    pub points: Vec<(f64, f64, Option<f64>, bool)>,
    pub joints: Vec<bp::JointReport>,
    pub worst_deviation: f64,
    pub worst_tangent: f64,
    pub worst_jump: f64,
}

/// What `filletEdges` returns.
#[derive(Clone, Debug)]
pub struct EdgesOut {
    pub doc: Doc,
    pub id: String,
    /// The last Boolean's report, if any Boolean was run.
    pub boolean: Option<BoolReport>,
    pub volume: f64,
    pub area: Option<f64>,
    pub faces: Option<usize>,
    pub topology: TopologyReport,
    pub fillet: Option<FilletReport>,
    pub fillets: Vec<FilletReport>,
    pub edges: usize,
    pub corners: Vec<CornerRep>,
    pub chain: Option<RunReport>,
}

/// A corner where two or three filleted edges meet (`cornersOf`).
#[derive(Clone, Debug)]
pub struct MeetCorner {
    pub kind: String,
    pub p: P3,
    pub edges: Vec<usize>,
    pub dirs: Vec<P3>,
    pub r: f64,
    pub sphere_surface: Option<Surface>,
}

/// `cornersOf(prs, tol)`: where filleted edges meet (end points within a hair of each other): 'sphere' when exactly three convex edges
/// of three flat faces square to each other meet with one radius, else 'mitre'.
fn corners_of(prs: &[Prep]) -> R<Vec<MeetCorner>> {
    struct End {
        i: usize,
        p: P3,
        q: P3,
    }
    let mut ends: Vec<End> = Vec::new();
    for (i, pr) in prs.iter().enumerate() {
        if !pr.closed {
            ends.push(End { i, p: pr.e0, q: pr.e1 });
            ends.push(End { i, p: pr.e1, q: pr.e0 });
        }
    }
    let size = prs.iter().fold(1e-9, |m, pr| js::max(m, pr.l));
    let gap = js::max(1e-7 * size, 1e-9);
    struct Group {
        p: P3,
        list: Vec<usize>,
    }
    let mut groups: Vec<Group> = Vec::new();
    for (ei, e) in ends.iter().enumerate() {
        match groups.iter_mut().find(|x| dist(x.p, e.p) <= gap) {
            Some(g) => g.list.push(ei),
            None => groups.push(Group { p: e.p, list: vec![ei] }),
        }
    }
    let mut out = Vec::new();
    for g in &groups {
        if g.list.len() < 2 {
            continue;
        }
        let first = &ends[g.list[0]];
        let mut cr = MeetCorner {
            kind: "mitre".into(),
            p: g.p,
            edges: g.list.iter().map(|e| ends[*e].i).collect(),
            dirs: g.list.iter().map(|e| norm(sub(ends[*e].q, ends[*e].p))).collect(),
            r: prs[first.i].r0,
            sphere_surface: None,
        };
        if g.list.len() == 3 {
            let es: Vec<&Prep> = g.list.iter().map(|e| &prs[ends[*e].i]).collect();
            let mut ids: Vec<&str> = Vec::new();
            let mut surf: Vec<(&str, &Surface)> = Vec::new();
            for e in &es {
                for (id, sf) in [(e.edge.0.as_str(), &e.a), (e.edge.1.as_str(), &e.bs)] {
                    if !ids.contains(&id) {
                        ids.push(id);
                    }
                    match surf.iter_mut().find(|x| x.0 == id) {
                        Some(x) => x.1 = sf,
                        None => surf.push((id, sf)),
                    }
                }
            }
            let flat = |sf: &Surface| -> Option<P3> {
                let n = s::normal(sf, 0.5, 0.5);
                let p0 = sf.cvs[0][0];
                if sf.cvs.iter().all(|row| row.iter().all(|q| dot(sub(*q, p0), n).abs() <= 1e-7 * size)) { Some(n) } else { None }
            };
            let ns: Vec<Option<P3>> = ids.iter().map(|id| surf.iter().find(|x| x.0 == *id).and_then(|x| flat(x.1))).collect();
            let square = ids.len() == 3 && ns.iter().all(|x| x.is_some()) && {
                let n: Vec<P3> = ns.iter().map(|x| x.unwrap_or([0.0; 3])).collect();
                dot(n[0], n[1]).powi(2) + dot(n[0], n[2]).powi(2) + dot(n[1], n[2]).powi(2) < 1e-12
            };
            let same = es.iter().all(|e| e.convex && (e.r0 - cr.r).abs() <= 1e-9 * cr.r && (e.r1 - cr.r).abs() <= 1e-9 * cr.r);
            let shortest = es.iter().fold(f64::INFINITY, |m, e| js::min(m, e.l));
            if square && same {
                if shortest < 2.0 * cr.r * (1.0 + 1e-9) {
                    return fail(
                        "nurbs.err.fillet_corner",
                        vec![("name", txt(&nm_of(&es[0].sol.name, &es[0].sol.id))), ("radius", FailVar::Num(r4(cr.r)))],
                    );
                }
                cr.kind = "sphere".into();
            }
        }
        out.push(cr);
    }
    Ok(out)
}

/// `sphere(doc, { center, radius, tol, name })`: a sphere solid with its exact topology.
fn sphere(doc: &Doc, center: P3, radius: f64, tol: f64, name: &str) -> R<(Doc, String)> {
    if !(radius > 0.0) || !center.iter().all(|x| x.is_finite()) {
        return Err(kf("nurbs.err.solid_size"));
    }
    let prof =
        c::arc(center, [1.0, 0.0, 0.0], [0.0, 0.0, 1.0], radius, -std::f64::consts::PI / 2.0, std::f64::consts::PI / 2.0).map_err(kf)?;
    let sf = k::revolve(&prof, center, [0.0, 0.0, 1.0], 2.0 * std::f64::consts::PI).map_err(kf)?;
    let (d, id, _) =
        so::add_faces(doc, &[NewFace { surface: sf, trim: None, name: None, aka: Vec::new() }], name, tol, &AddFacesOpts::default())?;
    let (d2, _) = so::with_topology(&d, &id, |surfs| surfs.first().and_then(crate::nurbs_brep::sphere_brep))?;
    Ok((d2, id))
}

/// `cornerTool(M, doc, c, tol)`: the corner cell (a cube of side r + r at the vertex, reaching r outside the solid) minus the ball in
/// its far corner, as a solid in the doc.
fn corner_tool(engine: Option<&dyn MeshEngine>, doc: &Doc, cr: &mut MeetCorner, tol: f64) -> R<(Doc, String)> {
    let (p, dirs, r) = (cr.p, cr.dirs.clone(), cr.r);
    let m = r;
    let pt = |a: f64, b: f64, cc: f64| add(p, add(mul(dirs[0], a), add(mul(dirs[1], b), mul(dirs[2], cc))));
    let cu = |i: usize, j: usize, kk: usize| pt(if i == 1 { r } else { -m }, if j == 1 { r } else { -m }, if kk == 1 { r } else { -m });
    let quads = [
        [cu(0, 0, 0), cu(1, 0, 0), cu(1, 1, 0), cu(0, 1, 0)],
        [cu(0, 0, 1), cu(1, 0, 1), cu(1, 1, 1), cu(0, 1, 1)],
        [cu(0, 0, 0), cu(1, 0, 0), cu(1, 0, 1), cu(0, 0, 1)],
        [cu(0, 1, 0), cu(1, 1, 0), cu(1, 1, 1), cu(0, 1, 1)],
        [cu(0, 0, 0), cu(0, 1, 0), cu(0, 1, 1), cu(0, 0, 1)],
        [cu(1, 0, 0), cu(1, 1, 0), cu(1, 1, 1), cu(1, 0, 1)],
    ];
    let faces: Vec<NewFace> = quads
        .iter()
        .map(|q| NewFace { surface: k::planar_patch(q[0], q[1], q[2], q[3]), trim: None, name: None, aka: Vec::new() })
        .collect();
    let (cube_doc, cube_id, _) = so::add_faces(doc, &faces, "corner cell", tol, &AddFacesOpts::default())?;
    let (ball_doc, ball_id) = sphere(&cube_doc, pt(r, r, r), r, tol, "corner ball")?;
    let sph = so::faces_of(&ball_doc, &ball_id)?.first().and_then(|i| i.surface().cloned());
    cr.sphere_surface = sph;
    let bo = BooleanOpts { tol, name: "corner".into(), topology: false, ..BooleanOpts::default() };
    let res = sm::boolean(engine, &ball_doc, &cube_id, &ball_id, "subtract", &bo)?;
    Ok((res.doc, res.id))
}

/// `setbackCorners(doc, solidId, edges, { radius, radius2, chamfer, tol })` (MW.1330): the corners of the picked edges.
pub fn setback_corners(
    doc: &Doc,
    solid_id: &str,
    edges: &[EdgeSpec],
    radius: f64,
    radius2: Option<f64>,
    chamfer: bool,
    tol: f64,
) -> R<sb::Analysis> {
    let mut list: Vec<(String, String, f64)> = Vec::new();
    for e in edges {
        let r = e.radius.unwrap_or(radius);
        let r1 = e.radius2.or(radius2).unwrap_or(r);
        if !(r > 0.0) || ((if r1 > 0.0 { r1 } else { r }) - r).abs() > 1e-9 * r {
            return Err(kf("nurbs.err.setback_mode"));
        }
        list.push((e.a.clone(), e.b.clone(), r));
    }
    sb::analyse(doc, solid_id, &list, chamfer, tol)
}

/// `setbackJobs(doc, solidId, edges, wanted, { radius, radius2, chamfer, tol })` (MW.1330): the set-back corners asked for, checked on
/// the solid as it is (every refusal comes before any cut).
fn setback_jobs(
    doc: &Doc,
    solid_id: &str,
    edges: &[EdgeSpec],
    wanted: &[SetbackWant],
    radius: f64,
    radius2: Option<f64>,
    chamfer: bool,
    tol: f64,
) -> R<Vec<sb::Job>> {
    let info = setback_corners(doc, solid_id, edges, radius, radius2, chamfer, tol)?;
    let name = |id: &str| -> String { info.faces.iter().find(|x| x.0 == id).map_or(id.to_string(), |f| nm_of(&f.1, &f.0)) };
    let mut by_key: Vec<(String, &SetbackWant)> = Vec::new();
    for w in wanted {
        let mut fs = w.faces.clone();
        fs.sort_unstable_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
        let key = fs.join("|");
        match by_key.iter_mut().find(|x| x.0 == key) {
            Some(x) => x.1 = w,
            None => by_key.push((key, w)),
        }
    }
    let asked: Vec<&sb::Corner> = info.corners.iter().filter(|cr| by_key.iter().any(|x| x.0 == cr.key)).collect();
    if asked.len() != by_key.len() {
        return Err(kf("nurbs.err.setback_none"));
    }
    let far_set = |e: &sb::Edge| -> Option<f64> {
        let other = asked.iter().find(|cr| Some(&cr.key) == e.far_corner.as_ref())?;
        if other.why.is_some() {
            return None;
        }
        let w = by_key.iter().find(|x| x.0 == other.key)?.1;
        let pk = sb::pair_key(&e.a, &e.b);
        let x = w.each.iter().find(|q| q.0 == pk).map(|q| q.1);
        let o = other.edges.iter().find(|q| sb::pair_key(&q.a, &q.b) == pk)?;
        let v = x.or(w.distance).unwrap_or(o.def);
        if v.is_finite() { Some(js::max(v, o.mitre)) } else { None }
    };
    let mut jobs = Vec::new();
    for cr in &asked {
        let w = by_key.iter().find(|x| x.0 == cr.key).map(|x| x.1).ok_or_else(|| kf("nurbs.err.setback_none"))?;
        let p = sb::plan(cr, &sb::Want { distance: w.distance, each: w.each.clone() }, &name, &far_set)?;
        if !p.sphere {
            jobs.push(sb::Job { corner: (*cr).clone(), s: p.s, sphere: false, build: false, face_surfaces: vec![], rounds: vec![] });
        }
    }
    Ok(jobs)
}

fn spec_key(e: &EdgeSpec) -> String {
    sb::pair_key(&e.a, &e.b)
}

fn filled(prs: &[Prep], tol: f64) -> f64 {
    let _ = (prs, tol);
    0.0
}

/// `filletEdges(M, doc, solidId, edges, opts)`: several edges at once (0.9 SU.747c). Every tool is prepared on the ORIGINAL solid,
/// then they are cut (or, on an inside edge, added) one after the other. Where the mesh Boolean cannot cut today's sphere corner the
/// same sphere is put in by trimming the mitred result, as the set-back corners are.
pub fn fillet_edges(engine: Option<&dyn MeshEngine>, doc: &Doc, solid_id: &str, edges: &[EdgeSpec], o: &EdgesOpts) -> R<EdgesOut> {
    match fillet_all(engine, doc, solid_id, edges, o) {
        Ok(x) => Ok(x),
        Err(e) => {
            if !["nurbs.err.bool_trim", "nurbs.err.solid_open"].contains(&e.code) || !o.corners || o.chain || o.chamfer {
                return Err(e);
            }
            match fillet_all(engine, doc, solid_id, edges, &EdgesOpts { sphere_by_trim: true, ..o.clone() }) {
                Ok(x) => Ok(x),
                Err(e2) => {
                    if e2.code == "nurbs.err.setback_none" {
                        Err(e)
                    } else {
                        Err(e2)
                    }
                }
            }
        }
    }
}

struct Last {
    boolean: Option<BoolReport>,
    volume: f64,
    area: Option<f64>,
    faces: Option<usize>,
}

/// `filletAll(M, doc, solidId, edges, opts)`.
#[allow(clippy::cognitive_complexity)]
pub fn fillet_all(engine: Option<&dyn MeshEngine>, doc: &Doc, solid_id: &str, edges_in: &[EdgeSpec], o: &EdgesOpts) -> R<EdgesOut> {
    let tol = o.tol;
    if edges_in.is_empty() || edges_in.len() > 64 {
        return Err(kf("nurbs.err.fillet_none"));
    }
    let mut section = o.section.clone();
    let (mut radius2, mut distance2, mut points, mut width, mut chain_on, mut joints) =
        (o.radius2, o.distance2, o.points.clone(), o.width, o.chain, o.joints.clone());
    if o.chamfer {
        if !(o.radius.is_finite() && o.radius > 0.0) {
            return Err(kf("nurbs.err.fillet_size"));
        }
        section = "chamfer".into();
        distance2 = Some(o.radius);
        radius2 = None;
        points = None;
        width = None;
        chain_on = false;
        joints = None;
    }
    let radius = o.radius;
    let wanted: Vec<SetbackWant> = o.setbacks.clone().unwrap_or_default().into_iter().filter(|x| !x.faces.is_empty() || true).collect();
    let mut edges: Vec<EdgeSpec> = edges_in.to_vec();
    let mut jobs: Vec<sb::Job> = Vec::new();
    if !wanted.is_empty() {
        if chain_on
            || width.is_some()
            || points.is_some()
            || (!o.chamfer && (distance2.is_some_and(|d| d != 0.0) || section != "circular"))
            || edges.iter().any(|e| e.points.is_some() || e.width.is_some_and(|w| w != 0.0))
        {
            return Err(kf("nurbs.err.setback_mode"));
        }
        jobs = setback_jobs(doc, solid_id, &edges, &wanted, radius, radius2, o.chamfer, tol)?;
    }
    // an inside corner of three rounds is built directly (the mesh Boolean cannot add all three): its edges skip the Boolean
    if o.sphere_by_trim && !o.chamfer {
        let info = setback_corners(doc, solid_id, &edges, radius, radius2, o.chamfer, tol)?;
        for cr in &info.corners {
            if cr.why.is_none() && !cr.convex && cr.sphereable && !jobs.iter().any(|j| j.corner.key == cr.key) {
                let sv = [cr.edges[0].r, cr.edges[1].r, cr.edges[2].r];
                jobs.push(sb::Job { corner: cr.clone(), s: sv, sphere: true, build: false, face_surfaces: vec![], rounds: vec![] });
            }
        }
    }
    for j in jobs.iter_mut() {
        j.build = !j.corner.convex && !o.chamfer;
    }
    let mut built_edges: Vec<(String, String)> = Vec::new();
    for j in &jobs {
        if j.build {
            for e in &j.corner.edges {
                if !built_edges.iter().any(|x| sb::pair_key(&x.0, &x.1) == sb::pair_key(&e.a, &e.b)) {
                    built_edges.push((e.a.clone(), e.b.clone()));
                }
            }
        }
    }
    let as_given = edges.clone();
    if !built_edges.is_empty() {
        edges.retain(|e| !built_edges.iter().any(|x| sb::pair_key(&x.0, &x.1) == spec_key(e)));
    }
    // MW.1137: one setting along a run of edges
    let mut plan: Option<bp::ChainPlan> = None;
    if chain_on {
        let pairs: Vec<(String, String)> = edges.iter().map(|e| (e.a.clone(), e.b.clone())).collect();
        let pl = bp::chain_plan(doc, solid_id, &pairs, tol)?;
        if width.is_some() || distance2.is_some_and(|d| d != 0.0) {
            return Err(kf("nurbs.err.fillet_law_excl"));
        }
        if pl.single {
            let js_ = joints.clone().unwrap_or_default();
            for (i, j) in js_.iter().enumerate() {
                if j.at != 0.0 || i > 0 {
                    return fail("nurbs.err.fillet_chain_joint", vec![("at", FailVar::Num(j.at)), ("max", FailVar::Num(0.0))]);
                }
            }
            if let Some(j0) = js_.first() {
                let mut pts: Vec<RadiusPoint> = points.clone().unwrap_or_default().into_iter().filter(|q| q.t != 0.0).collect();
                pts.push(RadiusPoint { t: 0.0, radius: j0.radius, slope: None });
                js::sort_by(&mut pts, |x, y| x.t - y.t);
                points = Some(pts);
            }
            edges = vec![EdgeSpec::new(&pl.order[0].a, &pl.order[0].b)];
        } else {
            edges = vec![EdgeSpec {
                chain: Some(ChainSpec {
                    pieces: pl.order.iter().map(|x| (x.a.clone(), x.b.clone())).collect(),
                    closed: pl.closed,
                    joints: joints.clone(),
                }),
                ..EdgeSpec::new(&pl.order[0].a, &pl.order[0].b)
            }];
        }
        plan = Some(pl);
    }
    let mut seen: HashSet<String> = HashSet::new();
    for e in &edges {
        let mut kk = [e.a.clone(), e.b.clone()];
        kk.sort_unstable_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
        if !seen.insert(kk.join("|")) {
            return fail("nurbs.err.fillet_dup", vec![("a", txt(&e.a)), ("b", txt(&e.b))]);
        }
    }
    let mut d = doc.clone();
    let mut prs: Vec<Prep> = Vec::new();
    for e in &edges {
        let fo = FilletOpts {
            radius: e.radius.unwrap_or(radius),
            radius2: e.radius2.or(radius2),
            tol,
            name: o.name.clone(),
            section: e.section.clone().unwrap_or_else(|| section.clone()),
            rho: e.rho.unwrap_or(o.rho),
            weight: e.weight.unwrap_or(o.weight),
            distance2: e.distance2.or(distance2),
            points: e.points.clone().or_else(|| points.clone()),
            law: e.law.clone().unwrap_or_else(|| o.law.clone()),
            width: e.width.or(width),
            joint: e.joint,
            chain: e.chain.clone(),
        };
        let pr = bp::prepare(&d, solid_id, &e.a, &e.b, &fo)?;
        d = pr.doc.clone();
        prs.push(pr);
    }
    let _ = filled(&prs, tol);
    // corners: where two or three filleted edges meet
    let all_circ = prs.iter().all(|pr| pr.kind == "circular" && pr.distance2.is_none() && !pr.lawed);
    let mut cs: Vec<MeetCorner> = corners_of(&prs)?;
    if !(o.corners && all_circ) {
        for cr in cs.iter_mut() {
            cr.kind = "mitre".into();
        }
    }
    for cr in &cs {
        for i in &cr.edges {
            if prs[*i].lawed {
                return fail("nurbs.err.fillet_law_corner", vec![("name", txt(&format!("{}, {}", prs[*i].name_a, prs[*i].name_b)))]);
            }
        }
    }
    for job in &jobs {
        for cr in cs.iter_mut() {
            if dist(cr.p, job.corner.point) <= 1e-6 * job.corner.size {
                cr.kind = "setback".into();
            }
        }
    }
    let start_sew = if prs.is_empty() {
        let fs = so::faces_of(doc, solid_id)?;
        Some(so::sew(&bp::sew_faces_of(&fs), &so::SewOpts { tol, ..so::SewOpts::default() })?)
    } else {
        None
    };
    let mut cur = solid_id.to_string();
    let mut before = match (&prs.first(), &start_sew) {
        (Some(p0), _) => p0.sw.volume,
        (None, Some(sw)) => sw.volume,
        _ => 0.0,
    };
    let mut last = match &start_sew {
        Some(sw) => Last { boolean: None, volume: sw.volume, area: Some(sw.area), faces: None },
        None => Last { boolean: None, volume: 0.0, area: None, faces: None },
    };
    let mut fills: Vec<FilletReport> = Vec::new();
    let mut spheres: Vec<(usize, String)> = Vec::new();
    if o.sphere_by_trim {
        let round: Vec<usize> = (0..cs.len()).filter(|i| cs[*i].kind == "sphere").collect();
        if round.is_empty() && built_edges.is_empty() {
            return Err(kf("nurbs.err.setback_none"));
        }
        let info = setback_corners(doc, solid_id, &as_given, radius, radius2, false, tol)?;
        for ci in round {
            let cr = &cs[ci];
            let corner = info.corners.iter().find(|x| x.why.is_none() && dist(x.point, cr.p) <= 1e-6 * x.size);
            let Some(corner) = corner else { return Err(kf("nurbs.err.setback_none")) };
            let sv = [corner.edges[0].r, corner.edges[1].r, corner.edges[2].r];
            jobs.push(sb::Job { corner: corner.clone(), s: sv, sphere: true, build: false, face_surfaces: vec![], rounds: vec![] });
            cs[ci].kind = "sphere_trim".into();
        }
    }
    for ci in 0..cs.len() {
        if cs[ci].kind == "sphere" {
            let (nd, id) = corner_tool(engine, &d, &mut cs[ci], tol)?;
            d = nd;
            spheres.push((ci, id));
        }
    }
    let mut last_fillet_boolean: Option<BoolReport> = None;
    for pr in &prs {
        let bo = BooleanOpts {
            tol,
            name: if o.name.is_empty() { pr.sol.name.clone() } else { o.name.clone() },
            tangent: pr.tangent_to.clone(),
            topology: false,
            ..BooleanOpts::default()
        };
        let res = sm::boolean(engine, &d, &cur, &pr.tool_id, if pr.convex { "subtract" } else { "union" }, &bo)?;
        let vol = res.report.volume();
        let fo = bp::finish(pr, sm::BoolRes { doc: res.doc.clone(), id: res.id.clone(), report: res.report.clone() }, before)?;
        fills.push(fo.fillet.clone());
        d = res.doc;
        cur = res.id;
        before = vol;
        last = Last { boolean: Some(res.report.clone()), volume: vol, area: None, faces: None };
        last_fillet_boolean = Some(res.report);
    }
    // MW.1330: a round into a corner sharper than 90 degrees is kept only when the result closes
    if let Some(sharp) = prs.iter().find(|pr| pr.slanted) {
        if jobs.is_empty() && !cs.iter().any(|x| x.kind == "sphere") {
            let fs = so::faces_of(&d, &cur)?;
            let sw = so::sew(&bp::sew_faces_of(&fs), &so::SewOpts { tol, ..so::SewOpts::default() })?;
            if !sw.closed {
                return fail(
                    "nurbs.err.fillet_radius",
                    vec![("name", txt(&format!("{}, {}", sharp.name_a, sharp.name_b))), ("radius", FailVar::Num(r4(sharp.r0)))],
                );
            }
        }
    }
    let mut corner_reports: Vec<CornerRep> = cs
        .iter()
        .map(|x| CornerRep { kind: x.kind.clone(), edges: x.edges.len(), point: x.p, radius: x.r, ..CornerRep::default() })
        .collect();
    for (ci, id) in &spheres {
        let cr = cs[*ci].clone();
        let bo = BooleanOpts { tol, name: o.name.clone(), topology: false, ..BooleanOpts::default() };
        let res = sm::boolean(engine, &d, &cur, id, "subtract", &bo)?;
        let vol = res.report.volume();
        let taken = before - vol;
        let cell = cr.r.powi(3);
        if taken > cell * (1.0 + 1e-6) + 4.0 * tol * cr.r * cr.r {
            return fail(
                "nurbs.err.fillet_hits",
                vec![("name", txt(&nm_of(&prs[0].sol.name, &prs[0].sol.id))), ("mm3", FailVar::Num(js::round(taken - cell)))],
            );
        }
        let faces: Vec<String> = so::solid(&res.doc, &res.id)
            .map(|b| b.faces.clone())
            .unwrap_or_default()
            .into_iter()
            .filter(|f| {
                res.doc.items.iter().find(|i| i.id == *f).and_then(|i| i.surface()).is_some_and(|sf| cr.sphere_surface.as_ref() == Some(sf))
            })
            .collect();
        corner_reports[*ci].taken = Some(taken);
        corner_reports[*ci].face = Some(faces);
        d = res.doc.clone();
        cur = res.id.clone();
        before = vol;
        last.boolean = Some(res.report);
        last.volume = vol;
    }
    let _ = &last_fillet_boolean;
    // MW.1330: the set-back corners: rounds cut at their planes, faces trimmed along the face curves, the openings filled
    if !jobs.is_empty() {
        let orig = so::faces_of(doc, solid_id)?;
        let mut jl: Vec<sb::Job> = Vec::new();
        for j in &jobs {
            let mut fsurf: Vec<Surface> = Vec::new();
            for id in &j.corner.face_ids {
                let sf =
                    orig.iter().find(|f| f.id == *id).and_then(|f| f.surface().cloned()).ok_or_else(|| kf("nurbs.err.setback_none"))?;
                fsurf.push(sf);
            }
            let mut rounds: Vec<Surface> = Vec::new();
            if !j.build {
                for e in &j.corner.edges {
                    let pk = sb::pair_key(&e.a, &e.b);
                    let ix = edges.iter().position(|x| spec_key(x) == pk).ok_or_else(|| kf("nurbs.err.setback_none"))?;
                    rounds.push(prs[ix].fsurf.clone());
                }
            }
            jl.push(sb::Job { face_surfaces: fsurf, rounds, ..j.clone() });
        }
        let made = sb::apply(&d, &cur, &jl, tol)?;
        d = made.doc;
        let left: HashSet<String> = so::solid(&d, &cur).map(|b| b.faces.iter().cloned().collect()).unwrap_or_default();
        for f in fills.iter_mut() {
            f.face.retain(|id| left.contains(id));
        }
        for (i, m) in made.corners.iter().enumerate() {
            let jc = &jobs[i].corner;
            let at = corner_reports.iter().position(|x| dist(x.point, m.point) <= 1e-6 * jc.size);
            let ai = match at {
                Some(a) => a,
                None => {
                    corner_reports.push(CornerRep {
                        kind: "sphere".into(),
                        edges: 3,
                        point: m.point,
                        radius: jc.edges[0].r,
                        ..CornerRep::default()
                    });
                    corner_reports.len() - 1
                }
            };
            for id in &m.rounds {
                fills.push(FilletReport {
                    radius: jc.edges[0].r,
                    radius2: jc.edges[0].r,
                    convex: false,
                    length: jc.edges[0].l,
                    closed_edge: false,
                    stations: 0,
                    deviation: 0.0,
                    changed: 0.0,
                    bound: 0.0,
                    tangent: 0.0,
                    section: "circular".into(),
                    rho: None,
                    weight: None,
                    weight_held: None,
                    distance2: None,
                    curvature: 0.0,
                    law: None,
                    chain: None,
                    faces: [String::new(), String::new()],
                    face: vec![id.clone()],
                });
            }
            let rep = &mut corner_reports[ai];
            if jobs[i].sphere {
                rep.kind = "sphere".into();
                rep.face = Some(m.faces.clone());
                continue;
            }
            rep.kind = "setback".into();
            rep.setbacks = Some(m.s);
            rep.gap = Some(m.gap);
            rep.angle = m.angle;
            rep.flat = Some(m.flat);
            rep.patches = Some(m.count);
            rep.face = Some(m.faces.clone());
            rep.folded = m.folded;
        }
        last.volume = made.volume;
        last.area = Some(made.area);
        last.faces = so::solid(&d, &cur).map(|b| b.faces.len());
    }
    let (d_topo, topo) = so::derive_topology(&d, &cur, tol)?;
    let mut out = EdgesOut {
        doc: d_topo,
        id: cur.clone(),
        boolean: last.boolean.clone(),
        volume: last.volume,
        area: last.area,
        faces: last.faces,
        topology: topo,
        fillet: fills.first().cloned(),
        fillets: fills.clone(),
        edges: fills.len(),
        corners: corner_reports,
        chain: None,
    };
    if let Some(pl) = &plan {
        // MW.1137: the run's report
        let f0 = fills.first();
        let ci = f0.and_then(|f| f.chain.clone());
        let lp: Vec<(f64, f64, f64)> = f0.and_then(|f| f.law.as_ref()).and_then(|l: &LawInfo| l.points.clone()).unwrap_or_default();
        let typed: Vec<(f64, f64, bool)> = match f0.and_then(|f| f.law.as_ref()).and_then(|l| l.typed.clone()) {
            Some(t) => t.iter().map(|q| (q.t, q.radius, q.joint)).collect(),
            None if pl.single => points.clone().unwrap_or_default().iter().map(|q| (q.t, q.radius, q.t == 0.0)).collect(),
            None => Vec::new(),
        };
        let pts = typed
            .iter()
            .map(|q| {
                let hit = lp.iter().find(|x| (x.0 - q.0).abs() < 1e-9);
                (q.0, q.1, hit.map(|h| h.2), q.2)
            })
            .collect();
        let joints = ci.as_ref().map(|c| c.joints.clone()).unwrap_or_default();
        let worst_jump = if joints.is_empty() { 0.0 } else { joints.iter().fold(f64::NEG_INFINITY, |m, j| js::max(m, j.jump)) };
        out.chain = Some(RunReport {
            edges: pl.order.len(),
            closed: pl.closed,
            length: pl.length,
            points: pts,
            joints,
            worst_deviation: f0.map_or(0.0, |f| f.deviation),
            worst_tangent: f0.map_or(0.0, |f| f.tangent),
            worst_jump,
        });
    }
    // painted(doc, solidId, out)
    let mut dd = out.doc.clone();
    bp::paint_doc(doc, solid_id, &mut dd, &out.id)?;
    out.doc = dd;
    Ok(out)
}

/// `FilletOut` is what `fillet` returns; `EdgesOut` what `filletEdges` returns. This reads the faces of a result solid.
pub fn faces_of_result<'a>(doc: &'a Doc, id: &str) -> Vec<&'a DocItem> {
    so::faces_of(doc, id).unwrap_or_default()
}

#[allow(dead_code)]
fn unused(_: FilletOut) {}
