//! asm-order.js (0.17.0): the build order of an assembly: the parts that stand alone. `span_along`, `box_of`, `boxes_of`, `cmp_name`,
//! `stacks_of`, `head_direction`, `stored_order`, `reconcile`, `frames`, `out_of_order`, `pull_of`, `walk_offsets`.
//!
//! Not ported (they stand on modules that are not in the tree): `buildOrder` (asm-fasteners.js `findFasteners`, fastener-stack.js
//! `measureStack` / `roundsOf` / `roundsOnLine` / `worldRound`, assembly.js `interference`), `fastenerMap` (`findFasteners`),
//! `measuredPieces` (`roundsOnLine`, `measureStack`) and `axisOf` (`roundsOf`, `worldRound`).
//!
//! `cmp_name` is `String(a).localeCompare(String(b), 'en', { numeric: true })`: digit runs by value, then base letters without case, then
//! lower case before upper case; spaces and the ASCII punctuation come before digits in the CLDR root order. Accents and non-ASCII letters
//! are compared by their lower-case form only.

use crate::js;
use crate::jv;
use crate::omap::OMap;
use crate::vec::{M4, V3, add, apply_mat, dot, len, mul, sub};
use serde_json::{Map, Value, json};
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

/// `UP`.
pub const UP: V3 = [0.0, 1.0, 0.0];
/// `TOL`.
pub const TOL: f64 = 0.05;

/// A box `{ min, max }`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Box3 {
    pub min: V3,
    pub max: V3,
}
impl Box3 {
    pub fn to_json(&self) -> Value {
        json!({"min": jv::pt3(self.min), "max": jv::pt3(self.max)})
    }
    fn union(&self, b: &Box3) -> Box3 {
        let mut o = *self;
        for c in 0..3 {
            o.min[c] = js::min(self.min[c], b.min[c]);
            o.max[c] = js::max(self.max[c], b.max[c]);
        }
        o
    }
}

fn corner(b: &Box3, k: usize) -> V3 {
    [
        if k & 1 != 0 { b.max[0] } else { b.min[0] },
        if k & 2 != 0 { b.max[1] } else { b.min[1] },
        if k & 4 != 0 { b.max[2] } else { b.min[2] },
    ]
}

/// `boxOf(build, W)`: the build's bounding box in the world (a point at W's origin when the build has none).
pub fn box_of(bbox: Option<Box3>, w: &M4) -> Box3 {
    match bbox {
        None => {
            let p = [w[12], w[13], w[14]];
            Box3 { min: p, max: p }
        }
        Some(b) => {
            let pts: Vec<V3> = (0..8).map(|k| apply_mat(w, corner(&b, k))).collect();
            let mut o = Box3 { min: [f64::INFINITY; 3], max: [f64::NEG_INFINITY; 3] };
            for c in 0..3 {
                o.min[c] = js::min_of(pts.iter().map(|p| p[c]));
                o.max[c] = js::max_of(pts.iter().map(|p| p[c]));
            }
            o
        }
    }
}

fn v3_of(v: Option<&Value>) -> Option<V3> {
    let a = v?.as_array()?;
    Some([jv::as_num(a.first())?, jv::as_num(a.get(1))?, jv::as_num(a.get(2))?])
}

