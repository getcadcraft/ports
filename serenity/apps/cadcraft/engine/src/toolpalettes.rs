//! toolpalettes.js (0.17.0) — tool palettes (0.14 MW.238): tabs of a person's own tools. No panel (that is toolpalettes-ui.js).
//!
//! A set is `{ format: 'cadcraft-toolpalettes', version: 1, tabs: [{ id, name, tools: [tool] }], size, open, active }`; a tool is a plain
//! record of kind `block`, `hatch` or `command`. What comes from storage or a file is untrusted: everything goes through [`clean_tool`].
//! Records are JSON values (the file is the same JSON), in the key order the JS writes them.
//!
//! The ids the JS makes from the clock and `Math.random` come from an [`IdGen`] (clock and random number given). A block tool's
//! definitions are checked as a clipboard copy is (`checkDef` -> `readClip` with `includeRecords: false`): that check is given to
//! [`clean_tool`] / [`read_set`] / [`clean_set`] as a function, because [`crate::clip::read_clip`] has no `includeRecords` switch;
//! `blockToolFromRef`, `blockToolFromDrawing`, `checkDef` and the thumbnails are not in this file (see the ledger).
#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap,
    clippy::should_implement_trait
)]

use cc_cad::js;
use cc_cad_geom::drawing_content::BUILTIN_PATTERNS;
use cc_cad_geom::hatch_gradient::{clean_gradient, to_value as gradient_value};
use cc_cad_geom::hatch_real::{real_name, real_of, real_props};
use serde_json::{Map, Value, json};
use std::collections::HashSet;

pub const TP_STORE: &str = "cadcraft.toolpalettes";
pub const TP_FORMAT: &str = "cadcraft-toolpalettes";
pub const TP_VERSION: u64 = 1;
pub const TP_EXT: &str = ".cctoolpalette";
pub const TP_SIZES: [&str; 3] = ["small", "large", "list"];
pub const LIMIT_TABS: usize = 100;
pub const LIMIT_TOOLS: usize = 5000;
pub const LIMIT_NAME: usize = 80;
pub const LIMIT_MACRO: usize = 4000;
pub const LIMIT_CHARS: usize = 40_000_000;

/// `checkDef(block, def)`'s answer: the checked `{ blocks, layers, units }` or the reason.
pub type CheckDef<'a> = &'a dyn Fn(&Value, &Value) -> Result<Value, String>;

/// `clean(s, n)`: text with control characters made spaces, trimmed, cut to `n` UTF-16 units.
pub fn clean(v: Option<&Value>, n: usize) -> String {
    let s = match v {
        None | Some(Value::Null) => String::new(),
        Some(v) => js::to_js_string(v),
    };
    let s: String = s.chars().map(|c| if (c as u32) < 0x20 || c as u32 == 0x7f { ' ' } else { c }).collect();
    js::slice16(js::trim(&s), n)
}
fn clean_s(s: &str, n: usize) -> String {
    clean(Some(&Value::String(s.into())), n)
}

