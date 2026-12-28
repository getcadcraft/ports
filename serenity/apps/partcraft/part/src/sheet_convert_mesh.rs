//! sheet-mesh.js — `FEATURES.sheetconvert` and `convertSolid` (0.12 ORS4.4, 0.15 MW.628 and MW.896, 0.17 ORS4.30): read a thin
//! solid as sheet metal (its flat walls, its bends, its collars and tongues) and, when asked, give its bends a new inside radius
//! in the solid itself (the rebend jobs of `bends` and `bendR`, `sheet_rebend.rs`).
//!
//! The walk starts on the picked face, crosses every straight edge into the next wall of the same thickness (a flat wall at an
//! angle, or a cylinder of one bend with its twin and the wall beyond it), and writes the panels and bends of the sheet state. A
//! round shell (the picked face is a tube or a cone) is one rolled piece: `convert_round` (sheet-flatcut.js).

use crate::i18n::{F, t};
use crate::js;
use crate::jv;
use crate::kernel::{Ctx, FR, Out};
use crate::lineage;
use crate::meshfaces::FaceRec;
use crate::sheet_mesh::{
    Edit, allowance, area_of_loop, edit, find_edge, flat_of, lin_of, near_loops, need_body, new_state, panel_flat, panel_local, seg_count,
};
use crate::sheet_rebend::{
    BendD, RebendNames, apply_tools, frame_of, max_radius, reach_of, rebend_tools, refusal, round_names, say_refusal, wall_reach,
    zone_is_clean,
};
use crate::sheet_rip_mesh::SolidFaces;
use crate::sketch;
use crate::spline::P2;
use crate::vec::{self as v, V3};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

const DEG: f64 = core::f64::consts::PI / 180.0;
/// `RMIN`: the smallest inside radius a bend may have, in thicknesses (2 %).
const RMIN: f64 = 0.02;

fn v3(x: Option<&Value>) -> V3 {
    let a = jv::arr(x);
    let g = |i: usize| jv::as_num(a.get(i)).unwrap_or(f64::NAN);
    [g(0), g(1), g(2)]
}

fn pt3(p: V3) -> Value {
    jv::pt3(p)
}

fn fx(x: f64, d: usize) -> F {
    F::N(js::fixed_num(x, d))
}

/// brep.js `findFace(faces, ref)`: the face of that name (or one it took in) whose line fits best, nearest the reference's point.
pub fn find_face(faces: &[FaceRec], r: &Value) -> Option<usize> {
    let name = r.get("name");
    let at = r.get("at").filter(|a| jv::truthy(Some(a))).map(|a| v3(Some(a)));
    let want_line = r.get("line").and_then(Value::as_str);
    let mut best = None;
    let mut bd = f64::INFINITY;
    let mut bs = 0.0f64;
    for (i, f) in faces.iter().enumerate() {
        let same = match (&f.name, name) {
            (Some(n), Some(Value::String(s))) => n == s,
            (None, None | Some(Value::Null)) => true,
            _ => false,
        };
        let was = match (name, &f.was) {
            (Some(Value::String(s)), Some(w)) => w.iter().any(|x| x == s),
            _ => false,
        };
        if !same && !was {
            continue;
        }
        let s = lineage::line_score(want_line, f.line.as_deref());
        let d = match at {
            Some(a) => v::len(v::sub(f.at, a)),
            None if same => 0.0,
            None => 1.0,
        };
        if s != 0.0 && (s > bs || (s == bs && d < bd)) {
            bs = s;
            bd = d;
            best = Some(i);
        }
    }
    best
}

/// What a rebuild of one bend needs (`probe.bends[]`): the corner of the two faces, the walls, the extent along the axis.
#[derive(Clone, Debug)]
pub struct ProbeNames {
    pub f: Option<String>,
    pub h: Option<String>,
    pub g: Option<String>,
    pub gp: Option<String>,
    pub fp: Option<String>,
    pub hp: Option<String>,
}

/// One bend of the probe.
#[derive(Clone, Debug)]
pub struct ProbeBend {
    pub id: String,
    pub names: ProbeNames,
    pub d: BendD,
    pub r0: f64,
    pub ext: [f64; 2],
    pub vf: Vec<V3>,
    pub vh: Vec<V3>,
    pub tongue: bool,
    pub cap_lo: Option<String>,
    pub cap_hi: Option<String>,
}

/// `probe`: the bends and the faces of collars that a read of the solid found.
#[derive(Default, Debug)]
pub struct Probe {
    pub bends: Vec<ProbeBend>,
    pub collars: Vec<String>,
}

type Segs = Vec<[V3; 2]>;

struct Line {
    c: V3,
    e: V3,
    pts: Vec<V3>,
}

/// The walk over one solid (the closure state of the JS `convertSolid`).
struct Walk<'a> {
    b: &'a crate::kernel::BodyFaces,
    sf: SolidFaces<'a>,
    f: &'a Value,
    th: f64,
    tol_c: f64,
    adj: Vec<Vec<(usize, Segs)>>,
    ed: Edit,
    warnings: Vec<String>,
    used_round: HashSet<usize>,
    collars: usize,
    holes: Vec<f64>,
    partner_cache: HashMap<usize, Vec<(f64, usize)>>,
    resolution: f64,
}

impl<'a> Walk<'a> {
    fn faces(&self) -> &[FaceRec] {
        &self.b.named.faces
    }
    fn tris(&self, fi: usize) -> &[usize] {
        self.sf.tris_of.get(fi).map_or(&[], Vec::as_slice)
    }
    fn idx(&self, q: usize, k: usize) -> u32 {
        self.b.mesh.indices.get(q * 3 + k).copied().unwrap_or(0)
    }
    fn partners(&mut self, fi: usize) -> Vec<(f64, usize)> {
        if let Some(c) = self.partner_cache.get(&fi) {
            return c.clone();
        }
        let r = self.sf.partners_ids(fi);
        self.partner_cache.insert(fi, r.clone());
        r
    }
    fn same(&self, x: f64) -> bool {
        (x - self.th).abs() <= 2e-4 * js::max(1.0, self.th)
    }
    fn is_sheet(&mut self, fi: usize) -> bool {
        let plane = self.faces().get(fi).is_some_and(|g| g.ty == "plane");
        plane && self.partners(fi).iter().any(|(d, _)| self.same(*d))
    }
    fn mean(pts: &[V3]) -> V3 {
        v::mul(pts.iter().fold([0.0; 3], |s, p| v::add(s, *p)), 1.0 / js::f(pts.len()))
    }
    fn piece(&self, id: &str) -> Value {
        jv::arr(self.ed.st.get("pieces")).iter().find(|p| jv::is_str(p.get("id"), id)).cloned().unwrap_or(Value::Null)
    }

