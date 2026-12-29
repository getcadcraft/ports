//! autocomplete.js (0.17.0): drawing autocomplete: ghost geometry ahead of the cursor, worked out from the drawing's OWN patterns.
//! Rules and geometry only. [`suggestions_for`] looks at the newest objects ([`recent_entities`]) for three kinds: `repeat` (the last
//! 1-4 objects copied at one step twice or more), `stair` (an open polyline whose steps repeat) and `close` (an open chain that nearly
//! closes a figure); [`pick_suggestion`], [`apply_suggestion`] (one undo step), the [`Autocomplete`] cache and [`next_point`] (the
//! point after a running LINE / PLINE).
//!
//! The JS class keeps its Doc; here each method is given it. The timing counters (`performance.now()`) are not kept: [`Stats`] counts
//! the finds and the moves. The preview's "same array while the pick is the same" is a clone.
#![allow(clippy::arithmetic_side_effects, clippy::indexing_slicing, clippy::needless_range_loop)]

use crate::geom::m_translate;
use crate::tx::tx_entity;
use cc_cad::doc::{Doc, DocError};
use cc_cad::entity::{Entity, Geo, Line, Poly, Vertex};
use cc_cad::js;
use cc_geom::P2;
use serde_json::Value;
use std::collections::HashSet;

/// newest ids probed
pub const LOOK_IDS: usize = 480;
/// newest objects of the kinds below kept
pub const LOOK_ENTS: usize = 64;
/// objects in one repeating group; vertices in one repeating stair period
pub const MAX_PERIOD: usize = 4;

/// `{ x0, y0, x1, y1 }`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BBox {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

/// One suggestion: `{ key, kind, score, ghosts, adds, updates, box, ... }` (`step`, `groups`, `size`, `period`, `sides` where the kind
/// has them).
#[derive(Clone, Debug, PartialEq)]
pub struct Suggestion {
    pub key: String,
    pub kind: &'static str,
    pub score: f64,
    pub ghosts: Vec<Entity>,
    pub adds: Vec<Entity>,
    pub updates: Vec<(u64, Entity)>,
    pub bbox: Option<BBox>,
    pub step: Option<f64>,
    pub groups: Option<f64>,
    pub size: Option<f64>,
    pub period: Option<f64>,
    pub sides: Option<f64>,
}
impl Suggestion {
    fn new(kind: &'static str, score: f64, ghosts: Vec<Entity>, adds: Vec<Entity>, updates: Vec<(u64, Entity)>) -> Self {
        Suggestion {
            key: String::new(),
            kind,
            score,
            ghosts,
            adds,
            updates,
            bbox: None,
            step: None,
            groups: None,
            size: None,
            period: None,
            sides: None,
        }
    }
}

fn r6(v: f64) -> f64 {
    js::round(v * 1e6) / 1e6
}

fn is_kind(e: &Entity) -> bool {
    matches!(e.geo, Geo::Line(_) | Geo::Poly(_) | Geo::Circle(_) | Geo::Arc(_) | Geo::Insert(_) | Geo::Text(_) | Geo::Point(_))
}

/// `recentEntities(doc, ids, want)`: the newest objects of the open space, oldest first, found by id from the top.
pub fn recent_entities(doc: &Doc, ids: usize, want: usize) -> Vec<Entity> {
    let mut out: Vec<Entity> = Vec::new();
    let (mut id, mut n) = (doc.next_id.wrapping_sub(1), 0usize);
    while id > 0 && id < u64::MAX / 2 && n < ids && out.len() < want {
        if let Some(e) = doc.get(id)
            && is_kind(e)
            && doc.visible(e)
            && doc.editable(e)
        {
            out.push(e.clone());
        }
        id -= 1;
        n += 1;
    }
    out.reverse();
    out
}

