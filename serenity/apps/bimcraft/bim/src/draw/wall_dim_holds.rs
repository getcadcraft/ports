//! wall-dim-holds.js — MW.542: Lock this dimension between a grid line, a column, a door or window or a wall end. The hold is the ordinary
//! `dim` hold with `pair` and `follow` (walls_hold `pair_follow` / `pair_check`); this module knows the model. `keep_dim_holds` runs at the
//! end of every model change (wall_ops `Follow::DimHolds`), so however an element was moved the follower comes along in the same undo step.
//!
//! The JavaScript's refusals are catalog keys; their `fill` parameters are not kept, as everywhere in this crate. The columns come in
//! through [`ColumnHost`] (model-columns.js is another module). `setPairValue` is `op(...)` around [`set_pair_value_in`].

use cc_io_ifc::model::Id;
use serde_json::{Value as J, json};

use crate::api::{JsErr, R};
use crate::draw::m::{self, V2};
use crate::draw::model_grids::{GridHooks, change_grid_axis_in, read_grids, to_plan};
use crate::draw::openings17::{OpeningChange17, read_openings, update_opening};
use crate::draw::tr::t0;
use crate::draw::wall_dim_refs::{
    ColumnHost, DimCtx, GridRef, OpenRef, PairGeom, pair_geom, plain_pair, ref_key, ref_kind, ref_line, ref_point,
};
use crate::draw::wall_dimensions::{WallDim, read_wall_dimensions, resolve_dimension, save_wall_dimension_in};
use crate::draw::wall_model::{ModelWall, read_model_walls};
use crate::draw::wall_ops::{Ctx, after_wall_move, settle};
use crate::draw::wall_square::{rows_of, square_move};
use crate::draw::wall_tools::{hold_plan, read_holds, write_holds_in};
use crate::draw::wall_write::{UpdateOpts, WallChanges, update_wall};
use crate::draw::walls_hold::{ChainDim, DimRes, PairCheck, PairFollow, chain_of, distance_to, h_str, pair_check, pair_follow, truthy};
use crate::draw::writer::{W, key_err};
use crate::pin_core::is_pinned;

/// What the follow-ups of a change need besides the writer: the wall functions' context and the columns.
pub struct Env<'a, 'h> {
    pub ctx: &'a mut Ctx<'h>,
    pub cols: &'a mut dyn ColumnHost,
}

fn refuse<T>(key: &str) -> R<T> {
    Err(key_err(key))
}
fn parallel(a: V2, b: V2) -> bool {
    (a[0] * b[1] - a[1] * b[0]).abs() < m::sin(0.5 * std::f64::consts::PI / 180.0)
}
const EQ_TOL: f64 = 0.5;
fn sdot(a: V2, b: V2) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}
fn refs_of(d: &WallDim) -> Vec<J> {
    d.refs()
}
fn level_walls(walls: &[ModelWall], storey: Option<Id>) -> Vec<ModelWall> {
    walls.iter().filter(|x| x.base.storey == storey).cloned().collect()
}
fn dim_of<'a>(dims: &'a [WallDim], key: &str) -> Option<&'a WallDim> {
    dims.iter().find(|x| x.guid.as_deref() == Some(key))
}

/// `dimContext(w, storey, walls)`: what the points of a level's dimensions can sit on, in that level's plan.
pub fn dim_context(w: &mut W<'_>, storey: Option<Id>, walls: &[ModelWall], cols: &mut dyn ColumnHost) -> R<DimCtx> {
    let mut c = DimCtx::default();
    let Some(st) = storey else { return Ok(c) };
    if let Ok(gs) = read_grids(w).and_then(|g| to_plan(w, st, &g)) {
        for g in gs {
            for a in &g.axes {
                c.grids.push(GridRef { tag: a.tag.clone(), a: a.a, b: a.b, id: Some(g.id) });
            }
        }
    }
    if let Ok(cs) = cols.read_columns(w, st) {
        c.columns = cs;
    }
    let plain: Vec<ModelWall> = walls.to_vec();
    if let Ok(os) = read_openings(w, Some(st), &plain) {
        c.openings = os
            .iter()
            .map(|o| OpenRef {
                guid: o.guid.clone(),
                wall_guid: o.wall_guid.clone(),
                offset: o.offset,
                width: o.width,
                id: Some(o.id),
                kind: o.kind().to_string(),
            })
            .collect();
    }
    Ok(c)
}
/// The model element of a reference: `(id, pinned)`.
fn element(w: &mut W<'_>, r: &J, walls: &[ModelWall], ctx: &DimCtx) -> (Option<Id>, bool) {
    let s = |k: &str| r.get(k).and_then(|v| v.as_str());
    let id = match ref_kind(r) {
        "grid" => ctx.grids.iter().find(|g| Some(g.tag.as_str()) == s("grid")).and_then(|g| g.id),
        "column" => ctx.columns.iter().find(|c| Some(c.guid.as_str()) == s("column")).and_then(|c| c.id),
        "opening" => ctx.openings.iter().find(|o| Some(o.guid.as_str()) == s("opening")).and_then(|o| o.id),
        _ => walls.iter().find(|x| Some(x.base.guid.as_str()) == s("wall")).map(|x| x.base.id),
    };
    let pinned = id.is_some_and(|i| is_pinned(w, i));
    (id, pinned)
}
/// `followOf(w, d, walls, ctx)`: which side would follow a lock on this dimension.
pub fn follow_of(w: &mut W<'_>, d: &WallDim, walls: &[ModelWall], ctx: &DimCtx) -> PairFollow {
    let refs = refs_of(d);
    if plain_pair(&J::Array(refs.clone())) {
        return PairFollow::Follow(1);
    }
    let kinds = [ref_kind(&refs[0]), ref_kind(&refs[1])];
    let pinned = [element(w, &refs[0], walls, ctx).1, element(w, &refs[1], walls, ctx).1];
    pair_follow(kinds, pinned)
}

