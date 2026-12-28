//! sheet-mesh.js — `FEATURES.sheetrip` (0.14 MW.277): a rip along a sketched line across one wall of a sheet, or along the
//! corner of a thin solid, and the helpers a line drawn on a sheet needs (`formAcross`, `lineOnPanel`, `sheetLine`,
//! `stateBefore`, `keepsOne`, `solidFaces`).

use crate::i18n::{F, t};
use crate::js;
use crate::jv;
use crate::kernel::{self, BodyFaces, Ctx, FR, H, Out, Tool};
use crate::meshfaces::EdgeRec;
use crate::sheet_mesh::{
    area_of, ccw, clip_loops, edit, gap_for, need_body, panel_local, panel_point, picked_edge, sheet_of, size_of, slab, state_for_ctx,
};
use crate::sketch;
use crate::spline::P2;
use crate::vec::{self as v, V3};
use cc_manifold::{CrossSection, FillRule, JoinType};
use serde_json::Value;

fn v3(x: Option<&Value>) -> V3 {
    let a = jv::arr(x);
    let g = |i: usize| jv::as_num(a.get(i)).unwrap_or(f64::NAN);
    [g(0), g(1), g(2)]
}

fn loops_of(x: Option<&Value>) -> Vec<Vec<P2>> {
    jv::arr(x)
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

fn loops_json(loops: &[Vec<P2>]) -> Value {
    Value::Array(loops.iter().map(|l| Value::Array(l.iter().map(|q| jv::pt2(*q)).collect())).collect())
}

fn gap_field(f: &Value) -> Option<f64> {
    match f.get("gap") {
        None | Some(Value::Null) => None,
        Some(x) => Some(jv::as_num(Some(x)).unwrap_or(f64::NAN)),
    }
}

/// `formAcross(panel, l0, l1, th)`: the form of a panel that a straight line (the panel's own coordinates, carried right
/// across the wall) crosses, or `None`.
pub fn form_across(panel: &Value, l0: P2, l1: P2, th: f64) -> Option<Value> {
    let dl = js::hypot2(l1[0] - l0[0], l1[1] - l0[1]);
    if !(dl > 1e-12) {
        return None;
    }
    let n = [-(l1[1] - l0[1]) / dl, (l1[0] - l0[0]) / dl];
    for fm in jv::arr(panel.get("forms")) {
        let d: Vec<f64> = loops_of(Some(&Value::Array(vec![fm.get("outline").cloned().unwrap_or(Value::Null)])))
            .first()
            .map(|o| o.iter().map(|q| (q[0] - l0[0]) * n[0] + (q[1] - l0[1]) * n[1]).collect())
            .unwrap_or_default();
        if js::min_of(d.clone()) - th < 0.0 && js::max_of(d) + th > 0.0 {
            return Some(fm.clone());
        }
    }
    None
}

/// What [`line_on_panel`] found: the panel, the way into the metal from the face the line lies on, and the line.
pub struct LineHit {
    pub panel: Value,
    pub v: V3,
    pub p: V3,
    pub q: V3,
}

/// `lineOnPanel(ctx, f, st)`: the one drawn line of a sketch lying on a wall of the sheet.
pub fn line_on_panel(ctx: &Ctx, f: &Value, st: &Value) -> FR<LineHit> {
    let (_, sk, frame) = kernel::sketch_of(ctx, jv::s(f, "sketch"))?;
    let lines: Vec<&Value> =
        jv::arr(sk.get("entities")).iter().filter(|x| !jv::truthy(x.get("construction")) && !jv::is_str(x.get("type"), "point")).collect();
    if lines.len() != 1 || !jv::is_str(lines[0].get("type"), "line") {
        return Err(t("sheet.line.err.one", &[]));
    }
    let pt = |k: &str| {
        let [x, y] = sketch::point_xy(&sk, jv::s(lines[0], k)).unwrap_or([f64::NAN, f64::NAN]);
        v::to_world(&frame, x, y)
    };
    let (p, q) = (pt("p1"), pt("p2"));
    if !(v::len(v::sub(q, p)) > 1e-9) {
        return Err(t("sheet.err.zero_line", &[]));
    }
    let th = jv::n(st, "t");
    let tol = 1e-3 * js::max(1.0, size_of(st) / 100.0);
    let mut hit: Option<(Value, V3)> = None;
    for pc in jv::arr(st.get("pieces")) {
        if !jv::is_str(pc.get("k"), "panel") || (v::dot(v3(pc.get("nB")), frame.n).abs() - 1.0).abs() > 1e-5 {
            continue;
        }
        let h = panel_local(pc, p)[2];
        let (on_a, on_b) = (h.abs() <= tol, (h - th).abs() <= tol);
        if !on_a && !on_b {
            continue;
        }
        let region = loops_of(pc.get("region"));
        let inside = [0.5, 0.25, 0.75, 0.1, 0.9].iter().any(|k| {
            let l = panel_local(pc, v::add(p, v::mul(v::sub(q, p), *k)));
            sketch::inside_loops(&region, [l[0], l[1]])
        });
        if !inside {
            continue;
        }
        hit = Some((pc.clone(), v::mul(v3(pc.get("nB")), if on_a { -1.0 } else { 1.0 })));
        break;
    }
    let Some((panel, vv)) = hit else { return Err(t("sheet.line.err.off", &[])) };
    // 0.15: a formed shape in the way
    let (l0, l1) = (panel_local(&panel, p), panel_local(&panel, q));
    if let Some(across) = form_across(&panel, [l0[0], l0[1]], [l1[0], l1[1]], th) {
        return Err(crate::sheet_form_words::form_words("sheet.form.err.across", &[("name", F::S(js::str_of(across.get("name"))))]));
    }
    Ok(LineHit { panel, v: vv, p, q })
}

/// `sheetLine(ctx, f, st)`: the one drawn line of a sketch lying on the sheet → `{ panel, P (a point of it on face v), v,
/// u (towards the side that moves) }`.
pub struct SheetLine {
    pub panel: Value,
    pub p: V3,
    pub v: V3,
    pub u: V3,
}

pub fn sheet_line(ctx: &Ctx, f: &Value, st: &Value) -> FR<SheetLine> {
    let hit = line_on_panel(ctx, f, st)?;
    let (p, q) = (hit.p, hit.q);
    let mut vv = hit.v;
    let mut pp = p;
    let dir = v::norm(v::sub(q, p));
    let mut u = v::norm(v::cross(vv, dir));
    // which side moves: away from what the panel hangs on; on the first panel, the smaller side. Swap takes the other.
    let pc = &hit.panel;
    let d = |x: V3| v::dot(v::sub(x, p), u);
    let mut flip;
    if jv::truthy(pc.get("parent")) && jv::truthy(pc.get("j")) {
        flip = d(v3(pc.get("j"))) > 0.0;
    } else {
        let l0 = panel_local(pc, p);
        let nu = [v::dot(u, v3(pc.get("x"))), v::dot(u, v3(pc.get("y")))];
        let c = nu[0] * l0[0] + nu[1] * l0[1];
        let region = loops_of(pc.get("region"));
        flip = area_of(&clip_loops(&region, -nu[0], -nu[1], -c)) > area_of(&clip_loops(&region, nu[0], nu[1], c)) + 1e-9;
    }
    if jv::truthy(f.get("swap")) {
        flip = !flip;
    }
    if flip {
        u = v::mul(u, -1.0);
    }
    if jv::truthy(f.get("flip")) {
        vv = v::mul(vv, -1.0);
        pp = v::add(pp, v::mul(vv, jv::n(st, "t")));
    }
    Ok(SheetLine { panel: hit.panel, p: pp, v: vv, u })
}

/// `stateBefore(ctx, f)`: the sheet as the features before `f` left it, or `None` when the part is still a plain solid there.
pub fn state_before(ctx: &Ctx, f: &Value) -> Option<Value> {
    let i = ctx.features().iter().position(|x| jv::strict_eq(x.get("id"), f.get("id")));
    let base = sheet_of(ctx.part, i)?;
    let id = js::str_of(base.get("id"));
    let ok = ctx.results.get(&id).and_then(|r| r.get("status")).is_some_and(|s| jv::is_str(Some(s), "ok"));
    if ok && ctx.sheetmetal.get(&id).is_some() { state_for_ctx(ctx, f).ok() } else { None }
}

/// `keepsOne(ctx, m)`: the cut must not leave a loose piece.
pub fn keeps_one(ctx: &Ctx, m: &H) -> FR<()> {
    let Some(body) = ctx.body.as_ref() else { return Ok(()) };
    if body.subtract(m).decompose_count() > body.decompose_count() {
        return Err(t("sheet.rip.err.loose", &[]));
    }
    Ok(())
}

/// `solidFaces(B)`: what a solid's named faces say about its triangles (corners, normals, the faces lying behind a face).
pub struct SolidFaces<'a> {
    pub b: &'a BodyFaces,
    pub tris_of: Vec<Vec<usize>>,
}

