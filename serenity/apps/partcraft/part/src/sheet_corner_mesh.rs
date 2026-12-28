//! sheet-mesh.js — `FEATURES.sheetcorner` (0.14 MW.277, 0.15 trim): the corner closure of two edge flanges that meet, as
//! an overlap, a mitre or a trim to bend (`trimToBend`).

use crate::i18n::{F, t};
use crate::js;
use crate::jv;
use crate::kernel::{self, Ctx, FR, Out, Tool};
use crate::sheet_mesh::{clip_loops, cut_section, edit, grow_wall, prism, section_poly, seg_count, size_of, state_for_ctx};
use crate::spline::P2;
use crate::vec::{self as v, V3};
use serde_json::Value;

fn v3(x: Option<&Value>) -> V3 {
    let a = jv::arr(x);
    let g = |i: usize| jv::as_num(a.get(i)).unwrap_or(f64::NAN);
    [g(0), g(1), g(2)]
}

#[derive(Clone)]
struct Wall {
    bend: Value,
    leg: Value,
}

struct Corner {
    at: [f64; 2],
    end: [f64; 2],
}

/// The leg's length `leg.region[0][2][1]`.
fn leg_len(leg: &Value) -> f64 {
    let a = jv::arr(leg.get("region")).first().map(|l| jv::arr(Some(l)).get(2).cloned()).unwrap_or(None);
    jv::as_num(jv::arr(a.as_ref()).get(1)).unwrap_or(f64::NAN)
}