/// An element that already follows a lock and the direction it is held in.
struct Follower {
    key: String,
    dir: V2,
    kind: String,
}
fn followers(w: &mut W<'_>, env: &mut Env<'_, '_>, walls: &[ModelWall], holds: &[J]) -> R<Vec<Follower>> {
    let mut out = Vec::new();
    let dims = read_wall_dimensions(w)?;
    let normal = |x: &ModelWall| -> V2 {
        let u = m::sub(x.base.b, x.base.a);
        let l = m::hypot(u[0], u[1]);
        let l = if l == 0.0 || l.is_nan() { 1.0 } else { l };
        [-u[1] / l, u[0] / l]
    };
    for h in holds {
        let kind = h_str(h, "kind").unwrap_or("");
        if kind == "line" || kind == "eq" {
            let gs: Vec<String> = if kind == "eq" {
                let all = strs(h.get("walls"));
                if all.len() > 2 { all[1..all.len() - 1].to_vec() } else { vec![] }
            } else {
                vec![h_str(h, "wall").unwrap_or("").to_string()]
            };
            for g in gs {
                if let Some(x) = walls.iter().find(|y| y.base.guid == g) {
                    out.push(Follower { key: format!("w:{g}"), dir: normal(x), kind: kind.to_string() });
                }
            }
        }
        if kind != "dim" || !truthy(h.get("pair").unwrap_or(&J::Null)) {
            continue;
        }
        let Some(d) = h_str(h, "dim").and_then(|k| dim_of(&dims, k)) else { continue };
        if d.issue.is_some() {
            continue;
        }
        let ctx = dim_context(w, d.storey, walls, &mut *env.cols)?;
        let r = pair_geom(&refs_of(d), &level_walls(walls, d.storey), &ctx);
        let f = h.get("follow").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
        if let (Some(r), Some(rf)) = (r, refs_of(d).get(f)) {
            out.push(Follower { key: ref_key(rf), dir: r.dir, kind: "dim".into() });
        }
    }
    Ok(out)
}
fn strs(v: Option<&J>) -> Vec<String> {
    match v {
        Some(J::Array(a)) => a.iter().map(|x| x.as_str().unwrap_or("").to_string()).collect(),
        _ => vec![],
    }
}
/// `oneLockPerWall(w, walls, wallGuid, dir)`: a wall that already follows a lock in this direction refuses a second one.
pub fn one_lock_per_wall(w: &mut W<'_>, env: &mut Env<'_, '_>, walls: &[ModelWall], wall_guid: &str, dir: V2) -> R<()> {
    let holds = read_holds(w)?;
    let key = format!("w:{wall_guid}");
    if followers(w, env, walls, &holds)?.iter().any(|f| f.kind == "dim" && f.key == key && parallel(f.dir, dir)) {
        return refuse("walls.err.twolocks");
    }
    Ok(())
}
/// `plainLockFits(w, walls, d)`: a plain wall-to-wall lock between two walls that both already follow other locks could never be kept.
pub fn plain_lock_fits(w: &mut W<'_>, env: &mut Env<'_, '_>, walls: &[ModelWall], d: &WallDim) -> R<()> {
    let refs = refs_of(d);
    if !plain_pair(&J::Array(refs.clone())) {
        return Ok(());
    }
    let r = resolve_dimension(d, walls, None);
    if !r.ok() {
        return Ok(());
    }
    let u = [(r.b[0] - r.a[0]) / r.value, (r.b[1] - r.a[1]) / r.value];
    let holds = read_holds(w)?;
    let mine: Vec<Follower> = followers(w, env, walls, &holds)?.into_iter().filter(|f| f.kind == "dim" && parallel(f.dir, u)).collect();
    if refs.iter().all(|rf| mine.iter().any(|f| f.key == format!("w:{}", rf.get("wall").and_then(|v| v.as_str()).unwrap_or("undefined")))) {
        return refuse("walls.err.twolocks");
    }
    Ok(())
}
/// `pairHold(w, h, d, walls)`: the hold of a pair, checked and complete: refused in words when it cannot be kept.
pub fn pair_hold(w: &mut W<'_>, env: &mut Env<'_, '_>, h: &J, d: &WallDim, walls: &[ModelWall]) -> R<J> {
    let level = level_walls(walls, d.storey);
    let ctx = dim_context(w, d.storey, walls, &mut *env.cols)?;
    let r = resolve_dimension(d, walls, Some(&ctx));
    let refs = refs_of(d);
    let g = if r.ok() { pair_geom(&refs, &level, &ctx) } else { None };
    let Some(g) = g else { return refuse("walls.err.holdnone") };
    let f = match follow_of(w, d, walls, &ctx) {
        PairFollow::Err(e) => return refuse(e),
        PairFollow::Follow(f) => f,
    };
    let kinds: Vec<&str> = refs.iter().map(ref_kind).collect();
    if kinds.iter().all(|k| *k == "wall" || *k == "grid") {
        let a = ref_line(&refs[0], &level, &ctx);
        let b = ref_line(&refs[1], &level, &ctx);
        let (Some(a), Some(b)) = (a, b) else { return refuse("walls.err.notparallel") };
        let la = crate::draw::walls_hold::LineP { p: a.p, u: a.u };
        let lb = crate::draw::walls_hold::LineP { p: b.p, u: b.u };
        if distance_to(&la, &lb).is_none() {
            return refuse("walls.err.notparallel");
        }
    }
    let key = ref_key(&refs[f]);
    let dim_id = h_str(h, "dim").unwrap_or("").to_string();
    let others: Vec<J> = read_holds(w)?.into_iter().filter(|y| h_str(y, "dim") != Some(dim_id.as_str())).collect();
    for x in followers(w, env, walls, &others)? {
        if x.key == key && parallel(x.dir, g.dir) {
            return refuse(if x.kind == "eq" { "walls.err.held" } else { "walls.err.twolocks" });
        }
    }
    let mut out = h.clone();
    if let Some(o) = out.as_object_mut() {
        o.insert("value".into(), crate::js::jn(r.value));
        o.insert("pair".into(), J::Bool(true));
        o.insert("follow".into(), json!(f));
    }
    Ok(out)
}
/// `pairAlive(w, h)`: is everything a pair hold names still there? (liveHolds drops it otherwise.)
pub fn pair_alive(w: &mut W<'_>, env: &mut Env<'_, '_>, dim: &str) -> R<bool> {
    let dims = read_wall_dimensions(w)?;
    let Some(d) = dim_of(&dims, dim) else { return Ok(false) };
    if d.issue.is_some() {
        return Ok(true);
    }
    let walls = read_model_walls(w, None)?;
    let ctx = dim_context(w, d.storey, &walls, &mut *env.cols)?;
    Ok(resolve_dimension(d, &walls, Some(&ctx)).status != "missing")
}

