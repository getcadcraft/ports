//! room-plan.js (BimCraft 0.17.0): a one-floor plan inside a rectangle, from a list of rooms with sizes. Pure: no model. Lengths in metres,
//! areas in square metres. No randomness: the same input gives the same plan.
//!
//! The list is cut into a slicing tree (every cut runs right across the part it divides), so the rooms tile the outline with no gap. Every cut's
//! position follows from the areas; which rooms sit together and which way each cut runs is then searched (swaps, turns, regroupings) for
//! near-square rooms, typed proportions, a door into every room and an entrance on an outer wall. The search is the JavaScript's, step for step,
//! in the same floating-point arithmetic, so it ends on the same plan.
//!
//! The tree is an arena (`Tree`): a leaf is a room number, a node `{ v, a, b }` (`v`: the cut runs along y, a left of b; else a below b).
//! Differences from the JavaScript: `\p{L}` in the entrance words is Rust's `is_alphabetic`; a numeric string in `wall`/`door` is read as the number
//! (the JavaScript would hand the string back in the result).

use serde_json::{Map, Value as J, json};

use crate::js;
use crate::jsv::{self, jnum, jstr, sval};

pub const TOLERANCE_AREA: f64 = 0.05;
pub const TOLERANCE_PROPORTION: f64 = 0.10;
pub const TOLERANCE_SIDE: f64 = 2.5;
/// A typed outline more than this times the needed one is refused.
pub const OUTLINE_BIG: f64 = 1.15;
pub const LIMIT_ROOMS: usize = 60;
pub const LIMIT_AREA: f64 = 10000.0;
pub const LIMIT_SIDE: f64 = 200.0;
/// A door stands this far from the corner of its stretch.
pub const DOOR_CORNER: f64 = 0.1;
const DOOR_SPARE: f64 = 0.2;
const ENTRANCE_NAMES: [&str; 4] = ["hall", "entry", "lobby", "corridor"];
const ASPECT_AUTO: f64 = 1.5;

/// The JavaScript's `refuse(key, fill)`: an error the page translates.
#[derive(Clone, Debug, PartialEq)]
pub struct Refuse {
    pub key: String,
    pub fill: Option<J>,
}
fn refuse(key: &str, fill: Option<J>) -> Refuse {
    Refuse { key: key.to_string(), fill }
}
type R<T> = Result<T, Refuse>;

fn fin(v: f64) -> bool {
    v.is_finite() && v > 0.0
}
fn round2(v: f64) -> f64 {
    js::round(v * 100.0) / 100.0
}

/// One room of the list, as single rooms.
#[derive(Clone, Debug, PartialEq)]
pub struct Room {
    pub name: String,
    pub area: f64,
    pub width: f64,
    pub depth: f64,
}

fn js_ws(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}'
    )
}

fn collapse(s: &str) -> String {
    // .replace(/\s+/g, ' ').trim()
    let mut out = String::new();
    let mut run = false;
    for c in s.chars() {
        if js_ws(c) {
            run = true;
        } else {
            if run {
                out.push(' ');
                run = false;
            }
            out.push(c);
        }
    }
    if run {
        out.push(' ');
    }
    js::trim(&out).to_string()
}

fn given(v: Option<&J>) -> bool {
    !matches!(v, None | Some(J::Null)) && v != Some(&J::String(String::new()))
}

/// `expandRooms(list)`: the rows of the list as single rooms: count makes "Bedroom 1", "Bedroom 2"…
pub fn expand_rooms(list: Option<&J>) -> R<Vec<Room>> {
    let mut out: Vec<Room> = Vec::new();
    let empty: Vec<J> = Vec::new();
    let rows: &[J] = match list {
        Some(J::Array(a)) => a,
        Some(J::String(s)) if !s.is_empty() => return Err(refuse("roomplan.err.name", None)),
        Some(v) if jsv::truthy(Some(v)) && !matches!(v, J::String(_)) => return Err(refuse("(list || []) is not iterable", None)),
        _ => &empty,
    };
    for r in rows {
        let name = js::slice16(
            &collapse(&match jsv::get(r, "name") {
                None | Some(J::Null) => String::new(),
                Some(v) => sval(Some(v)),
            }),
            80,
        );
        if name.is_empty() {
            return Err(refuse("roomplan.err.name", None));
        }
        let c = jsv::get(r, "count");
        let count = if !given(c) { 1.0 } else { jsv::num(c) };
        if count.fract() != 0.0 || !count.is_finite() || count < 1.0 || count > LIMIT_ROOMS as f64 {
            return Err(refuse("roomplan.err.count", Some(json!({ "name": name, "max": LIMIT_ROOMS }))));
        }
        let (w, d) = (jsv::get(r, "width"), jsv::get(r, "depth"));
        let area;
        let (mut width, mut depth) = (0.0, 0.0);
        if given(w) || given(d) {
            width = jsv::num(w);
            depth = jsv::num(d);
            if !fin(width) || !fin(depth) || width < 0.5 || depth < 0.5 || width > LIMIT_SIDE || depth > LIMIT_SIDE {
                return Err(refuse("roomplan.err.sides", Some(json!({ "name": name }))));
            }
            area = width * depth;
        } else {
            area = jsv::num(jsv::get(r, "area"));
        }
        if !fin(area) || area < 0.5 || area > LIMIT_AREA {
            return Err(refuse("roomplan.err.area", Some(json!({ "name": name }))));
        }
        let n = count as usize;
        for i in 1..=n {
            out.push(Room { name: if n > 1 { format!("{name} {i}") } else { name.clone() }, area, width, depth });
        }
        if out.len() > LIMIT_ROOMS {
            return Err(refuse("roomplan.err.many", Some(json!({ "max": LIMIT_ROOMS }))));
        }
    }
    if out.is_empty() {
        return Err(refuse("roomplan.err.none", None));
    }
    Ok(out)
}

fn lc(s: &str) -> String {
    js::trim(&js::lower(s)).to_string()
}
/// `lc(s).replace(/\s+\d+$/, '')`
fn bare(s: &str) -> String {
    let l = lc(s);
    let digits = l.chars().rev().take_while(char::is_ascii_digit).count();
    if digits == 0 {
        return l;
    }
    let cut = l.len() - digits;
    let head = &l[..cut];
    let ws = head.chars().rev().take_while(|c| js_ws(*c)).count();
    if ws == 0 {
        return l;
    }
    head[..head.len() - head.chars().rev().take(ws).map(char::len_utf8).sum::<usize>()].to_string()
}

