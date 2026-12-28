//! sheet-mesh.js — `FEATURES.sheetbend` and `FEATURES.sheetjog` (0.14 MW.277 and 0.16): the sheet bent along a drawn line,
//! as one bend, as a row of small bends (a `bump`), or as a jog (two bends back to back); the helpers they are made of are
//! `stripAcross`, `bothSides`, `join`, `splitBend`, `splitState`, `splitRow` and `bumpRow`.

use crate::i18n::{F, t};
use crate::js;
use crate::jv;
use crate::kernel::{self, Ctx, FR, Out};
use crate::meshfaces;
use crate::sheet_mesh::{DEG, RMIN, allowance, bend_of, edit, flat_of, lin_of, panel_point, seg_count, state_for_ctx};
use crate::sheet_rip_mesh::{SheetLine, sheet_line};
use crate::spline::P2;
use crate::vec::{self as v, M4, V3};
use cc_manifold::{CrossSection, Manifold};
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

/// The line a bend is made along: the panel, a point `p` of it on face `v`, the way into the metal `v` and the side that moves `u`.
#[derive(Clone)]
pub struct Line {
    pub panel: Value,
    pub p: V3,
    pub u: V3,
    pub v: V3,
}

impl From<SheetLine> for Line {
    fn from(s: SheetLine) -> Line {
        Line { panel: s.panel, p: s.p, u: s.u, v: s.v }
    }
}

struct Strip {
    e: V3,
    s: V3,
    box_: Manifold,
    cs: CrossSection,
    s_lo: f64,
    s_hi: f64,
    from_local: M4,
}

/// `stripAcross(ctx, st, line, d0, len, words)`: the strip `d0 … d0 + len` of the body across the line; the sheet must have
/// straight sides over all of it, else `words()` is the refusal.
fn strip_across(ctx: &mut Ctx, st: &Value, line: &Line, d0: f64, len: f64, words: &dyn Fn() -> String) -> FR<Strip> {
    let th = jv::n(st, "t");
    let (u, vv) = (line.u, line.v);
    let e = v::cross(u, vv);
    let s = v::add(line.p, v::mul(u, d0));
    let corners: Vec<f64> = loops_of(line.panel.get("region"))
        .iter()
        .flatten()
        .map(|q| v::dot(v::sub(panel_point(&line.panel, q[0], q[1], 0.0), line.p), e))
        .collect();
    let margin = 1e-3 * js::max(1.0, th);
    let (s_lo, s_hi) = (js::min_of(corners.clone()) - margin, js::max_of(corners) + margin);
    let slab = 1e-3 * js::max(1.0, th);
    let Some(body) = ctx.body.clone() else { return Err(t("sheet.err.no_body", &[])) };
    // local frame (X, Y, Z) = (height along v, along the line, across the bend)
    let to_local: M4 =
        [vv[0], e[0], u[0], 0.0, vv[1], e[1], u[1], 0.0, vv[2], e[2], u[2], 0.0, -v::dot(s, vv), -v::dot(s, e), -v::dot(s, u), 1.0];
    let from_local = v::basis_matrix(vv, e, u, s);
    let cube = ctx.t(Manifold::cube([th + 2.0 * slab, s_hi - s_lo, len], false));
    let moved = ctx.t(cube.translate([-th - slab, s_lo, 0.0]));
    let box_ = kernel::xf(&moved, &from_local);
    let box_h = ctx.t(box_.clone());
    let strip = ctx.t(body.intersect(&box_h));
    if strip.is_empty() {
        return Err(t("sheet.line.err.crosses", &[]));
    }
    let local = ctx.t(kernel::xf(&strip, &to_local));
    let cs = local.slice(len * 2e-3);
    let cs2 = local.slice(len * (1.0 - 2e-3));
    let area = cs.area();
    let diff = cs.subtract(&cs2).area() + cs2.subtract(&cs).area();
    if !(area > 1e-9) || diff > 1e-4 * area || (local.volume() - area * len).abs() > 1e-4 * area * len {
        return Err(words());
    }
    Ok(Strip { e, s, box_, cs, s_lo, s_hi, from_local })
}