/// `FEATURES.sheetcorner`.
pub fn sheet_corner(f: &Value, ctx: &mut Ctx) -> FR<Out> {
    let st0 = state_for_ctx(ctx, f)?;
    let mut ed = edit(&st0, f);
    let flanges: Vec<Value> = jv::arr(f.get("flanges")).to_vec();
    if flanges.len() != 2 || jv::strict_eq(flanges.first(), flanges.get(1)) {
        return Err(t("sheet.corner.err.pick", &[]));
    }
    let pieces: Vec<Value> = jv::arr(ed.st.get("pieces")).to_vec();
    let mut walls: Vec<Vec<Wall>> = Vec::new();
    for id in &flanges {
        let ids = ed.st.get("flanges").and_then(|m| m.get(js::str_of(Some(id)))).cloned();
        let mut list = Vec::new();
        for bid in jv::arr(ids.as_ref()) {
            let bend = pieces.iter().find(|p| jv::strict_eq(p.get("id"), Some(bid)));
            let leg =
                bend.and_then(|b| pieces.iter().find(|p| jv::strict_eq(p.get("parent"), b.get("id")) && jv::is_str(p.get("k"), "panel")));
            if let Some(b) = bend {
                if jv::truthy(b.get("shaped")) {
                    return Err(t("sheet.prof.err.corner", &[]));
                }
            }
            if let (Some(b), Some(l)) = (bend, leg) {
                if !jv::truthy(b.get("sec").and_then(|s| s.get("arc"))) {
                    list.push(Wall { bend: b.clone(), leg: l.clone() });
                }
            }
        }
        if list.is_empty() {
            return Err(t("sheet.corner.err.edge_flanges", &[]));
        }
        walls.push(list);
    }
    let th = jv::n(&ed.st, "t");
    let tol = 1e-3 * js::max(1.0, size_of(&ed.st) / 100.0);
    let mut sides: Option<[Wall; 2]> = None;
    let mut corner: Option<Corner> = None;
    for x in &walls[0] {
        for y in &walls[1] {
            for sa in [jv::n(&x.bend, "s0"), jv::n(&x.bend, "s1")] {
                for sb in [jv::n(&y.bend, "s0"), jv::n(&y.bend, "s1")] {
                    let (xs, ys) = (x.bend.get("sec"), y.bend.get("sec"));
                    let p = v::add(v3(xs.and_then(|s| s.get("o"))), v::mul(v3(xs.and_then(|s| s.get("e"))), sa));
                    let q = v::add(v3(ys.and_then(|s| s.get("o"))), v::mul(v3(ys.and_then(|s| s.get("e"))), sb));
                    if corner.is_none() && v::len(v::sub(p, q)) <= tol {
                        sides = Some([x.clone(), y.clone()]);
                        corner = Some(Corner {
                            at: [sa, sb],
                            end: [if sa == jv::n(&x.bend, "s1") { 1.0 } else { -1.0 }, if sb == jv::n(&y.bend, "s1") { 1.0 } else { -1.0 }],
                        });
                    }
                }
            }
        }
    }
    let pair = sides.clone().unwrap_or([walls[0][0].clone(), walls[1][0].clone()]);
    let [a, b] = &pair;
    let kind = js::str_of(f.get("corner"));
    let trim = kind == "trim";
    let ea = v3(a.bend.get("sec").and_then(|s| s.get("e")));
    let eb = v3(b.bend.get("sec").and_then(|s| s.get("e")));
    let square = |w: &Wall| (jv::n(&w.bend, "theta") - core::f64::consts::FRAC_PI_2).abs() > 1e-6;
    if (!trim && (square(a) || square(b))) || v::dot(ea, eb).abs() > 1e-6 {
        return Err(t(if trim { "sheet.corner.err.trim_square" } else { "sheet.corner.err.square" }, &[]));
    }
    let va = v3(a.bend.get("sec").and_then(|s| s.get("v")));
    let vb = v3(b.bend.get("sec").and_then(|s| s.get("v")));
    if v::dot(va, vb) < 0.9999 {
        return Err(t("sheet.corner.err.same_side", &[]));
    }
    let Some(corner) = corner else { return Err(t("sheet.corner.err.apart", &[])) };
    let sides = &pair;
    let gap = jv::n(f, "gap");
    if trim {
        return trim_to_bend(ctx, f, &mut ed, sides, &corner);
    }
    let r3 = jv::n(&a.bend, "r3");
    let (outer, inner) = (r3 + th, r3 - gap);
    // overlap: the first leg covers the second's end; miter: both run to where their inner faces meet (a square cut)
    let mitred = r3 - gap / core::f64::consts::SQRT_2;
    let ext = if kind == "miter" {
        [mitred, mitred]
    } else if kind == "overlap" {
        [outer, inner]
    } else {
        [inner, outer]
    };
    if ext.iter().any(|x| !(*x > 1e-6)) {
        return Err(t("sheet.corner.err.gap", &[("max", F::N(js::fixed_num(r3, 3)))]));
    }
    let mut tools: Vec<Tool> = Vec::new();
    for (i, s) in sides.iter().enumerate() {
        let l = leg_len(&s.leg);
        let from = corner.at[i];
        if let Some(tl) = grow_wall(ctx, f, &mut ed, &s.leg, [from, 0.0], [from, l], [corner.end[i], 0.0], ext[i], i) {
            tools.push(tl);
        }
    }
    ctx.sheetmetal.set(jv::s(f, "id"), ed.plain());
    Ok(Out { tools: Some(tools), ..Out::default() })
}