/// `moveFollower(w, d, ref, shift, walls, ctx)`: move the follower of a dimension by `shift` (plan mm of its level).
fn move_follower(w: &mut W<'_>, env: &mut Env<'_, '_>, d: &WallDim, r: &J, shift: V2, walls: &[ModelWall], ctx: &DimCtx) -> R<()> {
    let (_, pinned) = element(w, r, walls, ctx);
    if pinned {
        return refuse("walls.err.dimpinned");
    }
    let s = |k: &str| r.get(k).and_then(|v| v.as_str());
    match ref_kind(r) {
        "column" => {
            let Some(c) = ctx.columns.iter().find(|x| Some(x.guid.as_str()) == s("column")).cloned() else {
                return Err(JsErr("Cannot read properties of undefined (reading 'at')".into()));
            };
            env.cols.remake_column(w, &c, [c.at[0] + shift[0], c.at[1] + shift[1]])?;
        }
        "grid" => {
            let tag = s("grid").unwrap_or("");
            let Some(x) = ctx.grids.iter().find(|g| g.tag == tag) else {
                return Err(JsErr("Cannot read properties of undefined (reading 'a')".into()));
            };
            let add = |p: V2| json!([crate::js::jn(p[0] + shift[0]), crate::js::jn(p[1] + shift[1])]);
            let storey = match d.storey {
                Some(s) => w.guid_of(s)?,
                None => None,
            };
            let c = json!({ "a": add(x.a), "b": add(x.b), "storey": storey });
            let mut after = |w: &mut W<'_>, tag: &str, new_tag: &str| -> R<()> {
                let mut e = Env { ctx: &mut *env.ctx, cols: &mut *env.cols };
                crate::draw::wall_tools::after_grid_move(w, &mut e, tag, new_tag).map(|_| ())
            };
            let mut hooks = GridHooks { after_move: Some(&mut after), ..Default::default() };
            change_grid_axis_in(w, tag, &c, &mut hooks)?;
        }
        "opening" => {
            let Some(o) = ctx.openings.iter().find(|x| Some(x.guid.as_str()) == s("opening")).cloned() else {
                return Err(JsErr("Cannot read properties of undefined (reading 'wallGuid')".into()));
            };
            let Some(host) = walls.iter().find(|x| x.base.guid == o.wall_guid) else {
                return Err(JsErr("Cannot read properties of undefined (reading 'b')".into()));
            };
            let u = m::sub(host.base.b, host.base.a);
            let l = m::hypot(u[0], u[1]);
            let off = o.offset + (shift[0] * u[0] + shift[1] * u[1]) / l;
            if off < -0.5 || off + o.width > l + 0.5 {
                return refuse("walls.err.dimoffwall");
            }
            let ch = OpeningChange17 { offset: Some(m::max(0.0, m::min(l - o.width, off))), ..Default::default() };
            update_opening(w, &o.guid, &ch)?;
            settle(w, env.ctx, &[host.base.storey], Some(std::slice::from_ref(&host.base.guid)))?;
            if let Some(st) = host.base.storey {
                env.ctx.host.sync_residential(w, st)?;
            }
        }
        _ => {
            let Some(wall) = walls.iter().find(|x| Some(x.base.guid.as_str()) == s("wall")) else {
                return Err(JsErr("Cannot read properties of undefined (reading 'b')".into()));
            };
            let u = m::sub(wall.base.b, wall.base.a);
            let l = m::hypot(u[0], u[1]);
            let n = [-u[1] / l, u[0] / l];
            let mg = m::hypot(shift[0], shift[1]);
            let k2 = if mg != 0.0 && !mg.is_nan() { (n[0] * shift[0] + n[1] * shift[1]) / mg } else { 0.0 };
            if k2.abs() < 0.05 {
                return refuse("walls.dim.nomove");
            }
            let level = level_walls(walls, wall.base.storey);
            let ops0 = env.ctx.host.read_openings(w, walls)?;
            let plan = square_move(&rows_of(&level), &wall.base.guid, mg / k2, None)?;
            let plan = hold_plan(w, env, walls, &plan, std::slice::from_ref(&wall.base.guid))?;
            let guids: Vec<String> = plan.items.iter().map(|x| x.0.clone()).collect();
            for (g, mv) in &plan.items {
                let ch = WallChanges { a: Some(mv.a.to_vec()), b: Some(mv.b.to_vec()), ..Default::default() };
                update_wall(w, g, &ch, &UpdateOpts { carry_joined: false, previous_type: None }, env.ctx.starter_lod)?;
            }
            if !guids.is_empty() {
                after_wall_move(w, env.ctx, walls, &ops0, &guids, false)?;
                settle(w, env.ctx, &[wall.base.storey], Some(&guids))?;
            }
        }
    }
    Ok(())
}