/// A line with its ends in a fixed order, so a stud drawn upwards matches one drawn downwards.
fn normal(e: &Entity) -> Entity {
    if let Geo::Line(l) = &e.geo
        && (l.x1 > l.x2 || (l.x1 == l.x2 && l.y1 > l.y2))
    {
        let mut o = e.clone();
        o.geo = Geo::Line(Line { x1: l.x2, y1: l.y2, x2: l.x1, y2: l.y1 });
        return o;
    }
    e.clone()
}
/// Where an object "is" (for the step between two copies).
fn anchor_of(e: &Entity) -> P2 {
    match &e.geo {
        Geo::Line(_) => match normal(e).geo {
            Geo::Line(l) => P2::new(l.x1, l.y1),
            _ => P2::new(f64::NAN, f64::NAN),
        },
        Geo::Poly(p) => p.pts.first().map_or(P2::new(f64::NAN, f64::NAN), |v| P2::new(v.x, v.y)),
        Geo::Circle(c) => P2::new(c.cx, c.cy),
        Geo::Arc(a) => P2::new(a.cx, a.cy),
        Geo::Insert(i) => P2::new(i.x, i.y),
        Geo::Text(t) => P2::new(t.x, t.y),
        Geo::Point(p) => P2::new(p.x, p.y),
        _ => P2::new(f64::NAN, f64::NAN),
    }
}

fn str_of(v: &Value) -> String {
    js::json_stringify(v)
}

/// Same object, within `tol`, apart from its id?
pub fn same_shape(a: &Entity, b: &Entity, tol: f64) -> bool {
    if std::mem::discriminant(&a.geo) != std::mem::discriminant(&b.geo) || a.layer != b.layer {
        return false;
    }
    let (x, y) = (normal(a).to_obj(), normal(b).to_obj());
    if x.get("type") != y.get("type") {
        return false;
    }
    for (k, u) in &x {
        if k == "id" || k == "key" {
            continue;
        }
        let v = y.get(k);
        match u {
            Value::Number(un) => match v {
                Some(Value::Number(vn)) if (un.as_f64().unwrap_or(f64::NAN) - vn.as_f64().unwrap_or(f64::NAN)).abs() <= tol => {}
                _ => return false,
            },
            _ if k == "pts" => {
                let (Some(ua), Some(Value::Array(va))) = (u.as_array(), v) else { return false };
                if va.len() != ua.len() {
                    return false;
                }
                for (p, q) in ua.iter().zip(va) {
                    let g = |o: &Value, k: &str| o.get(k).and_then(Value::as_f64).unwrap_or(f64::NAN);
                    let bb = |o: &Value| js::or(o.get("b").and_then(Value::as_f64), 0.0);
                    if (g(p, "x") - g(q, "x")).abs() > tol || (g(p, "y") - g(q, "y")).abs() > tol || (bb(p) - bb(q)).abs() > 1e-3 {
                        return false;
                    }
                }
            }
            _ => {
                if v != Some(u) && v.map(str_of) != Some(str_of(u)) {
                    return false;
                }
            }
        }
    }
    y.keys().all(|k| k == "id" || k == "key" || x.contains_key(k))
}

fn move_ent(e: &Entity, dx: f64, dy: f64) -> Entity {
    let mut o = tx_entity(e, &m_translate(dx, dy));
    o.id = None;
    o
}

/// `boxOf(ents)`.
pub fn box_of(ents: &[Entity]) -> Option<BBox> {
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    let mut take = |x: f64, y: f64| {
        if x < x0 {
            x0 = x;
        }
        if x > x1 {
            x1 = x;
        }
        if y < y0 {
            y0 = y;
        }
        if y > y1 {
            y1 = y;
        }
    };
    for e in ents {
        match &e.geo {
            Geo::Line(l) => {
                take(l.x1, l.y1);
                take(l.x2, l.y2);
            }
            Geo::Poly(p) => p.pts.iter().for_each(|v| take(v.x, v.y)),
            Geo::Circle(c) => {
                take(c.cx - c.r, c.cy - c.r);
                take(c.cx + c.r, c.cy + c.r);
            }
            Geo::Arc(c) => {
                take(c.cx - c.r, c.cy - c.r);
                take(c.cx + c.r, c.cy + c.r);
            }
            Geo::Insert(i) => take(i.x, i.y),
            Geo::Text(t) => take(t.x, t.y),
            Geo::Point(p) => take(p.x, p.y),
            _ => {}
        }
    }
    if x0 == f64::INFINITY { None } else { Some(BBox { x0, y0, x1, y1 }) }
}

// ---- repeat ----

