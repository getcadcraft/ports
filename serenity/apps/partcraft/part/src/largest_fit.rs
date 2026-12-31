//! largest-fit.js (0.17.0, MW.1712 / MW.1766): a fillet or chamfer too large for the part is refused, and this finds the
//! largest size that fits. Pure: the caller gives `build(part_copy, up_to)`, the engine the person has on; nothing here
//! touches the live part. Also the mark for chamfers saved before this rule, the straight-edge chamfer room check, and
//! the English words of the size refusals (`largest-fit-words.js`, used until their keys are in the language files).
//!
//! `largestThatFits` is `async` in the JS only because the engine is; here `build` is a plain closure. The JS result's
//! `ms` (the clock) is not carried: it measures time, not the answer.

use crate::i18n::{F, fill, has, t};
use crate::js;
use crate::jv;
use crate::kernel_checks::{FeatureError, RoundRow};
use crate::vec::{V3, dot, norm, sub};
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};

/// Refusal codes a FeatureError may carry in info.code when a SIZE does not fit.
pub const SIZE_CODES: [&str; 7] =
    ["round_no_fit", "chamfer_no_fit", "rim_no_fit", "rim_shared", "shell_no_fit", "offset_no_fit", "move_no_fit"];
/// MW.1766: the features the search takes.
pub const SIZE_FEATURES: [&str; 5] = ["fillet", "chamfer", "shell", "offsetface", "moveface"];

/// `FIT_WORDS`: the English words of MW.1712.
pub const FIT_WORDS: [(&str, &str); 15] = [
    (
        "kernel.mesh.chamfer_too_big",
        "A {size} mm chamfer does not fit here: the face beside the edge is only {room} mm wide. The largest distance that works is {max} mm.",
    ),
    (
        "kernel.mesh.chamfer_too_big_two",
        "A {size} mm chamfer on both edges does not fit: the face between them is only {room} mm wide. The largest distance that works is {max} mm.",
    ),
    ("kernel.mesh.chamfer_old", "This chamfer is larger than its face: built as before. Edit the size to correct it."),
    ("kernel.mesh.fillet_old", "This round is larger than its face: built as before. Edit the size to correct it."),
    ("fit.button", "Use the largest that fits"),
    ("fit.button_param", "Set parameter {name} to {value}"),
    ("fit.searching", "Looking for the largest size that fits…"),
    ("fit.stop", "Stop"),
    ("fit.done", "Largest that fits: {value}"),
    ("fit.done_param", "Largest that fits: {value}. Parameter {name} was set."),
    ("fit.none", "No size fits here: check the picked edges."),
    ("fit.stopped", "Search stopped. Nothing was changed."),
    ("fit.equation", "Largest that fits: {value}. An equation sets this size, so it was not changed."),
    ("fit.failed", "The search did not finish: {error}"),
    ("fit.undo", "Largest size that fits"),
];
/// The 16th word (kept apart so the table above stays a plain array of pairs).
pub const FIT_WALLS_NOTE: (&str, &str) = ("fit.walls_note", "Only the wall thickness is changed. Faces with a wall of their own keep it.");

/// `fitWords(key, vars)`: the string in the page's language, else the English above.
pub fn fit_words(key: &str, vars: &[(&str, F)]) -> String {
    if has(key) {
        return t(key, vars);
    }
    let text = FIT_WORDS.iter().chain(std::iter::once(&FIT_WALLS_NOTE)).find(|(k, _)| *k == key).map_or("", |(_, v)| *v);
    fill(text, vars)
}

fn text_of(v: Option<&Value>) -> String {
    js::str_of(v)
}

/// `chamferSizes(f)`: the sizes of a fillet or chamfer as one string.
pub fn chamfer_sizes(f: &Value) -> String {
    let nul = |k: &str| match f.get(k) {
        None | Some(Value::Null) => Value::Null,
        Some(v) => v.clone(),
    };
    let d = f.get("d").cloned().unwrap_or(Value::Null);
    let mode = if jv::truthy(f.get("mode")) { f.get("mode").cloned().unwrap_or(Value::Null) } else { json!("") };
    let list =
        json!([mode, d, nul("d2"), nul("d3"), nul("angle"), jv::truthy(f.get("flip")), nul("r"), nul("r2"), jv::truthy(f.get("swap"))]);
    list.to_string()
}

