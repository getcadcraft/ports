//! cable-parts-mesh.js (0.17.0): the solids of the cable channel and the cable chain on the mesh kernel, in the feature's own frame (z up from the plane).
//! `cable_solid` is the straight, corner or tee channel with its lid, or the chain with its links and end brackets; `path_channel` carries the channel's
//! section (and the lid's) along a typed path; `channel_outline` and `lid_outline` are those sections. The chain's end brackets are simplified in the JS
//! (`Manifold.simplify(1e-4)`), which the Manifold kernel of this tree does not have: a bracket here keeps its hair-thin triangles (same volume and shape).

use crate::cable_parts::{ChannelPlan, chain_facts, channel_arms, channel_plan, end_facts};
use crate::cable_path::{At, path_at, path_of, path_pieces, path_planar, path_stations};
use crate::hw_lib::{Lib, P2, extrude};
use crate::js;
use crate::jv;
use crate::sketch3d_mesh::{Station, carry_solid};
use cc_manifold::{CrossSection, FillRule, Manifold, OpType};
use serde_json::Value;

fn n(f: &Value, k: &str) -> f64 {
    jv::n(f, k)
}
fn lid_on(f: &Value) -> bool {
    f.get("lid") != Some(&Value::Bool(false))
}
fn rz(m: Manifold, deg: f64) -> Manifold {
    if deg != 0.0 && !deg.is_nan() { m.rotate(0.0, 0.0, deg) } else { m }
}
fn cross_union(list: &[CrossSection]) -> CrossSection {
    CrossSection::batch_boolean(list, OpType::Add)
}
/// A (s, z) outline as a closed counter-clockwise loop.
fn ccw(mut pts: Vec<P2>) -> Vec<P2> {
    let mut a = 0.0;
    for i in 0..pts.len() {
        let (q, nx) = (pts[i], pts[(i + 1) % pts.len()]);
        a += q[0] * nx[1] - nx[0] * q[1];
    }
    if a < 0.0 {
        pts.reverse();
    }
    pts
}

/// `SEAT_LIFT`: a seated lid stands this far above the walls, so the two stay two bodies.
pub const SEAT_LIFT: f64 = 0.01;
/// `CHAIN_COVER_APART`: between a bracket and its cover on the bed.
pub const CHAIN_COVER_APART: f64 = 4.0;

/// `cableSolid(f, k)`: one manifold of disjoint shells.
pub fn cable_solid(f: &Value, lib: &Lib) -> Manifold {
    if jv::s(f, "kind") == "cablechain" { chain(f, lib) } else { channel(f, lib) }
}

