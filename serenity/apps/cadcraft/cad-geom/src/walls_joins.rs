//! walls-joins.js and walls/joins.js (0.17.0): CadCraft plan walls keep their joins. The rules are walls/joins.js (the join
//! record: which records the walls' geometry and per-end switches ask for); walls-joins.js turns CadCraft's wall models (world
//! coordinates in drawing units, the wall's own id `g`, its records `jn`) into the rules' rows (plan millimetres) and back, and
//! keeps the records of a drawing up to date as walls are drawn, changed, copied and deleted.
//!
//! Walls are in a list in the order the drawing holds them (the JavaScript's Map); every function that changes the walls says
//! which ids it changed. A new wall's id is made by `guid`, a function giving a fresh id (the JavaScript draws random ones).
//! Not here: `solveChanges`, which solves a person's changes with walls/square.js (`moveJoined`, `setLengthGrow`) and
//! walls/reline.js (`relineJoined`); those have no CadCraft Rust (BimCraft's own copy cannot be used from CadCraft's crates).
#![allow(clippy::arithmetic_side_effects, clippy::indexing_slicing)]

use crate::units::mm_per_drawing_unit;
use cc_cad::js;
use serde_json::Value;
use std::collections::{HashMap, HashSet};

/// The tolerance of a join, plan millimetres.
pub const JOIN_TOL: f64 = 1.0;

/// `unitsToMm(doc)`: millimetres per drawing unit (`lunits` and `units` of the drawing's settings; 1 when they say none).
pub fn units_to_mm(lunits: Option<f64>, units: Option<&str>) -> f64 {
    match mm_per_drawing_unit(lunits.unwrap_or(2.0), units.unwrap_or("")) {
        Some(v) if v != 0.0 && !v.is_nan() => v,
        _ => 1.0,
    }
}

const ALPHA: &[u8; 36] = b"0123456789abcdefghijklmnopqrstuvwxyz";
/// `newGuid()` from twelve random bytes: "w" and twelve letters or digits.
pub fn new_guid(bytes: &[u8; 12]) -> String {
    let mut s = String::from("w");
    for b in bytes {
        s.push(ALPHA[usize::from(*b) % 36] as char);
    }
    s
}

/// A point of a wall model.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pt {
    pub x: f64,
    pub y: f64,
}

/// One join record of a wall (`jn`): `o` the other wall's id, `me` and `ot` where on each wall (start | end | mid), `k` the kind
/// (L | T | X), and for a corner the join style `st` and which way round it is (`th`: 0 or 1).
#[derive(Clone, Debug, PartialEq)]
pub struct Rec {
    pub o: String,
    pub me: String,
    pub ot: String,
    pub k: String,
    pub st: Option<String>,
    pub th: Option<f64>,
}

/// A wall model: plan walls as CadCraft draws them.
#[derive(Clone, Debug, PartialEq)]
pub struct Wall {
    pub id: f64,
    pub g: Option<String>,
    pub a: Pt,
    pub b: Pt,
    pub t: f64,
    /// the ends that do not join: contains `a` and/or `b`
    pub jo: String,
    pub jn: Vec<Rec>,
    /// the hold records (`h`); only their `to.wall` is read here
    pub h: Option<Vec<Value>>,
}

impl Wall {
    fn guid(&self) -> &str {
        self.g.as_deref().unwrap_or("")
    }
    fn has_guid(&self) -> bool {
        self.g.as_deref().is_some_and(|g| !g.is_empty())
    }
}

/// A row of walls/joins.js: plan millimetres.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub guid: String,
    pub a: [f64; 2],
    pub b: [f64; 2],
    pub t: f64,
    pub bulge: f64,
    pub join_off: [bool; 2],
}

/// `rowOf(w, k)`: a wall model as the rules' row: plan millimetres, `joinOff` from the wall's `jo`.
pub fn row_of(w: &Wall, k: f64) -> Row {
    Row {
        guid: w.g.clone().unwrap_or_default(),
        a: [w.a.x * k, w.a.y * k],
        b: [w.b.x * k, w.b.y * k],
        t: w.t * k,
        bulge: 0.0,
        join_off: [w.jo.contains('a'), w.jo.contains('b')],
    }
}

