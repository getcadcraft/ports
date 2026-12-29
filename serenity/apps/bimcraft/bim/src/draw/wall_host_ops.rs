//! wall-host.js (BimCraft 0.17.0), the writers: a wall hosted on another wall keeps its tie through every change. `hostSnapshot` and
//! `keepHosted` run inside every `op` (before and after the change), `syncRepeats` repeats the host's doors, windows and wall openings
//! through the hosted wall, `hostWallOn`, `setHostValues` and `setFree` are the commands, `carryHosts` carries ties to copies and
//! `followHosts` clears the ties of walls whose host is gone. The pure rules are in `wall_host.rs`.

use std::collections::HashMap;

use cc_io_ifc::model::Id;
use serde_json::{Value as J, json};

use crate::api::{JsErr, R};
use crate::draw::m::{self, V2, dot, sub};
use crate::draw::opening_heads::{RawHead, raw_of, read_head};
use crate::draw::openings::read_openings;
use crate::draw::wall_host::{
    MARK_PSET, Projected, Source, Tie, check_host, clear_tie, fail, full_tie, len, mid, parallel, place_from, project_openings, read_mark,
    tie_from, unit, word, write_mark_on, write_tie,
};
use crate::draw::wall_model::{HostTie, ModelWall, read_model_walls};
use crate::draw::wall_openings::{OpOut, OpenSpec, WallOpening, put_opening, read_wall_openings};
use crate::draw::wall_ops::{Ctx, after_wall_move, op, settle};
use crate::draw::wall_write::{UpdateOpts, WallChanges, regen_walls, update_wall};
use crate::draw::writer::W;
use crate::pin_core::pin_err_key;

const TOL: f64 = 0.5;

/// `JSON.stringify(head)` of a head as `cleanHead` leaves it ('' = none), the key two heads are compared by.
pub fn head_key(h: &Option<RawHead>) -> String {
    let Some(h) = h else { return String::new() };
    head_json(h).to_string()
}
/// The head as the JSON `readHead` / `cleanHead` give.
pub fn head_json(h: &RawHead) -> J {
    let n = |v: f64| crate::js::jn(v);
    match h.kind.as_str() {
        "arch" => json!({"kind": "arch", "rise": n(h.rise)}),
        "rounded" => json!({"kind": "rounded", "radius": n(h.radius)}),
        "outline" => {
            json!({"kind": "outline", "pts": h.pts.as_ref().map(|p| p.iter().map(|q| if q[2] != 0.0 && !q[2].is_nan() { json!([n(q[0]), n(q[1]), n(q[2])]) } else { json!([n(q[0]), n(q[1])]) }).collect::<Vec<_>>())})
        }
        k => json!({"kind": k}),
    }
}
fn head_from_json(v: &J) -> Option<RawHead> {
    let kind = v["kind"].as_str()?;
    let mut h = RawHead::new(kind);
    h.rise = v["rise"].as_f64().unwrap_or(f64::NAN);
    h.radius = v["radius"].as_f64().unwrap_or(f64::NAN);
    h.pts = v["pts"].as_array().map(|a| {
        a.iter()
            .map(|p| [p[0].as_f64().unwrap_or(f64::NAN), p[1].as_f64().unwrap_or(f64::NAN), p.get(2).and_then(J::as_f64).unwrap_or(0.0)])
            .collect()
    });
    Some(h)
}

/// `isPinRefusal(e)`: a change of a tied wall the walls' own function refuses because it is pinned: it stays, tie and all.
pub fn is_pin_refusal(e: &JsErr) -> bool {
    pin_err_key(e).is_some_and(|k| k.to_lowercase().contains("pin")) || (!e.0.contains(' ') && e.0.to_lowercase().contains("pin"))
}

/// What a hosted wall had before a change.
#[derive(Clone, Debug)]
pub struct TieRec {
    pub stored: HostTie,
    pub tie: Option<Tie>,
}
/// `hostSnapshot(w)`: the walls as they stand and the ties.
#[derive(Clone, Debug, Default)]
pub struct HostSnap {
    pub walls: Vec<ModelWall>,
    pub ties: HashMap<String, TieRec>,
}
impl HostSnap {
    fn wall(&self, guid: &str) -> Option<&ModelWall> {
        self.walls.iter().find(|x| x.base.guid == guid)
    }
}

