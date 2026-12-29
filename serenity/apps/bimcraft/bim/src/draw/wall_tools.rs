//! wall-tools.js — BimCraft's adapter for lib/walls (0.9 WT.2 Draw, WT.3 Set and Modify, WT.4 Cut, WT.7 grid locks): what the IFC model needs of
//! the recipes. Each editor operation is `op(...)` around a body here (ONE undo step; the host's `op` runs the follow-ups); the bodies take the
//! open writer and an [`Env`] (the wall functions' context and the columns).
//!
//! draw: [`centre_of`], [`draw_path_in`] · cut: [`split_in`], [`split_wall_in`], [`delete_segment_in`], [`delete_wall_segment_in`],
//! [`rejoin_walls_in`] · holds: [`read_holds`], [`write_holds_in`], [`live_holds`], [`line_of_wall`], [`align_distance`], [`align_run_in`],
//! [`add_hold_in`], [`make_equal_in`], [`set_eq_show_in`], [`remove_holds_in`], [`hold_plan`], [`after_grid_move`], [`after_grid_remove`].
//! The refusals are catalog keys (`fill` is not kept, as everywhere in this crate).

use cc_io_ifc::model::Id;
use serde_json::{Value as J, json};

use crate::api::R;
use crate::draw::m::{self, V2};
use crate::draw::model_grids::{read_grids, to_plan};
use crate::draw::openings17::{OpeningChange17, delete_openings, read_openings, update_opening};
use crate::draw::wall_dim_holds::{
    Env, eq_mixed_apply, eq_mixed_hold, one_lock_per_wall, pair_alive, pair_hold, plain_lock_fits, rename_grid_refs,
};
use crate::draw::wall_dim_refs::plain_pair;
use crate::draw::wall_dimensions::{WallDim, read_wall_dimensions, resolve_dimension, save_wall_dimension_in};
use crate::draw::wall_model::{ModelWall, read_model_walls};
use crate::draw::wall_openings::taper_row;
use crate::draw::wall_ops::{after_wall_move, settle};
use crate::draw::wall_square::{Mv, Plan, rows_of, square_move};
use crate::draw::wall_taper::{centre_shift, thickness_at};
use crate::draw::wall_write::{
    CORELESS_LINE, NewWall, TaperChange, UpdateOpts, WallChanges, add_wall, delete_walls, location_offset, peers_of, type_thickness,
    update_wall, wall_type,
};
use crate::draw::walls_curve_fit::{check_radius, loop_area, offset_smooth};
use crate::draw::walls_cut::{
    CutOpening, CutWall, Part, WallsErr, can_rejoin, delete_segment, openings_after, split_at, station, wall_length,
};
use crate::draw::walls_draw::{Path, Seg, offset_path, segs_of};
use crate::draw::walls_hold::{
    ChainDim, DimRes, HoldCtx, HoldWall, LineP, chain_of, drop_holds, follow_grid, h_str, keep, rename_grid, to_grid, truthy,
};
use crate::draw::writer::{W, key_err, row};
use crate::libitem::js_stringify;
use crate::wapi::P;

pub const HOLDS_PSET: &str = "CadCraft_WallHolds";
/// `keep`'s default number of passes
const PASSES: usize = 12;

fn refuse<T>(key: &str) -> R<T> {
    Err(key_err(key))
}
/// `nowall()`
pub fn nowall() -> crate::api::JsErr {
    key_err("model.err.nowall")
}
fn unit(v: V2) -> V2 {
    let l = m::hypot(v[0], v[1]);
    if l > 0.0 { [v[0] / l, v[1] / l] } else { [1.0, 0.0] }
}
fn or0(x: f64) -> f64 {
    if x != 0.0 && !x.is_nan() { x } else { 0.0 }
}
fn level_of(walls: &[ModelWall], storey: Option<Id>) -> Vec<ModelWall> {
    walls.iter().filter(|x| x.base.storey == storey).cloned().collect()
}

impl HoldWall for ModelWall {
    fn guid(&self) -> &str {
        &self.base.guid
    }
    fn a(&self) -> V2 {
        self.base.a
    }
    fn b(&self) -> V2 {
        self.base.b
    }
    /// `{ ...w, a, b }`: the stored length stays
    fn with_ends(&self, a: V2, b: V2) -> ModelWall {
        let mut n = self.clone();
        n.base.a = a;
        n.base.b = b;
        n
    }
}