/// `num(v, d, ok)`.
fn num(v: Option<&Value>, d: Option<f64>, ok: &dyn Fn(f64) -> bool) -> Option<f64> {
    match v {
        Some(Value::Number(n)) => {
            let x = n.as_f64()?;
            if x.is_finite() && x.abs() <= 1e12 && ok(x) { Some(x) } else { d }
        }
        _ => d,
    }
}
fn nv(x: f64) -> Value {
    cc_cad::entity::num(x)
}
fn id_ok(v: Option<&Value>) -> bool {
    v.and_then(Value::as_str)
        .is_some_and(|s| (1..=40).contains(&s.len()) && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-'))
}
fn is_int(v: Option<&Value>) -> Option<i64> {
    let x = v?.as_f64()?;
    if x.fract() == 0.0 && x.abs() <= 9.0e15 { Some(x as i64) } else { None }
}
/// `color(c)`.
pub fn color(c: Option<&Value>) -> Value {
    if let Some(i) = is_int(c)
        && (0..=256).contains(&i)
    {
        return json!(i);
    }
    if let Some(s) = c.and_then(Value::as_str)
        && s.len() == 7
        && s.starts_with('#')
        && s[1..].chars().all(|d| d.is_ascii_hexdigit())
    {
        return json!(s);
    }
    Value::Null
}

fn base36(mut n: u64) -> String {
    if n == 0 {
        return "0".into();
    }
    let mut d = Vec::new();
    while n > 0 {
        d.push(char::from_digit((n % 36) as u32, 36).unwrap_or('0'));
        n /= 36;
    }
    d.iter().rev().collect()
}

/// `newId()`: `'p' + Date.now().toString(36) + (seq++).toString(36) + Math.floor(Math.random() * 1296).toString(36)`.
#[derive(Clone, Debug, Default)]
pub struct IdGen {
    pub seq: u64,
    /// `Date.now()` (milliseconds)
    pub now: u64,
    /// `Math.random()` (0 <= r < 1), taken from the caller on each id
    pub random: f64,
}
impl IdGen {
    pub fn new(now: u64) -> Self {
        IdGen { seq: 0, now, random: 0.5 }
    }
    pub fn next(&mut self) -> String {
        let s = self.seq;
        self.seq += 1;
        format!("p{}{}{}", base36(self.now), base36(s), base36((self.random * 1296.0).floor() as u64))
    }
}

/// `emptySet()`.
pub fn empty_set() -> Value {
    json!({ "format": TP_FORMAT, "version": TP_VERSION, "tabs": [], "size": "large", "open": false, "active": "" })
}
/// `newTab(name)`.
pub fn new_tab(ids: &mut IdGen, name: &str) -> Value {
    json!({ "id": ids.next(), "name": clean_s(name, LIMIT_NAME), "tools": [] })
}

/// `uniqueName(taken, name)`: a name not yet in `taken` (any case): "Name", "Name (2)", ...
pub fn unique_name(taken: &[String], name: &str) -> String {
    let have: HashSet<String> = taken.iter().map(|n| n.to_lowercase()).collect();
    let (mut out, mut k) = (name.to_string(), 2);
    while have.contains(&out.to_lowercase()) {
        out = format!("{name} ({k})");
        k += 1;
    }
    out
}

/// `moveItem(list, from, to)`: move `list[from]` so that it ends at index `to` (clamped) -> whether something moved.
pub fn move_item<T>(list: &mut Vec<T>, from: i64, to: i64) -> bool {
    if from < 0 || from >= list.len() as i64 {
        return false;
    }
    let t = to.clamp(0, list.len() as i64 - 1);
    if t == from {
        return false;
    }
    let x = list.remove(from as usize);
    list.insert(t as usize, x);
    true
}

/// `defDrawing(tool)`: the definitions as a "drawing" blockcopy.js can copy from.
pub fn def_drawing(tool: &Value) -> Value {
    let d = &tool["def"];
    json!({ "blocks": d["blocks"], "layers": d["layers"], "entities": [], "meta": { "units": d["units"] } })
}

/// `layerLook(l)`.
pub fn layer_look(l: Option<&Value>) -> Value {
    let Some(m) = l.and_then(Value::as_object) else { return Value::Null };
    let mut o = Map::new();
    o.insert("name".into(), json!(clean(m.get("name"), 255)));
    let c = color(m.get("color"));
    o.insert("color".into(), if c.is_null() { json!(7) } else { c });
    o.insert("plot".into(), json!(m.get("plot") != Some(&Value::Bool(false))));
    if let Some(lt) = m.get("linetype").and_then(Value::as_str)
        && !lt.is_empty()
    {
        o.insert("linetype".into(), json!(clean_s(lt, 255)));
    }
    Value::Object(o)
}

/// `cleanLines(v)`: pattern families of a file, or None.
pub fn clean_lines(v: Option<&Value>) -> Option<Value> {
    let a = v?.as_array().filter(|a| !a.is_empty() && a.len() <= 1000)?;
    let any = |_: f64| true;
    let mut out = Vec::new();
    for f in a {
        let m = f.as_object()?;
        for k in ["angle", "x", "y", "dx", "dy"] {
            num(m.get(k), None, &any)?;
        }
        let dashes: Vec<Value> = match m.get("dashes") {
            Some(Value::Array(d)) => d.iter().take(100).filter(|n| num(Some(n), None, &any).is_some()).cloned().collect(),
            _ => Vec::new(),
        };
        out.push(json!({ "angle": m["angle"], "x": m["x"], "y": m["y"], "dx": m["dx"], "dy": m["dy"], "dashes": dashes }));
    }
    Some(Value::Array(out))
}

/// `hatchSettings(tool)`: what HATCH keeps as its current settings for this tool.
pub fn hatch_settings(tool: &Value) -> Value {
    let mut own = Map::new();
    if js::truthy(tool.get("layer")) {
        own.insert("layer".into(), tool["layer"].clone());
    }
    let c = tool.get("color");
    if !matches!(c, None | Some(Value::Null)) && tool.get("pattern") != Some(&json!("GRADIENT")) {
        own.insert("color".into(), tool["color"].clone());
    }
    let mut o = Map::new();
    o.insert("pattern".into(), tool["pattern"].clone());
    o.insert("scale".into(), tool["scale"].clone());
    o.insert("angle".into(), nv(tool["angle"].as_f64().unwrap_or(f64::NAN) * std::f64::consts::PI / 180.0));
    o.insert("own".into(), Value::Object(own));
    if js::truthy(tool.get("gradient")) {
        o.insert("grad".into(), tool["gradient"].clone());
    }
    if js::truthy(tool.get("real")) {
        o.insert("real".into(), tool["real"].clone());
    }
    Value::Object(o)
}

/// `commandTool(name, macro)`.
pub fn command_tool(ids: &mut IdGen, name: &str, macro_text: &str) -> Value {
    let id = ids.next();
    let n = clean_s(name, LIMIT_NAME);
    let n = if n.is_empty() { clean_s(macro_text, LIMIT_NAME) } else { n };
    json!({ "id": id, "kind": "command", "name": n, "macro": js::slice16(macro_text, LIMIT_MACRO) })
}

/// `hatchToolFromEntity(doc, e)`: a hatch tool from a hatch of the drawing (`layer_def` = the drawing's layer by name).
/// -> `{ tool }` | `{ error, why? }`.
pub fn hatch_tool_from_entity(ids: &mut IdGen, layer_def: &dyn Fn(&str) -> Option<Value>, e: &Value) -> Value {
    if e.get("type") != Some(&json!("hatch")) {
        return json!({ "error": "nohatch" });
    }
    let grad = e
        .get("xd")
        .and_then(|x| x.get(cc_cad_geom::hatch_gradient::GRAD_APP))
        .and_then(Value::as_array)
        .filter(|x| !x.is_empty())
        .and_then(|x| {
            let text: String = x.iter().map(|r| r.get(1).filter(|v| !v.is_null()).map_or_else(String::new, js::to_js_string)).collect();
            clean_gradient(&serde_json::from_str::<Value>(&text).ok()?)
        });
    let real = real_of(&cc_cad::entity::Entity::from_value(e));
    let layer = if js::truthy(e.get("layer")) { js::to_js_string(&e["layer"]) } else { "0".into() };
    let look = layer_def(&layer).map_or(Value::Null, |l| layer_look(Some(&l)));
    let id = ids.next();
    let mut base = Map::new();
    base.insert("id".into(), json!(id));
    base.insert("kind".into(), json!("hatch"));
    base.insert("layer".into(), json!(layer));
    base.insert("layerDef".into(), look);
    base.insert("color".into(), color(e.get("color")));
    base.insert("scale".into(), json!(1));
    base.insert("angle".into(), json!(0));
    let with = |extra: Vec<(&str, Value)>| -> Value {
        let mut m = base.clone();
        for (k, v) in extra {
            m.insert(k.into(), v);
        }
        json!({ "tool": Value::Object(m) })
    };
    let deg = |v: Option<&Value>| -> Value {
        let a = match v {
            Some(v) if js::truthy(Some(v)) => v.as_f64().unwrap_or(f64::NAN),
            _ => 0.0,
        };
        nv(num(Some(&nv(a * 180.0 / std::f64::consts::PI)), Some(0.0), &|_| true).unwrap_or(0.0))
    };
    if let Some(g) = grad {
        return with(vec![
            ("name", json!("GRADIENT")),
            ("pattern", json!("GRADIENT")),
            ("gradient", gradient_value(&g)),
            ("color", Value::Null),
        ]);
    }
    if let Some(r) = real {
        let rv = Value::Object(r.clone());
        if real_props(&rv).is_some() {
            let n = real_name(&rv);
            return with(vec![("name", json!(n)), ("pattern", json!(n)), ("real", rv), ("angle", deg(e.get("pangle")))]);
        }
    }
    if js::truthy(e.get("solid")) {
        return with(vec![("name", json!("SOLID")), ("pattern", json!("SOLID"))]);
    }
    let pat = match e.get("pattern") {
        Some(v) if js::truthy(Some(v)) => js::to_js_string(v),
        _ => "USER".into(),
    };
    let pattern = clean_s(&pat, 80).to_uppercase();
    let pattern = if pattern.is_empty() { "USER".to_string() } else { pattern };
    let scale = match e.get("pscale") {
        None | Some(Value::Null) => num(Some(&json!(1)), Some(1.0), &|v| v > 0.0),
        v => num(v, Some(1.0), &|v| v > 0.0),
    };
    let mut extra: Vec<(&str, Value)> =
        vec![("name", json!(pattern)), ("pattern", json!(pattern)), ("scale", nv(scale.unwrap_or(1.0))), ("angle", deg(e.get("pangle")))];
    let pd = e.get("patdef").and_then(Value::as_array).filter(|a| !a.is_empty());
    if pd.is_some() {
        match clean_lines(e.get("patdef")) {
            Some(l) => extra.push(("patdef", l)),
            None => extra.push(("patdef", Value::Null)),
        }
    } else if !pattern_known(&pattern) {
        let Some(lines) = clean_lines(e.get("patlines")) else { return json!({ "error": "nopattern", "why": pattern }) };
        extra.push(("patdef", lines));
        extra.push(("scale", json!(1)));
        extra.push(("angle", json!(0)));
    }
    with(extra)
}

/// `PATTERNS[name]` truthy: the built-in names (and the names every object has, which the JS lookup also finds).
fn pattern_known(name: &str) -> bool {
    BUILTIN_PATTERNS.contains(&name)
        || matches!(
            name,
            "constructor"
                | "__proto__"
                | "toString"
                | "valueOf"
                | "hasOwnProperty"
                | "isPrototypeOf"
                | "propertyIsEnumerable"
                | "toLocaleString"
                | "__defineGetter__"
                | "__defineSetter__"
                | "__lookupGetter__"
                | "__lookupSetter__"
        )
}

/// `cleanTool(t, { keepAsk })`: untrusted -> a tool, or None.
pub fn clean_tool(ids: &mut IdGen, check_def: CheckDef, t: &Value, keep_ask: bool) -> Option<Value> {
    if t.is_array() {
        // an array is an object to the JS: it makes its id (and nothing else comes of it)
        ids.next();
        return None;
    }
    let m = t.as_object()?;
    let id = if id_ok(m.get("id")) { js::to_js_string(&m["id"]) } else { ids.next() };
    let name = |fallback: &str| -> String {
        let n = clean(m.get("name"), LIMIT_NAME);
        if n.is_empty() { clean_s(fallback, LIMIT_NAME) } else { n }
    };
    let kind = m.get("kind").and_then(Value::as_str);
    if kind == Some("command") {
        let mac = match m.get("macro") {
            None | Some(Value::Null) => String::new(),
            Some(v) => js::to_js_string(v),
        };
        let mac = js::slice16(&mac, LIMIT_MACRO);
        if js::trim(&mac).is_empty() {
            return None;
        }
        let mut o = Map::new();
        o.insert("id".into(), json!(id));
        o.insert("kind".into(), json!("command"));
        o.insert("name".into(), json!(name(&mac)));
        o.insert("macro".into(), json!(mac));
        if keep_ask && id_ok(m.get("ask")) {
            o.insert("ask".into(), m["ask"].clone());
        }
        return Some(Value::Object(o));
    }
    let layer = clean(m.get("layer"), 255);
    let look = layer_look(m.get("layerDef"));
    let mut place = Map::new();
    place.insert("layer".into(), json!(layer));
    if look.get("name").and_then(Value::as_str) == Some(layer.as_str()) {
        place.insert("layerDef".into(), look);
    }
    let posi = |v: Option<&Value>| nv(num(v, Some(1.0), &|x| x > 0.0).unwrap_or(1.0));
    let any = |_: f64| true;
    if kind == Some("block") {
        let block = m.get("block").cloned().unwrap_or(Value::Null);
        let def = check_def(&block, m.get("def").unwrap_or(&Value::Null)).ok()?;
        let bs = if block.is_string() { js::to_js_string(&block) } else { String::new() };
        let mut o = Map::new();
        o.insert("id".into(), json!(id));
        o.insert("kind".into(), json!("block"));
        o.insert("name".into(), json!(name(&bs)));
        o.insert("block".into(), block);
        o.insert("def".into(), def);
        o.extend(place);
        o.insert("scale".into(), posi(m.get("scale")));
        o.insert("rotation".into(), nv(num(m.get("rotation"), Some(0.0), &any).unwrap_or(0.0)));
        o.insert("explode".into(), json!(m.get("explode") == Some(&Value::Bool(true))));
        return Some(Value::Object(o));
    }
    if kind == Some("hatch") {
        let pattern = clean(m.get("pattern"), 80);
        if pattern.is_empty() {
            return None;
        }
        let mut o = Map::new();
        o.insert("id".into(), json!(id));
        o.insert("kind".into(), json!("hatch"));
        o.insert("name".into(), json!(name(&pattern)));
        o.insert("pattern".into(), json!(pattern));
        o.extend(place);
        o.insert("color".into(), color(m.get("color")));
        o.insert("scale".into(), posi(m.get("scale")));
        o.insert("angle".into(), nv(num(m.get("angle"), Some(0.0), &any).unwrap_or(0.0)));
        if pattern == "GRADIENT" {
            let g = match m.get("gradient") {
                Some(v) if js::truthy(Some(v)) => v.clone(),
                _ => json!({}),
            };
            o.insert("gradient".into(), gradient_value(&clean_gradient(&g)?));
        } else if js::truthy(m.get("real")) {
            let r = &m["real"];
            if real_props(r).is_none() || real_name(r) != pattern {
                return None;
            }
            o.insert("real".into(), r.clone());
        } else if js::truthy(m.get("patdef")) {
            o.insert("patdef".into(), clean_lines(m.get("patdef"))?);
        } else if pattern != "SOLID" && !pattern_known(&pattern) {
            return None;
        }
        return Some(Value::Object(o));
    }
    None
}

/// `cleanTabs(list, opts)` -> `(tabs, dropped)`.
pub fn clean_tabs(ids: &mut IdGen, check_def: CheckDef, list: Option<&Value>, keep_ask: bool) -> (Vec<Value>, usize) {
    let (mut tabs, mut seen) = (Vec::new(), HashSet::<String>::new());
    let (mut count, mut dropped) = (0usize, 0usize);
    let empty = Vec::new();
    let list = list.and_then(Value::as_array).unwrap_or(&empty);
    for tab in list.iter().take(LIMIT_TABS) {
        let Some(tm) = tab.as_object() else {
            dropped += 1;
            continue;
        };
        let mut unique = |ids: &mut IdGen, id: Option<&Value>| -> String {
            let v = match id {
                Some(i) if id_ok(Some(i)) && !seen.contains(js::to_js_string(i).as_str()) => js::to_js_string(i),
                _ => ids.next(),
            };
            seen.insert(v.clone());
            v
        };
        let tid = unique(ids, tm.get("id"));
        let nm = clean(tm.get("name"), LIMIT_NAME);
        let mut tools = Vec::new();
        for raw in tm.get("tools").and_then(Value::as_array).unwrap_or(&empty) {
            let tool = if count < LIMIT_TOOLS { clean_tool(ids, check_def, raw, keep_ask) } else { None };
            let Some(mut tool) = tool else {
                dropped += 1;
                continue;
            };
            count += 1;
            let nid = unique(ids, tool.get("id"));
            tool["id"] = json!(nid);
            tools.push(tool);
        }
        tabs.push(json!({ "id": tid, "name": if nm.is_empty() { "?".to_string() } else { nm }, "tools": tools }));
    }
    (tabs, dropped)
}

/// `cleanSet(raw)`: what this computer's storage holds -> `(data, dropped)`.
pub fn clean_set(ids: &mut IdGen, check_def: CheckDef, raw: &Value) -> (Value, usize) {
    let mut data = empty_set();
    if raw.get("format") != Some(&json!(TP_FORMAT)) {
        return (data, 0);
    }
    let (tabs, dropped) = clean_tabs(ids, check_def, raw.get("tabs"), true);
    let size = raw.get("size").and_then(Value::as_str).filter(|s| TP_SIZES.contains(s)).unwrap_or("large");
    let active = raw
        .get("active")
        .and_then(Value::as_str)
        .filter(|a| tabs.iter().any(|x| x["id"] == json!(a)))
        .map(str::to_string)
        .or_else(|| tabs.first().and_then(|t| t["id"].as_str().map(str::to_string)))
        .unwrap_or_default();
    data["tabs"] = Value::Array(tabs);
    data["size"] = json!(size);
    data["open"] = json!(raw.get("open") == Some(&Value::Bool(true)));
    data["active"] = json!(active);
    (data, dropped)
}

/// `exportSet(data, tabIds)`: the file's text: all tabs, or only those named.
pub fn export_set(data: &Value, tab_ids: Option<&[String]>) -> String {
    let empty = Vec::new();
    let tabs: Vec<Value> = data["tabs"]
        .as_array()
        .unwrap_or(&empty)
        .iter()
        .filter(|x| tab_ids.is_none_or(|ids| x["id"].as_str().is_some_and(|i| ids.iter().any(|t| t == i))))
        .map(|x| {
            let tools: Vec<Value> = x["tools"]
                .as_array()
                .unwrap_or(&empty)
                .iter()
                .map(|tl| {
                    let mut c = tl.clone();
                    if let Some(o) = c.as_object_mut() {
                        o.shift_remove("ask");
                    }
                    c
                })
                .collect();
            json!({ "id": x["id"], "name": x["name"], "tools": tools })
        })
        .collect();
    format!("{}\n", js::json_stringify(&json!({ "format": TP_FORMAT, "version": TP_VERSION, "tabs": tabs })))
}

/// `readSet(text)`: a file's text -> `{ tabs, dropped, commands }` | `{ error: 'large' | 'format' | 'newer' | 'empty' }`.
pub fn read_set(ids: &mut IdGen, check_def: CheckDef, text: &str) -> Value {
    if text.encode_utf16().count() > LIMIT_CHARS {
        return json!({ "error": "large" });
    }
    let Ok(v) = serde_json::from_str::<Value>(text.strip_prefix('\u{feff}').unwrap_or(text)) else { return json!({ "error": "format" }) };
    let Some(m) = v.as_object() else { return json!({ "error": "format" }) };
    let ver = is_int(m.get("version"));
    if m.get("format") != Some(&json!(TP_FORMAT)) || ver.is_none_or(|n| n < 1) {
        return json!({ "error": "format" });
    }
    if let Some(n) = ver
        && n > TP_VERSION as i64
    {
        return json!({ "error": "newer", "version": n });
    }
    let (tabs, dropped) = clean_tabs(ids, check_def, m.get("tabs"), false);
    if tabs.is_empty() {
        return json!({ "error": "empty" });
    }
    let commands: usize =
        tabs.iter().map(|x| x["tools"].as_array().map_or(0, |t| t.iter().filter(|tl| tl["kind"] == "command").count())).sum();
    json!({ "tabs": tabs, "dropped": dropped, "commands": commands })
}

/// `markImported(tabs)`: every command tool of one imported file is asked about before the first one runs -> the batch id.
pub fn mark_imported(ids: &mut IdGen, tabs: &mut [Value]) -> String {
    let batch = ids.next();
    for tab in tabs {
        if let Some(tools) = tab["tools"].as_array_mut() {
            for tl in tools {
                if tl["kind"] == "command" {
                    tl["ask"] = json!(batch);
                }
            }
        }
    }
    batch
}
/// `trustBatch(data, batch)`: the person said yes: the file's other command tools no longer ask.
pub fn trust_batch(data: &mut Value, batch: &str) {
    if let Some(tabs) = data["tabs"].as_array_mut() {
        for tab in tabs {
            if let Some(tools) = tab["tools"].as_array_mut() {
                for tl in tools {
                    if tl.get("ask") == Some(&json!(batch))
                        && let Some(o) = tl.as_object_mut()
                    {
                        o.shift_remove("ask");
                    }
                }
            }
        }
    }
}
/// `batchCount(data, batch)`.
pub fn batch_count(data: &Value, batch: &str) -> usize {
    data["tabs"].as_array().map_or(0, |t| {
        t.iter().map(|x| x["tools"].as_array().map_or(0, |ts| ts.iter().filter(|tl| tl.get("ask") == Some(&json!(batch))).count())).sum()
    })
}

/// A copy with the keys of every object in sorted order (the JS `sig`'s replacer list does the same).
fn sorted(v: &Value) -> Value {
    match v {
        Value::Object(m) => {
            let mut keys: Vec<&String> = m.keys().collect();
            keys.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
            Value::Object(keys.into_iter().map(|k| (k.clone(), sorted(&m[k]))).collect())
        }
        Value::Array(a) => Value::Array(a.iter().map(sorted).collect()),
        _ => v.clone(),
    }
}
fn sig(tl: &Value) -> String {
    let mut c = tl.clone();
    if let Some(o) = c.as_object_mut() {
        o.shift_remove("id");
        o.shift_remove("ask");
    }
    js::json_stringify(&sorted(&c))
}

/// `mergeTabs(data, tabs)` -> `{ added, same, first }` (the first tab that got a tool).
pub fn merge_tabs(ids: &mut IdGen, data: &mut Value, tabs: &[Value]) -> (usize, usize, String) {
    let (mut added, mut same, mut first) = (0usize, 0usize, String::new());
    let mut taken: HashSet<String> = HashSet::new();
    if let Some(ts) = data["tabs"].as_array() {
        for x in ts {
            taken.insert(js::to_js_string(&x["id"]));
            for tl in x["tools"].as_array().into_iter().flatten() {
                taken.insert(js::to_js_string(&tl["id"]));
            }
        }
    }
    let mut fresh = |ids: &mut IdGen, id: &Value| -> String {
        let s = js::to_js_string(id);
        let v = if taken.contains(&s) { ids.next() } else { s };
        taken.insert(v.clone());
        v
    };
    for tab in tabs {
        let tname = js::to_js_string(&tab["name"]).to_lowercase();
        let Some(list) = data["tabs"].as_array() else { return (added, same, first) };
        let mut at = list.iter().position(|x| js::to_js_string(&x["name"]).to_lowercase() == tname);
        if at.is_none() {
            if list.len() >= LIMIT_TABS {
                continue;
            }
            let id = fresh(ids, &tab["id"]);
            if let Some(l) = data["tabs"].as_array_mut() {
                l.push(json!({ "id": id, "name": tab["name"], "tools": [] }));
                at = Some(l.len() - 1);
            }
        }
        let Some(at) = at else { continue };
        let mut have: HashSet<String> = data["tabs"][at]["tools"].as_array().into_iter().flatten().map(sig).collect();
        for tl in tab["tools"].as_array().into_iter().flatten() {
            let s = sig(tl);
            if have.contains(&s) {
                same += 1;
                continue;
            }
            let names: Vec<String> =
                data["tabs"][at]["tools"].as_array().into_iter().flatten().map(|x| js::to_js_string(&x["name"])).collect();
            let mut c = tl.clone();
            c["id"] = json!(fresh(ids, &tl["id"]));
            c["name"] = json!(unique_name(&names, &js::to_js_string(&tl["name"])));
            if let Some(l) = data["tabs"][at]["tools"].as_array_mut() {
                l.push(c);
            }
            have.insert(s);
            added += 1;
            if first.is_empty() {
                first = js::to_js_string(&data["tabs"][at]["id"]);
            }
        }
    }
    (added, same, first)
}