fn hold_str(h: &J, k: &str) -> String {
    h_str(h, k).unwrap_or("").to_string()
}
fn num(v: Option<&J>) -> f64 {
    v.and_then(|x| x.as_f64()).unwrap_or(f64::NAN)
}
fn pair_dir_geom(w: &mut W<'_>, env: &mut Env<'_, '_>, d: &WallDim, walls: &[ModelWall]) -> R<(DimCtx, Option<PairGeom>)> {
    let ctx = dim_context(w, d.storey, walls, &mut *env.cols)?;
    let g = pair_geom(&refs_of(d), &level_walls(walls, d.storey), &ctx);
    Ok((ctx, g))
}
/// `keepDimHolds(w)`: after a change: every locked pair back to its value, its follower moving; what cannot be kept refuses the whole change.
pub fn keep_dim_holds(w: &mut W<'_>, env: &mut Env<'_, '_>) -> R<()> {
    keep_eq_chains(w, env)?; // MW.323: chains held equal through openings, columns and grid lines
    let is_pair = |h: &J| h_str(h, "kind") == Some("dim") && truthy(h.get("pair").unwrap_or(&J::Null));
    if !read_holds(w)?.iter().any(is_pair) {
        return Ok(());
    }
    let mut fixed: Vec<String> = Vec::new();
    for _pass in 0..12 {
        let dims = read_wall_dimensions(w)?;
        let walls = read_model_walls(w, None)?;
        let mut moved = false;
        for h in read_holds(w)?.iter().filter(|x| is_pair(x)) {
            let Some(d) = dim_of(&dims, &hold_str(h, "dim")).filter(|d| d.issue.is_none()) else { continue };
            let (ctx, g) = pair_dir_geom(w, env, d, &walls)?;
            let Some(g) = g else {
                // something it names is gone (a grid line, column, door or wall taken away): so is its lock
                let id = hold_str(h, "id");
                let left: Vec<J> = read_holds(w)?.into_iter().filter(|x| hold_str(x, "id") != id).collect();
                write_holds_in(w, &left)?;
                moved = true;
                break;
            };
            let was: Option<[V2; 2]> = serde_json::from_str::<J>(&d.geometry).ok().and_then(|v| v.get(2).cloned()).and_then(|a| {
                let p = |i: usize| -> Option<V2> { Some([a.get(i)?.get(0)?.as_f64()?, a.get(i)?.get(1)?.as_f64()?]) };
                match a.as_array() {
                    Some(l) if l.len() == 2 => Some([p(0)?, p(1)?]),
                    _ => None,
                }
            });
            let f = h.get("follow").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            let refs = refs_of(d);
            let key = ref_key(&refs[f]);
            let c = pair_check(g.p, was, g.dir, num(h.get("value")), f, fixed.contains(&key));
            match c {
                PairCheck::Kept => continue,
                PairCheck::Err(e) => return refuse(e),
                PairCheck::Shift(s) => {
                    move_follower(w, env, d, &refs[f], s, &walls, &ctx)?;
                    fixed.push(key);
                    moved = true;
                    break; // things moved: look at every lock again
                }
            }
        }
        if !moved {
            return Ok(());
        }
    }
    refuse("walls.err.held")
}

