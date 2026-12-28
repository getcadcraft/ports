//! nurbs/moves.js — cc-nurbs: control point moves kept on their surface (MW.1749). Ported from
//! `modelcraft-v0.17.0/app/nurbs/moves.js` (shipped unchanged by ModelCraft and PartCraft). `item.moves` = the control net before
//! the first kept move (`base`) and the moves made on it in order (`list`); the surface is always the base with the moves made
//! again, so a distance can be changed or one move taken out. `clean`, `replay`, `holds`, `tidy`, `record`, `set_distance`,
//! `remove` and `bake`. The move itself is `nurbs_tools::moved_net`.

use serde_json::{Value, json};

use crate::js;
use crate::nurbs_doc::{Doc, Geom, Item};
use crate::nurbs_json::{fin, int};
use crate::nurbs_surface::{self as s, Surface};
use crate::nurbs_tools::moved_net;
use crate::nurbs_trim::Fail;

type P3 = [f64; 3];

/// The most moves a surface keeps.
pub const MAX_MOVES: usize = 200;
const DIRS: [&str; 6] = ["u", "v", "n", "x", "y", "z"];

/// A control net with its weights.
#[derive(Clone, Debug, PartialEq)]
pub struct Net {
    pub cvs: Vec<Vec<P3>>,
    pub w: Option<Vec<Vec<f64>>>,
}

/// One kept move.
#[derive(Clone, Debug, PartialEq)]
pub struct Move {
    pub id: String,
    pub poles: Vec<[usize; 2]>,
    pub dir: String,
    pub distance: f64,
}

/// `item.moves`.
#[derive(Clone, Debug, PartialEq)]
pub struct Moves {
    pub base: Net,
    pub list: Vec<Move>,
}

/// A mark that is never used twice (`newId`): time, a counter and a random part, in base 36.
pub fn new_id() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static DRAWN: AtomicU64 = AtomicU64::new(0);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
    let n = DRAWN.fetch_add(1, Ordering::Relaxed);
    let mut x = now ^ n.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (now << 17);
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    let pad = |s: String, w: usize| format!("{:0>w$}", s, w = w);
    format!("m{}{}{}", js::radix36(now), pad(js::radix36(n % 1296), 2), pad(js::radix36(x % 1_679_616), 4))
}

fn is_id(s: &str) -> bool {
    (1..=40).contains(&s.chars().count()) && s.chars().all(|c| c.is_ascii_alphanumeric())
}
fn is_point(p: &Value) -> Option<P3> {
    let a = p.as_array()?;
    if a.len() != 3 {
        return None;
    }
    Some([fin(&a[0])?, fin(&a[1])?, fin(&a[2])?])
}
fn is_weight(v: &Value) -> Option<f64> {
    v.as_f64().filter(|x| x.is_finite() && *x > 0.0)
}
fn grid<T>(g: &Value, nu: usize, nv: usize, ok: impl Fn(&Value) -> Option<T>) -> Option<Vec<Vec<T>>> {
    let a = g.as_array()?;
    if a.len() != nu {
        return None;
    }
    let mut out = Vec::new();
    for row in a {
        let r = row.as_array()?;
        if r.len() != nv {
            return None;
        }
        out.push(r.iter().map(&ok).collect::<Option<Vec<T>>>()?);
    }
    Some(out)
}
fn is_pole(p: &Value, nu: usize, nv: usize) -> Option<[usize; 2]> {
    let a = p.as_array()?;
    let (i, j) = (int(a.first()?)?, int(a.get(1)?)?);
    if i >= 0 && j >= 0 && (i as usize) < nu && (j as usize) < nv { Some([i as usize, j as usize]) } else { None }
}

