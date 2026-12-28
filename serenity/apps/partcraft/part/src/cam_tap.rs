//! cam-tap.js (0.17.0): the thread a tapping operation cuts, read from the part's tapped Hole features; and `threadForRound`
//! of cam-bore.js: the part's own thread on a round face.

use crate::js;
use crate::jv;
use crate::threads_inch::hole_thread;
use serde_json::Value;

fn thread_of(f: &Value) -> Option<[f64; 3]> {
    hole_thread(&js::string_of(f.get("size")))
}

/// `holeOfFace(features, name)`: the tapped hole a face belongs to: hole faces are named `<featureId>.wall:<pointId>`.
pub fn hole_of_face<'a>(features: &'a [Value], name: &Value) -> Option<&'a Value> {
    let s = if jv::truthy(Some(name)) { js::str_of(Some(name)) } else { String::new() };
    let b = s.as_bytes();
    let is_run = |c: u8| !matches!(c, b'.' | b'/' | b':' | b'|');
    let mut from = 0;
    while let Some(off) = s[from..].find(".wall") {
        let i = from + off;
        let after = i + 5;
        let ok_after = after == s.len() || b.get(after) == Some(&b':');
        let mut start = i;
        while start > 0 && is_run(b[start - 1]) {
            start -= 1;
        }
        if ok_after && start < i {
            let id = &s[start..i];
            return features.iter().find(|f| js::str_of(f.get("id")) == id && jv::s(f, "type") == "hole" && jv::s(f, "kind") == "tapped");
        }
        from = i + 1;
    }
    None
}

fn in_range(d: f64, lo: f64, hi: f64) -> bool {
    (lo > 0.0 || hi > 0.0) && d >= (if lo.is_nan() || lo == 0.0 { 0.0 } else { lo }) - 1e-3 && (!(hi > 0.0) || d <= hi + 1e-3)
}

/// `threadOfOp(features, op)`: the thread of the holes a Drill operation takes: `{size, pitch, depth}`, `{mixed: true}` (the
/// holes have different threads) or None (no tapped hole among them).
pub fn thread_of_op(features: &[Value], op: &Value) -> Option<Value> {
    let empty = Value::Null;
    let p = op.get("params").filter(|v| jv::truthy(Some(v))).unwrap_or(&empty);
    let faces: Vec<Value> = op.get("geo").map(|g| jv::arr(g.get("faces")).to_vec()).unwrap_or_default();
    let num = |k: &str| match p.get(k) {
        Some(v) if jv::truthy(Some(v)) => jv::n(p, k),
        _ => 0.0,
    };
    let holes: Vec<Option<&Value>> = if !faces.is_empty() {
        faces.iter().map(|f| hole_of_face(features, &f.get("name").cloned().unwrap_or(Value::Null))).collect()
    } else {
        features
            .iter()
            .filter(|f| {
                if jv::s(f, "type") != "hole" || jv::s(f, "kind") != "tapped" || jv::truthy(f.get("suppressed")) {
                    return false;
                }
                match thread_of(f) {
                    Some(th) => {
                        in_range(th[2], num("diaMin"), num("diaMax")) || (num("diameter") > 0.0 && (th[2] - num("diameter")).abs() < 1e-3)
                    }
                    None => false,
                }
            })
            .map(Some)
            .collect()
    };
    let mut found: Vec<(Value, f64, f64)> = Vec::new();
    for f in holes.into_iter().flatten() {
        let Some(th) = thread_of(f) else { continue };
        let depth = match f.get("threadDepth").and_then(Value::as_f64) {
            Some(d) if d > 0.0 => d,
            _ => 0.0,
        };
        found.push((f.get("size").cloned().unwrap_or(Value::Null), js::fixed_num(th[1], 6), depth));
    }
    let first = found.first()?.clone();
    if found.iter().any(|x| (x.1 - first.1).abs() > 1e-6 || x.2 != first.2) {
        return Some(jv::obj(vec![("mixed", Value::Bool(true))]));
    }
    Some(jv::obj(vec![("size", first.0), ("pitch", jv::num(first.1)), ("depth", jv::num(first.2))]))
}