/// `entranceIndex(rooms, named)`: the room the entrance is in: the named one, a hall-like one, else the largest.
pub fn entrance_index(rooms: &[Room], named: Option<&J>) -> R<usize> {
    let named_text = match named {
        None | Some(J::Null) => None,
        Some(v) if jsv::truthy(Some(v)) => Some(sval(Some(v))),
        _ => None,
    };
    if let Some(n) = named_text.filter(|n| !lc(n).is_empty()) {
        let want = lc(&n);
        let i = rooms.iter().position(|r| lc(&r.name) == want);
        let j = i.or_else(|| rooms.iter().position(|r| bare(&r.name) == want));
        return j.ok_or_else(|| refuse("roomplan.err.entrance", Some(json!({ "name": js::slice16(&n, 80) }))));
    }
    for word in ENTRANCE_NAMES {
        let hit = rooms.iter().position(|r| bare(&r.name) == word || lc(&r.name).split(|c: char| !c.is_alphabetic()).any(|t| t == word));
        if let Some(i) = hit {
            return Ok(i);
        }
    }
    let mut best = 0;
    for (i, r) in rooms.iter().enumerate() {
        if r.area > rooms[best].area {
            best = i;
        }
    }
    Ok(best)
}

/// A child of a node: a room number or another node.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Child {
    Leaf(usize),
    Node(usize),
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Inner {
    pub v: bool,
    pub a: Child,
    pub b: Child,
}
/// The slicing tree.
#[derive(Clone, Debug, PartialEq)]
pub struct Tree {
    pub nodes: Vec<Inner>,
    pub root: Child,
}

impl Tree {
    /// From the JavaScript's shape: a number, or `{ v, a, b }`.
    pub fn from_json(j: &J) -> Option<Tree> {
        fn add(t: &mut Tree, j: &J) -> Option<Child> {
            if let Some(n) = j.as_u64() {
                return Some(Child::Leaf(n as usize));
            }
            let v = j.get("v")?.as_bool()?;
            let idx = t.nodes.len();
            t.nodes.push(Inner { v, a: Child::Leaf(0), b: Child::Leaf(0) });
            let a = add(t, j.get("a")?)?;
            let b = add(t, j.get("b")?)?;
            t.nodes[idx].a = a;
            t.nodes[idx].b = b;
            Some(Child::Node(idx))
        }
        let mut t = Tree { nodes: Vec::new(), root: Child::Leaf(0) };
        t.root = add(&mut t, j)?;
        Some(t)
    }
    pub fn to_json(&self) -> J {
        fn go(t: &Tree, c: Child) -> J {
            match c {
                Child::Leaf(n) => json!(n),
                Child::Node(i) => {
                    let n = t.nodes[i];
                    json!({ "v": n.v, "a": go(t, n.a), "b": go(t, n.b) })
                }
            }
        }
        go(self, self.root)
    }
    /// `copyTree(n)`: a tree of its own (the nodes in the order a walk meets them).
    pub fn copy(&self) -> Tree {
        fn go(src: &Tree, c: Child, out: &mut Tree) -> Child {
            match c {
                Child::Leaf(n) => Child::Leaf(n),
                Child::Node(i) => {
                    let n = src.nodes[i];
                    let idx = out.nodes.len();
                    out.nodes.push(n);
                    let a = go(src, n.a, out);
                    let b = go(src, n.b, out);
                    out.nodes[idx].a = a;
                    out.nodes[idx].b = b;
                    Child::Node(idx)
                }
            }
        }
        let mut t = Tree { nodes: Vec::new(), root: Child::Leaf(0) };
        t.root = go(self, self.root, &mut t);
        t
    }
    /// `innerNodes(n)`: the nodes, each before its two sides.
    pub fn inner_nodes(&self) -> Vec<usize> {
        fn go(t: &Tree, c: Child, out: &mut Vec<usize>) {
            if let Child::Node(i) = c {
                out.push(i);
                go(t, t.nodes[i].a, out);
                go(t, t.nodes[i].b, out);
            }
        }
        let mut out = Vec::new();
        go(self, self.root, &mut out);
        out
    }
    /// `leafSlots(n)`: the places a leaf hangs: `(node, side)` with side 0 = a, 1 = b.
    pub fn leaf_slots(&self) -> Vec<(usize, usize)> {
        fn go(t: &Tree, c: Child, out: &mut Vec<(usize, usize)>) {
            if let Child::Node(i) = c {
                for k in 0..2 {
                    let ch = t.child(i, k);
                    if matches!(ch, Child::Leaf(_)) {
                        out.push((i, k));
                    } else {
                        go(t, ch, out);
                    }
                }
            }
        }
        let mut out = Vec::new();
        go(self, self.root, &mut out);
        out
    }
    fn child(&self, i: usize, k: usize) -> Child {
        if k == 0 { self.nodes[i].a } else { self.nodes[i].b }
    }
    fn set_child(&mut self, i: usize, k: usize, c: Child) {
        if k == 0 {
            self.nodes[i].a = c;
        } else {
            self.nodes[i].b = c;
        }
    }
}

/// A cut line: `v` true = the cut runs along y at x = `at`, from `s0` to `s1`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cut {
    pub v: bool,
    pub at: f64,
    pub s0: f64,
    pub s1: f64,
}

fn sum_demand(t: &Tree, c: Child, demand: &[f64]) -> f64 {
    match c {
        Child::Leaf(n) => demand.get(n).copied().unwrap_or(f64::NAN),
        Child::Node(i) => sum_demand(t, t.nodes[i].a, demand) + sum_demand(t, t.nodes[i].b, demand),
    }
}

/// `cut(tree, demand, x0, y0, x1, y1, cells, cuts)`: cells (centre-line rectangles) of every room, and the cut lines.
#[allow(clippy::too_many_arguments)]
fn cut(t: &Tree, c: Child, demand: &[f64], x0: f64, y0: f64, x1: f64, y1: f64, cells: &mut [[f64; 4]], cuts: &mut Option<&mut Vec<Cut>>) {
    match c {
        Child::Leaf(n) => {
            if let Some(slot) = cells.get_mut(n) {
                *slot = [x0, y0, x1, y1];
            }
        }
        Child::Node(i) => {
            let nd = t.nodes[i];
            let sa = sum_demand(t, nd.a, demand);
            let f = sa / (sa + sum_demand(t, nd.b, demand));
            if nd.v {
                let x = x0 + (x1 - x0) * f;
                if let Some(cs) = cuts.as_deref_mut() {
                    cs.push(Cut { v: true, at: x, s0: y0, s1: y1 });
                }
                cut(t, nd.a, demand, x0, y0, x, y1, cells, cuts);
                cut(t, nd.b, demand, x, y0, x1, y1, cells, cuts);
            } else {
                let y = y0 + (y1 - y0) * f;
                if let Some(cs) = cuts.as_deref_mut() {
                    cs.push(Cut { v: false, at: y, s0: x0, s1: x1 });
                }
                cut(t, nd.a, demand, x0, y0, x1, y, cells, cuts);
                cut(t, nd.b, demand, x0, y, x1, y1, cells, cuts);
            }
        }
    }
}

