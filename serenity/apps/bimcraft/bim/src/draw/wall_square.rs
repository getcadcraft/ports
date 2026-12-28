//! walls/square.js (BimCraft's wall-square.js hands it on) — moving walls and keeping their corners (0.9 FX.22, FX.62, FX.67): the join
//! solver. No model access: each function takes the walls of a level as rows ([`SqWall`], plan mm; `joins` = the stored join record the
//! solver uses instead of looking at where ends are) and answers with the new ends as a [`Plan`] (JS `Map` guid → { a, b }, in
//! insertion order). A refusal is the error `model.err.short` (or `model.err.nowall` / `model.err.angle`).
//!
//! squareMove, moveJoined, squareUp, offSquare, setAngle / angleOf, setLength / setLengthGrow / lengthFrom, roomSize / setRoomSize,
//! moveOutward, squareSnap, fixedPoint, oppositeWall, squareDistance, MEASURE_FROM, GROW, SQUARE_TOL.

use cc_io_ifc::model::Id;

use crate::api::R;
use crate::draw::m::{self, V2};
use crate::draw::wall_model::{JoinRef, ModelWall};
use crate::draw::writer::key_err;

pub const SQUARE_TOL: f64 = 10.0;
pub const MEASURE_FROM: [&str; 3] = ["center", "inside", "outside"];
pub const GROW: [&str; 3] = ["start", "end", "centre"];
const NODE_TOL: f64 = 1.0;
const D2R: f64 = std::f64::consts::PI / 180.0;

/// `PARALLEL = Math.sin(5 * D2R)`
fn parallel_tol() -> f64 {
    m::sin(5.0 * D2R)
}

/// One stored join of a wall (`{ other, pos, otherPos, kind }`).
#[derive(Clone, Debug, PartialEq)]
pub struct SqJoin {
    pub other: String,
    pub pos: String,
    pub other_pos: String,
    pub kind: String,
}
impl From<&JoinRef> for SqJoin {
    fn from(j: &JoinRef) -> SqJoin {
        SqJoin { other: j.other.clone(), pos: j.pos.into(), other_pos: j.other_pos.into(), kind: j.kind.into() }
    }
}

/// A wall as the solver reads it.
#[derive(Clone, Debug, PartialEq)]
pub struct SqWall {
    pub guid: String,
    pub a: V2,
    pub b: V2,
    pub t: f64,
    pub bulge: f64,
    pub storey: Option<Id>,
    pub joins: Option<Vec<SqJoin>>,
    /// the stored Length (`wall.len`), when the row has one
    pub len: Option<f64>,
    pub ext_side: String,
    pub join_off: Option<(bool, bool)>,
}
impl SqWall {
    pub fn from_model(x: &ModelWall) -> SqWall {
        SqWall {
            guid: x.base.guid.clone(),
            a: x.base.a,
            b: x.base.b,
            t: x.base.t,
            bulge: x.bulge,
            storey: x.base.storey,
            joins: x.joins.as_ref().map(|j| j.iter().map(SqJoin::from).collect()),
            len: Some(x.base.len),
            ext_side: x.base.ext_side.clone(),
            join_off: Some((x.join_off.a, x.join_off.b)),
        }
    }
}
/// The solver's rows for the walls `readWalls` gave.
pub fn rows_of(walls: &[ModelWall]) -> Vec<SqWall> {
    walls.iter().map(SqWall::from_model).collect()
}

/// A new pair of ends.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mv {
    pub a: V2,
    pub b: V2,
}
/// JS `Map` guid → { a, b }: insertion order kept, a second `set` keeps the first position.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    pub items: Vec<(String, Mv)>,
}
impl Plan {
    pub fn get(&self, g: &str) -> Option<&Mv> {
        self.items.iter().find(|(k, _)| k == g).map(|(_, v)| v)
    }
    pub fn set(&mut self, g: &str, v: Mv) {
        if let Some(i) = self.items.iter().position(|(k, _)| k == g) {
            if let Some(slot) = self.items.get_mut(i) {
                slot.1 = v;
            }
        } else {
            self.items.push((g.to_string(), v));
        }
    }
    pub fn len(&self) -> usize {
        self.items.len()
    }
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

fn along(w: &SqWall) -> V2 {
    let d = m::dist(w.a, w.b);
    let l = if d != 0.0 && !d.is_nan() { d } else { 1.0 };
    [(w.b[0] - w.a[0]) / l, (w.b[1] - w.a[1]) / l]
}
fn left_of(u: V2) -> V2 {
    [-u[1], u[0]]
}
fn plus(p: V2, v: V2, s: f64) -> V2 {
    [p[0] + v[0] * s, p[1] + v[1] * s]
}
fn short() -> crate::api::JsErr {
    key_err("model.err.short")
}
fn stored(walls: &[SqWall]) -> bool {
    walls.iter().any(|x| x.joins.is_some())
}
fn same_level(walls: &[SqWall], w: &SqWall) -> Vec<SqWall> {
    walls.iter().filter(|x| x.storey == w.storey).cloned().collect()
}
fn find<'a>(walls: &'a [SqWall], guid: &str) -> R<&'a SqWall> {
    walls.iter().find(|x| x.guid == guid).ok_or_else(|| key_err("model.err.nowall"))
}