/// `openingsOf(w, walls)`: the doors and windows, then the wall openings, as the host's sources.
fn sources_of(w: &mut W<'_>, walls: &[ModelWall]) -> R<Vec<Source>> {
    let plain: Vec<_> = walls.iter().map(|x| x.base.clone()).collect();
    let mut out = Vec::new();
    for o in read_openings(w, None, &plain)? {
        let head = read_head(w, o.opening_id)?.map(|h| head_json(&raw_of(&h)));
        out.push(Source { guid: o.guid, wall_guid: o.wall_guid, offset: o.offset, width: o.width, sill: o.sill, height: o.height, head });
    }
    for o in read_wall_openings(w, walls)? {
        out.push(Source {
            guid: o.guid.clone(),
            wall_guid: o.wall_guid.clone(),
            offset: o.s.offset,
            width: o.s.width,
            sill: o.s.sill,
            height: o.s.height,
            head: o.s.head.as_ref().map(head_json),
        });
    }
    Ok(out)
}
/// `marked(w, walls, wallGuid)`: the wall openings of one wall, each with the host opening it repeats (`from`, '' = none).
fn marked(w: &mut W<'_>, walls: &[ModelWall], wall_guid: &str) -> R<Vec<(WallOpening, String)>> {
    let mine: Vec<ModelWall> = walls.iter().filter(|x| x.base.guid == wall_guid).cloned().collect();
    let mut out = Vec::new();
    for o in read_wall_openings(w, &mine)? {
        let from = match &o.from {
            Some(f) if !f.is_empty() => f.clone(),
            _ => read_mark(w, o.id)?,
        };
        out.push((o, from));
    }
    Ok(out)
}
fn same_hole(a: &OpenSpec, b: &Projected) -> bool {
    (a.offset - b.offset).abs() < TOL
        && (a.width - b.width).abs() < TOL
        && (a.sill - b.sill).abs() < TOL
        && (a.height - b.height).abs() < TOL
}
fn near(p: V2, q: V2, tol: f64) -> bool {
    (p[0] - q[0]).abs() <= tol && (p[1] - q[1]).abs() <= tol
}
fn same_geom(x: &ModelWall, y: &ModelWall) -> bool {
    near(x.base.a, y.base.a, 1e-6) && near(x.base.b, y.base.b, 1e-6) && (x.base.t - y.base.t).abs() < 1e-6
}

/// `hostSnapshot(w)`: before a change. Openings a finish wall took before MW.1653 carry no mark: the ones that stand where the host's stand
/// are marked now.
pub fn host_snapshot(w: &mut W<'_>) -> R<HostSnap> {
    let walls = read_model_walls(w, None)?;
    if !walls.iter().any(|x| x.host_tie.is_some()) {
        return Ok(HostSnap { walls, ties: HashMap::new() });
    }
    let sources = sources_of(w, &walls)?;
    let mut ties = HashMap::new();
    for x in &walls {
        let Some(stored) = &x.host_tie else { continue };
        let host = walls.iter().find(|y| y.base.guid == stored.host);
        ties.insert(x.base.guid.clone(), TieRec { stored: stored.clone(), tie: full_tie(Some(stored), host, x) });
        let Some(host) = host else { continue };
        let mut mine = marked(w, &walls, &x.base.guid)?;
        let want = project_openings(host, x, &sources);
        for o in &want {
            if mine.iter().any(|m| m.1 == o.of) {
                continue;
            }
            if let Some(hit) = mine.iter_mut().find(|m| m.1.is_empty() && same_hole(&m.0.s, o)) {
                write_mark_on(w, hit.0.id, &o.of)?;
                hit.1 = o.of.clone();
            }
        }
    }
    Ok(HostSnap { walls, ties })
}

