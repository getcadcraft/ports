//! sheet-mesh.js — `FEATURES.sheetform` (0.15 MW.277 formed shapes, 0.16 MW.1676 a shape of your own and a form from a
//! body): formed shapes pressed into a wall at the points of a sketch. A point that falls on a bend, and the `On a bend`
//! place, are pressed round the bend by `sheet-foldmap.js` (`foldTool`), which needs `refine_to_length`; that part waits
//! (see the ledger) and such a place says so.

use crate::i18n::{F, t};
use crate::js;
use crate::jv;
use crate::kernel::{self, Ctx, FR, Out, Tool};
use crate::sheet_form::{FORM_MAX, TURNS_017, form_footprint, form_size_problem, form_tools};
use crate::sheet_form_words::form_words;
use crate::sheet_mesh::{ccw, clip_loops, edit, need_body, panel_local, size_of, slab, state_for_ctx};
use crate::sketch;
use crate::spline::P2;
use crate::vec::{self as v, V3};
use cc_manifold::{CrossSection, FillRule, JoinType, Manifold, OpType};
use serde_json::Value;
use std::collections::HashMap;

fn v3(x: Option<&Value>) -> V3 {
    let a = jv::arr(x);
    let g = |i: usize| jv::as_num(a.get(i)).unwrap_or(f64::NAN);
    [g(0), g(1), g(2)]
}

fn p2(x: Option<&Value>) -> P2 {
    let a = jv::arr(x);
    [jv::as_num(a.first()).unwrap_or(f64::NAN), jv::as_num(a.get(1)).unwrap_or(f64::NAN)]
}

fn loops_of(x: Option<&Value>) -> Vec<Vec<P2>> {
    jv::arr(x).iter().map(|l| jv::arr(Some(l)).iter().map(|q| p2(Some(q))).collect()).collect()
}

fn pts_json(l: &[P2]) -> Value {
    Value::Array(l.iter().map(|q| jv::pt2(*q)).collect())
}

fn n3(x: f64) -> F {
    F::N(js::fixed_num(x, 3))
}

fn cs(loops: &[Vec<P2>]) -> CrossSection {
    CrossSection::new(loops, FillRule::EvenOdd)
}

/// `formPlaces(sk)`: the points of a sketch that no line, arc or circle uses.
fn form_places(sk: &Value) -> Vec<Value> {
    let mut used: Vec<String> = Vec::new();
    for e in sketch::entities(sk) {
        if jv::is_str(e.get("type"), "point") {
            continue;
        }
        if let Some(m) = e.as_object() {
            for val in m.values() {
                if let Value::String(s) = val {
                    used.push(s.clone());
                }
            }
        }
    }
    sketch::entities(sk)
        .iter()
        .filter(|e| jv::is_str(e.get("type"), "point") && !jv::truthy(e.get("construction")) && !used.contains(&js::str_of(e.get("id"))))
        .cloned()
        .collect()
}

/// `nearestBend(st, panel, q)`: the bend beside a wall that lies nearest the world point q: (bend, d).
fn nearest_bend(st: &Value, panel: &Value, q: V3) -> Option<(Value, f64)> {
    let mut best: Option<(Value, f64)> = None;
    for b in jv::arr(st.get("pieces")) {
        let sec = b.get("sec");
        if !jv::is_str(b.get("k"), "bend")
            || jv::truthy(b.get("virtual"))
            || jv::truthy(sec.and_then(|s| s.get("arc")))
            || (!jv::strict_eq(b.get("parent"), panel.get("id")) && !jv::strict_eq(panel.get("parent"), b.get("id")))
        {
            continue;
        }
        let (o, u, vv) = (v3(sec.and_then(|s| s.get("o"))), v3(sec.and_then(|s| s.get("u"))), v3(sec.and_then(|s| s.get("v"))));
        let (r3, theta) = (jv::n(b, "r3"), jv::n(b, "theta"));
        let d = if jv::strict_eq(b.get("parent"), panel.get("id")) {
            js::abs(v::dot(v::sub(q, o), u))
        } else {
            let pp = v::add(o, v::add(v::mul(u, r3 * js::sin(theta)), v::mul(vv, r3 - r3 * js::cos(theta))));
            js::abs(v::dot(v::sub(q, pp), v::add(v::mul(u, js::cos(theta)), v::mul(vv, js::sin(theta)))))
        };
        if best.as_ref().is_none_or(|(_, bd)| d < *bd) {
            best = Some((b.clone(), d));
        }
    }
    best
}

