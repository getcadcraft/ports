//! walls/hold.js — the Hold block of the wall tool (0.9 WT.3 align and lock, lock dimension; WT.7 walls locked to grid lines; MW.542 /
//! MW.323 dimensions and equal chains). A hold is a stored record (`serde_json` values here, as the JS object): `line` (a wall's line
//! stays `off` mm from another wall's line or a grid line), `end` (a wall end stays on a grid line), `dim` (a dimension keeps its value;
//! `pair: true, follow` for a pair with a grid line, column, opening or wall end), `eq` (the dimensions of one chain stay equal; `mixed`
//! chains are kept by wall-dim-holds.js). The host gives the geometry it alone knows through [`HoldCtx`].
//!
//! distance_to, holds_of, keep, follow_grid, drop, rename_grid, chain_of, pair_follow, pair_check, TOL. Errors are [`WallsErr`] with the
//! hold that broke: `walls.err.held`, `walls.err.heldturn`, `walls.err.gridturn`.

use serde_json::Value as J;

use crate::draw::m::{self, V2};
use crate::draw::wall_square::{Mv, Plan};
use crate::draw::walls_cut::WallsErr;

/// mm: a hold is kept when the change leaves it within this
pub const TOL: f64 = 0.5;

/// `{ p, u }`: a point on a line and its direction.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LineP {
    pub p: V2,
    pub u: V2,
}
/// What `ctx.dim(id, walls)` answers: a dimension resolved on these walls.
#[derive(Clone, Debug, PartialEq)]
pub struct DimRes {
    pub value: f64,
    pub a: V2,
    pub b: V2,
    pub walls: [String; 2],
}
/// A wall as the library reads it: its guid and ends; the host keeps the rest.
pub trait HoldWall: Clone {
    fn guid(&self) -> &str;
    fn a(&self) -> V2;
    fn b(&self) -> V2;
    /// the wall with new ends (`{ ...w, a, b }`)
    fn with_ends(&self, a: V2, b: V2) -> Self;
}
/// The geometry the host gives (`ctx`).
pub trait HoldCtx<W: HoldWall> {
    /// `lineOf(wall, ref)`: a point on the wall's line `ref` and its direction
    fn line_of(&mut self, wall: &W, reference: &str) -> LineP;
    /// `grid(tag)` → `{ a, b }`: a grid line now (plan mm of the walls' level)
    fn grid(&mut self, tag: &str) -> Option<(V2, V2)>;
    /// `dim(id, walls)`
    fn dim(&mut self, id: &str, walls: &[W]) -> Option<DimRes>;
    /// `move(walls, guid, d)`: the wall moved d square to itself, its joined walls following
    fn move_(&mut self, walls: &[W], guid: &str, d: f64) -> Result<Plan, WallsErr>;
}

fn parallel() -> f64 {
    m::sin(0.5 * std::f64::consts::PI / 180.0)
}
fn unit(v: V2) -> V2 {
    let l = m::len(v);
    if l > 0.0 { [v[0] / l, v[1] / l] } else { [1.0, 0.0] }
}
fn held(hold: Option<&J>, key: &str) -> WallsErr {
    WallsErr { key: key.to_string(), hold: hold.cloned(), r: None }
}
fn truthy_num(x: f64) -> bool {
    x != 0.0 && !x.is_nan()
}