/// `{ w, end }` of `joinedAt`
#[derive(Clone, Debug)]
struct Jn {
    w: SqWall,
    end: char,
}
fn end_pt(w: &SqWall, end: char) -> V2 {
    if end == 'a' { w.a } else { w.b }
}
/// The other walls with an end on this point.
fn joined_at(walls: &[SqWall], p: V2, not: &str) -> Vec<Jn> {
    let mut out = Vec::new();
    if stored(walls) {
        let Some(n) = walls.iter().find(|x| x.guid == not) else { return out };
        let end = if m::dist(n.a, p) <= NODE_TOL {
            'a'
        } else if m::dist(n.b, p) <= NODE_TOL {
            'b'
        } else {
            return out;
        };
        let pos = if end == 'a' { "start" } else { "end" };
        for r in n.joins.as_deref().unwrap_or(&[]) {
            if r.pos != pos || r.other_pos == "mid" {
                continue;
            }
            if let Some(o) = walls.iter().find(|x| x.guid == r.other) {
                out.push(Jn { w: o.clone(), end: if r.other_pos == "start" { 'a' } else { 'b' } });
            }
        }
        return out;
    }
    for x in walls {
        if x.guid == not {
            continue;
        }
        if m::dist(x.a, p) <= NODE_TOL {
            out.push(Jn { w: x.clone(), end: 'a' });
        } else if m::dist(x.b, p) <= NODE_TOL {
            out.push(Jn { w: x.clone(), end: 'b' });
        }
    }
    out
}
fn other_end(j: &Jn) -> V2 {
    if j.end == 'a' { j.w.b } else { j.w.a }
}
fn away_from(j: &Jn) -> V2 {
    let u = along(&j.w);
    if j.end == 'a' { u } else { [-u[0], -u[1]] }
}
/// The straight wall whose body this point lands on (a T), not at its ends.
fn host_of(walls: &[SqWall], p: V2, not: &str) -> Option<SqWall> {
    if stored(walls) {
        let n = walls.iter().find(|x| x.guid == not)?;
        let end = if m::dist(n.a, p) <= NODE_TOL {
            'a'
        } else if m::dist(n.b, p) <= NODE_TOL {
            'b'
        } else {
            return None;
        };
        let pos = if end == 'a' { "start" } else { "end" };
        let r = n.joins.as_deref().unwrap_or(&[]).iter().find(|j| j.pos == pos && j.other_pos == "mid")?;
        let h = walls.iter().find(|x| x.guid == r.other)?;
        return if h.bulge != 0.0 { None } else { Some(h.clone()) };
    }
    for x in walls {
        if x.guid == not || x.bulge != 0.0 {
            continue;
        }
        let u = along(x);
        let l = m::dist(x.a, x.b);
        let rel = [p[0] - x.a[0], p[1] - x.a[1]];
        let s = m::dot(rel, u);
        if s > NODE_TOL && s < l - NODE_TOL && m::cross(u, rel).abs() <= x.t / 2.0 + NODE_TOL {
            return Some(x.clone());
        }
    }
    None
}
struct Butt {
    x: SqWall,
    end: char,
    p: V2,
}
/// The walls with an end on this wall's side (a T).
fn butting_into(walls: &[SqWall], wall: &SqWall) -> Vec<Butt> {
    let mut out = Vec::new();
    if stored(walls) {
        for r in wall.joins.as_deref().unwrap_or(&[]) {
            if r.pos != "mid" || r.other_pos == "mid" {
                continue;
            }
            let Some(x) = walls.iter().find(|y| y.guid == r.other) else { continue };
            if x.bulge != 0.0 {
                continue;
            }
            let end = if r.other_pos == "start" { 'a' } else { 'b' };
            out.push(Butt { x: x.clone(), end, p: end_pt(x, end) });
        }
        return out;
    }
    let u = along(wall);
    let n = left_of(u);
    let l = m::dist(wall.a, wall.b);
    for x in walls {
        if x.guid == wall.guid || x.bulge != 0.0 {
            continue;
        }
        for end in ['a', 'b'] {
            let p = end_pt(x, end);
            let rel = [p[0] - wall.a[0], p[1] - wall.a[1]];
            let s = m::dot(rel, u);
            if s <= NODE_TOL || s >= l - NODE_TOL || m::dot(rel, n).abs() > wall.t / 2.0 + NODE_TOL {
                continue;
            }
            out.push(Butt { x: x.clone(), end, p });
        }
    }
    out
}
fn put(plan: &mut Plan, w: &SqWall, end: char, to: V2) {
    let mut cur = plan.get(&w.guid).copied().unwrap_or(Mv { a: w.a, b: w.b });
    if end == 'a' {
        cur.a = to;
    } else {
        cur.b = to;
    }
    plan.set(&w.guid, cur);
}
/// Refuse a move that would turn a wall back through its far end.
fn keeps_direction(from: V2, was: V2, to: V2) -> R<()> {
    if m::dot([was[0] - from[0], was[1] - from[1]], [to[0] - from[0], to[1] - from[1]]) <= 0.0 || m::dist(from, to) < NODE_TOL {
        return Err(short());
    }
    Ok(())
}
/// Move a corner: each wall on it follows; the wall itself is left to the caller.
fn carry(plan: &mut Plan, walls: &[SqWall], p: V2, to: V2, not: &str, check_all: bool) -> R<()> {
    for j in joined_at(walls, p, not) {
        if check_all {
            keeps_direction(other_end(&j), p, to)?;
        }
        put(plan, &j.w, j.end, to);
    }
    Ok(())
}

