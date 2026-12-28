//! More readers `readAssembly` (0.17.0) calls on an untrusted file: the empty sub-assemblies (asm-sub-read.js), the welding symbol
//! standard (gdt.js), the parts list's rows of your own (bom.js), the envelope body (asm-envelope.js), the assembly cuts and mounts
//! (asm-cuts-read.js, asm-mount-read.js), the assistant's steps and conversation (assist-record.js, part-talk.js), the drawing set
//! (drawing-set.js), the home view (named-views.js) and the named selections (named-selections.js). What cannot be read is left out.

use crate::js;
use crate::jv;
use serde_json::{Map, Value, json};
use std::collections::HashSet;

/// A `take(id, re)` of `readAssembly`: checks and records an id, or fails with the file's own error.
pub type Take<'a> = &'a mut dyn FnMut(Option<&Value>, char) -> Result<String, String>;

fn obj_like(v: &Value) -> bool {
    v.is_object() || v.is_array()
}
fn dig(s: &str, lo: usize, hi: usize) -> bool {
    (lo..=hi).contains(&s.len()) && s.bytes().all(|c| c.is_ascii_digit())
}
/// `/^<p>\d{1,9}$/`.
fn id9(v: Option<&Value>, p: &str) -> bool {
    v.and_then(Value::as_str).and_then(|s| s.strip_prefix(p)).is_some_and(|r| dig(r, 1, 9))
}

// ------------------------------------------------------------------------------------------------ asm-sub-read.js
/// `MAX_SUBS`.
pub const MAX_SUBS: usize = 2000;
/// `readEmptySubs(raw, asm, take)`: sub-assemblies with no part yet (0.15 MW.765).
pub fn read_empty_subs(raw: Option<&Value>, asm: &Value, take: Take) -> Result<Vec<Value>, String> {
    let Some(list) = raw.and_then(Value::as_array) else { return Ok(Vec::new()) };
    let real: HashSet<String> = jv::arr(asm.get("subs")).iter().map(|g| js::str_of(g.get("id"))).collect();
    let mut out: Vec<Value> = Vec::new();
    for e in list.iter().take(MAX_SUBS) {
        if !jv::truthy(Some(e)) || !e.is_object() || !id9(e.get("id"), "g") {
            continue;
        }
        let id = jv::s(e, "id");
        if real.contains(id) || out.iter().any(|x| jv::s(x, "id") == id) {
            continue;
        }
        let name = js::slice16(&js::strip_ctrl(&js::str_of(e.get("name"))), 80);
        let parent = e.get("parent").and_then(Value::as_str).filter(|p| real.contains(*p));
        let tid = take(e.get("id"), 'g')?;
        out.push(json!({"id": tid, "name": if name.is_empty() { id.to_string() } else { name }, "parent": parent}));
    }
    Ok(out)
}

// ------------------------------------------------------------------------------------------------ gdt.js
/// `WELD_STANDARDS`.
pub const WELD_STANDARDS: [&str; 2] = ["iso", "aws"];
/// `readWeldStandard(v)`: the welding symbol standard, or none.
pub fn read_weld_standard(v: Option<&Value>) -> Option<&'static str> {
    let s = v.and_then(Value::as_str)?;
    WELD_STANDARDS.iter().find(|w| **w == s).copied()
}

// ------------------------------------------------------------------------------------------------ bom.js
/// `MAX_EXTRA_ROWS`.
pub const MAX_EXTRA_ROWS: usize = 200;
/// `EXTRA_TEXT`: the texts of a row of your own and their lengths.
pub const EXTRA_TEXT: [(&str, usize); 6] =
    [("unit", 12), ("number", 40), ("name", 120), ("description", 200), ("supplier", 60), ("orderNo", 60)];