    /// `line_through(segs)`: the segments as one straight line, or none.
    fn line_through(&self, segs: &Segs) -> Option<Line> {
        let pts: Vec<V3> = segs.iter().flat_map(|s| s.iter().copied()).collect();
        let c = *pts.first()?;
        let mut far = *pts.get(1)?;
        for p in &pts {
            if v::len(v::sub(*p, c)) > v::len(v::sub(far, c)) {
                far = *p;
            }
        }
        let e = v::norm(v::sub(far, c));
        let tol = 2e-3 * js::max(1.0, self.th);
        let ok = pts.iter().all(|p| {
            let d = v::sub(*p, c);
            v::len(v::sub(d, v::mul(e, v::dot(d, e)))) <= tol
        });
        ok.then_some(Line { c, e, pts })
    }

    /// `loopsOf(fi, pc)`: the outline of a face as loops in a panel's own coordinates.
    fn loops_of(&self, fi: usize, pc: &Value) -> Vec<Vec<P2>> {
        let mut next: Vec<(u32, Vec<u32>)> = Vec::new();
        let mut at: HashMap<u32, usize> = HashMap::new();
        let mut seen: HashSet<(u32, u32)> = HashSet::new();
        for &q in self.tris(fi) {
            for k in 0..3 {
                seen.insert((self.idx(q, k), self.idx(q, (k + 1) % 3)));
            }
        }
        for &q in self.tris(fi) {
            for k in 0..3 {
                let (a, b) = (self.idx(q, k), self.idx(q, (k + 1) % 3));
                if !seen.contains(&(b, a)) {
                    let i = *at.entry(a).or_insert_with(|| {
                        next.push((a, Vec::new()));
                        next.len() - 1
                    });
                    if let Some(e) = next.get_mut(i) {
                        e.1.push(b);
                    }
                }
            }
        }
        let mut loops = Vec::new();
        let starts: Vec<u32> = next.iter().map(|e| e.0).collect();
        for start in starts {
            while at.get(&start).and_then(|i| next.get(*i)).is_some_and(|e| !e.1.is_empty()) {
                let mut lp: Vec<P2> = Vec::new();
                let mut cur = start;
                for _ in 0..100_000 {
                    let Some(to) = at.get(&cur).and_then(|i| next.get_mut(*i)).and_then(|e| e.1.pop()) else { break };
                    let l = panel_local(pc, self.sf.pt(cur));
                    lp.push([l[0], l[1]]);
                    cur = to;
                    if cur == start {
                        break;
                    }
                }
                if lp.len() >= 3 {
                    loops.push(lp);
                }
            }
        }
        loops
    }

    fn coaxial(&self, h: &FaceRec, g: &FaceRec) -> bool {
        let (Some(ha), Some(ga)) = (h.axis, g.axis) else { return false };
        let gd = v::norm(ga.d);
        (v::dot(v::norm(ha.d), gd).abs() - 1.0).abs() < 1e-6 && {
            let d = v::sub(ha.o, ga.o);
            v::len(v::sub(d, v::mul(gd, v::dot(d, gd)))) < self.tol_c
        }
    }