fn channel(f: &Value, lib: &Lib) -> Manifold {
    let e_ = lib.e;
    let p = channel_plan(f);
    let (c, b, w2) = (n(f, "clearance"), n(f, "hook"), n(f, "width") / 2.0);
    let straight = jv::s(f, "fitting") == "straight";
    let ChannelPlan { top, tw, tf, e, hw_i, hw_o, wo, .. } = p;
    let bead_start = if straight { 0.0 } else { hw_o };
    let arms_of = |p: &ChannelPlan| -> Vec<(f64, f64, String)> {
        jv::arr(Some(&channel_arms(f, p))).iter().map(|a| (n(a, "dir"), n(a, "len"), jv::s(a, "end").to_string())).collect()
    };
    let arm_box = |dir: f64, r0: f64, r1: f64, s0: f64, s1: f64, z0: f64, z1: f64| rz(lib.bx(r0, s0, z0, r1, s1, z1), dir);
    let piece = || {
        let arms = arms_of(&p);
        let mut body = lib.union(arms.iter().map(|(d, l, _)| arm_box(*d, -wo / 2.0, *l, -wo / 2.0, wo / 2.0, 0.0, top)).collect());
        body =
            body.subtract(&lib.union(arms.iter().map(|(d, l, _)| arm_box(*d, -w2, *l + e_, -w2, w2, n(f, "baseT"), top + e_)).collect()));
        let mut cuts: Vec<Manifold> = Vec::new();
        let mut adds: Vec<Manifold> = Vec::new();
        for (dir, len, end) in &arms {
            let socket = end == "socket";
            if lid_on(f) {
                for sg in [1.0, -1.0] {
                    cuts.push(arm_box(
                        *dir,
                        bead_start - c,
                        len - e + c,
                        js::min(sg * (wo / 2.0 - b), sg * (wo / 2.0 + e_)),
                        js::max(sg * (wo / 2.0 - b), sg * (wo / 2.0 + e_)),
                        top - n(f, "skirtH") - c,
                        top - n(f, "skirtH") + 2.0 * b + c,
                    ));
                }
            }
            let hw = w2 + tw + if socket { c } else { 0.0 };
            let r0 = if socket { len - n(f, "tongue") - c } else { len - e_ };
            let r1 = if socket { len + e_ } else { len + n(f, "tongue") };
            let z_lo = if socket { -e_ } else { 0.0 };
            let z_floor = if socket { tf + c } else { tf };
            let z_top = if socket { top + e_ } else { top };
            let list = if socket { &mut cuts } else { &mut adds };
            list.push(arm_box(*dir, r0, r1, -hw, hw, z_lo, z_floor));
            for sg in [1.0, -1.0] {
                let (s0, s1) = (if socket { w2 - e_ } else { w2 }, hw);
                list.push(arm_box(*dir, r0, r1, js::min(sg * s0, sg * s1), js::max(sg * s0, sg * s1), z_lo, z_top));
            }
            if jv::s(f, "baseStyle") == "screw" {
                let r = js::max(0.0, len - e - n(f, "hole") / 2.0 - 1.0);
                cuts.push(rz(
                    Manifold::cylinder(n(f, "baseT") + 2.0 * e_, n(f, "hole") / 2.0, n(f, "hole") / 2.0, 48, false)
                        .translate([r, 0.0, -e_]),
                    *dir,
                ));
            }
        }
        if !adds.is_empty() {
            adds.insert(0, body);
            body = lib.union(adds);
        }
        body.subtract(&lib.union(cuts))
    };
    let lid = || {
        let arms: Vec<(f64, f64, String)> = arms_of(&p).into_iter().map(|(d, l, en)| (-d, l, en)).collect();
        let (t, z_t) = (n(f, "thick"), n(f, "thick") + n(f, "skirtH"));
        let mut body = lib.union(arms.iter().map(|(d, l, _)| arm_box(*d, -hw_o, *l, -hw_o, hw_o, 0.0, z_t)).collect());
        body =
            body.subtract(&lib.union(arms.iter().map(|(d, l, _)| arm_box(*d, -hw_i, *l + hw_o + e_, -hw_i, hw_i, t, z_t + e_)).collect()));
        let mut beads: Vec<Manifold> = Vec::new();
        for (dir, len, _) in &arms {
            let (r0, r1) = (bead_start, len - e);
            if !(r1 > r0) {
                continue;
            }
            for sg in [1.0, -1.0] {
                let pts: Vec<P2> = [[hw_i + e_, z_t - 2.0 * b], [hw_i, z_t - 2.0 * b], [hw_i - b, z_t - b], [hw_i, z_t], [hw_i + e_, z_t]]
                    .iter()
                    .map(|[s, z]| [sg * s, *z])
                    .collect();
                let pts = ccw(pts);
                let prism =
                    extrude(&CrossSection::new(&[pts], FillRule::Positive), r1 - r0).rotate(90.0, 0.0, 90.0).translate([r0, 0.0, 0.0]);
                beads.push(rz(prism, *dir));
            }
        }
        if beads.is_empty() {
            body
        } else {
            beads.insert(0, body);
            lib.union(beads)
        }
    };
    let mut list: Vec<Manifold> = Vec::new();
    let one = piece();
    let cnt = p.n as usize;
    for i in 0..cnt {
        list.push(if i > 0 { one.translate([0.0, i as f64 * (wo + n(f, "gap")), 0.0]) } else { one.clone() });
    }
    if lid_on(f) {
        let cover = lid();
        for i in 0..cnt {
            list.push(cover.translate([0.0, -(wo / 2.0 + n(f, "gap") + hw_o) - i as f64 * (2.0 * hw_o + n(f, "gap")), 0.0]));
        }
    }
    lib.union(list)
}

