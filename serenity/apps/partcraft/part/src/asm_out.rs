//! asm-out.js (0.17.0) — which placed parts are out (a configurations-table row left them out), the table as a file holds it, and
//! (MW.1479) which placed copies an export holds. DOM-free.

use crate::js;
use crate::jv;
use serde_json::Value;
use std::collections::HashSet;

fn truthy_list<'a>(v: Option<&'a Value>) -> &'a [Value] {
    jv::arr(v.filter(|x| jv::truthy(Some(x))))
}

/// `outSet(asm)`: the instance ids that are out: the flag `out`, and the copies of a source that is out (patterns, mirrors, hole
/// sets). In the order the JS Set holds them.
pub fn out_set(asm: &Value) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut add = |out: &mut Vec<String>, id: String| {
        if !out.contains(&id) {
            out.push(id);
        }
    };
    for i in jv::arr(asm.get("instances")) {
        if jv::truthy(i.get("out")) {
            add(&mut out, js::str_of(i.get("id")));
        }
    }
    if out.is_empty() {
        return out;
    }
    for p in truthy_list(asm.get("patterns")) {
        if jv::truthy(p.get("source")) && out.contains(&js::str_of(p.get("source"))) {
            for c in truthy_list(p.get("copies")) {
                add(&mut out, js::str_of(Some(c)));
            }
        }
    }
    for m in truthy_list(asm.get("mirrors")) {
        if out.contains(&js::str_of(m.get("source"))) {
            let mut list = vec![m.get("copy").cloned().unwrap_or(Value::Null)];
            list.extend(truthy_list(m.get("copies")).iter().cloned());
            for c in list.iter().filter(|c| jv::truthy(Some(c))) {
                add(&mut out, js::str_of(Some(c)));
            }
        }
    }
    for h in truthy_list(asm.get("holeSets")) {
        if out.contains(&js::str_of(h.get("source"))) {
            for c in truthy_list(h.get("copies")) {
                add(&mut out, js::str_of(Some(c)));
            }
        }
    }
    out
}

/// `jointOut(out, joint)`: true when an end of the joint is out (held off: kept in the file, not solved).
pub fn joint_out(out: &[String], j: &Value) -> bool {
    let has = |e: &str| out.contains(&js::str_of(j.get(e).and_then(|x| x.get("inst"))));
    has("a") || has("b")
}

fn id_ok(s: &str) -> bool {
    // /^[cr]\d{1,9}$/
    let b = s.as_bytes();
    (b.first() == Some(&b'c') || b.first() == Some(&b'r')) && (2..=10).contains(&b.len()) && b[1..].iter().all(u8::is_ascii_digit)
}
fn keys_ok(s: &str) -> bool {
    // /^[A-Za-z0-9]{1,12}$/
    (1..=12).contains(&s.len()) && s.bytes().all(|c| c.is_ascii_alphanumeric())
}
fn str_clean(v: Option<&Value>, n: usize) -> String {
    match v {
        Some(Value::String(s)) => {
            let rep: String = s.chars().map(|c| if matches!(c, '\u{0}'..='\u{1f}' | '\u{7f}') { ' ' } else { c }).collect();
            js::slice16(js::trim(&rep), n)
        }
        _ => String::new(),
    }
}

/// `readTable(raw, instIds, jointIds, { maxRows, maxCols })`: the configurations table of a file → a clean table or None.
pub fn read_table(
    raw: Option<&Value>,
    inst_ids: &HashSet<String>,
    joint_ids: &HashSet<String>,
    max_rows: usize,
    max_cols: usize,
) -> Option<Value> {
    let raw = raw.filter(|r| r.is_object())?;
    let (raw_cols, raw_rows) = (raw.get("cols").and_then(Value::as_array)?, raw.get("rows").and_then(Value::as_array)?);
    let mut cols: Vec<Value> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for c in raw_cols.iter().take(max_cols) {
        let Some(id) = c.get("id").and_then(Value::as_str).filter(|s| id_ok(s) && !seen.contains(*s)) else { continue };
        match jv::s(c, "kind") {
            "joint" => {
                let key = js::string_of(c.get("key"));
                if !c.get("joint").and_then(Value::as_str).is_some_and(|s| joint_ids.contains(s)) || !keys_ok(&key) {
                    continue;
                }
                let mut col =
                    jv::obj(vec![("id", id.into()), ("kind", "joint".into()), ("joint", c.get("joint").cloned().unwrap_or(Value::Null))]);
                if let Some(k) = c.get("key") {
                    jv::set(&mut col, "key", k.clone());
                }
                cols.push(col);
            }
            k @ ("in" | "cfg") => {
                if !c.get("inst").and_then(Value::as_str).is_some_and(|s| inst_ids.contains(s)) {
                    continue;
                }
                cols.push(jv::obj(vec![("id", id.into()), ("kind", k.into()), ("inst", c.get("inst").cloned().unwrap_or(Value::Null))]));
            }
            _ => continue,
        }
        seen.insert(id.to_string());
    }
    let mut rows: Vec<Value> = Vec::new();
    let mut names: HashSet<String> = HashSet::new();
    let mut rid: HashSet<String> = HashSet::new();
    for r in raw_rows.iter().take(max_rows) {
        let Some(id) = r.get("id").and_then(Value::as_str).filter(|s| id_ok(s) && !rid.contains(*s)) else { continue };
        let name = str_clean(r.get("name"), 60);
        if name.is_empty() || names.contains(&js::lower(&name)) {
            continue;
        }
        let mut cells = jv::obj(vec![]);
        for c in &cols {
            let cid = jv::s(c, "id");
            let v = r.get("cells").and_then(|x| x.get(cid));
            let keep = match v {
                Some(Value::Bool(_)) => true,
                Some(Value::Number(n)) => n.as_f64().is_some_and(|x| x.is_finite() && x.abs() < 1e9),
                Some(Value::String(s)) => js::len16(s) <= 80,
                _ => false,
            };
            if keep && let Some(v) = v {
                jv::set(&mut cells, cid, v.clone());
            }
        }
        rows.push(jv::obj(vec![("id", id.into()), ("name", name.as_str().into()), ("cells", cells)]));
        rid.insert(id.to_string());
        names.insert(js::lower(&name));
    }
    if rows.is_empty() && cols.is_empty() {
        return None;
    }
    let use_ = match raw.get("use") {
        Some(Value::String(u)) if rid.contains(u) => Value::String(u.clone()),
        _ => Value::Null,
    };
    Some(jv::obj(vec![("cols", Value::Array(cols)), ("rows", Value::Array(rows)), ("use", use_)]))
}

