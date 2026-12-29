//! wall-stack-model.js (BimCraft 0.17.0), the writers that keep stacked walls one through every change: `stackSnapshot`, `keepStacks` (the
//! steps follow the one that was moved, take the type list's heights and types, and are deleted together), `stackHost` and
//! `stackMoveOpening` (a door or window asked for on a stack goes into the step that holds it) and `carryStacks` (copies keep their stack).
//! Also `readNiches` of model-openings.js, which `keepStacks` reads so that no niche stands across a joint.
//!
//! The pure parts (the types kept in the project, the marks, unstack, retype, `stepBands` ...) are in `wall_stack.rs`.

use cc_io_ifc::model::{Id, id_key};

use crate::api::{JsErr, R};
use crate::draw::m::{self, V2};
use crate::draw::niche_recess::{NicheWall, foreign_niche};
use crate::draw::openings::{opening_type, read_openings};
use crate::draw::wall_model::{ModelWall, StackMark, read_model_walls};
use crate::draw::wall_ops::{Ctx, after_wall_move, settle};
use crate::draw::wall_outlines::host_offset;
use crate::draw::wall_stack::{
    StackLines, StackType, join_stacks, offset_line, read_stack_types, step_bands, step_for, step_offsets, write_mark,
};
use crate::draw::wall_write::{NewWall, UpdateOpts, WallChanges, add_wall, delete_walls, type_thickness, update_wall, wall_type};
use crate::draw::writer::W;
use crate::wapi::P;

fn fail<T>(key: &str, fill: &[(&str, &str)]) -> R<T> {
    crate::draw::wall_stack::fail_with(key, fill)
}

/// A niche as `readNiches` gives it (only what the stack code reads of it).
#[derive(Clone, Debug, PartialEq)]
pub struct Niche {
    pub id: Id,
    pub guid: String,
    pub wall: Id,
    pub wall_guid: String,
    pub storey: Option<Id>,
    pub offset: f64,
    pub width: f64,
    pub height: f64,
    pub sill: f64,
    pub depth: f64,
    pub face: String,
    pub foreign: bool,
}

/// `readNiches(w, storey, walls)`
pub fn read_niches(w: &mut W<'_>, storey: Option<Id>, walls: &[ModelWall]) -> R<Vec<Niche>> {
    let host = w.host_index()?;
    let mut out = Vec::new();
    for id in w.ids("IFCOPENINGELEMENT") {
        let ps = w.read_pset(id, "CadCraft_Niche")?;
        let Some(wall_id) = host.void_host.get(&id_key(id)).copied() else { continue };
        let Some(wall) = walls.iter().find(|x| x.base.id == wall_id) else { continue };
        if storey.is_some() && wall.base.storey != storey {
            continue;
        }
        let line = w.must(id)?;
        if line.a("ObjectType").val_str().as_deref() == Some("CadCraft.Join") {
            continue; // MW.1531: a join's cut is not a niche
        }
        let guid = line.a("GlobalId").val_str().unwrap_or_default();
        let Some(ps) = ps else {
            // another program's recess: a niche when it is one box square to the face (niche-recess.js), else left as it is
            if !host.fills.contains_key(&id_key(id)) {
                let nw = NicheWall {
                    t: wall.base.t,
                    len: wall.base.len,
                    height: wall.base.height,
                    base_offset: wall.base.base_offset,
                    bulge: wall.bulge,
                    lp: wall.base.lp,
                };
                if let Ok(Some(b)) = foreign_niche(w, &line, &nw) {
                    out.push(Niche {
                        id,
                        guid,
                        wall: wall_id,
                        wall_guid: wall.base.guid.clone(),
                        storey: wall.base.storey,
                        offset: b.offset,
                        width: b.width,
                        height: b.height,
                        sill: b.sill,
                        depth: b.depth,
                        face: b.face.to_string(),
                        foreign: true,
                    });
                }
            }
            continue;
        };
        let lp = line.a("ObjectPlacement").href().ok_or_else(|| JsErr("TypeError: ObjectPlacement".into()))?;
        let mx = w.rel_matrix(wall.base.lp, lp)?;
        let width = ps.get("Width").map_or(f64::NAN, P::number) * w.unit_mm;
        out.push(Niche {
            id,
            guid,
            wall: wall_id,
            wall_guid: wall.base.guid.clone(),
            storey: wall.base.storey,
            offset: host_offset(wall.base.a, wall.base.b, wall.bulge, &mx, width),
            width,
            height: ps.get("Height").map_or(f64::NAN, P::number) * w.unit_mm,
            sill: mx[14] + wall.base.base_offset,
            depth: ps.get("Depth").map_or(f64::NAN, P::number) * w.unit_mm,
            face: if ps.get("Face").and_then(P::as_str).as_deref() == Some("right") { "right".into() } else { "left".into() },
            foreign: false,
        });
    }
    Ok(out)
}

