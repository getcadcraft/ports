//! part-refs-read.js (0.17.0) — the saved form of a reference body of linked faces and curves (0.16 MW.1508; untrusted input).

use crate::mesh_import::decode_mesh;
use crate::part_free::{FREE_TYPES, read_record};
use crate::{js, jv};
use serde_json::{Map, Value, json};

pub const MAX_FACES: usize = 500;
pub const MAX_CURVES: usize = 3000;
pub const MAX_PTS: usize = 240;

fn num(v: &Value) -> bool {
    v.as_f64().is_some_and(|x| x.is_finite() && x.abs() < 1e12)
}
fn v3(a: Option<&Value>) -> Option<Value> {
    let a = a?.as_array().filter(|a| a.len() == 3 && a.iter().all(num))?;
    Some(Value::Array(a.clone()))
}
fn st(s: Option<&Value>, max: usize) -> String {
    s.and_then(Value::as_str).map(|s| js::slice16(s, max)).unwrap_or_default()
}
fn count(n: Option<&Value>) -> bool {
    n.and_then(Value::as_f64).is_some_and(|x| x.fract() == 0.0 && x >= 0.0 && x < 1e9)
}
fn pos(v: Option<&Value>) -> Option<f64> {
    v.and_then(Value::as_f64).filter(|x| *x > 0.0)
}

