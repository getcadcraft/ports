//! joint-plate.js (0.17.0) — joint plates of a Structural member (MW.1743; no words: reasons are codes the page words).
//! `member_tools` calls `joint_plates` once the members are laid out.
//!
//! A joint is a point where three or more member ends meet, or where a member ends on another that runs through it.
//! `feature.jointPlates = { t, reach, margin, radius, side: 'mid'|'plus'|'minus', all, over: { '<node key>': { on, t, reach, margin } } }`.
//! Each member at a joint is covered for `reach` from the joint (less where the member stops sooner), as wide as its section
//! across the plate's plane plus `margin` on each side; the pieces are one outline; `radius` rounds its corners.
//!
//! `joint_plates(c, mem, ctx)` → `{ tools, info: { joints, items, skipped, overlaps } }`.

use crate::i18n::{F, t};
use crate::js;
use crate::jv;
use crate::kernel::{Ctx, FR, Tool, cs_extrude, xf};
use crate::slot_frame::node_key;
use crate::vec::{self as v, V3};
use crate::weld_member::{Mem, Node};
use crate::weldment::Profile;
use cc_manifold::{CrossSection, FillRule, JoinType};
use serde_json::{Map, Value, json};

pub const JOINT_SIDES: [&str; 3] = ["mid", "plus", "minus"];
pub const MAX_JOINT_OVERRIDES: usize = 2000;
/// `JOINT_DEFAULTS()`: `{ t, reach, margin, radius, side, all }`.
pub fn joint_defaults() -> Value {
    json!({"t": 8, "reach": 120, "margin": 10, "radius": 0, "side": "mid", "all": true})
}

const FLAT: f64 = 1e-4; // radians: how far a member may lean out of the joint's plane

/// An arm of a joint: a member's end (or a half of a member running through) and how far it goes.
#[derive(Clone, Debug)]
pub struct Arm {
    pub m: usize,
    pub dir: V3,
    pub length: f64,
}
/// A joint (`findJoints`' entries).
#[derive(Clone, Debug)]
pub struct Joint {
    pub key: String,
    pub p: V3,
    /// `(member index in the feature, end)` of the first end
    pub first: (usize, usize),
    pub arms: Vec<Arm>,
    /// The members' line indices, sorted.
    pub members: Vec<usize>,
}

/// `findJoints(mem, nodes, tol)`
pub fn find_joints(mem: &[Mem], nodes: &[Node], tol: f64) -> Vec<Joint> {
    let mut out = Vec::new();
    for nd in nodes {
        let ending: Vec<usize> = nd.ends.iter().map(|x| x.0).collect();
        let through: Vec<usize> = mem
            .iter()
            .enumerate()
            .filter(|(oi, o)| {
                if ending.contains(oi) {
                    return false;
                }
                let s = v::dot(v::sub(nd.p, o.a), o.d);
                s > tol && s < o.l - tol && v::len(v::sub(v::add(o.a, v::mul(o.d, s)), nd.p)) <= tol
            })
            .map(|(oi, _)| oi)
            .collect();
        if nd.ends.len() < 3 && through.is_empty() {
            continue;
        }
        let mut arms: Vec<Arm> = nd
            .ends
            .iter()
            .map(|&(m, e)| Arm { m, dir: if e == 0 { mem[m].d } else { v::mul(mem[m].d, -1.0) }, length: mem[m].l })
            .collect();
        for &oi in &through {
            let o = &mem[oi];
            let s = v::dot(v::sub(nd.p, o.a), o.d);
            arms.push(Arm { m: oi, dir: o.d, length: o.l - s });
            arms.push(Arm { m: oi, dir: v::mul(o.d, -1.0), length: s });
        }
        let mut members: Vec<usize> = Vec::new();
        for a in &arms {
            if !members.contains(&mem[a.m].i) {
                members.push(mem[a.m].i);
            }
        }
        members.sort_unstable();
        out.push(Joint { key: node_key(nd.p), p: nd.p, first: (mem[nd.ends[0].0].i, nd.ends[0].1), arms, members });
    }
    out
}