/// `threadKey(op)`: what a change of cycle or holes is compared by.
pub fn thread_key(op: &Value) -> String {
    if !jv::truthy(Some(op)) || jv::s(op, "type") != "drill" || jv::s(&op["params"], "cycle") != "tap" {
        return String::new();
    }
    let p = &op["params"];
    let n = |k: &str| if jv::truthy(p.get(k)) { js::num_str(jv::n(p, k)) } else { "0".to_string() };
    let names: Vec<String> = jv::arr(op["geo"].get("faces"))
        .iter()
        .map(|f| match f.get("name") {
            Some(v) if !v.is_null() => serde_json::to_string(v).unwrap_or_default(),
            _ => "null".to_string(),
        })
        .collect();
    format!("[[{}],{},{},{}]", names.join(","), n("diaMin"), n("diaMax"), n("diameter"))
}

/// `threadForRound(info, made, features, toM)`: the part's own thread on a round face: a tapped hole or a Thread feature whose
/// axis is the face's. `info` = `{c, top, bottom, hole}`; `made` = `regen.threads` (feature id, `{list}`); `to_m` world to
/// machine coordinates. → `{diameter, pitch, length, hand}`.
pub fn thread_for_round(info: &Value, made: &[(String, Value)], features: &[Value], to_m: &dyn Fn([f64; 3]) -> [f64; 3]) -> Option<Value> {
    let p3 = |v: Option<&Value>| {
        let a = jv::arr(v);
        let g = |k: usize| a.get(k).and_then(|x| jv::as_num(Some(x))).unwrap_or(f64::NAN);
        [g(0), g(1), g(2)]
    };
    let c = [
        jv::arr(info.get("c")).first().and_then(|x| jv::as_num(Some(x))).unwrap_or(f64::NAN),
        jv::arr(info.get("c")).get(1).and_then(|x| jv::as_num(Some(x))).unwrap_or(f64::NAN),
    ];
    let (top, bottom) = (jv::n(info, "top"), jv::n(info, "bottom"));
    let hole = jv::truthy(info.get("hole"));
    for (id, entry) in made {
        let f = features.iter().find(|x| js::str_of(x.get("id")) == *id);
        for th in jv::arr(entry.get("list")) {
            let o = p3(th.get("o"));
            let d = p3(th.get("d"));
            let depth = jv::n(th, "depth");
            let a = to_m(o);
            let b = to_m([o[0] + d[0] * depth, o[1] + d[1] * depth, o[2] + d[2] * depth]);
            if js::hypot2(a[0] - c[0], a[1] - c[1]) > 0.02 || js::hypot2(b[0] - a[0], b[1] - a[1]) > 0.02 {
                continue;
            }
            if js::min(a[2], b[2]) > top - 1e-3 || js::max(a[2], b[2]) < bottom + 1e-3 {
                continue;
            }
            let length = js::fixed_num(js::min(depth, top - bottom), 4);
            if th.get("major").is_some_and(|m| !m.is_null()) {
                if jv::truthy(th.get("external")) == hole {
                    continue;
                }
                return Some(jv::obj(vec![
                    ("diameter", th["major"].clone()),
                    ("pitch", th.get("pitch").cloned().unwrap_or(Value::Null)),
                    ("length", jv::num(length)),
                    ("hand", if jv::s(th, "hand") == "left" { "left" } else { "right" }.into()),
                ]));
            }
            let size = if hole && f.is_some_and(|x| jv::truthy(x.get("size"))) { f.and_then(thread_of) } else { None };
            if let Some(s) = size {
                return Some(jv::obj(vec![
                    ("diameter", jv::num(s[0])),
                    ("pitch", jv::num(s[1])),
                    ("length", jv::num(length)),
                    ("hand", "right".into()),
                ]));
            }
        }
    }
    None
}
