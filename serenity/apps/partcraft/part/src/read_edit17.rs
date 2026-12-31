//! The 0.17 readers of the pattern, fillet, chamfer, mirror and shell steps that `read_part` read as in 0.5: the readers of
//! pattern-bounds.js (`readPatternBounds`), pattern-faces-file.js (`readPatternFaces`) and largest-fit.js (`chamferSizes`), and the
//! checks of part.js's `fillet`, `chamfer` and `shell` cases that came later (edge rule, corners, run, section, second distance,
//! keep, room, face rule, walls). A refusal says what the JS says (`t(key, { name })`).

use crate::fillet_section as fs;
use crate::i18n::{F, t};
use crate::js;
use crate::jv;
use crate::re;
use crate::readers as rd;
use serde_json::Value;
use std::collections::HashSet;

fn bad(key: &str, g: &Value) -> String {
    t(key, &[("name", F::S(js::string_of(g.get("name"))))])
}
fn need(ok: bool, key: &str, g: &Value) -> Result<(), String> {
    if ok { Ok(()) } else { Err(bad(key, g)) }
}
fn num(v: Option<&Value>, lo: f64, hi: f64) -> bool {
    jv::finite(v).is_some_and(|x| x >= lo && x <= hi)
}

/// The smallest and largest size and angle step of a pattern, percent (pattern-bounds.js).
pub const STEP_MIN: f64 = -50.0;
pub const STEP_MAX: f64 = 100.0;
pub const MARGIN_MAX: f64 = 1000.0;
/// The most picked faces a pattern repeats (pattern-faces-file.js).
pub const FACES_MAX: usize = 200;

fn is_second(g: &Value) -> bool {
    jv::is_str(g.get("type"), "lpattern") && jv::int(g.get("count2")).is_some_and(|n| n > 1.0)
}

/// `readPatternBounds(f, g, ids)`: the outline and the steps of a pattern, written only when used.
pub fn read_pattern_bounds(f: &Value, g: &mut Value, ids: &HashSet<String>) -> Result<(), String> {
    const KEY: &str = "pattern.bounds.err.file";
    if let Some(b) = f.get("bounds").filter(|b| !b.is_null()) {
        let sk = b.get("sketch").and_then(Value::as_str);
        need(b.is_object() && sk.is_some_and(|s| ids.contains(s)), KEY, g)?;
        need(b.get("margin").is_none() || num(b.get("margin"), 0.0, MARGIN_MAX), KEY, g)?;
        let margin = b.get("margin").and_then(Value::as_f64).filter(|m| *m != 0.0).unwrap_or(0.0);
        jv::set(g, "bounds", jv::obj(vec![("sketch", sk.unwrap_or("").into()), ("margin", jv::num(margin))]));
    }
    let keys: &[&str] = if jv::is_str(g.get("type"), "lpattern") {
        &["spacingStep", "spacingStep2", "sizeStep", "sizeStep2"]
    } else {
        &["sizeStep", "angleStep"]
    };
    for k in keys {
        let Some(v) = f.get(*k) else { continue };
        need(num(Some(v), STEP_MIN, STEP_MAX), KEY, g)?;
        if v.as_f64() != Some(0.0) && (!k.ends_with('2') || is_second(g)) {
            jv::set(g, k, v.clone());
        }
    }
    Ok(())
}

/// `readPatternFaces(f, g)`: the faces a pattern repeats.
pub fn read_pattern_faces(f: &Value, g: &mut Value) -> Result<(), String> {
    let Some(faces) = f.get("faces") else { return Ok(()) };
    let ok = jv::as_arr(Some(faces)).is_some_and(|a| {
        a.len() <= FACES_MAX
            && a.iter().all(|r| {
                jv::truthy(Some(r))
                    && r.get("name").and_then(Value::as_str).is_some_and(|n| js::len16(n) <= 500)
                    && match r.get("at") {
                        None => true,
                        Some(at) => jv::as_arr(Some(at)).is_some_and(|v| v.len() == 3 && v.iter().all(|x| jv::finite(Some(x)).is_some())),
                    }
            })
    });
    need(ok, "pattern.faces.err.file", g)?;
    let out: Vec<Value> = jv::arr(Some(faces))
        .iter()
        .map(|r| {
            let mut o = jv::obj(vec![("name", r.get("name").cloned().unwrap_or(Value::Null))]);
            if jv::truthy(r.get("at")) {
                jv::set(&mut o, "at", Value::Array(jv::arr(r.get("at")).to_vec()));
            }
            if let Some(l) = r.get("line").filter(|l| l.is_string()) {
                jv::set(&mut o, "line", l.clone());
            }
            o
        })
        .collect();
    jv::set(g, "faces", Value::Array(out));
    if f.get("whole") == Some(&Value::Bool(false)) {
        jv::set(g, "whole", false.into());
    } else {
        jv::del(g, "whole");
    }
    Ok(())
}

