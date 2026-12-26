//! beginner.js (0.7 LC.21) — what the Beginner menu style adds: shapes to drop, holes that subtract when grouped,
//! aligning, stacking, setting beside, mirroring across and dropping to the ground. Every shape is 20 mm across and
//! high, standing on z = 0, centred on its origin. Functions that take `ctx` work on the placements (`iids`) of that
//! definition (the open group); call them inside `Model::change`.

use crate::def::Def;
use crate::error::{Error, Res};
use crate::jsmath::JsMath;
use crate::meshin::{PolyIn, mesh_def_in};
use crate::model::Model;
use crate::ops::{Sel, add_polygon, flip_sel, ngon_pts, push_pull, rect_pts};
use crate::vec::{BBox, P3};
use regex::Regex;

pub const SIZE: f64 = 0.02;
pub const HOLE: &str = "beginner-hole";
pub const HOLE_COLOR: &str = "#9aa5b1";
pub const SHAPES: [&str; 7] = ["box", "cylinder", "sphere", "cone", "roof", "hole-box", "hole-cylinder"];
const S: f64 = SIZE;
const R: f64 = SIZE / 2.0;

/// `SHAPE_COLORS[shape]`.
pub fn shape_color(shape: &str) -> Option<&'static str> {
    match shape {
        "box" => Some("#c0392b"),
        "cylinder" => Some("#e67e22"),
        "sphere" => Some("#2e86de"),
        "cone" => Some("#27ae60"),
        "roof" => Some("#8e44ad"),
        _ => None,
    }
}

fn prism(d: &mut Def, pts: &[P3], h: f64) -> Res<()> {
    add_polygon(d, pts, None)?;
    let f = d.faces.first_key().ok_or(Error::Type)?;
    push_pull(d, f, h);
    Ok(())
}

fn make(m: &mut Model, base: &str, name: &str) -> Res<String> {
    match base {
        "box" | "cylinder" | "roof" => {
            let id = m.new_def("group", Some(name));
            let d = m.defs.get_mut(&id).ok_or(Error::Type)?;
            match base {
                "box" => prism(d, &rect_pts([-R, -R, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], S, S), S)?,
                "cylinder" => prism(d, &ngon_pts([0.0; 3], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0], R, 32.0), S)?,
                _ => {
                    add_polygon(d, &[[-R, -R, 0.0], [R, -R, 0.0], [0.0, -R, S]], None)?;
                    let f = d.faces.first_key().ok_or(Error::Type)?;
                    push_pull(d, f, S);
                    let lo = d.verts.values().fold(f64::INFINITY, |a, p| a.min(p[1]));
                    if lo < -R - 1e-9 {
                        let ids: Vec<f64> = d.verts.keys().collect();
                        for vid in ids {
                            if let Some(p) = d.verts.get(vid).copied() {
                                d.verts.set(vid, [p[0], p[1] + S, p[2]]);
                            }
                        }
                    }
                }
            }
            Ok(id)
        }
        "cone" => {
            let n = 32usize;
            let base_pts = ngon_pts([0.0; 3], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0], R, n as f64);
            let apex = [0.0, 0.0, S];
            let mut polys = vec![PolyIn { loops: vec![base_pts.iter().rev().copied().collect()], color: None }];
            for i in 0..n {
                polys.push(PolyIn { loops: vec![vec![base_pts[i], base_pts[(i + 1) % n], apex]], color: None });
            }
            Ok(mesh_def_in(m, &polys, Some(name), "group", &[]))
        }
        "sphere" => {
            let (seg, rings) = (24usize, 12usize);
            let p = |i: usize, j: usize| -> P3 {
                let th = std::f64::consts::PI * i as f64 / rings as f64;
                let ph = 2.0 * std::f64::consts::PI * j as f64 / seg as f64;
                [R * th.jsin() * ph.jcos(), R * th.jsin() * ph.jsin(), R - R * th.jcos()]
            };
            let mut polys = Vec::new();
            for i in 0..rings {
                for j in 0..seg {
                    let (a, b, c, dd) = (p(i, j), p(i + 1, j), p(i + 1, j + 1), p(i, j + 1));
                    let l = if i == 0 {
                        vec![a, c, b]
                    } else if i == rings - 1 {
                        vec![a, dd, b]
                    } else {
                        vec![a, dd, c, b]
                    };
                    polys.push(PolyIn { loops: vec![l], color: None });
                }
            }
            Ok(mesh_def_in(m, &polys, Some(name), "group", &[]))
        }
        _ => Err(Error::Msg(format!("unknown shape {base}"))),
    }
}