/// `bothSides(ctx, st, line, { rest, e, S, len, sLo, sHi })`: what is left of the body with the strip taken out: the pieces
/// that stay and the pieces beyond it, which turn.
fn both_sides(ctx: &mut Ctx, st: &Value, line: &Line, rest: &Manifold, sp: &Strip, len: f64) -> FR<(Vec<Manifold>, Vec<Manifold>)> {
    let th = jv::n(st, "t");
    let (u, vv) = (line.u, line.v);
    let comps = rest.decompose();
    let mut fixed = Vec::new();
    let mut moved = Vec::new();
    let tol = 2e-3 * js::max(1.0, th);
    for m in comps {
        let gm = m.get_mesh();
        let np = usize::try_from(gm.num_prop).unwrap_or(3).max(3);
        let (mut near, mut far_side) = (false, false);
        let mut i = 0usize;
        while let Some(c) = gm.vert_properties.get(i..i + 3) {
            let q = v::sub([f64::from(c[0]), f64::from(c[1]), f64::from(c[2])], sp.s);
            i += np;
            let (h, s, d) = (v::dot(q, vv), v::dot(q, sp.e), v::dot(q, u));
            if h < -th - tol || h > tol || s < sp.s_lo - tol || s > sp.s_hi + tol {
                continue;
            }
            if d.abs() <= tol {
                near = true;
            }
            if (d - len).abs() <= tol {
                far_side = true;
            }
        }
        if near && far_side {
            return Err(t("sheet.line.err.loop", &[]));
        }
        let _ = ctx.t(m.clone());
        if far_side { moved.push(m) } else { fixed.push(m) }
    }
    if moved.is_empty() || fixed.is_empty() {
        return Err(t("sheet.line.err.crosses", &[]));
    }
    Ok((fixed, moved))
}

/// `join(ctx, f, fixed, bendM, moved, M4)`: the fixed pieces, the bent metal and the turned pieces, one body again.
fn join(ctx: &mut Ctx, origins: &mut Vec<i32>, fixed: &[Manifold], bend_m: &Manifold, moved: &[Manifold], m4: &M4) -> FR<()> {
    // what turns: one body again under its own id, with its faces' surfaces turned along with it
    let moving_old = match moved {
        [one] => one.clone(),
        _ => Manifold::compose(moved),
    };
    let mut surfs: Vec<Value> = Vec::new();
    let mut seen: Vec<u32> = Vec::new();
    for id in &moving_old.get_mesh().run_original_id {
        if seen.contains(id) {
            continue;
        }
        seen.push(*id);
        if let Some(Value::Array(a)) = ctx.tool_surfs.get(&id.cast_signed()) {
            surfs.extend(a.iter().cloned());
        }
    }
    let orig = ctx.t(moving_old.as_original());
    let moving = ctx.t(kernel::xf(&orig, m4));
    // JS quirk (defect): the turned body is a transform node, whose originalID() is -1, so its surfaces are filed under -1 and
    // the turned faces stay unnamed
    let moving_id = moving.original_id();
    ctx.tool_surfs.insert(moving_id, meshfaces::move_surfs(Some(&Value::Array(surfs)), m4, ""));
    origins.push(moving_id);
    let mut all: Vec<Manifold> = fixed.to_vec();
    all.push(bend_m.clone());
    all.push((*moving).clone());
    let next = ctx.t(Manifold::union(&all));
    if next.status() != cc_manifold::Status::NoError || next.is_empty() {
        return Err(t("sheet.err.build", &[]));
    }
    ctx.body = Some(next);
    Ok(())
}

/// What a split leaves: the far half of the panel and the turn.
struct Split {
    far: Value,
    m4: M4,
}

struct SplitArgs<'a> {
    s: V3,
    e: V3,
    len: f64,
    theta: f64,
    r: f64,
    r3: f64,
    al: &'a Value,
    nseg: f64,
    name: String,
    m4: M4,
    bb: ([f64; 2], [f64; 2]),
}