/// A wall that covers a hosted wall's middle after the host went or was cut: (overlap, host, tie).
pub struct Covering {
    pub over: f64,
    pub host: ModelWall,
    pub tie: Tie,
}
fn collinear(h: &ModelWall, c: &ModelWall) -> bool {
    let u = unit(sub(h.base.b, h.base.a));
    parallel(h, c) && m::cross(u, sub(c.base.a, h.base.a)).abs() < 1.0 && m::cross(u, sub(c.base.b, h.base.a)).abs() < 1.0
}
/// `coveringWall(walls, hosted, tie, oldHost)`: a wall on the same level, running the same way at the same distance, that covers the hosted
/// wall's middle.
pub fn covering_wall(walls: &[ModelWall], hosted: &ModelWall, tie: &Tie, old_host: Option<&ModelWall>) -> Option<Covering> {
    let truthy = |v: f64| v != 0.0 && !v.is_nan();
    let mut best: Option<Covering> = None;
    for c in walls {
        if c.base.guid == hosted.base.guid || c.base.storey != hosted.base.storey || truthy(c.bulge) || c.ts.is_some_and(truthy) || c.stack
        {
            continue;
        }
        if let Some(oh) = old_host
            && !collinear(oh, c)
        {
            continue;
        }
        let Some(now) = tie_from(c, hosted) else { continue };
        let r = old_host.unwrap_or(c);
        let sign = if dot(sub(c.base.b, c.base.a), sub(r.base.b, r.base.a)) < 0.0 { -1 } else { 1 };
        if now.side * sign != tie.side || (now.gap - tie.gap).abs() > 1.0 {
            continue;
        }
        let l = len(sub(c.base.b, c.base.a));
        let s = dot(sub(mid(hosted), c.base.a), unit(sub(c.base.b, c.base.a)));
        if s < -1.0 || s > l + 1.0 {
            continue;
        }
        let over = m::min(l - now.end, l) - m::max(now.start, 0.0);
        if best.as_ref().is_none_or(|b| over > b.over) {
            best = Some(Covering { over, host: c.clone(), tie: now });
        }
    }
    best
}
/// `recut(oldHost, host, snap, byGuid)`: was the old host split, or joined with a neighbour, by this change?
fn recut(old_host: &ModelWall, host: &ModelWall, snap: &HostSnap, now: &[ModelWall]) -> bool {
    if !collinear(old_host, host) {
        return false;
    }
    let u = unit(sub(old_host.base.b, old_host.base.a));
    let l = len(sub(old_host.base.b, old_host.base.a));
    let overlaps = |c: &ModelWall| {
        let (p, q) = (dot(sub(c.base.a, old_host.base.a), u), dot(sub(c.base.b, old_host.base.a), u));
        let (s0, s1) = if p <= q { (p, q) } else { (q, p) };
        c.base.storey == old_host.base.storey && collinear(old_host, c) && m::min(l, s1) - m::max(0.0, s0) > 10.0
    };
    for c in now {
        if snap.wall(&c.base.guid).is_none() && overlaps(c) {
            return true;
        }
    }
    for c in &snap.walls {
        if c.base.guid == old_host.base.guid
            || now.iter().any(|x| x.base.guid == c.base.guid)
            || c.base.storey != old_host.base.storey
            || !collinear(old_host, c)
        {
            continue;
        }
        return true;
    }
    false
}
/// `hostFirst(walls)`: hosts before the walls hosted on them.
pub fn host_first(walls: &[ModelWall]) -> Vec<String> {
    fn add(walls: &[ModelWall], x: &ModelWall, seen: &mut Vec<String>, out: &mut Vec<String>) {
        if seen.contains(&x.base.guid) {
            return;
        }
        seen.push(x.base.guid.clone());
        if let Some(h) = x.host_tie.as_ref().and_then(|t| walls.iter().find(|y| y.base.guid == t.host)) {
            add(walls, h, seen, out);
        }
        out.push(x.base.guid.clone());
    }
    let (mut seen, mut out) = (Vec::new(), Vec::new());
    for x in walls {
        add(walls, x, &mut seen, &mut out);
    }
    out
}
/// `dropRepeats(w, walls, wallGuid)`: take the repeated openings off a wall → (source GlobalId, the opening's GlobalId), so it can be made
/// again as the same one.
pub fn drop_repeats(w: &mut W<'_>, walls: &[ModelWall], wall_guid: &str) -> R<Vec<(String, String)>> {
    let mut kept = Vec::new();
    for (o, from) in marked(w, walls, wall_guid)? {
        if !from.is_empty() {
            kept.push((from, o.guid.clone()));
            w.drop_product(&[o.id])?;
        }
    }
    Ok(kept)
}