fn repeats(recent: &[Entity]) -> Vec<Suggestion> {
    let n = recent.len();
    let mut out = Vec::new();
    let mut m = 1;
    while m <= MAX_PERIOD && 2 * m <= n {
        let (a, b) = (&recent[n - 2 * m..n - m], &recent[n - m..]);
        let (a0, b0) = (anchor_of(&a[0]), anchor_of(&b[0]));
        let (dx, dy) = (b0.x - a0.x, b0.y - a0.y);
        let step = js::hypot(dx, dy);
        if step < 1e-9 || step.is_nan() {
            m += 1;
            continue;
        }
        let tol = js::max(1e-6, step * 0.004);
        if !a.iter().enumerate().all(|(i, e)| same_shape(&move_ent(e, dx, dy), &b[i], tol)) {
            m += 1;
            continue;
        }
        let mut k = 2;
        while n >= (k + 1) * m {
            let p = &recent[n - (k + 1) * m..n - k * m];
            let q = &recent[n - k * m..n - (k - 1) * m];
            if !p.iter().enumerate().all(|(i, e)| same_shape(&move_ent(e, dx, dy), &q[i], tol)) {
                break;
            }
            k += 1;
        }
        let ghosts: Vec<Entity> = b.iter().map(|e| move_ent(e, dx, dy)).collect();
        let mut s = Suggestion::new("repeat", (k * 10 - m) as f64, ghosts.clone(), ghosts, Vec::new());
        s.step = Some(r6(step));
        s.groups = Some(k as f64);
        s.size = Some(m as f64);
        out.push(s);
        break;
    }
    out
}

// ---- stair ----

fn stairs(recent: &[Entity]) -> Vec<Suggestion> {
    let mut out = Vec::new();
    let n = recent.len() as i64;
    let mut i = n - 1;
    while i >= 0 && i >= n - 3 {
        let e = &recent[i as usize];
        i -= 1;
        let Geo::Poly(pl) = &e.geo else { continue };
        if pl.is_closed() || pl.pts.len() < 5 {
            continue;
        }
        if pl.pts.iter().any(|p| js::or(p.b, 0.0) != 0.0) {
            continue;
        }
        let d: Vec<P2> = pl.pts.windows(2).map(|w| P2::new(w[1].x - w[0].x, w[1].y - w[0].y)).collect();
        let mut p = 2;
        while p <= MAX_PERIOD * 2 {
            let this = p;
            p += 2;
            if d.len() < 2 * this {
                continue;
            }
            let scale = js::max(js::max_of(d[d.len() - this..].iter().map(|v| js::hypot(v.x, v.y))), 1e-9);
            let tol = js::max(1e-6, scale * 0.004);
            let mut ok = true;
            let mut j = d.len() - this;
            while j < d.len() && ok {
                ok = js::hypot(d[j].x - d[j - this].x, d[j].y - d[j - this].y) <= tol;
                j += 1;
            }
            if !ok {
                continue;
            }
            let last = &pl.pts[pl.pts.len() - 1];
            let mut cur = P2::new(last.x, last.y);
            let mut added: Vec<Vertex> = Vec::new();
            for v in &d[d.len() - this..] {
                cur = P2::new(cur.x + v.x, cur.y + v.y);
                added.push(Vertex::new(cur.x, cur.y, 0.0));
            }
            let mut gpts = vec![Vertex::new(last.x, last.y, 0.0)];
            gpts.extend(added.iter().cloned());
            let mut ghost = Entity::with(Geo::Poly(Poly { pts: gpts, closed: Some(false) }), e.layer.clone(), e.color.clone());
            ghost.id = None;
            let mut pts = pl.pts.clone();
            pts.extend(added);
            let mut upd = e.clone();
            upd.geo = Geo::Poly(Poly { pts, closed: pl.closed });
            let mut s =
                Suggestion::new("stair", 12.0 + d.len() as f64 / this as f64, vec![ghost], Vec::new(), vec![(e.id.unwrap_or(0), upd)]);
            s.period = Some(this as f64);
            out.push(s);
            break;
        }
        if !out.is_empty() {
            break;
        }
    }
    out
}

// ---- close ----

struct Chain {
    pts: Vec<P2>,
    parts: Vec<usize>,
    segs: usize,
}