const BEND_FORM_TYPES: [&str; 5] = ["sheetflange", "sheetmiter", "sheetcontour", "sheetbend", "sheetconvert"];

/// `bendWalls(ctx, st, bend)`: does a shape take this bend (its parent and its leg are both walls)?
fn bend_takes_forms(ctx: &Ctx, st: &Value, bend: &Value) -> bool {
    let made = ctx.feature(&js::str_of(bend.get("fid")));
    let Some(made) = made else { return false };
    if jv::truthy(bend.get("virtual"))
        || jv::truthy(bend.get("sec").and_then(|s| s.get("arc")))
        || !BEND_FORM_TYPES.contains(&jv::s(made, "type"))
    {
        return false;
    }
    let pieces = jv::arr(st.get("pieces"));
    let parent = pieces.iter().find(|p| jv::strict_eq(p.get("id"), bend.get("parent")));
    let leg = pieces.iter().find(|p| jv::is_str(p.get("k"), "panel") && jv::strict_eq(p.get("parent"), bend.get("id")));
    parent.is_some_and(|p| jv::is_str(p.get("k"), "panel")) && leg.is_some()
}

/// `bendUnder(ctx, st, w, tol)`: is the world point w (on a wall's plane) on a bend's flat strip?
fn bend_under(ctx: &Ctx, st: &Value, w: V3, tol: f64) -> bool {
    let th = jv::n(st, "t");
    let pieces = jv::arr(st.get("pieces"));
    for bend in pieces {
        if !jv::is_str(bend.get("k"), "bend") || !bend_takes_forms(ctx, st, bend) {
            continue;
        }
        let Some(parent) = pieces.iter().find(|p| jv::strict_eq(p.get("id"), bend.get("parent"))) else { continue };
        let l = panel_local(parent, w);
        if !(js::abs(l[2]) <= tol || js::abs(l[2] - th) <= tol) {
            continue;
        }
        let q = crate::sheet_mesh::panel_flat(parent, l[0], l[1]);
        let fm = bend.get("fm");
        let (fo, fs, fd) = (p2(fm.and_then(|f| f.get("fo"))), p2(fm.and_then(|f| f.get("fs"))), p2(fm.and_then(|f| f.get("fd"))));
        let (dx, dy) = (q[0] - fo[0], q[1] - fo[1]);
        let det = fs[0] * fd[1] - fs[1] * fd[0];
        let s = (dx * fd[1] - dy * fd[0]) / det;
        let d = (fs[0] * dy - fs[1] * dx) / det;
        if d >= 0.0 && d <= jv::n(bend, "ba") && s >= jv::n(bend, "s0") && s <= jv::n(bend, "s1") {
            return true;
        }
    }
    false
}

/// `fillOf(cs, M)`: the triangles (as corner triples) that fill the loops of a cross-section.
fn fill_of(c: &CrossSection) -> Value {
    let loops = c.to_polygons();
    if loops.is_empty() {
        return Value::Array(Vec::new());
    }
    let flat: Vec<P2> = loops.iter().flatten().copied().collect();
    let tris = cc_manifold::triangulate_polys(&loops).unwrap_or_default();
    Value::Array(
        tris.iter()
            .map(|tr| Value::Array(tr.iter().map(|k| jv::pt2(flat.get(*k as usize).copied().unwrap_or([f64::NAN; 2]))).collect()))
            .collect(),
    )
}