// ---------------------------------------------------------------------------------------------------- reading a hold record
/// `h.<k>` as text (None: not a string)
pub fn h_str<'a>(h: &'a J, k: &str) -> Option<&'a str> {
    h.get(k).and_then(|v| v.as_str())
}
/// `h.to` (an object), when there is one
fn h_to(h: &J) -> Option<&J> {
    h.get("to").filter(|v| v.is_object())
}
/// `h.to?.grid !== undefined`
pub fn to_grid(h: &J) -> Option<&J> {
    h_to(h).and_then(|t| t.get("grid"))
}
fn grid_tag(v: &J) -> String {
    v.as_str().map(str::to_string).unwrap_or_else(|| match v {
        J::Null => "null".to_string(),
        other => other.to_string(),
    })
}
fn to_wall(h: &J) -> Option<&str> {
    h_to(h).and_then(|t| t.get("wall")).and_then(|v| v.as_str())
}
fn h_ref(h: &J) -> &str {
    match h.get("ref").and_then(|v| v.as_str()) {
        Some(s) if !s.is_empty() => s,
        _ => "center",
    }
}
fn to_ref(h: &J) -> &str {
    match h_to(h).and_then(|t| t.get("ref")).and_then(|v| v.as_str()) {
        Some(s) if !s.is_empty() => s,
        _ => "center",
    }
}
/// `h.off || 0`
fn h_off(h: &J) -> f64 {
    let x = h.get("off").and_then(|v| v.as_f64()).unwrap_or(0.0);
    if truthy_num(x) { x } else { 0.0 }
}
fn strs(h: &J, k: &str) -> Vec<String> {
    match h.get(k) {
        Some(J::Array(a)) => a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect(),
        _ => vec![],
    }
}

/// `distanceTo(line, target)`: the signed distance of a line from a target line, square to the target (None when not parallel).
pub fn distance_to(line: &LineP, target: &LineP) -> Option<f64> {
    let tu = unit(target.u);
    let u = unit(line.u);
    if m::cross(u, tu).abs() > parallel() {
        return None;
    }
    Some(m::dot(m::sub(line.p, target.p), m::left(tu)))
}
fn grid_line(g: Option<(V2, V2)>) -> Option<LineP> {
    g.map(|(a, b)| LineP { p: a, u: unit(m::sub(b, a)) })
}
fn target_line<W: HoldWall, C: HoldCtx<W>>(h: &J, walls: &[W], ctx: &mut C) -> Option<LineP> {
    if let Some(g) = to_grid(h) {
        return grid_line(ctx.grid(&grid_tag(g)));
    }
    let tw = to_wall(h)?;
    let w = walls.iter().find(|x| x.guid() == tw)?;
    Some(ctx.line_of(w, to_ref(h)))
}

/// One dimension of a chain: its id and what `ctx.dim` answered (None: not resolved).
#[derive(Clone, Debug, PartialEq)]
pub struct ChainDim {
    pub id: String,
    pub r: Option<DimRes>,
}
/// `chainOf(list)`: the dimensions as one chain in a line: `(dims, walls)` in order, or None when they are not a chain.
pub fn chain_of(list: &[ChainDim]) -> Option<(Vec<String>, Vec<String>)> {
    if list.len() < 2 || list.iter().any(|x| x.r.as_ref().is_none_or(|r| r.walls[0] == r.walls[1])) {
        return None;
    }
    let rs: Vec<&DimRes> = list.iter().filter_map(|x| x.r.as_ref()).collect();
    let e0 = unit(m::sub(rs[0].b, rs[0].a));
    for r in &rs {
        if m::cross(e0, unit(m::sub(r.b, r.a))).abs() > parallel() {
            return None;
        }
    }
    let mut deg: Vec<(String, usize)> = Vec::new();
    for r in &rs {
        for g in &r.walls {
            match deg.iter_mut().find(|d| d.0 == *g) {
                Some(d) => d.1 += 1,
                None => deg.push((g.clone(), 1)),
            }
        }
    }
    if deg.len() != list.len() + 1 || deg.iter().any(|d| d.1 > 2) {
        return None;
    }
    let start = deg.iter().find(|d| d.1 == 1)?.0.clone();
    let mut dims: Vec<String> = Vec::new();
    let mut walls = vec![start];
    let mut used: Vec<&str> = Vec::new();
    loop {
        let cur = walls[walls.len() - 1].clone();
        let nx = list.iter().find(|x| !used.contains(&x.id.as_str()) && x.r.as_ref().is_some_and(|r| r.walls.contains(&cur)));
        let Some(nx) = nx else { break };
        let Some(r) = nx.r.as_ref() else { break };
        used.push(&nx.id);
        dims.push(nx.id.clone());
        walls.push(if r.walls[0] == cur { r.walls[1].clone() } else { r.walls[0].clone() });
    }
    let mut seen: Vec<&String> = Vec::new();
    for w in &walls {
        if !seen.contains(&w) {
            seen.push(w);
        }
    }
    if dims.len() == list.len() && seen.len() == walls.len() { Some((dims, walls)) } else { None }
}