/// `boxesOf(asm, builds, world)`: instance id → its box. `builds` maps a part id to its build (`stats.bbox`); `world` is the placed
/// matrices; an instance without one is placed by its own `place`.
pub fn boxes_of(asm: &Value, builds: &HashMap<String, Value>, world: &HashMap<String, M4>) -> OMap<Box3> {
    let mut out = OMap::new();
    for i in jv::arr(asm.get("instances")) {
        let id = js::str_of(i.get("id"));
        let bbox = builds
            .get(&js::str_of(i.get("part")))
            .and_then(|b| b.get("stats"))
            .and_then(|s| s.get("bbox"))
            .filter(|b| jv::truthy(Some(b)))
            .and_then(|b| Some(Box3 { min: v3_of(b.get("min"))?, max: v3_of(b.get("max"))? }));
        let w: M4 = world.get(&id).copied().or_else(|| m4_of(i.get("place"))).unwrap_or([f64::NAN; 16]);
        out.set(&id, box_of(bbox, &w));
    }
    out
}
fn m4_of(v: Option<&Value>) -> Option<M4> {
    let a = v?.as_array()?;
    let mut m = [f64::NAN; 16];
    for (k, slot) in m.iter_mut().enumerate() {
        *slot = jv::as_num(a.get(k)).unwrap_or(f64::NAN);
    }
    Some(m)
}

/// `spanAlong(box, d)`: the extent of a box along the unit vector d: [lo, hi].
pub fn span_along(b: &Box3, d: V3) -> [f64; 2] {
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for k in 0..8 {
        let x = dot(corner(b, k), d);
        lo = js::min(lo, x);
        hi = js::max(hi, x);
    }
    [lo, hi]
}

fn collation_class(c: char) -> (u8, u32) {
    const PUNCT: &str = "_-,;:!?.'\"()[]{}@*/\\&#%`^+<=>|~$";
    if c.is_whitespace() {
        (0, 0)
    } else if let Some(p) = PUNCT.find(c) {
        (1, u32::try_from(p).unwrap_or(0))
    } else if c.is_ascii_digit() {
        (2, c as u32)
    } else if c.is_alphabetic() {
        (3, c.to_lowercase().next().map_or(c as u32, |l| l as u32))
    } else {
        (1, 1000 + c as u32)
    }
}
/// One element of a name for the primary comparison: a run of digits (by value) or one other character.
enum Elem {
    Num(String),
    Ch(char),
}
fn elems(s: &str) -> Vec<Elem> {
    let mut out: Vec<Elem> = Vec::new();
    for c in s.chars() {
        if c.is_ascii_digit() {
            if let Some(Elem::Num(n)) = out.last_mut() {
                n.push(c);
                continue;
            }
            out.push(Elem::Num(c.to_string()));
        } else {
            out.push(Elem::Ch(c));
        }
    }
    out
}
/// `cmpName(a, b)`.
pub fn cmp_name(a: &str, b: &str) -> Ordering {
    let (ea, eb) = (elems(a), elems(b));
    for (x, y) in ea.iter().zip(eb.iter()) {
        let o = match (x, y) {
            (Elem::Num(p), Elem::Num(q)) => {
                let (p, q) = (p.trim_start_matches('0'), q.trim_start_matches('0'));
                p.len().cmp(&q.len()).then_with(|| p.cmp(q))
            }
            (Elem::Num(_), Elem::Ch(c)) => (2u8, 0u32).cmp(&collation_class(*c)),
            (Elem::Ch(c), Elem::Num(_)) => collation_class(*c).cmp(&(2u8, 0u32)),
            (Elem::Ch(p), Elem::Ch(q)) => collation_class(*p).cmp(&collation_class(*q)),
        };
        if o != Ordering::Equal {
            return o;
        }
    }
    ea.len().cmp(&eb.len()).then_with(|| {
        // tertiary: lower case before upper case
        for (p, q) in a.chars().zip(b.chars()) {
            if p != q {
                let (lp, lq) = (p.is_lowercase(), q.is_lowercase());
                if lp != lq {
                    return if lp { Ordering::Less } else { Ordering::Greater };
                }
            }
        }
        Ordering::Equal
    })
}

/// A fastener's line in the world, as `stacksOf` reads it: its origin, unit direction and box.
#[derive(Clone, Copy, Debug)]
pub struct Axis {
    pub o: V3,
    pub d: V3,
    pub r: f64,
    pub box3: Box3,
}