/// What `arm_plane` found: the plane's unit normal, or why there is none ('line' | 'flat').
pub fn arm_plane(arms: &[Arm]) -> Result<V3, &'static str> {
    let mut nn: Option<V3> = None;
    let mut best = 1e-6;
    for a in arms {
        for b in arms {
            let c = v::cross(a.dir, b.dir);
            let l = v::len(c);
            if l > best {
                best = l;
                nn = Some(v::mul(c, 1.0 / l));
            }
        }
    }
    let Some(nn) = nn else { return Err("line") };
    if arms.iter().any(|a| v::dot(a.dir, nn).abs() > FLAT) {
        return Err("flat");
    }
    let k = [0usize, 1, 2].into_iter().fold(0usize, |m, i| if nn[i].abs() > nn[m].abs() + 1e-9 { i } else { m });
    Ok(if nn[k] < 0.0 { v::mul(nn, -1.0) } else { nn })
}

fn cross2(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}
fn area_of(lp: &[[f64; 2]]) -> f64 {
    let mut s = 0.0;
    for i in 0..lp.len() {
        s += cross2(lp[i], lp[(i + 1) % lp.len()]);
    }
    s / 2.0
}

/// One arm in the joint's plane: unit direction, the section across the arm (left positive, margin included), how far it reaches.
#[derive(Clone, Copy, Debug)]
pub struct Arm2 {
    pub d: [f64; 2],
    pub lo: f64,
    pub hi: f64,
    pub r: f64,
}

/// The counter-clockwise polygons whose union is the plate's outline, in the joint's plane with the joint at (0, 0).
pub fn outline_polygons(arms: &[Arm2]) -> Vec<Vec<[f64; 2]>> {
    let mut polys: Vec<Vec<[f64; 2]>> = Vec::new();
    let at = |a: &Arm2, s: f64, q: f64| -> [f64; 2] { [a.d[0] * s - a.d[1] * q, a.d[1] * s + a.d[0] * q] };
    for a in arms {
        polys.push(vec![at(a, 0.0, a.lo), at(a, a.r, a.lo), at(a, a.r, a.hi), at(a, 0.0, a.hi)]);
    }
    // where the next arm round the joint is more than half a turn on, carry both edges back until they meet
    let mut round: Vec<Arm2> = arms.to_vec();
    round.sort_by(|a, b| (js::atan2(a.d[1], a.d[0]) - js::atan2(b.d[1], b.d[0])).partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal));
    for (i, a) in round.iter().enumerate() {
        let b = &round[(i + 1) % round.len()];
        let mut gap = js::atan2(b.d[1], b.d[0]) - js::atan2(a.d[1], a.d[0]);
        if i == round.len() - 1 {
            gap += 2.0 * std::f64::consts::PI;
        }
        if !(gap > std::f64::consts::PI + 1e-6) {
            continue;
        }
        let p = at(a, 0.0, a.hi);
        let q = at(b, 0.0, b.lo);
        let det = cross2(a.d, b.d);
        let s = if det.abs() > 1e-9 { cross2([q[0] - p[0], q[1] - p[1]], b.d) / det } else { f64::NAN };
        let x = [p[0] + s * a.d[0], p[1] + s * a.d[1]];
        let limit = 3.0 * js::max(a.hi, -b.lo);
        polys.push(if js::hypot2(x[0], x[1]) <= limit { vec![[0.0, 0.0], p, x, q] } else { vec![[0.0, 0.0], p, q] }); // a very long point is cut off straight
    }
    polys.into_iter().filter(|p| area_of(p) > 1e-9).collect()
}

/// The smallest rectangle round the outline (one of its sides lies along a side of the outline's hull): `[longer, shorter]`.
pub fn smallest_rect(lp: &[[f64; 2]]) -> [f64; 2] {
    let mut pts: Vec<[f64; 2]> = lp.to_vec();
    pts.sort_by(|a, b| {
        let c = a[0] - b[0];
        let c = if c == 0.0 || c.is_nan() { a[1] - b[1] } else { c };
        c.partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal)
    });
    let half = |list: &[[f64; 2]]| -> Vec<[f64; 2]> {
        let mut h: Vec<[f64; 2]> = Vec::new();
        for &p in list {
            while h.len() > 1
                && cross2(
                    [h[h.len() - 1][0] - h[h.len() - 2][0], h[h.len() - 1][1] - h[h.len() - 2][1]],
                    [p[0] - h[h.len() - 2][0], p[1] - h[h.len() - 2][1]],
                ) <= 0.0
            {
                h.pop();
            }
            h.push(p);
        }
        h.pop();
        h
    };
    let mut rev = pts.clone();
    rev.reverse();
    let mut hull = half(&pts);
    hull.extend(half(&rev));
    let mut best: Option<[f64; 2]> = None;
    for (i, p) in hull.iter().enumerate() {
        let q = hull[(i + 1) % hull.len()];
        let l = js::hypot2(q[0] - p[0], q[1] - p[1]);
        if l < 1e-6 {
            continue;
        }
        let x = [(q[0] - p[0]) / l, (q[1] - p[1]) / l];
        let us: Vec<f64> = hull.iter().map(|h| h[0] * x[0] + h[1] * x[1]).collect();
        let vs: Vec<f64> = hull.iter().map(|h| h[1] * x[0] - h[0] * x[1]).collect();
        let w = js::max_of(us.iter().copied()) - js::min_of(us.iter().copied());
        let vv = js::max_of(vs.iter().copied()) - js::min_of(vs.iter().copied());
        if best.is_none_or(|b| w * vv < b[0] * b[1] - 1e-6) {
            best = Some([w, vv]);
        }
    }
    match best {
        Some(b) => [js::max(b[0], b[1]), js::min(b[0], b[1])],
        None => [0.0, 0.0],
    }
}

