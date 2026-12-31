//! generated.js / engineer (0.17.0) — the reader of a Generated feature (`readGenerated`, `readSheet`, `readProblems`) and
//! own-section.js `cleanOwn`: what a part file's untrusted Generated and Structural member steps are cleaned with.
//! (`parseHeader`, `inputValues`, `genKey`, the run itself and the generators are not here.)

use crate::i18n::{F, t};
use crate::js;
use crate::jv;
use serde_json::Value;

pub const MAX_SCRIPT: usize = 1024 * 1024;
pub const MAX_INPUTS: usize = 200;
pub const MAX_SHEET: usize = 500;
pub const MAX_PROBLEMS: usize = 50;
const MAX_LOOPS: usize = 40;
const MAX_POINTS: usize = 2000;
const MAX_SIZE: f64 = 2000.0;

fn num(v: Option<&Value>, lo: f64, hi: f64) -> bool {
    v.and_then(Value::as_f64).is_some_and(|x| x.is_finite() && x >= lo && x <= hi)
}
/// `/^[A-Za-z][A-Za-z0-9_]{0,40}$/`.
fn name_ok(s: &str) -> bool {
    let b = s.as_bytes();
    !b.is_empty() && b.len() <= 41 && b[0].is_ascii_alphabetic() && b.iter().all(|c| c.is_ascii_alphanumeric() || *c == b'_')
}
fn hex16(s: &str) -> bool {
    s.len() == 16 && s.bytes().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}
fn id_ok(v: Option<&Value>) -> bool {
    v.and_then(Value::as_str)
        .is_some_and(|s| (1..=60).contains(&s.len()) && s.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_' | b'-')))
}

/// own-section.js `cleanName(s)`.
fn clean_name(s: Option<&Value>) -> String {
    let t: String = js::str_of(s).chars().filter(|c| !matches!(*c as u32, 0..=0x1f | 0x7f..=0x9f)).collect();
    js::slice16(t.trim(), 40)
}

/// own-section.js `cleanOwn(o)`: the profile if it is sound, as a fresh copy; else None.
pub fn clean_own(o: &Value) -> Option<Value> {
    let name = clean_name(o.get("name"));
    let loops = jv::as_arr(o.get("loops"))?;
    if name.is_empty() || loops.is_empty() || loops.len() > MAX_LOOPS {
        return None;
    }
    let mut n = 0;
    let mut out: Vec<Value> = Vec::new();
    for l in loops {
        let l = jv::as_arr(Some(l)).filter(|l| l.len() >= 3)?;
        n += l.len();
        let mut pts: Vec<Value> = Vec::new();
        for p in l {
            let p = jv::as_arr(Some(p)).filter(|p| p.len() == 2)?;
            let ok = p.iter().all(|v| v.as_f64().is_some_and(|x| x.is_finite() && x.abs() <= MAX_SIZE));
            if n > MAX_POINTS || !ok {
                return None;
            }
            pts.push(Value::Array(vec![p[0].clone(), p[1].clone()]));
        }
        if n > MAX_POINTS {
            return None;
        }
        out.push(Value::Array(pts));
    }
    Some(jv::obj(vec![("name", name.into()), ("loops", Value::Array(out))]))
}

/// `readSheet(raw)`: data sheet rows, or None.
pub fn read_sheet(raw: Option<&Value>) -> Option<Value> {
    let a = jv::as_arr(raw).filter(|a| a.len() <= MAX_SHEET)?;
    let mut rows: Vec<Value> = Vec::new();
    for r in a {
        if !jv::is_obj_like(Some(r)) {
            continue;
        }
        let nm = js::str_of(r.get("name"));
        let sheet_name = |s: &str| {
            let n = s.chars().count();
            (1..=60).contains(&n)
                && s.chars()
                    .all(|c| c.is_alphanumeric() || matches!(c, '_' | ' ' | '.' | '-' | '/' | '(' | ')' | '%' | '°' | '²' | '³' | 'µ'))
        };
        if !(name_ok(&nm) || sheet_name(&nm)) {
            continue;
        }
        let v = r.get("value");
        let vok = v.is_some_and(Value::is_string) || num(v, -1e300, 1e300) || v.is_some_and(Value::is_boolean);
        if !vok {
            continue;
        }
        let mut row = jv::obj(vec![("name", js::text(r.get("name"), 60).into())]);
        let value = match v {
            Some(Value::String(_)) => js::text(v, 200).into(),
            Some(x) => x.clone(),
            None => Value::Null,
        };
        jv::set(&mut row, "value", value);
        for (k, max) in [("unit", 20), ("ref", 240), ("note", 200)] {
            if jv::truthy(r.get(k)) {
                jv::set(&mut row, k, js::text(r.get(k), max).into());
            }
        }
        rows.push(row);
    }
    if rows.is_empty() { None } else { Some(Value::Array(rows)) }
}

fn code_ok(s: &str) -> bool {
    let b = s.as_bytes();
    (2..=41).contains(&b.len())
        && b[0].is_ascii_lowercase()
        && b[1..].iter().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'_' | b'.'))
}
fn var_key_ok(s: &str) -> bool {
    let b = s.as_bytes();
    (1..=21).contains(&b.len()) && b[0].is_ascii_alphabetic() && b.iter().all(|c| c.is_ascii_alphanumeric() || *c == b'_')
}