/// `squareMove(walls, guid, d, { prefer })`: the wall moves d mm along its left normal.
pub fn square_move(all: &[SqWall], guid: &str, d: f64, prefer: Option<&str>) -> R<Plan> {
    let wall = find(all, guid)?.clone();
    let walls = same_level(all, &wall);
    let mut plan = Plan::default();
    if wall.bulge != 0.0 || !d.is_finite() {
        return Ok(plan);
    }
    let u = along(&wall);
    let n = left_of(u);
    let par = parallel_tol();
    for end in ['a', 'b'] {
        let p = end_pt(&wall, end);
        let joined = joined_at(&walls, p, guid);
        let mut guide: Option<V2> = None;
        let mut best = par;
        for j in &joined {
            if j.w.bulge != 0.0 {
                continue;
            }
            let g = away_from(j);
            let c = m::cross(u, g).abs();
            if Some(j.w.guid.as_str()) == prefer && c >= par {
                guide = Some(g);
                break;
            }
            if c >= best {
                best = c;
                guide = Some(g);
            }
        }
        if guide.is_none()
            && joined.is_empty()
            && let Some(h) = host_of(&walls, p, guid)
            && m::cross(u, along(&h)).abs() >= par
        {
            guide = Some(along(&h));
        }
        let to = match guide {
            Some(g) => plus(p, g, d / m::dot(g, n)),
            None => plus(p, n, d),
        };
        carry(&mut plan, &walls, p, to, guid, guide.is_some())?;
        put(&mut plan, &wall, end, to);
    }
    for Butt { x, end, p } in butting_into(&walls, &wall) {
        let g = along(&x);
        let c = m::dot(g, n);
        if c.abs() < par {
            continue;
        }
        let to = plus(p, g, d / c);
        let far = if end == 'a' { x.b } else { x.a };
        keeps_direction(far, p, to)?;
        carry(&mut plan, &walls, p, to, &x.guid, true)?;
        put(&mut plan, &x, end, to);
    }
    let mine =
        plan.get(guid).copied().ok_or_else(|| crate::api::JsErr("TypeError: Cannot read properties of undefined (reading 'b')".into()))?;
    if m::dot([mine.b[0] - mine.a[0], mine.b[1] - mine.a[1]], u) < NODE_TOL {
        return Err(short());
    }
    Ok(plan)
}
/// `squareDistance(wall, v)`: a drag's vector as how far along the wall's left.
pub fn square_distance(wall: &SqWall, v: V2) -> f64 {
    m::dot(v, left_of(along(wall)))
}

/// Where the line through p along d meets the line through q along e (None when they are parallel).
fn meet_at(p: V2, d: V2, q: V2, e: V2) -> Option<V2> {
    let c = m::cross(d, e);
    if c.abs() < 1e-9 {
        return None;
    }
    let s = m::cross([q[0] - p[0], q[1] - p[1]], e) / c;
    Some(plus(p, d, s))
}