/// `buildShape(m, id, name)`: a new group definition (its `starter` marks it); returns its id.
pub fn build_shape(m: &mut Model, id: &str, name: &str) -> Res<String> {
    let hole = id.starts_with("hole-");
    let base = if hole { &id[5..] } else { id };
    if !["box", "cylinder", "sphere", "cone", "roof"].contains(&base) {
        return Err(Error::Msg(format!("unknown shape {id}")));
    }
    let did = make(m, base, name)?;
    let d = m.defs.get_mut(&did).ok_or(Error::Type)?;
    d.starter = Some(format!("{}{}", if hole { format!("{HOLE}-") } else { "beginner-".to_string() }, base));
    let faces: Vec<f64> = d.faces.keys().collect();
    crate::paint::paint_faces(d, &faces, Some(if hole { HOLE_COLOR } else { shape_color(base).unwrap_or(HOLE_COLOR) }))?;
    let edges: Vec<f64> = d.edges.keys().collect();
    crate::edges::soften_edges(d, &edges, 30.0);
    Ok(did)
}

fn hole_def(d: &Def) -> bool {
    d.starter.as_deref().is_some_and(|s| s == HOLE || s.starts_with(&format!("{HOLE}-")))
}
/// `isHole(model, inst)`: the placement `iid` of `ctx` stands for a hole.
pub fn is_hole(model: &Model, ctx: &str, iid: f64) -> bool {
    model.defs.get(ctx).and_then(|c| c.insts.get(iid)).and_then(|i| model.defs.get(&i.def)).is_some_and(hole_def)
}

/// `setHole(m, ctx, iids, on)`: placements → holes (on) or solids (off). → how many changed.
pub fn set_hole(m: &mut Model, ctx: &str, iids: &[f64], on: bool) -> Res<f64> {
    let mut n = 0.0;
    let (w_on, w_off) = (Regex::new(r"^beginner-(\w+)$"), Regex::new(r"^beginner-hole-(\w+)$"));
    let (Ok(w_on), Ok(w_off)) = (w_on, w_off) else { return Ok(0.0) };
    for &iid in iids {
        let Some(did) = m.defs.get(ctx).and_then(|c| c.insts.get(iid)).map(|i| i.def.clone()) else { continue };
        let Some(d) = m.defs.get_mut(&did) else { continue };
        if hole_def(d) == on {
            continue;
        }
        let mut color: Option<Option<String>> = None;
        if on {
            let shape = d.starter.as_deref().and_then(|s| w_on.captures(s)).map(|c| c[1].to_string());
            d.starter = Some(match &shape {
                Some(s) => format!("{HOLE}-{s}"),
                None => HOLE.to_string(),
            });
            if shape.is_some() {
                let faces: Vec<f64> = d.faces.keys().collect();
                crate::paint::paint_faces(d, &faces, Some(HOLE_COLOR))?;
            } else {
                color = Some(Some(HOLE_COLOR.to_string()));
            }
        } else {
            let shape = d.starter.as_deref().and_then(|s| w_off.captures(s)).map(|c| c[1].to_string());
            match shape.as_deref().and_then(|s| shape_color(s).map(|c| (s, c))) {
                Some((s, c)) => {
                    d.starter = Some(format!("beginner-{s}"));
                    let faces: Vec<f64> = d.faces.keys().collect();
                    crate::paint::paint_faces(d, &faces, Some(c))?;
                }
                None => {
                    d.starter = None;
                    color = Some(None);
                }
            }
        }
        if let Some(c) = color {
            if let Some(inst) = m.defs.get_mut(ctx).and_then(|c| c.insts.get_mut(iid)) {
                match c {
                    Some(c) => inst.color = Some(c),
                    None => {
                        if inst.color.as_deref() == Some(HOLE_COLOR) {
                            inst.color = None;
                        }
                    }
                }
            }
        }
        n += 1.0;
    }
    Ok(n)
}

