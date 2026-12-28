//! nurbs/step.js `readStep` (0.17.0): STEP text back into a patch set: the faces, the curves, the solids with the file's own
//! topology (`topologyFor`), each solid checked (`verifySolid`), an assembly's placements (`placementsOf`) and the sheets.
//! `read_step_async` of the JS (the same reader run in slices for the page) is `read_step` here: there is no page to draw.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use crate::js;
use crate::nurbs_analytic::{self as an, ACurve};
use crate::nurbs_brep::{self as br, Brep, Edge as BEdge, Face as BFace, Item as BItem, Rec};
use crate::nurbs_curve as c;
use crate::nurbs_doc::{self as nd, Doc, Geom, Item as DocItem, SolidRec};
use crate::nurbs_solid as so;
use crate::nurbs_step_check::{self as ck, Verify};
use crate::nurbs_step_p21::{self as p, CHECK_REL, Ent, MAX_STEP_FACES, Pv, at, parse_p21};
use crate::nurbs_step_read::{P3, R, Rd, SWEPT, add, clean_id_str, clean_name_str, cross, dot, fl, is_too_many, len, mul, norm, sub};
use crate::nurbs_surface as s;
use crate::nurbs_trim::{Fail, FailVar};

pub use crate::nurbs_step_p21::{MAX_STEP_FACES as MAX_FACES, parse_p21 as parse};

/// The options of [`read_step`]: `place` (each solid where the file's assembly puts it, once for each place) and `verify`.
#[derive(Clone, Copy, Debug)]
pub struct ReadOpts {
    pub place: bool,
    pub verify: bool,
}
impl Default for ReadOpts {
    fn default() -> Self {
        ReadOpts { place: true, verify: true }
    }
}

/// A solid of the file that is no solid here.
#[derive(Clone, Debug, PartialEq)]
pub struct Dropped {
    pub entity: i64,
    pub name: String,
    /// `faces`, `open`, `shared` or `limit`.
    pub why: &'static str,
    pub faces: usize,
    pub read: usize,
}

/// What reading found (the JS `report`).
#[derive(Clone, Debug, Default)]
pub struct ReadReport {
    /// `report.faces`: faces in the file, faces read.
    pub faces_file: usize,
    pub faces_read: usize,
    /// `report.sag`: per item id.
    pub sag: HashMap<String, f64>,
    /// `report.solids`: solid id of the doc -> the file's solid entity.
    pub solids: Option<Vec<(String, i64)>>,
    pub checks: Vec<(String, Verify)>,
    pub dropped: Vec<Dropped>,
    pub placed: Option<usize>,
    pub unplaced: Option<usize>,
}

struct Entry {
    face: i64,
    flip: bool,
}

struct TEdge {
    c: ACurve,
    t: [f64; 2],
    v: [usize; 2],
    rev: bool,
    soft: bool,
    i: usize,
}
struct TFace {
    s: usize,
    out: i32,
    loops: Vec<Vec<i64>>,
    turned: bool,
}

fn br_items(its: &[DocItem]) -> Vec<BItem> {
    its.iter().filter_map(|i| i.surface().map(|sf| BItem { surface: sf.clone(), trim: i.trim.clone() })).collect()
}

fn rec_of(sf: &s::Surface) -> Rec {
    let g = an::recognise(sf);
    match (g.rec, g.map) {
        (Some(r), Some(_)) => Rec::Analytic(r),
        _ => Rec::Nurbs,
    }
}