fn clear_of(c: [f64; 4], dom: [f64; 4], to: f64, ti: f64) -> [f64; 4] {
    let h = |edge: f64, limit: f64| if (edge - limit).abs() < 1e-7 { to / 2.0 } else { ti / 2.0 };
    [c[0] + h(c[0], dom[0]), c[1] + h(c[1], dom[1]), c[2] - h(c[2], dom[2]), c[3] - h(c[3], dom[3])]
}
fn area_of(r: [f64; 4]) -> f64 {
    js::max(0.0, r[2] - r[0]) * js::max(0.0, r[3] - r[1])
}

/// The search's settings and its count of trials.
#[derive(Clone, Debug)]
pub struct Ctx {
    pub rooms: Vec<Room>,
    pub to: f64,
    pub ti: f64,
    pub door: f64,
    pub entrance: usize,
    pub outline: Option<(f64, f64)>,
    pub evals: usize,
}

/// What `fit` gives: the outline, the cut cells and the clear insides.
#[derive(Clone, Debug)]
pub struct Fitted {
    pub w: f64,
    pub d: f64,
    pub dom: [f64; 4],
    pub cells: Vec<[f64; 4]>,
    pub clear: Vec<[f64; 4]>,
    pub demand: Vec<f64>,
}

/// `fit(tree, ctx, aspect)`: the cuts placed so that each room's clear area is its wanted one, inside an outline given (W, D) or, without one, sized
/// here at width / depth = aspect.
pub fn fit(tree: &Tree, ctx: &Ctx, aspect: f64) -> Fitted {
    let (rooms, to, ti) = (&ctx.rooms, ctx.to, ctx.ti);
    let n = rooms.len();
    let mut demand: Vec<f64> = rooms.iter().map(|r| r.area).collect();
    let want: Vec<f64> = rooms.iter().map(|r| r.area).collect();
    let total = want.iter().fold(0.0, |s, a| s + a);
    let (mut w, mut d) = ctx.outline.unwrap_or((0.0, 0.0));
    let mut bx = total + ti * total.sqrt() * n as f64 * 0.6 + to * 4.0 * total.sqrt();
    let elastic = ctx.outline.is_some() && rooms.iter().any(|r| r.width == 0.0);
    let mut cells = vec![[0.0; 4]; n];
    let mut clear = vec![[0.0; 4]; n];
    let mut dom = [0.0; 4];
    for it in 0..40 {
        if ctx.outline.is_none() {
            w = (bx * aspect).sqrt();
            d = bx / w;
        }
        dom = [to / 2.0, to / 2.0, w - to / 2.0, d - to / 2.0];
        cut(tree, tree.root, &demand, dom[0], dom[1], dom[2], dom[3], &mut cells, &mut None);
        let mut got = 0.0;
        for i in 0..n {
            clear[i] = clear_of(cells[i], dom, to, ti);
            got += area_of(clear[i]);
        }
        let mut worst = 0.0;
        if ctx.outline.is_none() {
            bx = js::max(bx * 0.5, bx - (got - total));
            worst = (got - total).abs() / total;
        }
        let scale = got / total; // the same share of its wanted area for every room
        let mut fixed: Option<f64> = None;
        if elastic {
            let stiff = rooms.iter().fold(0.0, |s, r| s + if r.width != 0.0 { r.area } else { 0.0 });
            let soft = total - stiff;
            let s = (got - stiff) / soft;
            if s > 0.5 {
                fixed = Some(s);
            }
        }
        for i in 0..n {
            let target = match fixed {
                None => want[i] * scale,
                Some(f) => want[i] * (if rooms[i].width != 0.0 { 1.0 } else { f }),
            };
            let have = area_of(clear[i]);
            let f = if have > 1e-6 { target / have } else { 2.0 };
            demand[i] *= js::min(3.0, js::max(0.33, f));
            worst = js::max(worst, (f - 1.0).abs());
        }
        if worst < 1e-6 && it > 2 {
            break;
        }
    }
    Fitted { w, d, dom, cells, clear, demand }
}

/// A wall two rooms share: the room on the other side, the way it runs, its line and the clear stretch.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Edge {
    pub to: usize,
    pub axis: char,
    pub at: f64,
    pub lo: f64,
    pub hi: f64,
}

/// `sharedWalls(fitted, door)`: the walls two rooms share, with the clear stretch both look onto, by room.
pub fn shared_walls(f: &Fitted, door: f64) -> Vec<Vec<Edge>> {
    let n = f.cells.len();
    let mut out: Vec<Vec<Edge>> = vec![Vec::new(); n];
    for i in 0..n {
        for j in (i + 1)..n {
            let (a, b) = (f.cells[i], f.cells[j]);
            let (axis, at, lo, hi);
            if (a[2] - b[0]).abs() < 1e-7 || (b[2] - a[0]).abs() < 1e-7 {
                axis = 'y';
                at = if (a[2] - b[0]).abs() < 1e-7 { a[2] } else { a[0] };
                lo = js::max(f.clear[i][1], f.clear[j][1]);
                hi = js::min(f.clear[i][3], f.clear[j][3]);
            } else if (a[3] - b[1]).abs() < 1e-7 || (b[3] - a[1]).abs() < 1e-7 {
                axis = 'x';
                at = if (a[3] - b[1]).abs() < 1e-7 { a[3] } else { a[1] };
                lo = js::max(f.clear[i][0], f.clear[j][0]);
                hi = js::min(f.clear[i][2], f.clear[j][2]);
            } else {
                continue;
            }
            if hi - lo < door + DOOR_SPARE - 1e-7 {
                continue;
            }
            out[i].push(Edge { to: j, axis, at, lo, hi });
            out[j].push(Edge { to: i, axis, at, lo, hi });
        }
    }
    out
}