fn clean_text(v: Option<&Value>, max: usize) -> String {
    js::slice16(js::trim(&js::strip_ctrl(&js::str_of(v))), max)
}
/// `/^(\d+(\.\d*)?|\.\d+)$/`.
fn plain_number(s: &str) -> bool {
    let (a, b) = match s.split_once('.') {
        Some((a, b)) => (a, Some(b)),
        None => (s, None),
    };
    let all = |x: &str| x.bytes().all(|c| c.is_ascii_digit());
    match b {
        None => !a.is_empty() && all(a),
        Some(b) => all(a) && all(b) && (!a.is_empty() || !b.is_empty()) && !(a.is_empty() && b.is_empty()),
    }
}
/// `extraQty(v)`: a quantity, 0 to 1e6 with up to 3 decimals, or none.
pub fn extra_qty(v: Option<&Value>) -> Option<f64> {
    let n = match v {
        Some(Value::String(s)) => {
            let t = js::trim(s);
            let t = t.replacen(',', ".", 1);
            if plain_number(&t) { js::str_num(&t) } else { f64::NAN }
        }
        Some(Value::Number(x)) => x.as_f64().unwrap_or(f64::NAN),
        other => jv::as_num(other).unwrap_or(f64::NAN),
    };
    if !n.is_finite() || n < 0.0 || n > 1e6 || (n * 1000.0 - js::round(n * 1000.0)).abs() > 1e-6 {
        return None;
    }
    Some(js::round(n * 1000.0) / 1000.0)
}
/// `cleanExtra(raw)`: rows of your own in the parts list from a file.
pub fn clean_extra(raw: Option<&Value>) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();
    let mut ids: HashSet<String> = HashSet::new();
    for r in jv::arr(raw) {
        if out.len() >= MAX_EXTRA_ROWS {
            break;
        }
        let id = r.get("id").and_then(Value::as_str);
        let ok_id = id.is_some_and(|s| s.strip_prefix('x').is_some_and(|d| dig(d, 1, 9) && !d.starts_with('0')));
        if !jv::truthy(Some(r)) || !r.is_object() || !ok_id || id.is_some_and(|s| ids.contains(s)) {
            continue;
        }
        let Some(qty) = extra_qty(r.get("qty")) else { continue };
        if EXTRA_TEXT.iter().any(|(k, _)| r.get(*k).is_some_and(|x| !x.is_string())) {
            continue;
        }
        let id = id.unwrap_or("");
        ids.insert(id.to_string());
        let mut o = Map::new();
        o.insert("id".into(), id.into());
        o.insert("qty".into(), jv::num(qty));
        for (k, max) in EXTRA_TEXT {
            o.insert(k.into(), clean_text(r.get(k), max).into());
        }
        out.push(Value::Object(o));
    }
    out
}

// ------------------------------------------------------------------------------------------------ asm-envelope.js
const MAX_TRIS: f64 = 2e6;
/// `atob`: standard base64 (whitespace ignored, `=` only as proper padding), or none.
fn atob(s: &str) -> Option<Vec<u8>> {
    let mut t: Vec<u8> = s.bytes().filter(|c| !matches!(c, b' ' | b'\t' | b'\n' | 0x0c | b'\r')).collect();
    if t.len() % 4 == 0 {
        for _ in 0..2 {
            if t.last() == Some(&b'=') {
                t.pop();
            }
        }
    }
    if t.len() % 4 == 1 {
        return None;
    }
    let mut out = Vec::new();
    let (mut acc, mut bits) = (0u32, 0u32);
    for c in t {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        acc = (acc << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((acc >> bits) & 0xff) as u8);
        }
    }
    Some(out)
}
/// `meshOf(e)` of asm-envelope.js: does an entry hold readable triangles?
pub fn envelope_readable(e: &Value) -> bool {
    let (Some(pos), Some(idx)) = (e.get("pos").and_then(Value::as_str).and_then(atob), e.get("idx").and_then(Value::as_str).and_then(atob))
    else {
        return false;
    };
    if pos.len() % 8 != 0 || idx.len() % 4 != 0 {
        return false;
    }
    let nv = pos.len() / 24;
    if nv == 0 || (pos.len() / 8) % 3 != 0 || idx.is_empty() || (idx.len() / 4) % 3 != 0 || ((idx.len() / 12) as f64) > MAX_TRIS {
        return false;
    }
    let finite = pos.chunks_exact(8).all(|c| c.try_into().map(f64::from_le_bytes).is_ok_and(f64::is_finite));
    finite && idx.chunks_exact(4).all(|c| c.try_into().map(u32::from_le_bytes).is_ok_and(|v| (v as usize) < nv))
}
fn non_neg(v: Option<&Value>) -> Value {
    jv::num(jv::as_num(v).filter(|x| x.is_finite() && *x > 0.0).unwrap_or(0.0))
}
/// `readEnvelope(raw)`: the entry of a file, cleaned; none when there is none or it cannot be read.
pub fn read_envelope(raw: Option<&Value>) -> Option<Value> {
    let raw = raw.filter(|r| jv::truthy(Some(r)) && obj_like(r))?;
    if !raw.get("pos").is_some_and(Value::is_string) || !raw.get("idx").is_some_and(Value::is_string) || !envelope_readable(raw) {
        return None;
    }
    let parts = match raw.get("parts") {
        Some(Value::Array(a)) => Value::Array(a.iter().filter(|x| x.is_string()).cloned().collect()),
        _ => Value::Null,
    };
    let s = raw.get("stats").filter(|s| jv::truthy(Some(s)) && obj_like(s));
    let mut stats = Map::new();
    for k in ["parts", "before", "after", "pieces", "used", "lostx", "losty", "lostz"] {
        stats.insert(k.into(), non_neg(s.and_then(|s| s.get(k))));
    }
    Some(
        json!({"detail": non_neg(raw.get("detail")), "under": non_neg(raw.get("under")), "parts": parts, "show": raw.get("show") != Some(&Value::Bool(false)),
        "sig": raw.get("sig").and_then(Value::as_str).unwrap_or(""), "stats": stats, "pos": raw["pos"], "idx": raw["idx"]}),
    )
}