/// `readProblems(raw)`: the problems a run found, from an untrusted value, or None.
pub fn read_problems(raw: Option<&Value>) -> Option<Value> {
    let a = jv::as_arr(raw)?;
    let mut out: Vec<Value> = Vec::new();
    for p in a.iter().take(MAX_PROBLEMS) {
        if !jv::is_obj_like(Some(p)) {
            continue;
        }
        let code = js::str_of(p.get("code"));
        let sev = js::str_of(p.get("severity"));
        if !code_ok(&code) || !matches!(sev.as_str(), "error" | "warning" | "note") {
            continue;
        }
        let mut vars = serde_json::Map::new();
        if let Some(m) = p.get("vars").and_then(Value::as_object) {
            for (k, v) in m.iter().take(12) {
                if var_key_ok(k) && (v.is_string() || num(Some(v), -1e15, 1e15)) {
                    vars.insert(k.clone(), if v.is_string() { js::text(Some(v), 60).into() } else { v.clone() });
                }
            }
        }
        let mut row = jv::obj(vec![("code", code.into()), ("severity", sev.into()), ("vars", Value::Object(vars))]);
        if let Some(rq) = p
            .get("req")
            .filter(|r| matches!(js::str_of(r.get("op")).as_str(), "<=" | ">=" | "=" | "between") && num(r.get("value"), -1e15, 1e15))
        {
            jv::set(
                &mut row,
                "req",
                jv::obj(vec![("op", rq["op"].clone()), ("value", rq["value"].clone()), ("unit", js::text(rq.get("unit"), 8).into())]),
            );
        }
        if let Some(fd) = p.get("found").filter(|r| num(r.get("value"), -1e15, 1e15)) {
            jv::set(&mut row, "found", jv::obj(vec![("value", fd["value"].clone()), ("unit", js::text(fd.get("unit"), 8).into())]));
        }
        if let Some(at) = jv::as_arr(p.get("at")) {
            let pts: Vec<Value> = at
                .iter()
                .take(20)
                .filter(|q| jv::as_arr(Some(q)).is_some_and(|q| q.len() == 3 && q.iter().all(|x| num(Some(x), -1e9, 1e9))))
                .map(|q| Value::Array(jv::arr(Some(q)).to_vec()))
                .collect();
            jv::set(&mut row, "at", Value::Array(pts));
        }
        out.push(row);
    }
    if out.is_empty() { None } else { Some(Value::Array(out)) }
}