/// `offLine(p, o, d)`: the distance of p from the line.
pub fn off_line(p: V3, o: V3, d: V3) -> f64 {
    let v = sub(p, o);
    len(sub(v, mul(d, dot(v, d))))
}

/// `stacksOf(asm, ids, axes)`: fasteners that sit on one line and touch one another, or are joined to one another → arrays of ids.
pub fn stacks_of(asm: &Value, ids: &[String], axes: &HashMap<String, Axis>) -> Vec<Vec<String>> {
    let mut root: OMap<String> = OMap::new();
    for i in ids {
        root.set(i, i.clone());
    }
    fn find(root: &OMap<String>, i: &str) -> String {
        let mut cur = i.to_string();
        for _ in 0..root.len().saturating_add(2) {
            match root.get(&cur) {
                Some(n) if *n != cur => cur = n.clone(),
                _ => break,
            }
        }
        cur
    }
    let join = |root: &mut OMap<String>, a: &str, b: &str| {
        let (ra, rb) = (find(root, a), find(root, b));
        root.set(&ra, rb);
    };
    for j in jv::arr(asm.get("joints")) {
        let (a, b) = (js::str_of(j.get("a").and_then(|x| x.get("inst"))), js::str_of(j.get("b").and_then(|x| x.get("inst"))));
        if root.has(&a) && root.has(&b) {
            join(&mut root, &a, &b);
        }
    }
    for x in 0..ids.len() {
        for y in x.saturating_add(1)..ids.len() {
            let (Some(ix), Some(iy)) = (ids.get(x), ids.get(y)) else { continue };
            let (Some(a), Some(b)) = (axes.get(ix), axes.get(iy)) else { continue };
            if js::abs(dot(a.d, b.d)) < 1.0 - 1e-6 || off_line(b.o, a.o, a.d) > TOL {
                continue;
            }
            let [a0, a1] = span_along(&a.box3, a.d);
            let [b0, b1] = span_along(&b.box3, a.d);
            // a screw reaches its nut through the pieces between them: the same line and overlapping or touching extents
            if b0 <= a1 + TOL && b1 >= a0 - TOL {
                join(&mut root, ix, iy);
            }
        }
    }
    let mut out: OMap<Vec<String>> = OMap::new();
    for i in ids {
        let r = find(&root, i);
        if let Some(l) = out.get_mut(&r) {
            l.push(i.clone());
        } else {
            out.set(&r, vec![i.clone()]);
        }
    }
    out.into_items().into_iter().map(|(_, v)| v).collect()
}

/// `headDirection(build, W, ax)`: unit vector along the fastener's line toward its wider end (a screw's head). `positions` is the build's
/// mesh, three numbers a vertex.
pub fn head_direction(positions: &[f64], w: &M4, o: V3, d: V3) -> V3 {
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    let mut pts: Vec<[f64; 2]> = Vec::new();
    for p in positions.chunks_exact(3) {
        let q = apply_mat(w, [p[0], p[1], p[2]]);
        let h = dot(sub(q, o), d);
        pts.push([h, off_line(q, o, d)]);
        lo = js::min(lo, h);
        hi = js::max(hi, h);
    }
    let eps = (hi - lo) * 0.02 + 1e-6;
    let wide = |at: f64| js::max_of(std::iter::once(0.0).chain(pts.iter().filter(|p| js::abs(p[0] - at) <= eps).map(|p| p[1])));
    if wide(hi) >= wide(lo) { d } else { mul(d, -1.0) }
}

fn strings(v: Option<&Value>) -> Vec<Value> {
    jv::arr(v).to_vec()
}
fn flag(s: &Value, k: &str) -> bool {
    jv::truthy(s.get(k))
}