/// The body of `setPairValue(guid, value)`: a value typed on an unlocked pair: the element that would follow a lock moves to give it.
/// → the dimension's id.
pub fn set_pair_value_in(w: &mut W<'_>, env: &mut Env<'_, '_>, guid: &str, value: f64) -> R<Id> {
    let dims = read_wall_dimensions(w)?;
    let walls = read_model_walls(w, None)?;
    let Some(d) = dim_of(&dims, guid).filter(|d| d.issue.is_none()) else { return refuse("walls.err.holdnone") };
    let (ctx, g) = pair_dir_geom(w, env, d, &walls)?;
    let Some(g) = g else { return refuse("walls.err.holdnone") };
    let f = match follow_of(w, d, &walls, &ctx) {
        PairFollow::Err(e) => return refuse(e),
        PairFollow::Follow(f) => f,
    };
    match pair_check(g.p, None, g.dir, value, f, false) {
        PairCheck::Err(e) => return refuse(e),
        PairCheck::Shift(s) => move_follower(w, env, d, &refs_of(d)[f], s, &walls, &ctx)?,
        PairCheck::Kept => {}
    }
    Ok(d.id)
}

/// `unlockRebound(w, guid)`: a dimension bound to other elements keeps no lock: the value it held belonged to the old ones.
pub fn unlock_rebound(w: &mut W<'_>, guid: &str) -> R<()> {
    let holds = read_holds(w)?;
    let left: Vec<J> = holds.iter().filter(|h| !(h_str(h, "kind") == Some("dim") && h_str(h, "dim") == Some(guid))).cloned().collect();
    if left.len() != holds.len() {
        write_holds_in(w, &left)?;
    }
    Ok(())
}

/// `renameGridRefs(w, from, to)`: a grid line renamed: the dimensions on it keep measuring to it.
pub fn rename_grid_refs(w: &mut W<'_>, env: &mut Env<'_, '_>, from: &str, to: &str) -> R<()> {
    for d in read_wall_dimensions(w)? {
        let refs = refs_of(&d);
        if d.issue.is_some() || !refs.iter().any(|r| r.get("grid").and_then(|v| v.as_str()) == Some(from)) {
            continue;
        }
        let level = match d.storey {
            Some(s) => w.guid_of(s)?,
            None => None,
        };
        let Some(level) = level else { continue };
        let new: Vec<J> = refs
            .iter()
            .map(|r| {
                if r.get("grid").and_then(|v| v.as_str()) == Some(from) {
                    let mut o = r.clone();
                    if let Some(m) = o.as_object_mut() {
                        m.insert("grid".into(), json!(to));
                    }
                    o
                } else {
                    r.clone()
                }
            })
            .collect();
        let mut input = json!({ "guid": d.guid, "refs": new, "axis": d.spec.get("axis"), "offset": d.spec.get("offset"), "view": d.spec.get("view"), "level": level });
        if let (Some(u), Some(m)) = (d.spec.get("units"), input.as_object_mut()) {
            m.insert("units".into(), u.clone());
        }
        save_wall_dimension_in(w, &mut *env.cols, &input)?;
    }
    Ok(())
}