/// One side of a join: which wall and where on it.
#[derive(Clone, Debug, PartialEq)]
pub struct End {
    pub guid: String,
    pub pos: String,
}

/// A join record of walls/joins.js: the pair is written in guid order, so one join has one key.
#[derive(Clone, Debug, PartialEq)]
pub struct Join {
    pub key: String,
    pub a: End,
    pub b: End,
    pub kind: String,
}

fn dist(p: [f64; 2], q: [f64; 2]) -> f64 {
    js::hypot(p[0] - q[0], p[1] - q[1])
}
fn cross(p: [f64; 2], q: [f64; 2]) -> f64 {
    p[0] * q[1] - p[1] * q[0]
}
fn dot(p: [f64; 2], q: [f64; 2]) -> f64 {
    p[0] * q[0] + p[1] * q[1]
}
/// `posOf(end)`
pub fn pos_of(end: usize) -> &'static str {
    if end == 0 { "start" } else { "end" }
}
/// `kindOf(p, q)`: L (end + end), T (end + mid), X (mid + mid).
pub fn kind_of(p: &str, q: &str) -> &'static str {
    if p == "mid" && q == "mid" {
        "X"
    } else if p == "mid" || q == "mid" {
        "T"
    } else {
        "L"
    }
}
/// `joinKey(a, b)`
pub fn join_key(a: &End, b: &End) -> String {
    let x = format!("{}:{}", a.guid, a.pos);
    let y = format!("{}:{}", b.guid, b.pos);
    if x.encode_utf16().lt(y.encode_utf16()) { format!("{x}|{y}") } else { format!("{y}|{x}") }
}
fn record(a: End, b: End) -> Join {
    let x = format!("{}:{}", a.guid, a.pos);
    let y = format!("{}:{}", b.guid, b.pos);
    let (a, b) = if x.encode_utf16().le(y.encode_utf16()) { (a, b) } else { (b, a) };
    Join { key: join_key(&a, &b), kind: kind_of(&a.pos, &b.pos).to_string(), a, b }
}

/// `deriveJoins(walls, { tol })`: the records the walls' geometry and their per-end switches ask for.
pub fn derive_joins(walls: &[Row], tol: f64) -> Vec<Join> {
    let mut out: Vec<Join> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut add = |a: End, b: End| {
        let r = record(a, b);
        if seen.insert(r.key.clone()) {
            out.push(r);
        }
    };
    let ends = |w: &Row, e: usize| if e == 0 { w.a } else { w.b };
    let straight = |w: &Row| w.bulge == 0.0 || w.bulge.is_nan();
    let end = |w: &Row, e: usize| End { guid: w.guid.clone(), pos: pos_of(e).to_string() };
    let mid = |w: &Row| End { guid: w.guid.clone(), pos: "mid".to_string() };
    for i in 0..walls.len() {
        let w1 = &walls[i];
        for w2 in &walls[i + 1..] {
            // L: end + end
            for e1 in 0..2 {
                for e2 in 0..2 {
                    if w1.join_off[e1] || w2.join_off[e2] {
                        continue;
                    }
                    if dist(ends(w1, e1), ends(w2, e2)) <= tol {
                        add(end(w1, e1), end(w2, e2));
                    }
                }
            }
            // T: an end on the side of a straight wall
            for (x, h) in [(w1, w2), (w2, w1)] {
                if !straight(h) {
                    continue;
                }
                let l = dist(h.a, h.b);
                if l.is_nan() || l <= 0.0 {
                    continue;
                }
                let u = [(h.b[0] - h.a[0]) / l, (h.b[1] - h.a[1]) / l];
                for e in 0..2 {
                    if x.join_off[e] {
                        continue;
                    }
                    let p = ends(x, e);
                    let rel = [p[0] - h.a[0], p[1] - h.a[1]];
                    let s = dot(rel, u);
                    let th = if h.t == 0.0 || h.t.is_nan() { 0.0 } else { h.t };
                    if s > tol && s < l - tol && cross(u, rel).abs() <= th / 2.0 + tol {
                        add(end(x, e), mid(h));
                    }
                }
            }
            // X: two straight walls crossing, neither at the other's end
            if straight(w1) && straight(w2) {
                let (l1, l2) = (dist(w1.a, w1.b), dist(w2.a, w2.b));
                if !(l1 > 0.0 && l2 > 0.0) {
                    continue;
                }
                let u1 = [(w1.b[0] - w1.a[0]) / l1, (w1.b[1] - w1.a[1]) / l1];
                let u2 = [(w2.b[0] - w2.a[0]) / l2, (w2.b[1] - w2.a[1]) / l2];
                let c = cross(u1, u2);
                if c.abs() < 1e-6 {
                    continue;
                }
                let d = [w2.a[0] - w1.a[0], w2.a[1] - w1.a[1]];
                let (s, t) = (cross(d, u2) / c, cross(d, u1) / c);
                if s > tol && s < l1 - tol && t > tol && t < l2 - tol {
                    add(mid(w1), mid(w2));
                }
            }
        }
    }
    out
}