fn is_private(name: &str) -> bool {
    // /bath|toilet|\bwc\b|shower|bed|closet|store|pantry/i (ASCII letters only, as the flag without `u`)
    let l = name.to_ascii_lowercase();
    if ["bath", "toilet", "shower", "bed", "closet", "store", "pantry"].iter().any(|w| l.contains(w)) {
        return true;
    }
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let b: Vec<char> = l.chars().collect();
    (0..b.len().saturating_sub(1))
        .any(|i| b[i] == 'w' && b[i + 1] == 'c' && (i == 0 || !word(b[i - 1])) && (i + 2 >= b.len() || !word(b[i + 2])))
}

/// What `doorTree` gives: the walking cost to each room and the wall it is entered by.
#[derive(Clone, Debug, PartialEq)]
pub struct DoorTree {
    pub cost: Vec<f64>,
    pub via: Vec<Option<(usize, Edge)>>,
}

/// `doorTree(shared, rooms, entrance)`: one door into every room, walking outward from the entrance (hall and ordinary rooms are passed before
/// bathrooms and bedrooms).
pub fn door_tree(shared: &[Vec<Edge>], rooms: &[Room], entrance: usize) -> DoorTree {
    let n = rooms.len();
    let mut cost = vec![f64::INFINITY; n];
    let mut via: Vec<Option<(usize, Edge)>> = vec![None; n];
    let mut done = vec![false; n];
    if let Some(c) = cost.get_mut(entrance) {
        *c = 0.0;
    }
    let hop: Vec<f64> = rooms
        .iter()
        .enumerate()
        .map(|(i, r)| {
            if i == entrance {
                1.0
            } else if is_private(&r.name) {
                10.0
            } else {
                3.0
            }
        })
        .collect();
    loop {
        let mut best: Option<usize> = None;
        for i in 0..n {
            if !done[i] && cost[i] < f64::INFINITY && best.is_none_or(|b| cost[i] < cost[b]) {
                best = Some(i);
            }
        }
        let Some(best) = best else {
            break;
        };
        done[best] = true;
        for e in shared.get(best).map(Vec::as_slice).unwrap_or(&[]) {
            let c = cost[best] + hop[best];
            let longer = c == cost[e.to] && via[e.to].is_some_and(|(_, old)| e.hi - e.lo > old.hi - old.lo + 1e-9);
            if !done[e.to] && (c < cost[e.to] || longer) {
                cost[e.to] = c;
                via[e.to] = Some((best, *e));
            }
        }
    }
    DoorTree { cost, via }
}

/// A stretch of the outline: the way it runs, its line and the clear stretch.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Side {
    pub axis: char,
    pub at: f64,
    pub lo: f64,
    pub hi: f64,
}

/// `outerSide(fitted, i, door)`: the entrance room's longest clear side on the outline, long enough for a door.
pub fn outer_side(f: &Fitted, i: usize, door: f64) -> Option<Side> {
    let (c, r, dom) = (f.cells.get(i)?, f.clear.get(i)?, f.dom);
    // bottom, top (walls running along x); left, right (along y)
    let edges = [
        (c[1], dom[1], 'x', r[0], r[2]),
        (c[3], dom[3], 'x', r[0], r[2]),
        (c[0], dom[0], 'y', r[1], r[3]),
        (c[2], dom[2], 'y', r[1], r[3]),
    ];
    let mut best: Option<Side> = None;
    for (edge, limit, axis, lo, hi) in edges {
        if (edge - limit).abs() > 1e-7 || hi - lo < door + DOOR_SPARE - 1e-7 {
            continue;
        }
        if best.is_none_or(|b| hi - lo > b.hi - b.lo + 1e-9) {
            best = Some(Side { axis, at: limit, lo, hi });
        }
    }
    best
}

/// `shapeOff(room, r)`: `(ratio, off)` of a clear rectangle against what the room asked.
pub fn shape_off(room: &Room, r: [f64; 4]) -> (f64, f64) {
    let (w, d) = (r[2] - r[0], r[3] - r[1]);
    if !(w > 0.0) || !(d > 0.0) {
        return (1000.0, 1000.0);
    }
    let ratio = js::max(w, d) / js::min(w, d);
    if room.width == 0.0 {
        return (ratio, js::max(0.0, ratio - TOLERANCE_SIDE));
    }
    let want = js::max(room.width, room.depth) / js::min(room.width, room.depth);
    (ratio, js::max(0.0, js::max(ratio / want, want / ratio) - 1.0 - TOLERANCE_PROPORTION)) // it may be turned a quarter turn
}

fn score(tree: &Tree, ctx: &mut Ctx, aspect: f64) -> f64 {
    ctx.evals += 1;
    let f = fit(tree, ctx, aspect);
    let (n, door, entrance) = (ctx.rooms.len(), ctx.door, ctx.entrance);
    let mut s = 0.0;
    for i in 0..n {
        let room = &ctx.rooms[i];
        let (ratio, off) = shape_off(room, f.clear[i]);
        if off > 1e-9 {
            s += 100.0 + 100.0 * js::min(off, 20.0);
        }
        let want = if room.width != 0.0 { js::max(room.width, room.depth) / js::min(room.width, room.depth) } else { 1.0 };
        s += 2.0 * js::min((ratio / want - 1.0).abs(), 5.0) / n as f64;
        let aoff = (area_of(f.clear[i]) / room.area - 1.0).abs();
        if aoff > TOLERANCE_AREA {
            s += 50.0 + 100.0 * aoff;
        }
    }
    let tr = door_tree(&shared_walls(&f, door), &ctx.rooms, entrance);
    for i in 0..n {
        s += if tr.cost[i] == f64::INFINITY { 1000.0 } else { 0.05 * tr.cost[i] / n as f64 };
    }
    if outer_side(&f, entrance, door).is_none() {
        s += 1000.0;
    }
    if ctx.outline.is_none() {
        s += (aspect - ASPECT_AUTO).abs() * 1.5;
    }
    s
}

/// `score(tree, ctx, aspect)`, counted in `ctx.evals`.
pub fn score_tree(tree: &Tree, ctx: &mut Ctx, aspect: f64) -> f64 {
    score(tree, ctx, aspect)
}

fn sum_areas(order: &[usize], rooms: &[Room]) -> f64 {
    order.iter().fold(0.0, |s, &i| s + rooms.get(i).map_or(f64::NAN, |r| r.area))
}