/// `splitState(f, st, line, {...})`: the sheet's own record of one bend: the panel is cut in two at the strip, and everything
/// hanging beyond it turns too.
fn split_state(f: &Value, ed: &mut crate::sheet_mesh::Edit, line: &Line, a: &SplitArgs) -> FR<Split> {
    let th = jv::n(&ed.st, "t");
    let panel = &line.panel;
    let (u, vv) = (line.u, line.v);
    let (s, e, len, m4) = (a.s, a.e, a.len, &a.m4);
    let (px, py, po) = (v3(panel.get("x")), v3(panel.get("y")), v3(panel.get("o")));
    let nu = [v::dot(u, px), v::dot(u, py)];
    let c0 = v::dot(v::sub(po, s), u);
    let region = loops_of(panel.get("region"));
    let keep_region = crate::sheet_mesh::clip_loops(&region, nu[0], nu[1], -c0);
    let go_region = crate::sheet_mesh::clip_loops(&region, -nu[0], -nu[1], c0 - len);
    if keep_region.is_empty() || go_region.is_empty() {
        return Err(t("sheet.line.err.crosses", &[]));
    }
    let is_moving = |pt: V3| v::dot(v::sub(pt, s), u) > len / 2.0;
    let pieces: Vec<Value> = jv::arr(ed.st.get("pieces")).to_vec();
    let pid = js::str_of(panel.get("id"));
    // links: id → [(neighbour id, j)]
    let mut links: Vec<(String, Vec<(String, Value)>)> = pieces.iter().map(|p| (js::str_of(p.get("id")), Vec::new())).collect();
    for p in &pieces {
        let parent = p.get("parent").filter(|x| jv::truthy(Some(x))).map(|x| js::str_of(Some(x)));
        let Some(parent) = parent else { continue };
        let pj = p.get("j").cloned().unwrap_or(Value::Null);
        let id = js::str_of(p.get("id"));
        if let Some(l) = links.iter_mut().find(|(k, _)| *k == parent) {
            l.1.push((id.clone(), pj.clone()));
            if let Some(m) = links.iter_mut().find(|(k, _)| *k == id) {
                m.1.push((parent.clone(), pj));
            }
        }
    }
    let mut turn_set: Vec<String> = Vec::new();
    fn walk(id: &str, panel_id: &str, links: &[(String, Vec<(String, Value)>)], turn: &mut Vec<String>) {
        if id == panel_id || turn.iter().any(|x| x == id) {
            return;
        }
        turn.push(id.to_string());
        if let Some((_, l)) = links.iter().find(|(k, _)| k == id) {
            for (n2, _) in l {
                walk(n2, panel_id, links, turn);
            }
        }
    }
    let turned_neighbours: Vec<String> = links
        .iter()
        .find(|(k, _)| *k == pid)
        .map(|(_, l)| l.iter().filter(|(_, j)| jv::truthy(Some(j)) && is_moving(v3(Some(j)))).map(|(id, _)| id.clone()).collect())
        .unwrap_or_default();
    for n in &turned_neighbours {
        walk(n, &pid, &links, &mut turn_set);
    }
    let pt = |q: V3| v::apply_mat(m4, q);
    let dr = |q: V3| v::apply_dir(m4, q);
    let turned = |p: &Value| -> Value {
        let mut q = p.clone();
        if jv::truthy(p.get("j")) {
            jv::set(&mut q, "j", jv::pt3(pt(v3(p.get("j")))));
        }
        if jv::is_str(p.get("k"), "panel") {
            jv::set(&mut q, "o", jv::pt3(pt(v3(p.get("o")))));
            jv::set(&mut q, "x", jv::pt3(dr(v3(p.get("x")))));
            jv::set(&mut q, "y", jv::pt3(dr(v3(p.get("y")))));
            jv::set(&mut q, "nB", jv::pt3(dr(v3(p.get("nB")))));
        } else {
            let sec = p.get("sec").cloned().unwrap_or(Value::Null);
            let ns = if jv::truthy(sec.get("arc")) {
                let mut x = sec.clone();
                jv::set(&mut x, "o", jv::pt3(pt(v3(sec.get("o")))));
                jv::set(&mut x, "v", jv::pt3(dr(v3(sec.get("v")))));
                jv::set(&mut x, "a0", jv::pt3(dr(v3(sec.get("a0")))));
                x
            } else {
                jv::obj(vec![
                    ("o", jv::pt3(pt(v3(sec.get("o"))))),
                    ("e", jv::pt3(dr(v3(sec.get("e"))))),
                    ("u", jv::pt3(dr(v3(sec.get("u"))))),
                    ("v", jv::pt3(dr(v3(sec.get("v"))))),
                ])
            };
            jv::set(&mut q, "sec", ns);
        }
        q
    };
    let mapped: Vec<Value> = pieces
        .iter()
        .map(|p| {
            let id = js::str_of(p.get("id"));
            if turn_set.contains(&id) {
                turned(p)
            } else if id == pid {
                let mut q = p.clone();
                jv::set(&mut q, "region", loops_json(&keep_region));
                q
            } else {
                p.clone()
            }
        })
        .collect();
    jv::set(&mut ed.st, "pieces", Value::Array(mapped));
    let a_is_v = v::dot(vv, v3(panel.get("nB"))) < 0.0;
    let sa = if a_is_v { s } else { v::sub(s, v::mul(vv, th)) };
    let sm = (a.bb.0[1] + a.bb.1[1]) / 2.0;
    let al = a.al;
    let bend = ed.add(&jv::obj(vec![
        ("k", "bend".into()),
        ("parent", panel.get("id").cloned().unwrap_or(Value::Null)),
        ("j", jv::pt3(v::add(s, v::mul(e, sm)))),
        ("sec", jv::obj(vec![("o", jv::pt3(s)), ("e", jv::pt3(e)), ("u", jv::pt3(u)), ("v", jv::pt3(vv))])),
        ("r3", jv::num(a.r3)),
        ("r", jv::num(a.r)),
        ("theta", jv::num(a.theta)),
        ("aIsV", a_is_v.into()),
        ("ba", jv::num(len)),
        ("deduction", al.get("deduction").cloned().unwrap_or(Value::Null)),
        ("from", al.get("from").cloned().unwrap_or(Value::Null)),
        ("s0", jv::num(a.bb.0[1])),
        ("s1", jv::num(a.bb.1[1])),
        ("fm", jv::obj(vec![("fo", jv::pt2(flat_of(panel, sa))), ("fs", jv::pt2(lin_of(panel, e))), ("fd", jv::pt2(lin_of(panel, u)))])),
        ("nseg", jv::num(a.nseg)),
        ("up", matches!(panel.get("aUp"), Some(Value::Bool(b)) if *b == a_is_v).into()),
        ("bendName", a.name.clone().into()),
        ("fid", f.get("id").cloned().unwrap_or(Value::Null)),
    ]));
    let mut half = jv::obj(vec![]);
    let mut gp = panel.clone();
    jv::set(&mut gp, "region", loops_json(&go_region));
    let tg = turned(&gp);
    if let Value::Object(mm) = &tg {
        for (k, val) in mm {
            if k != "id" && k != "feat" {
                jv::set(&mut half, k, val.clone());
            }
        }
    }
    jv::set(&mut half, "parent", bend.get("id").cloned().unwrap_or(Value::Null));
    jv::set(&mut half, "j", jv::pt3(pt(v::add(v::add(s, v::mul(e, sm)), v::mul(u, len)))));
    let far = ed.add(&half);
    let far_id = js::str_of(far.get("id"));
    // what hung on the cut panel beyond the bend now hangs on the far half
    let remapped: Vec<Value> = jv::arr(ed.st.get("pieces"))
        .iter()
        .map(|p| {
            if turned_neighbours.contains(&js::str_of(p.get("id"))) && jv::is_str(p.get("parent"), &pid) {
                let mut q = p.clone();
                jv::set(&mut q, "parent", far_id.clone().into());
                q
            } else {
                p.clone()
            }
        })
        .collect();
    jv::set(&mut ed.st, "pieces", Value::Array(remapped));
    if jv::truthy(panel.get("parent")) && turned_neighbours.contains(&js::str_of(panel.get("parent"))) {
        // the side that turned holds what the panel hung on (Move the other side): the links through the bend turn round
        let was = panel.get("parent").cloned().unwrap_or(Value::Null);
        let was_j =
            if jv::truthy(panel.get("j")) { jv::pt3(pt(v3(panel.get("j")))) } else { panel.get("j").cloned().unwrap_or(Value::Null) };
        let far_j = far.get("j").cloned().unwrap_or(Value::Null);
        let near_j = bend.get("j").cloned().unwrap_or(Value::Null);
        let bend_id = js::str_of(bend.get("id"));
        let swapped: Vec<Value> = jv::arr(ed.st.get("pieces"))
            .iter()
            .map(|p| {
                let id = js::str_of(p.get("id"));
                let mut q = p.clone();
                if id == far_id {
                    jv::set(&mut q, "parent", was.clone());
                    jv::set(&mut q, "j", was_j.clone());
                } else if id == bend_id {
                    jv::set(&mut q, "parent", far_id.clone().into());
                    jv::set(&mut q, "j", far_j.clone());
                } else if id == pid {
                    jv::set(&mut q, "parent", bend_id.clone().into());
                    jv::set(&mut q, "j", near_j.clone());
                }
                q
            })
            .collect();
        jv::set(&mut ed.st, "pieces", Value::Array(swapped));
    }
    let far_piece = jv::arr(ed.st.get("pieces")).iter().find(|p| jv::is_str(p.get("id"), &far_id)).cloned().unwrap_or(Value::Null);
    Ok(Split { far: far_piece, m4: a.m4 })
}