/// `clean(x, s)`: an untrusted record for surface `s` as a clean copy, or `None` when any part of it is not right.
pub fn clean(x: &Value, sf: &Surface) -> Option<Moves> {
    if !x.is_object() || !x["base"].is_object() {
        return None;
    }
    let list = x["list"].as_array()?;
    if list.is_empty() || list.len() > MAX_MOVES {
        return None;
    }
    let nu = sf.cvs.len();
    let nv = sf.cvs[0].len();
    let cvs = grid(&x["base"]["cvs"], nu, nv, is_point)?;
    let w = if x["base"]["w"].is_null() { None } else { Some(grid(&x["base"]["w"], nu, nv, is_weight)?) };
    let mut seen: Vec<String> = Vec::new();
    let mut out = Vec::new();
    for m in list {
        let id = m["id"].as_str().filter(|i| is_id(i))?;
        let dir = m["dir"].as_str().filter(|d| DIRS.contains(d))?;
        if seen.iter().any(|s| s == id) {
            return None;
        }
        let distance = fin(&m["distance"])?;
        if distance.abs() > 1e6 {
            return None;
        }
        let poles = m["poles"].as_array()?;
        if poles.is_empty() || poles.len() > nu * nv {
            return None;
        }
        let poles: Vec<[usize; 2]> = poles.iter().map(|p| is_pole(p, nu, nv)).collect::<Option<Vec<_>>>()?;
        seen.push(id.to_string());
        out.push(Move { id: id.to_string(), poles, dir: dir.to_string(), distance });
    }
    Some(Moves { base: Net { cvs, w }, list: out })
}

/// The record as JSON.
pub fn moves_json(m: &Moves) -> Value {
    json!({
        "base": { "cvs": m.base.cvs.iter().map(|r| Value::Array(r.iter().map(|p| json!([p[0], p[1], p[2]])).collect())).collect::<Vec<_>>(), "w": m.base.w },
        "list": m.list.iter().map(|k| json!({ "id": k.id, "poles": k.poles.iter().map(|p| json!([p[0], p[1]])).collect::<Vec<_>>(), "dir": k.dir, "distance": k.distance })).collect::<Vec<_>>(),
    })
}

fn copy_net(sf: &Surface) -> Net {
    Net { cvs: sf.cvs.clone(), w: sf.w.clone() }
}

/// `replay(item, movedNet, list)`: the base net of `item` with the moves of `list` made in order, and the ids of the moves
/// that have no direction now.
pub fn replay(it: &Item, list: &[Move]) -> (Surface, Vec<String>) {
    let (Some(sf), Some(mo)) = (it.surface(), &it.moves) else {
        return (Surface { deg_u: 1, deg_v: 1, knots_u: vec![], knots_v: vec![], cvs: vec![], w: None }, Vec::new());
    };
    let mut cur = Surface { cvs: mo.base.cvs.clone(), w: mo.base.w.clone(), ..sf.clone() };
    let mut failed = Vec::new();
    for m in list {
        let poles: Vec<[f64; 2]> = m.poles.iter().map(|p| [p[0] as f64, p[1] as f64]).collect();
        match moved_net(&cur, &poles, &m.dir, m.distance) {
            Ok(r) => cur = r.surface,
            Err(_) => failed.push(m.id.clone()),
        }
    }
    (cur, failed)
}

fn weight(w: &Option<Vec<Vec<f64>>>, i: usize, j: usize) -> f64 {
    w.as_ref().map(|w| w[i][j]).unwrap_or(1.0)
}

/// `holds(item)`: does the list still give the surface it is kept on?
pub fn holds(it: &Item) -> bool {
    let (Some(a), Some(mo)) = (it.surface(), &it.moves) else { return false };
    let b = &mo.base;
    if b.cvs.len() != a.cvs.len() || b.cvs[0].len() != a.cvs[0].len() {
        return false;
    }
    for (i, r) in a.cvs.iter().enumerate() {
        for j in 0..r.len() {
            if weight(&b.w, i, j) != weight(&a.w, i, j) {
                return false;
            }
        }
    }
    let (r, failed) = replay(it, &mo.list);
    if !failed.is_empty() {
        return false;
    }
    let tol = 1e-9 * js::max(1.0, s::size(a));
    r.cvs.iter().enumerate().all(|(i, row)| {
        row.iter().enumerate().all(|(j, p)| js::hypot3(p[0] - a.cvs[i][j][0], p[1] - a.cvs[i][j][1], p[2] - a.cvs[i][j][2]) <= tol)
    })
}