fn chain_through(recent: &[Entity], tol: f64) -> Option<Chain> {
    struct Seg {
        a: P2,
        b: P2,
        e: usize,
    }
    let mut segs: Vec<Seg> = Vec::new();
    for (ei, e) in recent.iter().enumerate() {
        match &e.geo {
            Geo::Line(l) => segs.push(Seg { a: P2::new(l.x1, l.y1), b: P2::new(l.x2, l.y2), e: ei }),
            Geo::Poly(p) if !p.pts.iter().any(|v| js::or(v.b, 0.0) != 0.0) => {
                let n = p.pts.len();
                for i in 0..n.saturating_sub(1) {
                    segs.push(Seg { a: p.pts[i].p(), b: p.pts[i + 1].p(), e: ei });
                }
                if p.is_closed() && n > 0 {
                    segs.push(Seg { a: p.pts[n - 1].p(), b: p.pts[0].p(), e: ei });
                }
            }
            _ => {}
        }
    }
    if segs.is_empty() {
        return None;
    }
    let same = |p: P2, q: P2| js::hypot(p.x - q.x, p.y - q.y) <= tol;
    let last_e = recent.iter().rposition(|e| matches!(e.geo, Geo::Line(_) | Geo::Poly(_)))?;
    let first = segs.iter().position(|s| s.e == last_e)?;
    let mut used: Vec<usize> = vec![first];
    let mut pts: std::collections::VecDeque<P2> = [segs[first].a, segs[first].b].into();
    let mut grow = true;
    while grow {
        grow = false;
        for i in 0..segs.len() {
            if used.contains(&i) {
                continue;
            }
            let s = &segs[i];
            let (h, t) = (pts[0], pts[pts.len() - 1]);
            if same(s.a, t) {
                pts.push_back(s.b);
            } else if same(s.b, t) {
                pts.push_back(s.a);
            } else if same(s.b, h) {
                pts.push_front(s.a);
            } else if same(s.a, h) {
                pts.push_front(s.b);
            } else {
                continue;
            }
            used.push(i);
            grow = true;
        }
    }
    let mut parts: Vec<usize> = Vec::new();
    for i in &used {
        let e = segs[*i].e;
        if !parts.contains(&e) {
            parts.push(e);
        }
    }
    let pts: Vec<P2> = pts.into_iter().collect();
    let segn = pts.len() - 1;
    Some(Chain { pts, parts, segs: segn })
}
fn cross(o: P2, a: P2, b: P2) -> f64 {
    (a.x - o.x) * (b.y - o.y) - (a.y - o.y) * (b.x - o.x)
}
fn segs_cross(p1: P2, p2: P2, p3: P2, p4: P2) -> bool {
    let (d1, d2, d3, d4) = (cross(p3, p4, p1), cross(p3, p4, p2), cross(p1, p2, p3), cross(p1, p2, p4));
    d1 * d2 < 0.0 && d3 * d4 < 0.0
}