// ------------------------------------------------------------------------------------------------------------------- draw
/// `lineOf(reference, type)`: the location line a Reference names (outside / inside are the faces); a type with no core takes its finish line for a core one.
fn line_of(reference: &str, ty: Option<&J>) -> String {
    let just = match reference {
        "outside" => "exterior",
        "inside" => "interior",
        "" => "center",
        r => r,
    };
    let core = |t: &J| t.get("layers").and_then(|l| l.as_array()).is_some_and(|ls| ls.iter().any(|l| l.get("core").is_some_and(truthy)));
    if let (Some(t), Some((_, to))) = (ty, CORELESS_LINE.iter().find(|(k, _)| *k == just))
        && !core(t)
    {
        return (*to).to_string();
    }
    just.to_string()
}
/// `centreSegs(path, off)`: the centre lines of a path drawn on a face: straight sides offset and mitred, curved ones kept concentric.
pub fn centre_segs(path: &Path, off: f64) -> Result<Vec<Seg>, WallsErr> {
    if off == 0.0 || off.is_nan() {
        return Ok(segs_of(path));
    }
    let straight = offset_path(&Path { bulges: path.bulges.iter().map(|_| 0.0).collect(), ..path.clone() }, off)?;
    let segs = segs_of(path);
    let p = &straight.points;
    let n = p.len();
    let mut out = Vec::new();
    for (i, s) in segs.iter().enumerate() {
        if !(s.bulge != 0.0 && !s.bulge.is_nan()) {
            out.push(Seg { a: p[i], b: p[(i + 1) % n], bulge: 0.0 });
            continue;
        }
        // an arc on a face: its ends moved square to it by the offset (the same turn), BimCraft's arcCentre
        let th = 4.0 * m::atan(s.bulge);
        let u = unit(m::sub(s.b, s.a));
        let rot = |v: V2, f: f64| [v[0] * m::cos(f) - v[1] * m::sin(f), v[0] * m::sin(f) + v[1] * m::cos(f)];
        let ta = rot(u, -th / 2.0);
        let tb = rot(u, th / 2.0);
        let (na, nb) = ([-ta[1], ta[0]], [-tb[1], tb[0]]);
        out.push(Seg { a: [s.a[0] + na[0] * off, s.a[1] + na[1] * off], b: [s.b[0] + nb[0] * off, s.b[1] + nb[1] * off], bulge: s.bulge });
    }
    Ok(out)
}
/// `centreOf(path, { reference, side, t, type })`: the centre lines of a path for walls `t` thick drawn on its centre or a face, and the side that is outside.
pub fn centre_of(path: &Path, reference: &str, side: Option<&str>, t: f64, ty: Option<&J>) -> Result<(Vec<Seg>, &'static str), WallsErr> {
    let ext = if path.closed {
        if loop_area(path) > 0.0 { "right" } else { "left" }
    } else if side == Some("right") {
        "right"
    } else {
        "left"
    };
    // MW.1711: the path is the location line (centre, a face or a core line); the centre line lies that line's distance the other way
    let lo = location_offset(&line_of(reference, ty), t, ext, ty);
    let off = or0(-lo.unwrap_or(f64::NAN));
    let segs = if path.smooth {
        let p = offset_smooth(path, off)?;
        check_radius(&p, t / 2.0)?;
        segs_of(&p)
    } else {
        centre_segs(path, off)?
    };
    Ok((segs, ext))
}
/// What `drawPath` is asked.
#[derive(Clone, Debug, Default)]
pub struct DrawPath {
    pub storey: String,
    pub path: Path,
    pub type_key: String,
    /// default `center`
    pub reference: String,
    pub side: Option<String>,
    pub join_off: bool,
    pub base_offset: f64,
    pub top_level: String,
    pub top_offset: f64,
    pub height: f64,
}
/// The body of `drawPath`: the walls made, in order (`[guid, id]`). `guids` holds the GlobalIds a first run handed out (a redo reuses them).
pub fn draw_path_in(w: &mut W<'_>, env: &mut Env<'_, '_>, d: &DrawPath, guids: &mut Vec<Option<String>>) -> R<Vec<(String, Id)>> {
    let Some(st) = w.by_guid(&d.storey)? else { return refuse("model.err.nolevel") };
    let Some(ty) = wall_type(w, &d.type_key, env.ctx.starter_lod)? else { return refuse("model.err.walltype") };
    let reference = if d.reference.is_empty() { "center" } else { d.reference.as_str() };
    let (segs, ext) = centre_of(&d.path, reference, d.side.as_deref(), type_thickness(Some(&ty)), Some(&ty))?;
    let just = line_of(reference, Some(&ty));
    let mut made: Vec<(String, Id)> = Vec::new();
    for (i, s) in segs.iter().enumerate() {
        if m::dist(s.a, s.b) < 1.0 {
            continue;
        }
        while guids.len() <= i {
            guids.push(None);
        }
        if guids[i].is_none() {
            guids[i] = w.guid().val_str();
        }
        let mut n = NewWall::new(st, s.a, s.b);
        n.bulge = or0(s.bulge);
        n.type_key = d.type_key.clone();
        n.base_offset = d.base_offset;
        n.top_level = d.top_level.clone();
        n.top_offset = d.top_offset;
        n.height = d.height;
        n.ext_side = ext.to_string();
        n.justification = just.clone();
        n.guid = guids[i].clone();
        n.join_off = if d.join_off { Some((true, true)) } else { None };
        let (id, guid) = add_wall(w, &n, env.ctx.starter_lod)?;
        if let Some(x) = made.iter_mut().find(|x| x.0 == guid) {
            x.1 = id;
        } else {
            made.push((guid, id));
        }
    }
    settle(w, env.ctx, &[Some(st)], None)?;
    Ok(made)
}