/// `oldChamfer(f)`: a chamfer saved before this rule, its sizes unchanged since.
pub fn old_chamfer(f: &Value) -> bool {
    matches!(f.get("asSaved"), Some(Value::String(s)) if *s == chamfer_sizes(f))
}

/// `chamferRoom(rows, d, round)`: a straight-edge chamfer must stay on the faces beside it, and two on opposite sides of
/// one face share its width. `d` is the chamfer's first (driving) distance. The refusal, or none when all fit.
pub fn chamfer_room(rows: &[RoundRow], d: f64, round: bool) -> Option<FeatureError> {
    let tol = 1e-9;
    let mut ratio = f64::INFINITY;
    let mut why: Option<(bool, f64, f64)> = None;
    let say = |v: f64| js::num_str(js::round(v * 100.0) / 100.0);
    for r in rows {
        if r.s > r.reach * (1.0 + tol) {
            let q = r.reach / r.s;
            if q < ratio {
                ratio = q;
                why = Some((true, r.reach, r.size));
            }
        }
    }
    for i in 0..rows.len() {
        for j in (i + 1)..rows.len() {
            let (Some(p), Some(q)) = (rows.get(i), rows.get(j)) else { continue };
            if p.face != q.face || dot(p.u, q.u) > -0.99 {
                continue;
            }
            let gap = dot(sub(q.a, p.a), p.u);
            if gap > 0.0 && p.s + q.s > gap * (1.0 + tol) {
                let k = gap / (p.s + q.s);
                if k < ratio {
                    ratio = k;
                    why = Some((false, gap, js::max(p.size, q.size)));
                }
            }
        }
    }
    let (one, room, size) = why?;
    let max = f64::floor(d * ratio * 100.0 + 1e-6) / 100.0;
    let vars = [("size", F::S(say(size))), ("room", F::S(say(room))), ("max", F::S(say(max)))];
    let (message, code) = if round {
        (t(if one { "kernel.mesh.round_too_big" } else { "kernel.mesh.round_too_big_two" }, &vars), "round_no_fit")
    } else {
        (fit_words(if one { "kernel.mesh.chamfer_too_big" } else { "kernel.mesh.chamfer_too_big_two" }, &vars), "chamfer_no_fit")
    };
    Some(FeatureError { message, info: Some(json!({ "code": code, "max": max, "ratio": ratio })) })
}

fn is_number(v: Option<&Value>) -> bool {
    matches!(v, Some(Value::Number(_)))
}

/// `sizeKeys(f)`: the fields a size search scales together by one factor; the first one is the driving value.
pub fn size_keys(f: &Value) -> Vec<&'static str> {
    let ty = f.get("type").and_then(Value::as_str).unwrap_or("");
    let mode = f.get("mode").and_then(Value::as_str).unwrap_or("");
    match ty {
        "chamfer" => {
            if mode == "corner" {
                return if jv::truthy(f.get("three")) { vec!["d", "d2", "d3"] } else { vec!["d"] };
            }
            if mode == "two" { vec!["d", "d2"] } else { vec!["d"] }
        }
        "shell" => vec!["t"],
        "offsetface" => {
            if jv::truthy(f.get("to")) {
                vec![]
            } else {
                vec!["distance"]
            }
        }
        "moveface" => {
            let dir_v = matches!(f.get("dir"), Some(Value::Object(o)) if jv::truthy(o.get("v")));
            if jv::truthy(f.get("turn")) || jv::truthy(f.get("copy")) || dir_v { vec![] } else { vec!["distance"] }
        }
        "fillet" => {
            if f.get("by").and_then(Value::as_str) == Some("width") {
                vec!["w"]
            } else if is_number(f.get("r2")) {
                vec!["r", "r2"]
            } else if f.get("d2").is_some() {
                vec!["r", "d2"]
            } else {
                vec!["r"]
            }
        }
        _ => vec![],
    }
}

/// `sizeStep(v)`: the step the search works in: 0.01 mm, or three significant figures for a size under 1 mm.
pub fn size_step(v: f64) -> f64 {
    if v >= 1.0 { 0.01 } else { 10f64.powf(f64::floor(js::log10(v)) - 2.0) }
}