/// `stackSnapshot(w)`: what the change may have to keep: the whole stacks as they are before it. None when the project has no stacked wall
/// types. Each stack: its id and its steps by step number.
pub type StackSnap = Vec<(String, Vec<Option<ModelWall>>)>;
pub fn stack_snapshot(w: &mut W<'_>) -> R<Option<StackSnap>> {
    if read_stack_types(w)?.is_empty() {
        return Ok(None);
    }
    let mut by: StackSnap = Vec::new();
    for x in read_model_walls(w, None)? {
        if !x.stack {
            continue;
        }
        let Some(mk) = x.stack_mark.clone() else { continue };
        let k = mk.k;
        if !(k >= 0.0 && k < 10_000.0 && k.fract() == 0.0) {
            continue;
        }
        let k = k as usize;
        let slot = match by.iter().position(|b| b.0 == mk.id) {
            Some(i) => i,
            None => {
                by.push((mk.id.clone(), Vec::new()));
                by.len() - 1
            }
        };
        let v = &mut by[slot].1;
        if v.len() <= k {
            v.resize(k + 1, None);
        }
        v[k] = Some(x);
    }
    Ok(Some(by))
}

fn near(p: V2, q: V2) -> bool {
    m::hypot(p[0] - q[0], p[1] - q[1]) <= 1e-6
}
fn num0(v: f64) -> f64 {
    if v != 0.0 && !v.is_nan() { v } else { 0.0 }
}
fn differs(a: f64, b: f64) -> bool {
    (num0(a) - num0(b)).abs() > 1e-6
}
fn line_moved(x: &ModelWall, p: &ModelWall) -> bool {
    !near(x.base.a, p.base.a) || !near(x.base.b, p.base.b) || differs(x.bulge, p.bulge) || x.base.ext_side != p.base.ext_side
}
fn mark_k(x: &ModelWall) -> usize {
    x.stack_mark.as_ref().map_or(0, |mk| if mk.k >= 0.0 && mk.k < 10_000.0 { mk.k as usize } else { 0 })
}

struct Plan {
    id: String,
    ty: StackType,
    have: Vec<Option<ModelWall>>,
    ext_side: String,
    bulge: f64,
    bands: Vec<(f64, f64)>,
    top_level: String,
    top_offset: f64,
    storey: Option<Id>,
    justification: String,
    a: V2,
    b: V2,
    t0: f64,
    thick: Vec<f64>,
    lines: Vec<(V2, V2)>,
}