/// `reconcile(derived, stored)`: what to add to and remove from the stored records to get the derived ones.
pub fn reconcile(derived: &[Join], stored: &[Join]) -> (Vec<Join>, Vec<Join>) {
    let want: HashSet<&str> = derived.iter().map(|r| r.key.as_str()).collect();
    let have: HashSet<&str> = stored.iter().map(|r| r.key.as_str()).collect();
    (
        derived.iter().filter(|r| !have.contains(r.key.as_str())).cloned().collect(),
        stored.iter().filter(|r| !want.contains(r.key.as_str())).cloned().collect(),
    )
}

/// One entry of `joinsIndex(records)`: the wall's side first.
#[derive(Clone, Debug, PartialEq)]
pub struct Indexed {
    pub other: String,
    pub pos: String,
    pub other_pos: String,
    pub kind: String,
    pub key: String,
}

/// `joinsIndex(records)`: guid → the joins that name it (in the order met).
pub fn joins_index(records: &[Join]) -> Vec<(String, Vec<Indexed>)> {
    let mut idx: Vec<(String, Vec<Indexed>)> = Vec::new();
    let mut put = |g: &str, r: Indexed| match idx.iter_mut().find(|(k, _)| k == g) {
        Some((_, l)) => l.push(r),
        None => idx.push((g.to_string(), vec![r])),
    };
    for r in records {
        put(
            &r.a.guid,
            Indexed { other: r.b.guid.clone(), pos: r.a.pos.clone(), other_pos: r.b.pos.clone(), kind: r.kind.clone(), key: r.key.clone() },
        );
        put(
            &r.b.guid,
            Indexed { other: r.a.guid.clone(), pos: r.b.pos.clone(), other_pos: r.a.pos.clone(), kind: r.kind.clone(), key: r.key.clone() },
        );
    }
    idx
}

/// A box of a wall, drawing units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WallBox {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}
/// `wallBox(w)` (plan2d/walls.js `boxOf`).
pub fn wall_box(w: &Wall) -> WallBox {
    WallBox {
        x0: js::min(w.a.x, w.b.x) - w.t,
        y0: js::min(w.a.y, w.b.y) - w.t,
        x1: js::max(w.a.x, w.b.x) + w.t,
        y1: js::max(w.a.y, w.b.y) + w.t,
    }
}
/// `boxesTouch(p, q)`
pub fn boxes_touch(p: &WallBox, q: &WallBox) -> bool {
    p.x0 <= q.x1 && q.x0 <= p.x1 && p.y0 <= q.y1 && q.y0 <= p.y1
}