struct SplitBendArgs<'a> {
    d0: f64,
    theta: f64,
    r: f64,
    al: &'a Value,
    name: String,
    tag: &'static str,
}

/// `splitBend(ctx, f, st, line, {...})`: bend the sheet itself: the strip `d0 … d0 + len` across the line through `P` (on
/// face `v`), measured along `u`, is rolled into the bend; what lies beyond it turns with the bend's end.
fn split_bend(
    ctx: &mut Ctx,
    f: &Value,
    ed: &mut crate::sheet_mesh::Edit,
    origins: &mut Vec<i32>,
    line: &Line,
    a: &SplitBendArgs,
) -> FR<Split> {
    let th = jv::n(&ed.st, "t");
    let (u, vv) = (line.u, line.v);
    let r3 = js::max(a.r, RMIN * th);
    let len = jv::n(a.al, "ba");
    let res = ctx.resolution_or64();
    let nseg = seg_count(a.theta, res);
    let words = || t("sheet.line.err.straight_sides", &[("width", F::N(js::fixed_num(len, 3)))]);
    let sp = strip_across(ctx, &ed.st, line, a.d0, len, &words)?;
    let body = ctx.body.clone().ok_or_else(|| t("sheet.err.no_body", &[]))?;
    let box_h = ctx.t(sp.box_.clone());
    let rest = ctx.t(body.subtract(&box_h));
    let (fixed, moved) = both_sides(ctx, &ed.st, line, &rest, &sp, len)?;
    let (e, s) = (sp.e, sp.s);
    let c = v::add(s, v::mul(vv, r3));
    let m4 = v::mat_mul(&v::rotation_about(c, e, a.theta / DEG), &v::translation(v::mul(u, -len)));
    // the strip rolled about the axis, with a hair of straight metal at each end so the three pieces join
    let hair = 5e-5 * js::max(1.0, th);
    let theta = a.theta;
    let roll = move |p: [f64; 3]| -> [f64; 3] {
        let (h, ss, psi) = (p[0], p[1], theta * p[2] / len);
        v::add(v::add(c, v::mul(e, ss)), v::mul(v::sub(v::mul(u, js::sin(psi)), v::mul(vv, js::cos(psi))), r3 - h))
    };
    let ext = ctx.t(kernel::cs_extrude(&sp.cs, len, i32::try_from(js::i64_of(nseg - 1.0)).unwrap_or(0), 0.0, [1.0, 1.0]));
    let sector = ctx.t(ext.warp(&roll));
    let s0e = ctx.t(kernel::cs_extrude(&sp.cs, hair, 0, 0.0, [1.0, 1.0]));
    let s0t = ctx.t(s0e.translate([0.0, 0.0, -hair]));
    let stub0 = ctx.t(kernel::xf(&s0t, &sp.from_local));
    let tan = v::add(v::mul(u, js::cos(a.theta)), v::mul(vv, js::sin(a.theta)));
    let n_end = v::add(v::mul(vv, js::cos(a.theta)), v::mul(u, -js::sin(a.theta)));
    let radial = v::mul(n_end, -1.0);
    let s1e = ctx.t(kernel::cs_extrude(&sp.cs, hair, 0, 0.0, [1.0, 1.0]));
    let stub1 = ctx.t(kernel::xf(&s1e, &v::basis_matrix(n_end, e, tan, v::add(c, v::mul(radial, r3)))));
    let un = ctx.t(Manifold::union(&[(*sector).clone(), (*stub0).clone(), (*stub1).clone()]));
    let bend_m = ctx.t(un.as_original());
    let fid = jv::s(f, "id");
    let nm = |k: &str| format!("{fid}.side:{k}{}", a.tag);
    let bb = sp.cs.bounds();
    let surfs = vec![
        kernel::surf_cylinder(&nm("iarc"), c, e, r3),
        kernel::surf_cylinder(&nm("oarc"), c, e, r3 + th),
        kernel::surf_plane(&nm("cap"), e, v::add(s, v::mul(e, bb.0[1]))),
        kernel::surf_plane(&nm("cap"), e, v::add(s, v::mul(e, bb.1[1]))),
    ];
    let oid = bend_m.get_mesh().run_original_id.first().map_or(-1, |&x| x.cast_signed());
    ctx.tool_surfs.insert(oid, Value::Array(surfs));
    origins.push(oid);
    join(ctx, origins, &fixed, &bend_m, &moved, &m4)?;
    split_state(f, ed, line, &SplitArgs { s, e, len, theta: a.theta, r: a.r, r3, al: a.al, nseg, name: a.name.clone(), m4, bb })
}