/// `chamferSizes(f)`: the sizes of a round or bevel as one text (largest-fit.js).
pub fn chamfer_sizes(f: &Value) -> String {
    let get = |k: &str| match f.get(k) {
        Some(v) if !v.is_null() => v.clone(),
        _ => Value::Null,
    };
    let mode = match f.get("mode") {
        Some(v) if jv::truthy(Some(v)) => v.clone(),
        _ => Value::String(String::new()),
    };
    let b = |k: &str| Value::Bool(jv::truthy(f.get(k)));
    jv::stringify(&Value::Array(vec![mode, get("d"), get("d2"), get("d3"), get("angle"), b("flip"), get("r"), get("r2"), b("swap")]))
}

fn face_refs_ok(r: Option<&Value>, ids: &HashSet<String>) -> bool {
    jv::truthy(r)
        && rd::good_name(r.and_then(|r| r.get("name")))
        && re::name_features(js::str_of(r.and_then(|r| r.get("name"))).as_str()).iter().all(|x| ids.contains(x))
}
fn names_ok(n: &Value, ids: &HashSet<String>) -> bool {
    rd::good_name(Some(n)) && re::name_features(jv::as_str(Some(n)).unwrap_or("")).iter().all(|x| ids.contains(x))
}

/// The fields of a fillet or chamfer after the size and `readDesign` (part.js `case 'fillet': case 'chamfer'`, from `run` on).
pub fn read_round_tail(f: &Value, g: &mut Value, fillet: bool) -> Result<(), String> {
    if jv::is_true(f.get("run")) {
        jv::set(g, "run", true.into());
    }
    if fillet {
        let section = fs::section_of(f);
        if section != "circular" {
            jv::set(g, "section", section.into());
            if section == "conic" {
                jv::set(g, "rho", jv::num(fs::rho_of(f)));
            }
            if section == "tangent" {
                jv::set(g, "weight", jv::num(fs::weight_of(f)));
            }
        }
        if let Some(d2) = f.get("d2") {
            need(num(Some(d2), 1e-6, 1e5), "model.file.bad.the_distance", g)?;
            jv::set(g, "d2", d2.clone());
            if jv::is_true(f.get("swap")) {
                jv::set(g, "swap", true.into());
            }
        }
        if jv::is_true(f.get("keep")) && g.get("by").is_none() && g.get("r2").is_none() && g.get("full").is_none() {
            jv::set(g, "keep", true.into());
        }
    }
    if jv::is_true(f.get("room")) {
        jv::set(g, "room", true.into());
    } else {
        let saved = match f.get("asSaved") {
            Some(Value::String(s)) if js::len16(s) <= 300 => s.clone(),
            _ => chamfer_sizes(g),
        };
        jv::set(g, "asSaved", saved.into());
    }
    Ok(())
}