/// `keepHosted(w, snap, hooks)`: after a change, each hosted wall is placed again against its host in its final place (in the same undo
/// step); a hosted wall dragged along its host keeps the new ends, one dragged off is refused, a host that was split or joined hands its
/// walls to the piece they lie on, and the host's openings are repeated through the hosted wall.
pub fn keep_hosted(w: &mut W<'_>, ctx: &mut Ctx<'_>, snap: Option<&HostSnap>) -> R<()> {
    let mut walls = read_model_walls(w, None)?;
    if !walls.iter().any(|x| x.host_tie.is_some()) && snap.is_none_or(|s| s.ties.is_empty()) {
        return Ok(());
    }
    let mut touched: Vec<String> = Vec::new();
    let mut storeys: Vec<Option<Id>> = Vec::new();
    let mut kept: Vec<(String, String)> = Vec::new();
    // set free by a command: the repeated openings stay, as ordinary ones
    for x in &walls {
        if x.host_tie.is_none() && snap.is_some_and(|s| s.ties.contains_key(&x.base.guid)) {
            for (o, from) in marked(w, &walls, &x.base.guid)? {
                if !from.is_empty() {
                    write_mark_on(w, o.id, "")?;
                }
            }
        }
    }
    for g in host_first(&walls) {
        walls = read_model_walls(w, None)?;
        let Some(x) = walls.iter().find(|y| y.base.guid == g).cloned() else { continue };
        let Some(stored) = x.host_tie.clone() else { continue };
        let before = snap.and_then(|s| s.ties.get(&g));
        let was = snap.and_then(|s| s.wall(&g));
        let mut host: Option<ModelWall> = walls.iter().find(|y| y.base.guid == stored.host).cloned();
        let tie: Option<Tie>;
        let mut write = false;
        let rewritten = before.is_none_or(|b| b.stored != stored);
        let old_host = snap.and_then(|s| s.wall(&stored.host));
        if host.is_none() {
            let t0 = before.and_then(|b| b.tie.clone());
            let c = match (&t0, old_host) {
                (Some(t0), Some(oh)) => covering_wall(&walls, &x, t0, Some(oh)),
                _ => None,
            };
            if let Some(c) = c {
                host = Some(c.host);
                tie = Some(c.tie);
                write = true;
            } else {
                clear_tie(w, x.base.id)?;
                for (o, from) in marked(w, &walls, &g)? {
                    if !from.is_empty() {
                        write_mark_on(w, o.id, "")?;
                    }
                }
                continue;
            }
        } else if rewritten {
            tie = full_tie(Some(&stored), host.as_ref(), &x);
            write = tie.is_some();
        } else {
            let (Some(b), Some(was), Some(old_host)) = (before, was, old_host) else { continue };
            let Some(t0) = b.tie.clone() else { continue }; // a tie that did not fit its host before the change is left as it is
            let Some(h) = host.clone() else { continue };
            let mut chosen: Option<Tie> = None;
            let host_changed = !same_geom(old_host, &h);
            let self_changed = !same_geom(was, &x);
            if host_changed {
                let c = match snap {
                    Some(s) if recut(old_host, &h, s, &walls) => covering_wall(&walls, &x, &t0, Some(old_host)),
                    _ => None,
                };
                if let Some(c) = c {
                    host = Some(c.host);
                    chosen = Some(c.tie);
                    write = true;
                } else if !self_changed && near(h.base.a, old_host.base.b, 1.0) && near(h.base.b, old_host.base.a, 1.0) {
                    chosen = Some(Tie { side: -t0.side, start: t0.end, end: t0.start, dir: -t0.dir, ..t0.clone() }); // the host now runs the other way
                    write = true;
                } else if self_changed {
                    let now = tie_from(&h, &x); // mirrored together: it is now on the host's other side
                    if let Some(now) = now
                        && now.side != t0.side
                        && (now.gap - t0.gap).abs() < 1.0
                    {
                        chosen = Some(now);
                        write = true;
                    }
                }
            } else if self_changed {
                let now = tie_from(&h, &x);
                if (was.base.t - x.base.t).abs() > 1e-6 {
                    if let Some(now) = now {
                        chosen = Some(Tie { start: now.start, end: now.end, dir: now.dir, ..t0.clone() });
                        write = true;
                    }
                } else if let Some(now) = now.filter(|n| n.side == t0.side && (n.gap - t0.gap).abs() < 1.0) {
                    chosen = Some(Tie { gap: t0.gap, ..now });
                    write = true;
                } else {
                    return fail("hostwall.err.off");
                }
            }
            tie = Some(chosen.unwrap_or(t0));
        }
        let (Some(tie), Some(host)) = (tie, host) else { continue };
        let Some((ta, tb)) = place_from(&host, &tie, x.base.t) else { continue }; // the host got too short: the wall stays, the tie too
        if !near(ta, x.base.a, 1e-3) || !near(tb, x.base.b, 1e-3) {
            let old = walls.clone();
            let ops0 = ctx.host.read_openings(w, &old)?;
            for (k, v) in drop_repeats(w, &old, &g)? {
                kept.push((format!("{g} {k}"), v));
            }
            let moved = (|| -> R<()> {
                let ch = WallChanges { a: Some(ta.to_vec()), b: Some(tb.to_vec()), ..Default::default() };
                update_wall(w, &g, &ch, &UpdateOpts { carry_joined: false, previous_type: None }, ctx.starter_lod)?;
                after_wall_move(w, ctx, &old, &ops0, std::slice::from_ref(&g), false)
            })();
            match moved {
                Ok(()) => {
                    if !touched.contains(&g) {
                        touched.push(g.clone());
                    }
                    if !storeys.contains(&x.base.storey) {
                        storeys.push(x.base.storey);
                    }
                }
                Err(e) if is_pin_refusal(&e) => {}
                Err(e) => return Err(e),
            }
        }
        if write {
            write_tie(w, x.base.id, &tie)?;
        }
    }
    if !touched.is_empty() {
        settle(w, ctx, &storeys, Some(&touched))?;
    }
    sync_repeats(w, ctx, &kept)
}