// -------------------------------------------------------------------------------------------------------------------- cut
/// A part of a cut wall as written: its guid and its stretch of the old wall (from its start).
#[derive(Clone, Debug, PartialEq)]
pub struct PartOut {
    pub guid: String,
    pub s0: f64,
    pub s1: f64,
}
fn cut_wall(x: &ModelWall) -> CutWall {
    CutWall {
        guid: x.base.guid.clone(),
        a: x.base.a,
        b: x.base.b,
        bulge: x.bulge,
        t: x.base.t,
        type_key: Some(x.base.type_key.clone()),
        join_off: (x.join_off.a, x.join_off.b),
    }
}
/// The save input of a dimension with other references (`{ guid, refs, axis, offset, view, level }`).
fn save_input(d: &WallDim, refs: Vec<J>, level: &str) -> J {
    let mut o = json!({ "guid": d.guid, "refs": refs, "level": level });
    if let Some(m) = o.as_object_mut() {
        for k in ["axis", "offset", "view"] {
            if let Some(v) = d.spec.get(k) {
                m.insert(k.into(), v.clone());
            }
        }
    }
    o
}
/// `moveDims(w, wall, parts)`: reference dimensions on the wall follow the part they measure to (their station is a fraction of the wall's length).
fn move_dims(w: &mut W<'_>, env: &mut Env<'_, '_>, wall: &ModelWall, parts: &[PartOut]) -> R<()> {
    let l = wall_length(wall.base.a, wall.base.b, wall.bulge);
    for d in read_wall_dimensions(w)? {
        let refs = d.refs();
        if d.issue.is_some() || !refs.iter().any(|r| r.get("wall").and_then(|v| v.as_str()) == Some(wall.base.guid.as_str())) {
            continue;
        }
        let mut out = Vec::new();
        for r in &refs {
            if r.get("wall").and_then(|v| v.as_str()) != Some(wall.base.guid.as_str()) {
                out.push(r.clone());
                continue;
            }
            let s = r.get("station").and_then(|v| v.as_f64()).unwrap_or(f64::NAN) * l;
            let near = |q: &PartOut| m::min((s - q.s0).abs(), (s - q.s1).abs());
            let found = parts.iter().find(|q| s >= q.s0 - 0.5 && s <= q.s1 + 0.5);
            let p = match found {
                Some(p) => p,
                None => {
                    let mut best = &parts[0];
                    for q in &parts[1..] {
                        if near(q) < near(best) {
                            best = q;
                        }
                    }
                    best
                }
            };
            let mut n = r.clone();
            if let Some(mm) = n.as_object_mut() {
                mm.insert("wall".into(), json!(p.guid));
                mm.insert("station".into(), crate::js::jn(m::max(0.0, m::min(1.0, (s - p.s0) / (p.s1 - p.s0)))));
            }
            out.push(n);
        }
        let lv = match d.storey {
            Some(s) => w.guid_of(s)?,
            None => None,
        };
        if let Some(lv) = lv.filter(|s| !s.is_empty()) {
            save_wall_dimension_in(w, &mut *env.cols, &save_input(&d, out, &lv))?;
        }
    }
    Ok(())
}
/// `writeParts(w, wall, parts, cut, fresh)`: the first part (keep) is the wall itself, the others are new walls; doors go with their part.
pub fn write_parts(
    w: &mut W<'_>,
    env: &mut Env<'_, '_>,
    wall: &ModelWall,
    parts: &[Part],
    cut: [f64; 2],
    fresh: &mut dyn FnMut(&mut W<'_>, usize) -> String,
) -> R<Vec<PartOut>> {
    if wall.stack {
        return refuse("stack.err.split"); // MW.823
    }
    let before = read_model_walls(w, None)?;
    let ops: Vec<_> = read_openings(w, None, &before)?.into_iter().filter(|o| o.wall_guid == wall.base.guid).collect();
    let l = wall_length(wall.base.a, wall.base.b, wall.bulge);
    let cops: Vec<CutOpening> = ops.iter().map(|o| CutOpening { guid: o.guid.clone(), offset: o.offset, width: o.width }).collect();
    if !openings_after(&cops, cut).cut.is_empty() {
        return refuse("model.err.trim.cuts");
    }
    // each part's stretch of the old wall (from its start), for the doors and dimensions
    let spans: Vec<(f64, f64)> = parts
        .iter()
        .map(|p| {
            let s0 = m::max(0.0, station(wall.base.a, wall.base.b, wall.bulge, p.a).s);
            (s0, s0 + wall_length(p.a, p.b, p.bulge))
        })
        .collect();
    let mut out: Vec<PartOut> = Vec::new();
    let tapered = wall.ts.is_some_and(|t| t != 0.0 && !t.is_nan()) && !(wall.bulge != 0.0 && !wall.bulge.is_nan());
    for (i, p) in parts.iter().enumerate() {
        let sp = spans[i];
        // FX.1069: a tapered wall: each part gets its own two thicknesses (the wall's at the part's ends); the straight face stays in line, so the part's
        // centre line moves over by the change of the mean thickness
        let (mut pa, mut pb) = (p.a, p.b);
        let mut taper: Option<(f64, f64, Option<String>)> = None;
        if tapered {
            let row = taper_row(wall);
            let t0 = thickness_at(&row, sp.0, Some(l));
            let t1 = thickness_at(&row, sp.1, Some(l));
            let sh = centre_shift(wall.fix.unwrap_or("left"), wall.base.t, (t0 + t1) / 2.0);
            let u = unit(m::sub(wall.base.b, wall.base.a));
            let nn = [-u[1], u[0]];
            pa = [p.a[0] + nn[0] * sh, p.a[1] + nn[1] * sh];
            pb = [p.b[0] + nn[0] * sh, p.b[1] + nn[1] * sh];
            taper = Some((crate::js::round(t0 * 10.0) / 10.0, crate::js::round(t1 * 10.0) / 10.0, wall.fix.map(str::to_string)));
        }
        let raw = |n: f64| crate::draw::wall_taper::RawNum { nullish: false, n };
        if p.keep {
            let mut ch = WallChanges {
                a: Some(pa.to_vec()),
                b: Some(pb.to_vec()),
                bulge: Some(or0(p.bulge)),
                join_allowed: Some((Some(!p.join_off.0), Some(!p.join_off.1))),
                ..Default::default()
            };
            if let Some((ts, te, fix)) = &taper {
                ch.taper = TaperChange::Set { ts: raw(*ts), te: raw(*te), fix: fix.clone() };
            }
            update_wall(w, &wall.base.guid, &ch, &UpdateOpts { carry_joined: false, previous_type: None }, env.ctx.starter_lod)?;
            out.push(PartOut { guid: wall.base.guid.clone(), s0: sp.0, s1: sp.1 });
        } else {
            let g = fresh(w, i);
            let st = wall.base.storey.ok_or_else(nowall)?;
            let mut n = NewWall::new(st, pa, pb);
            n.type_key = wall.base.type_key.clone();
            n.base_offset = wall.base.base_offset;
            n.top_level = wall.base.top_level.clone();
            n.top_offset = wall.base.top_offset;
            n.height = wall.base.fixed_height;
            n.ext_side = wall.base.ext_side.clone();
            n.justification = wall.justification.to_string();
            n.bulge = or0(p.bulge);
            n.guid = Some(g.clone());
            n.join_off = Some(p.join_off);
            n.taper = taper.map(|(ts, te, fix)| (raw(ts), raw(te), fix));
            add_wall(w, &n, env.ctx.starter_lod)?;
            out.push(PartOut { guid: g, s0: sp.0, s1: sp.1 });
        }
    }
    // doors and windows: each to the part it stands in, at its place along that part
    for o in &ops {
        let Some(part) = out.iter().find(|x| o.offset >= x.s0 - 0.5 && o.offset + o.width <= x.s1 + 0.5) else {
            delete_openings(w, std::slice::from_ref(&o.guid))?; // in the piece that was deleted
            continue;
        };
        let offset = o.offset - part.s0;
        let same = part.guid == wall.base.guid;
        if same && (offset - o.offset).abs() < 1e-6 {
            continue;
        }
        let ch = OpeningChange17 { offset: Some(offset), wall: if same { None } else { Some(part.guid.clone()) }, ..Default::default() };
        update_opening(w, &o.guid, &ch)?;
    }
    move_dims(w, env, wall, &out)?;
    Ok(out)
}
fn find_wall(w: &mut W<'_>, guid: &str) -> R<ModelWall> {
    read_model_walls(w, None)?.into_iter().find(|x| x.base.guid == guid).ok_or_else(nowall)
}
/// The body of `splitWall(guid, { s, point, gap, free })` (the caller settles the parts' storey): the parts.
pub fn split_wall_in(
    w: &mut W<'_>,
    env: &mut Env<'_, '_>,
    guid: &str,
    s: Option<f64>,
    point: Option<V2>,
    gap: f64,
    free: bool,
    fresh: &mut dyn FnMut(&mut W<'_>, usize) -> String,
) -> R<(ModelWall, Vec<PartOut>)> {
    let wall = find_wall(w, guid)?;
    let at = match s {
        Some(s) => s,
        None => {
            let p = point.unwrap_or([f64::NAN, f64::NAN]);
            station(wall.base.a, wall.base.b, wall.bulge, p).s
        }
    };
    let r = split_at(&cut_wall(&wall), at, gap, free)?;
    let out = write_parts(w, env, &wall, &r.parts, r.cut, fresh)?;
    settle(w, env.ctx, &[wall.base.storey], Some(&out.iter().map(|x| x.guid.clone()).collect::<Vec<_>>()))?;
    Ok((wall, out))
}
/// `splitIn(w, guid, { s, gap, free }, fresh)`: split inside an op that is already running (MW.272 Divide); the caller settles the walls afterwards.
pub fn split_in(
    w: &mut W<'_>,
    env: &mut Env<'_, '_>,
    guid: &str,
    s: f64,
    gap: f64,
    free: bool,
    fresh: &mut dyn FnMut(&mut W<'_>, usize) -> String,
) -> R<(ModelWall, Vec<PartOut>)> {
    let wall = find_wall(w, guid)?;
    let r = split_at(&cut_wall(&wall), s, gap, free)?;
    let out = write_parts(w, env, &wall, &r.parts, r.cut, fresh)?;
    Ok((wall, out))
}
/// `deleteSegmentIn(w, guid, s0, s1, fresh)`: delete segment inside an op that is already running (MW.265 Join rooms); the caller settles afterwards.
pub fn delete_segment_in(
    w: &mut W<'_>,
    env: &mut Env<'_, '_>,
    guid: &str,
    s0: f64,
    s1: f64,
    fresh: &mut dyn FnMut(&mut W<'_>, usize) -> String,
) -> R<(ModelWall, Vec<PartOut>)> {
    let wall = find_wall(w, guid)?;
    let r = delete_segment(&cut_wall(&wall), s0, s1)?;
    // the doors in the piece taken out go with it; one across either cut refuses the change
    let all = read_model_walls(w, None)?;
    let ops: Vec<_> = read_openings(w, None, &all)?.into_iter().filter(|o| o.wall_guid == guid).collect();
    let [lo, hi] = r.cut;
    let mut in_piece = Vec::new();
    for o in &ops {
        let (o0, o1) = (o.offset, o.offset + o.width);
        if o0 >= lo - 0.5 && o1 <= hi + 0.5 {
            in_piece.push(o.guid.clone());
        } else if (o0 < lo - 0.5 && o1 > lo + 0.5) || (o0 < hi - 0.5 && o1 > hi + 0.5) {
            return refuse("model.err.trim.cuts");
        }
    }
    if !in_piece.is_empty() {
        delete_openings(w, &in_piece)?;
    }
    let parts: Vec<Part> = r.parts.iter().enumerate().map(|(i, p)| Part { keep: i == 0, ..p.clone() }).collect();
    let out = write_parts(w, env, &wall, &parts, r.cut, fresh)?;
    Ok((wall, out))
}
/// The body of `deleteWallSegment(guid, s0, s1)`.
pub fn delete_wall_segment_in(
    w: &mut W<'_>,
    env: &mut Env<'_, '_>,
    guid: &str,
    s0: f64,
    s1: f64,
    fresh: &mut dyn FnMut(&mut W<'_>, usize) -> String,
) -> R<Vec<PartOut>> {
    let (wall, out) = delete_segment_in(w, env, guid, s0, s1, fresh)?;
    settle(w, env.ctx, &[wall.base.storey], Some(&out.iter().map(|x| x.guid.clone()).collect::<Vec<_>>()))?;
    Ok(out)
}
/// The body of `rejoinWalls(g1, g2)`: two parts of one wall made one again (g1 keeps its id; g2's doors move over).
pub fn rejoin_walls_in(w: &mut W<'_>, env: &mut Env<'_, '_>, g1: &str, g2: &str) -> R<Option<Id>> {
    let walls = read_model_walls(w, None)?;
    let (Some(a), Some(b)) = (walls.iter().find(|x| x.base.guid == g1), walls.iter().find(|x| x.base.guid == g2)) else {
        return Err(nowall());
    };
    if a.base.storey != b.base.storey {
        return refuse("walls.err.rejoin");
    }
    if a.stack || b.stack {
        return refuse("stack.err.split"); // MW.823
    }
    let Some(one) = can_rejoin(&cut_wall(a), &cut_wall(b), 1.0, 5000.0) else { return refuse("walls.err.rejoin") };
    let ops = read_openings(w, None, &walls)?;
    let u_a = unit(m::sub(one.b, one.a));
    // where each wall's doors land along the one wall (B may run the other way: its doors then measure from its end)
    let along = |p: V2| station(one.a, one.b, one.bulge, p).s;
    let same_way = |x: &ModelWall| -> bool {
        if x.bulge != 0.0 && !x.bulge.is_nan() {
            m::sign(x.bulge) == m::sign(one.bulge)
        } else {
            (x.base.b[0] - x.base.a[0]) * u_a[0] + (x.base.b[1] - x.base.a[1]) * u_a[1] > 0.0
        }
    };
    struct Move {
        guid: String,
        off: f64,
        flip: bool,
        keep_it: bool,
        face: String,
    }
    let mut moves = Vec::new();
    for (x, keep_it) in [(a, true), (b, false)] {
        for o in ops.iter().filter(|q| q.wall_guid == x.base.guid) {
            let fwd = same_way(x);
            let s0 = along(if fwd { x.base.a } else { x.base.b });
            let off = if fwd { s0 + o.offset } else { s0 + (wall_length(x.base.a, x.base.b, x.bulge) - o.offset - o.width) };
            moves.push(Move { guid: o.guid.clone(), off, flip: !fwd, keep_it, face: o.face.clone() });
        }
    }
    let ch = WallChanges {
        a: Some(one.a.to_vec()),
        b: Some(one.b.to_vec()),
        bulge: Some(or0(one.bulge)),
        join_allowed: Some((
            Some(!(if same_way(a) { a.join_off.a } else { a.join_off.b })),
            Some(!(if same_way(b) { b.join_off.b } else { b.join_off.a })),
        )),
        ..Default::default()
    };
    update_wall(w, g1, &ch, &UpdateOpts { carry_joined: false, previous_type: None }, env.ctx.starter_lod)?;
    for mv in &moves {
        let oc = OpeningChange17 {
            wall: if mv.keep_it { None } else { Some(g1.to_string()) },
            offset: Some(mv.off),
            face: if mv.flip { Some(if mv.face == "right" { "left".to_string() } else { "right".to_string() }) } else { None },
            ..Default::default()
        };
        update_opening(w, &mv.guid, &oc)?;
    }
    // reference dimensions on either wall: to the same point of the one wall
    let l = wall_length(one.a, one.b, one.bulge);
    for d in read_wall_dimensions(w)? {
        let refs = d.refs();
        let on = |r: &J| matches!(r.get("wall").and_then(|v| v.as_str()), Some(g) if g == g1 || g == g2);
        if d.issue.is_some() || !refs.iter().any(on) {
            continue;
        }
        let new: Vec<J> = refs
            .iter()
            .map(|r| {
                if !on(r) {
                    return r.clone();
                }
                let x = if r.get("wall").and_then(|v| v.as_str()) == Some(g1) { a } else { b };
                let st = r.get("station").and_then(|v| v.as_f64()).unwrap_or(f64::NAN);
                let xl = wall_length(x.base.a, x.base.b, x.bulge);
                let s = if same_way(x) { along(x.base.a) + st * xl } else { along(x.base.a) - st * xl };
                let mut n = r.clone();
                if let Some(mm) = n.as_object_mut() {
                    mm.insert("wall".into(), json!(g1));
                    mm.insert("station".into(), crate::js::jn(m::max(0.0, m::min(1.0, s / l))));
                }
                n
            })
            .collect();
        let lv = match d.storey {
            Some(s) => w.guid_of(s)?,
            None => None,
        };
        if let Some(lv) = lv.filter(|s| !s.is_empty()) {
            save_wall_dimension_in(w, &mut *env.cols, &save_input(&d, new, &lv))?;
        }
    }
    let left = drop_holds(&read_holds(w)?, &[g2.to_string()]);
    write_holds_in(w, &left)?;
    delete_walls(w, &[g2.to_string()])?;
    settle(w, env.ctx, &[a.base.storey], Some(&[g1.to_string()]))?;
    w.by_guid(g1)
}

// -------------------------------------------------------------------------------------------------------------- the holds
fn project_of(w: &W<'_>) -> Option<Id> {
    w.ids("IFCPROJECT").first().copied()
}
/// `readHolds(w)`: the Hold block's records (`CadCraft_WallHolds` on the IfcProject).
pub fn read_holds(w: &mut W<'_>) -> R<Vec<J>> {
    let Some(p) = project_of(w) else { return Ok(vec![]) };
    let text = match w.read_pset(p, HOLDS_PSET)? {
        Some(ps) => match ps.get("Holds") {
            Some(v) if v.truthy() => v.string(),
            _ => "[]".to_string(),
        },
        None => "[]".to_string(),
    };
    let Ok(J::Array(list)) = serde_json::from_str::<J>(&text) else { return Ok(vec![]) };
    Ok(list
        .into_iter()
        .filter(|h| {
            h.is_object() && h.get("id").is_some_and(J::is_string) && matches!(h_str(h, "kind"), Some("line" | "end" | "dim" | "eq"))
        })
        .collect())
}
/// `writeHoldsIn(w, holds)`
pub fn write_holds_in(w: &mut W<'_>, holds: &[J]) -> R<()> {
    let Some(p) = project_of(w) else { return Ok(()) };
    if holds.is_empty() && w.read_pset(p, HOLDS_PSET)?.is_none() {
        return Ok(());
    }
    w.upsert_pset(p, HOLDS_PSET, &[row("Holds", "IFCTEXT", P::s(&js_stringify(&J::Array(holds.to_vec()))))])?;
    Ok(())
}
fn strs(v: Option<&J>) -> Vec<String> {
    match v {
        Some(J::Array(a)) => a.iter().map(|x| x.as_str().unwrap_or("").to_string()).collect(),
        _ => vec![],
    }
}
/// `liveHolds(w, holds)`: the holds still pointing at something: walls, dimensions and grid lines that are gone take their holds with them.
pub fn live_holds(w: &mut W<'_>, env: &mut Env<'_, '_>, holds: &[J]) -> R<Vec<J>> {
    let walls: Vec<String> = read_model_walls(w, None)?.into_iter().map(|x| x.base.guid).collect();
    let dims: Vec<String> = read_wall_dimensions(w)?.into_iter().filter_map(|d| d.guid).collect();
    let tags: Vec<String> = read_grids(w)?.iter().flat_map(|g| g.axes.iter().map(|a| a.tag.clone())).collect();
    let mut out = Vec::new();
    for h in holds {
        let kind = h_str(h, "kind").unwrap_or("");
        let mixed = truthy(h.get("mixed").unwrap_or(&J::Null));
        let alive = if kind == "eq" {
            let ds = strs(h.get("dims"));
            let mut ok = ds.iter().all(|d| dims.contains(d));
            if ok && mixed {
                for d in &ds {
                    if !pair_alive(w, env, d)? {
                        ok = false;
                        break;
                    }
                }
            } else if ok {
                ok = strs(h.get("walls")).iter().all(|g| walls.contains(g));
            }
            ok
        } else if kind == "dim" {
            let d = h_str(h, "dim").unwrap_or("");
            let mut ok = dims.iter().any(|x| x == d);
            if ok && truthy(h.get("pair").unwrap_or(&J::Null)) {
                ok = pair_alive(w, env, d)?;
            }
            ok
        } else {
            walls.iter().any(|g| Some(g.as_str()) == h_str(h, "wall"))
        };
        let to = h.get("to").filter(|v| v.is_object());
        let to_wall_ok = match to.and_then(|t| t.get("wall")) {
            Some(v) if truthy(v) => v.as_str().is_some_and(|g| walls.iter().any(|x| x == g)),
            _ => true,
        };
        let to_grid_ok = match to_grid(h) {
            None => true,
            Some(v) => v.as_str().is_some_and(|t| tags.iter().any(|x| x == t)),
        };
        if alive && to_wall_ok && to_grid_ok {
            out.push(h.clone());
        }
    }
    Ok(out)
}
/// `lineOfWall(wall, ref)`: a wall's line `ref` (its centre line or one of its faces) as `{ p, u }`.
pub fn line_of_wall(wall: &ModelWall, reference: &str) -> LineP {
    let off = if reference == "center" {
        0.0
    } else {
        or0(location_offset(reference, wall.base.t, &wall.base.ext_side, wall.assembly.as_ref()).unwrap_or(f64::NAN))
    };
    let u = unit(m::sub(wall.base.b, wall.base.a));
    let n = [-u[1], u[0]];
    LineP { p: [wall.base.a[0] + n[0] * off, wall.base.a[1] + n[1] * off], u }
}
/// `alignDistance(mine, target)`: how far a wall whose line is `mine` moves (squarely, + to its left) onto `target`; None when the two are not parallel (0.5°).
pub fn align_distance(mine: &LineP, target: &LineP) -> Option<f64> {
    let (u, tu) = (unit(mine.u), unit(target.u));
    if (u[0] * tu[1] - u[1] * tu[0]).abs() > m::sin(0.5 * std::f64::consts::PI / 180.0) {
        return None;
    }
    let gap = (mine.p[0] - target.p[0]) * -tu[1] + (mine.p[1] - target.p[1]) * tu[0];
    let k = (-u[1]) * (-tu[1]) + u[0] * tu[0]; // its left normal against the target's
    Some(-gap / k)
}

/// The context lib/walls/hold.js asks for, on one storey's walls.
struct Hc<'a, 'w> {
    w: &'a mut W<'w>,
    storey: Option<Id>,
    grids: Option<Vec<(V2, V2, String)>>,
    dims: Option<Vec<WallDim>>,
}
impl<'a, 'w> Hc<'a, 'w> {
    fn new(w: &'a mut W<'w>, storey: Option<Id>) -> Self {
        Hc { w, storey, grids: None, dims: None }
    }
}
impl HoldCtx<ModelWall> for Hc<'_, '_> {
    fn line_of(&mut self, wall: &ModelWall, reference: &str) -> LineP {
        line_of_wall(wall, reference)
    }
    fn grid(&mut self, tag: &str) -> Option<(V2, V2)> {
        if self.grids.is_none() {
            let list = match self.storey {
                Some(st) => read_grids(self.w)
                    .and_then(|g| to_plan(self.w, st, &g))
                    .map(|gs| gs.iter().flat_map(|g| g.axes.iter().map(|a| (a.a, a.b, a.tag.clone()))).collect())
                    .unwrap_or_default(),
                None => vec![],
            };
            self.grids = Some(list);
        }
        self.grids.as_ref()?.iter().find(|g| g.2 == tag).map(|g| (g.0, g.1))
    }
    fn dim(&mut self, id: &str, walls: &[ModelWall]) -> Option<DimRes> {
        if self.dims.is_none() {
            self.dims = Some(read_wall_dimensions(self.w).unwrap_or_default());
        }
        let d = self.dims.as_ref()?.iter().find(|x| x.guid.as_deref() == Some(id))?;
        if d.issue.is_some() {
            return None;
        }
        let r = resolve_dimension(d, walls, None);
        if !r.ok() {
            return None;
        }
        let refs = d.refs();
        let wg = |i: usize| refs.get(i).and_then(|r| r.get("wall")).and_then(|v| v.as_str()).unwrap_or("").to_string();
        Some(DimRes { value: r.value, a: r.a, b: r.b, walls: [wg(0), wg(1)] })
    }
    fn move_(&mut self, walls: &[ModelWall], guid: &str, d: f64) -> Result<Plan, WallsErr> {
        Ok(square_move(&rows_of(walls), guid, d, None)?)
    }
}
/// `holdFor(w, spec)`: check a hold before it is stored, and the distance a line hold keeps. → the hold, complete.
fn hold_for(w: &mut W<'_>, env: &mut Env<'_, '_>, spec: &J) -> R<J> {
    let walls = read_model_walls(w, None)?;
    let wall_guid = spec.get("wall").and_then(|v| v.as_str()).unwrap_or("");
    let wall = walls.iter().find(|x| x.base.guid == wall_guid).cloned();
    let mut h = spec.clone();
    let kind = h_str(&h, "kind").unwrap_or("").to_string();
    if kind == "dim" {
        let key = h_str(&h, "dim").unwrap_or("").to_string();
        let dims = read_wall_dimensions(w)?;
        let d = dims.iter().find(|x| x.guid.as_deref() == Some(key.as_str()));
        let r = d.filter(|d| d.issue.is_none()).map(|d| resolve_dimension(d, &walls, None));
        if let Some(d) = d.filter(|d| d.issue.is_none() && !plain_pair(&J::Array(d.refs()))) {
            return pair_hold(w, env, &h, d, &walls); // MW.542: grid line, column, opening or wall end
        }
        let Some(r) = r.filter(|r| r.ok()) else { return refuse("walls.err.holdnone") };
        let Some(d) = d else { return refuse("walls.err.holdnone") };
        if let Some(o) = h.as_object_mut() {
            o.insert("value".into(), crate::js::jn(r.value));
        }
        plain_lock_fits(w, env, &walls, d)?;
        // MW.542: a dimension in an equal chain is locked at the chain's value only
        for q in read_holds(w)?.iter().filter(|x| h_str(x, "kind") == Some("eq") && strs(x.get("dims")).contains(&key)) {
            let vs: Vec<Option<f64>> = strs(q.get("dims"))
                .iter()
                .map(|id| {
                    let dd = dims.iter().find(|x| x.guid.as_deref() == Some(id.as_str()));
                    let rr = dd.filter(|d| d.issue.is_none()).map(|d| resolve_dimension(d, &walls, None));
                    rr.filter(|r| r.ok()).map(|r| r.value)
                })
                .collect();
            if vs.iter().any(Option::is_none) || (r.value - vs.iter().flatten().sum::<f64>() / vs.len() as f64).abs() > 0.5 {
                return refuse("walls.err.held");
            }
        }
        return Ok(h);
    }
    if kind == "eq" {
        let all = read_wall_dimensions(w)?;
        let ids = strs(h.get("dims"));
        let picked: Vec<Option<&WallDim>> = ids.iter().map(|id| all.iter().find(|x| x.guid.as_deref() == Some(id.as_str()))).collect();
        if picked.len() >= 2
            && picked.iter().all(|d| d.is_some_and(|d| d.issue.is_none()))
            && !picked.iter().flatten().all(|d| plain_pair(&J::Array(d.refs())))
        {
            let ds: Vec<WallDim> = picked.into_iter().flatten().cloned().collect();
            return eq_mixed_hold(w, env, &h, &ds, &walls); // MW.323: through openings, columns, grid lines
        }
        let list: Vec<ChainDim> = ids
            .iter()
            .map(|id| {
                let d = all.iter().find(|x| x.guid.as_deref() == Some(id.as_str()));
                let r = d.filter(|d| d.issue.is_none()).map(|d| resolve_dimension(d, &walls, None)).filter(|r| r.ok());
                let refs = d.map(WallDim::refs).unwrap_or_default();
                let wg = |i: usize| refs.get(i).and_then(|r| r.get("wall")).and_then(|v| v.as_str()).unwrap_or("").to_string();
                ChainDim { id: id.clone(), r: r.map(|r| DimRes { value: r.value, a: r.a, b: r.b, walls: [wg(0), wg(1)] }) }
            })
            .collect();
        if list.iter().any(|x| x.r.is_none()) {
            return refuse("walls.err.holdnone");
        }
        let Some((cdims, cwalls)) = chain_of(&list) else { return refuse("walls.err.eqchain") };
        let mean = list.iter().filter_map(|x| x.r.as_ref()).map(|r| r.value).sum::<f64>() / list.len() as f64;
        let holds = read_holds(w)?;
        if holds.iter().any(|x| {
            h_str(x, "kind") == Some("dim")
                && cdims.iter().any(|c| Some(c.as_str()) == h_str(x, "dim"))
                && (x.get("value").and_then(|v| v.as_f64()).unwrap_or(f64::NAN) - mean).abs() > 0.5
        }) {
            return refuse("walls.err.held");
        }
        if holds.iter().any(|x| h_str(x, "kind") == Some("eq") && strs(x.get("dims")).iter().any(|id| cdims.contains(id))) {
            return refuse("walls.err.eqtwice");
        }
        if let Some(o) = h.as_object_mut() {
            o.insert("dims".into(), json!(cdims));
            o.insert("walls".into(), json!(cwalls));
        }
        return Ok(h);
    }
    let Some(wall) = wall else { return Err(nowall()) };
    let mut hc = Hc::new(w, wall.base.storey);
    if kind == "line" {
        let to = h.get("to").cloned().unwrap_or(J::Null);
        let tl = if let Some(tag) = to_grid(&h).and_then(|v| v.as_str()) {
            let Some((a, b)) = hc.grid(tag) else { return refuse("walls.err.holdnone") };
            LineP { p: a, u: unit(m::sub(b, a)) }
        } else {
            let tgt = to.get("wall").and_then(|v| v.as_str()).and_then(|g| walls.iter().find(|x| x.base.guid == g));
            let Some(tgt) = tgt else { return refuse("walls.err.holdnone") };
            let r = match to.get("ref").and_then(|v| v.as_str()) {
                Some(s) if !s.is_empty() => s,
                _ => "center",
            };
            line_of_wall(tgt, r)
        };
        let mr = match h.get("ref").and_then(|v| v.as_str()) {
            Some(s) if !s.is_empty() => s,
            _ => "center",
        };
        let ml = line_of_wall(&wall, mr);
        let c = ml.u[0] * tl.u[1] - ml.u[1] * tl.u[0];
        if c.abs() > m::sin(0.5 * std::f64::consts::PI / 180.0) {
            return refuse("walls.err.notparallel");
        }
        one_lock_per_wall(w, env, &walls, wall_guid, [-tl.u[1], tl.u[0]])?; // MW.542
        if !h.get("off").and_then(|v| v.as_f64()).is_some_and(f64::is_finite)
            && let Some(o) = h.as_object_mut()
        {
            let off = (ml.p[0] - tl.p[0]) * -tl.u[1] + (ml.p[1] - tl.p[1]) * tl.u[0];
            o.insert("off".into(), crate::js::jn(off));
        }
    } else if kind == "end" {
        let tag = to_grid(&h).and_then(|v| v.as_str()).unwrap_or("").to_string();
        let Some((ga, gb)) = hc.grid(&tag) else { return refuse("walls.err.holdnone") };
        let u = unit(m::sub(gb, ga));
        let p = if h_str(&h, "end") == Some("b") { wall.base.b } else { wall.base.a };
        let off = (p[0] - ga[0]) * -u[1] + (p[1] - ga[1]) * u[0];
        if off.abs() > 1.0 {
            return refuse("walls.err.notongrid");
        }
    }
    Ok(h)
}
/// The body of `addHold(spec)`: the hold checked and stored. `id` is the `h-<guid>` a first run chose (a redo reuses it).
pub fn add_hold_in(w: &mut W<'_>, env: &mut Env<'_, '_>, spec: &J, id: &str) -> R<J> {
    let mut s = spec.clone();
    if let Some(o) = s.as_object_mut() {
        o.insert("id".into(), json!(id));
    }
    let h = hold_for(w, env, &s)?;
    let same = |x: &J| {
        let k = |v: &J, f: &str| v.get(f).map(js_stringify);
        h_str(x, "kind") == h_str(&h, "kind")
            && k(x, "dims") == k(&h, "dims")
            && x.get("wall") == h.get("wall")
            && x.get("dim") == h.get("dim")
            && x.get("end") == h.get("end")
            && k(x, "to") == k(&h, "to")
    };
    let cur = read_holds(w)?;
    let mut holds: Vec<J> = live_holds(w, env, &cur)?.into_iter().filter(|x| !same(x)).collect();
    holds.push(h.clone());
    write_holds_in(w, &holds)?;
    Ok(h)
}
/// The body of `makeEqual(dimGuids)` (MW.542 Make equal): the reference dimensions of one chain take their mean, the walls between the two ends
/// move square to themselves, joined walls follow once, and the eq hold is stored.
pub fn make_equal_in(w: &mut W<'_>, env: &mut Env<'_, '_>, dim_guids: &[String], id: &str) -> R<J> {
    let before = read_model_walls(w, None)?;
    let hold = hold_for(w, env, &json!({ "kind": "eq", "dims": dim_guids, "id": id }))?;
    if truthy(hold.get("mixed").unwrap_or(&J::Null)) {
        return eq_mixed_apply(w, env, &hold); // MW.323: through openings, columns, grid lines
    }
    let hw = strs(hold.get("walls"));
    let storey = before.iter().find(|x| hw.first() == Some(&x.base.guid)).and_then(|x| x.base.storey);
    let level = level_of(&before, storey);
    let cur = read_holds(w)?;
    let live = live_holds(w, env, &cur)?;
    let ends = vec![hw.first().cloned().unwrap_or_default(), hw.last().cloned().unwrap_or_default()];
    let mut all = live.clone();
    all.push(hold.clone());
    let plan = {
        let mut hc = Hc::new(w, storey);
        keep(&level, &all, &Plan::default(), &mut hc, &ends, PASSES)?
    };
    let ops0 = env.ctx.host.read_openings(w, &before)?;
    let guids: Vec<String> = plan.items.iter().map(|x| x.0.clone()).collect();
    for (g, mv) in &plan.items {
        let ch = WallChanges { a: Some(mv.a.to_vec()), b: Some(mv.b.to_vec()), ..Default::default() };
        update_wall(w, g, &ch, &UpdateOpts { carry_joined: false, previous_type: None }, env.ctx.starter_lod)?;
    }
    if !guids.is_empty() {
        after_wall_move(w, env.ctx, &before, &ops0, &guids, false)?;
        settle(w, env.ctx, &[storey], Some(&guids))?;
    }
    write_holds_in(w, &all)?;
    Ok(hold)
}
/// The body of `setEqShow(holdId, show)` (MW.323): how an equal chain reads in the plan: 'eq' or 'value-eq'.
pub fn set_eq_show_in(w: &mut W<'_>, hold_id: &str, show: &str) -> R<()> {
    let show = if show == "value-eq" { "value-eq" } else { "eq" };
    let new: Vec<J> = read_holds(w)?
        .into_iter()
        .map(|mut h| {
            if h_str(&h, "id") == Some(hold_id)
                && h_str(&h, "kind") == Some("eq")
                && let Some(o) = h.as_object_mut()
            {
                o.insert("show".into(), json!(show));
            }
            h
        })
        .collect();
    write_holds_in(w, &new)
}
/// The body of `removeHolds(list)`.
pub fn remove_holds_in(w: &mut W<'_>, env: &mut Env<'_, '_>, list: &[String]) -> R<()> {
    let cur = read_holds(w)?;
    let live = live_holds(w, env, &cur)?;
    let left: Vec<J> = live.into_iter().filter(|h| !h_str(h, "id").is_some_and(|i| list.iter().any(|l| l == i))).collect();
    write_holds_in(w, &left)
}
/// `holdPlan(w, walls, plan, driven)`: a plan grown so every hold stays kept (lib/walls/hold.js). The walls the person acted on are `driven`.
pub fn hold_plan(w: &mut W<'_>, env: &mut Env<'_, '_>, walls: &[ModelWall], plan: &Plan, driven: &[String]) -> R<Plan> {
    let cur = read_holds(w)?;
    let holds = live_holds(w, env, &cur)?;
    if holds.is_empty() || plan.items.is_empty() {
        return Ok(plan.clone());
    }
    let first = walls.iter().find(|x| x.base.guid == plan.items[0].0);
    let storey = first.and_then(|x| x.base.storey);
    let level = level_of(walls, if first.is_some() { storey } else { None });
    let mut hc = Hc::new(w, storey);
    Ok(keep(&level, &holds, plan, &mut hc, driven, PASSES)?)
}
/// [`hold_plan`] in the shape `change_wall_inner` asks for: the moves done so far, the walls the holds move besides.
pub fn hold_plan_moves(
    w: &mut W<'_>,
    env: &mut Env<'_, '_>,
    before: &[ModelWall],
    done: &[(String, V2, V2)],
    guid: &str,
) -> R<Vec<(String, V2, V2)>> {
    let mut plan = Plan::default();
    for (g, a, b) in done {
        plan.set(g, Mv { a: *a, b: *b });
    }
    let grown = hold_plan(w, env, before, &plan, &[guid.to_string()])?;
    Ok(grown.items.into_iter().map(|(g, mv)| (g, mv.a, mv.b)).collect())
}
/// `afterGridMove(w, tag, newTag)`: the walls locked to a grid line follow it (after the line moved); a renamed tag keeps its holds.
pub fn after_grid_move(w: &mut W<'_>, env: &mut Env<'_, '_>, tag: &str, new_tag: &str) -> R<Vec<String>> {
    if new_tag != tag {
        rename_grid_refs(w, env, tag, new_tag)?; // MW.542: dimensions on the line keep it
    }
    let mut holds = read_holds(w)?;
    if holds.is_empty() {
        return Ok(vec![]);
    }
    if new_tag != tag {
        holds = rename_grid(&holds, tag, new_tag);
        write_holds_in(w, &holds)?;
    }
    let mine: Vec<J> = holds.iter().filter(|h| to_grid(h).and_then(|v| v.as_str()) == Some(new_tag)).cloned().collect();
    if mine.is_empty() {
        return Ok(vec![]);
    }
    let all = read_model_walls(w, None)?;
    let mut storeys: Vec<Option<Id>> = Vec::new();
    for x in &all {
        if mine.iter().any(|h| h_str(h, "wall") == Some(x.base.guid.as_str())) && !storeys.contains(&x.base.storey) {
            storeys.push(x.base.storey);
        }
    }
    let mut moved = Vec::new();
    for st in storeys {
        let level = level_of(&all, st);
        let ops0 = env.ctx.host.read_openings(w, &all)?;
        let free: Vec<J> = holds.iter().filter(|h| to_grid(h).is_none()).cloned().collect();
        let driven: Vec<String> = mine.iter().map(|h| h_str(h, "wall").unwrap_or("").to_string()).collect();
        let grown = {
            let mut hc = Hc::new(w, st);
            let plan = follow_grid(&level, &mine, new_tag, &mut hc)?;
            keep(&level, &free, &plan, &mut hc, &driven, PASSES)?
        };
        for (g, mv) in &grown.items {
            let ch = WallChanges { a: Some(mv.a.to_vec()), b: Some(mv.b.to_vec()), ..Default::default() };
            update_wall(w, g, &ch, &UpdateOpts { carry_joined: false, previous_type: None }, env.ctx.starter_lod)?;
            moved.push(g.clone());
        }
        if !grown.items.is_empty() {
            let gs: Vec<String> = grown.items.iter().map(|x| x.0.clone()).collect();
            after_wall_move(w, env.ctx, &all, &ops0, &gs, false)?;
            settle(w, env.ctx, &[st], Some(&gs))?;
        }
    }
    Ok(moved)
}
/// `afterGridRemove(w, tags)`: grid lines taken away: their holds go too.
pub fn after_grid_remove(w: &mut W<'_>, tags: &[String]) -> R<()> {
    let holds = read_holds(w)?;
    let gone: Vec<String> = tags.iter().map(|t| format!("grid:{t}")).collect();
    let left = drop_holds(&holds, &gone);
    if left.len() != holds.len() {
        write_holds_in(w, &left)?;
    }
    Ok(())
}
/// The body of `alignRun(guid, d, holdSpec)`: the move by `d` (squareMove, the locks held) and, with a hold spec, the lock: ONE undo step.
/// → whether anything was done. (`changeWallsBy`'s body; the host's `op` frames it.)
pub fn align_run_in(w: &mut W<'_>, env: &mut Env<'_, '_>, guid: &str, d: f64, hold: Option<(&J, &str)>) -> R<bool> {
    let mut done = false;
    if d.abs() > 0.01 {
        let before = read_model_walls(w, None)?;
        let wall = before.iter().find(|x| x.base.guid == guid).cloned().ok_or_else(nowall)?;
        let peers = peers_of(&before, &wall);
        let plan = square_move(&rows_of(&peers), guid, d, None)?;
        let moves = hold_plan(w, env, &before, &plan, &[guid.to_string()])?; // 0.9 WT.3: the locks hold
        let guids: Vec<String> = moves.items.iter().map(|x| x.0.clone()).collect();
        let ops0 = env.ctx.host.read_openings(w, &before)?;
        for (g, mv) in &moves.items {
            let ch = WallChanges { a: Some(mv.a.to_vec()), b: Some(mv.b.to_vec()), ..Default::default() };
            update_wall(w, g, &ch, &UpdateOpts { carry_joined: false, previous_type: None }, env.ctx.starter_lod)?;
        }
        if !guids.is_empty() {
            after_wall_move(w, env.ctx, &before, &ops0, &guids, false)?;
            settle(w, env.ctx, &[wall.base.storey], Some(&guids))?;
        }
        done = true;
    }
    if let Some((spec, id)) = hold {
        add_hold_in(w, env, spec, id)?;
        done = true;
    }
    Ok(done)
}