/// `bendRadius(f, st)`.
fn bend_radius(f: &Value, st: &Value) -> f64 {
    if jv::nullish(f.get("r")) { jv::n(st, "r") } else { jv::n(f, "r") }
}

fn finish(ctx: &mut Ctx, f: &Value, ed: &crate::sheet_mesh::Edit, warnings: &[String], origins: Vec<i32>) -> Out {
    ctx.sheetmetal.set(jv::s(f, "id"), ed.plain());
    Out { warning: crate::sheet_mesh::join_warnings(warnings), origin_ids: origins, ..Out::default() }
}

/// `FEATURES.sheetbend`.
pub fn sheet_bend(f: &Value, ctx: &mut Ctx) -> FR<Out> {
    let st0 = state_for_ctx(ctx, f)?;
    let mut ed = edit(&st0, f);
    let line: Line = sheet_line(ctx, f, &ed.st)?.into();
    let r = bend_radius(f, &ed.st);
    let theta = jv::n(f, "angle") * DEG;
    let mut warnings: Vec<String> = Vec::new();
    let mut origins: Vec<i32> = Vec::new();
    if jv::truthy(f.get("bump")) {
        bump_row(ctx, f, &mut ed, &mut origins, &line, r, theta, &mut warnings)?;
        return Ok(finish(ctx, f, &ed, &warnings, origins));
    }
    let al = allowance(&ed.st, theta, r, &mut warnings, None);
    let ba = jv::n(&al, "ba");
    split_bend(
        ctx,
        f,
        &mut ed,
        &mut origins,
        &line,
        &SplitBendArgs { d0: -ba / 2.0, theta, r, al: &al, name: js::str_of(f.get("name")), tag: "" },
    )?;
    Ok(finish(ctx, f, &ed, &warnings, origins))
}