    /// MW.628: the round edge of a face (a hole's edge) that is the foot of a collar: a toroidal bend and a cylindrical wall of one
    /// thickness. The bend and its wall are kept as an arc bend and leg; the hole comes out smaller in the flat.
    fn collar(&mut self, gi: usize, segs: &Segs, pf_id: &str, probe: &mut Option<&mut Probe>) -> FR<bool> {
        let th = self.th;
        let tol_c = self.tol_c;
        let pf = self.piece(pf_id);
        let nf = v::mul(v3(pf.get("nB")), -1.0);
        let b: &'a crate::kernel::BodyFaces = self.b;
        let faces = &b.named.faces;
        let Some(g) = faces.get(gi) else { return Ok(false) };
        let torus = g.ty == "torus";
        if !["torus", "cylinder", "cone"].contains(&g.ty.as_str()) || g.axis.is_none() || self.used_round.contains(&gi) {
            return Ok(false);
        }
        let Some(gax) = g.axis else { return Ok(false) };
        let ax = v::norm(gax.d);
        let surf_n = |h: &FaceRec, k: &str| h.surf.as_ref().map_or(f64::NAN, |s| jv::n(s, k));
        let gr = if torus { surf_n(g, "r") } else { g.r.unwrap_or(f64::NAN) };
        let big_gr = if torus { surf_n(g, "R") } else { 0.0 };
        let hr = |h: &FaceRec| if h.ty == "torus" { surf_n(h, "r") } else { h.r.unwrap_or(f64::NAN) };
        let hbig = |h: &FaceRec| surf_n(h, "R");
        if (v::dot(ax, nf).abs() - 1.0).abs() > 1e-4 {
            return Ok(false);
        }
        let pts: Vec<V3> = segs.iter().flat_map(|s| s.iter().copied()).collect();
        let Some(p0) = pts.first() else { return Ok(false) };
        let o = v::add(gax.o, v::mul(ax, v::dot(v::sub(*p0, gax.o), ax)));
        let radial = |p: V3| v::sub(v::sub(p, o), v::mul(ax, v::dot(v::sub(p, o), ax)));
        let rho: Vec<f64> = pts.iter().map(|p| v::len(radial(*p))).collect();
        let r0 = rho.iter().fold(0.0, |a, b| a + b) / js::f(rho.len());
        if !(r0 > tol_c) || rho.iter().any(|x| (x - r0).abs() > 3.0 * tol_c) || pts.iter().any(|p| v::dot(v::sub(*p, o), ax).abs() > tol_c)
        {
            return Ok(false);
        }
        let mut around = 0.0;
        for [a, b] in segs {
            let (ra, rb) = (radial(*a), radial(*b));
            around += js::atan2(v::dot(v::cross(ra, rb), ax), v::dot(ra, rb)).abs();
        }
        if (around - 2.0 * core::f64::consts::PI).abs() > 1e-2 {
            return Ok(false);
        }
        let pf_o = v3(pf.get("o"));
        let hs = |fj: usize| {
            let h: Vec<f64> = self.sf.verts_of(fj).iter().map(|p| v::dot(v::sub(*p, pf_o), nf)).collect();
            [js::min_of(h.clone()), js::max_of(h)]
        };
        let near = |x: f64, y: f64| (x - y).abs() <= 3.0 * tol_c;
        if !torus {
            let [lo, hi] = hs(gi);
            if hi <= tol_c && lo >= -th - tol_c {
                return Ok(false);
            }
            if g.ty == "cone" {
                return Err(t("sheet.convert.err.collar_square", &[]));
            }
            let twin = faces.iter().any(|h| {
                h.ty == "cylinder"
                    && self.coaxial(h, g)
                    && (near(h.r.unwrap_or(f64::NAN), gr - th) || near(h.r.unwrap_or(f64::NAN), gr + th))
            });
            if twin {
                return Err(t("sheet.convert.err.collar_sharp", &[]));
            }
            return Ok(false);
        }
        let hc = v::dot(v::sub(gax.o, pf_o), nf);
        let concave = hc > 0.0;
        if !near(hc.abs(), gr) || !near(big_gr, r0) {
            return Ok(false);
        }
        let r_in = if concave { gr } else { gr - th };
        if r_in < -tol_c {
            return Ok(false);
        }
        let twin_r = if concave { gr + th } else { gr - th };
        let tori: Vec<&FaceRec> = faces
            .iter()
            .enumerate()
            .filter(|(k, h)| *k != gi && h.ty == "torus" && self.coaxial(h, g) && (hbig(h) - big_gr).abs() <= 4.0 * th)
            .map(|(_, h)| h)
            .collect();
        if !tori.iter().any(|h| near(hr(h), twin_r) && near(hbig(h), big_gr)) {
            let Some(first) = tori.first() else { return Ok(false) };
            return Err(t("sheet.convert.err.collar_wall", &[("x", fx((hr(first) - gr).abs(), 4)), ("t", fx(th, 4))]));
        }
        let wall_r = big_gr - gr;
        let adj_g: Vec<usize> = self.adj.get(gi).map(|l| l.iter().map(|e| e.0).collect()).unwrap_or_default();
        let w = adj_g
            .iter()
            .filter_map(|k| faces.get(*k).map(|h| (*k, h)))
            .find(|(_, h)| h.ty == "cylinder" && self.coaxial(h, g) && near(h.r.unwrap_or(f64::NAN), wall_r));
        let Some((_, w)) = w else {
            if adj_g.iter().any(|k| faces.get(*k).is_some_and(|h| h.ty == "cone" && self.coaxial(h, g))) {
                return Err(t("sheet.convert.err.collar_square", &[]));
            }
            return Ok(false);
        };
        let wi = faces.iter().position(|h| core::ptr::eq(h, w)).unwrap_or(0);
        let [lo, hi] = hs(wi);
        let wr = w.r.unwrap_or(f64::NAN);
        let want = if concave { wr - th } else { wr + th };
        if !faces.iter().any(|h| h.ty == "cylinder" && self.coaxial(h, g) && near(h.r.unwrap_or(f64::NAN), want)) {
            let o2: Vec<&FaceRec> = faces
                .iter()
                .filter(|h| {
                    !core::ptr::eq(*h, w) && h.ty == "cylinder" && self.coaxial(h, g) && (h.r.unwrap_or(f64::NAN) - wr).abs() <= 4.0 * th
                })
                .collect();
            if let Some(h) = o2.first() {
                return Err(t("sheet.convert.err.collar_wall", &[("x", fx((h.r.unwrap_or(f64::NAN) - wr).abs(), 4)), ("t", fx(th, 4))]));
            }
            return Ok(false);
        }
        let l = js::max(0.0, if concave { hi - gr } else { hc - lo });
        if if concave { hi < gr - tol_c } else { lo > hc + tol_c } {
            return Ok(false);
        }
        let vv = if concave { nf } else { v::mul(nf, -1.0) };
        let c_v = if concave { o } else { v::sub(o, v::mul(nf, th)) };
        let a0 = v::norm(v3(pf.get("x")));
        let a1 = v::cross(vv, a0);
        let theta = core::f64::consts::PI / 2.0;
        let al = allowance(&self.ed.st, theta, r_in, &mut self.warnings, None);
        let r3 = js::max(r_in, RMIN * th);
        let ba = jv::n(&al, "ba");
        let flat_inner = r0 - (ba + l);
        if !(flat_inner > 1e-6) {
            return Err(t("sheet.err.arc_fit", &[("r", fx(r0, 4))]));
        }
        let fc = flat_of(&pf, o);
        let sec =
            jv::obj(vec![("arc", true.into()), ("o", pt3(c_v)), ("v", pt3(vv)), ("a0", pt3(a0)), ("R", jv::num(r0)), ("sg", (-1).into())]);
        let fm = jv::obj(vec![
            ("arc", true.into()),
            ("fc", jv::pt2(fc)),
            ("fa0", jv::pt2(lin_of(&pf, a0))),
            ("fa1", jv::pt2(lin_of(&pf, a1))),
            ("R", jv::num(r0)),
            ("sg", (-1).into()),
        ]);
        let jm = v::add(c_v, v::mul(a0, -r0));
        let a_up = matches!(pf.get("aUp"), Some(Value::Bool(b)) if *b == concave);
        let common: Vec<(&str, Value)> = vec![
            ("sec", sec),
            ("r3", jv::num(r3)),
            ("theta", jv::num(theta)),
            ("aIsV", concave.into()),
            ("ba", jv::num(ba)),
            ("s0", 0.into()),
            ("s1", jv::num(2.0 * core::f64::consts::PI)),
            ("fm", fm),
            ("nseg", jv::num(seg_count(theta, self.resolution))),
            ("nArc", jv::num(js::max(8.0, js::f(segs.len())))),
            ("up", a_up.into()),
            ("r", jv::num(r_in)),
        ];
        self.collars += 1;
        self.used_round.insert(gi);
        if let Some(p) = probe.as_mut() {
            let mut names: Vec<String> = vec![g.name.clone().unwrap_or_default(), w.name.clone().unwrap_or_default()];
            for h in faces.iter() {
                if !core::ptr::eq(h, g) && !core::ptr::eq(h, w) && self.coaxial(h, g) {
                    names.push(h.name.clone().unwrap_or_default());
                }
            }
            p.collars.extend(names);
        }
        let mut bend = vec![("k", Value::from("bend")), ("parent", pf.get("id").cloned().unwrap_or(Value::Null)), ("j", pt3(jm))];
        bend.extend(common.iter().cloned());
        bend.push(("deduction", al.get("deduction").cloned().unwrap_or(Value::Null)));
        bend.push(("from", al.get("from").cloned().unwrap_or(Value::Null)));
        bend.push(("bendName", format!("{} c{}", jv::s(self.f, "name"), self.collars).into()));
        bend.push(("fid", self.f.get("id").cloned().unwrap_or(Value::Null)));
        let bend = self.ed.add(&jv::obj(bend));
        if l > 1e-9 {
            let mut cleg = vec![("k", Value::from("cleg")), ("parent", bend.get("id").cloned().unwrap_or(Value::Null)), ("j", pt3(jm))];
            cleg.extend(common);
            cleg.push(("length", jv::num(l)));
            self.ed.add(&jv::obj(cleg));
        }
        self.holes.push(2.0 * flat_inner);
        Ok(true)
    }
}

fn loops_json(loops: &[Vec<P2>]) -> Value {
    Value::Array(loops.iter().map(|l| Value::Array(l.iter().map(|q| jv::pt2(*q)).collect())).collect())
}