/// `storedOrder(steps)`: the order as it is kept in the file.
pub fn stored_order(steps: &[Value]) -> Value {
    let list: Vec<Value> = steps
        .iter()
        .map(|s| {
            let mut o = Map::new();
            o.insert("adds".into(), Value::Array(strings(s.get("adds"))));
            o.insert(
                "fasteners".into(),
                Value::Array(jv::arr(s.get("fasteners")).iter().map(|f| f.get("inst").cloned().unwrap_or(Value::Null)).collect()),
            );
            for k in ["sub", "loose", "title", "note", "how"] {
                if flag(s, k) {
                    o.insert(k.into(), if k == "loose" { Value::Bool(true) } else { s.get(k).cloned().unwrap_or(Value::Null) });
                }
            }
            Value::Object(o)
        })
        .collect();
    json!({"edited": true, "steps": list})
}

fn merged(base: &Value, extra: Vec<(&str, Value)>) -> Value {
    let mut o = base.as_object().cloned().unwrap_or_default();
    for (k, v) in extra {
        o.insert(k.to_string(), v);
    }
    Value::Object(o)
}

/// `reconcile(saved, fresh, asm)`: the kept order with the parts as they are now: removed ones drop out, new ones go at the end →
/// `{ steps, added, removed }`. `fresh.info` is an object keyed by instance id.
pub fn reconcile(saved: &Value, fresh: &Value, asm: &Value) -> Value {
    let info = fresh.get("info").and_then(Value::as_object);
    let info_of = |id: &str| info.and_then(|m| m.get(id));
    let fresh_steps = jv::arr(fresh.get("steps"));
    let mut have: HashSet<String> = info.map(|m| m.keys().cloned().collect()).unwrap_or_default();
    let mut sub_step: OMap<&Value> = OMap::new();
    for s in fresh_steps.iter().filter(|s| flag(s, "sub")) {
        sub_step.set(&js::str_of(s.get("sub")), s);
    }
    for s in fresh_steps.iter().filter(|s| flag(s, "sub")) {
        for id in jv::arr(s.get("adds")) {
            have.insert(js::str_of(Some(id)));
        }
    }
    let mut taken: HashSet<String> = HashSet::new();
    let mut removed = 0usize;
    let mut steps: Vec<Value> = Vec::new();
    let mark = |id: &Value, have: &HashSet<String>, taken: &mut HashSet<String>| -> bool {
        let k = js::str_of(Some(id));
        if have.contains(&k) && !taken.contains(&k) {
            taken.insert(k);
            true
        } else {
            false
        }
    };
    for s in jv::arr(saved.get("steps")) {
        let mut extra: Vec<(&str, Value)> = Vec::new();
        for k in ["title", "note", "how"] {
            if flag(s, k) {
                extra.push((k, s.get(k).cloned().unwrap_or(Value::Null)));
            }
        }
        for id in jv::arr(s.get("adds")).iter().chain(jv::arr(s.get("fasteners")).iter()) {
            if !jv::arr(asm.get("instances")).iter().any(|i| jv::strict_eq(i.get("id"), Some(id))) {
                removed = removed.saturating_add(1);
            }
        }
        if flag(s, "sub")
            && let Some(now) = sub_step.get(&js::str_of(s.get("sub")))
        {
            for id in jv::arr(now.get("adds")) {
                taken.insert(js::str_of(Some(id)));
            }
            let mut fasteners: Vec<Value> = Vec::new();
            for id in jv::arr(s.get("fasteners")) {
                if mark(id, &have, &mut taken)
                    && let Some(f) = info_of(&js::str_of(Some(id))).filter(|f| jv::truthy(Some(f)))
                {
                    fasteners.push(f.clone());
                }
            }
            let mut base = merged(now, vec![("fasteners", Value::Array(fasteners))]);
            for (k, v) in extra {
                jv::set(&mut base, k, v);
            }
            steps.push(base);
            continue;
        }
        let adds: Vec<Value> = jv::arr(s.get("adds")).iter().filter(|id| mark(id, &have, &mut taken)).cloned().collect();
        let fasteners: Vec<Value> = jv::arr(s.get("fasteners"))
            .iter()
            .filter(|id| mark(id, &have, &mut taken))
            .map(|id| {
                let fallback = json!({"inst": id, "out": jv::pt3(UP), "len": 1});
                let base = info_of(&js::str_of(Some(id))).filter(|f| jv::truthy(Some(f))).unwrap_or(&fallback);
                merged(base, vec![("inst", id.clone())])
            })
            .collect();
        if adds.is_empty() && fasteners.is_empty() {
            continue;
        }
        let at = adds.first().and_then(|a| info_of(&js::str_of(Some(a))));
        let mut dirs = Map::new();
        for id in &adds {
            if let Some(d) = info_of(&js::str_of(Some(id))).and_then(|i| i.get("dir")).filter(|d| jv::truthy(Some(d))) {
                dirs.insert(js::str_of(Some(id)), d.clone());
            }
        }
        let mut st = json!({"adds": adds, "fasteners": fasteners,
            "onto": at.and_then(|a| a.get("onto")).filter(|o| jv::truthy(Some(o))).cloned().unwrap_or(Value::Null),
            "dir": at.and_then(|a| a.get("dir")).filter(|o| jv::truthy(Some(o))).cloned().unwrap_or_else(|| json!([0, -1, 0])),
            "dirs": dirs});
        if flag(s, "loose") {
            jv::set(&mut st, "loose", true.into());
        }
        if at.is_some_and(|a| flag(a, "guess")) {
            jv::set(&mut st, "guess", true.into());
        }
        for (k, v) in extra {
            jv::set(&mut st, k, v);
        }
        steps.push(st);
    }
    // what is new since: the fresh steps, cut down to the new pieces
    let mut added = 0usize;
    for s in fresh_steps {
        let adds: Vec<Value> = if flag(s, "sub") {
            if jv::arr(s.get("adds")).iter().all(|id| !taken.contains(&js::str_of(Some(id)))) { strings(s.get("adds")) } else { Vec::new() }
        } else {
            jv::arr(s.get("adds")).iter().filter(|id| !taken.contains(&js::str_of(Some(id)))).cloned().collect()
        };
        let fasteners: Vec<Value> =
            jv::arr(s.get("fasteners")).iter().filter(|f| !taken.contains(&js::str_of(f.get("inst")))).cloned().collect();
        if adds.is_empty() && fasteners.is_empty() {
            continue;
        }
        let names: Vec<String> =
            adds.iter().map(|a| js::str_of(Some(a))).chain(fasteners.iter().map(|f| js::str_of(f.get("inst")))).collect();
        added = added.saturating_add(names.len());
        taken.extend(names);
        steps.push(merged(s, vec![("adds", Value::Array(adds)), ("fasteners", Value::Array(fasteners)), ("added", Value::Bool(true))]));
    }
    json!({"steps": steps, "added": added, "removed": removed})
}