impl SolidFaces<'_> {
    pub fn new(b: &BodyFaces) -> SolidFaces<'_> {
        let mut tris_of: Vec<Vec<usize>> = vec![Vec::new(); b.named.faces.len()];
        for (q, f) in b.named.tri_face.iter().enumerate() {
            if let Ok(fi) = usize::try_from(*f)
                && let Some(l) = tris_of.get_mut(fi)
            {
                l.push(q);
            }
        }
        SolidFaces { b, tris_of }
    }
    pub fn pt(&self, i: u32) -> V3 {
        let p = &self.b.mesh.positions;
        let k = (i as usize) * 3;
        [p.get(k).copied().unwrap_or(f64::NAN), p.get(k + 1).copied().unwrap_or(f64::NAN), p.get(k + 2).copied().unwrap_or(f64::NAN)]
    }
    pub fn corners(&self, q: usize) -> [V3; 3] {
        let i = &self.b.mesh.indices;
        let c = |k: usize| self.pt(i.get(q * 3 + k).copied().unwrap_or(0));
        [c(0), c(1), c(2)]
    }
    pub fn verts_of(&self, fi: usize) -> Vec<V3> {
        self.tris_of.get(fi).map(|l| l.iter().flat_map(|q| self.corners(*q)).collect()).unwrap_or_default()
    }
    pub fn normal_of(&self, fi: usize) -> V3 {
        v::norm(self.b.named.faces.get(fi).and_then(|f| f.n).unwrap_or([f64::NAN; 3]))
    }
    /// Planar faces lying behind `fi`, facing the other way, that overlap it → their distances.
    pub fn partners(&self, fi: usize) -> Vec<f64> {
        self.partners_ids(fi).into_iter().map(|(d, _)| d).collect()
    }
    /// `partners(fi, true)`: the same with the index of each face (`[d, gi]`).
    pub fn partners_ids(&self, fi: usize) -> Vec<(f64, usize)> {
        let faces = &self.b.named.faces;
        let (Some(f), n) = (faces.get(fi), self.normal_of(fi)) else { return Vec::new() };
        let x = v::norm(if n[0].abs() < 0.9 { v::cross(n, [1.0, 0.0, 0.0]) } else { v::cross(n, [0.0, 1.0, 0.0]) });
        let y = v::cross(n, x);
        let box_in = |pts: &[V3]| {
            let a: Vec<f64> = pts.iter().map(|p| v::dot(*p, x)).collect();
            let b: Vec<f64> = pts.iter().map(|p| v::dot(*p, y)).collect();
            [js::min_of(a.clone()), js::max_of(a), js::min_of(b.clone()), js::max_of(b)]
        };
        let mine = box_in(&self.verts_of(fi));
        let mut out = Vec::new();
        for (gi, g) in faces.iter().enumerate() {
            if g.ty != "plane" || gi == fi || v::dot(self.normal_of(gi), n) > -0.99999 {
                continue;
            }
            let d = v::dot(v::sub(f.o.unwrap_or([f64::NAN; 3]), g.o.unwrap_or([f64::NAN; 3])), n);
            if !(d > 1e-6) {
                continue;
            }
            let o = box_in(&self.verts_of(gi));
            if js::min(mine[1], o[1]) - js::max(mine[0], o[0]) > 1e-3 && js::min(mine[3], o[3]) - js::max(mine[2], o[2]) > 1e-3 {
                out.push((d, gi));
            }
        }
        out
    }
}