fn closers(recent: &[Entity]) -> Vec<Suggestion> {
    let mut out = Vec::new();
    let ext = box_of(recent);
    let size = ext.map_or(1.0, |b| js::max(js::max(b.x1 - b.x0, b.y1 - b.y0), 1e-9));
    let tol = js::max(1e-6, size * 1e-7);
    let Some(ch) = chain_through(recent, tol) else { return out };
    if ch.segs < 2 {
        return out;
    }
    let v = &ch.pts;
    let n = v.len();
    let (h, t) = (v[0], v[n - 1]);
    if js::hypot(h.x - t.x, h.y - t.y) <= tol {
        return out;
    }
    let last = &recent[ch.parts[ch.parts.len() - 1]];
    let (layer, color) = (last.layer.clone(), last.color.clone());
    let side = |a: P2, b: P2| Entity::with(Geo::Line(Line { x1: a.x, y1: a.y, x2: b.x, y2: b.y }), layer.clone(), color.clone());
    let one: Option<&Entity> =
        if ch.parts.len() == 1 && matches!(recent[ch.parts[0]].geo, Geo::Poly(_)) { Some(&recent[ch.parts[0]]) } else { None };
    let sgn = |x: f64| js::sign(r6(x));
    if n == 3 {
        let (u, w) = (P2::new(v[1].x - v[0].x, v[1].y - v[0].y), P2::new(v[2].x - v[1].x, v[2].y - v[1].y));
        let dot = u.x * w.x + u.y * w.y;
        let (lu, lw) = (js::hypot(u.x, u.y), js::hypot(w.x, w.y));
        if lu < 1e-9 || lw < 1e-9 || dot.abs() / (lu * lw) > 0.01 {
            return out;
        }
        let p4 = P2::new(v[0].x + w.x, v[0].y + w.y);
        let ghosts = vec![side(t, p4), side(p4, h)];
        if let Some(one) = one
            && let Geo::Poly(pl) = &one.geo
        {
            let mut pts = pl.pts.clone();
            pts.push(Vertex::new(p4.x, p4.y, 0.0));
            let mut upd = one.clone();
            upd.geo = Geo::Poly(Poly { pts, closed: Some(true) });
            let mut s = Suggestion::new("close", 14.0, ghosts, Vec::new(), vec![(one.id.unwrap_or(0), upd)]);
            s.sides = Some(2.0);
            out.push(s);
        } else {
            let mut s = Suggestion::new("close", 14.0, ghosts.clone(), ghosts, Vec::new());
            s.sides = Some(2.0);
            out.push(s);
        }
        return out;
    }
    if n >= 4 {
        let mut sign = 0.0;
        for i in 1..n - 1 {
            let c = sgn(cross(v[i - 1], v[i], v[i + 1]));
            if c != 0.0 && sign != 0.0 && c != sign {
                return out;
            }
            if c != 0.0 {
                sign = c;
            }
        }
        let cc = sgn(cross(v[n - 2], t, h));
        let c0 = sgn(cross(t, h, v[1]));
        if (cc != 0.0 && sign != 0.0 && cc != sign) || (c0 != 0.0 && sign != 0.0 && c0 != sign) {
            return out;
        }
        for i in 0..n - 1 {
            if i == 0 || i + 1 == n - 1 {
                continue;
            }
            if segs_cross(t, h, v[i], v[i + 1]) {
                return out;
            }
        }
        if let Some(one) = one
            && let Geo::Poly(pl) = &one.geo
        {
            let mut upd = one.clone();
            upd.geo = Geo::Poly(Poly { pts: pl.pts.clone(), closed: Some(true) });
            let mut s = Suggestion::new("close", 13.0, vec![side(t, h)], Vec::new(), vec![(one.id.unwrap_or(0), upd)]);
            s.sides = Some(1.0);
            out.push(s);
        } else {
            let mut s = Suggestion::new("close", 13.0, vec![side(t, h)], vec![side(t, h)], Vec::new());
            s.sides = Some(1.0);
            out.push(s);
        }
    }
    out
}

// ---- the list ----

fn round_nums(v: &Value) -> Value {
    match v {
        Value::Number(n) => n.as_f64().map_or_else(|| v.clone(), |f| cc_cad::entity::num(r6(f))),
        // the entity model's non-finite numbers are "$NaN" / "$Inf" / "$-Inf"; JSON.stringify writes them as null
        Value::String(t) if matches!(t.as_str(), "$NaN" | "$Inf" | "$-Inf") => Value::Null,
        Value::Array(a) => Value::Array(a.iter().map(round_nums).collect()),
        Value::Object(m) => Value::Object(m.iter().map(|(k, x)| (k.clone(), round_nums(x))).collect()),
        _ => v.clone(),
    }
}
fn ghost_json(g: &Entity) -> String {
    str_of(&round_nums(&g.to_value()))
}

/// `suggestionsFor(doc, { recent })`.
pub fn suggestions_for(recent: &[Entity]) -> Vec<Suggestion> {
    if recent.is_empty() {
        return Vec::new();
    }
    let mut by_layer: Vec<(Option<String>, Vec<Entity>)> = Vec::new();
    for e in recent {
        match by_layer.iter_mut().find(|(l, _)| *l == e.layer) {
            Some((_, v)) => v.push(e.clone()),
            None => by_layer.push((e.layer.clone(), vec![e.clone()])),
        }
    }
    let mut groups: Vec<Vec<Entity>> =
        if by_layer.len() > 1 { by_layer.into_iter().map(|(_, v)| v).collect() } else { vec![recent.to_vec()] };
    if groups.len() > 1 {
        groups.push(recent.to_vec());
    }
    let mut seen: HashSet<String> = HashSet::new();
    let mut list: Vec<Suggestion> = Vec::new();
    for part in &groups {
        let mut all = stairs(part);
        all.extend(closers(part));
        all.extend(repeats(part));
        for s in all {
            let k = format!("{}{}", s.kind, str_of(&Value::Array(s.ghosts.iter().map(|g| round_nums(&g.to_value())).collect())));
            if seen.insert(k) {
                list.push(s);
            }
        }
    }
    for s in &mut list {
        s.bbox = box_of(&s.ghosts);
        s.key = format!("{}:{}", s.kind, s.ghosts.iter().map(ghost_json).collect::<Vec<_>>().join("|"));
    }
    let mut list: Vec<Suggestion> = list.into_iter().filter(|s| s.bbox.is_some()).collect();
    list.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
    list
}