/// `halve(order, ctx, w, h)`: a first tree: the list halved by area, the longer side cut. Builds into `t`, returns the child.
pub fn halve_into(t: &mut Tree, order: &[usize], rooms: &[Room], w: f64, h: f64) -> Child {
    if order.len() == 1 {
        return Child::Leaf(order[0]);
    }
    let total = sum_areas(order, rooms);
    let (mut run, mut k, mut best) = (0.0, 1usize, f64::INFINITY);
    for j in 1..order.len() {
        run += rooms[order[j - 1]].area;
        let d = (run - total / 2.0).abs();
        if d < best {
            best = d;
            k = j;
        }
    }
    let a = &order[..k];
    let f = sum_areas(a, rooms) / total;
    let v = w >= h;
    let idx = t.nodes.len();
    t.nodes.push(Inner { v, a: Child::Leaf(0), b: Child::Leaf(0) });
    let ca = halve_into(t, a, rooms, if v { w * f } else { w }, if v { h } else { h * f });
    let cb = halve_into(t, &order[k..], rooms, if v { w * (1.0 - f) } else { w }, if v { h } else { h * (1.0 - f) });
    t.nodes[idx].a = ca;
    t.nodes[idx].b = cb;
    Child::Node(idx)
}

/// `strip(order, ctx, w, h)`: a strip tree: rooms taken one after another off the longer side (the hall-first shape).
pub fn strip_into(t: &mut Tree, order: &[usize], rooms: &[Room], w: f64, h: f64) -> Child {
    if order.len() == 1 {
        return Child::Leaf(order[0]);
    }
    let total = sum_areas(order, rooms);
    let f = rooms[order[0]].area / total;
    let v = w >= h;
    let idx = t.nodes.len();
    t.nodes.push(Inner { v, a: Child::Leaf(order[0]), b: Child::Leaf(0) });
    let cb = strip_into(t, &order[1..], rooms, if v { w * (1.0 - f) } else { w }, if v { h } else { h * (1.0 - f) });
    t.nodes[idx].b = cb;
    Child::Node(idx)
}

/// `halve(order, ctx, w, h)`.
pub fn halve(order: &[usize], rooms: &[Room], w: f64, h: f64) -> Tree {
    let mut t = Tree { nodes: Vec::new(), root: Child::Leaf(0) };
    t.root = halve_into(&mut t, order, rooms, w, h);
    t
}
/// `strip(order, ctx, w, h)`.
pub fn strip(order: &[usize], rooms: &[Room], w: f64, h: f64) -> Tree {
    let mut t = Tree { nodes: Vec::new(), root: Child::Leaf(0) };
    t.root = strip_into(&mut t, order, rooms, w, h);
    t
}

#[derive(Clone, Copy, Debug)]
enum Move {
    Flip(usize),
    Swap(usize),
    Slots((usize, usize), (usize, usize)),
    Regroup { nd: usize, deep: usize, g: usize },
}
enum Undo {
    Flip(usize),
    Swap(usize, Child, Child),
    Slots((usize, usize), Child, (usize, usize), Child),
    Regroup { nd: usize, other: usize, o: Child, c: usize, g: usize, x: Child },
}

/// Every one-step change of a tree.
fn moves(tree: &Tree) -> Vec<Move> {
    let mut out = Vec::new();
    let nodes = tree.inner_nodes();
    let slots = tree.leaf_slots();
    for &nd in &nodes {
        out.push(Move::Flip(nd));
        out.push(Move::Swap(nd));
    }
    for i in 0..slots.len() {
        for j in (i + 1)..slots.len() {
            out.push(Move::Slots(slots[i], slots[j]));
        }
    }
    // regroup: ((x y) z) ↔ (x (y z)), and swap a child with a grandchild
    for &nd in &nodes {
        for deep in [0usize, 1] {
            for g in [0usize, 1] {
                out.push(Move::Regroup { nd, deep, g });
            }
        }
    }
    out
}

fn apply(tree: &mut Tree, m: Move) -> Option<Undo> {
    match m {
        Move::Flip(nd) => {
            tree.nodes[nd].v = !tree.nodes[nd].v;
            Some(Undo::Flip(nd))
        }
        Move::Swap(nd) => {
            let (a, b) = (tree.nodes[nd].a, tree.nodes[nd].b);
            tree.nodes[nd].a = b;
            tree.nodes[nd].b = a;
            Some(Undo::Swap(nd, a, b))
        }
        Move::Slots((p, k), (q, mm)) => {
            let (x, y) = (tree.child(p, k), tree.child(q, mm));
            tree.set_child(p, k, y);
            tree.set_child(q, mm, x);
            Some(Undo::Slots((p, k), x, (q, mm), y))
        }
        Move::Regroup { nd, deep, g } => {
            let Child::Node(c) = tree.child(nd, deep) else {
                return None;
            };
            let other = 1 - deep;
            let o = tree.child(nd, other);
            let x = tree.child(c, g);
            tree.set_child(nd, other, x);
            tree.set_child(c, g, o);
            Some(Undo::Regroup { nd, other, o, c, g, x })
        }
    }
}

fn undo(tree: &mut Tree, u: Undo) {
    match u {
        Undo::Flip(nd) => tree.nodes[nd].v = !tree.nodes[nd].v,
        Undo::Swap(nd, a, b) => {
            tree.nodes[nd].a = a;
            tree.nodes[nd].b = b;
        }
        Undo::Slots((p, k), x, (q, m), y) => {
            tree.set_child(p, k, x);
            tree.set_child(q, m, y);
        }
        Undo::Regroup { nd, other, o, c, g, x } => {
            tree.set_child(nd, other, o);
            tree.set_child(c, g, x);
        }
    }
}

/// `climb(tree, ctx, aspect, budget)`: the best score the tree reaches by accepted one-step changes, within `budget` trials in all.
pub fn climb(tree: &mut Tree, ctx: &mut Ctx, aspect: f64, budget: usize) -> f64 {
    let mut best = score(tree, ctx, aspect);
    let mut again = true;
    while again && ctx.evals < budget {
        again = false;
        let list = moves(tree);
        let mut m = 0;
        while m < list.len() && ctx.evals < budget {
            // moves refer to the tree as it was listed: after an accepted change the list is made again
            if let Some(u) = apply(tree, list[m]) {
                let s = score(tree, ctx, aspect);
                if s < best - 1e-7 {
                    best = s;
                    again = true;
                    break;
                }
                undo(tree, u);
            }
            m += 1;
        }
    }
    best
}