/// `FEATURES.sheetjog`: two bends back to back.
pub fn sheet_jog(f: &Value, ctx: &mut Ctx) -> FR<Out> {
    let st0 = state_for_ctx(ctx, f)?;
    let mut ed = edit(&st0, f);
    let line: Line = sheet_line(ctx, f, &ed.st)?.into();
    let r = bend_radius(f, &ed.st);
    let theta = jv::n(f, "angle") * DEG;
    let th = jv::n(&ed.st, "t");
    let r3 = js::max(r, RMIN * th);
    let mut warnings: Vec<String> = Vec::new();
    // offset (between the same faces) = (2r + t)(1 - cos θ) + straight·sin θ
    let straight = (jv::n(f, "offset") - (2.0 * r3 + th) * (1.0 - js::cos(theta))) / js::sin(theta);
    if straight < -1e-9 {
        return Err(t("sheet.jog.err.small", &[("min", F::N(js::fixed_num((2.0 * r3 + th) * (1.0 - js::cos(theta)), 3)))]));
    }
    let al = allowance(&ed.st, theta, r, &mut warnings, None);
    let mut origins: Vec<i32> = Vec::new();
    let name = js::str_of(f.get("name"));
    let one = split_bend(
        ctx,
        f,
        &mut ed,
        &mut origins,
        &line,
        &SplitBendArgs { d0: 0.0, theta, r, al: &al, name: format!("{name} 1"), tag: "" },
    )?;
    let v2 = v::apply_dir(&one.m4, line.v);
    let u2 = v::apply_dir(&one.m4, line.u);
    let p2 = v::sub(v::apply_mat(&one.m4, v::add(line.p, v::mul(line.u, jv::n(&al, "ba")))), v::mul(v2, th));
    let second = Line { panel: one.far, p: p2, u: u2, v: v::mul(v2, -1.0) };
    split_bend(
        ctx,
        f,
        &mut ed,
        &mut origins,
        &second,
        &SplitBendArgs { d0: js::max(0.0, straight), theta, r, al: &al, name: format!("{name} 2"), tag: "2" },
    )?;
    Ok(finish(ctx, f, &ed, &warnings, origins))
}