/// `holdsOf(holds, guids)`: the holds that name any of these walls (as subject or target).
pub fn holds_of(holds: &[J], guids: &[String]) -> Vec<J> {
    holds
        .iter()
        .filter(|h| {
            h_str(h, "wall").is_some_and(|w| guids.iter().any(|g| g == w))
                || to_wall(h).is_some_and(|w| guids.iter().any(|g| g == w))
                || h_str(h, "kind") == Some("dim")
        })
        .cloned()
        .collect()
}

/// `applyPlan(walls, plan)`: the walls with the planned ends (a Map guid → wall: a later row with the same guid replaces an earlier).
fn apply_plan<W: HoldWall>(walls: &[W], plan: &Plan) -> Vec<W> {
    let mut out: Vec<W> = Vec::new();
    for w in walls {
        let nw = match plan.get(w.guid()) {
            Some(mv) => w.with_ends(mv.a, mv.b),
            None => w.clone(),
        };
        match out.iter().position(|x| x.guid() == w.guid()) {
            Some(i) => out[i] = nw,
            None => out.push(nw),
        }
    }
    out
}
fn merge(plan: &mut Plan, more: &Plan) {
    for (g, mv) in &more.items {
        plan.set(g, *mv);
    }
}

/// What a broken hold needs: which wall follows and by what measure.
struct Check {
    follow: String,
    along: Option<LineP>,
    err: f64,
    dim: Option<DimRes>,
    from_side: bool,
}
fn find<'a, W: HoldWall>(ws: &'a [W], g: &str) -> Option<&'a W> {
    ws.iter().find(|x| x.guid() == g)
}
/// How far the hold is out after the change, and which wall should follow (None: kept).
fn check<W: HoldWall, C: HoldCtx<W>>(h: &J, ws: &[W], ctx: &mut C, driven: &[String]) -> Result<Option<Check>, WallsErr> {
    let kind = h_str(h, "kind").unwrap_or("");
    let drv = |g: &str| driven.iter().any(|d| d == g);
    match kind {
        "line" => {
            let hw = h_str(h, "wall").unwrap_or("");
            let Some(w) = find(ws, hw) else { return Ok(None) };
            let Some(tgt) = target_line(h, ws, ctx) else { return Ok(None) };
            let line = ctx.line_of(w, h_ref(h));
            let Some(dl) = distance_to(&line, &tgt) else { return Err(held(Some(h), "walls.err.heldturn")) };
            let err = dl - h_off(h);
            if err.abs() <= TOL {
                return Ok(None);
            }
            if to_grid(h).is_some() {
                if drv(hw) {
                    return Err(held(Some(h), "walls.err.held"));
                }
                return Ok(Some(Check { follow: hw.to_string(), along: Some(tgt), err, dim: None, from_side: false }));
            }
            let tw = to_wall(h).unwrap_or("");
            let (sub0, tgt0) = (drv(hw), drv(tw));
            if sub0 && tgt0 {
                return Err(held(Some(h), "walls.err.held"));
            }
            // the side the person did not touch follows
            Ok(Some(if sub0 {
                Check { follow: tw.to_string(), along: Some(tgt), err: -err, dim: None, from_side: false }
            } else {
                Check { follow: hw.to_string(), along: Some(tgt), err, dim: None, from_side: false }
            }))
        }
        "end" => {
            let Some(w) = find(ws, h_str(h, "wall").unwrap_or("")) else { return Ok(None) };
            let tag = h_to(h).and_then(|t| t.get("grid")).map(grid_tag).unwrap_or_default();
            let Some(g) = ctx.grid(&tag) else { return Ok(None) };
            let l = grid_line(Some(g)).ok_or_else(|| WallsErr::key("TypeError"))?;
            let end = if h_str(h, "end") == Some("a") { w.a() } else { w.b() };
            let off = m::dot(m::sub(end, l.p), m::left(l.u));
            if off.abs() <= TOL {
                return Ok(None);
            }
            Err(held(Some(h), "walls.err.held")) // an end on a grid line follows only the grid (followGrid)
        }
        "dim" => {
            let Some(r) = ctx.dim(h_str(h, "dim").unwrap_or(""), ws) else { return Ok(None) };
            let err = r.value - h.get("value").and_then(|v| v.as_f64()).unwrap_or(f64::NAN);
            if err.abs() <= TOL {
                return Ok(None);
            }
            let (g0, g1) = (r.walls[0].clone(), r.walls[1].clone());
            let (d0, d1) = (drv(&g0), drv(&g1));
            if (d0 && d1) || g0 == g1 {
                return Err(held(Some(h), "walls.err.held"));
            }
            let follow = if d1 && !d0 { g0.clone() } else { g1 }; // the reference side holds unless it is the one the person moved
            let from_side = follow == g0;
            Ok(Some(Check { follow, along: None, err, dim: Some(r), from_side }))
        }
        "eq" => {
            if h.get("mixed").is_some_and(truthy) {
                return Ok(None); // MW.323: a chain through openings, columns or grid lines is kept by wall-dim-holds.js
            }
            let dims = strs(h, "dims");
            let walls = strs(h, "walls");
            let mut rs: Vec<DimRes> = Vec::new();
            for id in &dims {
                match ctx.dim(id, ws) {
                    Some(r) => rs.push(r),
                    None => return Ok(None),
                }
            }
            let mean = rs.iter().fold(0.0, |n, r| n + r.value) / (rs.len() as f64);
            for (i, r) in rs.iter().enumerate() {
                let err = r.value - mean;
                if err.abs() <= TOL {
                    continue;
                }
                let follow = walls.get(i + 1).cloned().unwrap_or_default();
                if drv(&follow) {
                    return Err(held(Some(h), "walls.err.held")); // the person moved a wall inside the chain
                }
                let from_side = follow == r.walls[0];
                return Ok(Some(Check { follow, along: None, err, dim: Some(r.clone()), from_side }));
            }
            Ok(None)
        }
        _ => Ok(None),
    }
}
/// JS truthiness of a JSON value.
pub fn truthy(v: &J) -> bool {
    match v {
        J::Null => false,
        J::Bool(b) => *b,
        J::Number(n) => n.as_f64().is_some_and(truthy_num),
        J::String(s) => !s.is_empty(),
        _ => true,
    }
}
/// The distance the follower moves square to itself (None: it cannot).
fn follow_move<W: HoldWall>(c: &Check, ws: &[W]) -> Option<f64> {
    let w = find(ws, &c.follow)?;
    let u = unit(m::sub(w.b(), w.a()));
    let n = m::left(u);
    if let Some(d) = &c.dim {
        // the follower moves so the value comes back: along the dimension, the far point moves by -err (the near point by +err)
        let e = unit(m::sub(d.b, d.a));
        let k = m::dot(n, e);
        if k.abs() < 0.05 {
            return None;
        }
        return Some((if c.from_side { c.err } else { -c.err }) / k);
    }
    // a line hold: the follower's line goes back to its distance from the target, moving square to the target
    let along = c.along?;
    let k = m::dot(n, m::left(unit(along.u)));
    if k.abs() < 0.05 {
        return None;
    }
    Some(-c.err / k)
}

