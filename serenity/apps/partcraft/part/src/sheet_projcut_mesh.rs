//! sheet-projcut.js `installSheetProjcut` (0.16 MW.1801): `FEATURES.sheetprojcut`, a Projected cut. The closed loops of a sketch
//! are projected along the sketch's normal onto the walls of a sheet (flat panels, straight bends, cylinder and cone rolls); what
//! they cover on the face they meet first is cut through the thickness square to that wall, and the flat pattern keeps the true
//! outline.

use crate::i18n::{F, t};
use crate::js;
use crate::jv;
use crate::kernel::{self, Ctx, FR, Out, Tool};
use crate::sheet_flatcut::{self as fc};
use crate::sheet_flatcut_mesh::wrapped;
use crate::sheet_foldmap::{FoldBend, fold_section};
use crate::sheet_mesh::{RMIN, bend_flat, edit, join_warnings, panel_flat, panel_point, state_for_ctx};
use crate::sheet_projcut::{
    Back, EdgeOn, Frame3, Patch, area2, ccw, curved_shadow, divided, flip_sign, name_of, param_sense, patches_of, point_in, roll_radius,
};
use crate::sheet_roll::{RollPiece, roll_flat};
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
                .map(|q| {
                    let a = jv::arr(Some(q));
                    [jv::as_num(a.first()).unwrap_or(f64::NAN), jv::as_num(a.get(1)).unwrap_or(f64::NAN)]
                })
                .collect()
        })
        .collect()
}

/// `poly(ls, rule)`: loops as a region; a non-zero rule takes them counter-clockwise.
fn poly(ls: &[Vec<P2>], rule: &str) -> CrossSection {
    if rule == "NonZero" {
        let c: Vec<Vec<P2>> = ls.iter().map(|l| ccw(l)).collect();
        CrossSection::new(&c, FillRule::NonZero)
    } else {
        CrossSection::new(ls, FillRule::EvenOdd)
    }
}

fn meets(a: &CrossSection, b: &CrossSection) -> bool {
    a.intersect(b).area() > 1e-6
}

fn odd(polys: &[Vec<P2>], q: P2) -> bool {
    polys.iter().filter(|l| point_in(l, q)).count() % 2 == 1
}

/// The representative point of a region: the first point of its first loop, the region taken in a little first.
fn sample(cs: &CrossSection) -> Option<P2> {
    let s = cs.offset(-1e-3, JoinType::Miter, 2.0, 0);
    let polys = if s.is_empty() { cs.to_polygons() } else { s.to_polygons() };
    polys.first().and_then(|l| l.first().copied())
}

struct Pat<'a> {
    pc: usize,
    p: Patch<'a>,
}