fn loops_of_piece(pc: &Value) -> Vec<Vec<P2>> {
    jv::arr(pc.get("region"))
        .iter()
        .map(|l| {
            jv::arr(Some(l))
                .iter()
                .map(|p| {
                    let a = jv::arr(Some(p));
                    [jv::as_num(a.first()).unwrap_or(f64::NAN), jv::as_num(a.get(1)).unwrap_or(f64::NAN)]
                })
                .collect()
        })
        .collect()
}

fn acos_clamped(x: f64) -> f64 {
    js::acos(js::max(-1.0, js::min(1.0, x)))
}

/// `convertSolid(f, ctx, probe)`: read the solid as sheet metal. With a probe (the rebend jobs' first pass) nothing is stored
/// and `None` comes back; otherwise the result of the feature.
pub fn convert_solid(f: &Value, ctx: &mut Ctx, mut probe: Option<&mut Probe>) -> FR<Option<Out>> {
    if !jv::truthy(f.get("face")) {
        return Err(t("sheet.convert.err.pick", &[]));
    }
    let b = need_body(ctx)?;
    let sf = SolidFaces::new(&b);
    let Some(i0) = find_face(&b.named.faces, f.get("face").unwrap_or(&Value::Null)) else {
        return Err(t("sheet.convert.err.gone", &[]));
    };
    let resolution = ctx.resolution_or64();
    let faces = &b.named.faces;
    let Some(face0) = faces.get(i0) else { return Err(t("sheet.convert.err.gone", &[])) };
    if face0.ty != "plane" {
        // MW.1523: a round shell (a tube or a cone) is one rolled piece
        return convert_round_feature(f, ctx, &b, i0, probe.is_some());
    }
    let mut w = Walk {
        b: &b,
        sf,
        f,
        th: 0.0,
        tol_c: 0.0,
        adj: Vec::new(),
        ed: edit(&Value::Null, f),
        warnings: Vec::new(),
        used_round: HashSet::new(),
        collars: 0,
        holes: Vec::new(),
        partner_cache: HashMap::new(),
        resolution,
    };
    let first = w.partners(i0);
    if first.is_empty() {
        return Err(t("sheet.convert.err.no_thickness", &[]));
    }
    let mut th = js::min_of(first.iter().map(|x| x.0));
    th = if (th - js::round(th * 1e6) / 1e6).abs() < 1e-7 { js::round(th * 1e6) / 1e6 } else { th };
    w.th = th;
    w.tol_c = 2e-3 * js::max(1.0, th);
    // which faces touch which, from the mesh
    let ni = b.mesh.indices.len() / 3;
    let mut edge_order: Vec<(u32, u32, Vec<usize>)> = Vec::new();
    let mut edge_at: HashMap<(u32, u32), usize> = HashMap::new();
    for q in 0..ni {
        for k in 0..3 {
            let (a, c) = (w.idx(q, k), w.idx(q, (k + 1) % 3));
            let key = if a < c { (a, c) } else { (c, a) };
            let i = *edge_at.entry(key).or_insert_with(|| {
                edge_order.push((a, c, Vec::new()));
                edge_order.len() - 1
            });
            if let Some(e) = edge_order.get_mut(i) {
                e.2.push(q);
            }
        }
    }
    w.adj = vec![Vec::new(); faces.len()];
    let tri_face = &b.named.tri_face;
    for (a, c, tris) in &edge_order {
        let [t0, t1] = tris.as_slice() else { continue };
        let x = tri_face.get(*t0).copied().unwrap_or(-1);
        let y = tri_face.get(*t1).copied().unwrap_or(-1);
        if x < 0 || y < 0 || x == y {
            continue;
        }
        let (xu, yu) = (usize::try_from(x).unwrap_or(0), usize::try_from(y).unwrap_or(0));
        let seg = [w.sf.pt(*a), w.sf.pt(*c)];
        for (m, n) in [(xu, yu), (yu, xu)] {
            let Some(list) = w.adj.get_mut(m) else { continue };
            match list.iter_mut().find(|e| e.0 == n) {
                Some(e) => e.1.push(seg),
                None => list.push((n, vec![seg])),
            }
        }
    }
    let sheet = jv::obj(vec![
        ("t", jv::num(th)),
        ("r", f.get("r").cloned().unwrap_or(Value::Null)),
        ("k", f.get("k").cloned().unwrap_or(Value::Null)),
        ("table", f.get("table").filter(|x| jv::truthy(Some(x))).cloned().unwrap_or(Value::Null)),
    ]);
    w.ed = edit(&new_state(f, "converted", &sheet), f);
    jv::set(&mut w.ed.st, "t", jv::num(th));
    let n0 = w.sf.normal_of(i0);
    let frame = v::frame_for(n0, face0.o.unwrap_or([f64::NAN; 3]));
    let flat0 = jv::obj(vec![("fo", jv::pt2([0.0, 0.0])), ("fx", jv::pt2([1.0, 0.0])), ("fy", jv::pt2([0.0, 1.0]))]);
    let root = w.ed.add(&jv::obj(vec![
        ("k", "panel".into()),
        ("parent", Value::Null),
        ("o", pt3(frame.o)),
        ("x", pt3(frame.x)),
        ("y", pt3(frame.y)),
        ("nB", pt3(v::mul(frame.n, -1.0))),
        ("region", Value::Array(vec![])),
        ("flat", flat0),
        ("aUp", true.into()),
        ("clips", Value::Array(vec![])),
    ]));
    let root_id = js::str_of(root.get("id"));
    let region = w.loops_of(i0, &root);
    w.ed.amend(&root_id, "region", loops_json(&region));
    if region.is_empty() {
        return Err(t("sheet.convert.err.no_thickness", &[]));
    }
    let spans: Vec<P2> = region.iter().flatten().copied().collect();
    let ext = |k: usize| js::max_of(spans.iter().map(|p| p[k])) - js::min_of(spans.iter().map(|p| p[k]));
    let wide = js::min(ext(0), ext(1));
    if th > wide / 2.0 + 1e-9 {
        return Err(t("sheet.convert.err.thick", &[("t", fx(th, 4))]));
    }
    let mut done: HashMap<usize, String> = HashMap::new();
    done.insert(i0, root_id);
    let mut queue: std::collections::VecDeque<usize> = std::collections::VecDeque::from([i0]);
    let mut sharp = 0usize;
    let mut count = 0usize;
    let mut radii: Vec<f64> = Vec::new();
    let mut from: HashMap<usize, usize> = HashMap::new();
    let mut tongue_legs: Vec<(String, String, String)> = Vec::new();
    while let Some(fi) = queue.pop_front() {
        let Some(pf_id) = done.get(&fi).cloned() else { continue };
        let pf = w.piece(&pf_id);
        let nf = v::mul(v3(pf.get("nB")), -1.0);
        let nbrs: Vec<(usize, Segs)> = w.adj.get(fi).cloned().unwrap_or_default();
        for (gi, segs) in nbrs {
            let Some(g) = faces.get(gi) else { continue };
            let Some(line) = w.line_through(&segs) else {
                w.collar(gi, &segs, &pf_id, &mut probe)?;
                continue;
            };
            let (c, e) = (line.c, line.e);
            // u: in the plane of the panel, square to the edge, pointing off the panel
            let mut u = v::norm(v::cross(e, nf));
            let near_corner = |q: usize, k: usize| {
                let p = w.sf.pt(w.idx(q, k));
                line.pts.iter().any(|x| v::len(v::sub(*x, p)) < 1e-4)
            };
            let in_pts: Vec<V3> =
                w.tris(fi).iter().filter(|q| (0..3).filter(|k| near_corner(**q, *k)).count() == 2).flat_map(|q| w.sf.corners(*q)).collect();
            let in_face = Walk::mean(&in_pts);
            if v::dot(v::sub(in_face, c), u) > 0.0 {
                u = v::mul(u, -1.0);
            }
            let mut hi: Option<usize> = None;
            let mut theta = 0.0;
            let mut a_inner;
            let mut r_in = jv::as_num(f.get("r")).unwrap_or(f64::NAN);
            let mut start_a = c;
            let mut h_c = c;
            let mut g3: Option<usize> = None;
            let gax = g.axis;
            if g.ty == "cylinder" && gax.is_some_and(|a| v::dot(v::norm(a.d), e).abs() > 0.9999) && !w.used_round.contains(&gi) {
                let Some(ga) = gax else { continue };
                let gd = v::norm(ga.d);
                let axis_at = |q: V3| v::add(ga.o, v::mul(gd, v::dot(v::sub(q, ga.o), gd)));
                let mut sense = 0.0;
                for &q in w.tris(gi) {
                    let [a, bb, d] = w.sf.corners(q);
                    let cr = v::cross(v::sub(bb, a), v::sub(d, a));
                    let m = Walk::mean(&[a, bb, d]);
                    sense += v::dot(cr, v::sub(m, axis_at(m)));
                }
                a_inner = sense < 0.0;
                let gr = g.r.unwrap_or(f64::NAN);
                r_in = if a_inner { gr } else { gr - th };
                let twin = faces.iter().enumerate().any(|(k2, h2)| {
                    k2 != gi
                        && h2.ty == "cylinder"
                        && h2.axis.is_some_and(|a2| {
                            (v::dot(v::norm(a2.d), gd).abs() - 1.0).abs() < 1e-6
                                && v::len(v::sub(a2.o, axis_at(a2.o))) < 2e-3
                                && ((h2.r.unwrap_or(f64::NAN) - gr).abs() - th).abs() < 2e-3
                        })
                });
                // the axis is square to the face it leaves: a bend, not a rounded edge of the outline
                if !twin || !(r_in > -1e-6) || (v::dot(v::sub(c, axis_at(c)), nf).abs() - gr).abs() > 1e-3 * js::max(1.0, gr) {
                    continue;
                }
                r_in = js::max(0.0, js::round(r_in * 1e6) / 1e6);
                let nb: Vec<(usize, Segs)> = w.adj.get(gi).cloned().unwrap_or_default();
                for (h2, s2) in nb {
                    if h2 == fi || !w.is_sheet(h2) {
                        continue;
                    }
                    if let Some(l2) = w.line_through(&s2)
                        && v::dot(l2.e, e).abs() > 0.9999
                    {
                        hi = Some(h2);
                        h_c = l2.c;
                        break;
                    }
                }
                let Some(hh) = hi else { continue };
                theta = acos_clamped(v::dot(nf, w.sf.normal_of(hh)));
                g3 = Some(gi);
            } else if g.ty == "plane" && w.is_sheet(gi) {
                a_inner = false;
                let angle = acos_clamped(v::dot(nf, w.sf.normal_of(gi)));
                if angle < 0.5 * DEG || angle > 179.0 * DEG {
                    continue;
                }
                hi = Some(gi);
                theta = angle;
            } else {
                continue;
            }
            let Some(hi) = hi else { continue };
            if done.contains_key(&hi) {
                if from.get(&fi) != Some(&hi) && from.get(&hi) != Some(&fi) {
                    return Err(t("sheet.convert.err.loop_rip", &[]));
                }
                continue;
            }
            let n_h = w.sf.normal_of(hi);
            let h_verts = w.sf.verts_of(hi);
            // w: in the other face, square to the edge, pointing into it
            let hl = v::sub(h_c, v::mul(e, v::dot(v::sub(h_c, c), e)));
            let mut wd = v::norm(v::cross(e, n_h));
            if v::dot(v::sub(Walk::mean(&h_verts), hl), wd) < 0.0 {
                wd = v::mul(wd, -1.0);
            }
            if g3.is_none() {
                a_inner = v::dot(wd, nf) > 0.0;
            } else if let Some(g3i) = g3 {
                w.used_round.insert(g3i);
            }
            let al = allowance(&w.ed.st, theta, r_in, &mut w.warnings, None);
            let sb = if g3.is_none() { (if a_inner { r_in } else { r_in + th }) * js::tan(theta / 2.0) } else { 0.0 };
            if g3.is_none() {
                start_a = v::sub(c, v::mul(u, sb));
                sharp += 1;
            }
            let vv = if a_inner { nf } else { v::mul(nf, -1.0) };
            let on_v = if a_inner { start_a } else { v::sub(start_a, v::mul(nf, th)) };
            let fo = flat_of(&pf, start_a);
            let fs = lin_of(&pf, e);
            let fd = lin_of(&pf, u);
            let fm = jv::obj(vec![("fo", jv::pt2(fo)), ("fs", jv::pt2(fs)), ("fd", jv::pt2(fd))]);
            let along: Vec<f64> = line.pts.iter().map(|p| v::dot(v::sub(*p, c), e)).collect();
            let (s0, s1) = (js::min_of(along.clone()), js::max_of(along));
            count += 1;
            let rr = js::fixed_num(if g3.is_none() { 0.0 } else { r_in }, 3);
            if !radii.contains(&rr) {
                radii.push(rr);
            }
            let ba = jv::n(&al, "ba");
            let bend_name = format!("{} {}", jv::s(f, "name"), count);
            let bend = w.ed.add(&jv::obj(vec![
                ("k", "bend".into()),
                ("parent", pf.get("id").cloned().unwrap_or(Value::Null)),
                ("j", pt3(v::add(start_a, v::mul(e, (s0 + s1) / 2.0)))),
                ("sec", jv::obj(vec![("o", pt3(on_v)), ("e", pt3(e)), ("u", pt3(u)), ("v", pt3(vv))])),
                ("r3", jv::num(if g3.is_none() { 0.0 } else { r_in })),
                ("r", jv::num(r_in)),
                ("theta", jv::num(theta)),
                ("aIsV", a_inner.into()),
                ("ba", jv::num(ba)),
                ("deduction", al.get("deduction").cloned().unwrap_or(Value::Null)),
                ("from", al.get("from").cloned().unwrap_or(Value::Null)),
                ("s0", jv::num(s0)),
                ("s1", jv::num(s1)),
                ("fm", fm),
                ("nseg", jv::num(seg_count(theta, resolution))),
                ("up", a_inner.into()),
                ("bendName", bend_name.into()),
                ("fid", f.get("id").cloned().unwrap_or(Value::Null)),
                ("virtual", g3.is_none().into()),
                ("clipOf", pf.get("id").cloned().unwrap_or(Value::Null)),
            ]));
            let bend_id = js::str_of(bend.get("id"));
            if let Some(p) = probe.as_mut() {
                // MW.896: what a rebuild of this bend needs (the corner of the two faces, the walls, the extent along the axis)
                let e_abs = v::dot(c, e);
                let dd = v::dot(v::sub(h_c, c), n_h) / v::dot(u, n_h);
                let name_of = |x: usize| faces.get(x).and_then(|h| h.name.clone());
                let fp = w.partners(fi).iter().find(|(d, _)| w.same(*d)).and_then(|h| name_of(h.1));
                let hp = w.partners(hi).iter().find(|(d, _)| w.same(*d)).and_then(|h| name_of(h.1));
                let c0 = v::add(c, v::mul(u, dd));
                let cap_at = |s: f64| -> Option<String> {
                    let mut best = None;
                    let mut bd = f64::INFINITY;
                    for (gj, h) in faces.iter().enumerate() {
                        let Some(ho) = h.o else { continue };
                        if h.ty != "plane"
                            || (v::dot(w.sf.normal_of(gj), e).abs() - 1.0).abs() > 1e-5
                            || (v::dot(ho, e) - s).abs() > 1e-4 * js::max(1.0, s.abs())
                        {
                            continue;
                        }
                        let dist = js::min_of(w.sf.verts_of(gj).iter().map(|p| v::len(v::sub(*p, c0))));
                        if dist < bd {
                            bd = dist;
                            best = h.name.clone();
                        }
                    }
                    best
                };
                let gp = g3.and_then(|g3i| {
                    let gg = faces.get(g3i)?;
                    let k = faces.iter().enumerate().position(|(k2, h2)| {
                        k2 != g3i
                            && h2.ty == "cylinder"
                            && w.coaxial(h2, gg)
                            && ((h2.r.unwrap_or(f64::NAN) - gg.r.unwrap_or(f64::NAN)).abs() - th).abs() < 2e-3
                    })?;
                    name_of(k)
                });
                let names = ProbeNames { f: name_of(fi), h: name_of(hi), g: g3.and_then(name_of), gp, fp, hp };
                let cap_lo = cap_at(e_abs + s0);
                let cap_hi = cap_at(e_abs + s1);
                p.bends.push(ProbeBend {
                    id: bend_id.clone(),
                    names,
                    d: BendD { c: c0, nf, nh: n_h, df: v::mul(u, -1.0), dh: wd, e, th, theta, a_inner },
                    r0: if g3.is_none() { 0.0 } else { r_in },
                    ext: [e_abs + s0, e_abs + s1],
                    vf: w.sf.verts_of(fi),
                    vh: h_verts.clone(),
                    tongue: false,
                    cap_lo,
                    cap_hi,
                });
            }
            if g3.is_none() {
                let pf_now = w.piece(&pf_id);
                let lc = panel_local(&pf_now, c);
                let nu = [v::dot(u, v3(pf_now.get("x"))), v::dot(u, v3(pf_now.get("y")))];
                let ne = [v::dot(e, v3(pf_now.get("x"))), v::dot(e, v3(pf_now.get("y")))];
                let at0 = ne[0] * lc[0] + ne[1] * lc[1];
                let slack = 1e-4 * js::max(1.0, th);
                let mut clips: Vec<Value> = jv::arr(pf_now.get("clips")).to_vec();
                clips.push(jv::obj(vec![
                    ("na", jv::num(nu[0])),
                    ("nb", jv::num(nu[1])),
                    ("c", jv::num(nu[0] * lc[0] + nu[1] * lc[1] - sb)),
                    ("bend", bend.get("id").cloned().unwrap_or(Value::Null)),
                    ("w", jv::num(sb)),
                    ("ta", jv::num(ne[0])),
                    ("tb", jv::num(ne[1])),
                    ("t0", jv::num(at0 + s0 - slack)),
                    ("t1", jv::num(at0 + s1 + slack)),
                ]));
                w.ed.amend(&pf_id, "clips", Value::Array(clips));
            }
            let ph_flat = jv::obj(vec![
                ("fo", jv::pt2([fo[0] + fd[0] * (ba - sb), fo[1] + fd[1] * (ba - sb)])),
                ("fx", jv::pt2(fs)),
                ("fy", jv::pt2(fd)),
            ]);
            let ph_clips = if g3.is_none() {
                Value::Array(vec![jv::obj(vec![("na", 0.into()), ("nb", (-1).into()), ("c", jv::num(-sb))])])
            } else {
                Value::Array(vec![])
            };
            let ph = w.ed.add(&jv::obj(vec![
                ("k", "panel".into()),
                ("parent", bend.get("id").cloned().unwrap_or(Value::Null)),
                ("j", bend.get("j").cloned().unwrap_or(Value::Null)),
                ("o", pt3(hl)),
                ("x", pt3(e)),
                ("y", pt3(wd)),
                ("nB", pt3(v::mul(n_h, -1.0))),
                ("region", Value::Array(vec![])),
                ("aUp", true.into()),
                ("clips", ph_clips),
                ("flat", ph_flat),
            ]));
            let ph_id = js::str_of(ph.get("id"));
            let reg = w.loops_of(hi, &ph);
            w.ed.amend(&ph_id, "region", loops_json(&reg));
            if reg.is_empty() || js::max_of(reg.iter().flatten().map(|p| p[1])) <= sb + 1e-6 {
                return Err(t("sheet.convert.err.short", &[]));
            }
            done.insert(hi, ph_id.clone());
            from.insert(hi, fi);
            queue.push_back(hi);
            tongue_legs.push((bend_id, pf_id.clone(), ph_id));
        }
    }
    if sharp > 0 {
        w.ed.note("sharp");
    }
    // MW.628: a tongue is a leg joined by one bend whose other sides all border one opening of the face it hangs from (in the flat it
    // lies back in it)
    let mut tongues = 0usize;
    for (bend_id, pf_id, ph_id) in &tongue_legs {
        let flat_loops = |pc: &Value| -> Vec<Vec<P2>> {
            loops_of_piece(pc).iter().map(|l| l.iter().map(|[a, bb]| panel_flat(pc, *a, *bb)).collect()).collect()
        };
        let (pf, ph) = (w.piece(pf_id), w.piece(ph_id));
        let all = flat_loops(&pf);
        let biggest = js::max_of(all.iter().map(|x| area_of_loop(x)));
        let open: Vec<&Vec<P2>> = all.iter().filter(|l| area_of_loop(l) < biggest - 1e-9).collect();
        let foot: Vec<P2> = flat_loops(&ph).into_iter().flatten().collect();
        let tl = 1e-3 * js::max(1.0, th);
        if open.iter().any(|l| foot.iter().all(|p| sketch::inside_loops(&[(*l).clone()], *p) || near_loops(&[(*l).clone()], *p, tl))) {
            tongues += 1;
            if let Some(p) = probe.as_mut()
                && let Some(q) = p.bends.iter_mut().find(|x| x.id == *bend_id)
            {
                q.tongue = true;
            }
        }
    }
    if probe.is_some() {
        return Ok(None);
    }
    ctx.sheetmetal.set(jv::s(f, "id"), w.ed.plain());
    let warning = crate::sheet_mesh::join_warnings(&w.warnings);
    radii.sort_by(|a, b| a.partial_cmp(b).unwrap_or(core::cmp::Ordering::Equal));
    let info = jv::obj(vec![(
        "sheet",
        jv::obj(vec![
            ("t", jv::num(th)),
            ("bends", jv::unum(count)),
            ("radii", jv::nums(&radii)),
            ("sharp", jv::unum(sharp)),
            ("tongues", jv::unum(tongues)),
            ("collars", jv::unum(w.collars)),
            ("holes", jv::nums(&w.holes.iter().map(|d| js::fixed_num(*d, 4)).collect::<Vec<_>>())),
        ]),
    )]);
    Ok(Some(Out { warning, info: Some(info), ..Out::default() }))
}