/// `pickSuggestion(list, cursor, reach, dismissed)`: the nearest one within `reach` of the cursor (an index into `list`).
pub fn pick_suggestion(list: &[Suggestion], cursor: P2, reach: f64, dismissed: Option<&HashSet<String>>) -> Option<usize> {
    let (mut best, mut best_d) = (None, f64::INFINITY);
    for (i, s) in list.iter().enumerate() {
        if dismissed.is_some_and(|d| d.contains(&s.key)) {
            continue;
        }
        let Some(b) = s.bbox else { continue };
        let dx = js::max(js::max(b.x0 - cursor.x, 0.0), cursor.x - b.x1);
        let dy = js::max(js::max(b.y0 - cursor.y, 0.0), cursor.y - b.y1);
        let d = js::hypot(dx, dy);
        if d <= reach && d - s.score * 1e-6 < best_d {
            best = Some(i);
            best_d = d;
        }
    }
    best
}

/// `applySuggestion(doc, s, label)`: one undo step; the ids added.
pub fn apply_suggestion(doc: &mut Doc, s: &Suggestion, label: &str) -> Result<Vec<u64>, DocError> {
    doc.change(label, |d| {
        let mut ids = Vec::new();
        for (id, e) in &s.updates {
            d.update(*id, e.clone())?;
        }
        for e in &s.adds {
            ids.push(d.add(e.clone())?.id.unwrap_or(0));
        }
        Ok(ids)
    })
}

/// The class's counters (the JS also sums milliseconds).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub finds: u64,
    pub moves: u64,
}

/// `class Autocomplete`.
#[derive(Clone, Debug)]
pub struct Autocomplete {
    pub list: Vec<Suggestion>,
    at: Option<String>,
    pub dismissed: HashSet<String>,
    dismissed_at: Option<String>,
    shown: Option<usize>,
    pub stats: Stats,
    pub on: bool,
}
impl Default for Autocomplete {
    fn default() -> Self {
        Autocomplete {
            list: Vec::new(),
            at: None,
            dismissed: HashSet::new(),
            dismissed_at: None,
            shown: None,
            stats: Stats::default(),
            on: true,
        }
    }
}
impl Autocomplete {
    pub fn new() -> Self {
        Self::default()
    }
    /// Patterns for the drawing as it is now (cached until it changes).
    pub fn suggestions(&mut self, doc: &Doc) -> &[Suggestion] {
        let stamp = format!("{}:{:?}:{}", doc.version, doc.space, doc.next_id);
        if self.at.as_deref() != Some(&stamp) {
            self.list = if self.on { suggestions_for(&recent_entities(doc, LOOK_IDS, LOOK_ENTS)) } else { Vec::new() };
            self.at = Some(stamp.clone());
            self.shown = None;
            if self.dismissed_at.as_deref() != Some(&stamp) {
                self.dismissed.clear();
                self.dismissed_at = Some(stamp);
            }
            self.stats.finds += 1;
        }
        &self.list
    }
    /// The ghosts to draw for a cursor (preview entities marked `ghost`), or none.
    pub fn preview(&mut self, doc: &Doc, cursor: Option<P2>, reach: f64) -> Vec<Entity> {
        self.suggestions(doc);
        let pick = if self.on { cursor.and_then(|c| pick_suggestion(&self.list, c, reach, Some(&self.dismissed))) } else { None };
        self.stats.moves += 1;
        self.shown = pick;
        match pick.and_then(|i| self.list.get(i)) {
            None => Vec::new(),
            Some(s) => s
                .ghosts
                .iter()
                .map(|g| {
                    let mut o = g.clone();
                    o.extra.insert("ghost".into(), Value::Bool(true));
                    o
                })
                .collect(),
        }
    }
    /// The suggestion being shown.
    pub fn current(&self) -> Option<&Suggestion> {
        self.shown.and_then(|i| self.list.get(i))
    }
    /// `accept(label)`: apply the shown suggestion -> it and the ids added.
    pub fn accept(&mut self, doc: &mut Doc, label: &str) -> Option<(Suggestion, Vec<u64>)> {
        let s = self.current()?.clone();
        let ids = apply_suggestion(doc, &s, label).ok()?;
        self.shown = None;
        self.at = None;
        Some((s, ids))
    }
    /// `dismiss()`.
    pub fn dismiss(&mut self) -> bool {
        let Some(s) = self.current() else { return false };
        let key = s.key.clone();
        self.dismissed.insert(key);
        self.dismissed_at = self.at.clone();
        self.shown = None;
        true
    }
    /// `forget()`.
    pub fn forget(&mut self) {
        self.at = None;
        self.shown = None;
        self.dismissed.clear();
    }
}