/// `topologyFor(entries, its)`: the file's own topology as the solid's topology (brep.js).
fn topology_for(rd: &mut Rd, entries: &[Entry], its: &mut [DocItem]) -> R<Option<Brep>> {
    let mut v_of: HashMap<i64, usize> = HashMap::new();
    let mut vertices: Vec<P3> = Vec::new();
    let mut e_of: HashMap<i64, Option<usize>> = HashMap::new();
    let mut edges: Vec<TEdge> = Vec::new();
    let mut users: Vec<Vec<usize>> = Vec::new();
    let mut faces: Vec<TFace> = Vec::new();
    let mut surfaces: Vec<Rec> = Vec::new();
    for k in 0..entries.len() {
        let Some(e) = rd.get_id(entries[k].face) else { return Ok(None) };
        let se = rd.get(e.p(2));
        let sense = !e.p(3).is_enum("F");
        let sf = match its.get(k).and_then(|i| i.surface()) {
            Some(x) => x.clone(),
            None => return Ok(None),
        };
        let rec = rec_of(&sf);
        let mut loops: Vec<Vec<i64>> = Vec::new();
        let brs: Vec<Pv> = e.p(1).list().map(|l| l.to_vec()).unwrap_or_default();
        for brr in &brs {
            let Some(bd) = rd.get(brr) else { continue };
            let Some(lp) = rd.get(bd.p(1)) else { continue };
            if lp.ty != "EDGE_LOOP" {
                continue;
            }
            let mut ces: Vec<i64> = Vec::new();
            let oers: Vec<Pv> = lp.p(1).list().map(|l| l.to_vec()).unwrap_or_default();
            for oer in &oers {
                let Some(oe) = rd.get(oer) else { return Ok(None) };
                // edgeOf(oe.params[3])
                let r3 = oe.p(3).clone();
                let key = r3.as_ref();
                let idx = match key.and_then(|kk| e_of.get(&kk).cloned()) {
                    Some(x) => x,
                    None => {
                        let d = rd.edge_data(&r3)?;
                        let mut out = None;
                        if let Some(d) = d {
                            let mut vid = |k2: i64, pt: P3| -> usize {
                                *v_of.entry(k2).or_insert_with(|| {
                                    vertices.push(pt);
                                    vertices.len() - 1
                                })
                            };
                            let a = vid(d.a, d.p1);
                            let b = vid(d.b, d.p2);
                            let i = edges.len();
                            edges.push(TEdge {
                                c: d.c.clone(),
                                t: d.t,
                                v: if d.fwd { [a, b] } else { [b, a] },
                                rev: !d.fwd,
                                soft: d.soft,
                                i,
                            });
                            users.push(Vec::new());
                            out = Some(i);
                        }
                        if let Some(kk) = key {
                            e_of.insert(kk, out);
                        }
                        out
                    }
                };
                let Some(i) = idx else { return Ok(None) };
                let ed = &edges[i];
                ces.push((ed.i as i64 + 1) * if (!oe.p(4).is_enum("F")) != ed.rev { 1 } else { -1 });
            }
            if bd.p(2).is_enum("F") {
                ces = ces.iter().rev().map(|x| -x).collect();
            }
            let old = ces.clone();
            ces.retain(|x| !old.contains(&-x)); // the surface's own seam
            // what is left is cut into the closed loops it forms
            let mut run: Vec<(i64, usize)> = Vec::new();
            for x in &ces {
                let ed = &edges[(x.unsigned_abs() - 1) as usize];
                let a = if *x > 0 { ed.v[0] } else { ed.v[1] };
                let b = if *x > 0 { ed.v[1] } else { ed.v[0] };
                run.push((*x, a));
                let mut i = run.len() as i64 - 1;
                while i >= 0 && run[i as usize].1 != b {
                    i -= 1;
                }
                if i >= 0 {
                    let part: Vec<i64> = run.split_off(i as usize).into_iter().map(|r| r.0).collect();
                    for y in &part {
                        users[(y.unsigned_abs() - 1) as usize].push(k);
                    }
                    loops.push(part);
                }
            }
            if !run.is_empty() {
                let part: Vec<i64> = run.iter().map(|r| r.0).collect();
                for y in &part {
                    users[(y.unsigned_abs() - 1) as usize].push(k);
                }
                loops.push(part);
            }
        }
        // which way is out
        let mut out: i32 = if sense { 1 } else { -1 };
        {
            let (ua, ub) = s::domain_u(&sf);
            let (va, vb) = s::domain_v(&sf);
            let u = ua + (ub - ua) * 0.37;
            let v = va + (vb - va) * 0.41;
            let pnt = s::point(&sf, u, v);
            let own = match &rec {
                Rec::Nurbs => s::normal(&sf, u, v),
                Rec::Analytic(r) if r.kind == an::SurfKind::Plane => r.n,
                Rec::Analytic(r) => an::normal_at(r, pnt),
            };
            let mut file_n = own;
            let kind_of = |t: &str| match t {
                "CYLINDRICAL_SURFACE" => Some("cylinder"),
                "CONICAL_SURFACE" => Some("cone"),
                "SPHERICAL_SURFACE" => Some("sphere"),
                "TOROIDAL_SURFACE" => Some("torus"),
                _ => None,
            };
            if let Some(se) = &se {
                if se.ty == "PLANE" {
                    if let Some(f) = rd.frame_of(se.p(1)) {
                        file_n = f.z;
                    }
                } else if let Some(kn) = kind_of(&se.ty) {
                    if rec.kind() != kn {
                        file_n = rd.elem_normal(se, pnt).unwrap_or(own);
                    }
                } else if SWEPT.contains(&se.ty.as_str()) {
                    file_n = rd.file_normal(se, &sf, u, v);
                } else {
                    file_n = s::normal(&sf, u, v);
                }
            } else {
                file_n = s::normal(&sf, u, v);
            }
            if dot(file_n, own) < 0.0 {
                out = -out;
            }
        }
        // a shell used the other way round: every face looks the other way AND every bound runs the other way
        if entries[k].flip {
            out = -out;
            loops = loops.into_iter().map(|l| l.into_iter().rev().map(|x| -x).collect()).collect();
        }
        surfaces.push(rec);
        faces.push(TFace { s: k, out, loops, turned: false });
    }
    // a face whose bounds all run the wrong way round: turn whole faces so that every edge runs once each way
    {
        let mut uses: Vec<Vec<(usize, i64)>> = vec![Vec::new(); edges.len()];
        for (k, f) in faces.iter().enumerate() {
            for l in &f.loops {
                for x in l {
                    uses[(x.unsigned_abs() - 1) as usize].push((k, x.signum()));
                }
            }
        }
        if uses.iter().any(|u| u.len() == 2 && u[0].0 != u[1].0 && u[0].1 == u[1].1) {
            let mut adj: Vec<Vec<(usize, bool)>> = vec![Vec::new(); faces.len()];
            let mut sound = true;
            for u in &uses {
                if u.len() != 2 {
                    if !u.is_empty() {
                        sound = false;
                    }
                    continue;
                }
                if u[0].0 == u[1].0 {
                    if u[0].1 == u[1].1 {
                        sound = false;
                    }
                    continue;
                }
                let differ = u[0].1 == u[1].1;
                adj[u[0].0].push((u[1].0, differ));
                adj[u[1].0].push((u[0].0, differ));
            }
            let mut turn: Vec<Option<bool>> = vec![None; faces.len()];
            let mut k0 = 0;
            while k0 < faces.len() && sound {
                if turn[k0].is_some() {
                    k0 += 1;
                    continue;
                }
                let mut group = vec![k0];
                turn[k0] = Some(false);
                let mut i = 0;
                while i < group.len() && sound {
                    let gi = group[i];
                    for &(j, differ) in &adj[gi] {
                        let want = (turn[gi] == Some(true)) != differ;
                        match turn[j] {
                            None => {
                                turn[j] = Some(want);
                                group.push(j);
                            }
                            Some(t) if t != want => sound = false,
                            _ => {}
                        }
                    }
                    i += 1;
                }
                if sound && group.iter().filter(|k| turn[**k] == Some(true)).count() * 2 > group.len() {
                    for k in &group {
                        turn[*k] = turn[*k].map(|t| !t);
                    }
                }
                k0 += 1;
            }
            if sound {
                for (k, f) in faces.iter_mut().enumerate() {
                    if turn[k] == Some(true) {
                        f.loops = f.loops.iter().map(|l| l.iter().rev().map(|x| -x).collect()).collect();
                        f.turned = true;
                    }
                }
            }
        }
    }
    // edges written as B-splines between two analytic faces: their exact curve, when their points lie on one
    let mut size = 0.0f64;
    for it in its.iter() {
        if let Some(sf) = it.surface() {
            size = js::max(size, s::size(sf));
        }
    }
    for ei in 0..edges.len() {
        if !edges[ei].soft || users[ei].len() != 2 {
            continue;
        }
        let (fa, fb) = (users[ei][0], users[ei][1]);
        let (Rec::Analytic(ra), Rec::Analytic(rb)) = (&surfaces[fa], &surfaces[fb]) else { continue };
        if fa == fb {
            continue;
        }
        let ACurve::Bspline(sp) = &edges[ei].c else { continue };
        let cv = sp.curve.clone();
        let [da, db] = edges[ei].t;
        let pts: Vec<P3> = (0..25).map(|i| c::point(&cv, da + (db - da) * i as f64 / 24.0)).collect();
        let Some(x) = br::exact_edge(ra, rb, &pts, 1e-9 * size, js::max(1e-5, 1e-7 * size)) else { continue };
        if x.rev {
            edges[ei].v = [edges[ei].v[1], edges[ei].v[0]];
            for f in faces.iter_mut() {
                for l in f.loops.iter_mut() {
                    for ce in l.iter_mut() {
                        if (ce.unsigned_abs() - 1) as usize == edges[ei].i {
                            *ce = -*ce;
                        }
                    }
                }
            }
        }
        edges[ei].c = x.c;
        edges[ei].t = x.t;
    }
    // a face on a curved patch that looks the other way than its bounds were written for: made again the way they really run
    for k in 0..faces.len() {
        let turned = faces[k].turned != entries[k].flip;
        faces[k].turned = false;
        if !turned || matches!(&surfaces[k], Rec::Analytic(r) if r.kind == an::SurfKind::Plane) {
            continue;
        }
        let Some(fe) = rd.get_id(entries[k].face) else { continue };
        let Some(made) = rd.build_face(&fe, true)? else { continue };
        its[k].geom = Geom::Surface(made.s.clone());
        its[k].trim = made.trim.clone();
        let nr = rec_of(&made.s);
        if nr.kind() == surfaces[k].kind() {
            surfaces[k] = nr;
        }
    }
    let mut used: HashSet<usize> = HashSet::new();
    for f in &faces {
        for l in &f.loops {
            for ce in l {
                used.insert((ce.unsigned_abs() - 1) as usize);
            }
        }
    }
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
    let bfaces: Vec<BFace> = faces
        .iter()
        .map(|f| BFace {
            s: f.s,
            out: f.out,
            loops: f
                .loops
                .iter()
                .map(|l| {
                    l.iter().map(|ce| (emap.get(&((ce.unsigned_abs() - 1) as usize)).map_or(0, |x| *x as i64) + 1) * ce.signum()).collect()
                })
                .collect(),
        })
        .collect();
    let raw = Brep { surfaces, vertices: v2, edges: e2, faces: bfaces, sig: None, tol: None };
    let items = br_items(its);
    let withsig = br::with_sig(&raw, &items);
    let json = br::brep_to_json(&withsig);
    Ok(br::clean_brep(&json, &items))
}