/// `sizesAt(f, n, q)`: the values of every size field when the driving one is `n` steps: {r: 3.1} or {d: 4, d2: 8}. A
/// negative size stays negative (MW.1766). In the field order of `size_keys`.
pub fn sizes_at(f: &Value, n: f64, q: f64) -> Vec<(&'static str, f64)> {
    let keys = size_keys(f);
    let Some(k0) = keys.first() else { return Vec::new() };
    let first = jv::as_num(f.get(*k0)).unwrap_or(f64::NAN);
    let v = js::prec_num((if first < 0.0 { -n } else { n }) * q, 12);
    let mut out = vec![(*k0, v)];
    for k in keys.iter().skip(1) {
        let fk = jv::as_num(f.get(*k)).unwrap_or(f64::NAN);
        out.push((*k, js::fixed_num(fk * (v / first), 6)));
    }
    out
}

/// `closedMesh(mesh)`: a closed body: every edge of the triangles (welded by place) is walked as often one way as the other.
pub fn closed_mesh(mesh: Option<&Value>) -> bool {
    let p: Vec<f64> = jv::arr(mesh.and_then(|m| m.get("positions"))).iter().map(|x| jv::as_num(Some(x)).unwrap_or(f64::NAN)).collect();
    let idx: Vec<usize> =
        jv::arr(mesh.and_then(|m| m.get("indices"))).iter().map(|x| js::usize_of(js::i64_of(jv::as_num(Some(x)).unwrap_or(0.0)))).collect();
    if idx.is_empty() {
        return false;
    }
    let mut ids: HashMap<[u32; 3], i64> = HashMap::new();
    let mut at: Vec<i64> = Vec::new();
    let fr = |x: f64| {
        let y = x as f32;
        if y == 0.0 { 0u32 } else { y.to_bits() }
    };
    for c in p.chunks(3) {
        let key = [
            fr(c.first().copied().unwrap_or(f64::NAN)),
            fr(c.get(1).copied().unwrap_or(f64::NAN)),
            fr(c.get(2).copied().unwrap_or(f64::NAN)),
        ];
        let next = js::i64_of(js::f(ids.len()));
        let id = *ids.entry(key).or_insert(next);
        at.push(id);
    }
    let size = js::i64_of(js::f(ids.len()));
    let mut net: HashMap<i64, i64> = HashMap::new();
    for tri in idx.chunks(3) {
        for k in 0..3 {
            let (Some(a), Some(b)) = (tri.get(k), tri.get((k + 1) % 3)) else { continue };
            let (Some(u), Some(v)) = (at.get(*a), at.get(*b)) else { continue };
            if u == v {
                continue;
            }
            let key = if u < v { u * size + v } else { v * size + u };
            *net.entry(key).or_insert(0) += if u < v { 1 } else { -1 };
        }
    }
    net.values().all(|n| *n == 0)
}

fn point_of(v: Option<&Value>) -> Option<V3> {
    let a = v?.as_array()?;
    Some([jv::as_num(a.first()).unwrap_or(f64::NAN), jv::as_num(a.get(1)).unwrap_or(f64::NAN), jv::as_num(a.get(2)).unwrap_or(f64::NAN)])
}
/// `x.o || x.at`.
fn o_or_at(x: &Value) -> Option<V3> {
    if jv::truthy(x.get("o")) { point_of(x.get("o")) } else { point_of(x.get("at")) }
}
fn str_name(x: &Value) -> Option<&str> {
    x.get("name").and_then(Value::as_str)
}

struct Wall {
    n: V3,
    o: Option<V3>,
    t: f64,
    lo: [f64; 3],
    hi: [f64; 3],
}