/// `keepStacks(w, before, hooks)`: bring every stack into line. `before` = [`stack_snapshot`] (before the change).
pub fn keep_stacks(w: &mut W<'_>, ctx: &mut Ctx<'_>, before: Option<&StackSnap>) -> R<()> {
    let types = read_stack_types(w)?;
    if types.is_empty() {
        return Ok(());
    }
    let mut walls = read_model_walls(w, None)?;
    let mut groups: Vec<(String, Vec<ModelWall>)> = Vec::new();
    for x in &walls {
        if let Some(mk) = &x.stack_mark {
            match groups.iter_mut().find(|g| g.0 == mk.id) {
                Some(g) => g.1.push(x.clone()),
                None => groups.push((mk.id.clone(), vec![x.clone()])),
            }
        }
    }
    let mut dead: Vec<String> = Vec::new();
    // a step of a whole stack was deleted: the whole stack goes
    for (id, was) in before.into_iter().flatten() {
        let gone = was.iter().flatten().any(|p| !walls.iter().any(|x| x.base.guid == p.base.guid));
        if !gone {
            continue;
        }
        for p in was.iter().flatten() {
            if walls.iter().any(|x| x.base.guid == p.base.guid) {
                dead.push(p.base.guid.clone());
            }
        }
        groups.retain(|g| &g.0 != id);
    }
    let mut plans: Vec<Plan> = Vec::new();
    for (id, list) in &groups {
        let Some(mark) = list[0].stack_mark.clone() else { continue };
        let Some(ty) = types.iter().find(|t| t.id == mark.ty).cloned() else { continue };
        let pending = list.len() == 1 && mark.n == 0.0;
        let prev: Option<&Vec<Option<ModelWall>>> = before.and_then(|b| b.iter().find(|x| &x.0 == id)).map(|x| &x.1);
        let max_k = list.iter().map(|x| x.stack_mark.as_ref().map_or(0.0, |m| m.k)).fold(0.0, m::max);
        if !(max_k < 10_000.0) {
            continue;
        }
        let mut have: Vec<Option<ModelWall>> = vec![None; max_k as usize + 1];
        for x in list {
            let k = mark_k(x);
            if let Some(slot) = have.get_mut(k) {
                *slot = Some(x.clone());
            }
        }
        let whole = pending
            || (mark.n > 1.0
                && list.len() as f64 == mark.n
                && have.len() as f64 == mark.n
                && list.iter().all(|x| x.base.storey == list[0].base.storey));
        if !whole {
            continue; // a broken mark: plain walls
        }
        let n = ty.steps.len();
        let mut thick: Vec<f64> = Vec::new();
        for (key, _) in &ty.steps {
            let t = wall_type(w, key, ctx.starter_lod)?;
            if t.is_none() {
                return fail("stack.err.walltype", &[("name", &ty.name)]);
            }
            thick.push(type_thickness(t.as_ref()));
        }
        let need = |i: usize| -> R<ModelWall> {
            have.get(i).cloned().flatten().ok_or_else(|| JsErr("TypeError: Cannot read properties of undefined".into()))
        };
        let have0 = need(0)?;
        let mut drv = have0.clone();
        let mut offset_base = have0.base.base_offset;
        let top = have.last().cloned().flatten().ok_or_else(|| JsErr("TypeError: top".into()))?;
        let (top_level, top_offset) = (top.base.top_level.clone(), top.base.top_offset);
        let span = (top.base.base_offset + top.base.height) - have0.base.base_offset;
        let mut total = if pending { have0.base.height } else { span };
        if let Some(prev) = prev.filter(|_| !pending) {
            for k in 0..prev.len() {
                let (Some(x), Some(p)) = (have.get(k).and_then(|x| x.as_ref()), prev[k].as_ref()) else { continue };
                if x.base.type_key != p.base.type_key {
                    return fail("stack.err.type", &[("name", &ty.name)]);
                }
                if x.ts.is_some_and(|t| t != 0.0 && !t.is_nan()) {
                    return fail("stack.err.taper", &[]);
                }
                if k + 1 < prev.len()
                    && (differs(x.base.fixed_height, p.base.fixed_height)
                        || x.base.top_level != p.base.top_level
                        || differs(x.base.top_offset, p.base.top_offset))
                {
                    return fail("stack.err.height", &[("name", &ty.name)]);
                }
            }
            let moved: Vec<usize> = (0..prev.len())
                .filter(|&k| match (have.get(k).and_then(|x| x.as_ref()), prev[k].as_ref()) {
                    (Some(x), Some(p)) => line_moved(x, p) && (x.base.t - p.base.t).abs() < 0.5,
                    _ => false,
                })
                .collect();
            if !moved.is_empty() {
                let pick = if moved.contains(&0) { 0 } else { moved[0] };
                drv = need(pick)?;
            }
            let lifted: Vec<usize> = (0..prev.len())
                .filter(|&k| match (have.get(k).and_then(|x| x.as_ref()), prev[k].as_ref()) {
                    (Some(x), Some(p)) => differs(x.base.base_offset, p.base.base_offset),
                    _ => false,
                })
                .collect();
            let old_base = prev.first().and_then(|p| p.as_ref()).map_or(f64::NAN, |p| p.base.base_offset);
            let Some(old_top) = prev.last().and_then(|p| p.as_ref()) else { return Err(JsErr("TypeError: oldTop".into())) };
            offset_base = match lifted.first() {
                Some(&k) => {
                    let (x, p) = (need(k)?, prev[k].as_ref().ok_or_else(|| JsErr("TypeError: prev".into()))?);
                    old_base + (x.base.base_offset - p.base.base_offset)
                }
                None => old_base,
            };
            let top_edited = have.len() == prev.len()
                && ((differs(top.base.fixed_height, old_top.base.fixed_height) && top.base.top_level.is_empty())
                    || top.base.top_level != old_top.base.top_level
                    || differs(top.base.top_offset, old_top.base.top_offset));
            if top_edited && ty.steps.get(n.wrapping_sub(1)).is_some_and(|s| s.1.is_some()) {
                return fail("stack.err.height", &[("name", &ty.name)]);
            }
            let cum = if prev.len() > 1 { old_top.base.base_offset - old_base } else { 0.0 }; // what stood under the top step
            // a new top: the stack is as tall as the level it goes up to says, or as the lower steps plus the typed height
            total = if top_edited {
                if !top.base.top_level.is_empty() {
                    (top.base.base_offset + top.base.height) - offset_base
                } else {
                    cum + top.base.fixed_height
                }
            } else if !top.base.top_level.is_empty() {
                (top.base.base_offset + top.base.height) - offset_base
            } else {
                (old_top.base.base_offset + old_top.base.height) - old_base
            };
        }
        // the stack's line: the lowest step's, or worked back from the step that was moved
        let ext_side = drv.base.ext_side.clone();
        let offs = step_offsets(&ty.align, &thick, &ext_side);
        let drv_k = if pending { 0 } else { mark_k(&drv) };
        let have_t: Vec<f64> = have.iter().flatten().map(|x| x.base.t).collect();
        let drv_thick = step_offsets(&ty.align, &have_t, &ext_side);
        let (ba, bb) = if drv_k != 0 {
            offset_line(drv.base.a, drv.base.b, drv.bulge, -num0(drv_thick.get(drv_k).copied().unwrap_or(f64::NAN)))
        } else {
            (drv.base.a, drv.base.b)
        };
        let bulge = num0(drv.bulge);
        let heights: Vec<Option<f64>> = ty.steps.iter().map(|s| s.1).collect();
        let Some(bands) = step_bands(&heights, offset_base, total) else { return fail("stack.err.short", &[("name", &ty.name)]) };
        let lines: Vec<(V2, V2)> = offs.iter().map(|&o| offset_line(ba, bb, bulge, o)).collect();
        plans.push(Plan {
            id: id.clone(),
            ty,
            ext_side,
            bulge,
            bands,
            top_level,
            top_offset,
            storey: have0.base.storey,
            justification: have0.justification.to_string(),
            a: ba,
            b: bb,
            t0: thick.first().copied().unwrap_or(f64::NAN),
            thick,
            lines,
            have,
        });
    }
    {
        let mut sl: Vec<StackLines> = plans
            .iter()
            .map(|p| StackLines { storey: p.storey, a: p.a, b: p.b, bulge: p.bulge, lines: p.lines.clone(), thick: p.thick.clone() })
            .collect();
        join_stacks(&mut sl, 1.0);
        for (p, s) in plans.iter_mut().zip(sl) {
            p.lines = s.lines;
        }
    }
    walls = read_model_walls(w, None)?;
    let ops0 = ctx.host.read_openings(w, &walls)?;
    let plain: Vec<_> = walls.iter().map(|x| x.base.clone()).collect();
    let open_walls: Vec<String> = read_openings(w, None, &plain)?.into_iter().map(|o| o.wall_guid).collect();
    let niches = read_niches(w, None, &walls)?;
    let mut changed: Vec<String> = Vec::new();
    let mut storeys: Vec<Option<Id>> = Vec::new();
    let push_st = |s: &mut Vec<Option<Id>>, v: Option<Id>| {
        if !s.contains(&v) {
            s.push(v);
        }
    };
    if !dead.is_empty() {
        for s in delete_walls(w, &dead)? {
            push_st(&mut storeys, Some(s));
        }
    }
    let mut marked: Vec<(Id, StackMark)> = Vec::new();
    for p in &plans {
        let n = p.ty.steps.len();
        if p.have.len() > n {
            let extra: Vec<&ModelWall> = p.have.iter().skip(n).flatten().collect();
            if extra.iter().any(|x| open_walls.contains(&x.base.guid) || niches.iter().any(|o| o.wall_guid == x.base.guid)) {
                return fail("stack.err.opens", &[("name", &p.ty.name)]);
            }
            let del: Vec<String> = extra.iter().map(|x| x.base.guid.clone()).collect();
            delete_walls(w, &del)?;
            push_st(&mut storeys, p.storey);
        }
        for k in 0..n {
            let (s, band, line) = (&p.ty.steps[k], p.bands[k], p.lines[k]);
            let is_top = k == n - 1;
            let follow = is_top && s.1.is_none() && !p.top_level.is_empty();
            let just = if k == 0 { p.justification.clone() } else { p.ty.align.clone() };
            let Some(x) = p.have.get(k).and_then(|x| x.as_ref()) else {
                let Some(st) = p.storey else { return Err(JsErr("TypeError: storey".into())) };
                let mut nw = NewWall::new(st, line.0, line.1);
                nw.bulge = p.bulge;
                nw.type_key = s.0.clone();
                nw.base_offset = band.0;
                nw.top_level = if follow { p.top_level.clone() } else { String::new() };
                nw.top_offset = if follow { p.top_offset } else { 0.0 };
                nw.height = band.1;
                nw.ext_side = p.ext_side.clone();
                nw.justification = just;
                let (id, guid) = add_wall(w, &nw, ctx.starter_lod)?;
                marked.push((id, StackMark { id: p.id.clone(), ty: p.ty.id.clone(), k: k as f64, n: n as f64 }));
                if !changed.contains(&guid) {
                    changed.push(guid);
                }
                push_st(&mut storeys, p.storey);
                continue;
            };
            let mut ch = WallChanges::default();
            if x.base.type_key != s.0 {
                ch.type_key = Some(s.0.clone());
            }
            if !near(x.base.a, line.0) || !near(x.base.b, line.1) || ch.type_key.is_some() {
                ch.a = Some(line.0.to_vec());
                ch.b = Some(line.1.to_vec());
            }
            if differs(x.bulge, p.bulge) {
                ch.bulge = Some(p.bulge);
            }
            if x.base.ext_side != p.ext_side {
                ch.ext_side = Some(p.ext_side.clone());
            }
            if x.justification != just {
                ch.justification = Some(just.clone());
            }
            if differs(x.base.base_offset, band.0) {
                ch.base_offset = Some(band.0);
            }
            if follow {
                if x.base.top_level != p.top_level {
                    ch.top_level = Some(p.top_level.clone());
                }
                if differs(x.base.top_offset, p.top_offset) {
                    ch.top_offset = Some(p.top_offset);
                }
            } else if !x.base.top_level.is_empty() || differs(x.base.fixed_height, band.1) {
                ch.height = Some(band.1);
            }
            let any = ch.type_key.is_some()
                || ch.a.is_some()
                || ch.bulge.is_some()
                || ch.ext_side.is_some()
                || ch.justification.is_some()
                || ch.base_offset.is_some()
                || ch.top_level.is_some()
                || ch.top_offset.is_some()
                || ch.height.is_some();
            if any {
                // the location line is set from the plan's own numbers: no shift of the centre line when the type or side changes
                if (ch.justification.as_deref().is_some_and(|j| !j.is_empty())
                    || ch.ext_side.as_deref().is_some_and(|j| !j.is_empty())
                    || ch.type_key.is_some())
                    && ch.a.is_none()
                {
                    ch.a = Some(line.0.to_vec());
                    ch.b = Some(line.1.to_vec());
                }
                update_wall(w, &x.base.guid, &ch, &UpdateOpts { carry_joined: false, previous_type: None }, ctx.starter_lod)?;
                if !changed.contains(&x.base.guid) {
                    changed.push(x.base.guid.clone());
                }
                push_st(&mut storeys, p.storey);
            }
            if let Some(mk) = &x.stack_mark
                && (mk.n != n as f64 || mk.id != p.id)
            {
                marked.push((x.base.id, StackMark { id: p.id.clone(), ty: p.ty.id.clone(), k: k as f64, n: n as f64 }));
            }
        }
    }
    for (wall_id, mk) in &marked {
        write_mark(w, *wall_id, mk)?;
    }
    if !changed.is_empty() {
        let guids: Vec<String> = changed.iter().filter(|g| walls.iter().any(|x| &x.base.guid == *g)).cloned().collect();
        after_wall_move(w, ctx, &walls, &ops0, &guids, false)?;
    }
    if !changed.is_empty() || !dead.is_empty() || !marked.is_empty() {
        settle(w, ctx, &storeys, Some(&changed))?;
    }
    // no door, window or niche across a joint
    let now = read_model_walls(w, None)?;
    let plain_now: Vec<_> = now.iter().map(|x| x.base.clone()).collect();
    let doors = read_openings(w, None, &plain_now)?;
    let niches_now = read_niches(w, None, &now)?;
    for p in &plans {
        for x in &now {
            let Some(mk) = x.stack_mark.as_ref().filter(|_| x.stack && x.stack_mark.as_ref().is_some_and(|m| m.id == p.id)) else {
                continue;
            };
            let holes = doors
                .iter()
                .filter(|o| o.wall_guid == x.base.guid)
                .map(|o| (o.door, o.sill, o.height))
                .chain(niches_now.iter().filter(|o| o.wall_guid == x.base.guid).map(|o| (false, o.sill, o.height)));
            for (door, sill, height) in holes {
                let z = if door && mk.k == 0.0 { x.base.base_offset } else { num0(sill) }; // sills are measured from the level
                if z < x.base.base_offset - 0.5 || z + height > x.base.base_offset + x.base.height + 0.5 {
                    return fail("stack.err.joint", &[]);
                }
            }
        }
    }
    Ok(())
}