/// The row of small bends of a bump: `splitRow`.
#[allow(clippy::too_many_arguments)]
fn split_row(
    ctx: &mut Ctx,
    f: &Value,
    ed: &mut crate::sheet_mesh::Edit,
    origins: &mut Vec<i32>,
    line: &Line,
    d0: f64,
    width: f64,
    straight: f64,
    n: usize,
    theta: f64,
    r: f64,
    al: &Value,
) -> FR<()> {
    let th = jv::n(&ed.st, "t");
    let (u, vv) = (line.u, line.v);
    let r3 = js::max(r, RMIN * th);
    let len = jv::n(al, "ba");
    let res = ctx.resolution_or64();
    let nseg = seg_count(theta, res);
    let words = || t("sheet.bump.err.sides", &[("width", F::N(js::fixed_num(width, 3)))]);
    let sp = strip_across(ctx, &ed.st, line, d0, width, &words)?;
    let body = ctx.body.clone().ok_or_else(|| t("sheet.err.no_body", &[]))?;
    let box_h = ctx.t(sp.box_.clone());
    let rest = ctx.t(body.subtract(&box_h));
    let (fixed, moved) = both_sides(ctx, &ed.st, line, &rest, &sp, width)?;
    let (e, s) = (sp.e, sp.s);
    let tan_at = |a: f64| v::add(v::mul(u, js::cos(a)), v::mul(vv, js::sin(a)));
    let up_at = |a: f64| v::add(v::mul(vv, js::cos(a)), v::mul(u, -js::sin(a)));
    let bb = sp.cs.bounds();
    let hair = 5e-5 * js::max(1.0, th);
    let fid = jv::s(f, "id");
    let nm = |k: &str| format!("{fid}.side:{k}");
    let mut surfs = vec![
        kernel::surf_plane(&nm("cap"), e, v::add(s, v::mul(e, bb.0[1]))),
        kernel::surf_plane(&nm("cap"), e, v::add(s, v::mul(e, bb.1[1]))),
    ];
    // stations along face v: where it is and which way the sheet heads there (a hair of straight metal at each end)
    let mut stations: Vec<(V3, f64)> = vec![(v::sub(s, v::mul(u, hair)), 0.0)];
    let mut at = s;
    let mut a = 0.0;
    let nsg = js::usize_of(js::i64_of(nseg));
    for i in 0..n {
        let c = v::add(at, v::mul(up_at(a), r3));
        let tag = if i > 0 { (i + 1).to_string() } else { String::new() };
        for k in 0..=nsg {
            let ak = a + theta * js::f(k) / nseg;
            stations.push((v::sub(c, v::mul(up_at(ak), r3)), ak));
        }
        surfs.push(kernel::surf_cylinder(&nm(&format!("iarc{tag}")), c, e, r3));
        surfs.push(kernel::surf_cylinder(&nm(&format!("oarc{tag}")), c, e, r3 + th));
        a += theta;
        at = v::sub(c, v::mul(up_at(a), r3));
        if i + 1 < n {
            surfs.push(kernel::surf_plane(&nm(&format!("iflat{tag}")), up_at(a), at));
            surfs.push(kernel::surf_plane(&nm(&format!("oflat{tag}")), up_at(a), v::sub(at, v::mul(up_at(a), th))));
            at = v::add(at, v::mul(tan_at(a), straight));
        }
    }
    stations.push((v::add(at, v::mul(tan_at(a), hair)), a));
    let last = stations.len() - 1;
    let shape = move |p: [f64; 3]| -> [f64; 3] {
        let (h, ss) = (p[0], p[1]);
        let idx = js::usize_of(js::i64_of(js::round(p[2]))).min(stations.len().saturating_sub(1));
        let (o, ang) = stations.get(idx).copied().unwrap_or(([f64::NAN; 3], f64::NAN));
        v::add(v::add(o, v::mul(e, ss)), v::mul(up_at(ang), h))
    };
    let ext = ctx.t(kernel::cs_extrude(&sp.cs, js::f(last), i32::try_from(last).unwrap_or(1) - 1, 0.0, [1.0, 1.0]));
    let warped = ctx.t(ext.warp(&shape));
    let row_m = ctx.t(warped.as_original());
    let oid = row_m.get_mesh().run_original_id.first().map_or(-1, |&x| x.cast_signed());
    ctx.tool_surfs.insert(oid, Value::Array(surfs));
    origins.push(oid);
    // the record, bend by bend; `all` is the turns made so far, one after another
    let mut here = line.clone();
    let mut from = d0;
    let mut all: Option<M4> = None;
    let name = js::str_of(f.get("name"));
    for i in 0..n {
        let p0 = v::add(here.p, v::mul(here.u, from));
        let e0 = v::cross(here.u, here.v);
        let c = v::add(p0, v::mul(here.v, r3));
        let m4 = v::mat_mul(&v::rotation_about(c, e0, theta / DEG), &v::translation(v::mul(here.u, -len)));
        let far = split_state(
            f,
            ed,
            &here,
            &SplitArgs { s: p0, e: e0, len, theta, r, r3, al, nseg, name: format!("{name} {}", i + 1), m4, bb: sp.cs.bounds() },
        )?
        .far;
        all = Some(match all {
            Some(x) => v::mat_mul(&m4, &x),
            None => m4,
        });
        here = Line {
            panel: far,
            p: v::apply_mat(&m4, v::add(p0, v::mul(here.u, len))),
            u: v::apply_dir(&m4, here.u),
            v: v::apply_dir(&m4, here.v),
        };
        from = straight;
    }
    let all = all.unwrap_or_else(|| v::translation([0.0, 0.0, 0.0]));
    join(ctx, origins, &fixed, &row_m, &moved, &all)
}