/// `frames(steps)`: the steps in the order they are walked: a sub-assembly's own steps first, then the step that puts it on.
pub fn frames(steps: &[Value]) -> Vec<Value> {
    fn walk(list: &[Value], depth: usize, top: Option<usize>, sub: &Value, out: &mut Vec<Value>) {
        if depth > 5000 {
            return;
        }
        let mut before: Vec<Value> = Vec::new();
        for (k, s) in list.iter().enumerate() {
            let t = top.unwrap_or(k);
            if flag(s, "sub") {
                walk(jv::arr(s.get("inner")), depth.saturating_add(1), Some(t), s.get("sub").unwrap_or(&Value::Null), out);
            }
            out.push(json!({"step": s, "top": t, "inner": depth > 0, "sub": sub, "depth": depth, "prior": before}));
            before.extend(strings(s.get("adds")));
            before.extend(jv::arr(s.get("fasteners")).iter().map(|f| f.get("inst").cloned().unwrap_or(Value::Null)));
        }
    }
    let mut out = Vec::new();
    walk(steps, 0, None, &Value::Null, &mut out);
    out
}

/// `outOfOrder(steps)`: warnings for a changed order: a step that comes before the piece it sits on → `[{ step, onto }]`.
pub fn out_of_order(steps: &[Value]) -> Vec<Value> {
    let mut at: OMap<usize> = OMap::new();
    for (k, s) in steps.iter().enumerate() {
        for id in jv::arr(s.get("adds")) {
            at.set(&js::str_of(Some(id)), k);
        }
    }
    let mut out = Vec::new();
    for (k, s) in steps.iter().enumerate() {
        if let Some(onto) = s.get("onto").filter(|o| jv::truthy(Some(o)))
            && let Some(&a) = at.get(&js::str_of(Some(onto)))
            && a > k
        {
            out.push(json!({"step": k, "onto": onto}));
        }
    }
    out
}