/// `moveJoined(walls, moves)`: the Move tool.
pub fn move_joined(all: &[SqWall], moves: &[(String, [f64; 2])]) -> R<Plan> {
    let mut plan = Plan::default();
    let s: Vec<(String, [f64; 2])> = moves.iter().filter(|(_, v)| v[0].abs() + v[1].abs() > 0.0).cloned().collect();
    if s.is_empty() {
        return Ok(plan);
    }
    let first = find(all, &s[0].0)?.clone();
    let level = same_level(all, &first);
    let keys: Vec<&str> = s.iter().map(|(g, _)| g.as_str()).collect();
    let in_s = |g: &str| keys.contains(&g);
    let vec_of = |g: &str| s.iter().find(|(k, _)| k == g).map(|(_, v)| *v);
    for g in &keys {
        find(&level, g)?;
    }
    let par = parallel_tol();
    for (g, v) in &s {
        let w = find(&level, g)?.clone();
        let u = along(&w);
        let moved = |p: V2| [p[0] + v[0], p[1] + v[1]];
        for end in ['a', 'b'] {
            let p = end_pt(&w, end);
            let np = moved(p);
            let all_j = joined_at(&level, p, g);
            let outside: Vec<&Jn> = all_j.iter().filter(|j| !in_s(&j.w.guid)).collect();
            let together = all_j.len() > outside.len();
            let mut to = np;
            let differs = |o: &str| {
                let vo = vec_of(o).unwrap_or([f64::NAN, f64::NAN]);
                (vo[0] - v[0]).abs() + (vo[1] - v[1]).abs() > 1e-9
            };
            let apart = if w.bulge != 0.0 {
                None
            } else {
                all_j.iter().find(|j| in_s(&j.w.guid) && j.w.bulge == 0.0 && differs(&j.w.guid) && m::cross(u, along(&j.w)).abs() >= par)
            };
            if let Some(ap) = apart {
                let vo = vec_of(&ap.w.guid).unwrap_or([0.0, 0.0]);
                to = meet_at(np, u, [p[0] + vo[0], p[1] + vo[1]], along(&ap.w)).unwrap_or(np);
            } else if w.bulge == 0.0 && !together {
                let mut cands: Vec<&&Jn> = outside.iter().filter(|j| j.w.bulge == 0.0 && m::cross(u, along(&j.w)).abs() >= par).collect();
                cands.sort_by(|x, y| {
                    let d = m::cross(u, along(&y.w)).abs() - m::cross(u, along(&x.w)).abs();
                    d.partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal)
                });
                if let Some(guide) = cands.first() {
                    to = meet_at(np, u, p, away_from(guide)).unwrap_or(np);
                } else if outside.is_empty()
                    && let Some(h) = host_of(&level, p, g)
                    && m::cross(u, along(&h)).abs() >= par
                {
                    if !in_s(&h.guid) {
                        to = meet_at(np, u, h.a, along(&h)).unwrap_or(np);
                    } else if differs(&h.guid) {
                        let vh = vec_of(&h.guid).unwrap_or([0.0, 0.0]);
                        to = meet_at(np, u, [h.a[0] + vh[0], h.a[1] + vh[1]], along(&h)).unwrap_or(np);
                    }
                }
            }
            for j in &outside {
                if j.w.bulge == 0.0 {
                    keeps_direction(other_end(j), p, to)?;
                }
                put(&mut plan, &j.w, j.end, to);
            }
            put(&mut plan, &w, end, to);
        }
        if w.bulge != 0.0 {
            continue;
        }
        for Butt { x, end, p } in butting_into(&level, &w) {
            if in_s(&x.guid) {
                continue;
            }
            let gx = along(&x);
            let to = meet_at(moved(w.a), u, p, gx);
            let Some(to) = to else { continue };
            if m::cross(u, gx).abs() < par {
                continue;
            }
            keeps_direction(if end == 'a' { x.b } else { x.a }, p, to)?;
            carry(&mut plan, &level, p, to, &x.guid, true)?;
            put(&mut plan, &x, end, to);
        }
    }
    for (g, mv) in &plan.items {
        let w = find(&level, g)?;
        let u = along(w);
        if w.bulge == 0.0 && m::dot([mv.b[0] - mv.a[0], mv.b[1] - mv.a[1]], u) < NODE_TOL {
            return Err(short());
        }
    }
    Ok(plan)
}

/// The walls connected to this one by shared ends or T joints, straight ones only.
fn connected(walls: &[SqWall], start: &SqWall) -> Vec<SqWall> {
    if stored(walls) {
        let mut seen: Vec<String> = vec![start.guid.clone()];
        let mut todo = vec![start.clone()];
        while let Some(w) = todo.pop() {
            for r in w.joins.as_deref().unwrap_or(&[]) {
                if let Some(x) = walls.iter().find(|y| y.guid == r.other)
                    && !seen.contains(&x.guid)
                    && x.bulge == 0.0
                    && r.kind != "X"
                {
                    seen.push(x.guid.clone());
                    todo.push(x.clone());
                }
            }
        }
        return walls.iter().filter(|x| seen.contains(&x.guid)).cloned().collect();
    }
    let touch = |x: &SqWall, y: &SqWall| {
        [x.a, x.b].iter().any(|p| {
            m::dist(*p, y.a) <= NODE_TOL || m::dist(*p, y.b) <= NODE_TOL || host_of(std::slice::from_ref(y), *p, &x.guid).is_some()
        })
    };
    let mut seen: Vec<String> = vec![start.guid.clone()];
    let mut todo = vec![start.clone()];
    while let Some(w) = todo.pop() {
        for x in walls {
            if !seen.contains(&x.guid) && x.bulge == 0.0 && (touch(&w, x) || touch(x, &w)) {
                seen.push(x.guid.clone());
                todo.push(x.clone());
            }
        }
    }
    walls.iter().filter(|x| seen.contains(&x.guid)).cloned().collect()
}
fn mod90(deg: f64) -> f64 {
    ((deg % 90.0) + 90.0) % 90.0
}
fn off90(x: f64, y: f64) -> f64 {
    let d = (mod90(x) - mod90(y)).abs();
    m::min(d, 90.0 - d)
}
fn dir_deg(w: &SqWall) -> f64 {
    m::atan2(w.b[1] - w.a[1], w.b[0] - w.a[0]) / D2R
}
/// The direction most of the wall length runs in (mod 90 degrees); a tie goes to the picked wall.
fn main_direction(list: &[SqWall], picked: &SqWall) -> f64 {
    let mut best: Option<(f64, f64)> = None;
    for c in list {
        let mut score = 0.0;
        for x in list {
            if off90(dir_deg(c), dir_deg(x)) <= 1.0 {
                score += m::dist(x.a, x.b);
            }
        }
        score += if c.guid == picked.guid { 1e-3 } else { 0.0 };
        if best.is_none_or(|b| score > b.0) {
            best = Some((score, dir_deg(c)));
        }
    }
    best.map_or(f64::NAN, |b| b.1)
}