/// `keep(walls, holds, plan, ctx, { driven, passes })`: after a change worked out as `plan` on `walls`: every hold the change breaks is
/// kept by moving the wall on the other side square (it follows, with its own joined walls), outward until nothing changes. → the plan, grown.
pub fn keep<W: HoldWall, C: HoldCtx<W>>(
    walls: &[W],
    holds: &[J],
    plan: &Plan,
    ctx: &mut C,
    driven: &[String],
    passes: usize,
) -> Result<Plan, WallsErr> {
    let mut out = plan.clone();
    let mut drv: Vec<String> = driven.to_vec();
    if holds.is_empty() {
        return Ok(out);
    }
    for _ in 0..passes {
        let ws = apply_plan(walls, &out);
        let mut moved = false;
        for h in holds {
            let Some(c) = check(h, &ws, ctx, &drv)? else { continue };
            let d = follow_move(&c, &ws);
            let d = match d {
                Some(d) if d.is_finite() => d,
                _ => return Err(held(Some(h), "walls.err.held")),
            };
            let more = ctx.move_(&ws, &c.follow, d)?;
            merge(&mut out, &more);
            if !drv.contains(&c.follow) {
                drv.push(c.follow.clone()); // it has followed: from now on it is held where it is
            }
            moved = true;
            break; // the walls changed: look at every hold again
        }
        if !moved {
            return Ok(out);
        }
    }
    Err(held(None, "walls.err.held"))
}