/// `pullOf(box, dir)`: how far a piece is drawn pulled out.
pub fn pull_of(b: &Box3, dir: V3) -> f64 {
    let [lo, hi] = span_along(b, dir);
    let size = len(sub(b.max, b.min));
    1.25 * (hi - lo) + size * 0.05
}

/// `walkOffsets(step, boxes, t)`: where the step's pieces are drawn at t (0 = pulled out, 1 = in place) → instance → offset.
pub fn walk_offsets(step: &Value, boxes: &HashMap<String, Box3>, t: f64) -> OMap<V3> {
    let mut out: OMap<V3> = OMap::new();
    let (adds, fasteners) = (jv::arr(step.get("adds")), jv::arr(step.get("fasteners")));
    let (has_f, has_p) = (!fasteners.is_empty(), !adds.is_empty());
    let split = if has_f && has_p {
        0.6
    } else if has_p {
        1.0
    } else {
        0.0
    };
    let p = if split != 0.0 { js::min(1.0, t / split) } else { 1.0 };
    let f = if split < 1.0 { js::max(0.0, js::min(1.0, (t - split) / (1.0 - split))) } else { 0.0 };
    let all: Vec<&Box3> = adds.iter().filter_map(|id| boxes.get(&js::str_of(Some(id)))).collect();
    let dir_of = |id: &str| -> V3 {
        step.get("dirs")
            .and_then(|d| d.get(id))
            .filter(|d| jv::truthy(Some(d)))
            .and_then(|d| v3_of(Some(d)))
            .or_else(|| step.get("dir").filter(|d| jv::truthy(Some(d))).and_then(|d| v3_of(Some(d))))
            .unwrap_or([0.0, -1.0, 0.0])
    };
    let sdir = step.get("dir").and_then(|d| v3_of(Some(d)));
    let mut shared: Option<V3> = None;
    if flag(step, "sub")
        && let Some(first) = all.first()
        && let Some(d) = sdir
    {
        let b = all.iter().skip(1).fold(**first, |a, b| a.union(b));
        shared = Some(mul(d, -pull_of(&b, d) * (1.0 - p)));
    }
    let mut pieces: Vec<V3> = Vec::new();
    for id in adds {
        let key = js::str_of(Some(id));
        let Some(b) = boxes.get(&key) else { continue };
        let dir = dir_of(&key);
        let o = shared.unwrap_or_else(|| mul(dir, -pull_of(b, dir) * (1.0 - p)));
        out.set(&key, o);
        pieces.push(o);
    }
    for x in fasteners {
        let key = js::str_of(x.get("inst"));
        let Some(b) = boxes.get(&key) else { continue };
        let Some(outd) = v3_of(x.get("out")) else { continue };
        let own = mul(outd, pull_of(b, outd) * (1.0 - f));
        // it rides above the piece it goes through, when that piece comes from the same side
        let ride = pieces.iter().find(|o| dot(**o, outd) > 1e-9);
        out.set(&key, ride.map_or(own, |r| add(own, *r)));
    }
    out
}