fn rec_key(w: &Wall, r: &Rec) -> String {
    join_key(&End { guid: w.guid().to_string(), pos: r.me.clone() }, &End { guid: r.o.clone(), pos: r.ot.clone() })
}
fn add_rec(w: &mut Wall, me: &str, o: &str, ot: &str) {
    if !w.jn.iter().any(|r| r.o == o && r.me == me && r.ot == ot) {
        w.jn.push(Rec { o: o.to_string(), me: me.to_string(), ot: ot.to_string(), k: kind_of(me, ot).to_string(), st: None, th: None });
    }
}
fn pair_joins(w1: &Wall, w2: &Wall, k: f64) -> Vec<Join> {
    derive_joins(&[row_of(w1, k), row_of(w2, k)], JOIN_TOL)
}
/// guid → index in the list (the last wall of a guid wins, as a Map built from the list does).
fn by_guid(cur: &[Wall]) -> HashMap<String, usize> {
    let mut m = HashMap::new();
    for (i, w) in cur.iter().enumerate() {
        if let Some(g) = &w.g {
            m.insert(g.clone(), i);
        }
    }
    m
}
fn apply_record(cur: &mut [Wall], by_g: &HashMap<String, usize>, r: &Join) {
    let (Some(&ia), Some(&ib)) = (by_g.get(&r.a.guid), by_g.get(&r.b.guid)) else { return };
    let (ga, gb) = (cur[ia].guid().to_string(), cur[ib].guid().to_string());
    add_rec(&mut cur[ia], &r.a.pos, &gb, &r.b.pos);
    add_rec(&mut cur[ib], &r.b.pos, &ga, &r.a.pos);
}
fn touch(t: &mut Vec<f64>, id: f64) {
    if !t.iter().any(|x| *x == id || (x.is_nan() && id.is_nan())) {
        t.push(id);
    }
}
fn fresh(used: &mut HashSet<String>, guid: &mut dyn FnMut() -> String) -> String {
    let mut g = guid();
    while used.contains(&g) {
        g = guid();
    }
    used.insert(g.clone());
    g
}

/// `adoptJoins(cur, pre, k, floorOf)`: an older drawing (walls with no id): ids for all, then the joins found ONCE by position,
/// with the same rules as a new wall's. `pre` = the walls as they stood before the change in hand (by id). → the ids changed.
pub fn adopt_joins(
    cur: &mut [Wall],
    pre: &HashMap<u64, Wall>,
    k: f64,
    floor_of: &dyn Fn(f64) -> String,
    guid: &mut dyn FnMut() -> String,
) -> Vec<f64> {
    let mut touched: Vec<f64> = Vec::new();
    let legacy: Vec<usize> = cur.iter().enumerate().filter(|(_, w)| !w.has_guid()).map(|(i, _)| i).collect();
    if legacy.is_empty() {
        return touched;
    }
    let mut used: HashSet<String> = cur.iter().filter(|w| w.has_guid()).map(|w| w.guid().to_string()).collect();
    for &i in &legacy {
        let g = fresh(&mut used, guid);
        cur[i].g = Some(g);
        cur[i].jn = Vec::new();
        touch(&mut touched, cur[i].id);
    }
    let by_g = by_guid(cur);
    let was = |cur: &[Wall], i: usize| pre.get(&cur[i].id.to_bits()).cloned().unwrap_or_else(|| cur[i].clone());
    for &wi in &legacy {
        for oi in 0..cur.len() {
            if oi == wi || !cur[oi].has_guid() || floor_of(cur[oi].id) != floor_of(cur[wi].id) {
                continue;
            }
            if legacy.contains(&oi) && cur[oi].id < cur[wi].id {
                continue;
            }
            let (mut p, mut q) = (was(cur, wi), was(cur, oi));
            if !boxes_touch(&wall_box(&p), &wall_box(&q)) {
                continue;
            }
            p.g = cur[wi].g.clone();
            q.g = cur[oi].g.clone();
            for r in pair_joins(&p, &q, k) {
                apply_record(cur, &by_g, &r);
                touch(&mut touched, cur[wi].id);
                touch(&mut touched, cur[oi].id);
            }
        }
    }
    touched
}