fn read_surface_record(s: Option<&Value>) -> Option<Value> {
    let s = s.filter(|s| jv::truthy(Some(s)))?;
    let ty = s.get("type").and_then(Value::as_str).unwrap_or("");
    if FREE_TYPES.contains(&ty) {
        return read_record(s);
    }
    let d = v3(s.get("d"));
    match ty {
        "plane" => Some(json!({"type": "plane", "n": v3(s.get("n"))?, "o": v3(s.get("o"))?})),
        "cylinder" => Some(json!({"type": "cylinder", "o": v3(s.get("o"))?, "d": d?, "r": pos(s.get("r"))?})),
        "cone" => Some(json!({"type": "cone", "o": v3(s.get("o"))?, "d": d?, "k": pos(s.get("k"))?})),
        "sphere" => Some(json!({"type": "sphere", "c": v3(s.get("c"))?, "r": pos(s.get("r"))?})),
        "torus" => {
            let r = pos(s.get("r"))?;
            let big = s.get("R").and_then(Value::as_f64).filter(|b| *b > r)?;
            Some(json!({"type": "torus", "c": v3(s.get("c"))?, "d": d?, "R": big, "r": r}))
        }
        _ => None,
    }
}
/// `readRefs(raw)`: the checked body, or None when anything in it is wrong.
pub fn read_refs(raw: &Value) -> Option<Value> {
    let fa = raw.get("faces").and_then(Value::as_array).filter(|a| a.len() <= MAX_FACES)?;
    let ca = raw.get("curves").and_then(Value::as_array).filter(|a| a.len() <= MAX_CURVES)?;
    let mut faces: Vec<Value> = Vec::new();
    let mut curves: Vec<Value> = Vec::new();
    for f in fa {
        if !f.is_object() || !count(f.get("n")) {
            return None;
        }
        let mesh = f.get("mesh").unwrap_or(&Value::Null);
        decode_mesh(mesh).ok()?;
        let s = read_surface_record(f.get("s")).unwrap_or(Value::Null);
        faces.push(json!({"n": f["n"], "label": st(f.get("label"), 200), "s": s, "mesh": {"nv": mesh["nv"], "nt": mesh["nt"], "v": mesh["v"], "i": mesh["i"]}}));
    }
    for c in ca {
        if !c.is_object() || !count(c.get("n")) {
            return None;
        }
        let ty = c.get("type").and_then(Value::as_str).unwrap_or("");
        if !["line", "circle", "curve"].contains(&ty) {
            return None;
        }
        let (a, b, at) = (v3(c.get("a"))?, v3(c.get("b"))?, v3(c.get("at"))?);
        let pts = c.get("pts").and_then(Value::as_array).filter(|p| p.len() >= 2 && p.len() <= MAX_PTS)?;
        let pts: Vec<Value> = pts.iter().map(|p| v3(Some(p))).collect::<Option<_>>()?;
        let circ = match c.get("circ").filter(|x| jv::truthy(Some(x))) {
            Some(ci) if ty == "circle" => match (v3(ci.get("c")), v3(ci.get("n")), pos(ci.get("r"))) {
                (Some(cc), Some(n), Some(r)) => Some(json!({"c": cc, "n": n, "r": r})),
                _ => None,
            },
            _ => None,
        };
        if ty == "circle" && circ.is_none() {
            return None;
        }
        let mut o = Map::new();
        o.insert("n".into(), c["n"].clone());
        if count(c.get("of")) {
            o.insert("of".into(), c["of"].clone());
            let tag = c
                .get("tag")
                .and_then(Value::as_str)
                .filter(|t| !t.is_empty() && t.len() <= 90 && t.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'));
            o.insert("tag".into(), tag.map_or_else(|| curves.len().to_string(), str::to_string).into());
        }
        o.insert("label".into(), st(c.get("label"), 200).into());
        o.insert("type".into(), ty.into());
        o.insert("a".into(), a);
        o.insert("b".into(), b);
        o.insert("at".into(), at);
        if let Some(ci) = circ {
            o.insert("circ".into(), ci);
        }
        o.insert("pts".into(), Value::Array(pts));
        curves.push(Value::Object(o));
    }
    if faces.is_empty() && curves.is_empty() {
        return None;
    }
    let lost: Vec<Value> = match raw.get("lost").and_then(Value::as_array) {
        Some(a) => a.iter().take(50).map(|x| st(Some(x), 300)).filter(|s| !s.is_empty()).map(Value::from).collect(),
        None => Vec::new(),
    };
    let nn = if count(raw.get("nn")) { raw["nn"].clone() } else { json!(faces.len() + curves.len()) };
    let mut o = Map::new();
    o.insert("faces".into(), Value::Array(faces));
    o.insert("curves".into(), Value::Array(curves));
    o.insert("nn".into(), nn);
    if !lost.is_empty() {
        o.insert("lost".into(), Value::Array(lost));
    }
    Some(Value::Object(o))
}

/// `readPicks(raw)`.
pub fn read_picks(raw: &Value) -> Vec<Value> {
    let mut out = Vec::new();
    for p in jv::arr(Some(raw)).iter().take(MAX_FACES + MAX_CURVES) {
        if !p.is_object() || !count(p.get("n")) {
            continue;
        }
        let mut base = Map::new();
        base.insert("n".into(), p["n"].clone());
        if jv::truthy(p.get("label")) {
            base.insert("label".into(), st(p.get("label"), 200).into());
        }
        let line = p.get("line").and_then(Value::as_array).filter(|l| l.len() <= 20 && js::len16(&jv::stringify(&p["line"])) < 600);
        let kind = p.get("k").and_then(Value::as_str).unwrap_or("");
        let at = v3(p.get("at"));
        let mut o = Map::new();
        o.insert("k".into(), kind.into());
        for (k, v) in &base {
            o.insert(k.clone(), v.clone());
        }
        match kind {
            "face" if at.is_some() && p.get("name").is_some_and(Value::is_string) => {
                o.insert("body".into(), st(p.get("body"), 1010).into());
                o.insert("name".into(), st(p.get("name"), 300).into());
                o.insert("at".into(), at.unwrap_or(Value::Null));
                if let Some(l) = line {
                    o.insert("line".into(), Value::Array(l.clone()));
                }
            }
            "edge" if at.is_some() && p.get("faces").and_then(Value::as_array).is_some_and(|f| f.len() == 2) => {
                let faces: Vec<Value> = jv::arr(p.get("faces")).iter().map(|x| st(Some(x), 300).into()).collect();
                o.insert("faces".into(), Value::Array(faces));
                o.insert("at".into(), at.unwrap_or(Value::Null));
                if let Some(l) = p.get("lines").and_then(Value::as_array).filter(|_| js::len16(&jv::stringify(&p["lines"])) < 600) {
                    o.insert("lines".into(), Value::Array(l.clone()));
                }
            }
            "sketch" => {
                o.insert("sketch".into(), st(p.get("sketch"), 40).into());
                o.insert("ent".into(), st(p.get("ent"), 40).into());
            }
            "curve" => {
                o.insert("item".into(), st(p.get("item"), 80).into());
            }
            _ => continue,
        }
        out.push(Value::Object(o));
    }
    out
}