/// An outline whatever way it lies: how far each corner is from the middle of its area, sorted. Points closer than 0.01 mm are
/// one, and a corner is more than 0.01 mm off its neighbours' line.
pub fn corner_distances(lp: &[[f64; 2]]) -> Vec<f64> {
    let apart: Vec<[f64; 2]> = lp
        .iter()
        .enumerate()
        .filter(|(i, p)| {
            let q = lp[(i + 1) % lp.len()];
            js::hypot2(q[0] - p[0], q[1] - p[1]) > 0.01
        })
        .map(|(_, p)| *p)
        .collect();
    let pts: Vec<[f64; 2]> = apart
        .iter()
        .enumerate()
        .filter(|(i, p)| {
            let a = apart[(i + apart.len() - 1) % apart.len()];
            let b = apart[(i + 1) % apart.len()];
            let u = [b[0] - a[0], b[1] - a[1]];
            cross2([p[0] - a[0], p[1] - a[1]], u).abs() > 0.01 * js::hypot2(u[0], u[1])
        })
        .map(|(_, p)| *p)
        .collect();
    let (mut k, mut x, mut y) = (0.0, 0.0, 0.0);
    for (i, p) in pts.iter().enumerate() {
        let q = pts[(i + 1) % pts.len()];
        let c = cross2(*p, q);
        k += c;
        x += (p[0] + q[0]) * c;
        y += (p[1] + q[1]) * c;
    }
    let mut d: Vec<f64> = pts.iter().map(|p| js::hypot2(p[0] - x / (3.0 * k), p[1] - y / (3.0 * k))).collect();
    d.sort_by(|m, n| (m - n).partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal));
    d
}

/// Whether two listed plates are one piece (either may be turned over): the same thickness, corner radius and outline.
pub fn same_plate(a: &Value, b: &Value) -> bool {
    let g = |x: &Value, k: &str| jv::as_num(x.get(k)).unwrap_or(f64::NAN);
    let sh = |x: &Value, k: &str| jv::as_num(x.get("shape").and_then(|s| s.get(k))).unwrap_or(f64::NAN);
    let ca = jv::arr(a.get("shape").and_then(|s| s.get("corners")));
    let cb = jv::arr(b.get("shape").and_then(|s| s.get("corners")));
    (g(a, "t") - g(b, "t")).abs() < 1e-6
        && (g(a, "radius") - g(b, "radius")).abs() < 1e-6
        && (sh(a, "area") - sh(b, "area")).abs() <= 1e-4 * sh(a, "area") + 1.0
        && ca.len() == cb.len()
        && ca
            .iter()
            .enumerate()
            .all(|(i, x)| (jv::as_num(Some(x)).unwrap_or(f64::NAN) - jv::as_num(cb.get(i)).unwrap_or(f64::NAN)).abs() <= 0.05)
}

/// The settings of one joint: the plate's own, with what the joint sets for itself.
#[derive(Clone, Copy, Debug)]
pub struct JointSettings {
    pub on: bool,
    pub t: f64,
    pub reach: f64,
    pub margin: f64,
}
pub fn joint_settings(jp: &Value, key: &str) -> JointSettings {
    let o = jp.get("over").and_then(|o| o.get(key)).filter(|o| jv::truthy(Some(o)));
    let g = |k: &str, d: f64| -> f64 { o.and_then(|o| o.get(k)).filter(|x| !x.is_null()).and_then(|x| jv::as_num(Some(x))).unwrap_or(d) };
    let on = match o.and_then(|o| o.get("on")).filter(|x| !x.is_null()) {
        Some(x) => jv::truthy(Some(x)),
        None => jv::truthy(jp.get("all")),
    };
    JointSettings {
        on,
        t: g("t", jv::as_num(jp.get("t")).unwrap_or(f64::NAN)),
        reach: g("reach", jv::as_num(jp.get("reach")).unwrap_or(f64::NAN)),
        margin: g("margin", jv::as_num(jp.get("margin")).unwrap_or(f64::NAN)),
    }
}