/// `withoutPunchBody(ctx, from)`: the body of this part a punch was copied from, left out of the sheet.
fn without_punch_body(ctx: &mut Ctx, from: Option<&Value>) -> Option<kernel::H> {
    let from = from.filter(|x| jv::truthy(Some(x)))?;
    let body = ctx.body.clone()?;
    let parts: Vec<kernel::H> = body.decompose().into_iter().map(|m| ctx.t(m)).collect();
    if parts.len() < 2 {
        return None;
    }
    let (fmin, fmax) = (v3(from.get("min")), v3(from.get("max")));
    let same = |m: &kernel::H| {
        let (mn, mx) = m.bounding_box();
        (0..3).all(|k| js::abs(mn[k] - fmin[k]) < 1e-2 && js::abs(mx[k] - fmax[k]) < 1e-2)
    };
    let keep: Vec<kernel::H> = parts.iter().filter(|m| !same(m)).cloned().collect();
    if keep.len() == parts.len() || keep.is_empty() {
        return None;
    }
    if keep.len() == 1 {
        return keep.into_iter().next();
    }
    let list: Vec<Manifold> = keep.iter().map(|m| (**m).clone()).collect();
    Some(ctx.t(Manifold::union(&list)))
}

/// The entries a feature adds to a panel's `forms`, by panel id.
fn with_forms(st: &mut Value, made: &[(String, Vec<Value>)]) {
    let mapped: Vec<Value> = jv::arr(st.get("pieces"))
        .iter()
        .map(|p| {
            let id = js::str_of(p.get("id"));
            match made.iter().find(|(k, _)| *k == id) {
                Some((_, list)) => {
                    let mut q = p.clone();
                    let mut forms: Vec<Value> = jv::arr(p.get("forms")).to_vec();
                    forms.extend(list.iter().cloned());
                    jv::set(&mut q, "forms", Value::Array(forms));
                    q
                }
                None => p.clone(),
            }
        })
        .collect();
    jv::set(st, "pieces", Value::Array(mapped));
}