/// `readGenerated(f, g, c)`: fills `g` (which carries its `name`) from the untrusted feature `f`; → Ok(true) for a Generated feature.
pub fn read_generated(f: &Value, g: &mut Value) -> Result<bool, String> {
    if !jv::is_str(f.get("type"), "generated") {
        return Ok(false);
    }
    let gname = js::str_of(g.get("name"));
    let need = |ok: bool, key: &str| if ok { Ok(()) } else { Err(t(key, &[("name", F::S(gname.clone()))])) };
    let script = f.get("script").filter(|s| jv::is_obj_like(Some(s)));
    let text_ok = script.and_then(|s| s.get("text")).and_then(Value::as_str).is_some_and(|x| x.encode_utf16().count() <= MAX_SCRIPT);
    let lang_ok = script.is_some_and(|s| matches!(js::str_of(s.get("lang")).as_str(), "craft" | "lua" | "python"));
    need(text_ok && lang_ok, "gb.file.bad.its_script")?;
    let inputs_in = f.get("inputs").and_then(Value::as_object).filter(|m| m.len() <= MAX_INPUTS);
    need(inputs_in.is_some(), "gb.file.bad.its_inputs")?;
    let mut inputs = serde_json::Map::new();
    for (k, v) in inputs_in.into_iter().flatten() {
        let ok = name_ok(k) && (v.is_boolean() || v.as_str().is_some_and(|s| s.encode_utf16().count() <= 200) || num(Some(v), -1e15, 1e15));
        need(ok, "gb.file.bad.its_inputs")?;
        inputs.insert(k.clone(), if v.is_string() { js::text(Some(v), 200).into() } else { v.clone() });
    }
    let op = match f.get("op") {
        None | Some(Value::Null) => "add".to_string(),
        Some(o) => js::str_of(Some(o)),
    };
    need(matches!(op.as_str(), "add" | "cut" | "intersect"), "gb.file.bad.the_operation")?;
    let gen_ok = match f.get("gen") {
        None | Some(Value::Null) => true,
        Some(x) => jv::is_obj_like(Some(x)) && id_ok(x.get("id")) && x.get("hash").and_then(Value::as_str).is_some_and(hex16),
    };
    need(gen_ok, "gb.file.bad.its_generator")?;
    let ran = f.get("ran");
    need(ran.is_none() || ran.and_then(Value::as_str).is_some_and(|s| s.is_empty() || hex16(s)), "gb.file.bad.its_generator")?;
    let script = script.cloned().unwrap_or(Value::Null);
    jv::set(g, "script", jv::obj(vec![("lang", script["lang"].clone()), ("text", script["text"].clone())]));
    jv::set(g, "inputs", Value::Object(inputs));
    jv::set(g, "op", op.into());
    jv::set(g, "up", if jv::is_str(f.get("up"), "y") { "y" } else { "z" }.into());
    let genr = match f.get("gen").filter(|x| jv::truthy(Some(x))) {
        Some(x) => jv::obj(vec![("id", x["id"].clone()), ("hash", x["hash"].clone())]),
        None => Value::Null,
    };
    jv::set(g, "gen", genr);
    let mut rep = None;
    match f.get("mesh").filter(|m| !m.is_null()) {
        Some(m) => {
            need(crate::mesh_import::decode_mesh(m).is_ok(), "gb.file.bad.its_mesh")?;
            jv::set(
                g,
                "mesh",
                jv::obj(vec![("nv", m["nv"].clone()), ("nt", m["nt"].clone()), ("v", m["v"].clone()), ("i", m["i"].clone())]),
            );
            rep = crate::mesh_import::read_report(f.get("report").unwrap_or(&Value::Null));
        }
        None => jv::set(g, "mesh", Value::Null),
    }
    jv::set(g, "ran", ran.and_then(Value::as_str).unwrap_or("").into());
    jv::set(g, "sheet", read_sheet(f.get("sheet")).unwrap_or(Value::Null));
    if let Some(r) = rep {
        jv::set(g, "report", crate::my_objects::report_json(&r));
    }
    if let Some(p) = read_problems(f.get("problems")) {
        jv::set(g, "problems", p);
    }
    if f.get("log").is_some_and(|l| !l.is_null() && l.as_str() != Some("")) {
        jv::set(g, "log", js::text(f.get("log"), 4000).into());
    }
    Ok(true)
}