// ------------------------------------------------------------------------------------------------ asm-cuts-read.js and asm-mount-read.js
/// `CUT_SHAPES`.
pub const CUT_SHAPES: [&str; 3] = ["round", "slot", "rect"];
/// `MAX_CUTS`.
pub const MAX_CUTS: usize = 500;
/// `MAX_SIZE`.
pub const MAX_SIZE: f64 = 1e6;
fn size(v: Option<&Value>) -> Option<f64> {
    jv::finite(v).filter(|x| *x > 0.0 && *x <= MAX_SIZE)
}
/// `cutSizes(c)`: the numbers of a cut, cleaned, or none when they cannot make a cut.
pub fn cut_sizes(c: Option<&Value>) -> Option<Value> {
    let c = c.filter(|c| jv::truthy(Some(c)))?;
    let shape = c.get("shape").and_then(Value::as_str).filter(|s| CUT_SHAPES.contains(s))?;
    let none = matches!(c.get("depth"), None | Some(Value::Null));
    let depth = if none { None } else { size(c.get("depth")) };
    if depth.is_none() && !none {
        return None;
    }
    let depth_v = depth.map_or(Value::Null, jv::num);
    if shape == "round" {
        let d = size(c.get("d"))?;
        return Some(json!({"shape": "round", "d": jv::num(d), "depth": depth_v}));
    }
    let (l, w) = (size(c.get("length"))?, size(c.get("width"))?);
    if shape == "slot" && l < w {
        return None;
    }
    let angle = jv::finite(c.get("angle")).filter(|a| a.abs() <= 3600.0).unwrap_or(0.0);
    Some(json!({"shape": shape, "length": jv::num(l), "width": jv::num(w), "angle": jv::num(angle), "depth": depth_v}))
}
/// `readCuts(raw, instIds, readPlane, take)`.
pub fn read_cuts(
    raw: Option<&Value>,
    inst_ids: &HashSet<String>,
    read_plane: &dyn Fn(Option<&Value>) -> Result<Option<Value>, String>,
    take: Take,
) -> Vec<Value> {
    let mut out = Vec::new();
    for c in jv::arr(raw).iter().take(MAX_CUTS) {
        let Some(sizes) = cut_sizes(Some(c)) else { continue };
        let Some(face) = c.get("face").filter(|f| jv::truthy(Some(f))) else { continue };
        let inst = face.get("inst").and_then(Value::as_str).filter(|i| inst_ids.contains(*i));
        let at = c
            .get("at")
            .and_then(Value::as_array)
            .filter(|a| a.len() == 3 && a.iter().all(|v| jv::finite(Some(v)).is_some_and(|x| x.abs() <= 1e7)));
        let (Some(inst), Some(at)) = (inst, at) else { continue };
        let Ok(plane) = read_plane(face.get("plane")) else { continue };
        let Ok(id) = take(c.get("id"), 'c') else { continue };
        let Some(plane) = plane else { continue };
        let name = match c.get("name").and_then(Value::as_str) {
            Some(n) if !js::trim(n).is_empty() => js::slice16(n, 80),
            _ => id.clone(),
        };
        let mut q = Map::new();
        q.insert("id".into(), id.into());
        q.insert("name".into(), name.into());
        q.insert("face".into(), json!({"inst": inst, "plane": plane}));
        q.insert("at".into(), Value::Array(at.clone()));
        if let Some(s) = sizes.as_object() {
            for (k, v) in s {
                q.insert(k.clone(), v.clone());
            }
        }
        let mut seen = HashSet::new();
        let parts: Vec<Value> = jv::arr(c.get("parts"))
            .iter()
            .filter(|x| x.as_str().is_some_and(|s| inst_ids.contains(s)))
            .filter(|x| seen.insert(x.as_str().unwrap_or("").to_string()))
            .cloned()
            .collect();
        q.insert("parts".into(), Value::Array(parts));
        out.push(Value::Object(q));
    }
    out
}
/// `MAX_MOUNTS`.
pub const MAX_MOUNTS: usize = 500;
/// `DEPTHS`.
pub const MOUNT_DEPTHS: [&str; 2] = ["wall", "through"];
/// `readMounts(raw, asm, take)`.
pub fn read_mounts(raw: Option<&Value>, asm: &Value, take: Take) -> Vec<Value> {
    let ids: HashSet<String> = jv::arr(asm.get("instances")).iter().map(|i| js::str_of(i.get("id"))).collect();
    let cuts: HashSet<String> = jv::arr(asm.get("cuts")).iter().map(|c| js::str_of(c.get("id"))).collect();
    let sets: HashSet<String> = jv::arr(asm.get("holeSets")).iter().map(|c| js::str_of(c.get("id"))).collect();
    let mut out = Vec::new();
    for m in jv::arr(raw).iter().take(MAX_MOUNTS) {
        let inst = m.get("inst").and_then(Value::as_str).filter(|s| ids.contains(*s));
        let onto = m.get("onto").and_then(Value::as_str).filter(|s| ids.contains(*s));
        let depth = m.get("depth").and_then(Value::as_str).filter(|d| MOUNT_DEPTHS.contains(d));
        let (true, Some(inst), Some(onto), Some(depth)) = (jv::truthy(Some(m)), inst, onto, depth) else { continue };
        let Ok(id) = take(m.get("id"), 'm') else { continue };
        let mut seen = HashSet::new();
        let mine: Vec<Value> = jv::arr(m.get("cuts"))
            .iter()
            .filter(|c| c.as_str().is_some_and(|s| cuts.contains(s)))
            .filter(|c| seen.insert(c.as_str().unwrap_or("").to_string()))
            .cloned()
            .collect();
        if mine.is_empty() {
            continue;
        }
        let set = m.get("set").and_then(Value::as_str).filter(|s| sets.contains(*s));
        out.push(json!({"id": id, "inst": inst, "onto": onto, "cuts": mine, "set": set, "depth": depth}));
    }
    out
}