/// `c` of the JS (`{ f, prof, mem, nodes, tol, M, T, fail }`) minus the members and the arena.
pub struct JointCtx<'a> {
    pub f: &'a Value,
    pub prof: &'a Profile,
    pub nodes: &'a [Node],
    pub tol: f64,
}
pub struct JointOut {
    pub tools: Vec<Tool>,
    pub info: Value,
}

fn plane_surf(name: &str, nn: V3, o: V3) -> Value {
    json!({"name": name, "type": "plane", "n": jv::pt3(v::norm(nn)), "o": jv::pt3(o)})
}
fn pieces(cs: &CrossSection) -> Vec<Vec<[f64; 2]>> {
    cs.to_polygons().into_iter().filter(|l| area_of(l) > 0.0).collect()
}
fn fail_key(code: &str, vars: &[(&str, F)]) -> String {
    t(&format!("weld.err.{code}"), vars)
}

struct Plated {
    j: Joint,
    s: JointSettings,
    nn: V3,
    e1: V3,
    e2: V3,
    zlo: f64,
    zhi: f64,
    arms: Vec<Arm2>,
    sharp: CrossSection,
    outline: Vec<[f64; 2]>,
}

/// `jointPlates(c)`: the plates, as tools, and what the cut list and the page say about them.
pub fn joint_plates(c: &JointCtx, mem: &[Mem], ctx: &mut Ctx) -> FR<JointOut> {
    let (f, prof, tol) = (c.f, c.prof, c.tol);
    let jp = f.get("jointPlates").cloned().unwrap_or(Value::Null);
    let mut tools: Vec<Tool> = Vec::new();
    let mut joints_info: Vec<Value> = Vec::new();
    let mut items: Vec<Value> = Vec::new();
    let mut skipped: Vec<Value> = Vec::new();
    let mut overlaps: Vec<Value> = Vec::new();
    let section = &prof.loops[0];
    let mut plated: Vec<Plated> = Vec::new();
    let skip = |j: &Joint, why: &str, skipped: &mut Vec<Value>| skipped.push(json!({"key": j.key, "members": j.members, "why": why}));
    for j in find_joints(mem, c.nodes, tol) {
        let s = joint_settings(&jp, &j.key);
        joints_info.push(json!({"key": j.key, "members": j.members, "on": s.on}));
        if !s.on {
            continue;
        }
        let nn = match arm_plane(&j.arms) {
            Ok(nn) => nn,
            Err(why) => {
                skip(&j, why, &mut skipped);
                continue;
            }
        };
        let a0 = j.arms[0].dir;
        let e1 = v::norm(v::sub(a0, v::mul(nn, v::dot(a0, nn))));
        let e2 = v::cross(nn, e1);
        let mut zlo = f64::INFINITY;
        let mut zhi = f64::NEG_INFINITY;
        let arms: Vec<Arm2> = j
            .arms
            .iter()
            .map(|a| {
                let d = [v::dot(a.dir, e1), v::dot(a.dir, e2)];
                let l = js::hypot2(d[0], d[1]);
                let left = v::cross(nn, a.dir);
                let m = &mem[a.m];
                let world: Vec<V3> = section.iter().map(|&[u, vv]| v::add(v::mul(m.u, u), v::mul(m.v, vv))).collect();
                let across: Vec<f64> = world.iter().map(|p| v::dot(*p, left)).collect();
                let up: Vec<f64> = world.iter().map(|p| v::dot(*p, nn)).collect();
                zlo = js::min(zlo, js::min_of(up.iter().copied()));
                zhi = js::max(zhi, js::max_of(up.iter().copied()));
                Arm2 {
                    d: [d[0] / l, d[1] / l],
                    lo: js::min_of(across.iter().copied()) - s.margin,
                    hi: js::max_of(across.iter().copied()) + s.margin,
                    r: js::min(s.reach, a.length),
                }
            })
            .collect();
        let sharp = CrossSection::new(&outline_polygons(&arms), FillRule::Positive);
        let loops = pieces(&sharp);
        if loops.is_empty() {
            return Err(fail_key("joint_empty", &[]));
        }
        if loops.len() > 1 {
            skip(&j, "apart", &mut skipped); // a section held well off its line: the strips do not meet
            continue;
        }
        plated.push(Plated { j, s, nn, e1, e2, zlo, zhi, arms, sharp, outline: loops[0].clone() });
    }
    // one radius for every plate: it has to fit all of them, so the largest radius named does work
    let radius = jv::as_num(jp.get("radius")).filter(|x| *x != 0.0 && !x.is_nan()).unwrap_or(0.0);
    let mut max = f64::INFINITY;
    for p in &plated {
        let far = js::max_of(p.arms.iter().map(|a| a.r)) / 2.0;
        let mut k = js::min(js::min(max, p.s.reach / 2.0), far);
        for a in &p.arms {
            k = js::min(k, (a.hi - a.lo) / 2.0);
        }
        max = k;
    }
    if radius > max + 1e-9 {
        return Err(fail_key("joint_radius", &[("r", F::N(radius)), ("max", F::N((max * 10.0 + 1e-6).floor() / 10.0))]));
    }
    let r = js::min(radius, max - 1e-3); // a strip exactly twice the radius wide would vanish when it is shrunk
    let side = js::str_of(jp.get("side"));
    for p in &plated {
        let (j, s, nn, e1, e2, zlo, zhi) = (&p.j, p.s, p.nn, p.e1, p.e2, p.zlo, p.zhi);
        let mut cs = p.sharp.clone();
        if radius > 0.0 {
            let seg = 64;
            cs = cs.offset(r, JoinType::Miter, 100.0, 0);
            cs = cs.offset(-r, JoinType::Round, 2.0, seg); // inside corners
            cs = cs.offset(-r, JoinType::Miter, 100.0, 0);
            cs = cs.offset(r, JoinType::Round, 2.0, seg); // outside corners
        }
        let loops = pieces(&cs);
        if loops.is_empty() {
            return Err(fail_key("joint_empty", &[]));
        }
        if loops.len() > 1 {
            skip(j, "apart", &mut skipped);
            continue;
        }
        let [w, h] = smallest_rect(&loops[0]);
        let z = if side == "plus" {
            zhi
        } else if side == "minus" {
            zlo - s.t
        } else {
            (zlo + zhi) / 2.0 - s.t / 2.0
        };
        let origin = v::add(j.p, v::mul(nn, z));
        let ex = ctx.t(cs_extrude(&cs, s.t, 0, 0.0, [1.0, 1.0]));
        let solid = ctx.t(xf(&ex, &v::basis_matrix(e1, e2, nn, origin)));
        let name = format!("{}.joint:{}:{}", js::str_of(f.get("id")), j.first.0, j.first.1);
        tools.push(Tool {
            m: solid,
            op: "add".into(),
            surfs: Some(json!([
                plane_surf(&format!("{name}:1"), nn, v::add(origin, v::mul(nn, s.t))),
                plane_surf(&format!("{name}:0"), v::mul(nn, -1.0), origin)
            ])),
        });
        let mut shape = Map::new();
        shape.insert("area".into(), jv::num(p.sharp.area()));
        shape.insert("corners".into(), Value::Array(corner_distances(&p.outline).into_iter().map(jv::num).collect()));
        items.push(json!({
            "key": j.key, "members": j.members, "t": jv::num(s.t), "radius": jv::num(radius), "w": jv::num(w), "h": jv::num(h),
            "area": jv::num(cs.area()), "shape": Value::Object(shape),
        }));
    }
    // plates close together can overlap; they are separate pieces, so say which do
    let boxes: Vec<([f64; 3], [f64; 3])> = tools.iter().map(|x| x.m.bounding_box()).collect();
    for a in 0..tools.len() {
        for b in (a + 1)..tools.len() {
            let (ba, bb) = (&boxes[a], &boxes[b]);
            if (0..3).any(|k| ba.0[k] > bb.1[k]) || (0..3).any(|k| bb.0[k] > ba.1[k]) {
                continue;
            }
            let inter = ctx.t(tools[a].m.intersect(&tools[b].m));
            if inter.volume() > 1e-3 {
                overlaps.push(json!([items[a].get("members"), items[b].get("members")]));
            }
        }
    }
    Ok(JointOut { tools, info: json!({"joints": joints_info, "items": items, "skipped": skipped, "overlaps": overlaps}) })
}