/// `channelOutline(f, p)`: the channel's section across the run (s: left of the path, z: toward the opening) as one outline, without its grooves.
pub fn channel_outline(f: &Value, p: &ChannelPlan) -> Vec<P2> {
    let (a, w) = (p.wo / 2.0, n(f, "width") / 2.0);
    vec![[-a, 0.0], [a, 0.0], [a, p.top], [w, p.top], [w, n(f, "baseT")], [-w, n(f, "baseT")], [-w, p.top], [-a, p.top]]
}

/// `lidOutline(f, p, beads)`: the lid's section as it sits on the channel, without its beads (`beads` false) and with them.
pub fn lid_outline(f: &Value, p: &ChannelPlan, beads: bool) -> Vec<P2> {
    let (hw_i, hw_o, top) = (p.hw_i, p.hw_o, p.top);
    let (t, b) = (n(f, "thick"), n(f, "hook"));
    let z_t = t + n(f, "skirtH");
    let seat = |s: f64, z: f64| -> P2 { [s, top + t - z] };
    let inner = |sg: f64| -> Vec<P2> {
        if beads { vec![[sg * hw_i, z_t], [sg * (hw_i - b), z_t - b], [sg * hw_i, z_t - 2.0 * b]] } else { vec![[sg * hw_i, z_t]] }
    };
    let mut pts: Vec<P2> = vec![[-hw_o, 0.0], [hw_o, 0.0], [hw_o, z_t]];
    pts.extend(inner(1.0));
    pts.extend([[hw_i, t], [-hw_i, t]]);
    let mut left = inner(-1.0);
    left.reverse();
    pts.extend(left);
    pts.push([-hw_o, z_t]);
    pts.into_iter().map(|[s, z]| seat(s, z)).collect()
}

/// One piece of a path run: its solid, whether it is a channel or a lid, and the piece number.
pub struct RunPiece {
    pub m: Manifold,
    pub role: &'static str,
    pub i: usize,
}

/// What `pathChannel` made.
pub struct Run {
    pub list: Vec<RunPiece>,
    pub seated: bool,
    pub planar: bool,
    pub pieces: usize,
}

fn frame_matrix(q: &At) -> [f64; 16] {
    [q.t[0], q.t[1], q.t[2], 0.0, q.s[0], q.s[1], q.s[2], 0.0, q.u[0], q.u[1], q.u[2], 0.0, q.p[0], q.p[1], q.p[2], 1.0]
}
fn home_matrix(q: &At) -> [f64; 16] {
    let d = |v: [f64; 3]| -(v[0] * q.p[0] + v[1] * q.p[1] + v[2] * q.p[2]);
    [q.t[0], q.s[0], q.u[0], 0.0, q.t[1], q.s[1], q.u[1], 0.0, q.t[2], q.s[2], q.u[2], 0.0, d(q.t), d(q.s), d(q.u), 1.0]
}