/// What the search found.
#[derive(Clone, Debug)]
pub struct Found {
    pub tree: Tree,
    pub aspect: f64,
    pub s: f64,
}

/// `search(ctx)`: the tree and aspect with the best score.
pub fn search(ctx: &mut Ctx) -> Found {
    let n = ctx.rooms.len();
    if n == 1 {
        let r = &ctx.rooms[0];
        let aspect = match ctx.outline {
            Some((w, d)) => w / d,
            None => {
                if r.width != 0.0 {
                    (r.width + ctx.to * 2.0) / (r.depth + ctx.to * 2.0)
                } else {
                    ASPECT_AUTO
                }
            }
        };
        return Found { tree: Tree { nodes: Vec::new(), root: Child::Leaf(0) }, aspect, s: 0.0 };
    }
    let mut by_size: Vec<usize> = (0..n).collect();
    // `sort((a, b) => rooms[b].area - rooms[a].area || a - b)`: larger area first, then the lower number
    let mut i = 1;
    while i < by_size.len() {
        let mut j = i;
        while j > 0 {
            let (p, q) = (by_size[j - 1], by_size[j]);
            let c = ctx.rooms[q].area - ctx.rooms[p].area;
            let d = if c != 0.0 && !c.is_nan() { c } else { p as f64 - q as f64 };
            if d > 0.0 {
                by_size.swap(j - 1, j);
                j -= 1;
            } else {
                break;
            }
        }
        i += 1;
    }
    let rest: Vec<usize> = by_size.iter().copied().filter(|&i| i != ctx.entrance).collect();
    let mut with_entrance = vec![ctx.entrance];
    with_entrance.extend(rest);
    let orders: [Vec<usize>; 3] = [by_size, with_entrance, (0..n).collect()];
    let aspects: Vec<f64> = match ctx.outline {
        Some((w, d)) => vec![w / d],
        None => vec![1.5, 1.35, 1.65, 1.2, 1.8],
    };
    let mut starts: Vec<Found> = Vec::new();
    for &aspect in &aspects {
        for order in &orders {
            for make in 0..2 {
                if make == 1 && n > 14 {
                    continue;
                }
                let tree = if make == 0 { halve(order, &ctx.rooms, aspect, 1.0) } else { strip(order, &ctx.rooms, aspect, 1.0) };
                let s = score(&tree, ctx, aspect);
                starts.push(Found { tree, aspect, s });
            }
        }
    }
    // stable sort by score (NaN scores keep their place)
    let mut i = 1;
    while i < starts.len() {
        let mut j = i;
        while j > 0 && starts[j - 1].s - starts[j].s > 0.0 {
            starts.swap(j - 1, j);
            j -= 1;
        }
        i += 1;
    }
    // a fixed budget of trials, smaller for each when the list is long (the cost of one grows with the list)
    let budget = js::round(js::max(2500.0, js::min(30000.0, 600_000.0 / n as f64))) as usize;
    let take: usize = if n > 20 { 2 } else { 6 };
    let mut best: Option<Found> = None;
    for k in 0..take.min(starts.len()) {
        let mut t = starts[k].tree.copy();
        let b = ctx.evals + js::round(budget as f64 / take as f64) as usize;
        let s = climb(&mut t, ctx, starts[k].aspect, b);
        if best.as_ref().is_none_or(|b| s < b.s) {
            best = Some(Found { tree: t, aspect: starts[k].aspect, s });
        }
    }
    let Some(mut best) = best else {
        return Found { tree: Tree { nodes: Vec::new(), root: Child::Leaf(0) }, aspect: ASPECT_AUTO, s: f64::INFINITY };
    };
    // shake the best one while something is still wrong (a fixed sequence, so the plan is the same every time)
    let mut seed: f64 = 12345.0;
    let mut rand = |m: usize| -> usize {
        seed = (seed * 1_103_515_245.0 + 12345.0) % 2_147_483_648.0;
        ((seed / 65536.0).floor() % m as f64) as usize
    };
    let stop = ctx.evals + budget;
    while best.s > 20.0 && ctx.evals < stop {
        let mut t = best.tree.copy();
        for _ in 0..3 {
            let list = moves(&t);
            if list.is_empty() {
                break;
            }
            let at = rand(list.len());
            apply(&mut t, list[at]);
        }
        let aspect = if ctx.outline.is_some() { best.aspect } else { [1.5, 1.35, 1.65, 1.2, 1.8, 1.05, 2.1][rand(7)] };
        let b = stop.min(ctx.evals + 400);
        let s = climb(&mut t, ctx, aspect, b);
        if s < best.s {
            best = Found { tree: t, aspect, s };
        }
    }
    best
}

/// `mergeRuns(cuts)`: cut lines on one line, touching or overlapping, as single runs.
pub fn merge_runs(cuts: &[Cut]) -> Vec<Cut> {
    let mut out: Vec<Cut> = Vec::new();
    for v in [true, false] {
        let mut list: Vec<Cut> = cuts.iter().copied().filter(|c| c.v == v).collect();
        // stable sort by line, then by start
        let mut i = 1;
        while i < list.len() {
            let mut j = i;
            while j > 0 {
                let (a, b) = (list[j - 1], list[j]);
                let c = a.at - b.at;
                let d = if c != 0.0 && !c.is_nan() { c } else { a.s0 - b.s0 };
                if d > 0.0 {
                    list.swap(j - 1, j);
                    j -= 1;
                } else {
                    break;
                }
            }
            i += 1;
        }
        let mut run: Option<usize> = None;
        for c in list {
            if let Some(r) = run {
                if (c.at - out[r].at).abs() < 1e-6 && c.s0 <= out[r].s1 + 1e-6 {
                    out[r].s1 = js::max(out[r].s1, c.s1);
                    continue;
                }
            }
            out.push(Cut { v, at: c.at, s0: c.s0, s1: c.s1 });
            run = Some(out.len() - 1);
        }
    }
    out
}

fn side_json(c: [f64; 4]) -> J {
    json!([jnum(c[0]), jnum(c[1]), jnum(c[2]), jnum(c[3])])
}
fn pt(x: f64, y: f64) -> J {
    json!([jnum(x), jnum(y)])
}