// ------------------------------------------------------------------------------------------------ MW.323: equal spacing through openings, columns and grid lines
/// An element of a chain: like `refKey`, but the two ends of one wall are two elements.
fn eq_key(r: &J) -> String {
    if truthy(r.get("end").unwrap_or(&J::Null)) {
        format!("e:{}:{}", crate::draw::wall_dim_refs::js_str(r.get("wall")), crate::draw::wall_dim_refs::js_str(r.get("station")))
    } else {
        ref_key(r)
    }
}
/// `elName(ref, ctx, walls)`: words for an element a reference names (the language file's `dimension.ref.*` words).
pub fn el_name(r: &J, ctx: &DimCtx, walls: &[ModelWall]) -> String {
    let fill = |key: &str, k: &str, v: &str| t0(key).replace(&format!("{{{k}}}"), v);
    match ref_kind(r) {
        "grid" => fill("dimension.ref.grid", "tag", &crate::draw::wall_dim_refs::js_str(r.get("grid"))),
        "column" => t0("dimension.ref.column"),
        "opening" => {
            let window = ctx
                .openings
                .iter()
                .find(|o| Some(o.guid.as_str()) == r.get("opening").and_then(|v| v.as_str()))
                .is_some_and(|o| o.kind == "window");
            t0(if window { "dimension.ref.window" } else { "dimension.ref.door" })
        }
        k => {
            let wall = walls.iter().find(|x| Some(x.base.guid.as_str()) == r.get("wall").and_then(|v| v.as_str()));
            let name = wall.map(|x| x.base.type_name.clone()).filter(|s| !s.is_empty()).unwrap_or_else(|| t0("dimension.ref.center"));
            if k == "end" { format!("{} · {name}", t0("dimension.ref.end")) } else { name }
        }
    }
}
/// `chainName(h, ctx, walls)`
pub fn chain_name(refs: &[J], ctx: &DimCtx, walls: &[ModelWall]) -> String {
    let (Some(a), Some(b)) = (refs.first(), refs.last()) else { return String::new() };
    t0("walls.eq.chain").replace("{a}", &el_name(a, ctx, walls)).replace("{b}", &el_name(b, ctx, walls))
}

/// `eqMixedHold(w, h, ds, walls)`: the chain behind a set of reference dimensions, not all plain wall pairs: the eq hold, complete.
pub fn eq_mixed_hold(w: &mut W<'_>, env: &mut Env<'_, '_>, h: &J, ds: &[WallDim], walls: &[ModelWall]) -> R<J> {
    let storey = ds[0].storey;
    if ds.iter().any(|d| d.storey != storey) {
        return refuse("walls.err.eqchain");
    }
    let level = level_walls(walls, storey);
    let ctx = dim_context(w, storey, walls, &mut *env.cols)?;
    let gs: Vec<Option<PairGeom>> = ds.iter().map(|d| pair_geom(&refs_of(d), &level, &ctx)).collect();
    if gs.iter().any(Option::is_none) {
        return refuse("walls.err.holdnone");
    }
    let gs: Vec<PairGeom> = gs.into_iter().flatten().collect();
    let list: Vec<ChainDim> = ds
        .iter()
        .zip(&gs)
        .map(|(d, g)| {
            let r = refs_of(d);
            ChainDim {
                id: d.guid.clone().unwrap_or_default(),
                r: Some(DimRes { value: f64::NAN, a: g.p[0], b: g.p[1], walls: [eq_key(&r[0]), eq_key(&r[1])] }),
            }
        })
        .collect();
    let Some((cdims, cwalls)) = chain_of(&list) else { return refuse("walls.err.eqchain") };
    let ordered: Vec<usize> = cdims.iter().filter_map(|id| list.iter().position(|x| &x.id == id)).collect();
    let n = ordered.len();
    if n == 0 {
        return refuse("walls.err.eqchain");
    }
    let mut refs: Vec<J> = Vec::new();
    for (i, key) in cwalls.iter().enumerate() {
        let dr = refs_of(&ds[ordered[i.min(n - 1)]]);
        let Some(r) = dr.iter().find(|r| &eq_key(r) == key) else { return refuse("walls.err.eqchain") };
        refs.push(r.clone());
    }
    let mut dir = gs[ordered[0]].dir;
    let p: Vec<Option<V2>> = refs.iter().map(|r| ref_point(r, &level, &ctx)).collect();
    let mut s: Vec<f64> = p.iter().map(|p| p.map_or(f64::NAN, |p| sdot(p, dir))).collect();
    if s.iter().any(|v| !v.is_finite()) {
        return refuse("walls.err.holdnone");
    }
    if s[n] < s[0] {
        dir = [-dir[0], -dir[1]];
        s = s.iter().map(|v| -v).collect();
    }
    let par = m::sin(0.5 * std::f64::consts::PI / 180.0);
    for i in 0..n {
        let gd = gs[ordered[i]].dir;
        if !(s[i + 1] - s[i] > 1.0) || (gd[0] * dir[1] - gd[1] * dir[0]).abs() > par {
            return refuse("walls.err.eqchain");
        }
    }
    let all = read_holds(w)?;
    let in_chain = |id: &str| cdims.iter().any(|c| c == id);
    if all.iter().any(|x| h_str(x, "kind") == Some("eq") && strs(x.get("dims")).iter().any(|id| in_chain(id))) {
        return refuse("walls.err.eqtwice");
    }
    let mean = (s[n] - s[0]) / n as f64;
    for x in all.iter().filter(|y| h_str(y, "kind") == Some("dim") && in_chain(&hold_str(y, "dim"))) {
        if (num(x.get("value")) - mean).abs() > EQ_TOL {
            return refuse("walls.err.eqvalue");
        }
    }
    let mut out = h.clone();
    let show = if h_str(h, "show") == Some("value-eq") { "value-eq" } else { "eq" };
    if let Some(o) = out.as_object_mut() {
        o.insert("mixed".into(), J::Bool(true));
        o.insert("dims".into(), json!(cdims));
        o.insert("walls".into(), json!(cwalls));
        o.insert("refs".into(), J::Array(refs));
        o.insert("dir".into(), json!([crate::js::jn(dir[0]), crate::js::jn(dir[1])]));
        o.insert("show".into(), json!(show));
        o.insert("pos".into(), J::Array(s.iter().map(|v| crate::js::jn(*v)).collect()));
    }
    Ok(out)
}