/// `byRound(n)`: a round face this feature built earlier is named `<f.id>.rb:<wall>~<wall>.[io]`: the two walls.
fn round_walls(fid: &str, n: &str) -> Option<(String, String)> {
    if !n.starts_with(&format!("{fid}.rb:")) {
        return None;
    }
    // /^.*\.rb:(.*)~(.*)\.[io]$/ : the greedy prefix takes the last ".rb:" that lets the rest match, then the last "~"
    let tail = n.strip_suffix(".i").or_else(|| n.strip_suffix(".o"))?;
    let mut from = tail.len();
    while let Some(p) = tail.get(..from).and_then(|s| s.rfind(".rb:")) {
        let rest = tail.get(p + 4..)?;
        if let Some(k) = rest.rfind('~') {
            return Some((rest.get(..k)?.to_string(), rest.get(k + 1..)?.to_string()));
        }
        from = p;
    }
    None
}

/// `FEATURES.sheetconvert`: read the thin solid as sheet metal; with `bendR` or `bends`, give its bends a new inside radius first.
pub fn sheet_convert(f: &Value, ctx: &mut Ctx) -> FR<Out> {
    let picks: Vec<Value> = jv::arr(f.get("bends")).to_vec();
    let all = !jv::nullish(f.get("bendR"));
    if !all && picks.is_empty() {
        // nothing asked: the solid is read as it is and not touched
        return convert_solid(f, ctx, None)?.ok_or_else(|| t("sheet.convert.err.pick", &[]));
    }
    let mut probe = Probe::default();
    convert_solid(f, ctx, Some(&mut probe))?;
    let body = need_body(ctx)?;
    let same = |a: f64, b: f64| (a - b).abs() <= 1e-6;
    let fid = jv::s(f, "id");
    let mut want: Vec<(usize, f64)> = Vec::new();
    let mut set_want = |want: &mut Vec<(usize, f64)>, q: usize, r: f64| match want.iter_mut().find(|e| e.0 == q) {
        Some(e) => e.1 = r,
        None => want.push((q, r)),
    };
    let by_round = |probe: &Probe, n: &str| -> Option<usize> {
        let (x, y) = round_walls(fid, n)?;
        probe.bends.iter().position(|q| {
            let mut pair = [q.names.f.clone().unwrap_or_else(|| "null".into()), q.names.h.clone().unwrap_or_else(|| "null".into())];
            pair.sort_by(|a, b| js::cmp16(a, b));
            pair.join("~") == format!("{x}~{y}")
        })
    };
    if all {
        let r = jv::as_num(f.get("bendR")).unwrap_or(f64::NAN);
        for (i, q) in probe.bends.iter().enumerate() {
            if !q.tongue {
                set_want(&mut want, i, r);
            }
        }
    }
    for pk in &picks {
        let r = pk.get("at").filter(|x| jv::truthy(Some(x))).cloned().unwrap_or_else(|| jv::obj(vec![]));
        let mut hit: Option<usize> = None;
        if r.get("faces").is_some_and(Value::is_array) {
            let Some(ei) = find_edge(&body.named.edges, &r) else { return Err(t("sheet.rebend.err.gone", &[])) };
            let ns: Vec<String> = body.named.edges.get(ei).map(|e| e.faces.to_vec()).unwrap_or_default();
            if ns.iter().any(|n| probe.collars.contains(n)) {
                return Err(t("sheet.rebend.err.collar", &[]));
            }
            hit = ns.iter().find_map(|n| by_round(&probe, n)).or_else(|| {
                probe.bends.iter().position(|q| {
                    let all_names = [&q.names.f, &q.names.h, &q.names.g, &q.names.gp, &q.names.fp, &q.names.hp];
                    ns.iter().all(|n| all_names.iter().any(|x| x.as_deref() == Some(n.as_str())))
                        && (q.names.g.is_some()
                            || ns.iter().any(|n| q.names.f.as_deref() == Some(n.as_str()))
                            || ns.iter().any(|n| q.names.fp.as_deref() == Some(n.as_str())))
                })
            });
        } else if let Some(name) = r.get("name").and_then(Value::as_str).filter(|s| !s.is_empty()) {
            if probe.collars.iter().any(|n| n == name) {
                return Err(t("sheet.rebend.err.collar", &[]));
            }
            hit = by_round(&probe, name)
                .or_else(|| probe.bends.iter().position(|q| q.names.g.as_deref() == Some(name) || q.names.gp.as_deref() == Some(name)));
        }
        let Some(hit) = hit else { return Err(t("sheet.rebend.err.pick", &[])) };
        if probe.bends.get(hit).is_some_and(|q| q.tongue) {
            return Err(t("sheet.rebend.err.tongue", &[]));
        }
        set_want(&mut want, hit, jv::as_num(pk.get("r")).unwrap_or(f64::NAN));
    }
    let mut jobs: Vec<(usize, f64, crate::sheet_rebend::RebendFrame)> = Vec::new();
    for (qi, r1) in &want {
        let Some(q) = probe.bends.get(*qi) else { continue };
        if !(*r1 >= RMIN * q.d.th) {
            return Err(t("sheet.rebend.err.small", &[("r", fx(RMIN * q.d.th, 4))]));
        }
        if same(*r1, q.r0) {
            continue;
        }
        let fr = frame_of(&q.d);
        let names = (q.names.f.as_deref().unwrap_or("null"), q.names.h.as_deref().unwrap_or("null"));
        if let Some(bad) = refusal(&q.d, &fr, *r1, names, wall_reach(&fr, &q.vf, q.d.df), wall_reach(&fr, &q.vh, q.d.dh)) {
            return Err(say_refusal(&bad));
        }
        jobs.push((*qi, *r1, fr));
    }
    // two bends that share a wall: the two tangent lines must not cross (each bend at the radius it will have)
    let radius = |qi: usize| jobs.iter().find(|j| j.0 == qi).map(|j| j.1).or_else(|| probe.bends.get(qi).map(|q| q.r0)).unwrap_or(f64::NAN);
    for (aq, ar1, afr) in &jobs {
        let Some(a) = probe.bends.get(*aq) else { continue };
        for (bi, bq) in probe.bends.iter().enumerate() {
            if bi == *aq {
                continue;
            }
            for (wa, da) in [(&a.names.f, a.d.df), (&a.names.h, a.d.dh)] {
                let side = if bq.names.f == *wa {
                    Some(bq.d.df)
                } else if bq.names.h == *wa {
                    Some(bq.d.dh)
                } else {
                    None
                };
                if side.is_none() {
                    continue;
                }
                let d = v::dot(v::sub(frame_of(&bq.d).co, afr.co), da).abs();
                let room = d - reach_of(bq.d.th, bq.d.theta, radius(bi)) - 1e-3 * js::max(1.0, a.d.th);
                if reach_of(a.d.th, a.d.theta, *ar1) > room {
                    return Err(t(
                        "sheet.rebend.err.reach",
                        &[
                            ("wall", F::S(wa.clone().unwrap_or_else(|| "null".into()))),
                            ("r", fx(js::max(0.0, max_radius(a.d.th, a.d.theta, room)), 4)),
                            ("x", fx(*ar1, 4)),
                        ],
                    ));
                }
            }
        }
    }
    for (qi, r1, fr) in &jobs {
        let Some(q) = probe.bends.get(*qi) else { continue };
        let xz = js::max(reach_of(q.d.th, q.d.theta, q.r0), reach_of(q.d.th, q.d.theta, *r1));
        if !zone_is_clean(ctx, &q.d, fr, q.r0, xz, q.ext) {
            return Err(t("sheet.rebend.err.zone", &[("x", fx(xz, 3))]));
        }
    }
    let mut from: Vec<f64> = Vec::new();
    let mut origin: HashMap<i32, String> = HashMap::new();
    for (qi, r1, fr) in &jobs {
        let Some(q) = probe.bends.get(*qi).cloned() else { continue };
        let (in_f, out_f, in_h, out_h) = if q.d.a_inner {
            (q.names.f.clone(), q.names.fp.clone(), q.names.h.clone(), q.names.hp.clone())
        } else {
            (q.names.fp.clone(), q.names.f.clone(), q.names.hp.clone(), q.names.h.clone())
        };
        let (arc_in, arc_out) = round_names(fid, q.names.f.as_deref().unwrap_or("null"), q.names.h.as_deref().unwrap_or("null"));
        let nm = RebendNames {
            fin: in_f,
            fout: out_f,
            hin: in_h,
            hout: out_h,
            cap_lo: q.cap_lo.clone(),
            cap_hi: q.cap_hi.clone(),
            arc_in,
            arc_out,
        };
        let res = ctx.resolution_or64();
        let tools = rebend_tools(ctx, &q.d, fr, q.r0, *r1, &nm, q.ext, res);
        if !apply_tools(ctx, &mut origin, &tools, fid) {
            return Err(t("sheet.rebend.err.build", &[]));
        }
        from.push(js::fixed_num(q.r0, 4));
    }
    let mut out = convert_solid(f, ctx, None)?.ok_or_else(|| t("sheet.rebend.err.build", &[]))?;
    if let Some(info) = out.info.as_mut()
        && let Some(sheet) = info.get_mut("sheet")
    {
        jv::set(sheet, "rebuilt", jv::unum(jobs.len()));
        let mut uniq: Vec<f64> = Vec::new();
        for x in from {
            if !uniq.contains(&x) {
                uniq.push(x);
            }
        }
        uniq.sort_by(|a, b| a.partial_cmp(b).unwrap_or(core::cmp::Ordering::Equal));
        jv::set(sheet, "from", jv::nums(&uniq));
    }
    out.origin_ids.extend(origin.keys().copied());
    Ok(out)
}