/// `planRooms({ rooms, outline, wall, door, entrance })`: the plan as JSON (see the JavaScript's description), or what it refuses.
pub fn plan_rooms(spec: &J) -> R<J> {
    let rooms = expand_rooms(jsv::get(spec, "rooms"))?;
    if jsv::get(spec, "wall") == Some(&J::Null) {
        return Err(refuse("(Cannot read properties of null (reading 'outer'))", None));
    }
    if jsv::get(spec, "door") == Some(&J::Null) {
        return Err(refuse("(Cannot read properties of null (reading 'width'))", None));
    }
    let wall = jsv::get(spec, "wall").filter(|w| jsv::truthy(Some(w)));
    let door = jsv::get(spec, "door").filter(|w| jsv::truthy(Some(w)));
    let pos = |v: Option<&J>, d: f64| {
        let x = jsv::num(v);
        if x > 0.0 { x } else { d }
    };
    let to = pos(wall.and_then(|w| jsv::get(w, "outer")), 0.184);
    let ti = pos(wall.and_then(|w| jsv::get(w, "inner")), 0.114);
    let dw = pos(door.and_then(|w| jsv::get(w, "width")), 0.914);
    let outline_in = jsv::get(spec, "outline").filter(|o| jsv::truthy(Some(o)));
    let mut out: Option<(f64, f64)> = None;
    if let Some(o) = outline_in {
        if jsv::truthy(jsv::get(o, "width")) || jsv::truthy(jsv::get(o, "depth")) {
            let (w, d) = (jsv::num(jsv::get(o, "width")), jsv::num(jsv::get(o, "depth")));
            if !fin(w) || !fin(d) || w > 1000.0 || d > 1000.0 {
                return Err(refuse("roomplan.err.outline", None));
            }
            out = Some((w, d));
        }
    }
    let ent = entrance_index(&rooms, jsv::get(spec, "entrance"))?;
    let total = rooms.iter().fold(0.0, |s, r| s + r.area);
    if let Some((ow, od)) = out {
        // what the list needs, from an outline sized here; then the typed one against it
        let mut free = Ctx { rooms: rooms.clone(), to, ti, door: dw, entrance: ent, outline: None, evals: 0 };
        let first = search(&mut free);
        let need = fit(&first.tree, &free, first.aspect);
        let need_area = need.w * need.d;
        let have = ow * od;
        let inside = js::max(0.0, ow - 2.0 * to) * js::max(0.0, od - 2.0 * to);
        let walls = need.w * need.d - total; // what the walls take in the sized plan
        let fill = json!({ "need": jnum(round2(need_area)), "have": jnum(round2(have)), "rooms": jnum(round2(total)) });
        if inside <= 0.0 || have - walls < total * (1.0 - TOLERANCE_AREA) {
            return Err(refuse("roomplan.err.small", Some(fill)));
        }
        if have > need_area * OUTLINE_BIG {
            return Err(refuse("roomplan.err.big", Some(fill)));
        }
    }
    let mut ctx = Ctx { rooms: rooms.clone(), to, ti, door: dw, entrance: ent, outline: out, evals: 0 };
    let found = search(&mut ctx);
    let f = fit(&found.tree, &ctx, found.aspect);
    if f.clear.iter().any(|c| c[2] - c[0] < 0.3 || c[3] - c[1] < 0.3) {
        return Err(refuse(
            if out.is_some() { "roomplan.err.small" } else { "roomplan.err.thin" },
            Some(json!({ "need": jnum(round2(total)), "have": jnum(round2(f.w * f.d)), "rooms": jnum(round2(total)) })),
        ));
    }
    let mut cuts: Vec<Cut> = Vec::new();
    let mut cells = vec![[0.0; 4]; rooms.len()];
    cut(&found.tree, found.tree.root, &f.demand, f.dom[0], f.dom[1], f.dom[2], f.dom[3], &mut cells, &mut Some(&mut cuts));
    let shared = shared_walls(&f, dw);
    let tr = door_tree(&shared, &rooms, ent);
    let mut doors: Vec<J> = Vec::new();
    let front = outer_side(&f, ent, dw);
    if let Some(fr) = front {
        doors.push(json!({ "room": ent, "from": -1, "axis": fr.axis.to_string(), "at": jnum(fr.at), "s0": jnum((fr.lo + fr.hi - dw) / 2.0), "width": jnum(dw) }));
    }
    let mut order: Vec<usize> = (0..rooms.len()).filter(|&i| tr.via[i].is_some()).collect();
    let mut i = 1;
    while i < order.len() {
        let mut j = i;
        while j > 0 {
            let (a, b) = (order[j - 1], order[j]);
            let c = tr.cost[a] - tr.cost[b];
            let d = if c != 0.0 && !c.is_nan() { c } else { a as f64 - b as f64 };
            if d > 0.0 {
                order.swap(j - 1, j);
                j -= 1;
            } else {
                break;
            }
        }
        i += 1;
    }
    for &i in &order {
        if let Some((from, edge)) = tr.via[i] {
            doors.push(json!({ "room": i, "from": from, "axis": edge.axis.to_string(), "at": jnum(edge.at), "s0": jnum(edge.lo + DOOR_CORNER), "width": jnum(dw) }));
        }
    }
    let mut result: Vec<J> = Vec::new();
    let mut within_all: Vec<bool> = Vec::new();
    let mut reached_all: Vec<bool> = Vec::new();
    for (i, r) in rooms.iter().enumerate() {
        let c = f.clear[i];
        let (w, d) = (c[2] - c[0], c[3] - c[1]);
        let (ratio, off) = shape_off(r, c);
        let area_off = w * d / r.area - 1.0;
        let reached = tr.cost[i] < f64::INFINITY;
        let within = area_off.abs() <= TOLERANCE_AREA + 1e-6 && off <= 1e-6;
        within_all.push(within);
        reached_all.push(reached);
        let asked = if r.width != 0.0 {
            json!({ "width": jnum(r.width), "depth": jnum(r.depth), "area": jnum(r.area) })
        } else {
            json!({ "area": jnum(r.area) })
        };
        result.push(json!({
            "name": r.name, "asked": asked,
            "given": { "width": jnum(w), "depth": jnum(d), "area": jnum(w * d) },
            "rect": { "x": jnum(c[0]), "y": jnum(c[1]), "width": jnum(w), "depth": jnum(d) },
            "ratio": jnum(ratio), "areaOff": jnum(area_off), "shapeOff": jnum(off), "reached": reached, "within": within,
        }));
    }
    let [x0, y0, x1, y1] = f.dom;
    let seg = |a: J, b: J| json!({ "a": a, "b": b });
    let outer = vec![seg(pt(x0, y0), pt(x1, y0)), seg(pt(x1, y0), pt(x1, y1)), seg(pt(x1, y1), pt(x0, y1)), seg(pt(x0, y1), pt(x0, y0))];
    let inner: Vec<J> = merge_runs(&cuts)
        .iter()
        .map(|r| if r.v { seg(pt(r.at, r.s0), pt(r.at, r.s1)) } else { seg(pt(r.s0, r.at), pt(r.s1, r.at)) })
        .collect();
    let names = |keep: &dyn Fn(usize) -> bool| -> Vec<J> {
        rooms.iter().enumerate().filter(|(i, _)| keep(*i)).map(|(_, r)| jstr(&r.name)).collect()
    };
    let mut unreached = names(&|i| !reached_all[i]);
    if front.is_none() {
        unreached.push(jstr(&rooms[ent].name));
    }
    let mut res = Map::new();
    res.insert("outline".into(), json!({ "width": jnum(f.w), "depth": jnum(f.d), "auto": out.is_none() }));
    res.insert("wall".into(), json!({ "outer": jnum(to), "inner": jnum(ti) }));
    res.insert("door".into(), json!({ "width": jnum(dw) }));
    res.insert("entrance".into(), json!(ent));
    res.insert("rooms".into(), J::Array(result));
    res.insert("walls".into(), json!({ "outer": outer, "inner": inner }));
    res.insert("doors".into(), J::Array(doors));
    res.insert("outside".into(), J::Array(names(&|i| !within_all[i])));
    res.insert("unreached".into(), J::Array(unreached));
    res.insert("tolerance".into(), json!({ "area": TOLERANCE_AREA, "proportion": TOLERANCE_PROPORTION, "side": TOLERANCE_SIDE }));
    let _ = side_json;
    Ok(J::Object(res))
}