/// Where the elements of a mixed chain are now.
struct EqState {
    ds: Vec<WallDim>,
    ctx: DimCtx,
    s: Vec<f64>,
}
fn hold_refs(h: &J) -> Vec<J> {
    match h.get("refs") {
        Some(J::Array(a)) => a.clone(),
        _ => vec![],
    }
}
fn hold_dir(h: &J) -> V2 {
    [num(h.get("dir").and_then(|d| d.get(0))), num(h.get("dir").and_then(|d| d.get(1)))]
}
/// `eqState(w, h, walls)`: the positions along dir, or None when something it names is gone.
fn eq_state(w: &mut W<'_>, env: &mut Env<'_, '_>, h: &J, walls: &[ModelWall]) -> R<Option<EqState>> {
    let all = read_wall_dimensions(w)?;
    let ds: Vec<Option<&WallDim>> = strs(h.get("dims")).iter().map(|id| dim_of(&all, id)).collect();
    if ds.iter().any(|d| d.is_none_or(|d| d.issue.is_some())) || ds.is_empty() {
        return Ok(None);
    }
    let ds: Vec<WallDim> = ds.into_iter().flatten().cloned().collect();
    let storey = ds[0].storey;
    let level = level_walls(walls, storey);
    let ctx = dim_context(w, storey, walls, &mut *env.cols)?;
    let p: Vec<Option<V2>> = hold_refs(h).iter().map(|r| ref_point(r, &level, &ctx)).collect();
    if p.iter().any(Option::is_none) {
        return Ok(None);
    }
    let dir = hold_dir(h);
    Ok(Some(EqState { ds, ctx, s: p.iter().flatten().map(|p| sdot(*p, dir)).collect() }))
}
/// `eqHeldBy(w, h, i, st, holds, walls)`: is this element held by something else? → the refusing key, or None.
fn eq_held_by(w: &mut W<'_>, h: &J, i: usize, st: &EqState, holds: &[J], walls: &[ModelWall]) -> R<Option<&'static str>> {
    let refs = hold_refs(h);
    let r = &refs[i];
    let key = ref_key(r);
    if element(w, r, walls, &st.ctx).1 {
        return Ok(Some("walls.err.eqpinned"));
    }
    let dims = read_wall_dimensions(w)?;
    for x in holds {
        if h_str(x, "id") == h_str(h, "id") {
            continue;
        }
        let kind = h_str(x, "kind").unwrap_or("");
        if kind == "dim" && truthy(x.get("pair").unwrap_or(&J::Null)) {
            let d = h_str(x, "dim").and_then(|k| dim_of(&dims, k));
            if let Some(d) = d.filter(|d| d.issue.is_none()) {
                let f = x.get("follow").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                if refs_of(d).get(f).is_some_and(|rf| ref_key(rf) == key) {
                    return Ok(Some("walls.err.eqlocked"));
                }
            }
        }
        let wall_hold = kind == "line" && format!("w:{}", hold_str(x, "wall")) == key;
        let eq_inner = kind == "eq" && !truthy(x.get("mixed").unwrap_or(&J::Null)) && {
            let ws = strs(x.get("walls"));
            ws.len() > 2 && ws[1..ws.len() - 1].iter().any(|g| format!("w:{g}") == key)
        };
        if wall_hold || eq_inner {
            return Ok(Some("walls.err.eqlocked"));
        }
    }
    Ok(None)
}
/// `eqSpread(w, h)`: spread the inner elements of a chain to equal spaces, one at a time. Changes the model only.
fn eq_spread(w: &mut W<'_>, env: &mut Env<'_, '_>, h: &J) -> R<bool> {
    let refs = hold_refs(h);
    for _ in 0..6 * refs.len() {
        let walls = read_model_walls(w, None)?;
        let Some(st) = eq_state(w, env, h, &walls)? else { return Ok(false) };
        let n = refs.len() - 1;
        let step = (st.s[n] - st.s[0]) / n as f64;
        let mut i = 1;
        while i < n && (st.s[i] - (st.s[0] + i as f64 * step)).abs() <= EQ_TOL {
            i += 1;
        }
        if i >= n {
            return Ok(true);
        }
        let holds = read_holds(w)?;
        if let Some(k) = eq_held_by(w, h, i, &st, &holds, &walls)? {
            return refuse(k);
        }
        let dm = st.s[0] + i as f64 * step - st.s[i];
        let dir = hold_dir(h);
        let shift = [dir[0] * dm, dir[1] * dm];
        match move_follower(w, env, &st.ds[0], &refs[i], shift, &walls, &st.ctx) {
            Err(e) if e.0 == "walls.err.dimoffwall" => return refuse("walls.err.eqoffwall"),
            r => r?,
        }
    }
    refuse("walls.err.held")
}
fn with_pos(h: &J, s: &[f64]) -> J {
    let mut o = h.clone();
    if let Some(m) = o.as_object_mut() {
        m.insert("pos".into(), J::Array(s.iter().map(|v| crate::js::jn(*v)).collect()));
    }
    o
}
fn set_pos(w: &mut W<'_>, h: &J, s: &[f64]) -> R<()> {
    let id = hold_str(h, "id");
    let new: Vec<J> = read_holds(w)?.into_iter().map(|x| if hold_str(&x, "id") == id { with_pos(h, s) } else { x }).collect();
    write_holds_in(w, &new)
}
/// `eqMixedApply(w, h)`: make equal on a mixed chain: the hold goes in, the inner elements spread, the hold keeps where they now are.
pub fn eq_mixed_apply(w: &mut W<'_>, env: &mut Env<'_, '_>, h: &J) -> R<J> {
    let mut all = read_holds(w)?;
    all.push(h.clone());
    write_holds_in(w, &all)?;
    eq_spread(w, env, h)?;
    let walls = read_model_walls(w, None)?;
    match eq_state(w, env, h, &walls)? {
        Some(st) => {
            set_pos(w, h, &st.s)?;
            Ok(with_pos(h, &st.s))
        }
        None => Ok(h.clone()),
    }
}
/// `keepEqChains(w)`: after a change: every mixed equal chain. An end that moved spreads the inner elements; an inner element moved by hand is refused.
pub fn keep_eq_chains(w: &mut W<'_>, env: &mut Env<'_, '_>) -> R<()> {
    let mixed = |h: &J| h_str(h, "kind") == Some("eq") && truthy(h.get("mixed").unwrap_or(&J::Null));
    if !read_holds(w)?.iter().any(mixed) {
        return Ok(());
    }
    for _round in 0..4 {
        let mut changed = false;
        for h in read_holds(w)?.iter().filter(|x| mixed(x)) {
            let walls = read_model_walls(w, None)?;
            let Some(st) = eq_state(w, env, h, &walls)? else { continue }; // something it names is gone: liveHolds drops the rule at the next hold write
            let refs = hold_refs(h);
            let n = refs.len() - 1;
            let pos: Vec<f64> = match h.get("pos") {
                Some(J::Array(a)) if a.len() == n + 1 => a.iter().map(|v| num(Some(v))).collect(),
                _ => st.s.clone(),
            };
            let ends = (st.s[0] - pos[0]).abs() > EQ_TOL || (st.s[n] - pos[n]).abs() > EQ_TOL;
            let hand = (1..n).find(|&i| (st.s[i] - pos[i]).abs() > EQ_TOL);
            let step = (st.s[n] - st.s[0]) / n as f64;
            let even = st.s.iter().enumerate().all(|(i, v)| (v - (st.s[0] + i as f64 * step)).abs() <= EQ_TOL);
            if even {
                if st.s.iter().zip(&pos).any(|(v, p)| (v - p).abs() > 0.001) {
                    set_pos(w, h, &st.s)?;
                }
                continue;
            }
            if !ends && hand.is_some() {
                return refuse("walls.err.eqinner");
            }
            eq_spread(w, env, h)?;
            let walls2 = read_model_walls(w, None)?;
            if let Some(st2) = eq_state(w, env, h, &walls2)? {
                set_pos(w, h, &st2.s)?;
            }
            changed = true;
        }
        if !changed {
            return Ok(());
        }
    }
    Ok(())
}