/// `syncRepeats(w, kept)`: the repeated openings as the hosts' openings now are. `kept`: GlobalIds to give openings that were taken off to
/// be made again, by "wall source".
pub fn sync_repeats(w: &mut W<'_>, ctx: &mut Ctx<'_>, kept: &[(String, String)]) -> R<()> {
    let mut cut: Vec<(Option<Id>, Vec<String>)> = Vec::new();
    for g in host_first(&read_model_walls(w, None)?) {
        let walls = read_model_walls(w, None)?;
        let Some(x) = walls.iter().find(|y| y.base.guid == g).cloned() else { continue };
        let Some(host) = x.host_tie.as_ref().and_then(|t| walls.iter().find(|y| y.base.guid == t.host)).cloned() else { continue };
        let mut mine = marked(w, &walls, &g)?;
        let want = project_openings(&host, &x, &sources_of(w, &walls)?);
        let mut used: Vec<Id> = Vec::new();
        let mut changed = false;
        for o in &want {
            let mut have: Option<usize> = mine.iter().position(|m| m.1 == o.of && !used.contains(&m.0.id));
            if have.is_none() {
                have = mine.iter().position(|m| m.1.is_empty() && !used.contains(&m.0.id) && same_hole(&m.0.s, o));
                if let Some(i) = have {
                    write_mark_on(w, mine[i].0.id, &o.of)?;
                    mine[i].1 = o.of.clone();
                }
            }
            if let Some(i) = have
                && same_hole(&mine[i].0.s, o)
                && head_key(&mine[i].0.s.head) == o.head.as_ref().map(|h| h.to_string()).unwrap_or_default()
            {
                used.push(mine[i].0.id);
                continue;
            }
            let guid =
                have.map(|i| mine[i].0.guid.clone()).or_else(|| kept.iter().find(|k| k.0 == format!("{g} {}", o.of)).map(|k| k.1.clone()));
            if let Some(i) = have {
                used.push(mine[i].0.id);
                w.drop_product(&[mine[i].0.id])?;
            }
            let spec = OpenSpec {
                offset: o.offset,
                width: o.width,
                height: o.height,
                sill: o.sill,
                head: o.head.as_ref().and_then(head_from_json),
                reveal: None,
                lintel: None,
            };
            let ng = w.gid(guid.as_deref());
            match put_opening(w, &x, &spec, &ng) {
                Ok(id) => {
                    write_mark_on(w, id, &o.of)?;
                    changed = true;
                }
                Err(e) => {
                    if !crate::draw::wall_openings::is_key_err(&e) {
                        return Err(e);
                    }
                }
            }
        }
        for m in &mine {
            if !m.1.is_empty() && !used.contains(&m.0.id) {
                w.drop_product(&[m.0.id])?;
                changed = true;
            }
        }
        let prefix = format!("{g} ");
        if changed || kept.iter().any(|k| k.0.starts_with(&prefix)) {
            match cut.iter_mut().find(|c| c.0 == x.base.storey) {
                Some(c) => c.1.push(g.clone()),
                None => cut.push((x.base.storey, vec![g.clone()])),
            }
        }
    }
    for (st, list) in cut {
        regen_walls(w, st, Some(&list), &mut ctx.wall)?;
    }
    Ok(())
}