/// `solidsAndHoles(model, ctx, iids)` → (solids, holes).
pub fn solids_and_holes(model: &Model, ctx: &str, iids: &[f64]) -> (Vec<f64>, Vec<f64>) {
    let (mut solids, mut holes) = (Vec::new(), Vec::new());
    for &iid in iids {
        if model.defs.get(ctx).is_some_and(|c| c.insts.has(iid)) {
            if is_hole(model, ctx, iid) {
                holes.push(iid);
            } else {
                solids.push(iid);
            }
        }
    }
    (solids, holes)
}

/// `placementBox(model, ctx, iid)`: {min, max} in the open context's coordinates.
pub fn placement_box(model: &Model, ctx: &str, iid: f64) -> Option<BBox> {
    let inst = model.defs.get(ctx)?.insts.get(iid)?;
    model.bbox(&inst.def, &inst.m)
}

fn move_by(m: &mut Model, ctx: &str, iid: f64, d: [f64; 3]) {
    if let Some(inst) = m.defs.get_mut(ctx).and_then(|c| c.insts.get_mut(iid)) {
        inst.m[12] += d[0];
        inst.m[13] += d[1];
        inst.m[14] += d[2];
    }
}
fn boxes_of(m: &Model, ctx: &str, iids: &[f64]) -> Vec<(f64, BBox)> {
    iids.iter().filter_map(|&iid| placement_box(m, ctx, iid).map(|b| (iid, b))).collect()
}
fn mid(b: &BBox, axis: usize) -> f64 {
    (b.min[axis] + b.max[axis]) / 2.0
}
/// Moves a placement by the offsets that are more than rounding. → 1 if it moved
fn nudge(m: &mut Model, ctx: &str, iid: f64, d: [f64; 3]) -> f64 {
    let v = d.map(|x| if x.abs() < 1e-9 { 0.0 } else { x });
    if !v.iter().any(|x| *x != 0.0) {
        return 0.0;
    }
    move_by(m, ctx, iid, v);
    1.0
}

/// `align(m, ctx, iids, axis, where, {anchor, centres})`: every placement moved so its box's min / middle / max
/// meets the selection box's (or the anchor's). → moved count
pub fn align(m: &mut Model, ctx: &str, iids: &[f64], axis: usize, where_: &str, anchor: Option<f64>, centres: bool) -> f64 {
    let boxes = boxes_of(m, ctx, iids);
    if boxes.len() < 2 {
        return 0.0;
    }
    let fixed = anchor.and_then(|a| boxes.iter().find(|(i, _)| *i == a).cloned());
    if anchor.is_some() && fixed.is_none() {
        return 0.0;
    }
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    let src: Vec<&(f64, BBox)> = match &fixed {
        Some(f) => vec![f],
        None => boxes.iter().collect(),
    };
    for (_, b) in src {
        lo = lo.min(b.min[axis]);
        hi = hi.max(b.max[axis]);
    }
    let target = match where_ {
        "min" => lo,
        "max" => hi,
        _ => (lo + hi) / 2.0,
    };
    let mut n = 0.0;
    for (iid, b) in &boxes {
        if Some(*iid) == anchor {
            continue;
        }
        let at = if !centres && where_ == "min" {
            b.min[axis]
        } else if !centres && where_ == "max" {
            b.max[axis]
        } else {
            mid(b, axis)
        };
        let mut v = [0.0; 3];
        v[axis] = target - at;
        n += nudge(m, ctx, *iid, v);
    }
    n
}

fn cmp(a: f64) -> std::cmp::Ordering {
    a.partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal)
}

/// `distribute(m, ctx, iids, axis)`: three or more shapes along one axis with equal gaps; the two outermost stay.
pub fn distribute(m: &mut Model, ctx: &str, iids: &[f64], axis: usize) -> f64 {
    let mut boxes = boxes_of(m, ctx, iids);
    boxes.sort_by(|p, q| {
        let a = p.1.min[axis] - q.1.min[axis];
        cmp(if a != 0.0 && !a.is_nan() { a } else { mid(&p.1, axis) - mid(&q.1, axis) })
    });
    if boxes.len() < 3 {
        return 0.0;
    }
    let (first, last) = (boxes[0].1.clone(), boxes[boxes.len() - 1].1.clone());
    let sizes: f64 = boxes.iter().map(|(_, b)| b.max[axis] - b.min[axis]).sum();
    let gap = (last.max[axis].max(first.max[axis]) - first.min[axis] - sizes) / (boxes.len() as f64 - 1.0);
    let mut edge = first.max[axis] + gap;
    let mut n = 0.0;
    for (iid, b) in &boxes[1..boxes.len() - 1] {
        let mut v = [0.0; 3];
        v[axis] = edge - b.min[axis];
        n += nudge(m, ctx, *iid, v);
        edge += b.max[axis] - b.min[axis] + gap;
    }
    n
}