/// `followGrid(walls, holds, tag, ctx)`: a grid line moved: the walls held to it follow → plan.
pub fn follow_grid<W: HoldWall, C: HoldCtx<W>>(walls: &[W], holds: &[J], tag: &str, ctx: &mut C) -> Result<Plan, WallsErr> {
    let mut plan = Plan::default();
    let Some(g) = ctx.grid(tag) else { return Ok(plan) };
    let Some(l) = grid_line(Some(g)) else { return Ok(plan) };
    let mine: Vec<&J> = holds.iter().filter(|h| to_grid(h).is_some_and(|v| v.as_str() == Some(tag))).collect();
    for h in mine.iter().filter(|x| h_str(x, "kind") == Some("line")) {
        let ws = apply_plan(walls, &plan);
        let Some(w) = find(&ws, h_str(h, "wall").unwrap_or("")) else { continue };
        let line = ctx.line_of(w, h_ref(h));
        let Some(dl) = distance_to(&line, &l) else { return Err(held(Some(h), "walls.err.gridturn")) };
        let err = dl - h_off(h);
        if err.abs() <= TOL {
            continue;
        }
        let k = m::dot(m::left(unit(m::sub(w.b(), w.a()))), m::left(l.u));
        let more = ctx.move_(&ws, w.guid(), -err / k)?;
        merge(&mut plan, &more);
    }
    for h in mine.iter().filter(|x| h_str(x, "kind") == Some("end")) {
        let ws = apply_plan(walls, &plan);
        let Some(w) = find(&ws, h_str(h, "wall").unwrap_or("")) else { continue };
        let u = unit(m::sub(w.b(), w.a()));
        let c = m::cross(u, l.u);
        if c.abs() < 0.05 {
            return Err(held(Some(h), "walls.err.gridturn"));
        }
        let end_a = match h_str(h, "end") {
            Some("a") => true,
            Some("b") => false,
            _ => return Err(WallsErr::key("TypeError")),
        };
        let p = if end_a { w.a() } else { w.b() };
        let s = m::cross(m::sub(l.p, p), l.u) / c;
        let to = [p[0] + u[0] * s, p[1] + u[1] * s];
        if s.abs() <= TOL {
            continue;
        }
        let cur = plan.get(w.guid()).copied().unwrap_or(Mv { a: w.a(), b: w.b() });
        plan.set(w.guid(), if end_a { Mv { a: to, b: cur.b } } else { Mv { a: cur.a, b: to } });
        // what shares that end comes with it
        for x in &ws {
            if x.guid() == w.guid() {
                continue;
            }
            for e in [true, false] {
                let xe = if e { x.a() } else { x.b() };
                if m::hypot(xe[0] - p[0], xe[1] - p[1]) <= 1.0 {
                    let cx = plan.get(x.guid()).copied().unwrap_or(Mv { a: x.a(), b: x.b() });
                    plan.set(x.guid(), if e { Mv { a: to, b: cx.b } } else { Mv { a: cx.a, b: to } });
                }
            }
        }
    }
    Ok(plan)
}