/// What `stackHost` takes and gives: the spec of a door or window to add (the fields it reads or changes).
#[derive(Clone, Debug, PartialEq)]
pub struct HostSpec {
    pub wall: String,
    pub type_key: String,
    pub sill: f64,
    pub height: f64,
    pub width: f64,
    pub offset: f64,
}

/// `stackHost(w, spec)`: a door or window asked for on a step of a stack goes into the step that holds it, at the same place along the wall.
/// A plain wall: the spec unchanged.
pub fn stack_host(w: &mut W<'_>, spec: &HostSpec) -> R<HostSpec> {
    let walls = read_model_walls(w, None)?;
    let Some(x) = walls.iter().find(|y| y.base.guid == spec.wall) else { return Ok(spec.clone()) };
    let Some(mk) = x.stack_mark.as_ref().filter(|_| x.stack) else { return Ok(spec.clone()) };
    let mut steps: Vec<&ModelWall> = walls.iter().filter(|y| y.stack && y.stack_mark.as_ref().is_some_and(|m| m.id == mk.id)).collect();
    steps.sort_by(|p, q| mark_k(p).cmp(&mark_k(q)));
    let ty = opening_type(&spec.type_key);
    let is_door = ty.as_ref().is_some_and(|t| t.door);
    let base = steps.first().map_or(f64::NAN, |s| s.base.base_offset);
    let sill = if is_door {
        base
    } else if spec.sill.is_finite() {
        spec.sill
    } else {
        ty.as_ref().map_or(0.0, |t| t.sill)
    };
    let heights: Vec<f64> = steps.iter().map(|y| y.base.height).collect();
    let h = if spec.height > 0.0 { spec.height } else { ty.as_ref().map_or(0.0, |t| t.height) };
    let Some((k, _)) = step_for(&heights, sill - base, h) else { return fail("stack.err.joint", &[]) };
    let to = steps[k];
    if to.base.guid == x.base.guid {
        return Ok(spec.clone());
    }
    let u = [(x.base.b[0] - x.base.a[0]) / x.base.len, (x.base.b[1] - x.base.a[1]) / x.base.len];
    let v = [(to.base.b[0] - to.base.a[0]) / to.base.len, (to.base.b[1] - to.base.a[1]) / to.base.len];
    let at = if spec.offset.is_finite() {
        spec.offset
    } else {
        (x.base.len - if spec.width != 0.0 && !spec.width.is_nan() { spec.width } else { ty.as_ref().map_or(0.0, |t| t.width) }) / 2.0
    };
    let p = [x.base.a[0] + u[0] * at, x.base.a[1] + u[1] * at];
    let truthy_bulge = x.bulge != 0.0 && !x.bulge.is_nan();
    let offset = if truthy_bulge { at } else { (p[0] - to.base.a[0]) * v[0] + (p[1] - to.base.a[1]) * v[1] };
    Ok(HostSpec { wall: to.base.guid.clone(), offset, ..spec.clone() })
}