fn without(it: &Item) -> Item {
    Item { moves: None, checked: false, ..it.clone() }
}

/// `tidy(doc)`: drop every list that is no longer true of its surface (the shape was changed another way, the surface became a face
/// of a solid, or two surfaces carry the same list) → the document and the names of the surfaces that were baked.
pub fn tidy(doc: &Doc) -> (Doc, Vec<String>) {
    if !doc.items.iter().any(|i| i.moves.is_some()) {
        return (doc.clone(), Vec::new());
    }
    let faces: Vec<&String> = doc.solids.iter().flatten().flat_map(|b| b.faces.iter()).collect();
    let mut ids: Vec<String> = Vec::new();
    let mut baked = Vec::new();
    let items: Vec<Item> = doc
        .items
        .iter()
        .map(|it| {
            let Some(mo) = &it.moves else { return it.clone() };
            let copy = mo.list.iter().any(|m| ids.contains(&m.id));
            let good = !copy && !faces.contains(&&it.id) && (it.checked || holds(it));
            if !good {
                baked.push(if it.name.is_empty() { it.id.clone() } else { it.name.clone() });
                return without(it);
            }
            for m in &mo.list {
                ids.push(m.id.clone());
            }
            Item { checked: true, ..it.clone() }
        })
        .collect();
    if baked.is_empty() { (doc.clone(), baked) } else { (Doc { items, ..doc.clone() }, baked) }
}

fn put(doc: &Doc, id: &str, next: Item) -> Doc {
    Doc { items: doc.items.iter().map(|i| if i.id == id { next.clone() } else { i.clone() }).collect(), ..doc.clone() }
}

fn shaped(it: &Item, list: Vec<Move>) -> (Item, Vec<String>) {
    let (surface, failed) = replay(it, &list);
    let base = it.moves.as_ref().map(|m| m.base.clone()).unwrap_or_else(|| copy_net(&surface));
    let next = Item { geom: Geom::Surface(surface), moves: Some(Moves { base, list }), checked: failed.is_empty(), ..it.clone() };
    (next, failed)
}

/// `record(doc, id, before, { poles, dir, distance })`: after a move of surface `id` was made, `before` is its item from before the
/// move and `doc` the set with the moved surface. The list from before (when it was true) gets the move at its end; past
/// `MAX_MOVES` the oldest is baked into the base. `move_id` is the mark of the new move (`new_id()`).
pub fn record(doc: &Doc, id: &str, before: &Item, poles: &[[usize; 2]], dir: &str, distance: f64, move_id: &str) -> Doc {
    let Some(it) = doc.items.iter().find(|i| i.id == id) else { return doc.clone() };
    let had = before.moves.is_some() && (before.checked || holds(before));
    let Some(bsf) = before.surface() else { return doc.clone() };
    let mut base = if had { before.moves.as_ref().map(|m| m.base.clone()).unwrap_or_else(|| copy_net(bsf)) } else { copy_net(bsf) };
    let mut picked: Vec<[usize; 2]> = Vec::new();
    for p in poles {
        if !picked.contains(p) {
            picked.push(*p);
        }
    }
    let mut list: Vec<Move> = if had { before.moves.as_ref().map(|m| m.list.clone()).unwrap_or_default() } else { Vec::new() };
    list.push(Move { id: move_id.to_string(), poles: picked, dir: dir.to_string(), distance });
    if list.len() > MAX_MOVES {
        let first = list.remove(0);
        let cur = Surface { cvs: base.cvs.clone(), w: base.w.clone(), ..bsf.clone() };
        let fp: Vec<[f64; 2]> = first.poles.iter().map(|p| [p[0] as f64, p[1] as f64]).collect();
        if let Ok(r) = moved_net(&cur, &fp, &first.dir, first.distance) {
            base = copy_net(&r.surface);
        }
    }
    let next = Item { moves: Some(Moves { base, list }), checked: true, ..it.clone() };
    put(doc, id, next)
}