struct Sol {
    id: String,
    name: String,
    faces: Vec<String>,
    entries: Option<Vec<Entry>>,
    entity: i64,
    in_file: usize,
    shells: usize,
}

fn item_for(rd: &Rd, id: &str) -> String {
    let _ = rd;
    id.to_string()
}

fn solid_only_doc(doc: &Doc, one: &SolidRec) -> Doc {
    let items = one.faces.iter().filter_map(|f| doc.items.iter().find(|i| i.id == *f).cloned()).collect();
    Doc { items, solids: Some(vec![one.clone()]), shells: None, ..doc.clone() }
}

fn fresh(taken: &mut HashSet<String>, pre: &str) -> String {
    let mut n = 1;
    while taken.contains(&format!("{pre}{n}")) {
        n += 1;
    }
    let id = format!("{pre}{n}");
    taken.insert(id.clone());
    id
}

/// `readStep(text, report, opts)`: STEP text back into a patch set (every B-spline face surface, analytic face as an exact patch,
/// curve-set curve and manifold solid), in mm. `Err`: `nurbs.err.step_*`, `too_big`, `too_many`.
pub fn read_step(text: &str, opts: &ReadOpts) -> Result<(Doc, ReadReport), Fail> {
    let pf = parse_p21(text)?;
    let mut rd = Rd::new(pf);
    rd.find_units();
    let mut report = ReadReport::default();
    let mut ids: Vec<i64> = rd.order.clone();
    ids.sort();
    let is_face = |e: &Ent| e.ty == "ADVANCED_FACE" || e.ty == "FACE_SURFACE";
    let file_faces = ids.iter().filter(|i| rd.e.get(i).is_some_and(|e| is_face(e))).count();
    if file_faces > MAX_STEP_FACES {
        return Err(Fail::with("nurbs.err.too_many", vec![("max", FailVar::Num(MAX_STEP_FACES as f64))]));
    }
    let mut items: Vec<DocItem> = Vec::new();
    let mut taken: HashSet<String> = HashSet::new();
    let mut face_item: HashMap<i64, String> = HashMap::new();
    let mut face_sag: HashMap<String, f64> = HashMap::new();
    let mut cvs_total = 0usize;
    for id in &ids {
        let Some(e) = rd.get_id(*id) else { continue };
        if is_face(&e) {
            let Some(made) = rd.build_face(&e, false)? else { continue };
            let se = rd.get(e.p(2));
            cvs_total += made.s.cvs.len() * made.s.cvs[0].len();
            if cvs_total > 40_000_000 {
                return Err(Fail::with("nurbs.err.too_many", vec![("max", FailVar::Num(40_000_000.0))]));
            }
            let mut iid = se.as_ref().and_then(|se| clean_id_str(&rd.name_of(se)));
            if iid.as_ref().is_none_or(|x| taken.contains(x)) {
                let mut n = items.len() + 1;
                while taken.contains(&format!("s{n}")) {
                    n += 1;
                }
                iid = Some(format!("s{n}"));
            }
            let iid = iid.unwrap_or_default();
            taken.insert(iid.clone());
            let mut it = DocItem::new(&iid, &clean_name_str(e.p(0).str().unwrap_or("")), Geom::Surface(made.s));
            it.trim = made.trim;
            items.push(it);
            face_item.insert(*id, iid.clone());
            face_sag.insert(iid, made.loops.sag + if made.loops.missing > 0 { f64::INFINITY } else { 0.0 });
        } else if e.ty == "GEOMETRIC_CURVE_SET" {
            let refs: Vec<Pv> = e.p(1).list().map(|l| l.to_vec()).unwrap_or_default();
            for r in &refs {
                let Some(ce) = rd.get(r) else { continue };
                let cv = match rd.curve_of(&ce) {
                    Ok(Some(x)) => x,
                    _ => continue,
                };
                let mut iid = clean_id_str(&rd.name_of(&ce));
                if iid.as_ref().is_none_or(|x| taken.contains(x)) {
                    let mut n = items.len() + 1;
                    while taken.contains(&format!("c{n}")) {
                        n += 1;
                    }
                    iid = Some(format!("c{n}"));
                }
                let iid = iid.unwrap_or_default();
                taken.insert(iid.clone());
                items.push(DocItem::new(&iid, "", Geom::Curve(cv)));
            }
        }
    }
    if items.is_empty() {
        return Err(fl("nurbs.err.step_empty"));
    }
    let mut doc = Doc { items, ..nd::new_doc() };
    report.faces_file = file_faces;
    report.faces_read = face_item.len();
    report.sag = face_sag.clone();
    // closed shells of manifold solid B-reps come back as solids
    let mut sols: Vec<Sol> = Vec::new();
    for id in &ids {
        let Some(e) = rd.get_id(*id) else { continue };
        if e.ty != "MANIFOLD_SOLID_BREP" && e.ty != "BREP_WITH_VOIDS" {
            continue;
        }
        let mut shells: Vec<(Option<Rc<Ent>>, bool)> = vec![(rd.get(e.p(1)), false)];
        if e.ty == "BREP_WITH_VOIDS" {
            if let Some(l) = e.p(2).list() {
                for r in l {
                    if let Some(o) = rd.get(r) {
                        if o.ty == "ORIENTED_CLOSED_SHELL" {
                            shells.push((rd.get(o.p(2)), o.p(3).is_enum("F")));
                        } else {
                            shells.push((Some(o), false));
                        }
                    }
                }
            }
        }
        let mut entries: Vec<Entry> = Vec::new();
        let mut in_file = 0usize;
        for (sh, flip) in &shells {
            if let Some(sh) = sh {
                if sh.ty == "CLOSED_SHELL" {
                    if let Some(l) = sh.p(1).list() {
                        for r in l {
                            in_file += 1;
                            if let Some(rr) = r.as_ref() {
                                if face_item.contains_key(&rr) {
                                    entries.push(Entry { face: rr, flip: *flip });
                                }
                            }
                        }
                    }
                }
            }
        }
        let whole = shells.iter().all(|(sh, _)| sh.as_ref().is_some_and(|x| x.ty == "CLOSED_SHELL")) && entries.len() == in_file;
        let name = clean_name_str(e.p(0).str().unwrap_or(""));
        if !entries.is_empty() {
            let faces = entries.iter().map(|x| face_item.get(&x.face).cloned().unwrap_or_default()).collect();
            sols.push(Sol {
                id: String::new(),
                name,
                faces,
                entries: if whole { Some(entries) } else { None },
                entity: *id,
                in_file,
                shells: shells.len(),
            });
        } else {
            report.dropped.push(Dropped { entity: *id, name, why: "faces", faces: in_file, read: 0 });
        }
    }
    let mut checks: Vec<(String, Verify)> = Vec::new();
    if !sols.is_empty() {
        // a face belongs to one solid: a shell two solids name is the first one's
        let mut owned: HashSet<String> = HashSet::new();
        let mut kept: Vec<Sol> = Vec::new();
        for mut b in sols {
            if kept.len() >= so::MAX_SOLIDS {
                report.dropped.push(Dropped {
                    entity: b.entity,
                    name: b.name.clone(),
                    why: "limit",
                    faces: b.in_file,
                    read: b.faces.len(),
                });
                continue;
            }
            let uniq: HashSet<&String> = b.faces.iter().collect();
            if b.faces.iter().any(|f| owned.contains(f)) || uniq.len() != b.faces.len() {
                report.dropped.push(Dropped {
                    entity: b.entity,
                    name: b.name.clone(),
                    why: "shared",
                    faces: b.in_file,
                    read: b.faces.len(),
                });
                continue;
            }
            for f in &b.faces {
                owned.insert(f.clone());
            }
            let mut n = kept.len() + 1;
            while taken.contains(&format!("b{n}")) {
                n += 1;
            }
            b.id = format!("b{n}");
            taken.insert(b.id.clone());
            kept.push(b);
        }
        let mut out: Vec<(SolidRec, i64)> = Vec::new();
        for b in &kept {
            let mut its: Vec<DocItem> = b.faces.iter().filter_map(|f| doc.items.iter().find(|i| i.id == *f).cloned()).collect();
            let was_n = its.len();
            let mut brep: Option<Brep> = None;
            if let Some(entries) = &b.entries {
                if its.len() == entries.len() {
                    let before: Vec<DocItem> = its.clone();
                    if let Ok(Some(bp)) = topology_for(&mut rd, entries, &mut its) {
                        for (k, it) in its.iter().enumerate() {
                            let same = before.get(k).is_some_and(|o| o.surface() == it.surface() && o.trim == it.trim);
                            if !same {
                                if let Some(slot) = doc.items.iter_mut().find(|x| x.id == it.id) {
                                    *slot = it.clone();
                                }
                            }
                        }
                        brep = Some(bp);
                    }
                }
            }
            let _ = was_n;
            let brep_json = brep.as_ref().map(br::brep_to_json);
            let mut one = SolidRec { id: b.id.clone(), name: b.name.clone(), faces: b.faces.clone(), brep, brep_json };
            if one.brep.is_none() && b.entries.is_some() {
                if let Ok((d1, _)) = so::derive_topology(&solid_only_doc(&doc, &one), &b.id, so::TOL) {
                    if let Some(x) = so::solid(&d1, &b.id) {
                        one = x.clone();
                    }
                }
            }
            // no solid is handed on unchecked
            if b.entries.is_none() {
                report.dropped.push(Dropped {
                    entity: b.entity,
                    name: b.name.clone(),
                    why: "faces",
                    faces: b.in_file,
                    read: b.faces.len(),
                });
                continue;
            }
            if opts.verify {
                let chk = ck::verify_solid(&solid_only_doc(&doc, &one), &b.id, Some(&face_sag), Some(b.shells), None);
                if chk.why == Some("open") {
                    report.dropped.push(Dropped {
                        entity: b.entity,
                        name: b.name.clone(),
                        why: "open",
                        faces: b.in_file,
                        read: b.faces.len(),
                    });
                    continue;
                }
                let ok = chk.ok;
                checks.push((b.id.clone(), chk));
                if !ok && one.brep.is_some() {
                    one = SolidRec { id: one.id.clone(), name: one.name.clone(), faces: one.faces.clone(), brep: None, brep_json: None };
                }
            }
            out.push((one, b.entity));
        }
        if !out.is_empty() {
            doc.solids = Some(out.iter().map(|x| x.0.clone()).collect());
        }
        report.solids = Some(out.iter().map(|x| (x.0.id.clone(), x.1)).collect());
        // an assembly: each solid where the file places it, once for each place
        if opts.place && !out.is_empty() {
            let wh = placements_of(&rd);
            let mut made = 0usize;
            let mut missed = 0usize;
            let still = |m: &[f64; 16]| m.iter().enumerate().all(|(i, v)| (v - if i % 5 == 0 { 1.0 } else { 0.0 }).abs() < 1e-12);
            for (b, entity) in &out {
                let Some(list) = wh.get(entity) else { continue };
                if list.is_empty() || (list.len() == 1 && still(&list[0])) {
                    continue;
                }
                let Some(src) = so::solid(&doc, &b.id).cloned() else { continue };
                let src_faces: Vec<DocItem> = so::faces_of(&doc, &b.id).map(|v| v.into_iter().cloned().collect()).unwrap_or_default();
                let mut copies: Vec<String> = vec![b.id.clone()];
                for k in 1..list.len() {
                    if doc.items.len() + src_faces.len() > MAX_STEP_FACES || so::solids(&doc).len() >= so::MAX_SOLIDS {
                        missed += list.len() - k;
                        break;
                    }
                    let faces: Vec<DocItem> = src_faces
                        .iter()
                        .map(|f| {
                            let mut n = f.clone();
                            n.id = fresh(&mut taken, "pl");
                            n
                        })
                        .collect();
                    let cid = fresh(&mut taken, "b");
                    let mut sl: Vec<SolidRec> = so::solids(&doc).to_vec();
                    sl.push(SolidRec { id: cid.clone(), faces: faces.iter().map(|f| f.id.clone()).collect(), ..src.clone() });
                    doc.items.extend(faces);
                    doc.solids = Some(sl);
                    if let Some(orig) = checks.iter().find(|x| x.0 == b.id).map(|x| x.1.clone()) {
                        checks.push((cid.clone(), Verify { copy_of: Some(b.id.clone()), ..orig }));
                    }
                    if let Some(rs) = report.solids.as_mut() {
                        rs.push((cid.clone(), *entity));
                    }
                    copies.push(cid);
                }
                for (k, cid) in copies.iter().enumerate() {
                    if still(&list[k]) {
                        if k > 0 {
                            made += 1;
                        }
                        continue;
                    }
                    match so::transform(&doc, cid, &list[k], so::TOL) {
                        Ok(d) => {
                            doc = d;
                            if k > 0 {
                                made += 1;
                            }
                        }
                        Err(_) => {
                            missed += 1;
                            let gone: HashSet<String> = so::solid(&doc, cid).map(|x| x.faces.iter().cloned().collect()).unwrap_or_default();
                            doc.items.retain(|i| !gone.contains(&i.id));
                            let rest: Vec<SolidRec> = so::solids(&doc).iter().filter(|x| x.id != *cid).cloned().collect();
                            doc = so::with_solids(&doc, rest);
                            checks.retain(|x| x.0 != *cid);
                            if let Some(rs) = report.solids.as_mut() {
                                rs.retain(|x| x.0 != *cid);
                            }
                        }
                    }
                }
            }
            report.placed = Some(made);
            report.unplaced = Some(missed);
        }
    }
    report.checks = checks;
    // a shell of several faces in a shell-based surface model comes back as one stitched sheet
    let in_solids: HashSet<String> = so::solids(&doc).iter().flat_map(|b| b.faces.iter().cloned()).collect();
    struct Sheet {
        name: String,
        faces: Vec<String>,
        closed: bool,
    }
    let mut sheets: Vec<Sheet> = Vec::new();
    for id in &ids {
        let Some(e) = rd.get_id(*id) else { continue };
        if e.ty != "SHELL_BASED_SURFACE_MODEL" {
            continue;
        }
        let Some(l) = e.p(1).list() else { continue };
        for r in l {
            let o = rd.get(r);
            let mut sh = o.clone();
            if let Some(oo) = &o {
                if oo.ty == "ORIENTED_OPEN_SHELL" || oo.ty == "ORIENTED_CLOSED_SHELL" {
                    sh = rd.get(oo.p(2));
                }
            }
            let Some(sh) = sh else { continue };
            if sh.ty != "OPEN_SHELL" && sh.ty != "CLOSED_SHELL" {
                continue;
            }
            let faces: Vec<String> = sh
                .p(1)
                .list()
                .unwrap_or(&[])
                .iter()
                .filter_map(|f| f.as_ref().and_then(|x| face_item.get(&x).cloned()))
                .filter(|f| !in_solids.contains(f))
                .collect();
            if faces.len() < 2 {
                continue;
            }
            sheets.push(Sheet { name: at(&sh.params, 0).str().unwrap_or("").to_string(), faces, closed: sh.ty == "CLOSED_SHELL" });
        }
    }
    if !sheets.is_empty() {
        let mut n = 0;
        let used: HashSet<String> = doc.items.iter().map(|i| i.id.clone()).chain(so::solids(&doc).iter().map(|b| b.id.clone())).collect();
        let list: Vec<serde_json::Value> = sheets
            .iter()
            .map(|x| {
                loop {
                    n += 1;
                    if !used.contains(&format!("h{n}")) {
                        break;
                    }
                }
                serde_json::json!({ "id": format!("h{n}"), "name": if x.name.is_empty() { format!("Sheet {n}") } else { x.name.clone() }, "faces": x.faces, "closed": x.closed })
            })
            .collect();
        let clean = so::clean_shells(&serde_json::Value::Array(list), &doc.items, so::solids(&doc));
        if !clean.is_empty() {
            doc.shells = Some(clean);
        }
    }
    let _ = (item_for, CHECK_REL, is_too_many, add, cross, len, mul, norm, sub);
    Ok((doc, report))
}