/// `FEATURES.sheetform`.
pub fn sheet_form(f0: &Value, ctx: &mut Ctx) -> FR<Out> {
    let st0 = state_for_ctx(ctx, f0)?;
    let mut ed = edit(&st0, f0);
    let name = js::str_of(f0.get("name"));
    if jv::is_str(f0.get("place"), "bend") {
        return form_on_bend(f0, ctx, &ed.st);
    }
    need_body(ctx)?;
    let (sk, frame) = {
        let (_, sk, frame) = kernel::sketch_of(ctx, &js::str_of(f0.get("sketch")))?;
        (sk, frame)
    };
    let th = jv::n(&ed.st, "t");
    let res = ctx.resolution_or64();
    let mut f = f0.clone();
    if jv::is_str(f0.get("shape"), "own") && jv::truthy(f0.get("outline")) {
        // 0.16: the outline of a shape of your own: the one closed loop of another sketch, about that sketch's origin
        let (_, osk, _) = kernel::sketch_of(ctx, &js::str_of(f0.get("outline")))?;
        match sketch::profile(&osk, res) {
            Err(e) => return Err(e.error),
            Ok(pr) => {
                if pr.loops.is_empty() {
                    return Err(t("sheet.form.err.own_none", &[]));
                }
                if pr.loops.len() > 1 {
                    return Err(t("sheet.form.err.own_inner", &[]));
                }
                jv::set(&mut f, "loops", Value::Array(vec![pts_json(&pr.loops[0])]));
            }
        }
    }
    if let Some(bad) = form_size_problem(&f, th) {
        return Err(bad);
    }
    let places = form_places(&sk);
    if places.is_empty() {
        return Err(t("sheet.form.err.no_points", &[]));
    }
    if places.len() > FORM_MAX {
        return Err(t("sheet.form.err.many", &[("max", F::N(js::f(FORM_MAX)))]));
    }
    let tol = 1e-3 * js::max(1.0, size_of(&ed.st) / 100.0);
    let shape = js::str_of(f.get("shape"));
    let turns = TURNS_017.contains(&shape.as_str());
    let mut tools_by: HashMap<&str, crate::sheet_form::FormTools> = HashMap::new();
    let mut adds: Vec<Tool> = Vec::new();
    let mut cuts: Vec<Tool> = Vec::new();
    let mut made: Vec<(String, Vec<Value>)> = Vec::new();
    let fid = jv::s(&f, "id").to_string();
    let pieces: Vec<Value> = jv::arr(ed.st.get("pieces")).to_vec();
    for (i, pl) in places.iter().enumerate() {
        let tag = if places.len() > 1 { format!("{name} {}", i + 1) } else { name.clone() };
        let w = v::to_world(&frame, jv::n(pl, "x"), jv::n(pl, "y"));
        let mut panel: Option<(Value, bool)> = None;
        for pc in &pieces {
            if !jv::is_str(pc.get("k"), "panel") || js::abs(js::abs(v::dot(v3(pc.get("nB")), frame.n)) - 1.0) > 1e-5 {
                continue;
            }
            let l = panel_local(pc, w);
            let (a, b) = (js::abs(l[2]) <= tol, js::abs(l[2] - th) <= tol);
            if (a || b) && sketch::inside_loops(&loops_of(pc.get("region")), [l[0], l[1]]) {
                panel = Some((pc.clone(), a));
                break;
            }
        }
        let Some((panel, on_a)) = panel else {
            if bend_under(ctx, &ed.st, w, tol) {
                return Err(on_bend_waits(&name));
            }
            return Err(t("sheet.form.err.off_wall", &[("n", F::N(js::f(i + 1))), ("name", F::S(name.clone()))]));
        };
        let nb = v3(panel.get("nB"));
        let raise = v::mul(nb, (if on_a { -1.0 } else { 1.0 }) * (if jv::truthy(f.get("flip")) { -1.0 } else { 1.0 }));
        let sgn = if v::dot(raise, nb) > 0.0 { 1.0 } else { -1.0 };
        let ang = (if turns { jv::n(&f, "angle") } else { 0.0 }) * core::f64::consts::PI / 180.0;
        // the form's +y is the sketch's +y turned by `angle`
        let yv = v::norm(v::add(v::mul(frame.x, -js::sin(ang)), v::mul(frame.y, js::cos(ang))));
        let xv = v::cross(yv, raise);
        let l0 = panel_local(&panel, w);
        let centre = [l0[0], l0[1]];
        // the back face (the one the shape does not rise from) is where the tools start
        let origin = v::add(w, v::mul(nb, if sgn > 0.0 { -l0[2] } else { th - l0[2] }));
        let mirrored = shape == "own" && v::dot(raise, frame.n) < 0.0;
        let mut fm = f.clone();
        if mirrored {
            let lp0: Vec<P2> = loops_of(f.get("loops")).into_iter().next().unwrap_or_default();
            let rev: Vec<P2> = lp0.iter().rev().map(|q| [-q[0], q[1]]).collect();
            jv::set(&mut fm, "loops", Value::Array(vec![pts_json(&rev)]));
        }
        let key = if mirrored { "m" } else { "p" };
        if !tools_by.contains_key(key) {
            match form_tools(&fm, th, res, 0.0) {
                Ok(tl) => {
                    tools_by.insert(key, tl);
                }
                Err(e) => return Err(e),
            }
        }
        let Some(tools) = tools_by.get(key) else { return Err(String::new()) };
        let mut fm0 = fm.clone();
        jv::set(&mut fm0, "angle", jv::num(0.0));
        let fp0 = form_footprint(&fm0, [0.0, 0.0], res, th);
        let to_panel = |q: P2| -> P2 {
            let l = panel_local(&panel, v::add(w, v::add(v::mul(xv, q[0]), v::mul(yv, q[1]))));
            [l[0], l[1]]
        };
        let loop0: Vec<P2> =
            loops_of(Some(&Value::Array(vec![fp0.get("loop").cloned().unwrap_or(Value::Null)]))).into_iter().next().unwrap_or_default();
        let lp = ccw(&loop0.iter().map(|q| to_panel(*q)).collect::<Vec<_>>());
        let fp = form_footprint(&fm, [0.0, 0.0], res, th);
        let around = cs(std::slice::from_ref(&lp)).offset(
            th,
            JoinType::Round,
            2.0,
            i32::try_from(js::i64_of(js::max(16.0, res / 2.0))).unwrap_or(16),
        );
        // 1) the wall must be whole, clear of the edges and bends, within the footprint and the thickness
        let mut wall = loops_of(panel.get("region"));
        for c in jv::arr(panel.get("clips")) {
            wall = clip_loops(&wall, jv::n(c, "na"), jv::n(c, "nb"), jv::n(c, "c"));
        }
        let wall_cs = cs(&wall);
        let outside = around.subtract(&wall_cs);
        if outside.area() > 1e-6 * js::max(1.0, around.area()) {
            let nbend = nearest_bend(&ed.st, &panel, w);
            let need = jv::n(&fp, "reach") + th;
            if let Some((b, d)) = nbend {
                if d < need + 1e-6 {
                    return Err(t(
                        "sheet.form.err.near_bend",
                        &[
                            ("n", F::N(js::f(i + 1))),
                            ("name", F::S(name.clone())),
                            ("bend", F::S(js::str_of(b.get("bendName")))),
                            ("have", n3(d)),
                            ("need", n3(need)),
                        ],
                    ));
                }
            }
            return Err(t("sheet.form.err.near_edge", &[("n", F::N(js::f(i + 1))), ("name", F::S(name.clone())), ("need", n3(need))]));
        }
        // 2) no other shape in the way (footprint plus the thickness)
        let pid = js::str_of(panel.get("id"));
        let mut others: Vec<Value> = jv::arr(panel.get("forms")).to_vec();
        if let Some((_, l)) = made.iter().find(|(k, _)| *k == pid) {
            others.extend(l.iter().cloned());
        }
        for o in &others {
            let ol = loops_of(Some(&Value::Array(vec![o.get("outline").cloned().unwrap_or(Value::Null)])));
            let oc = cs(&[ccw(ol.first().map_or(&[][..], |l| l.as_slice()))]);
            if around.intersect(&oc).area() > 1e-9 {
                return Err(t(
                    "sheet.form.err.other",
                    &[("n", F::N(js::f(i + 1))), ("name", F::S(name.clone())), ("other", F::S(js::str_of(o.get("name"))))],
                ));
            }
        }
        // 3) and no hole or cut: the metal there is the whole wall
        let slab_m = slab(ctx, &panel, &around, 0.0, th);
        let body = ctx.body.clone().ok_or_else(|| t("sheet.err.no_body", &[]))?;
        let inter = ctx.t(body.intersect(&slab_m));
        if inter.volume() < slab_m.volume() * (1.0 - 2e-4) {
            return Err(t("sheet.form.err.hole", &[("n", F::N(js::f(i + 1))), ("name", F::S(name.clone()))]));
        }
        let mat = v::basis_matrix(xv, yv, raise, origin);
        let surfs = || Some(Value::Array(vec![kernel::surf_other(&format!("{fid}.form:{i}"))]));
        let m = ctx.t(kernel::xf(&tools.add, &mat));
        adds.push(Tool { m, op: "add".into(), surfs: surfs() });
        let m = ctx.t(kernel::xf(&tools.cut, &mat));
        cuts.push(Tool { m, op: "cut".into(), surfs: surfs() });
        for extra in [&tools.slit, &tools.cut2].into_iter().flatten() {
            let m = ctx.t(kernel::xf(extra, &mat));
            cuts.push(Tool { m, op: "cut".into(), surfs: surfs() });
        }
        let mut body_fill: Option<Value> = None;
        if shape == "body" {
            // what face A no longer shows: the punch's outline, and on the raised side the grown shell's too
            let mut area = cs(std::slice::from_ref(&lp));
            if sgn < 0.0 {
                let mut list = vec![area.clone()];
                for p in tools.add.slice(th + 1e-5).to_polygons() {
                    let pl2: Vec<P2> = p.iter().map(|q| to_panel(*q)).collect();
                    list.push(cs(&[ccw(&pl2)]));
                }
                area = CrossSection::batch_boolean(&list, OpType::Add);
            }
            body_fill = Some(fill_of(&area));
        }
        let mut entry = jv::obj(vec![]);
        if let Some(bf) = &body_fill {
            jv::set(&mut entry, "fill", bf.clone());
        }
        let circle = fp.get("circle").filter(|c| jv::truthy(Some(c)));
        jv::set(&mut entry, "id", format!("{fid}.{i}").into());
        jv::set(&mut entry, "fid", fid.clone().into());
        jv::set(&mut entry, "name", tag.clone().into());
        jv::set(&mut entry, "shape", shape.clone().into());
        jv::set(&mut entry, "centre", jv::pt2(centre));
        jv::set(&mut entry, "outline", pts_json(&lp));
        jv::set(
            &mut entry,
            "circle",
            match circle {
                Some(c) => jv::obj(vec![("c", jv::pt2(centre)), ("r", c.get("r").cloned().unwrap_or(Value::Null))]),
                None => Value::Null,
            },
        );
        jv::set(&mut entry, "angle", jv::num(if turns { jv::n(&f, "angle") } else { 0.0 }));
        jv::set(&mut entry, "up", (sgn < 0.0).into());
        let segs = |key: &str| -> Option<Value> {
            fp0.get(key).filter(|x| jv::truthy(Some(x))).map(|x| {
                Value::Array(
                    jv::arr(Some(x))
                        .iter()
                        .map(|sg| Value::Array(jv::arr(Some(sg)).iter().map(|q| jv::pt2(to_panel(p2(Some(q))))).collect()))
                        .collect(),
                )
            })
        };
        if let Some(c) = segs("cuts") {
            jv::set(&mut entry, "cuts", c);
        }
        if let Some(c) = segs("marks") {
            jv::set(&mut entry, "marks", c);
        }
        if let Some(tabs) = fp0.get("tabs").filter(|x| jv::truthy(Some(x))) {
            jv::set(&mut entry, "tabs", Value::Array(jv::arr(Some(tabs)).iter().map(|q| jv::pt2(to_panel(p2(Some(q))))).collect()));
        }
        if let Some(fl) = fp0.get("fill").filter(|x| jv::truthy(Some(x))) {
            let tr: Vec<Value> = jv::arr(Some(fl))
                .iter()
                .map(|t3| Value::Array(jv::arr(Some(t3)).iter().map(|q| jv::pt2(to_panel(p2(Some(q))))).collect()))
                .collect();
            jv::set(&mut entry, "fill", Value::Array(tr));
        }
        if let Some(h) = fp0.get("hole").filter(|x| jv::truthy(Some(x))) {
            jv::set(
                &mut entry,
                "hole",
                jv::obj(vec![("c", jv::pt2(to_panel(p2(h.get("c"))))), ("r", h.get("r").cloned().unwrap_or(Value::Null))]),
            );
        }
        match made.iter_mut().find(|(k, _)| *k == pid) {
            Some((_, l)) => l.push(entry),
            None => made.push((pid, vec![entry])),
        }
    }
    with_forms(&mut ed.st, &made);
    let body = if shape == "body" { without_punch_body(ctx, f.get("punch").and_then(|p| p.get("from"))) } else { None };
    ctx.sheetmetal.set(jv::s(&f, "id"), ed.plain());
    let mut all = adds;
    all.extend(cuts);
    Ok(Out { tools: Some(all), info: Some(jv::obj(vec![("forms", jv::num(js::f(places.len())))])), body, ..Out::default() })
}