/// `trimToBend(ctx, f, st, sides, corner)` (0.15): each of the two walls is cut back, square to its own edge, to gap/√2
/// short of the line where the other wall's bend starts.
fn trim_to_bend(ctx: &mut Ctx, f: &Value, ed: &mut crate::sheet_mesh::Edit, sides: &[Wall; 2], corner: &Corner) -> FR<Out> {
    let th = jv::n(&ed.st, "t");
    let c = jv::n(f, "gap") / core::f64::consts::SQRT_2;
    let res = ctx.resolution_or64();
    struct Fact {
        bend: Value,
        leg: Value,
        nseg: f64,
        l: f64,
        us: Vec<f64>,
    }
    let facts: Vec<Fact> = sides
        .iter()
        .map(|w| {
            let theta = jv::n(&w.bend, "theta");
            let nseg = if jv::truthy(w.bend.get("nseg")) { jv::n(&w.bend, "nseg") } else { seg_count(theta, res) };
            let l = leg_len(&w.leg);
            let us: Vec<f64> =
                section_poly(jv::n(&w.bend, "r3"), th, theta, l, js::usize_of(js::i64_of(nseg)), 0.0).iter().map(|p| p[0]).collect();
            Fact { bend: w.bend.clone(), leg: w.leg.clone(), nseg, l, us }
        })
        .collect();
    let mut tools: Vec<Tool> = Vec::new();
    for (i, w) in facts.iter().enumerate() {
        let other = &facts[1 - i];
        let end = corner.end[i];
        let mut mn = 0.0f64;
        for x in &other.us {
            mn = js::min(mn, *x);
        }
        let cut = c - mn;
        if cut <= 1e-9 {
            continue; // no gap asked, and the walls already stop at each other's bends
        }
        let (s0, s1) = (jv::n(&w.bend, "s0"), jv::n(&w.bend, "s1"));
        if !(cut < s1 - s0 - 1e-6) {
            return Err(t("sheet.corner.err.trim_short", &[("cut", F::N(js::fixed_num(cut, 3)))]));
        }
        let from = corner.at[i];
        let to = from - end * cut;
        let over = 1e-3 * js::max(1.0, th);
        let bid = w.bend.get("id").cloned();
        let lid = w.leg.get("id").cloned();
        let mapped: Vec<Value> = jv::arr(ed.st.get("pieces"))
            .iter()
            .map(|p| {
                let mut q = p.clone();
                if jv::strict_eq(p.get("id"), bid.as_ref()) {
                    jv::set(&mut q, if end > 0.0 { "s1" } else { "s0" }, jv::num(to));
                } else if jv::strict_eq(p.get("id"), lid.as_ref()) {
                    let reg: Vec<Vec<P2>> = jv::arr(p.get("region"))
                        .iter()
                        .map(|l| {
                            jv::arr(Some(l))
                                .iter()
                                .map(|pt| {
                                    [
                                        jv::as_num(jv::arr(Some(pt)).first()).unwrap_or(f64::NAN),
                                        jv::as_num(jv::arr(Some(pt)).get(1)).unwrap_or(f64::NAN),
                                    ]
                                })
                                .collect()
                        })
                        .collect();
                    let clipped = clip_loops(&reg, end, 0.0, end * to);
                    jv::set(
                        &mut q,
                        "region",
                        Value::Array(clipped.iter().map(|l| Value::Array(l.iter().map(|q| jv::pt2(*q)).collect())).collect()),
                    );
                }
                q
            })
            .collect();
        jv::set(&mut ed.st, "pieces", Value::Array(mapped));
        let r3 = jv::n(&w.bend, "r3");
        let grow = js::min(r3 / 4.0, 1e-3 * js::max(1.0, th));
        let (z0, z1) = if end > 0.0 { (to, from + over) } else { (from - over, to) };
        let sec = w.bend.get("sec");
        let (u, vv, e, o) = (
            v3(sec.and_then(|s| s.get("u"))),
            v3(sec.and_then(|s| s.get("v"))),
            v3(sec.and_then(|s| s.get("e"))),
            v3(sec.and_then(|s| s.get("o"))),
        );
        let poly = cut_section(r3, th, jv::n(&w.bend, "theta"), w.l, js::usize_of(js::i64_of(w.nseg)), grow);
        let m = prism(ctx, &poly, u, vv, e, o, z0, z1);
        let surfs = Value::Array(vec![kernel::surf_plane(&format!("{}.side:end{i}", jv::s(f, "id")), e, v::add(o, v::mul(e, to)))]);
        tools.push(Tool { m, op: "cut".into(), surfs: Some(surfs) });
    }
    ctx.sheetmetal.set(jv::s(f, "id"), ed.plain());
    Ok(Out { tools: Some(tools), ..Out::default() })
}