/// `dedupeGuids(cur, isNew)`: walls that share an id with another (a Copy carries the data): the later one gets its own id and
/// no records. → the ids changed.
pub fn dedupe_guids(cur: &mut [Wall], is_new: &dyn Fn(f64) -> bool, guid: &mut dyn FnMut() -> String) -> Vec<f64> {
    let mut touched = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut list: Vec<usize> = cur.iter().enumerate().filter(|(_, w)| w.has_guid()).map(|(i, _)| i).collect();
    list.sort_by(|&p, &q| {
        let (a, b) = (usize::from(is_new(cur[p].id)), usize::from(is_new(cur[q].id)));
        a.cmp(&b).then(cur[p].id.total_cmp(&cur[q].id))
    });
    for i in list {
        let g = cur[i].guid().to_string();
        if seen.insert(g) {
            continue;
        }
        let mut n = guid();
        while seen.contains(&n) {
            n = guid();
        }
        cur[i].g = Some(n.clone());
        cur[i].jn = Vec::new();
        cur[i].h = Some(Vec::new());
        touch(&mut touched, cur[i].id);
        seen.insert(n);
    }
    touched
}

/// `giveGuids(cur)`: a wall with no id yet (drawn now) gets one. → the ids changed.
pub fn give_guids(cur: &mut [Wall], guid: &mut dyn FnMut() -> String) -> Vec<f64> {
    let mut touched = Vec::new();
    let mut used: HashSet<String> = cur.iter().filter(|w| w.has_guid()).map(|w| w.guid().to_string()).collect();
    for w in cur.iter_mut() {
        if !w.has_guid() {
            w.g = Some(fresh(&mut used, guid));
            w.jn = Vec::new();
            touch(&mut touched, w.id);
        }
    }
    touched
}

/// `pruneJoins(cur)`: drop records that name a wall that is gone. → the ids changed.
pub fn prune_joins(cur: &mut [Wall]) -> Vec<f64> {
    let have: HashSet<String> = cur.iter().filter_map(|w| w.g.clone()).collect();
    let mut touched = Vec::new();
    for w in cur.iter_mut() {
        if w.jn.is_empty() {
            continue;
        }
        let keep: Vec<Rec> = w.jn.iter().filter(|r| have.contains(&r.o)).cloned().collect();
        if keep.len() != w.jn.len() {
            w.jn = keep;
            touch(&mut touched, w.id);
        }
        if let Some(h) = &w.h {
            let no_h: Vec<Value> = h
                .iter()
                .filter(|h| {
                    let wall = h.get("to").and_then(|t| t.get("wall"));
                    !(js::truthy(wall) && !have.contains(&js::to_js_string(wall.unwrap_or(&Value::Null))))
                })
                .cloned()
                .collect();
            if no_h.len() != h.len() {
                w.h = Some(no_h);
                touch(&mut touched, w.id);
            }
        }
    }
    touched
}

/// `refreshJoins(cur, subjects, floorOf, k)`: the walls in `subjects` (ids) changed or are new: their records are made again
/// against the walls near them on the same floor. A record that no longer holds is removed from both walls; one that now holds
/// is added to both. → the ids changed.
pub fn refresh_joins(cur: &mut [Wall], subjects: &[f64], floor_of: &dyn Fn(f64) -> String, k: f64) -> Vec<f64> {
    let mut touched = Vec::new();
    let by_g = by_guid(cur);
    for &id in subjects {
        let Some(wi) = cur.iter().position(|w| w.id == id) else { continue };
        if !cur[wi].has_guid() {
            continue;
        }
        let mut want: HashSet<String> = HashSet::new();
        for oi in 0..cur.len() {
            if oi == wi
                || !cur[oi].has_guid()
                || floor_of(cur[oi].id) != floor_of(cur[wi].id)
                || !boxes_touch(&wall_box(&cur[wi]), &wall_box(&cur[oi]))
            {
                continue;
            }
            for r in pair_joins(&cur[wi], &cur[oi], k) {
                want.insert(r.key);
            }
        }
        let snapshot: Vec<Rec> = cur[wi].jn.clone();
        let mut gone: Vec<bool> = vec![false; snapshot.len()];
        for (n, r) in snapshot.iter().enumerate() {
            let Some(&oi) = by_g.get(&r.o) else { continue };
            if floor_of(cur[oi].id) != floor_of(cur[wi].id) {
                continue;
            }
            if want.contains(&rec_key(&cur[wi], r)) {
                continue;
            }
            gone[n] = true;
            let kept: Vec<Rec> = snapshot.iter().enumerate().filter(|(i, _)| !gone[*i]).map(|(_, x)| x.clone()).collect();
            cur[wi].jn = kept;
            touch(&mut touched, cur[wi].id);
            let wg = cur[wi].guid().to_string();
            let mirrored: Vec<Rec> = cur[oi].jn.iter().filter(|x| !(x.o == wg && x.me == r.ot && x.ot == r.me)).cloned().collect();
            if mirrored.len() != cur[oi].jn.len() {
                cur[oi].jn = mirrored;
                touch(&mut touched, cur[oi].id);
            }
        }
        for oi in 0..cur.len() {
            if oi == wi
                || !cur[oi].has_guid()
                || floor_of(cur[oi].id) != floor_of(cur[wi].id)
                || !boxes_touch(&wall_box(&cur[wi]), &wall_box(&cur[oi]))
            {
                continue;
            }
            for r in pair_joins(&cur[wi], &cur[oi], k) {
                let before = cur[wi].jn.len() + cur[oi].jn.len();
                apply_record(cur, &by_g, &r);
                if cur[wi].jn.len() + cur[oi].jn.len() != before {
                    touch(&mut touched, cur[wi].id);
                    touch(&mut touched, cur[oi].id);
                }
            }
        }
    }
    touched
}