/// `nextPoint(pts)`'s `{ x, y, kind }`.
#[derive(Clone, Debug, PartialEq)]
pub struct NextPoint {
    pub x: f64,
    pub y: f64,
    pub kind: &'static str,
}

/// `nextPoint(pts)`: the next point of a LINE or PLINE that is running, from the points picked so far (oldest first).
pub fn next_point(pts: &[P2]) -> Option<NextPoint> {
    let n = pts.len();
    if n < 3 {
        return None;
    }
    let v: Vec<P2> = (0..n - 1).map(|i| P2::new(pts[i + 1].x - pts[i].x, pts[i + 1].y - pts[i].y)).collect();
    if v.iter().any(|q| js::hypot(q.x, q.y) < 1e-9) {
        return None;
    }
    let len = js::max_of(v.iter().map(|q| js::hypot(q.x, q.y)));
    let tol = js::max(1e-6, len * 0.002);
    let last = pts[n - 1];
    let near = |a: P2, b: P2| js::hypot(a.x - b.x, a.y - b.y) <= tol;
    let at = |d: P2, kind: &'static str| NextPoint { x: last.x + d.x, y: last.y + d.y, kind };
    let m = v.len();
    if m >= 3 && near(v[m - 1], v[m - 3]) && !near(v[m - 1], v[m - 2]) {
        return Some(at(v[m - 2], "stair"));
    }
    let dot = |a: P2, b: P2| a.x * b.x + a.y * b.y;
    let mag = |a: P2| js::hypot(a.x, a.y);
    let square = |a: P2, b: P2| dot(a, b).abs() <= 0.002 * mag(a) * mag(b);
    if n == 3 && square(v[0], v[1]) {
        return Some(NextPoint { x: pts[0].x + v[1].x, y: pts[0].y + v[1].y, kind: "rect" });
    }
    if n == 4 && square(v[0], v[1]) && square(v[1], v[2]) && near(v[2], P2::new(-v[0].x, -v[0].y)) {
        return Some(NextPoint { x: pts[0].x, y: pts[0].y, kind: "close" });
    }
    if m >= 2 && near(v[m - 1], v[m - 2]) {
        return Some(at(v[m - 1], "repeat"));
    }
    if n >= 4 {
        let mut sign = 0.0;
        for i in 1..m {
            let c = js::sign(r6(v[i - 1].x * v[i].y - v[i - 1].y * v[i].x));
            if c != 0.0 && sign != 0.0 && c != sign {
                return None;
            }
            if c != 0.0 {
                sign = c;
            }
        }
        let (a, b) = (last, pts[0]);
        for i in 1..n - 2 {
            if segs_cross(a, b, pts[i], pts[i + 1]) {
                return None;
            }
        }
        let cl = P2::new(b.x - a.x, b.y - a.y);
        let c1 = js::sign(r6(v[m - 1].x * cl.y - v[m - 1].y * cl.x));
        let c2 = js::sign(r6(cl.x * v[0].y - cl.y * v[0].x));
        if (sign != 0.0 && c1 != 0.0 && c1 != sign) || (sign != 0.0 && c2 != 0.0 && c2 != sign) {
            return None;
        }
        return Some(NextPoint { x: b.x, y: b.y, kind: "close" });
    }
    None
}