/// `wallsCross(f, r)`: two walls that face away from each other, one behind the other, are thicker together than the
/// part is between them (an engine may still hand back a body for that, with the hollow crossed over).
fn walls_cross(f: &Value, r: &Value) -> bool {
    let id = js::str_of(f.get("id"));
    let faces = jv::arr(r.get("faces"));
    let mesh = r.get("mesh");
    let Some(of) = mesh.and_then(|m| m.get("triFace")).and_then(Value::as_array) else { return false };
    if !jv::truthy(mesh.and_then(|m| m.get("triFace"))) {
        return false;
    }
    let pos: Vec<f64> = jv::arr(mesh.and_then(|m| m.get("positions"))).iter().map(|x| jv::as_num(Some(x)).unwrap_or(f64::NAN)).collect();
    let idx: Vec<usize> =
        jv::arr(mesh.and_then(|m| m.get("indices"))).iter().map(|x| js::usize_of(js::i64_of(jv::as_num(Some(x)).unwrap_or(0.0)))).collect();
    let suffix = format!("~{id}");
    let inner: HashSet<&str> = faces.iter().filter_map(str_name).filter(|n| n.ends_with(&suffix)).collect();
    let mut walls: Vec<Wall> = Vec::new();
    let mut by_face: HashMap<usize, usize> = HashMap::new();
    for (i, x) in faces.iter().enumerate() {
        let Some(nn) = x.get("n").filter(|v| jv::truthy(Some(v))) else { continue };
        if x.get("type").and_then(Value::as_str) != Some("plane") {
            continue;
        }
        let named = str_name(x).map(|n| format!("{n}{suffix}"));
        if !named.as_deref().is_some_and(|n| inner.contains(n)) {
            continue;
        }
        let own = jv::arr(f.get("walls")).iter().find(|w| str_name(w) == str_name(x)).and_then(|w| w.get("t")).filter(|v| !v.is_null());
        let t = jv::as_num(own.or(f.get("t"))).unwrap_or(f64::NAN);
        by_face.insert(i, walls.len());
        walls.push(Wall {
            n: norm(point_of(Some(nn)).unwrap_or([f64::NAN; 3])),
            o: o_or_at(x),
            t,
            lo: [f64::INFINITY; 3],
            hi: [f64::NEG_INFINITY; 3],
        });
    }
    for (ti, fi) in of.iter().enumerate() {
        let fi = js::usize_of(js::i64_of(jv::as_num(Some(fi)).unwrap_or(-1.0)));
        let Some(w) = by_face.get(&fi).and_then(|k| walls.get_mut(*k)) else { continue };
        for k in 0..3 {
            for a in 0..3 {
                let v = idx.get(ti * 3 + k).and_then(|p| pos.get(p * 3 + a)).copied().unwrap_or(f64::NAN);
                if let (Some(lo), Some(hi)) = (w.lo.get_mut(a), w.hi.get_mut(a)) {
                    *lo = js::min(*lo, v);
                    *hi = js::max(*hi, v);
                }
            }
        }
    }
    for i in 0..walls.len() {
        for j in (i + 1)..walls.len() {
            let (Some(p), Some(q)) = (walls.get(i), walls.get(j)) else { continue };
            let (Some(po), Some(qo)) = (p.o, q.o) else { continue };
            if dot(p.n, q.n) > -1.0 + 1e-6 {
                continue;
            }
            let gap = dot(sub(po, qo), p.n);
            let over = (0..3).all(|a| {
                p.n.get(a).is_some_and(|v| v.abs() > 0.5)
                    || js::min(p.hi.get(a).copied().unwrap_or(f64::NAN), q.hi.get(a).copied().unwrap_or(f64::NAN))
                        - js::max(p.lo.get(a).copied().unwrap_or(f64::NAN), q.lo.get(a).copied().unwrap_or(f64::NAN))
                        > 1e-6
            });
            if gap > 1e-6 && over && p.t + q.t >= gap - 1e-9 {
                return true;
            }
        }
    }
    false
}

/// `wallsMade(f, r)`: a Shell made inner walls, and every face picked with a wall of its own has one at that thickness.
fn walls_made(f: &Value, r: &Value) -> bool {
    let id = js::str_of(f.get("id"));
    let suffix = format!("~{id}");
    let faces = jv::arr(r.get("faces"));
    let named = |n: &str| -> Vec<&Value> {
        faces.iter().filter(|x| str_name(x) == Some(n) || jv::arr(x.get("aka")).iter().any(|a| a.as_str() == Some(n))).collect()
    };
    if !faces.iter().any(|x| str_name(x).is_some_and(|n| n.ends_with(&suffix))) {
        return false;
    }
    if !jv::truthy(f.get("outward")) && walls_cross(f, r) {
        return false;
    }
    jv::arr(f.get("walls")).iter().all(|w| {
        let wname = js::str_of(w.get("name"));
        let inner = named(&format!("{wname}{suffix}"));
        if inner.is_empty() {
            return false;
        }
        let outer = named(&wname).first().copied();
        let Some(outer) = outer else { return true };
        let (Some(on), Some(oat)) = (outer.get("n").filter(|v| jv::truthy(Some(v))), o_or_at(outer)) else { return true };
        if !inner.iter().any(|x| o_or_at(x).is_some()) {
            return true;
        }
        let on = point_of(Some(on)).unwrap_or([f64::NAN; 3]);
        let wt = jv::as_num(w.get("t")).unwrap_or(f64::NAN);
        inner.iter().any(|x| o_or_at(x).is_some_and(|a| (dot(sub(a, oat), on).abs() - wt).abs() <= 0.01 + 1e-3 * wt))
    })
}