// ------------------------------------------------------------------------------------------------ placementsOf

type M16 = [f64; 16];

const I4: M16 = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];

fn mm(a: &M16, b: &M16) -> M16 {
    let mut r = [0.0; 16];
    for i in 0..4 {
        for j in 0..4 {
            for k in 0..4 {
                r[i * 4 + j] += a[i * 4 + k] * b[k * 4 + j];
            }
        }
    }
    r
}
fn m4(f: &crate::nurbs_step_read::Frame) -> M16 {
    [f.x[0], f.y[0], f.z[0], f.o[0], f.x[1], f.y[1], f.z[1], f.o[1], f.x[2], f.y[2], f.z[2], f.o[2], 0.0, 0.0, 0.0, 1.0]
}
fn inv(m: &M16) -> M16 {
    let r = [[m[0], m[4], m[8]], [m[1], m[5], m[9]], [m[2], m[6], m[10]]];
    let t = [m[3], m[7], m[11]];
    [
        r[0][0],
        r[0][1],
        r[0][2],
        -dot(r[0], t),
        r[1][0],
        r[1][1],
        r[1][2],
        -dot(r[1], t),
        r[2][0],
        r[2][1],
        r[2][2],
        -dot(r[2], t),
        0.0,
        0.0,
        0.0,
        1.0,
    ]
}