/// `pathChannel(f, k)`: the channel along the typed path in pieces. The first piece starts at the origin heading +x; further pieces are laid side by side
/// (+y) and lids beside them (-y). Refused in words (`Err`) when the section cannot be carried.
pub fn path_channel(f: &Value, lib: &Lib) -> Result<Run, String> {
    let e_ = lib.e;
    let p = channel_plan(f);
    let (c, b, w2) = (n(f, "clearance"), n(f, "hook"), n(f, "width") / 2.0);
    let (top, tw, tf, e, hw_i, wo) = (p.top, p.tw, p.tf, p.e, p.hw_i, p.wo);
    let pp = path_of(jv::arr(f.get("path")));
    let cut = path_pieces(f, &p, &pp);
    let planar = path_planar(&pp);
    let seated = jv::s(f, "pathLid") == "on" || !planar;
    let step = 2.0 * std::f64::consts::PI / lib.res as f64;
    let sweep = |stations: &[At], loops: &[Vec<P2>]| -> Result<Manifold, String> {
        let st: Vec<Station> = stations.iter().map(|q| Station { p: q.p, t: q.t }).collect();
        Ok(carry_solid(&st, loops, stations[0].s, &|_, _| 0.0)?.0)
    };
    let set = |m: &Manifold, q: &At| m.transform_mat4(&frame_matrix(q));
    let home = |m: &Manifold, q: &At| m.transform_mat4(&home_matrix(q));
    let mut list: Vec<RunPiece> = Vec::new();
    let mut chan_top: Option<f64> = None;
    let mut lid_bottom: Option<f64> = None;
    for (i, pc) in cut.list.iter().enumerate() {
        let (in_a, in_b) = (pc.a + e, pc.b - e);
        let grooved = lid_on(f) && in_b - in_a > 1e-6;
        let breaks: Vec<f64> = if grooved { vec![in_a - c, in_a, in_b, in_b + c] } else { vec![] };
        let all = path_stations(&pp, pc.a, pc.b, step, &breaks);
        let slice = |u: f64, v: f64| -> Vec<At> { all.iter().filter(|q| q.at >= u - 1e-6 && q.at <= v + 1e-6).copied().collect() };
        let mut body = sweep(&all, &[channel_outline(f, &p)])?;
        let mut cuts: Vec<Manifold> = Vec::new();
        let mut adds: Vec<Manifold> = Vec::new();
        if grooved {
            let z0 = top - n(f, "skirtH") - c;
            let z1 = top - n(f, "skirtH") + 2.0 * b + c;
            let loops: Vec<Vec<P2>> = [1.0, -1.0]
                .iter()
                .map(|sg| {
                    vec![[sg * (wo / 2.0 - b), z0], [sg * (wo / 2.0 + e_), z0], [sg * (wo / 2.0 + e_), z1], [sg * (wo / 2.0 - b), z1]]
                })
                .collect();
            cuts.push(sweep(&slice(in_a - c, in_b + c), &loops)?);
        }
        let start = path_at(&pp, pc.a);
        let end = path_at(&pp, pc.b);
        let joint = |out: &mut Vec<Manifold>, q: &At, r0: f64, r1: f64, hw: f64, s0: f64, z0: f64, z1: f64, z2: f64| {
            out.push(set(&lib.bx(r0, -hw, z0, r1, hw, z1), q));
            for sg in [1.0, -1.0] {
                out.push(set(&lib.bx(r0, js::min(sg * s0, sg * hw), z0, r1, js::max(sg * s0, sg * hw), z2), q));
            }
        };
        if pc.socket {
            joint(&mut cuts, &start, -e_, n(f, "tongue") + c, w2 + tw + c, w2 - e_, -e_, tf + c, top + e_);
        }
        if pc.tongue {
            joint(&mut adds, &end, -e_, n(f, "tongue"), w2 + tw, w2, 0.0, tf, top);
        }
        for s in &pc.holes {
            let hole =
                Manifold::cylinder(n(f, "baseT") + 2.0 * e_, n(f, "hole") / 2.0, n(f, "hole") / 2.0, 48, false).translate([0.0, 0.0, -e_]);
            cuts.push(set(&hole, &path_at(&pp, *s)));
        }
        if !adds.is_empty() {
            adds.insert(0, body);
            body = lib.union(adds);
        }
        if !cuts.is_empty() {
            body = body.subtract(&lib.union(cuts));
        }
        body = home(&body, &start);
        let mut lid: Option<Manifold> = None;
        if lid_on(f) {
            let mut l = sweep(&all, &[lid_outline(f, &p, false)])?;
            if grooved {
                let z_t = n(f, "thick") + n(f, "skirtH");
                let at = |z: f64| top + n(f, "thick") - z;
                let beads: Vec<Vec<P2>> = [1.0, -1.0]
                    .iter()
                    .map(|sg| {
                        vec![
                            [sg * (hw_i + e_), at(z_t - 2.0 * b)],
                            [sg * hw_i, at(z_t - 2.0 * b)],
                            [sg * (hw_i - b), at(z_t - b)],
                            [sg * hw_i, at(z_t)],
                            [sg * (hw_i + e_), at(z_t)],
                        ]
                    })
                    .collect();
                l = lib.union(vec![l, sweep(&slice(in_a, in_b), &beads)?]);
            }
            l = home(&l, &start);
            if seated {
                l = l.translate([0.0, 0.0, SEAT_LIFT]);
            }
            lid = Some(l);
        }
        let (bmin, bmax) = body.bounding_box();
        let lb = lid.as_ref().filter(|_| seated).map(Manifold::bounding_box);
        let lo = js::min(bmin[1], lb.map_or(bmin[1], |x| x.0[1]));
        let hi = js::max(bmax[1], lb.map_or(bmax[1], |x| x.1[1]));
        let dy = chan_top.map_or(0.0, |t| t + n(f, "gap") - lo);
        chan_top = Some(hi + dy);
        if dy != 0.0 {
            body = body.translate([0.0, dy, 0.0]);
        }
        let body_min_y = body.bounding_box().0[1];
        list.push(RunPiece { m: body, role: "channel", i });
        if let Some(l) = lid {
            if seated {
                list.push(RunPiece { m: if dy != 0.0 { l.translate([0.0, dy, 0.0]) } else { l }, role: "lid", i });
            } else {
                let flat = l.rotate(180.0, 0.0, 0.0);
                let fb = flat.bounding_box();
                let floor = lid_bottom.unwrap_or(body_min_y);
                let moved = flat.translate([0.0, floor - n(f, "gap") - fb.1[1], -fb.0[2]]);
                lid_bottom = Some(moved.bounding_box().0[1]);
                list.push(RunPiece { m: moved, role: "lid", i });
            }
        }
    }
    list.sort_by(|x, y| x.i.cmp(&y.i).then((x.role != "channel").cmp(&(y.role != "channel"))));
    Ok(Run { list, seated, planar, pieces: cut.list.len() })
}