/// `drop(holds, gone)`: the holds left when these walls / dimensions / grid tags are gone.
pub fn drop_holds(holds: &[J], gone: &[String]) -> Vec<J> {
    let has = |s: Option<&str>| s.is_some_and(|s| gone.iter().any(|g| g == s));
    holds
        .iter()
        .filter(|h| {
            !has(h_str(h, "wall"))
                && !has(to_wall(h))
                && !has(h_str(h, "dim"))
                && !strs(h, "walls").iter().any(|g| has(Some(g)))
                && !strs(h, "dims").iter().any(|g| has(Some(g)))
                && !to_grid(h).is_some_and(|g| has(Some(&format!("grid:{}", grid_tag(g)))))
        })
        .cloned()
        .collect()
}
/// `renameGrid(holds, from, to)`: a grid line's tag changed.
pub fn rename_grid(holds: &[J], from: &str, to: &str) -> Vec<J> {
    holds
        .iter()
        .map(|h| {
            if to_grid(h).is_some_and(|g| g.as_str() == Some(from)) {
                let mut o = h.clone();
                if let Some(t) = o.get_mut("to").and_then(|t| t.as_object_mut()) {
                    t.insert("grid".into(), J::String(to.to_string()));
                }
                o
            } else {
                h.clone()
            }
        })
        .collect()
}

/// What `pairFollow` answers: the side that follows, or the catalog key of why not.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PairFollow {
    Follow(usize),
    Err(&'static str),
}
/// `pairFollow(kinds, pinned)`: which side of a locked pair follows. kinds[i] 'wall' | 'end' | 'grid' | 'column' | 'opening'.
pub fn pair_follow(kinds: [&str; 2], pinned: [bool; 2]) -> PairFollow {
    let idx = |k: &str| kinds.iter().position(|x| *x == k).map_or(-1, |i| i as i64);
    let has = |a: &str, b: &str| (kinds[0] == a && kinds[1] == b) || (kinds[0] == b && kinds[1] == a);
    let one = |f: i64| -> PairFollow {
        let fu = if f == 1 { 1 } else { 0 };
        if f >= 0 && pinned[fu] { PairFollow::Err("walls.err.dimpinned") } else { PairFollow::Follow(fu) }
    };
    if kinds[0] == "grid" && kinds[1] == "grid" {
        return one(1);
    }
    if has("grid", "wall") {
        return one(idx("wall"));
    }
    if has("grid", "column") {
        return one(idx("column"));
    }
    if has("wall", "column") {
        let c = idx("column");
        let cu = if c == 1 { 1 } else { 0 };
        return one(if pinned[cu] { 1 - c } else { c });
    }
    if has("end", "opening") {
        return one(idx("opening"));
    }
    PairFollow::Err("walls.err.dimpair")
}
/// What `pairCheck` answers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PairCheck {
    /// null: the pair is at its value
    Kept,
    /// move the follower by this
    Shift(V2),
    Err(&'static str),
}
/// `pairCheck({ now, was, dir, value, follow, fixed })`: is a locked pair still at its value?
pub fn pair_check(now: [V2; 2], was: Option<[V2; 2]>, dir: V2, value: f64, follow: usize, fixed: bool) -> PairCheck {
    let o = 1 - follow;
    let base = was.unwrap_or(now);
    let r = m::sub(base[follow], base[o]);
    let l = m::hypot(r[0], r[1]);
    if l > 1.0 && m::dot(r, dir).abs() / l < 0.2 {
        return PairCheck::Err("walls.err.gridturn");
    }
    let e = if m::dot(r, dir) < 0.0 { [-dir[0], -dir[1]] } else { dir };
    let delta = m::dot(m::sub(now[follow], now[o]), e);
    if (delta - value).abs() <= TOL {
        return PairCheck::Kept;
    }
    let moved = |i: usize| was.is_some_and(|w| m::dot(m::sub(now[i], w[i]), e).abs() > TOL);
    if fixed || (moved(follow) && !moved(o)) {
        return PairCheck::Err("walls.err.held"); // the person moved the follower itself, or two locks fight
    }
    PairCheck::Shift([e[0] * (value - delta), e[1] * (value - delta)])
}