// ------------------------------------------------------------------------------------------------ assist-record.js
fn b64_text(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'+' | b'/' | b'='))
}
/// `/^[0-9a-z]+-[0-9a-z]+$/`.
fn hash_text(s: &str) -> bool {
    let ok = |x: &str| !x.is_empty() && x.bytes().all(|c| c.is_ascii_digit() || c.is_ascii_lowercase());
    s.split_once('-').is_some_and(|(a, b)| ok(a) && ok(b))
}
fn bad_unit(c: char) -> bool {
    matches!(c, '\u{0}'..='\u{1f}' | '\u{7f}'..='\u{9f}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}
fn step_str(v: Option<&Value>, n: usize) -> String {
    match v.and_then(Value::as_str) {
        Some(s) => js::slice16(&s.chars().map(|c| if bad_unit(c) { ' ' } else { c }).collect::<String>(), n),
        None => String::new(),
    }
}
fn blobs_of(raw: &Value) -> Map<String, Value> {
    let mut b = Map::new();
    if let Some(o) = raw.as_object() {
        for (h, z) in js_entries_of(o) {
            if hash_text(h) && z.as_str().is_some_and(b64_text) {
                b.insert(h.clone(), z.clone());
            }
        }
    }
    b
}
fn js_entries_of(o: &Map<String, Value>) -> Vec<(&String, &Value)> {
    crate::drawing_dim_store::js_entries(o)
}
/// `cleanSteps(raw)`: the assistant's steps as a file keeps them, or none.
pub fn clean_steps(raw: Option<&Value>) -> Option<Value> {
    let raw = raw.filter(|r| jv::truthy(Some(r)) && r.is_object())?;
    if jv::as_num(raw.get("v")) != Some(1.0) {
        return None;
    }
    let all = raw.get("rows").and_then(Value::as_array)?;
    let mut rows: Vec<Value> = Vec::new();
    for r in all.iter().skip(all.len().saturating_sub(2000)) {
        let id = r.get("id").and_then(Value::as_str).filter(|s| js::len16(s) <= 40);
        let z = r.get("z").and_then(Value::as_str).filter(|z| b64_text(z));
        let at = jv::finite(r.get("at"));
        let (true, Some(id), Some(z), Some(at)) = (jv::truthy(Some(r)), id, z, at) else {
            rows.clear();
            continue;
        };
        let n = jv::int(r.get("n")).filter(|x| *x >= 0.0).unwrap_or(0.0);
        let mut o = Map::new();
        o.insert("id".into(), id.into());
        o.insert("at".into(), jv::num(at));
        o.insert("who".into(), step_str(r.get("who"), 40).into());
        o.insert("did".into(), step_str(r.get("did"), 200).into());
        o.insert("tool".into(), step_str(r.get("tool"), 80).into());
        o.insert("s".into(), step_str(r.get("s"), 40).into());
        o.insert("n".into(), jv::num(n));
        o.insert("b".into(), step_str(r.get("b"), 60).into());
        o.insert("h".into(), step_str(r.get("h"), 60).into());
        o.insert("z".into(), z.into());
        if jv::truthy(r.get("d")) {
            o.insert("d".into(), 1.into());
        }
        if let Some(l) = r.get("r").and_then(Value::as_array) {
            let refs: Vec<Value> = l.iter().filter(|h| h.as_str().is_some_and(hash_text)).take(2000).cloned().collect();
            if !refs.is_empty() {
                o.insert("r".into(), Value::Array(refs));
            }
        }
        if let Some(k @ ("a" | "d")) = r.get("k").and_then(Value::as_str) {
            o.insert("k".into(), k.into());
        }
        if jv::truthy(r.get("in")) {
            o.insert("in".into(), step_str(r.get("in"), 80).into());
        }
        rows.push(Value::Object(o));
    }
    if rows.last().is_some_and(|r| r.get("d").is_some()) {
        return None;
    }
    let dropped = jv::int(raw.get("dropped")).filter(|x| *x > 0.0).unwrap_or(0.0);
    let mut out = Map::new();
    out.insert("v".into(), 1.into());
    out.insert("dropped".into(), jv::num(dropped));
    let keep = !rows.is_empty() || dropped != 0.0;
    out.insert("rows".into(), Value::Array(rows));
    if let Some(b) = raw.get("blobs").filter(|b| jv::truthy(Some(b)) && obj_like(b)) {
        let b = blobs_of(b);
        if !b.is_empty() {
            out.insert("blobs".into(), Value::Object(b));
        }
    }
    if keep { Some(Value::Object(out)) } else { None }
}

// ------------------------------------------------------------------------------------------------ part-talk.js
/// `LIMITS` of part-talk.js.
pub const TALK_TURNS: usize = 2000;
pub const TALK_CHARS: usize = 8000;
pub const TALK_STEPS: usize = 50;
pub const TALK_LABEL: usize = 200;
pub const TALK_WHO: usize = 40;
pub const TALK_TOOL: usize = 60;
const CUT: &str = " […]";
fn talk_bad(c: char) -> bool {
    matches!(c, '\u{0}'..='\u{8}' | '\u{b}'..='\u{1f}' | '\u{7f}'..='\u{9f}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}
fn talk_words(v: Option<&Value>, max: usize) -> String {
    let s = js::str_of(v);
    let mut t = String::new();
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        if c == '\r' {
            if it.peek() == Some(&'\n') {
                it.next();
            }
            t.push('\n');
        } else {
            t.push(c);
        }
    }
    let t: String = t.chars().map(|c| if talk_bad(c) { ' ' } else { c }).collect();
    if js::len16(&t) <= max {
        return t;
    }
    // never half of a character pair: slice16 keeps whole characters, so a lone half cannot be here
    js::slice16(&t, max.saturating_sub(js::len16(CUT))) + CUT
}
fn talk_line(v: Option<&Value>, max: usize) -> String {
    let w = talk_words(v, 4 * max);
    let mut out = String::new();
    let mut gap = false;
    for c in w.chars() {
        if js::is_ws(c) {
            gap = true;
        } else {
            if gap && !out.is_empty() {
                out.push(' ');
            }
            gap = false;
            out.push(c);
        }
    }
    js::slice16(js::trim(&out), max)
}
/// `/^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(\.\d{1,3})?Z$/`.
fn is_time(s: &str) -> bool {
    let b = s.as_bytes();
    let d = |i: usize| b.get(i).is_some_and(u8::is_ascii_digit);
    let fixed = (0..4).all(d)
        && b.get(4) == Some(&b'-')
        && d(5)
        && d(6)
        && b.get(7) == Some(&b'-')
        && d(8)
        && d(9)
        && b.get(10) == Some(&b'T')
        && d(11)
        && d(12)
        && b.get(13) == Some(&b':')
        && d(14)
        && d(15)
        && b.get(16) == Some(&b':')
        && d(17)
        && d(18);
    if !fixed {
        return false;
    }
    match b.get(19..) {
        Some(b"Z") => true,
        Some(r) if r.len() >= 3 && r[0] == b'.' && r[r.len() - 1] == b'Z' => {
            (1..=3).contains(&(r.len() - 2)) && r[1..r.len() - 1].iter().all(u8::is_ascii_digit)
        }
        _ => false,
    }
}
fn time_of(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) if is_time(s) => s.clone(),
        Some(x) => match jv::as_num(Some(x)).filter(|n| n.is_finite() && n.abs() < 8e15) {
            Some(ms) => crate::asm_read17::utc_of(ms),
            None => String::new(),
        },
        None => String::new(),
    }
}
fn is_turn_id(s: &str) -> bool {
    s.strip_prefix('t').is_some_and(|r| (1..=30).contains(&r.len()) && r.bytes().all(|c| c.is_ascii_digit() || c.is_ascii_lowercase()))
}
fn clean_talk_step(s: Option<&Value>) -> Option<Value> {
    let s = s.filter(|s| s.is_object())?;
    let label = talk_line(s.get("label"), TALK_LABEL);
    if label.is_empty() {
        return None;
    }
    let mut out = Map::new();
    out.insert("label".into(), label.into());
    out.insert("tool".into(), talk_line(s.get("tool"), TALK_TOOL).into());
    out.insert("at".into(), time_of(s.get("at")).into());
    if let Some(p) = s.get("point").and_then(Value::as_str).filter(|p| {
        p.strip_prefix('p').is_some_and(|r| (1..=40).contains(&r.len()) && r.bytes().all(|c| c.is_ascii_digit() || c.is_ascii_lowercase()))
    }) {
        out.insert("point".into(), p.into());
    }
    Some(Value::Object(out))
}
fn clean_turn(v: Option<&Value>, new_id: &mut dyn FnMut() -> String) -> Option<Value> {
    let v = v.filter(|v| v.is_object())?;
    let id = v.get("id").and_then(Value::as_str).filter(|s| is_turn_id(s)).map_or_else(new_id, str::to_string);
    let list = jv::arr(v.get("steps"));
    let steps: Vec<Value> = list.iter().take(4 * TALK_STEPS).filter_map(|s| clean_talk_step(Some(s))).collect();
    let steps: Vec<Value> = steps.iter().skip(steps.len().saturating_sub(TALK_STEPS)).cloned().collect();
    let t = json!({"id": id, "at": time_of(v.get("at")), "who": talk_line(v.get("who"), TALK_WHO), "asked": talk_words(v.get("asked"), TALK_CHARS), "answered": talk_words(v.get("answered"), TALK_CHARS), "steps": steps});
    if !jv::s(&t, "asked").is_empty() || !jv::s(&t, "answered").is_empty() || !jv::arr(t.get("steps")).is_empty() { Some(t) } else { None }
}
/// `cleanTalk(v)`: a file's `talk` → clean, or none when there is nothing to keep (tick off and no turns). `new_id` makes a fresh turn id (the JS draws one from the clock and a random number).
pub fn clean_talk(v: Option<&Value>, new_id: &mut dyn FnMut() -> String) -> Option<Value> {
    let v = v.filter(|v| v.is_object())?;
    let all: Vec<Value> = jv::arr(v.get("turns")).iter().filter_map(|t| clean_turn(Some(t), new_id)).collect();
    let over = all.len().saturating_sub(TALK_TURNS);
    let mut turns: Vec<Value> = all.into_iter().skip(over).collect();
    let mut ids: HashSet<String> = HashSet::new();
    for t in &mut turns {
        while ids.contains(jv::s(t, "id")) {
            jv::set(t, "id", new_id().into());
        }
        ids.insert(jv::s(t, "id").to_string());
    }
    let d =
        v.get("dropped").and_then(Value::as_f64).filter(|x| x.fract() == 0.0 && *x > 0.0 && *x <= 9_007_199_254_740_991.0).unwrap_or(0.0);
    let dropped = d + over as f64;
    let keep = jv::is_true(v.get("keep"));
    if !keep && turns.is_empty() {
        return None;
    }
    let mut out = Map::new();
    out.insert("keep".into(), keep.into());
    out.insert("turns".into(), Value::Array(turns));
    if dropped != 0.0 {
        out.insert("dropped".into(), jv::num(dropped));
    }
    Some(Value::Object(out))
}

// ------------------------------------------------------------------------------------------------ drawing-set.js
/// `MAX_DRAWINGS`.
pub const MAX_DRAWINGS: usize = 20;
/// `NAME_MAX` of drawing-set.js.
pub const SET_NAME_MAX: usize = 60;
/// `cleanName(s)` of drawing-set.js.
pub fn set_clean_name(s: &str) -> String {
    let mut out = String::new();
    let mut gap = false;
    for c in s.chars() {
        if js::is_ws(c) {
            gap = true;
        } else {
            if gap {
                out.push(' ');
            }
            gap = false;
            out.push(c);
        }
    }
    // leading and trailing runs of white space were folded to one space above: trim them
    js::slice16(js::trim(&out), SET_NAME_MAX)
}
/// `readDrawingSet(j, read, bad)`: a file's drawing set; `read` checks one drawing. Fails on a bad one.
pub fn read_drawing_set(j: Option<&Value>, read: &dyn Fn(&Value) -> Result<Value, String>, bad: &str) -> Result<Value, String> {
    let fail = || bad.to_string();
    let j = j.filter(|j| jv::truthy(Some(j)) && obj_like(j)).ok_or_else(fail)?;
    let list = j.get("list").and_then(Value::as_array).filter(|l| !l.is_empty() && l.len() <= MAX_DRAWINGS).ok_or_else(fail)?;
    let at = jv::int(j.get("at")).filter(|a| *a >= 0.0 && *a < list.len() as f64).ok_or_else(fail)?;
    let mut out = Vec::new();
    for (i, e) in list.iter().enumerate() {
        let name = e.get("name").and_then(Value::as_str).map(set_clean_name).unwrap_or_default();
        if name.is_empty() {
            return Err(fail());
        }
        match e.get("drawing") {
            Some(d) if (i as f64) != at && jv::truthy(Some(d)) => out.push(json!({"name": name, "drawing": read(d)?})),
            _ => out.push(json!({"name": name})),
        }
    }
    Ok(json!({"at": jv::num(at), "list": out}))
}

// ------------------------------------------------------------------------------------------------ named-views.js: the home view
/// `readHome(raw, doc)`: the home view of an opened file (doc.savedViews already read) → { home, bad }.
pub fn read_home(raw: Option<&Value>, doc: &Value) -> Value {
    let Some(raw) = raw.filter(|r| !r.is_null()) else { return json!({"home": null, "bad": false}) };
    if raw.is_object() || raw.is_array() {
        if let Some(v) = raw.get("view").and_then(Value::as_str)
            && !crate::named_views::find_view(doc, v).is_null()
        {
            return json!({"home": {"view": v}, "bad": false});
        }
        if crate::named_views::good_cam(raw.get("cam")) {
            return json!({"home": {"cam": crate::named_views::copy_cam(&raw["cam"])}, "bad": false});
        }
    }
    json!({"home": null, "bad": true})
}

// ------------------------------------------------------------------------------------------------ named-selections.js
/// `MAX_SETS`.
pub const MAX_SETS: usize = 200;
/// `NAME_MAX` of named-selections.js.
pub const SEL_NAME_MAX: usize = 80;
/// `MAX_ITEMS`.
pub const MAX_ITEMS: usize = 20_000;
/// `goodLine(v)` of lineage.js: `/^[A-Za-z0-9_.:@~#|?\/-]{1,800}$/`.
pub fn good_line(v: Option<&Value>) -> bool {
    v.and_then(Value::as_str)
        .is_some_and(|s| (1..=800).contains(&s.len()) && s.bytes().all(|c| c.is_ascii_alphanumeric() || b"_.:@~#|?/-".contains(&c)))
}
fn num3(v: Option<&Value>) -> bool {
    v.and_then(Value::as_array).is_some_and(|a| a.len() == 3 && a.iter().all(|x| jv::finite(Some(x)).is_some()))
}
fn at_key(r: &Value) -> String {
    r.get("at").and_then(Value::as_array).map_or(String::new(), |a| a.iter().map(|x| js::string_of(Some(x))).collect::<Vec<_>>().join(","))
}
/// `itemKey(it)`: one text per distinct thing.
pub fn item_key(it: &Value) -> String {
    match jv::s(it, "k") {
        "f" => format!("f:{}@{}", jv::s(&it["ref"], "name"), at_key(&it["ref"])),
        "e" => {
            let mut faces: Vec<String> = jv::arr(it["ref"].get("faces")).iter().map(|x| js::string_of(Some(x))).collect();
            faces.sort_by(|a, b| js::cmp16(a, b));
            format!("e:{}@{}", faces.join("|"), at_key(&it["ref"]))
        }
        "p" => format!("p:{}", jv::arr(it.get("p")).iter().map(|x| js::string_of(Some(x))).collect::<Vec<_>>().join(",")),
        k => format!("{k}:{}", js::string_of(it.get("id"))),
    }
}
/// `cleanItem(raw)`: a clean copy of an item, or none when it is not one.
pub fn clean_item(raw: Option<&Value>) -> Option<Value> {
    let raw = raw.filter(|r| jv::truthy(Some(r)) && r.is_object())?;
    let k = raw.get("k").and_then(Value::as_str).filter(|k| matches!(*k, "f" | "e" | "p" | "b" | "i"))?;
    match k {
        "f" => {
            let r = raw.get("ref").filter(|r| jv::truthy(Some(r)))?;
            let name = r.get("name").and_then(Value::as_str).filter(|n| !n.is_empty() && js::len16(n) <= 300)?;
            if r.get("at").is_some() && !num3(r.get("at")) {
                return None;
            }
            let mut o = Map::new();
            o.insert("name".into(), name.into());
            if jv::truthy(r.get("at")) {
                o.insert("at".into(), r["at"].clone());
            }
            if good_line(r.get("line")) {
                o.insert("line".into(), r["line"].clone());
            }
            Some(json!({"k": "f", "ref": o}))
        }
        "e" => {
            let r = raw.get("ref").filter(|r| jv::truthy(Some(r)))?;
            let faces = r
                .get("faces")
                .and_then(Value::as_array)
                .filter(|f| (1..=8).contains(&f.len()) && f.iter().all(|x| x.as_str().is_some_and(|s| js::len16(s) <= 300)))?;
            if r.get("at").is_some() && !num3(r.get("at")) {
                return None;
            }
            let mut o = Map::new();
            o.insert("faces".into(), Value::Array(faces.clone()));
            if jv::truthy(r.get("at")) {
                o.insert("at".into(), r["at"].clone());
            }
            if let Some(l) =
                r.get("lines").and_then(Value::as_array).filter(|l| l.len() == 2 && l.iter().all(|x| x.is_null() || good_line(Some(x))))
            {
                o.insert("lines".into(), Value::Array(l.clone()));
            }
            Some(json!({"k": "e", "ref": o}))
        }
        "p" => num3(raw.get("p")).then(|| json!({"k": "p", "p": raw["p"]})),
        _ => raw.get("id").and_then(Value::as_str).filter(|s| !s.is_empty() && js::len16(s) <= 300).map(|id| json!({"k": k, "id": id})),
    }
}
fn clean_items(raw: Option<&Value>) -> Vec<Value> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut out = Vec::new();
    for r in jv::arr(raw) {
        let Some(it) = clean_item(Some(r)) else { continue };
        if out.len() >= MAX_ITEMS || !seen.insert(item_key(&it)) {
            continue;
        }
        out.push(it);
    }
    out
}
fn sel_name(v: Option<&Value>) -> String {
    js::slice16(js::trim(&js::strip_ctrl(&js::str_of(v))), SEL_NAME_MAX)
}
/// `readSets(raw)`: the sets of a file → { sets, bad }.
pub fn read_sets(raw: Option<&Value>) -> Value {
    let Some(list) = raw.and_then(Value::as_array) else {
        return json!({"sets": [], "bad": raw.is_some_and(|r| !r.is_null())});
    };
    let mut sets: Vec<Value> = Vec::new();
    let mut ids: HashSet<String> = HashSet::new();
    for r in list {
        let id = r.get("id").and_then(Value::as_str).filter(|s| s.strip_prefix('s').is_some_and(|d| dig(d, 1, 9) && !d.starts_with('0')));
        let (true, Some(id)) = (jv::truthy(Some(r)) && r.is_object(), id) else { continue };
        if ids.contains(id) || sets.len() >= MAX_SETS {
            continue;
        }
        let name = sel_name(r.get("name"));
        if name.is_empty() {
            continue;
        }
        ids.insert(id.to_string());
        sets.push(json!({"id": id, "name": name, "items": clean_items(r.get("items"))}));
    }
    let mut used: HashSet<String> = HashSet::new();
    for s in &mut sets {
        let base = jv::s(s, "name").to_string();
        let mut nm = base.clone();
        let mut n = 2usize;
        while used.contains(&nm.to_lowercase()) {
            let keep = SEL_NAME_MAX.saturating_sub(n.to_string().len() + 1);
            nm = format!("{} {n}", js::slice16(&base, keep));
            n += 1;
        }
        used.insert(nm.to_lowercase());
        jv::set(s, "name", nm.into());
    }
    json!({"sets": sets, "bad": false})
}