fn is_rep(t: &str) -> bool {
    t == "SHAPE_REPRESENTATION" || t.ends_with("_SHAPE_REPRESENTATION") || t == "SHAPE_REPRESENTATION_WITH_PARAMETERS"
}

struct Placer<'a> {
    rd: &'a Rd,
    reps: Vec<(i64, Vec<i64>)>,
    rep_idx: HashMap<i64, usize>,
    grp: HashMap<i64, i64>,
    children: HashMap<i64, Vec<(i64, Option<M16>)>>,
    out: HashMap<i64, Vec<M16>>,
    seen: HashSet<String>,
    count: usize,
}

impl Placer<'_> {
    fn find(&mut self, mut x: i64) -> i64 {
        let mut guard = 0;
        while self.grp.get(&x).is_some_and(|g| *g != x) && guard < 1_000_000 {
            let g = self.grp[&x];
            let gg = self.grp.get(&g).copied().unwrap_or(g);
            self.grp.insert(x, gg);
            x = gg;
            guard += 1;
        }
        x
    }
    /// A transformation operator with a scale of 1 (a rigid motion or a mirror), or `None`.
    fn operator(&self, e: &Ent) -> Option<M16> {
        let rd = self.rd;
        let own = e.ty == "CARTESIAN_TRANSFORMATION_OPERATOR_3D";
        let p3 = e.part("CARTESIAN_TRANSFORMATION_OPERATOR_3D");
        let q = e.part("CARTESIAN_TRANSFORMATION_OPERATOR");
        let pick = |own_i: usize, q_i: usize, p_i: Option<usize>| -> &Pv {
            if own {
                e.p(own_i)
            } else if let Some(pi) = p_i {
                p3.map_or(&p::NULL, |x| at(x, pi))
            } else {
                q.map_or(&p::NULL, |x| at(x, q_i))
            }
        };
        let a1 = pick(3, 0, None);
        let a2 = pick(4, 1, None);
        let og = pick(5, 2, None);
        let sc = pick(6, 3, None);
        let a3 = pick(7, 0, Some(0));
        let dir = |r: &Pv| -> Option<P3> {
            let d = rd.get(r)?;
            let cc = d.params.get(1)?.list()?;
            (cc.len() >= 3).then(|| norm([at(cc, 0).num(), at(cc, 1).num(), at(cc, 2).num()]))
        };
        let o = rd.get(og)?;
        let oc = o.params.get(1)?.list()?;
        if !matches!(sc, Pv::Null) && (sc.num() - 1.0).abs() > 1e-12 {
            return None;
        }
        let z = dir(a3).unwrap_or([0.0, 0.0, 1.0]);
        let mut x = dir(a1).unwrap_or(if z[0].abs() < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] });
        x = norm(sub(x, mul(z, dot(x, z))));
        let mut y = cross(z, x);
        if let Some(y0) = dir(a2) {
            if dot(y0, y) < 0.0 {
                y = mul(y, -1.0);
            }
        }
        let zz = match at(oc, 2) {
            Pv::Null => 0.0,
            v => v.num(),
        };
        Some(m4(&crate::nurbs_step_read::Frame { x, y, z, o: [at(oc, 0).num() * rd.unit, at(oc, 1).num() * rd.unit, zz * rd.unit] }))
    }
    fn put(&mut self, solid: i64, t: &M16) {
        let k = format!("{}:{}", solid, t.iter().map(|v| js::to_fixed(*v, 7)).collect::<Vec<_>>().join(","));
        if !self.seen.insert(k) {
            return;
        }
        self.out.entry(solid).or_default().push(*t);
        self.count += 1;
    }
    fn visit(&mut self, g: i64, t: Option<M16>, depth: usize) {
        if depth > 32 || self.count > 100000 {
            return;
        }
        let reps: Vec<(i64, Vec<i64>)> = self.reps.clone();
        for (rid, items) in &reps {
            if self.find(*rid) != g {
                continue;
            }
            for it in items {
                let Some(e) = self.rd.get_id(*it) else { continue };
                if e.ty == "MANIFOLD_SOLID_BREP" || e.ty == "BREP_WITH_VOIDS" {
                    match &t {
                        Some(t) => self.put(*it, t),
                        None => {
                            self.out.entry(*it).or_default();
                        }
                    }
                } else if e.ty == "MAPPED_ITEM" {
                    let Some(map) = self.rd.get(e.p(1)) else { continue };
                    if map.ty != "REPRESENTATION_MAP" {
                        continue;
                    }
                    let org = self.rd.frame_of(map.p(0));
                    let tg = self.rd.get(e.p(2));
                    let Some(sub2) = map.p(1).as_ref() else { continue };
                    if !self.rep_idx.contains_key(&sub2) {
                        continue;
                    }
                    let tgt = self.rd.frame_of(e.p(2));
                    let tm: Option<M16> = if let (Some(o), Some(tf)) = (&org, &tgt) {
                        Some(mm(&m4(tf), &inv(&m4(o))))
                    } else if let (Some(tgv), Some(o)) = (&tg, &org) {
                        let ty = if tgv.ty.is_empty() {
                            tgv.parts.as_ref().map_or(String::new(), |ps| ps.iter().map(|x| x.ty.clone()).collect::<Vec<_>>().join(" "))
                        } else {
                            tgv.ty.clone()
                        };
                        if ty.contains("CARTESIAN_TRANSFORMATION_OPERATOR") {
                            self.operator(tgv).map(|op| mm(&op, &inv(&m4(o))))
                        } else {
                            Some(I4)
                        }
                    } else {
                        Some(I4)
                    };
                    let gs = self.find(sub2);
                    let nt = match (&t, &tm) {
                        (Some(a), Some(b)) => Some(mm(a, b)),
                        _ => None,
                    };
                    self.visit(gs, nt, depth + 1);
                }
            }
        }
        let kids = self.children.get(&g).cloned().unwrap_or_default();
        for (cc, tc) in kids {
            let nt = match (&t, &tc) {
                (Some(a), Some(b)) => Some(mm(a, b)),
                _ => None,
            };
            self.visit(cc, nt, depth + 1);
        }
    }
}