/// `asmExportView(asm, id)`: the saved view an export of this assembly holds: `id` (an export asked for that view), else
/// `asm.exportSavedView`; None = every part, and also when the chosen view is gone. `id`: None = not given (the assembly's own
/// choice); Some(Null) = given as "no view".
pub fn asm_export_view<'a>(asm: &'a Value, id: Option<&Value>) -> Option<&'a Value> {
    let want = match id {
        None => asm.get("exportSavedView"),
        Some(x) => Some(x),
    };
    jv::arr(asm.get("savedViews")).iter().find(|v| match (v.get("id"), want) {
        (Some(a), Some(b)) => jv::strict_eq(Some(a), Some(b)),
        (None, None) => true,
        _ => false,
    })
}

fn joint_ref(s: &str) -> bool {
    // /^j\d+$/
    s.len() >= 2 && s.starts_with('j') && s[1..].bytes().all(|c| c.is_ascii_digit())
}

/// `exportCopies(asm, id)`: THE one answer to "which placed copies does this export hold". No view = the assembly itself, unchanged.
pub fn export_copies(asm: &Value, id: Option<&Value>) -> Value {
    let Some(view) = asm_export_view(asm, id) else { return asm.clone() };
    let gone: HashSet<String> = jv::arr(view.get("hide").and_then(|h| h.get("bodies"))).iter().map(|x| js::string_of(Some(x))).collect();
    let instances: Vec<Value> = jv::arr(asm.get("instances"))
        .iter()
        .filter(|i| !gone.contains(&js::string_of(i.get("id"))))
        .map(|i| {
            if !jv::truthy(i.get("hidden")) {
                return i.clone();
            }
            let mut c = i.clone();
            jv::del(&mut c, "hidden");
            c
        })
        .collect();
    let ids: HashSet<String> = instances.iter().map(|i| js::string_of(i.get("id"))).collect();
    let used: HashSet<String> = instances.iter().map(|i| js::string_of(i.get("part"))).collect();
    let mut out = asm.clone();
    jv::set(&mut out, "instances", Value::Array(instances));
    let parts: Vec<(String, Value)> = asm
        .get("parts")
        .and_then(Value::as_object)
        .map(|o| o.iter().filter(|(k, _)| used.contains(*k)).map(|(k, v)| (k.clone(), v.clone())).collect())
        .unwrap_or_default();
    let mut po = jv::obj(vec![]);
    for (k, v) in parts {
        jv::set(&mut po, &k, v);
    }
    jv::set(&mut out, "parts", po);
    if jv::truthy(asm.get("joints")) {
        let js_: Vec<Value> = jv::arr(asm.get("joints"))
            .iter()
            .filter(|j| {
                ids.contains(&js::string_of(j.get("a").and_then(|e| e.get("inst"))))
                    && ids.contains(&js::string_of(j.get("b").and_then(|e| e.get("inst"))))
            })
            .cloned()
            .collect();
        jv::set(&mut out, "joints", Value::Array(js_));
    }
    if jv::truthy(asm.get("couplings")) {
        let kept: HashSet<String> = jv::arr(out.get("joints")).iter().map(|j| js::string_of(j.get("id"))).collect();
        let cs: Vec<Value> = jv::arr(asm.get("couplings"))
            .iter()
            .filter(|c| {
                c.as_object().is_some_and(|o| {
                    o.values().all(|x| !matches!(x, Value::String(s) if joint_ref(s)) || matches!(x, Value::String(s) if kept.contains(s)))
                })
            })
            .cloned()
            .collect();
        jv::set(&mut out, "couplings", Value::Array(cs));
    }
    out
}

/// `findExportView(doc, ref)`: a saved view asked for by id or name (an assistant's export). Unknown: an Err that names the views
/// there are.
pub fn find_export_view<'a>(doc: &'a Value, rf: &Value) -> Result<&'a Value, String> {
    let views = jv::arr(doc.get("savedViews"));
    let want = js::lower(js::trim(&js::string_of(Some(rf))));
    if let Some(v) = views.iter().find(|v| jv::strict_eq(v.get("id"), Some(rf))) {
        return Ok(v);
    }
    if let Some(v) = views.iter().find(|v| js::lower(&js::string_of(v.get("name"))) == want) {
        return Ok(v);
    }
    let r = js::string_of(Some(rf));
    let list = if views.is_empty() {
        "No view is saved.".to_string()
    } else {
        let names: Vec<String> =
            views.iter().map(|v| format!("\"{}\" ({})", js::string_of(v.get("name")), js::string_of(v.get("id")))).collect();
        format!("The saved views are: {}.", names.join(", "))
    };
    Err(format!("There is no saved view \"{r}\". {list}"))
}