/// `squareUp(walls, guid, { tol })`: every connected wall within `tol` of a right angle to the main direction turns to it.
pub fn square_up(all: &[SqWall], guid: &str, tol: f64) -> R<Plan> {
    let wall = find(all, guid)?.clone();
    let level = same_level(all, &wall);
    let mut plan = Plan::default();
    if wall.bulge != 0.0 {
        return Ok(plan);
    }
    let list = connected(&level, &wall);
    let main = main_direction(&list, &wall);
    let mut parent: Vec<usize> = (0..list.len()).collect();
    fn root(parent: &[usize], mut g: usize) -> usize {
        while parent.get(g).is_some_and(|p| *p != g) {
            g = parent.get(g).copied().unwrap_or(g);
        }
        g
    }
    let idx = |g: &str| list.iter().position(|x| x.guid == g);
    for (wi, w) in list.iter().enumerate() {
        for p in [w.a, w.b] {
            for j in joined_at(&list, p, &w.guid) {
                if m::cross(along(w), along(&j.w)).abs() < m::sin(0.5 * D2R)
                    && let Some(ji) = idx(&j.w.guid)
                {
                    let (rj, rw) = (root(&parent, ji), root(&parent, wi));
                    if let Some(slot) = parent.get_mut(rj) {
                        *slot = rw;
                    }
                }
            }
        }
    }
    let mut groups: Vec<(usize, Vec<usize>)> = Vec::new();
    for wi in 0..list.len() {
        let r = root(&parent, wi);
        if let Some(g) = groups.iter_mut().find(|g| g.0 == r) {
            g.1.push(wi);
        } else {
            groups.push((r, vec![wi]));
        }
    }
    let mut lines: Vec<Option<([f64; 2], [f64; 2])>> = vec![None; list.len()];
    let mut changes = false;
    for (_, g) in &groups {
        let (mut sx, mut sy, mut sl) = (0.0, 0.0, 0.0);
        for &wi in g {
            let Some(w) = list.get(wi) else { continue };
            let l = m::dist(w.a, w.b);
            sx += (w.a[0] + w.b[0]) / 2.0 * l;
            sy += (w.a[1] + w.b[1]) / 2.0 * l;
            sl += l;
        }
        let c = [sx / sl, sy / sl];
        let first = g.first().and_then(|i| list.get(*i)).ok_or_else(short)?;
        let u0 = along(first);
        let deg = m::atan2(u0[1], u0[0]) / D2R;
        let k = m::round((deg - main) / 90.0);
        let want = main + k * 90.0;
        let snap = (deg - want).abs() <= tol;
        let u = if snap { [m::cos(want * D2R), m::sin(want * D2R)] } else { u0 };
        if snap && (deg - want).abs() > 1e-4 {
            changes = true;
        }
        for &wi in g {
            if let (Some(w), Some(slot)) = (list.get(wi), lines.get_mut(wi)) {
                *slot = Some((if snap { c } else { w.a }, u));
            }
        }
    }
    if !changes {
        return Ok(plan);
    }
    let solve = |p: V2, ls: &[([f64; 2], [f64; 2])]| -> V2 {
        let eps = 1e-9;
        let (mut a, mut b, mut d, mut ex, mut ey) = (eps, 0.0, eps, eps * p[0], eps * p[1]);
        for (c, u) in ls {
            let n = left_of(*u);
            let s = m::dot(n, *c);
            a += n[0] * n[0];
            b += n[0] * n[1];
            d += n[1] * n[1];
            ex += n[0] * s;
            ey += n[1] * s;
        }
        let det = a * d - b * b;
        [(d * ex - b * ey) / det, (a * ey - b * ex) / det]
    };
    for (wi, w) in list.iter().enumerate() {
        for end in ['a', 'b'] {
            let p = end_pt(w, end);
            let mut ls: Vec<([f64; 2], [f64; 2])> = Vec::new();
            if let Some(Some(l)) = lines.get(wi) {
                ls.push(*l);
            }
            for j in joined_at(&list, p, &w.guid) {
                if let Some(Some(l)) = idx(&j.w.guid).and_then(|i| lines.get(i)) {
                    ls.push(*l);
                }
            }
            if ls.len() == 1
                && let Some(h) = host_of(&list, p, &w.guid)
                && let Some(Some((lc, lu))) = idx(&h.guid).and_then(|i| lines.get(i))
            {
                let off = m::cross(along(&h), [p[0] - h.a[0], p[1] - h.a[1]]);
                ls.push((plus(*lc, left_of(*lu), off), *lu));
            }
            put(&mut plan, w, end, solve(p, &ls));
        }
    }
    for w in &list {
        let mv = plan.get(&w.guid).ok_or_else(short)?;
        if m::dot([mv.b[0] - mv.a[0], mv.b[1] - mv.a[1]], along(w)) < NODE_TOL {
            return Err(short());
        }
    }
    for w in &list {
        for end in ['a', 'b'] {
            for j in joined_at(&level, end_pt(w, end), &w.guid) {
                if j.w.bulge != 0.0
                    && let Some(mv) = plan.get(&w.guid).copied()
                {
                    put(&mut plan, &j.w, j.end, end_pt(&SqWall { a: mv.a, b: mv.b, ..w.clone() }, end));
                }
            }
        }
    }
    Ok(plan)
}