/// `placementsOf(E, ...)`: where a STEP file's assembly structure puts each solid: solid entity id -> the 16 numbers row by row, mm,
/// each place once. A solid no placed representation names is not in the map. Rigid motions and mirrors only.
pub fn placements_of(rd: &Rd) -> HashMap<i64, Vec<[f64; 16]>> {
    let mut pl = Placer {
        rd,
        reps: Vec::new(),
        rep_idx: HashMap::new(),
        grp: HashMap::new(),
        children: HashMap::new(),
        out: HashMap::new(),
        seen: HashSet::new(),
        count: 0,
    };
    let mut plain: Vec<(Option<i64>, Option<i64>)> = Vec::new();
    struct Trans {
        r1: Option<i64>,
        r2: Option<i64>,
        op: Pv,
    }
    let mut trans: Vec<Trans> = Vec::new();
    let ref_list = |x: &Pv| -> Option<Vec<i64>> { x.list().map(|l| l.iter().filter_map(|y| y.as_ref()).collect()) };
    let set_rep = |pl: &mut Placer, id: i64, list: Vec<i64>| match pl.rep_idx.get(&id) {
        Some(i) => pl.reps[*i].1 = list,
        None => {
            pl.rep_idx.insert(id, pl.reps.len());
            pl.reps.push((id, list));
        }
    };
    for id in &rd.order {
        let Some(e) = rd.e.get(id) else { continue };
        if e.parts.is_some() {
            let rr = e.part("REPRESENTATION_RELATIONSHIP");
            let rt = e.part("REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION");
            if let (Some(rr), Some(rt)) = (rr, rt) {
                trans.push(Trans { r1: at(rr, 2).as_ref(), r2: at(rr, 3).as_ref(), op: at(rt, 0).clone() });
            } else if let Some(rr) = rr {
                plain.push((at(rr, 2).as_ref(), at(rr, 3).as_ref()));
            } else if e.parts.as_ref().is_some_and(|ps| ps.iter().any(|x| is_rep(&x.ty))) {
                if let Some(r) = e.part("REPRESENTATION") {
                    if let Some(l) = ref_list(at(r, 1)) {
                        set_rep(&mut pl, *id, l);
                    }
                }
            }
        } else if is_rep(&e.ty) {
            if let Some(l) = ref_list(e.p(1)) {
                set_rep(&mut pl, *id, l);
            }
        } else if e.ty == "SHAPE_REPRESENTATION_RELATIONSHIP" || e.ty == "REPRESENTATION_RELATIONSHIP" {
            plain.push((e.p(2).as_ref(), e.p(3).as_ref()));
        }
    }
    for (k, _) in pl.reps.clone() {
        pl.grp.insert(k, k);
    }
    for (a, b) in &plain {
        if let (Some(a), Some(b)) = (a, b) {
            if pl.rep_idx.contains_key(a) && pl.rep_idx.contains_key(b) {
                let fb = pl.find(*b);
                let fa = pl.find(*a);
                pl.grp.insert(fa, fb);
            }
        }
    }
    let mut is_child: HashSet<i64> = HashSet::new();
    for t in &trans {
        let (Some(r1), Some(r2)) = (t.r1, t.r2) else { continue };
        if !pl.rep_idx.contains_key(&r1) || !pl.rep_idx.contains_key(&r2) {
            continue;
        }
        let idt = rd.get(&t.op);
        let tm: Option<M16> = match &idt {
            Some(i) if i.ty == "ITEM_DEFINED_TRANSFORMATION" => {
                let a1 = rd.frame_of(i.p(2));
                let a2 = rd.frame_of(i.p(3));
                Some(match (a1, a2) {
                    (Some(a1), Some(a2)) => mm(&m4(&a2), &inv(&m4(&a1))),
                    _ => I4,
                })
            }
            Some(i) => pl.operator(i),
            None => None,
        };
        let pp = pl.find(r2);
        let cc = pl.find(r1);
        pl.children.entry(pp).or_default().push((cc, tm));
        is_child.insert(cc);
    }
    let mut groups: Vec<i64> = Vec::new();
    for (k, _) in pl.reps.clone() {
        let g = pl.find(k);
        if !groups.contains(&g) {
            groups.push(g);
        }
    }
    for g in groups {
        if !is_child.contains(&g) {
            pl.visit(g, Some(I4), 0);
        }
    }
    pl.out
}