/// The default area parser of `parseRoomLines`: `Number(String(s).replace(/\s*(m2|m²|sqm|ft2|ft²|sqft)$/i, '').replace(',', '.'))`.
fn parse_area(s: &str) -> f64 {
    let l = s.to_lowercase();
    let mut cut = s.len();
    for u in ["m2", "m²", "sqm", "ft2", "ft²", "sqft"] {
        if l.ends_with(u) && s.is_char_boundary(s.len() - u.len()) {
            cut = s.len() - u.len();
            break;
        }
    }
    let head = s[..cut].trim_end_matches(js_ws);
    js::str_num(&head.replacen(',', ".", 1))
}
/// The default length parser: `Number(String(s).replace(/\s*m$/i, '').replace(',', '.'))`.
fn parse_length(s: &str) -> f64 {
    let head = if s.ends_with('m') || s.ends_with('M') { s[..s.len() - 1].trim_end_matches(js_ws) } else { s };
    js::str_num(&head.replacen(',', ".", 1))
}

/// `parseRoomLines(text)`: 'name; count; area', 'name; area' or 'name; width x depth' lines (tab or ; between): `(rooms, skipped)`.
pub fn parse_room_lines(text: &str) -> (Vec<J>, Vec<String>) {
    let mut rooms: Vec<J> = Vec::new();
    let mut skipped: Vec<String> = Vec::new();
    let normalized = text.replace("\r\n", "\n");
    for raw in normalized.split('\n') {
        let line = js::trim(raw);
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = line.split(['\t', ';']).map(js::trim).filter(|x| !x.is_empty()).collect();
        let name = parts.first().copied().unwrap_or("");
        let size = parts.last().copied().unwrap_or("");
        let mut count = 1.0;
        if parts.len() == 3 {
            count = js::str_num(parts[1]);
        }
        let sides: Vec<String> = if parts.len() >= 2 {
            let mut v: Vec<String> = Vec::new();
            let mut cur = String::new();
            for c in size.chars() {
                if matches!(c, 'x' | 'X' | '×' | '*') {
                    v.push(std::mem::take(&mut cur).trim_end_matches(js_ws).to_string());
                    cur.push('\u{0}');
                } else if cur == "\u{0}" && js_ws(c) {
                    // whitespace after a separator belongs to the separator
                } else {
                    if cur == "\u{0}" {
                        cur.clear();
                    }
                    cur.push(c);
                }
            }
            v.push(if cur == "\u{0}" { String::new() } else { cur });
            v
        } else {
            Vec::new()
        };
        let mut row: Option<J> = None;
        if (2..=3).contains(&parts.len()) && count.fract() == 0.0 && count.is_finite() && count >= 1.0 {
            if sides.len() == 2 {
                let (w, d) = (parse_length(&sides[0]), parse_length(&sides[1]));
                if w > 0.0 && d > 0.0 {
                    row = Some(json!({ "name": name, "count": jnum(count), "width": jnum(w), "depth": jnum(d) }));
                }
            } else {
                let a = parse_area(size);
                if a > 0.0 {
                    row = Some(json!({ "name": name, "count": jnum(count), "area": jnum(a) }));
                }
            }
        }
        match row {
            Some(r) => rooms.push(r),
            None => skipped.push(js::slice16(line, 80)),
        }
    }
    (rooms, skipped)
}

impl Tree {
    /// The JavaScript's shape of the subtree at node `i`.
    pub fn node_json(&self, i: usize) -> J {
        Tree { nodes: self.nodes.clone(), root: Child::Node(i) }.to_json()
    }
}

/// `errorFill(fill, area)` of room-plan-bim.js: a refusal's fill with its areas (square metres) as text: the outline's numbers.
pub fn error_fill(fill: &J, area: &dyn Fn(Option<&J>) -> J) -> J {
    if jsv::get(fill, "need").is_none() {
        return fill.clone();
    }
    let mut m = fill.as_object().cloned().unwrap_or_default();
    for k in ["have", "need", "rooms"] {
        let v = area(m.get(k));
        m.insert(k.to_string(), v);
    }
    J::Object(m)
}

/// The cells and the cut lines of a fitted tree (`cut(tree, f.demand, f.dom…, cells, cuts)`).
pub fn cut_all(tree: &Tree, f: &Fitted) -> (Vec<[f64; 4]>, Vec<Cut>) {
    let mut cells = vec![[0.0; 4]; f.cells.len()];
    let mut cuts: Vec<Cut> = Vec::new();
    cut(tree, tree.root, &f.demand, f.dom[0], f.dom[1], f.dom[2], f.dom[3], &mut cells, &mut Some(&mut cuts));
    (cells, cuts)
}