// ------------------------------------------------------------------------------------------------------------ the commands

fn id_out(id: Option<Id>) -> OpOut {
    OpOut { id, ids: vec![id.unwrap_or(f64::NAN)], made: Vec::new() }
}

/// `hostWallOn(guid, host, face)`'s body: a wall is laid against the host's face ('left' | 'right'), covering the stretch of the host it
/// stood beside.
pub fn host_wall_on_inner(w: &mut W<'_>, ctx: &mut Ctx<'_>, guid: &str, host_guid: &str, face: &str) -> R<OpOut> {
    let walls = read_model_walls(w, None)?;
    let (Some(x), Some(host)) = (walls.iter().find(|y| y.base.guid == guid), walls.iter().find(|y| y.base.guid == host_guid)) else {
        return fail("model.err.nowall");
    };
    check_host(&walls, x, host)?;
    let u = unit(sub(host.base.b, host.base.a));
    let l = len(sub(host.base.b, host.base.a));
    let sa = dot(sub(x.base.a, host.base.a), u);
    let sb = dot(sub(x.base.b, host.base.a), u);
    let mut lo = m::max(0.0, m::min(sa, sb));
    let mut hi = m::min(l, m::max(sa, sb));
    if hi - lo < 50.0 {
        // it stood across the host or past its end: it keeps its length, inside the host
        let n = m::min(l, x.base.len);
        let c = m::max(n / 2.0, m::min(l - n / 2.0, (sa + sb) / 2.0));
        lo = c - n / 2.0;
        hi = c + n / 2.0;
    }
    let tie = Tie {
        host: host_guid.to_string(),
        side: if face == "right" { -1 } else { 1 },
        gap: 0.0,
        start: lo,
        end: l - hi,
        dir: if sb >= sa { 1 } else { -1 },
    };
    let Some((ta, tb)) = place_from(host, &tie, x.base.t) else { return fail("hostwall.err.short") };
    // moved here (not by keepHosted), so that a pinned wall is refused in its own words and the walls joined to it stay
    let ops0 = ctx.host.read_openings(w, &walls)?;
    drop_repeats(w, &walls, guid)?; // hosted elsewhere before: that host's openings go first
    let ch = WallChanges { a: Some(ta.to_vec()), b: Some(tb.to_vec()), ..Default::default() };
    update_wall(w, guid, &ch, &UpdateOpts { carry_joined: false, previous_type: None }, ctx.starter_lod)?;
    after_wall_move(w, ctx, &walls, &ops0, &[guid.to_string()], false)?;
    write_tie(w, x.base.id, &tie)?;
    settle(w, ctx, &[x.base.storey], Some(&[guid.to_string()]))?;
    let id = w.by_guid(guid)?;
    Ok(id_out(id))
}
/// `hostWallOn(guid, host, face)`
pub fn host_wall_on(w: &mut W<'_>, ctx: &mut Ctx<'_>, guid: &str, host_guid: &str, face: &str) -> R<OpOut> {
    op(w, ctx, |w, ctx| host_wall_on_inner(w, ctx, guid, host_guid, face))
}