/// `mirrorStyles(cur, drivers)`: the join style (0.9 WT.5): a corner's style is on both walls' records. The walls in `drivers`
/// (the ones the person changed) say what it is; the partner's record is made to mirror it (`st` the same, `th` the other way
/// round). → the ids changed.
pub fn mirror_styles(cur: &mut [Wall], drivers: &[f64]) -> Vec<f64> {
    let mut touched = Vec::new();
    let by_g = by_guid(cur);
    for &id in drivers {
        let Some(wi) = cur.iter().position(|w| w.id == id) else { continue };
        if !cur[wi].has_guid() {
            continue;
        }
        let wg = cur[wi].guid().to_string();
        for r in cur[wi].jn.clone() {
            if r.k != "L" {
                continue;
            }
            let Some(&oi) = by_g.get(&r.o) else { continue };
            let Some(i) = cur[oi].jn.iter().position(|x| x.o == wg && x.me == r.ot && x.ot == r.me) else { continue };
            if drivers.contains(&cur[oi].id) && cur[oi].id < cur[wi].id {
                continue; // both changed in one step: the first one says
            }
            let m = cur[oi].jn[i].clone();
            let st = r.st.clone().unwrap_or_default();
            let th: Option<f64> =
                if st.is_empty() { None } else { Some(if r.th.is_some_and(|t| t != 0.0 && !t.is_nan()) { 0.0 } else { 1.0 }) };
            let m_st = m.st.clone().unwrap_or_default();
            let m_th = if m.th.is_some_and(|t| t != 0.0 && !t.is_nan()) { 1.0 } else { 0.0 };
            if m_st == st && (st.is_empty() || Some(m_th) == th) {
                continue;
            }
            let next = Rec { o: m.o, me: m.me, ot: m.ot, k: m.k, st: if st.is_empty() { None } else { Some(st) }, th };
            cur[oi].jn[i] = next;
            touch(&mut touched, cur[oi].id);
        }
    }
    touched
}

/// `joinedPredicate(cur)(idA, idB)`: are these two walls joined by a stored record?
pub fn joined(cur: &[Wall], id_a: f64, id_b: f64) -> bool {
    let a = cur.iter().find(|w| w.id == id_a);
    let b = cur.iter().find(|w| w.id == id_b);
    match (a, b) {
        (Some(a), Some(b)) => a.has_guid() && b.has_guid() && a.jn.iter().any(|r| Some(&r.o) == b.g.as_ref()),
        _ => false,
    }
}

/// `joinedOf(cur, w)`: the walls (indexes) a wall's records name.
pub fn joined_of(cur: &[Wall], w: &Wall) -> Vec<usize> {
    let m = by_guid(cur);
    w.jn.iter().filter_map(|r| m.get(&r.o).copied()).collect()
}