/// The round-shell branch of `convertSolid` (a tube or a cone: one rolled piece): `convertRound` and the state it leaves.
fn convert_round_feature(f: &Value, ctx: &mut Ctx, b: &crate::kernel::BodyFaces, i0: usize, probe: bool) -> FR<Option<Out>> {
    let sheet = jv::obj(vec![
        ("t", jv::num(1.0)),
        ("r", f.get("r").cloned().unwrap_or(Value::Null)),
        ("k", f.get("k").cloned().unwrap_or(Value::Null)),
        ("table", f.get("table").filter(|x| jv::truthy(Some(x))).cloned().unwrap_or(Value::Null)),
    ]);
    let mut ed = edit(&new_state(f, "converted", &sheet), f);
    let mut warnings: Vec<String> = Vec::new();
    let sf = SolidFaces::new(b);
    let (tools, rinfo) = crate::sheet_flatcut_mesh::convert_round(f, ctx, &mut ed, &mut warnings, b, &sf, i0)?;
    if probe {
        return Ok(None);
    }
    ctx.candidates.set(&jv::s(f, "id").to_string(), Vec::new());
    ctx.sheetmetal.set(jv::s(f, "id"), ed.plain());
    let warning = crate::sheet_mesh::join_warnings(&warnings);
    let th = jv::n(&rinfo, "t");
    let info = jv::obj(vec![
        (
            "sheet",
            jv::obj(vec![
                ("t", jv::num(th)),
                ("bends", jv::unum(0)),
                ("radii", Value::Array(vec![])),
                ("sharp", jv::unum(0)),
                ("tongues", jv::unum(0)),
                ("collars", jv::unum(0)),
                ("holes", Value::Array(vec![])),
            ]),
        ),
        ("round", rinfo),
    ]);
    Ok(Some(Out { tools: Some(tools), warning, info: Some(info), ..Out::default() }))
}