/// `offSquare(walls, guid)`: how far a straight wall is off square (degrees, 0 to 45).
pub fn off_square(all: &[SqWall], guid: &str) -> R<f64> {
    let wall = find(all, guid)?;
    if wall.bulge != 0.0 {
        return Ok(0.0);
    }
    let u = along(wall);
    let lvl = same_level(all, wall);
    Ok(off90(m::atan2(u[1], u[0]) / D2R, main_direction(&connected(&lvl, wall), wall)))
}

/// `angleOf(walls, guid)`: the wall's angle `{ deg, to, end }`.
#[derive(Clone, Debug, PartialEq)]
pub struct Angle {
    pub deg: f64,
    pub to: Option<String>,
    pub end: char,
}
pub fn angle_of(all: &[SqWall], guid: &str) -> R<Angle> {
    let wall = find(all, guid)?.clone();
    let walls = same_level(all, &wall);
    let u = along(&wall);
    let par = parallel_tol();
    for (end, dir) in [('a', u), ('b', [-u[0], -u[1]])] {
        let j = joined_at(&walls, end_pt(&wall, end), guid).into_iter().find(|x| x.w.bulge == 0.0 && m::cross(u, along(&x.w)).abs() >= par);
        if let Some(j) = j {
            let g = away_from(&j);
            let deg = (m::dot(dir, g)).clamp(-1.0, 1.0);
            let deg = acos(deg) / D2R;
            return Ok(Angle { deg, to: Some(j.w.guid.clone()), end });
        }
    }
    let deg = m::atan2(u[1], u[0]) / D2R;
    Ok(Angle { deg: (deg + 360.0) % 360.0, to: None, end: 'a' })
}
fn acos(x: f64) -> f64 {
    x.acos()
}
/// `setAngle(walls, guid, deg)`: turn the wall to `deg`, about the corner it is read from.
pub fn set_angle(all: &[SqWall], guid: &str, deg: f64) -> R<Plan> {
    let wall = find(all, guid)?.clone();
    let walls = same_level(all, &wall);
    let mut plan = Plan::default();
    if wall.bulge != 0.0 || !deg.is_finite() {
        return Ok(plan);
    }
    let now = angle_of(&walls, guid)?;
    let pivot = end_pt(&wall, now.end);
    let far_end = if now.end == 'a' { 'b' } else { 'a' };
    let far = end_pt(&wall, far_end);
    let l = m::dist(pivot, far);
    let was = [(far[0] - pivot[0]) / l, (far[1] - pivot[1]) / l];
    let dir: V2;
    if let Some(to_guid) = &now.to {
        if !(deg > 0.0 && deg < 180.0) {
            return Err(key_err("model.err.angle"));
        }
        let j = joined_at(&walls, pivot, guid)
            .into_iter()
            .find(|x| &x.w.guid == to_guid)
            .ok_or_else(|| crate::api::JsErr("TypeError: Cannot read properties of undefined".into()))?;
        let g = away_from(&j);
        let sign = if m::cross(g, was) < 0.0 { -1.0 } else { 1.0 };
        let r = sign * deg * D2R;
        dir = [g[0] * m::cos(r) - g[1] * m::sin(r), g[0] * m::sin(r) + g[1] * m::cos(r)];
    } else {
        let r = (if now.end == 'a' { deg } else { deg + 180.0 }) * D2R;
        dir = [m::cos(r), m::sin(r)];
    }
    let mut to = plus(pivot, dir, l);
    let mut gs: Vec<Jn> = joined_at(&walls, far, guid).into_iter().filter(|x| x.w.bulge == 0.0).collect();
    gs.sort_by(|p, q| {
        let d = m::cross(dir, along(&q.w)).abs() - m::cross(dir, along(&p.w)).abs();
        d.partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal)
    });
    if let Some(guide) = gs.first()
        && m::cross(dir, along(&guide.w)).abs() >= parallel_tol()
    {
        let g = along(&guide.w);
        let s = m::cross([far[0] - pivot[0], far[1] - pivot[1]], g) / m::cross(dir, g);
        if s > NODE_TOL && s < 20.0 * l {
            to = plus(pivot, dir, s);
        }
    }
    carry(&mut plan, &walls, far, to, guid, true)?;
    put(&mut plan, &wall, now.end, pivot);
    put(&mut plan, &wall, far_end, to);
    for Butt { x, end, p } in butting_into(&walls, &wall) {
        let g = along(&x);
        let c = m::cross(dir, g);
        if c.abs() < parallel_tol() {
            continue;
        }
        put(&mut plan, &x, end, plus(p, g, m::cross([pivot[0] - p[0], pivot[1] - p[1]], dir) / -c));
    }
    Ok(plan)
}