/// The corner between two walls of a thin solid, cut along the middle of the angle (half the gap off each wall).
fn rip_corner(ctx: &mut Ctx, f: &Value, b: &BodyFaces, er: &EdgeRec, warnings: &mut Vec<String>) -> FR<Out> {
    let sf = SolidFaces::new(b);
    let (a, bb) = (er.a, er.b);
    let tol = 1e-3 * js::max(1.0, v::len(v::sub(bb, a)) / 100.0);
    let faces = &b.named.faces;
    let on = |i: usize, q: V3| {
        let fc = &faces[i];
        (v::dot(v::sub(q, fc.o.unwrap_or([f64::NAN; 3])), fc.n.unwrap_or([f64::NAN; 3]))).abs() <= tol
    };
    let cands: Vec<usize> = (0..faces.len())
        .filter(|&i| faces[i].ty == "plane" && faces[i].name.as_ref().is_some_and(|n| er.faces.contains(n)) && on(i, a) && on(i, bb))
        .collect();
    let e = v::norm(v::sub(bb, a));
    let len = v::len(v::sub(bb, a));
    // the direction in face i from the edge into the face (None: the face has no triangle on this edge)
    let into = |i: usize| -> Option<V3> {
        let off = |q: V3| {
            let d = v::sub(q, a);
            v::sub(d, v::mul(e, v::dot(d, e)))
        };
        for q in sf.tris_of.get(i)? {
            let ps = sf.corners(*q);
            let on_line: Vec<V3> = ps
                .iter()
                .copied()
                .filter(|p| v::len(off(*p)) <= tol && v::dot(v::sub(*p, a), e) > -tol && v::dot(v::sub(*p, a), e) < len + tol)
                .collect();
            if on_line.len() == 2 {
                let other = ps.iter().find(|p| !on_line.contains(p))?;
                return Some(v::norm(off(*other)));
            }
        }
        None
    };
    for &i in &cands {
        for &j in &cands {
            if j == i {
                continue;
            }
            let (n1, n2) = (sf.normal_of(i), sf.normal_of(j));
            let c = v::dot(n1, n2);
            let Some(u2) = into(j) else { continue };
            if c.abs() > 0.996 {
                continue;
            }
            let mut thick = sf.partners(i);
            thick.extend(sf.partners(j));
            if thick.is_empty() {
                continue;
            }
            let th = js::min_of(thick);
            if ![i, j].iter().all(|k| sf.partners(*k).iter().any(|x| (x - th).abs() <= 2e-4 * js::max(1.0, th))) {
                continue;
            }
            // an inside corner is read from the outside corner behind it
            let outer = v::dot(u2, n1) < 0.0;
            let q = if outer { a } else { v::sub(a, v::mul(v::add(n1, n2), th / (1.0 + c))) };
            let (m1, m2) = if outer { (n1, n2) } else { (v::mul(n1, -1.0), v::mul(n2, -1.0)) };
            let sum = v::add(m1, m2);
            let cos_half = v::len(sum) / 2.0;
            let w = v::mul(v::norm(sum), -1.0);
            let s = v::norm(v::cross(e, w));
            let (g, under) = gap_for(th, gap_field(f), warnings);
            let eps = 1e-3 * js::max(1.0, th);
            let tan_half = js::sqrt(js::max(0.0, 1.0 - cos_half * cos_half)) / cos_half;
            let depth = th / cos_half + g / 2.0 * tan_half + eps;
            let over = th / cos_half + g;
            let z = v::cross(w, s);
            let same = v::dot(z, e) > 0.0;
            let cs = CrossSection::new(
                &[vec![[-g - eps, -g / 2.0], [depth, -g / 2.0], [depth, g / 2.0], [-g - eps, g / 2.0]]],
                FillRule::Positive,
            );
            let m = ctx.t(kernel::cs_extrude(&cs, len + 2.0 * over, 0, 0.0, [1.0, 1.0]));
            let mat = v::basis_matrix(w, s, z, v::add(q, v::mul(e, if same { -over } else { len + over })));
            let m = ctx.t(kernel::xf(&m, &mat));
            keeps_one(ctx, &m)?;
            let fid = jv::s(f, "id");
            let mut surfs: Vec<Value> = [-1.0, 1.0]
                .iter()
                .map(|k| {
                    kernel::surf_plane(&format!("{fid}.side:rip{}", if *k < 0.0 { 0 } else { 1 }), s, v::add(q, v::mul(s, k * g / 2.0)))
                })
                .collect();
            surfs.push(kernel::surf_plane(&format!("{fid}.side:end"), w, v::add(q, v::mul(w, depth))));
            let mut info = jv::obj(vec![("gap", jv::num(g))]);
            if let Some(u) = under {
                jv::set(&mut info, "gapUnder", jv::obj(vec![("gap", jv::num(u[0])), ("min", jv::num(u[1]))]));
            }
            return Ok(Out {
                tools: Some(vec![Tool { m, op: "cut".into(), surfs: Some(Value::Array(surfs)) }]),
                info: Some(info),
                ..Out::default()
            });
        }
    }
    Err(t("sheet.rip.err.not_corner", &[]))
}