/// The regex `\.(blend|bevel)[^:]*:K(?!\d)` over one name.
fn made_name(name: &str, k: usize) -> bool {
    let want = k.to_string();
    for (p, _) in name.match_indices('.') {
        let rest = name.get(p + 1..).unwrap_or("");
        if !(rest.starts_with("blend") || rest.starts_with("bevel")) {
            continue;
        }
        let tail = rest.get(5..).unwrap_or("");
        let Some(c) = tail.find(':') else { continue };
        let after = tail.get(c + 1..).unwrap_or("");
        if let Some(more) = after.strip_prefix(want.as_str())
            && !more.chars().next().is_some_and(|ch| ch.is_ascii_digit())
        {
            return true;
        }
    }
    false
}

/// `builtTrue(part, f, r)`: did the feature build a true result: status ok and its round or bevel faces there for every
/// picked edge (or corner)? `r` is the engine's answer: `{ results: { id: { status } }, mesh, faces, krn }`.
pub fn built_true(f: &Value, r: Option<&Value>) -> bool {
    let id = js::str_of(f.get("id"));
    let res = r.and_then(|r| r.get("results")).and_then(|m| m.get(&id));
    let Some(res) = res.filter(|v| !v.is_null()) else { return false };
    if res.get("status").and_then(Value::as_str) != Some("ok") {
        return false;
    }
    let Some(r) = r else { return false };
    let ty = f.get("type").and_then(Value::as_str).unwrap_or("");
    if ty == "offsetface" || ty == "moveface" {
        return closed_mesh(r.get("mesh"));
    }
    if ty == "shell" {
        return closed_mesh(r.get("mesh")) && walls_made(f, r);
    }
    let prefix = format!("{id}.");
    let mut names: Vec<&str> = Vec::new();
    for x in jv::arr(r.get("faces")) {
        if let Some(n) = str_name(x) {
            names.push(n);
        }
        names.extend(jv::arr(x.get("aka")).iter().filter_map(Value::as_str));
    }
    names.retain(|n| n.starts_with(&prefix));
    let corner = ty == "chamfer" && f.get("mode").and_then(Value::as_str) == Some("corner");
    let list = jv::arr(if corner { f.get("corners") } else { f.get("edges") });
    if list.is_empty() {
        return names
            .iter()
            .any(|n| n.match_indices('.').any(|(p, _)| n.get(p + 1..).is_some_and(|s| s.starts_with("blend") || s.starts_with("bevel"))));
    }
    let mut seen: HashSet<String> = HashSet::new();
    list.iter().enumerate().all(|(k, reference)| {
        let key = reference.to_string();
        if !seen.insert(key) {
            return true;
        }
        names.iter().any(|n| made_name(n, k))
    })
}

fn fell_back(r: Option<&Value>) -> bool {
    jv::truthy(r.and_then(|r| r.get("krn")).and_then(|k| k.get("fallback")))
}