/// The typed values of a hosted wall.
#[derive(Clone, Debug, Default)]
pub struct HostValues {
    pub gap: Option<f64>,
    pub start: Option<f64>,
    pub end: Option<f64>,
    pub face: Option<String>,
}
/// `setHostValues(guid, changes)`'s body.
pub fn set_host_values_inner(w: &mut W<'_>, guid: &str, c: &HostValues) -> R<OpOut> {
    let walls = read_model_walls(w, None)?;
    let x = walls.iter().find(|y| y.base.guid == guid);
    let host = x.and_then(|x| x.host_tie.as_ref()).and_then(|t| walls.iter().find(|y| y.base.guid == t.host));
    let (Some(x), Some(host)) = (x, host) else { return fail("model.err.nowall") };
    let Some(mut tie) = full_tie(x.host_tie.as_ref(), Some(host), x) else { return Err(JsErr("TypeError: tie".into())) };
    for (v, slot) in [(c.gap, &mut tie.gap), (c.start, &mut tie.start), (c.end, &mut tie.end)] {
        if let Some(v) = v {
            if !v.is_finite() {
                return fail("hostwall.err.value");
            }
            *slot = v;
        }
    }
    if let Some(f) = c.face.as_deref().filter(|f| !f.is_empty()) {
        tie.side = if f == "right" { -1 } else { 1 };
    }
    if place_from(host, &tie, x.base.t).is_none() {
        return fail("hostwall.err.short");
    }
    write_tie(w, x.base.id, &tie)?;
    let id = w.by_guid(guid)?;
    Ok(id_out(id))
}
/// `setHostValues(guid, changes)`
pub fn set_host_values(w: &mut W<'_>, ctx: &mut Ctx<'_>, guid: &str, c: &HostValues) -> R<OpOut> {
    op(w, ctx, |w, _| set_host_values_inner(w, guid, c))
}

/// `setFree(guids)`'s body.
pub fn set_free_inner(w: &mut W<'_>, guids: &[String]) -> R<OpOut> {
    let list: Vec<ModelWall> =
        read_model_walls(w, None)?.into_iter().filter(|x| guids.contains(&x.base.guid) && x.host_tie.is_some()).collect();
    for x in &list {
        clear_tie(w, x.base.id)?;
    }
    let out: Vec<Id> = list.iter().map(|x| x.base.id).collect();
    Ok(OpOut { id: out.first().copied(), ids: out, made: Vec::new() })
}
/// `setFree(guids)`
pub fn set_free(w: &mut W<'_>, ctx: &mut Ctx<'_>, guids: &[String]) -> R<OpOut> {
    op(w, ctx, |w, _| set_free_inner(w, guids))
}

/// `carryHosts(w, srcWalls, pairs)`: copies: the copy of a hosted wall is hosted on the copy of its host, else it is free. `pairs` = (source
/// GlobalId, copy GlobalId).
pub fn carry_hosts(w: &mut W<'_>, src_walls: &[ModelWall], pairs: &[(String, String)]) -> R<()> {
    let to = |g: &str| pairs.iter().find(|p| p.0 == g).map(|p| p.1.clone());
    let list: Vec<&ModelWall> =
        src_walls.iter().filter(|x| x.host_tie.as_ref().is_some_and(|t| to(&x.base.guid).is_some() && to(&t.host).is_some())).collect();
    if list.is_empty() {
        return Ok(());
    }
    let walls = read_model_walls(w, None)?;
    for src in list {
        let Some(t) = &src.host_tie else { continue };
        let x = to(&src.base.guid).and_then(|g| walls.iter().find(|y| y.base.guid == g));
        let host = to(&t.host).and_then(|g| walls.iter().find(|y| y.base.guid == g));
        let tie = match (x, host) {
            (Some(x), Some(h)) => tie_from(h, x),
            _ => None,
        };
        if let (Some(tie), Some(x)) = (tie, x) {
            let gap = t.gap.unwrap_or(tie.gap);
            write_tie(w, x.base.id, &Tie { gap, ..tie })?;
        }
    }
    Ok(())
}

/// `followHosts(W, api, mid)`: after a delete that is not a building-tool step, the ties to walls that are gone are cleared → whether it wrote
/// anything. (A failure is swallowed: `null`.)
pub fn follow_hosts(w: &mut W<'_>) -> R<bool> {
    let Ok(walls) = read_model_walls(w, None) else { return Ok(false) };
    let lost: Vec<&ModelWall> =
        walls.iter().filter(|x| x.host_tie.as_ref().is_some_and(|t| !walls.iter().any(|y| y.base.guid == t.host))).collect();
    if lost.is_empty() {
        return Ok(false);
    }
    let done = w.run(|writer| {
        for x in &lost {
            clear_tie(writer, x.base.id)?;
            for (o, from) in marked(writer, &walls, &x.base.guid)? {
                if !from.is_empty() {
                    write_mark_on(writer, o.id, "")?;
                }
            }
        }
        Ok(())
    });
    Ok(done.is_ok())
}

/// `word(key)` of a hosted-wall error (the text the walls' own function and the checks raise).
pub fn host_word(key: &str) -> String {
    word(key, &[])
}
/// The pset a repeated opening is marked in.
pub const REPEAT_PSET: &str = MARK_PSET;