#[allow(clippy::too_many_lines)]
fn chain(f: &Value, lib: &Lib) -> Manifold {
    let e_ = lib.e;
    let fc = chain_facts(f, false);
    let (c, s, w2) = (n(f, "clearance"), n(f, "wall"), n(f, "width") / 2.0);
    let (h, pitch) = (fc.ho, fc.pitch);
    let r = h / 2.0;
    let (bx0, bx1) = (r + c, pitch - r - c);
    let y_a = w2 + s;
    let y_b0 = y_a + c;
    let y_b1 = y_b0 + s;
    let disc = |x: f64| lib.poly(&[lib.circle(r)]).translate([x, r]);
    let rect = |x0: f64, x1: f64| lib.poly(&[vec![[x0, 0.0], [x1, 0.0], [x1, h], [x0, h]]]);
    let slab = |cs: &CrossSection, y0: f64, y1: f64| extrude(cs, y1 - y0).rotate(90.0, 0.0, 0.0).translate([0.0, y1, 0.0]);
    let rear = cross_union(&[disc(0.0), rect(0.0, bx1)]);
    let front = cross_union(&[rect(bx0, pitch), disc(pitch)]);
    let mut parts: Vec<Manifold> = vec![lib.bx(bx0, -w2 - e_, 0.0, bx1, w2 + e_, s), lib.bx(bx0, -w2 - e_, h - s, bx1, w2 + e_, h)];
    let side = |sg: f64, a: f64, b: f64| (js::min(sg * a, sg * b), js::max(sg * a, sg * b));
    let pin = n(f, "pin");
    for sg in [1.0, -1.0] {
        let s1 = side(sg, y_b0, y_b1);
        let s2 = side(sg, w2, y_a);
        let s3 = side(sg, w2, y_b1);
        let s4 = side(sg, y_a - e_, y_b1);
        parts.push(slab(&rear, s1.0, s1.1));
        parts.push(slab(&front, s2.0, s2.1));
        parts.push(lib.bx(bx0, s3.0, 0.0, bx1, s3.1, h));
        parts.push(lib.cyl_y(pin / 2.0, s4.0, s4.1, pitch, r));
    }
    let mut link = lib.union(parts);
    for sg in [1.0, -1.0] {
        link = link.subtract(&lib.cyl_y(
            pin / 2.0 + c,
            js::min(sg * (y_b0 - e_), sg * (y_b1 + e_)),
            js::max(sg * (y_b0 - e_), sg * (y_b1 + e_)),
            0.0,
            r,
        ));
    }
    let x0 = -(n(f, "links") * pitch) / 2.0;
    let links: Vec<Manifold> = (0..n(f, "links").max(0.0) as usize).map(|i| link.translate([x0 + i as f64 * pitch, 0.0, 0.0])).collect();
    let Some(g) = end_facts(f) else { return lib.union(links) };
    let along = |pts: Vec<P2>, a: f64, b: f64| {
        extrude(&CrossSection::new(&[ccw(pts)], FillRule::Positive), b - a).rotate(90.0, 0.0, 90.0).translate([a, 0.0, 0.0])
    };
    let bracket = |pins: bool| -> Manifold {
        let l = g.l;
        let mut p: Vec<Manifold> = vec![lib.bx(g.step, -w2, 0.0, l, w2, s)];
        let wall = lib.poly(&[vec![[g.step, 0.0], [l, 0.0], [l, g.top], [g.step, g.top]]]);
        let half = cross_union(&[disc(0.0), rect(0.0, g.step + 0.5), wall.clone()]);
        for sg in [1.0, -1.0] {
            let (ha, hb) = if pins { (w2, y_a) } else { (y_b0, y_b1) };
            let (wa, wb) = if pins { (y_a, y_b1) } else { (w2, y_b0) };
            let h1 = side(sg, ha, hb);
            let w1 = side(sg, wa, wb);
            p.push(slab(&half, h1.0, h1.1));
            p.push(slab(&wall, w1.0, w1.1));
            if pins {
                let q = side(sg, y_a - e_, y_b1);
                p.push(lib.cyl_y(pin / 2.0, q.0, q.1, 0.0, r));
            }
        }
        let b = lib.union(p);
        let mut cuts: Vec<Manifold> = Vec::new();
        if !pins {
            for sg in [1.0, -1.0] {
                cuts.push(lib.cyl_y(
                    pin / 2.0 + c,
                    js::min(sg * (y_b0 - e_), sg * (y_b1 + e_)),
                    js::max(sg * (y_b0 - e_), sg * (y_b1 + e_)),
                    0.0,
                    r,
                ));
            }
        }
        let segs = lib.res as i32;
        for x in [g.u1, g.u2] {
            for y in [-g.yh, g.yh] {
                cuts.push(Manifold::cylinder(s + 2.0 * e_, g.hole / 2.0, g.hole / 2.0, segs, false).translate([x, y, -e_]));
                cuts.push(Manifold::cylinder(g.depth + e_, g.hole / 2.0, g.dk / 2.0 + e_, segs, false).translate([x, y, s - g.depth]));
            }
        }
        if g.cover {
            for sg in [1.0, -1.0] {
                let pts: Vec<P2> = [[w2 - e_, g.z0], [w2 + g.under, g.z0], [w2 + g.under, g.z_roof - g.under], [w2 - e_, g.z_roof + e_]]
                    .iter()
                    .map(|[y, z]| [sg * y, *z])
                    .collect();
                cuts.push(along(pts, g.u_stop, l + e_));
            }
        }
        b.subtract(&lib.union(cuts))
    };
    let cover = || -> Manifold {
        let (a, t, k) = (g.cover_w / 2.0, g.cover_t, g.under - c);
        along(vec![[-a, 0.0], [a, 0.0], [a, t - k], [a - k, t], [k - a, t], [-a, t - k]], 0.0, g.cover_l)
    };
    let mut extra: Vec<Manifold> = Vec::new();
    let y_cover = -(y_b1 + CHAIN_COVER_APART + g.cover_w / 2.0);
    let place = |m: &Manifold, fixed: bool, x: f64| {
        if fixed { m.mirror([1.0, 0.0, 0.0]).translate([x, 0.0, 0.0]) } else { m.translate([x, 0.0, 0.0]) }
    };
    for fixed in [true, false] {
        if !(if fixed { g.fixed } else { g.moving }) {
            continue;
        }
        let x = if fixed { x0 } else { x0 + n(f, "links") * pitch };
        extra.push(place(&bracket(fixed), fixed, x));
        if g.cover {
            extra.push(place(&cover().translate([g.u_stop + c, y_cover, 0.0]), fixed, x));
        }
    }
    let mut all = links;
    all.extend(extra);
    lib.union(all)
}