/// What `stackMoveOpening` changes of a door or window (each given or not).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OpeningMove {
    pub wall: Option<String>,
    pub type_key: Option<String>,
    pub sill: Option<f64>,
    pub height: Option<f64>,
    pub width: Option<f64>,
    pub offset: Option<f64>,
}
/// `stackMoveOpening(w, opening, changes)`: a door or window already placed, moved or resized: on a stack it goes to the step that holds it.
pub fn stack_move_opening(w: &mut W<'_>, opening: &str, c: &OpeningMove) -> R<OpeningMove> {
    let walls = read_model_walls(w, None)?;
    let plain: Vec<_> = walls.iter().map(|x| x.base.clone()).collect();
    let Some(o) = read_openings(w, None, &plain)?.into_iter().find(|q| q.guid == opening) else { return Ok(c.clone()) };
    let wg = c.wall.clone().unwrap_or_else(|| o.wall_guid.clone());
    let Some(to) = walls.iter().find(|y| y.base.guid == wg) else { return Ok(c.clone()) };
    if !to.stack {
        return Ok(c.clone());
    }
    let s = stack_host(
        w,
        &HostSpec {
            wall: to.base.guid.clone(),
            type_key: c.type_key.clone().unwrap_or_else(|| o.type_key.clone()),
            sill: c.sill.unwrap_or(o.sill),
            height: c.height.unwrap_or(o.height),
            width: c.width.unwrap_or(o.width),
            offset: c.offset.unwrap_or(o.offset),
        },
    )?;
    if s.wall == to.base.guid {
        return Ok(c.clone());
    }
    Ok(OpeningMove { wall: Some(s.wall), offset: Some(s.offset), sill: Some(c.sill.unwrap_or(o.sill)), ..c.clone() })
}