/// What a kept-move command answers: the document (changed or with the list baked in because it was stale) or an error key.
#[derive(Clone, Debug)]
pub enum Kept {
    Done { doc: Doc, stale: bool },
    Error { key: &'static str, vars: Vec<(&'static str, String)> },
}

#[allow(clippy::large_enum_variant)]
enum Found {
    Item(Item),
    Stale(Doc),
    Error(Kept),
}

fn kept_item(doc: &Doc, id: &str, move_id: &str) -> Found {
    let it = doc.items.iter().find(|i| i.id == id);
    match it {
        Some(it) if it.moves.as_ref().is_some_and(|m| m.list.iter().any(|x| x.id == move_id)) => {
            if !it.checked && !holds(it) {
                return Found::Stale(bake(doc, id));
            }
            Found::Item(it.clone())
        }
        _ => Found::Error(Kept::Error { key: "nurbs.err.no_item", vars: vec![("id", id.to_string())] }),
    }
}

/// `setDistance(doc, id, moveId, distance)`: set the distance of kept move `moveId` and shape the surface again.
pub fn set_distance(doc: &Doc, id: &str, move_id: &str, distance: f64) -> Kept {
    if !distance.is_finite() || distance.abs() > 1e6 {
        return Kept::Error { key: "nurbs.err.pole_value", vars: vec![] };
    }
    match kept_item(doc, id, move_id) {
        Found::Error(e) => e,
        Found::Stale(d) => Kept::Done { doc: d, stale: true },
        Found::Item(it) => {
            let list: Vec<Move> = it
                .moves
                .as_ref()
                .map(|m| m.list.iter().map(|k| if k.id == move_id { Move { distance, ..k.clone() } } else { k.clone() }).collect())
                .unwrap_or_default();
            let (next, failed) = shaped(&it, list);
            if !failed.is_empty() {
                return Kept::Error { key: "nurbs.err.kept_direction", vars: vec![] };
            }
            Kept::Done { doc: put(doc, id, next), stale: false }
        }
    }
}

/// `remove(doc, id, moveId)`: take one kept move out and shape the surface again; the last one gone, the surface is the base.
pub fn remove(doc: &Doc, id: &str, move_id: &str) -> Kept {
    match kept_item(doc, id, move_id) {
        Found::Error(e) => e,
        Found::Stale(d) => Kept::Done { doc: d, stale: true },
        Found::Item(it) => {
            let list: Vec<Move> =
                it.moves.as_ref().map(|m| m.list.iter().filter(|k| k.id != move_id).cloned().collect()).unwrap_or_default();
            let empty = list.is_empty();
            let (next, failed) = shaped(&it, list);
            if !failed.is_empty() {
                return Kept::Error { key: "nurbs.err.kept_direction", vars: vec![] };
            }
            Kept::Done { doc: put(doc, id, if empty { without(&next) } else { next }), stale: false }
        }
    }
}

/// `bake(doc, id)`: keep the shape and forget the moves.
pub fn bake(doc: &Doc, id: &str) -> Doc {
    match doc.items.iter().find(|i| i.id == id) {
        Some(it) if it.moves.is_some() => put(doc, id, without(it)),
        _ => doc.clone(),
    }
}

/// A move failure from `moved_net` as its code.
pub fn failed_code(e: &Fail) -> &'static str {
    e.code
}