/// The side of the wall its outside is on: +1 left, -1 right.
fn out_side(w: &SqWall) -> f64 {
    if w.ext_side == "right" { -1.0 } else { 1.0 }
}
fn face_stop(walls: &[SqWall], wall: &SqWall, end: char, from: &str) -> f64 {
    let u = along(wall);
    let l = m::dist(wall.a, wall.b);
    let base = if end == 'a' { 0.0 } else { l };
    let par = parallel_tol();
    let mut js: Vec<Jn> = joined_at(walls, end_pt(wall, end), &wall.guid)
        .into_iter()
        .filter(|j| j.w.bulge == 0.0 && m::cross(u, along(&j.w)).abs() >= par)
        .collect();
    if js.is_empty() {
        return base;
    }
    js.sort_by(|p, q| {
        let d = m::cross(u, along(&q.w)).abs() - m::cross(u, along(&p.w)).abs();
        d.partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal)
    });
    let j = &js[0];
    let g = along(&j.w);
    let mm = left_of(g);
    let n = left_of(u);
    let off = (if from == "outside" { 1.0 } else { -1.0 }) * out_side(wall) * wall.t / 2.0;
    let stops: Vec<f64> = [1.0, -1.0]
        .iter()
        .map(|s| {
            let q = plus(j.w.a, mm, s * j.w.t / 2.0);
            let start = plus(wall.a, n, off);
            m::cross([q[0] - start[0], q[1] - start[1]], g) / m::cross(u, g)
        })
        .collect();
    let grow = (end == 'b') == (from == "outside");
    if grow { m::max_of(stops) } else { m::min_of(stops) }
}
/// `lengthFrom(walls, wall, from)`: this wall's length from its centre line or a face.
pub fn length_from(all: &[SqWall], wall: &SqWall, from: &str) -> f64 {
    if from == "center" || wall.bulge != 0.0 {
        return wall.len.unwrap_or_else(|| m::dist(wall.a, wall.b));
    }
    let walls = same_level(all, wall);
    face_stop(&walls, wall, 'b', from) - face_stop(&walls, wall, 'a', from)
}
/// `setLength(walls, guid, mm, from)`
pub fn set_length(all: &[SqWall], guid: &str, mm: f64, from: &str) -> R<Plan> {
    let wall = find(all, guid)?.clone();
    let walls = same_level(all, &wall);
    let mut plan = Plan::default();
    if wall.bulge != 0.0 || !(mm > 0.0) {
        return Ok(plan);
    }
    let u = along(&wall);
    let delta = mm - length_from(&walls, &wall, from);
    let par = parallel_tol();
    let mut js: Vec<Jn> =
        joined_at(&walls, wall.b, guid).into_iter().filter(|x| x.w.bulge == 0.0 && m::cross(u, along(&x.w)).abs() >= par).collect();
    js.sort_by(|p, q| {
        let d = m::cross(u, along(&q.w)).abs() - m::cross(u, along(&p.w)).abs();
        d.partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal)
    });
    if let Some(j) = js.first() {
        return square_move(&walls, &j.w.guid, delta * m::dot(u, left_of(along(&j.w))), Some(guid));
    }
    let to = plus(wall.b, u, delta);
    keeps_direction(wall.a, wall.b, to)?;
    carry(&mut plan, &walls, wall.b, to, guid, false)?;
    put(&mut plan, &wall, 'b', to);
    Ok(plan)
}
fn flip_pos(p: &str) -> String {
    match p {
        "start" => "end".into(),
        "end" => "start".into(),
        o => o.into(),
    }
}
/// The same wall drawn the other way (its ends, its joins' positions and its outside side swapped).
fn reversed(walls: &[SqWall], guid: &str) -> Vec<SqWall> {
    walls
        .iter()
        .map(|x| {
            if x.guid == guid {
                SqWall {
                    a: x.b,
                    b: x.a,
                    ext_side: if x.ext_side == "right" { "left".into() } else { "right".into() },
                    joins: x.joins.as_ref().map(|js| js.iter().map(|j| SqJoin { pos: flip_pos(&j.pos), ..j.clone() }).collect()),
                    join_off: x.join_off.map(|(a, b)| (b, a)),
                    ..x.clone()
                }
            } else if let Some(js) = &x.joins {
                SqWall {
                    joins: Some(
                        js.iter()
                            .map(|j| if j.other == guid { SqJoin { other_pos: flip_pos(&j.other_pos), ..j.clone() } } else { j.clone() })
                            .collect(),
                    ),
                    ..x.clone()
                }
            } else {
                x.clone()
            }
        })
        .collect()
}
fn unreverse(mut plan: Plan, guid: &str) -> Plan {
    if let Some(mv) = plan.get(guid).copied() {
        plan.set(guid, Mv { a: mv.b, b: mv.a });
    }
    plan
}
fn applied(walls: &[SqWall], plan: &Plan) -> Vec<SqWall> {
    walls
        .iter()
        .map(|x| match plan.get(&x.guid) {
            Some(mv) => SqWall { a: mv.a, b: mv.b, len: if x.bulge != 0.0 { x.len } else { Some(m::dist(mv.a, mv.b)) }, ..x.clone() },
            None => x.clone(),
        })
        .collect()
}
/// `setLengthGrow(walls, guid, mm, from, fixed)`: the Length with a fixed side (start | end | centre).
pub fn set_length_grow(all: &[SqWall], guid: &str, mm: f64, from: &str, fixed: &str) -> R<Plan> {
    if fixed == "end" {
        return Ok(unreverse(set_length(&reversed(all, guid), guid, mm, from)?, guid));
    }
    if fixed != "centre" {
        return set_length(all, guid, mm, from);
    }
    let wall = find(all, guid)?.clone();
    let now = length_from(all, &wall, from);
    let mut first = set_length(all, guid, now + (mm - now) / 2.0, from)?;
    let walls1 = applied(all, &first);
    let second = unreverse(set_length(&reversed(&walls1, guid), guid, mm, from)?, guid);
    for (g, mv) in second.items {
        first.set(&g, mv);
    }
    Ok(first)
}
/// `fixedPoint(wall, fixed)`
pub fn fixed_point(wall: &SqWall, fixed: &str) -> V2 {
    match fixed {
        "end" => wall.b,
        "centre" => [(wall.a[0] + wall.b[0]) / 2.0, (wall.a[1] + wall.b[1]) / 2.0],
        _ => wall.a,
    }
}
/// `oppositeWall(walls, wall)`: the parallel wall across the room.
pub fn opposite_wall(all: &[SqWall], wall: &SqWall) -> Option<SqWall> {
    if wall.bulge != 0.0 {
        return None;
    }
    let walls = same_level(all, wall);
    let u = along(wall);
    let n = left_of(u);
    let l = m::dist(wall.a, wall.b);
    let par = parallel_tol();
    let is_par = |x: &SqWall| x.bulge == 0.0 && x.guid != wall.guid && m::cross(u, along(x)).abs() < m::sin(D2R);
    let gap = |x: &SqWall| m::dot([x.a[0] - wall.a[0], x.a[1] - wall.a[1]], n);
    let mut seen: Vec<SqWall> = Vec::new();
    for end in ['a', 'b'] {
        for j in joined_at(&walls, end_pt(wall, end), &wall.guid) {
            if j.w.bulge != 0.0 || m::cross(u, along(&j.w)).abs() < par {
                continue;
            }
            for k in joined_at(&walls, other_end(&j), &j.w.guid) {
                if is_par(&k.w) && gap(&k.w).abs() > NODE_TOL {
                    seen.push(k.w.clone());
                }
            }
        }
    }
    if seen.is_empty() {
        let overlaps = |x: &SqWall| {
            let s = [m::dot([x.a[0] - wall.a[0], x.a[1] - wall.a[1]], u), m::dot([x.b[0] - wall.a[0], x.b[1] - wall.a[1]], u)];
            m::max_of(s) > 0.0 && m::min_of(s) < l
        };
        let inward = -out_side(wall);
        for x in &walls {
            if is_par(x) && overlaps(x) && gap(x) * inward > NODE_TOL {
                seen.push(x.clone());
            }
        }
    }
    seen.sort_by(|p, q| {
        let d = gap(p).abs() - gap(q).abs();
        d.partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal)
    });
    seen.into_iter().next()
}
/// `roomSize(...)`: `{ value, opposite, sign }`
#[derive(Clone, Debug, PartialEq)]
pub struct RoomSize {
    pub value: f64,
    pub opposite: String,
    pub sign: f64,
}
pub fn room_size(all: &[SqWall], wall: &SqWall, from: &str) -> Option<RoomSize> {
    let o = opposite_wall(all, wall)?;
    let g = m::dot([o.a[0] - wall.a[0], o.a[1] - wall.a[1]], left_of(along(wall)));
    let half = (wall.t + o.t) / 2.0;
    let d = g.abs();
    Some(RoomSize {
        value: if from == "inside" {
            d - half
        } else if from == "outside" {
            d + half
        } else {
            d
        },
        opposite: o.guid,
        sign: if g < 0.0 { -1.0 } else { 1.0 },
    })
}
/// `setRoomSize(walls, guid, mm, from)`
pub fn set_room_size(all: &[SqWall], guid: &str, mm: f64, from: &str) -> R<Plan> {
    let wall = find(all, guid)?.clone();
    let Some(r) = room_size(all, &wall, from) else { return Ok(Plan::default()) };
    if !(mm > 0.0) {
        return Ok(Plan::default());
    }
    square_move(all, guid, -r.sign * (mm - r.value), None)
}
/// `moveOutward(walls, guid, mm)`: typed, the wall moves this far outward.
pub fn move_outward(all: &[SqWall], guid: &str, mm: f64) -> R<Plan> {
    let w = find(all, guid)?;
    square_move(all, guid, out_side(w) * mm, None)
}
/// `squareSnap(walls, wall, fixed, p, { maxDeg, round })`: a grip's end near square to a joined wall goes square to it.
pub fn square_snap(walls: &[SqWall], wall: &SqWall, fixed: V2, p: V2, max_deg: f64, round: f64) -> Option<V2> {
    let lvl = same_level(walls, wall);
    let j = joined_at(&lvl, fixed, &wall.guid).into_iter().find(|x| x.w.bulge == 0.0);
    let len = m::dist(fixed, p);
    let j = j?;
    if len < 1.0 {
        return None;
    }
    let v = [(p[0] - fixed[0]) / len, (p[1] - fixed[1]) / len];
    let g = along(&j.w);
    for d in [g, left_of(g), [-g[0], -g[1]], [g[1], -g[0]]] {
        if m::dot(v, d) < m::cos(max_deg * D2R) {
            continue;
        }
        let mut l = len * m::dot(v, d);
        if round > 0.0 {
            l = m::max(round, m::round(l / round) * round);
        }
        return Some(plus(fixed, d, l));
    }
    None
}