fn on_bend_waits(name: &str) -> String {
    form_words("sheet.form.err.bend_wall", &[("name", F::S(name.to_string())), ("wall", F::S(name.to_string()))])
}

/// `formOnBend` (Place = On a bend): the checks that come before the shape is pressed round the bend.
fn form_on_bend(f: &Value, ctx: &mut Ctx, st: &Value) -> FR<Out> {
    need_body(ctx)?;
    if let Some(bad) = form_size_problem(f, jv::n(st, "t")) {
        return Err(bad);
    }
    let name = js::str_of(f.get("name"));
    let Some(bref) = f.get("bend").and_then(Value::as_str).filter(|s| !s.is_empty()) else {
        return Err(form_words("sheet.form.err.bend_pick", &[("name", F::S(name))]));
    };
    let cut = bref.rfind('.').unwrap_or(0);
    let (fid, k) = (&bref[..cut], bref[cut + 1..].trim().parse::<f64>().unwrap_or(f64::NAN));
    let bend = jv::arr(st.get("pieces"))
        .iter()
        .filter(|p| jv::is_str(p.get("k"), "bend") && jv::is_str(p.get("fid"), fid))
        .nth(if k >= 0.0 && k.fract() == 0.0 { js::usize_of(js::i64_of(k)) } else { usize::MAX });
    if bend.is_none() {
        return Err(form_words("sheet.form.err.bend_gone", &[("name", F::S(name))]));
    }
    Err(on_bend_waits(&name))
}