/// `stack(m, ctx, iids, {anchor, plan})`: each other placement's bottom on the anchor's top ('center' also centres it).
pub fn stack(m: &mut Model, ctx: &str, iids: &[f64], anchor: f64, plan: &str) -> f64 {
    let boxes = boxes_of(m, ctx, iids);
    let Some((_, a)) = boxes.iter().find(|(i, _)| *i == anchor).cloned() else { return 0.0 };
    let center = plan == "center";
    let mut n = 0.0;
    for (iid, b) in &boxes {
        if *iid == anchor {
            continue;
        }
        let d = [if center { mid(&a, 0) - mid(b, 0) } else { 0.0 }, if center { mid(&a, 1) - mid(b, 1) } else { 0.0 }, a.max[2] - b.min[2]];
        n += nudge(m, ctx, *iid, d);
    }
    n
}

/// `beside(m, ctx, iids, {anchor, axis, side, gap})`: the others set in a row on that side of the anchor.
pub fn beside(m: &mut Model, ctx: &str, iids: &[f64], anchor: f64, axis: usize, side: f64, gap: f64) -> f64 {
    let boxes = boxes_of(m, ctx, iids);
    let Some((_, fixed)) = boxes.iter().find(|(i, _)| *i == anchor).cloned() else { return 0.0 };
    let s = if side < 0.0 { -1.0 } else { 1.0 };
    let mut rest: Vec<(f64, BBox)> = boxes.into_iter().filter(|(i, _)| *i != anchor).collect();
    rest.sort_by(|p, q| cmp(s * (mid(&p.1, axis) - mid(&q.1, axis))));
    let mut edge = if s > 0.0 { fixed.max[axis] } else { fixed.min[axis] };
    let mut n = 0.0;
    for (iid, b) in &rest {
        let mut v = [0.0; 3];
        v[axis] = edge + s * gap - if s > 0.0 { b.min[axis] } else { b.max[axis] };
        n += nudge(m, ctx, *iid, v);
        edge += s * (gap + b.max[axis] - b.min[axis]);
    }
    n
}

/// `mirrorAcross(m, ctx, iids, axis, {anchor, copy})`: the others mirrored across the plane through the middle of the
/// anchor's box, square to `axis`. → the selection of what was mirrored.
pub fn mirror_across(m: &mut Model, ctx: &str, iids: &[f64], axis: usize, anchor: f64, copy: bool) -> Vec<Sel> {
    let Some(fixed) = placement_box(m, ctx, anchor) else { return vec![] };
    let has = |m: &Model, i: f64| m.defs.get(ctx).is_some_and(|c| c.insts.has(i));
    let others: Vec<f64> = iids.iter().copied().filter(|i| *i != anchor && has(m, *i)).collect();
    if !iids.contains(&anchor) || others.is_empty() {
        return vec![];
    }
    let c = [mid(&fixed, 0), mid(&fixed, 1), mid(&fixed, 2)];
    let mut n = [0.0; 3];
    n[axis] = 1.0;
    let sel: Vec<Sel> = others.iter().map(|id| Sel::new("i", *id)).collect();
    match m.defs.get_mut(ctx) {
        Some(d) => flip_sel(d, &sel, c, n, copy),
        None => vec![],
    }
}

/// `dropToGround(m, ctx, iids)`: each placement moved down (or up) so it stands on z = 0. → moved count
pub fn drop_to_ground(m: &mut Model, ctx: &str, iids: &[f64]) -> f64 {
    let mut n = 0.0;
    for &iid in iids {
        let Some(b) = placement_box(m, ctx, iid) else { continue };
        if b.min[2].abs() < 1e-9 {
            continue;
        }
        move_by(m, ctx, iid, [0.0, 0.0, -b.min[2]]);
        n += 1.0;
    }
    n
}