/// What `largestThatFits` found.
#[derive(Clone, Debug, PartialEq)]
pub enum Fit {
    /// `{ values, value }`: every size field, and the driving one.
    Found { values: Vec<(&'static str, f64)>, value: f64 },
    /// `{ reason }`: "none" | "stopped" | "gone".
    Reason(&'static str),
}

/// `{ …fit, trials }`.
#[derive(Clone, Debug, PartialEq)]
pub struct Outcome {
    pub fit: Fit,
    pub trials: usize,
}

impl Outcome {
    pub fn to_json(&self) -> Value {
        match &self.fit {
            Fit::Found { values, value } => {
                let mut o = Map::new();
                let mut vs = Map::new();
                for (k, v) in values {
                    vs.insert((*k).to_string(), jv::num(*v));
                }
                o.insert("values".into(), Value::Object(vs));
                o.insert("value".into(), jv::num(*value));
                o.insert("trials".into(), json!(self.trials));
                Value::Object(o)
            }
            Fit::Reason(r) => json!({ "reason": r, "trials": self.trials }),
        }
    }
}

/// `largestThatFits({ part, featureId, build, current, info, stopped, limit })`: the largest size for which `feature_id`
/// builds a true result. `build(copy, up_to)` answers as the kernel's regenerate(); `current` is the rebuild on screen (a
/// trial that needs the other engine when the screen's did not is not a fit); `info` the refusal's info (its `ratio`).
pub fn largest_that_fits(
    part: &Value,
    feature_id: &str,
    build: &mut dyn FnMut(&Value, usize) -> Value,
    current: Option<&Value>,
    info: Option<&Value>,
    stopped: &mut dyn FnMut() -> bool,
    limit: usize,
) -> Outcome {
    let features = jv::arr(part.get("features"));
    let at = features.iter().position(|x| x.get("id").and_then(Value::as_str) == Some(feature_id));
    let f0 = at.and_then(|i| features.get(i)).cloned().unwrap_or(Value::Null);
    let mut trials = 0usize;
    let keys = size_keys(&f0);
    let typed = match (f0.is_null(), keys.first()) {
        (false, Some(k)) => jv::as_num(f0.get(*k)).unwrap_or(f64::NAN),
        _ => 0.0,
    };
    let Some(at) = at.filter(|_| typed.abs() > 0.0) else { return Outcome { fit: Fit::Reason("gone"), trials } };
    let base = part.clone();
    let first = typed.abs();
    let q = size_step(first);
    let mut attempt = |n: f64, trials: &mut usize| -> bool {
        *trials += 1;
        let mut copy = base.clone();
        let mut f = copy.get("features").and_then(|a| a.get(at)).cloned().unwrap_or(Value::Null);
        for (k, v) in sizes_at(&f0, n, q) {
            jv::set(&mut f, k, jv::num(v));
        }
        if let Some(o) = f.as_object_mut() {
            o.remove("asSaved");
        }
        if let Some(slot) = copy.get_mut("features").and_then(|a| a.get_mut(at)) {
            *slot = f.clone();
        }
        let r = build(&copy, at + 1);
        built_true(&f, Some(&r)) && (fell_back(current) || !fell_back(Some(&r)))
    };
    let answer = |n: f64, trials: usize| {
        let values = sizes_at(&f0, n, q);
        let value = values.first().map_or(f64::NAN, |v| v.1);
        Outcome { fit: Fit::Found { values, value }, trials }
    };
    let top = f64::ceil(first / q - 1e-9);
    let (mut lo, mut hi) = (0.0f64, top);
    let ratio = jv::as_num(info.and_then(|i| i.get("ratio"))).unwrap_or(f64::NAN);
    if ratio > 0.0 && ratio < 1.0 {
        let n = f64::floor((first * ratio) / q + 1e-6);
        if n >= 1.0 {
            if stopped() {
                return Outcome { fit: Fit::Reason("stopped"), trials };
            }
            if attempt(n, &mut trials) {
                return answer(n, trials);
            }
            if n > 1.0 && attempt(n - 1.0, &mut trials) {
                return answer(n - 1.0, trials);
            }
            hi = js::max(1.0, n - 1.0);
        }
    }
    while hi - lo > 1.0 && trials + 1 < limit {
        if stopped() {
            return Outcome { fit: Fit::Reason("stopped"), trials };
        }
        let mid = f64::floor((lo + hi) / 2.0);
        if attempt(mid, &mut trials) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    if lo < 1.0 {
        return Outcome { fit: Fit::Reason("none"), trials };
    }
    let under = f64::floor(lo * 0.99);
    if under >= 1.0 && under < lo {
        if stopped() {
            return Outcome { fit: Fit::Reason("stopped"), trials };
        }
        if attempt(under, &mut trials) {
            return answer(under, trials);
        }
    }
    answer(lo, trials)
}