/// One join of a row for the square solver.
#[derive(Clone, Debug, PartialEq)]
pub struct JoinRef {
    pub other: String,
    pub pos: String,
    pub other_pos: String,
    pub kind: String,
    pub key: String,
}
/// A row of lib/walls/square.js: plan millimetres, the stored records as `joins`.
#[derive(Clone, Debug, PartialEq)]
pub struct SquareRow {
    pub guid: String,
    pub id: f64,
    pub a: [f64; 2],
    pub b: [f64; 2],
    pub t: f64,
    pub storey: Option<String>,
    pub joins: Vec<JoinRef>,
}

/// `squareRows(cur, floorId, floor, k, pre)`: the rows lib/walls/square.js wants for one floor (`floor` None: all floors);
/// `pre` = the walls before the change, by id.
pub fn square_rows(
    cur: &[Wall],
    floor_id: &dyn Fn(f64) -> Option<String>,
    floor: Option<&str>,
    k: f64,
    pre: &HashMap<u64, Wall>,
) -> Vec<SquareRow> {
    cur.iter()
        .filter(|w| w.has_guid() && (floor.is_none() || floor_id(w.id).as_deref() == floor))
        .map(|x| {
            let w = pre.get(&x.id.to_bits()).unwrap_or(x);
            SquareRow {
                guid: x.guid().to_string(),
                id: x.id,
                a: [w.a.x * k, w.a.y * k],
                b: [w.b.x * k, w.b.y * k],
                t: x.t * k,
                storey: floor_id(x.id),
                joins: x
                    .jn
                    .iter()
                    .map(|r| JoinRef {
                        other: r.o.clone(),
                        pos: r.me.clone(),
                        other_pos: r.ot.clone(),
                        kind: r.k.clone(),
                        key: rec_key(x, r),
                    })
                    .collect(),
            }
        })
        .collect()
}

/// A person's change to a wall: its ends before and after.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Change {
    pub a0: Pt,
    pub b0: Pt,
    pub a1: Pt,
    pub b1: Pt,
}
/// How a change reads.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ChangeKind {
    None,
    /// both ends by one vector
    Move {
        dx: f64,
        dy: f64,
    },
    /// one end along the wall; `fixed_start`: the start stays
    Length {
        fixed_start: bool,
    },
    Other,
}
fn near2(p: Pt, q: Pt, e: f64) -> bool {
    js::hypot(p.x - q.x, p.y - q.y) <= e
}
/// `kindOfChange(c)`: how a user's change to a wall reads: a move (both ends by one vector), a length (one end along the wall),
/// else other.
pub fn kind_of_change(c: &Change) -> ChangeKind {
    let (da, db) = (Pt { x: c.a1.x - c.a0.x, y: c.a1.y - c.a0.y }, Pt { x: c.b1.x - c.b0.x, y: c.b1.y - c.b0.y });
    let tol = 1e-7 * js::max(1.0, js::hypot(c.b0.x - c.a0.x, c.b0.y - c.a0.y));
    if js::hypot(da.x - db.x, da.y - db.y) <= tol {
        return if js::hypot(da.x, da.y) > tol { ChangeKind::Move { dx: da.x, dy: da.y } } else { ChangeKind::None };
    }
    let l0 = js::hypot(c.b0.x - c.a0.x, c.b0.y - c.a0.y);
    let l = if l0 == 0.0 || l0.is_nan() { 1.0 } else { l0 };
    let u = Pt { x: (c.b0.x - c.a0.x) / l, y: (c.b0.y - c.a0.y) / l };
    let along = |p: Pt| (-p.x * u.y + p.y * u.x).abs() <= tol;
    if near2(c.a0, c.a1, tol) && along(Pt { x: c.b1.x - c.b0.x, y: c.b1.y - c.b0.y }) {
        return ChangeKind::Length { fixed_start: true };
    }
    if near2(c.b0, c.b1, tol) && along(Pt { x: c.a1.x - c.a0.x, y: c.a1.y - c.a0.y }) {
        return ChangeKind::Length { fixed_start: false };
    }
    ChangeKind::Other
}