/// One wall of the sheet parted along the drawn line (carried right across it), half the gap off each side.
fn rip_line(ctx: &mut Ctx, f: &Value, prev: &Value, warnings: &mut Vec<String>) -> FR<Out> {
    let mut ed = edit(prev, f);
    let hit = line_on_panel(ctx, f, &ed.st)?;
    let (panel, p, q) = (hit.panel, hit.p, hit.q);
    let th = jv::n(&ed.st, "t");
    let (g, under) = gap_for(th, gap_field(f), warnings);
    let eps = 1e-3;
    let (l0, l1) = (panel_local(&panel, p), panel_local(&panel, q));
    let dl = js::hypot2(l1[0] - l0[0], l1[1] - l0[1]);
    let d = [(l1[0] - l0[0]) / dl, (l1[1] - l0[1]) / dl];
    let n = [-d[1], d[0]];
    let c = n[0] * l0[0] + n[1] * l0[1];
    let region = loops_of(panel.get("region"));
    let mut wall = region.clone();
    for cl in jv::arr(panel.get("clips")) {
        wall = clip_loops(&wall, jv::n(cl, "na"), jv::n(cl, "nb"), jv::n(cl, "c"));
    }
    let sides = [[n[0], n[1], c - g / 2.0], [-n[0], -n[1], -c - g / 2.0]];
    if sides.iter().any(|[na, nb, k]| clip_loops(&wall, *na, *nb, *k).is_empty()) {
        return Err(t("sheet.rip.err.across", &[]));
    }
    let reach = 2.0 * js::max_of(core::iter::once(1.0).chain(wall.iter().flatten().map(|x| js::hypot2(x[0] - l0[0], x[1] - l0[1])))) + g;
    let at = |s: f64, k: f64| -> P2 { [l0[0] + d[0] * s + n[0] * k, l0[1] + d[1] * s + n[1] * k] };
    let strip = CrossSection::new(
        &[ccw(&[at(-reach, -g / 2.0), at(reach, -g / 2.0), at(reach, g / 2.0), at(-reach, g / 2.0)])],
        FillRule::Positive,
    );
    let own = CrossSection::new(&wall, FillRule::EvenOdd).offset(eps, JoinType::Miter, 2.0, 0);
    let cut = own.intersect(&strip);
    if cut.is_empty() {
        return Err(t("sheet.rip.err.across", &[]));
    }
    let m = slab(ctx, &panel, &cut, -eps, th + eps);
    keeps_one(ctx, &m)?;
    // the sheet: the wall is two flat parts now; what hung on it only beyond the gap hangs on the second
    let keep = clip_loops(&region, sides[0][0], sides[0][1], sides[0][2]);
    let go = clip_loops(&region, sides[1][0], sides[1][1], sides[1][2]);
    let beyond = |pt: V3| {
        let l = panel_local(&panel, pt);
        n[0] * l[0] + n[1] * l[1] > c
    };
    let pid = panel.get("id").cloned();
    let set_region = |ed: &mut crate::sheet_mesh::Edit| {
        let pieces: Vec<Value> = jv::arr(ed.st.get("pieces"))
            .iter()
            .map(|x| {
                if jv::strict_eq(x.get("id"), pid.as_ref()) {
                    let mut y = x.clone();
                    jv::set(&mut y, "region", loops_json(&keep));
                    y
                } else {
                    x.clone()
                }
            })
            .collect();
        jv::set(&mut ed.st, "pieces", Value::Array(pieces));
    };
    set_region(&mut ed);
    let mut rest = jv::obj(vec![]);
    if let Value::Object(mm) = &panel {
        for (k, val) in mm {
            if k != "id" && k != "feat" {
                jv::set(&mut rest, k, val.clone());
            }
        }
    }
    jv::set(&mut rest, "region", loops_json(&go));
    let second = ed.add(&rest);
    let second_id = second.get("id").cloned();
    let pieces: Vec<Value> = jv::arr(ed.st.get("pieces"))
        .iter()
        .map(|x| {
            let moves = jv::strict_eq(x.get("parent"), pid.as_ref())
                && !jv::strict_eq(x.get("id"), second_id.as_ref())
                && jv::truthy(x.get("j"))
                && beyond(v3(x.get("j")));
            if moves {
                let mut y = x.clone();
                jv::set(&mut y, "parent", second_id.clone().unwrap_or(Value::Null));
                y
            } else {
                x.clone()
            }
        })
        .collect();
    jv::set(&mut ed.st, "pieces", Value::Array(pieces));
    let (px, py) = (v3(panel.get("x")), v3(panel.get("y")));
    let dir3 = v::add(v::mul(px, d[0]), v::mul(py, d[1]));
    let n3 = v::add(v::mul(px, n[0]), v::mul(py, n[1]));
    let fid = jv::s(f, "id");
    let mid = panel_point(&panel, l0[0], l0[1], 0.0);
    let mut surfs: Vec<Value> = [-1.0, 1.0]
        .iter()
        .map(|k| kernel::surf_plane(&format!("{fid}.side:rip{}", if *k < 0.0 { 0 } else { 1 }), n3, v::add(mid, v::mul(n3, k * g / 2.0))))
        .collect();
    surfs.push(kernel::surf_plane(&format!("{fid}.side:end"), dir3, mid));
    let mut info = jv::obj(vec![("gap", jv::num(g))]);
    if let Some(u) = under {
        jv::set(&mut info, "gapUnder", jv::obj(vec![("gap", jv::num(u[0])), ("min", jv::num(u[1]))]));
    }
    ctx.sheetmetal.set(fid, ed.plain());
    Ok(Out {
        tools: Some(vec![Tool { m, op: "cut".into(), surfs: Some(Value::Array(surfs)) }]),
        warning: crate::sheet_mesh::join_warnings(warnings),
        info: Some(info),
        ..Out::default()
    })
}

/// `FEATURES.sheetrip`: a rip along a sketched line, or at the corner of a thin solid.
pub fn sheet_rip(f: &Value, ctx: &mut Ctx) -> FR<Out> {
    let prev = state_before(ctx, f);
    let mut warnings: Vec<String> = Vec::new();
    if jv::truthy(f.get("sketch")) {
        let Some(prev) = prev else { return Err(t("sheet.err.no_base", &[])) };
        need_body(ctx)?;
        return rip_line(ctx, f, &prev, &mut warnings);
    }
    if !jv::truthy(f.get("edge")) {
        return Err(t("sheet.rip.err.pick", &[]));
    }
    // in a sheet every wall hangs from one bend: parting two of them there would leave one on its own
    if prev.is_some() {
        return Err(t("sheet.rip.err.on_sheet", &[]));
    }
    let b = need_body(ctx)?;
    let er = picked_edge(ctx.part, &b.named.edges, f.get("edge"))?;
    if er.ty != "line" {
        return Err(t("sheet.err.straight", &[]));
    }
    let out = rip_corner(ctx, f, &b, &er, &mut warnings)?;
    Ok(Out { warning: crate::sheet_mesh::join_warnings(&warnings), ..out })
}