/// `bumpRow(ctx, f, st, line, r, total, warnings)` (0.16): the bend as a row of small bends (`bumpPlan`), centred on the
/// drawn line, each with the sheet's own radius.
#[allow(clippy::too_many_arguments)]
fn bump_row(
    ctx: &mut Ctx,
    f: &Value,
    ed: &mut crate::sheet_mesh::Edit,
    origins: &mut Vec<i32>,
    line: &Line,
    r: f64,
    total: f64,
    warnings: &mut Vec<String>,
) -> FR<()> {
    let th = jv::n(&ed.st, "t");
    let limits = crate::sheet_limits::limits_of(ctx.part);
    let min_flange = jv::n(&crate::sheet_limits::row_of(&limits), "f") * th;
    let bump = f.get("bump").cloned().unwrap_or(Value::Null);
    let spec = crate::sheetmetal::Bump {
        radius: jv::n(&bump, "radius"),
        count: if bump.get("count").is_some() { Some(jv::n(&bump, "count")) } else { None },
        step: jv::n(&bump, "step"),
    };
    let st_ref = ed.st.clone();
    let allow = |a: f64| jv::n(&bend_of(&st_ref, a, r, None), "ba");
    let opts = crate::sheetmetal::BumpOpts { k: jv::n(&st_ref, "k"), min_flange, allow: Some(&allow) };
    let plan = crate::sheetmetal::bump_plan(jv::n(f, "angle"), spec.radius, th, r, &spec, &opts);
    if !jv::is_true(plan.get("ok")) {
        let max = jv::n(&plan, "max");
        let key = if max == 0.0 {
            "sheet.bump.err.none"
        } else if jv::is_str(plan.get("why"), "many") {
            "sheet.bump.err.step"
        } else {
            "sheet.bump.err.flange"
        };
        return Err(t(
            key,
            &[
                ("n", F::N(jv::n(&plan, "n"))),
                ("strip", F::N(js::fixed_num(jv::n(&plan, "strip"), 2))),
                ("min", F::N(js::fixed_num(min_flange, 2))),
                ("max", F::N(max)),
                ("step", F::N(jv::n(&bump, "step"))),
            ],
        ));
    }
    let n = jv::n(&plan, "n");
    let theta = total / n;
    let al = allowance(&ed.st, theta, r, warnings, None);
    let pitch = jv::n(&plan, "pitch");
    let ba = jv::n(&al, "ba");
    let d0 = -(n - 1.0) * pitch / 2.0 - ba / 2.0;
    let width = (n - 1.0) * pitch + ba;
    // the whole row first, and a little past it: a hole or a notch in it, or a sheet that ends inside it, refuses it whole
    let words = || t("sheet.bump.err.sides", &[("width", F::N(js::fixed_num(width, 3)))]);
    strip_across(ctx, &ed.st, line, d0, width + 0.01 * th, &words)?;
    split_row(ctx, f, ed, origins, line, d0, width, jv::n(&plan, "straight"), js::usize_of(js::i64_of(n)), theta, r, &al)
}