/// The edge list, the edge rule and the corners of a fillet or chamfer, before the size.
pub fn read_round_edges(f: &Value, g: &mut Value, fillet: bool, ids: &HashSet<String>) -> Result<(), String> {
    need(jv::as_arr(f.get("edges")).is_some_and(|a| a.len() <= 2000), "model.file.bad.its_edge_list", g)?;
    let mut edges = Vec::new();
    for e in jv::arr(f.get("edges")) {
        let ok = jv::truthy(Some(e)) && jv::as_arr(e.get("faces")).is_some_and(|fs| fs.len() == 2 && fs.iter().all(|n| names_ok(n, ids)));
        need(ok, "model.file.bad.an_edge_reference", g)?;
        need(e.get("at").is_none() || rd::vec3(e.get("at")), "model.file.bad.an_edge_position", g)?;
        let mut o = jv::obj(vec![("faces", Value::Array(jv::arr(e.get("faces")).to_vec()))]);
        if jv::truthy(e.get("at")) {
            jv::set(&mut o, "at", Value::Array(jv::arr(e.get("at")).to_vec()));
        }
        edges.push(o);
    }
    jv::set(g, "edges", Value::Array(edges));
    if let Some(r) = f.get("edgeRule") {
        need(r.as_str().is_some_and(|s| !s.is_empty() && js::len16(s) <= 500), "model.file.bad.a_rule", g)?;
        jv::set(g, "edgeRule", r.clone());
    }
    if fillet {
        if let Some(c) = f.get("corners") {
            need(jv::is_str(Some(c), "auto") || jv::is_str(Some(c), "swept"), "model.file.bad.a_corner_reference", g)?;
            if jv::is_str(Some(c), "swept") {
                jv::set(g, "corners", "swept".into());
            }
        }
    } else if jv::is_str(f.get("mode"), "corner") {
        need(
            f.get("corners").is_none() || jv::as_arr(f.get("corners")).is_some_and(|a| a.len() <= 2000),
            "model.file.bad.a_corner_reference",
            g,
        )?;
        let mut cs = Vec::new();
        for c in jv::arr(f.get("corners")) {
            let ok =
                jv::truthy(Some(c)) && jv::as_arr(c.get("faces")).is_some_and(|fs| fs.len() == 3 && fs.iter().all(|n| names_ok(n, ids)));
            need(ok, "model.file.bad.a_corner_reference", g)?;
            need(c.get("at").is_none() || rd::vec3(c.get("at")), "model.file.bad.a_corner_reference", g)?;
            let mut o = jv::obj(vec![("faces", Value::Array(jv::arr(c.get("faces")).to_vec()))]);
            if jv::truthy(c.get("at")) {
                jv::set(&mut o, "at", Value::Array(jv::arr(c.get("at")).to_vec()));
            }
            cs.push(o);
        }
        jv::set(g, "corners", Value::Array(cs));
    }
    Ok(())
}

/// A shell's face list, face rule, thickness and walls (part.js `case 'shell'`).
pub fn read_shell(f: &Value, g: &mut Value, ids: &HashSet<String>) -> Result<(), String> {
    need(jv::as_arr(f.get("faces")).is_some_and(|a| a.len() <= 500), "model.file.bad.its_face_list", g)?;
    let face = |r: &Value| {
        let mut o = jv::obj(vec![("name", r.get("name").cloned().unwrap_or(Value::Null))]);
        if jv::truthy(r.get("at")) {
            jv::set(&mut o, "at", Value::Array(jv::arr(r.get("at")).to_vec()));
        }
        o
    };
    let mut faces = Vec::new();
    for r in jv::arr(f.get("faces")) {
        need(face_refs_ok(Some(r), ids), "model.file.bad.a_face_reference", g)?;
        need(r.get("at").is_none() || rd::vec3(r.get("at")), "model.file.bad.a_face_position", g)?;
        faces.push(face(r));
    }
    jv::set(g, "faces", Value::Array(faces.clone()));
    if let Some(r) = f.get("faceRule") {
        need(r.as_str().is_some_and(|s| !s.is_empty() && js::len16(s) <= 500), "model.file.bad.a_rule", g)?;
        jv::set(g, "faceRule", r.clone());
    }
    need(num(f.get("t"), 1e-6, 1e5), "model.file.bad.the_thickness", g)?;
    if let Some(w) = f.get("walls") {
        need(jv::as_arr(Some(w)).is_some_and(|a| a.len() <= 500), "model.file.bad.its_wall_list", g)?;
        let mut seen: HashSet<String> = HashSet::new();
        let mut walls = Vec::new();
        for r in jv::arr(Some(w)) {
            need(face_refs_ok(Some(r), ids), "model.file.bad.a_face_reference", g)?;
            need(r.get("at").is_none() || rd::vec3(r.get("at")), "model.file.bad.a_face_position", g)?;
            need(num(r.get("t"), 1e-6, 1e5), "model.file.bad.the_thickness", g)?;
            let name = js::str_of(r.get("name"));
            let open = faces.iter().any(|o| js::str_of(o.get("name")) == name);
            need(!seen.contains(&name) && !open, "model.file.bad.a_wall_twice", g)?;
            seen.insert(name);
            let mut o = face(r);
            jv::set(&mut o, "t", r.get("t").cloned().unwrap_or(Value::Null));
            walls.push(o);
        }
        if !walls.is_empty() {
            jv::set(g, "walls", Value::Array(walls));
        }
    }
    jv::set(g, "t", f.get("t").cloned().unwrap_or(Value::Null));
    jv::set(g, "outward", jv::is_true(f.get("outward")).into());
    Ok(())
}