/// `FEATURES.sheetprojcut`.
pub fn sheet_projcut(f: &Value, ctx: &mut Ctx) -> FR<Out> {
    if !jv::truthy(f.get("sketch")) {
        return Err(t("sheet.projcut.err.empty", &[]));
    }
    let base = state_for_ctx(ctx, f)?;
    let mut ed = edit(&base, f);
    let th = jv::n(&ed.st, "t");
    let Some(body) = ctx.body.clone() else { return Err(t("sheet.projcut.err.off", &[])) };
    let (_, sk, frame) = kernel::sketch_of(ctx, &js::str_of(f.get("sketch")))?;
    let cut = fc::drawn(&sk)?;
    let fr = Frame3 { o: frame.o, x: frame.x, y: frame.y };
    let d = v::mul(v::norm(frame.n), if jv::truthy(f.get("flip")) { 1.0 } else { -1.0 });
    let Some(outline) = fc::region(&cut.loops) else { return Err(t("sheet.projcut.err.off", &[])) };
    let pieces: Vec<Value> = jv::arr(ed.st.get("pieces")).to_vec();
    let nm = |pc: &Value| F::S(name_of(pc));

    let mut patches: Vec<Pat> = Vec::new();
    let mut cs_of: Vec<CrossSection> = Vec::new();
    let mut edges: Vec<(usize, EdgeOn)> = Vec::new();
    let mut cover: Option<CrossSection> = None; // everything the walls hide, seen along the projection
    for (pi, pc) in pieces.iter().enumerate() {
        let kind = jv::s(pc, "k");
        let feature = ctx.feature(&js::str_of(pc.get("feat")));
        let arc_sec = pc.get("sec").is_some_and(|s| jv::truthy(s.get("arc")));
        if kind == "cleg" || (kind == "bend" && arc_sec) {
            let q = curved_shadow(pc, fr, th);
            if !q.is_empty() && meets(&outline, &poly(&q, "NonZero")) {
                return Err(t("sheet.projcut.err.curved", &[("name", nm(pc))]));
            }
            continue;
        }
        if kind == "bend" && jv::truthy(pc.get("virtual")) {
            continue;
        }
        if kind != "panel" && kind != "bend" && kind != "roll" {
            continue;
        }
        let (got, got_edges) = patches_of(pc, fr, d, th);
        for p in got {
            let whole = poly(&p.shadow, p.rule);
            cover = Some(match cover {
                Some(c) => c.add(&whole),
                None => whole.clone(),
            });
            let cs = outline.intersect(&whole);
            if cs.area() <= 1e-7 {
                continue;
            }
            if feature.is_some_and(|x| jv::is_str(x.get("type"), "sheetloft")) {
                let name = feature.map(|x| js::str_of(x.get("name"))).unwrap_or_default();
                return Err(t("sheet.projcut.err.loft", &[("name", F::S(name))]));
            }
            patches.push(Pat { pc: pi, p });
            cs_of.push(cs);
        }
        edges.extend(got_edges.into_iter().map(|e| (pi, e)));
    }
    // the outline reaching over a wall that runs along the projection has no one face to set its shape
    let inner = outline.offset(-0.01, JoinType::Round, 2.0, 0);
    let inner_polys = inner.to_polygons();
    let within = |q: P2| odd(&inner_polys, q);
    let keep: Vec<bool> =
        patches.iter().zip(cs_of.iter()).map(|(p, cs)| sample(cs).and_then(|q| (p.p.back)(q)).is_some_and(|h| h.lam > -1e-6)).collect();
    let mut k = keep.iter();
    patches.retain(|_| k.next().copied().unwrap_or(false));
    let mut k = keep.iter();
    cs_of.retain(|_| k.next().copied().unwrap_or(false));
    // (an edge-on line with wall on both sides of it is hidden behind that wall and shapes nothing)
    let covered: Vec<Vec<P2>> = match &cover {
        Some(c) => c.offset(0.001, JoinType::Round, 2.0, 0).offset(-0.001, JoinType::Round, 2.0, 0).to_polygons(),
        None => Vec::new(),
    };
    let behind = |q: P2| odd(&covered, q);
    for (pi, e) in &edges {
        let l = js::hypot2(e.b[0] - e.a[0], e.b[1] - e.a[1]);
        if !(l > 1e-6) {
            continue;
        }
        let (nx, ny) = (-(e.b[1] - e.a[1]) / l * 0.005, (e.b[0] - e.a[0]) / l * 0.005);
        for i in 1..16 {
            let fi = js::f(i);
            let q = [e.a[0] + (e.b[0] - e.a[0]) * fi / 16.0, e.a[1] + (e.b[1] - e.a[1]) * fi / 16.0];
            if within(q) && !(behind([q[0] + nx, q[1] + ny]) && behind([q[0] - nx, q[1] - ny])) {
                let name = pieces.get(*pi).map(nm).unwrap_or(F::S(String::new()));
                return Err(t("sheet.projcut.err.edge_on", &[("name", name)]));
            }
        }
    }
    if js::str_of(f.get("through")) == "first" {
        let before = cs_of.clone();
        for i in 0..patches.len() {
            for j in 0..patches.len() {
                if i == j {
                    continue;
                }
                let (Some(bi), Some(bj)) = (before.get(i), before.get(j)) else { continue };
                let both = bi.intersect(bj);
                if both.area() <= 1e-6 {
                    continue;
                }
                for part in both.decompose() {
                    let Some(q) = sample(&part) else { continue };
                    let (Some(pi), Some(pj)) = (patches.get(i), patches.get(j)) else { continue };
                    let (a, b) = ((pi.p.back)(q), (pj.p.back)(q));
                    if let (Some(a), Some(b)) = (a, b)
                        && a.lam > b.lam + 1e-6
                        && let Some(c) = cs_of.get_mut(i)
                    {
                        *c = c.subtract(&part.offset(1e-5, JoinType::Miter, 2.0, 0));
                    }
                }
            }
        }
        let keep: Vec<bool> = cs_of.iter().map(|c| c.area() > 1e-6).collect();
        let mut k = keep.iter();
        patches.retain(|_| k.next().copied().unwrap_or(false));
        let mut k = keep.iter();
        cs_of.retain(|_| k.next().copied().unwrap_or(false));
    }
    if patches.is_empty() {
        return Err(t("sheet.projcut.err.off", &[]));
    }

    // each patch's part of the outline, mapped into its piece's parameters
    let mut by_piece: Vec<(usize, Vec<Vec<P2>>)> = Vec::new();
    for (p, cs) in patches.iter().zip(cs_of.iter()) {
        for l in cs.to_polygons() {
            if area2(&l).abs() < 1e-7 {
                continue;
            }
            let pts: Vec<P2> = divided(&l, p.p.step).into_iter().filter_map(|q| (p.p.back)(q).map(|h| h.p)).collect();
            let n = pts.len();
            let clean: Vec<P2> = pts
                .iter()
                .enumerate()
                .filter(|(i, q)| {
                    let r = pts[(i + n - 1) % n];
                    js::hypot2(q[0] - r[0], q[1] - r[1]) > 1e-7
                })
                .map(|(_, q)| *q)
                .collect();
            if clean.len() < 3 {
                continue;
            }
            // the sense in the parameter plane follows the patch, holes keep the opposite one
            let sense = param_sense(&|q| (p.p.back)(q).map(|h: Back| h.p), &l);
            let lp = if sense < 0.0 { clean.into_iter().rev().collect() } else { clean };
            match by_piece.iter_mut().find(|e| e.0 == p.pc) {
                Some(e) => e.1.push(lp),
                None => by_piece.push((p.pc, vec![lp])),
            }
        }
    }
    let mut tools: Vec<kernel::H> = Vec::new();
    let mut by: Vec<(String, Value)> = Vec::new();
    let mut flat_parts: Vec<(CrossSection, bool)> = Vec::new();
    for (pi, ls) in &by_piece {
        let Some(pc) = pieces.get(*pi) else { continue };
        // outer loops counter-clockwise, holes clockwise; parts of one piece are joined
        let cs = CrossSection::new(ls, FillRule::NonZero).offset(2e-5, JoinType::Miter, 2.0, 0);
        if cs.is_empty() {
            continue;
        }
        let sheet_name = nm(pc);
        let kind = jv::s(pc, "k");
        let (flat_of_param, tool): (Box<dyn Fn(P2) -> P2>, Option<kernel::H>) = if kind == "panel" {
            for fm in jv::arr(pc.get("forms")) {
                if meets(&cs, &poly(&[loops_of(fm.get("outline").map(|o| Value::Array(vec![o.clone()])).as_ref()).concat()], "NonZero")) {
                    return Err(t("sheet.projcut.err.formed", &[("name", F::S(js::str_of(fm.get("name"))))]));
                }
            }
            let pcc = pc.clone();
            let hm = 0.2 * th;
            (Box::new(move |q| panel_flat(&pcc, q[0], q[1])), wrapped(ctx, &cs, -hm, th + hm, 1e6, &|a, b, h| panel_point(pc, a, b, h)))
        } else if kind == "bend" {
            let r3 = jv::n(pc, "r3");
            if r3 <= RMIN * th * 1.5 && jv::n(pc, "theta") > 3.0 {
                return Err(t("sheet.projcut.err.hem", &[("name", sheet_name)]));
            }
            for g in jv::arr(pc.get("gussets")) {
                let (s, w, ba) = (jv::n(g, "s"), jv::n(g, "width"), jv::n(pc, "ba"));
                let quad = vec![vec![[s - w / 2.0, 0.0], [s + w / 2.0, 0.0], [s + w / 2.0, ba], [s - w / 2.0, ba]]];
                if meets(&cs, &poly(&quad, "NonZero")) {
                    return Err(t("sheet.projcut.err.formed", &[("name", F::S(js::str_of(g.get("name"))))]));
                }
            }
            for fm in jv::arr(pc.get("forms")) {
                if meets(&cs, &poly(&[loops_of(fm.get("strip").map(|o| Value::Array(vec![o.clone()])).as_ref()).concat()], "NonZero")) {
                    return Err(t("sheet.projcut.err.formed", &[("name", F::S(js::str_of(fm.get("name"))))]));
                }
            }
            let fm = pc.get("fm").cloned().unwrap_or(Value::Null);
            let hm = js::max(0.01 * th, js::min(0.2 * th, 0.5 * r3));
            let fb = FoldBend::from_json(pc);
            let a_is_v = jv::truthy(pc.get("aIsV"));
            let tool = wrapped(ctx, &cs, -hm, th + hm, fc::fineness(r3 + th), &|x, y, h| {
                let [u, w] = fold_section(&fb, y, if a_is_v { h } else { th - h });
                v::add(v::add(v::add(fb.o, v::mul(fb.e, x)), v::mul(fb.u, u)), v::mul(fb.v, w))
            });
            (Box::new(move |q| bend_flat(&fm, q[0], q[1])), tool)
        } else {
            let rr = roll_radius(pc);
            let rp = RollPiece::from_json(pc);
            let sag = rr * (1.0 - js::cos(jv::n(pc, "phi") / jv::n(pc, "nseg") / 2.0));
            let hm = js::max(0.2 * th, 2.0 * sag + 0.05);
            let tool = wrapped(ctx, &cs, -hm, th + hm, fc::fineness(rr), &|u, w, h| fc::wall_point(pc, th, u / rr, w, h));
            (Box::new(move |q| roll_flat(&rp, q[0] / rr, q[1])), tool)
        };
        let Some(tool) = tool.filter(|x| !x.is_empty()) else { continue };
        tools.push(tool);
        let flat: Vec<Vec<P2>> = cs.to_polygons().iter().map(|l| divided(l, 0.25).into_iter().map(&flat_of_param).collect()).collect();
        let segs: Vec<Value> = flat
            .iter()
            .flat_map(|l| l.iter().enumerate().map(|(i, p)| Value::Array(vec![jv::pt2(*p), jv::pt2(l[(i + 1) % l.len()])])))
            .collect();
        let sign = flip_sign(&*flat_of_param);
        by.push((js::str_of(pc.get("id")), jv::obj(vec![("segs", Value::Array(segs))])));
        for l in &flat {
            let hole = area2(l) * sign < 0.0;
            flat_parts.push((CrossSection::new(&[ccw(l)], FillRule::Positive), hole));
        }
    }
    if tools.is_empty() {
        return Err(t("sheet.projcut.err.off", &[]));
    }
    let mut after = body.clone();
    for tool in &tools {
        after = std::rc::Rc::new(after.subtract(tool));
    }
    let before_v = body.volume();
    if !(before_v - after.volume() > 1e-9 * js::max(1.0, before_v)) {
        return Err(t("sheet.projcut.err.off", &[]));
    }
    if after.decompose_count() > body.decompose_count() {
        return Err(t("sheet.projcut.err.apart", &[]));
    }

    // the outline in the flat: the pieces' parts joined into closed loops
    let mut flat: Option<CrossSection> = None;
    let mut holes: Option<CrossSection> = None;
    for (m, hole) in &flat_parts {
        let slot = if *hole { &mut holes } else { &mut flat };
        *slot = Some(match slot.take() {
            Some(c) => c.add(m),
            None => m.clone(),
        });
    }
    let flat = match (flat, holes) {
        (Some(fl), Some(h)) => fl.subtract(&h),
        (Some(fl), None) => fl,
        (None, _) => CrossSection::default(),
    };
    let joined: Vec<Vec<P2>> = flat
        .offset(2e-4, JoinType::Round, 2.0, 0)
        .offset(-2e-4, JoinType::Round, 2.0, 0)
        .to_polygons()
        .into_iter()
        .filter(|l| area2(l).abs() > 1e-4)
        .collect();
    // a wall that keeps its sketch circle true in the flat: a flat panel square to the projection
    let mut circles: Vec<Value> = Vec::new();
    for (pi, _) in &by_piece {
        let Some(pc) = pieces.get(*pi) else { continue };
        let id = js::str_of(pc.get("id"));
        if jv::s(pc, "k") != "panel" || (v::dot(v3(pc.get("nB")), d).abs() - 1.0).abs() > 1e-9 || !by.iter().any(|e| e.0 == id) {
            continue;
        }
        for (kc, kr) in &cut.circles {
            let c = v::sub(v::add(fr.o, v::add(v::mul(fr.x, kc[0]), v::mul(fr.y, kc[1]))), v3(pc.get("o")));
            let flat_c = panel_flat(pc, v::dot(c, v3(pc.get("x"))), v::dot(c, v3(pc.get("y"))));
            circles.push(jv::obj(vec![
                ("piece", pc.get("id").cloned().unwrap_or(Value::Null)),
                ("c", jv::pt2(flat_c)),
                ("r", jv::num(*kr)),
            ]));
        }
    }
    let tol = {
        let x = jv::n(f, "tol");
        if x > 0.0 { x } else { 0.005 }
    };
    let loops_json = |ls: &[Vec<P2>]| Value::Array(ls.iter().map(|l| Value::Array(l.iter().map(|p| jv::pt2(*p)).collect())).collect());
    let mut by_obj = serde_json::Map::new();
    for (k2, x) in by {
        by_obj.insert(k2, x);
    }
    let mut cuts = jv::arr(ed.st.get("flatCuts")).to_vec();
    cuts.push(jv::obj(vec![
        ("fid", f.get("id").cloned().unwrap_or(Value::Null)),
        ("proj", true.into()),
        ("by", Value::Object(by_obj)),
        ("circles", Value::Array(circles)),
        ("lines", Value::Array(vec![])),
        ("corners", Value::Array(vec![])),
        ("loops", loops_json(&joined)),
        ("tol", jv::num(tol)),
    ]));
    jv::set(&mut ed.st, "flatCuts", Value::Array(cuts));
    ctx.sheetmetal.set(jv::s(f, "id"), ed.plain());
    let warning = join_warnings(&[]);
    let mut surf = kernel::surf_other(&format!("{}.cut", js::str_of(f.get("id"))));
    jv::set(&mut surf, "hold", true.into());
    let info = jv::obj(vec![(
        "projcut",
        jv::obj(vec![("loops", jv::unum(joined.len())), ("walls", jv::unum(by_piece.len())), ("outline", loops_json(&joined))]),
    )]);
    Ok(Out {
        tools: Some(tools.into_iter().map(|m| Tool { m, op: "cut".into(), surfs: Some(Value::Array(vec![surf.clone()])) }).collect()),
        warning,
        info: Some(info),
        ..Out::default()
    })
}