/// `carryStacks(w, walls, pairs)`: copies of walls keep their stack when every step was copied: `pairs` = (source GlobalId, copy GlobalId).
pub fn carry_stacks(w: &mut W<'_>, walls: &[ModelWall], pairs: &[(String, String)]) -> R<()> {
    let to = |g: &str| pairs.iter().find(|p| p.0 == g).map(|p| p.1.clone());
    let mut by: Vec<(String, Vec<&ModelWall>)> = Vec::new();
    for x in walls {
        if x.stack
            && to(&x.base.guid).is_some()
            && let Some(mk) = &x.stack_mark
        {
            match by.iter_mut().find(|b| b.0 == mk.id) {
                Some(b) => b.1.push(x),
                None => by.push((mk.id.clone(), vec![x])),
            }
        }
    }
    for (_, list) in by {
        let Some(n) = list[0].stack_mark.as_ref().map(|m| m.n) else { continue };
        if list.len() as f64 != n {
            continue;
        }
        let Some(first) = list.iter().find(|x| x.stack_mark.as_ref().is_some_and(|m| m.k == 0.0)) else { continue };
        let Some(id) = to(&first.base.guid) else { continue };
        for x in list {
            let (Some(mk), Some(cg)) = (&x.stack_mark, to(&x.base.guid)) else { continue };
            let wid = w.by_guid(&cg)?.ok_or_else(|| JsErr("TypeError: copy".into()))?;
            write_mark(w, wid, &StackMark { id: id.clone(), ty: mk.ty.clone(), k: mk.k, n })?;
        }
    }
    Ok(())
}
