//! `plants/plants.js` (0.17.0): the `plants` library, one species table that CadCraft, BimCraft, CivilCraft and ModelCraft place
//! from. Pure logic over untrusted JSON (`serde_json::Value`), as the JavaScript works over untrusted objects: every field is
//! checked, sizes are capped and junk is dropped. This is the shared Rust home of the four apps that ship the file; CivilCraft
//! and BimCraft already depend on this crate, CadCraft's own crate does not (it can once it needs to).
//!
//! Ported here: the cleaning of a species row (`clean_species`, `clean_names`, `clean_supply`, `clean_supplies`, `clean_v2`,
//! `pick_list`), reading a file (`read_plants`), the version-2 helpers (`uses_v2`, `cultivar_of`, `supplies_of`, `supply_of`,
//! `supply_label`, `density_to_spacing`) and the table editor's `patch_species` and `duplicate_species`.
//!
//! Spec gaps (JavaScript-engine quirks a Rust string cannot hold):
//! - `slice(0, n)` cuts in UTF-16 units; where it would cut a surrogate pair in half, the pair is dropped whole.
//! - `duplicate_species` and `uses_v2` on a list holding `null` (the JavaScript throws a TypeError) treat the entry as a row
//!   with no fields.

use crate::file::str_to_number;
use crate::js;
use crate::lencalc::nfd;
use serde_json::{Map, Number, Value, json};
use std::collections::HashSet;

pub const PLANTS_FORMAT: &str = "cadcraft-plants";
pub const PLANTS_VERSION: i64 = 2;
pub const SUPPLY_KINDS: [&str; 6] = ["container", "rootball", "wrapped", "bareroot", "plug", "seed"];
pub const TYPES: [&str; 7] = ["tree", "shrub", "hedge", "grass", "perennial", "groundcover", "climber"];
pub const FORMS: [&str; 16] = [
    "broadleaf",
    "conifer",
    "columnar",
    "palm",
    "weeping",
    "multistem",
    "rounded",
    "upright",
    "spreading",
    "mounded",
    "clumping",
    "turf",
    "mat",
    "vine",
    "fern",
    "succulent",
];
pub const FOLIAGE: [&str; 3] = ["evergreen", "deciduous", "semi"];
pub const GROWTH: [&str; 3] = ["slow", "medium", "fast"];
pub const LIGHT: [&str; 3] = ["sun", "part", "shade"];
pub const WATER: [&str; 3] = ["low", "medium", "high"];
pub const SOILS: [&str; 13] =
    ["any", "well-drained", "moist", "wet", "dry", "sandy", "loam", "clay", "chalk", "acid", "neutral", "alkaline", "saline"];
pub const REGIONS: [&str; 9] =
    ["temperate", "mediterranean", "subtropical", "coastal", "desert", "rainforest", "mountain", "swamp", "xeriscape"];
pub const SYMBOLS: [&str; 9] = ["canopy", "canopy-scallop", "conifer", "palm", "shrub", "grass", "groundcover", "climber", "hedge"];

pub const LIMIT_SPECIES: usize = 20000;
pub const LIMIT_TEXT: usize = 200;
pub const LIMIT_NOTES: usize = 1000;
pub const LIMIT_SPEC: usize = 2000;
pub const LIMIT_HEIGHT: f64 = 150.0;
pub const LIMIT_SPREAD: f64 = 60.0;
pub const LIMIT_SPACING: f64 = 50.0;
pub const LIMIT_DENSITY: f64 = 400.0;
pub const LIMIT_GIRTH: f64 = 500.0;
pub const LIMIT_VOLUME: f64 = 10000.0;
pub const LIMIT_CULTIVARS: usize = 50;
pub const LIMIT_SUPPLIES: usize = 20;

const LICENSE_IDS: [&str; 7] = ["CC0-1.0", "CC-BY-4.0", "CC-BY-3.0", "CC-BY-SA-4.0", "MAKER-TERMS", "TEAM-ONLY", "OWN"];
const V2_FIELDS: [&str; 5] = ["cultivars", "supplies", "density", "spec", "own"];

/// Why a file could not be read at all (the JavaScript throws `Error('not-plants')` / `Error('newer')`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlantsError {
    NotPlants,
    Newer,
}
impl PlantsError {
    /// The JavaScript error's message.
    pub fn message(self) -> &'static str {
        match self {
            PlantsError::NotPlants => "not-plants",
            PlantsError::Newer => "newer",
        }
    }
}

/// One species row cleaned: `sp` is the row, or `None` with `why` (`shape`, `botanical`, `type`, `size`).
#[derive(Clone, Debug, PartialEq)]
pub struct Cleaned {
    pub sp: Option<Value>,
    pub why: Option<String>,
}

/// What `readPlants` returns: the library object and its notes (`{code, n?, key?}`).
#[derive(Clone, Debug, PartialEq)]
pub struct Read {
    pub library: Value,
    pub notes: Vec<Value>,
}

// ---------------------------------------------------------------------------------------------- JavaScript helpers

/// `v.k` for an object (an array, string or number has no such property here).
fn prop<'a>(v: &'a Value, k: &str) -> Option<&'a Value> {
    match v {
        Value::Object(m) => m.get(k),
        _ => None,
    }
}
fn prop_opt<'a>(v: Option<&'a Value>, k: &str) -> Option<&'a Value> {
    v.and_then(|x| prop(x, k))
}
/// `typeof v === 'object' && v` (an object or an array).
fn is_obj(v: &Value) -> bool {
    matches!(v, Value::Object(_) | Value::Array(_))
}
/// `String(v)`: undefined is "undefined", null "null", an array its elements joined by commas (null and undefined empty).
fn js_str(v: Option<&Value>) -> String {
    match v {
        None => "undefined".into(),
        Some(Value::Null) => "null".into(),
        Some(Value::Bool(b)) => b.to_string(),
        Some(Value::Number(n)) => js::num_str(n.as_f64().unwrap_or(f64::NAN)),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(a)) => a.iter().map(|x| if x.is_null() { String::new() } else { js_str(Some(x)) }).collect::<Vec<_>>().join(","),
        Some(Value::Object(_)) => "[object Object]".into(),
    }
}
/// JavaScript truthiness of a value (absent = undefined).
fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}
fn is_ctl(c: char) -> bool {
    (c as u32) < 0x20 || c == '\u{7f}'
}
/// `clean(v, n)`: `String(v ?? '')` with controls made spaces, white space collapsed, trimmed and cut to `n` UTF-16 units.
pub fn clean(v: Option<&Value>, n: usize) -> String {
    let s = if matches!(v, Some(Value::Null)) {
        String::new()
    } else if v.is_none() {
        String::new()
    } else {
        js_str(v)
    };
    clean_str(&s, n)
}
fn clean_str(s: &str, n: usize) -> String {
    let mut out = String::new();
    let mut gap = false;
    for c in s.chars() {
        if is_ctl(c) || js::is_ws(c) {
            gap = true;
        } else {
            if gap && !out.is_empty() {
                out.push(' ');
            }
            gap = false;
            out.push(c);
        }
    }
    js::slice16(&out, n)
}
/// `Math.round(v * 1000) / 1000`.
pub fn r3(v: f64) -> f64 {
    js::round(v * 1000.0) / 1000.0
}
/// A number as JSON the way JavaScript's `JSON.stringify` writes it (whole numbers without a fraction).
fn numv(x: f64) -> Value {
    if x.is_finite() && x.fract() == 0.0 && x.abs() < 9.0e15 {
        Value::from(x as i64)
    } else {
        Number::from_f64(x).map_or(Value::Null, Value::Number)
    }
}
/// `slug(s)`: cleaned, lower case, accents taken off, `×` as `x`, runs of anything else one `-`, at most 60 characters.
pub fn slug(v: Option<&Value>) -> String {
    let c = clean(v, LIMIT_TEXT).to_lowercase();
    let mut out = String::new();
    let mut dash = false;
    for ch in nfd(&c).chars() {
        if ('\u{300}'..='\u{36f}').contains(&ch) {
            continue;
        }
        let ch = if ch == '\u{d7}' { 'x' } else { ch };
        if ch.is_ascii_lowercase() || ch.is_ascii_digit() {
            if dash && !out.is_empty() {
                out.push('-');
            }
            dash = false;
            out.push(ch);
        } else {
            dash = true;
        }
    }
    js::slice16(&out, 60)
}
/// `ID(v, n)`: a slug of at most `n` characters, or `None` when it is empty.
fn id_of(v: Option<&Value>, n: usize) -> Option<String> {
    let k = js::slice16(&slug(v), n);
    if k.is_empty() { None } else { Some(k) }
}
/// `num(v)`: a string is read as a number (a comma counts as the point); a number stays; anything else is NaN.
fn num(v: Option<&Value>) -> f64 {
    match v {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
        Some(Value::String(s)) if !js::trim(s).is_empty() => str_to_number(&js::trim(s).replacen(',', ".", 1)),
        _ => f64::NAN,
    }
}
/// `len(v, max, min)`: a finite number above `min` and at most `max`, to the millimetre; else `None`.
fn len(v: Option<&Value>, max: f64, min: f64) -> Option<f64> {
    let x = num(v);
    if x.is_finite() && x > min && x <= max { Some(r3(x)) } else { None }
}
/// `pickList(v, allowed)`: the allowed words of an array, or of a `;`, `|` or `/` separated string, once each.
pub fn pick_list(v: Option<&Value>, allowed: &[&str]) -> Vec<String> {
    let raw: Vec<String> = match v {
        Some(Value::Array(a)) => a.iter().map(|x| clean(Some(x), 30).to_lowercase()).collect(),
        Some(Value::String(s)) => s.split([';', '|', '/']).map(|x| clean_str(x, 30).to_lowercase()).collect(),
        _ => Vec::new(),
    };
    let mut out: Vec<String> = Vec::new();
    for k in raw {
        if allowed.contains(&k.as_str()) && !out.contains(&k) {
            out.push(k);
        }
    }
    out
}
fn pick(v: Option<&Value>, allowed: &[&str]) -> String {
    let k = clean(v, 30).to_lowercase();
    if allowed.contains(&k.as_str()) { k } else { String::new() }
}
/// `/^https:\/\//.test(v || '')`.
fn https(v: Option<&Value>) -> bool {
    truthy(v) && js_str(v).starts_with("https://")
}
/// `/^[a-z0-9-]{lo,hi}$/.test(s)`.
fn word(s: &str, hi: usize) -> bool {
    let n = s.chars().count();
    n >= 1 && n <= hi && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

// ----------------------------------------------------------------------------------------------------- cleaning

/// `cleanNames(v)`: language code to common name, at most 40 entries looked at, bad codes and empty names dropped.
pub fn clean_names(v: Option<&Value>) -> Value {
    let mut out = Map::new();
    if let Some(Value::Object(m)) = v {
        for (k, val) in m.iter().take(40) {
            if !lang_code(k) {
                continue;
            }
            let s = clean(Some(val), LIMIT_TEXT);
            if !s.is_empty() {
                out.insert(k.clone(), Value::String(s));
            }
        }
    }
    Value::Object(out)
}
/// `/^[a-z]{2,3}(-[A-Za-z]{2,4})?$/`.
fn lang_code(k: &str) -> bool {
    let (head, tail) = match k.split_once('-') {
        Some((h, t)) => (h, Some(t)),
        None => (k, None),
    };
    let ok_head = (2..=3).contains(&head.len()) && head.bytes().all(|b| b.is_ascii_lowercase());
    let ok_tail = tail.is_none_or(|t| (2..=4).contains(&t.len()) && t.bytes().all(|b| b.is_ascii_alphabetic()));
    ok_head && ok_tail
}
/// `cleanSize(v)`: `{h, s}` when both are good lengths.
fn clean_size(v: Option<&Value>) -> Option<(f64, f64)> {
    let v = v?;
    if !is_obj(v) {
        return None;
    }
    let h = len(prop(v, "h"), LIMIT_HEIGHT, 0.0)?;
    let s = len(prop(v, "s"), LIMIT_SPREAD, 0.0)?;
    Some((h, s))
}
fn size_v(hs: (f64, f64)) -> Value {
    json!({ "h": numv(hs.0), "s": numv(hs.1) })
}

fn model_ok(m: &str) -> bool {
    if let Some(r) = m.strip_prefix("entourage:") {
        return word(r, 60);
    }
    if let Some(r) = m.strip_prefix("library:") {
        return r.chars().count() == 36 && r.chars().all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c) || c == '-');
    }
    false
}

/// `cleanSpecies(raw, sourceIds)`: one species row (untrusted) to a clean row, or `None` with why.
pub fn clean_species(raw: &Value, source_ids: Option<&HashSet<String>>) -> Cleaned {
    let no = |why: &str| Cleaned { sp: None, why: Some(why.to_string()) };
    if !matches!(raw, Value::Object(_)) {
        return no("shape");
    }
    let botanical = clean(prop(raw, "botanical"), LIMIT_TEXT);
    if botanical.is_empty() {
        return no("botanical");
    }
    let ty = pick(prop(raw, "type"), &TYPES);
    if ty.is_empty() {
        return no("type");
    }
    let size = prop(raw, "size");
    let Some(mature) = clean_size(prop_opt(size, "mature")) else { return no("size") };
    let plant = clean_size(prop_opt(size, "plant")).map(|p| (js::min(p.0, mature.0), js::min(p.1, mature.1)));
    let zone_v = prop(raw, "zone");
    let (zmin, zmax) = (num(prop_opt(zone_v, "min")), num(prop_opt(zone_v, "max")));
    let zone = if js::is_integer(zmin) && js::is_integer(zmax) && zmin >= 1.0 && zmax <= 13.0 && zmin <= zmax {
        json!({ "min": numv(zmin), "max": numv(zmax) })
    } else {
        Value::Null
    };
    let sp_raw = prop(raw, "spacing");
    let spacing = match sp_raw {
        Some(Value::Number(n)) if n.as_f64() == Some(0.0) => Some(0.0),
        Some(Value::String(s)) if s == "0" => Some(0.0),
        _ => len(sp_raw, LIMIT_SPACING, 0.0499),
    };
    let model = clean(prop(raw, "model"), 120);
    let source = clean(prop(raw, "source"), 40);
    let source = if source.is_empty() || source_ids.is_none_or(|s| s.contains(&source)) { source } else { String::new() };
    let key = {
        let k = slug(prop(raw, "key"));
        if k.is_empty() { slug(Some(&Value::String(botanical.clone()))) } else { k }
    };
    let strs = |l: Vec<String>| Value::Array(l.into_iter().map(Value::String).collect());
    let mut sp = Map::new();
    sp.insert("key".into(), Value::String(key));
    sp.insert("botanical".into(), Value::String(botanical));
    sp.insert("names".into(), clean_names(prop(raw, "names")));
    sp.insert("type".into(), Value::String(ty));
    sp.insert("form".into(), Value::String(pick(prop(raw, "form"), &FORMS)));
    sp.insert("foliage".into(), Value::String(pick(prop(raw, "foliage"), &FOLIAGE)));
    sp.insert("size".into(), json!({ "plant": plant.map_or(Value::Null, size_v), "mature": size_v(mature) }));
    sp.insert("growth".into(), Value::String(pick(prop(raw, "growth"), &GROWTH)));
    sp.insert("light".into(), strs(pick_list(prop(raw, "light"), &LIGHT)));
    sp.insert("water".into(), Value::String(pick(prop(raw, "water"), &WATER)));
    sp.insert("soil".into(), strs(pick_list(prop(raw, "soil"), &SOILS)));
    sp.insert("zone".into(), zone);
    sp.insert("spacing".into(), spacing.map_or(Value::Null, numv));
    sp.insert("container".into(), Value::String(clean(prop(raw, "container"), 40)));
    sp.insert("region".into(), strs(pick_list(prop(raw, "region"), &REGIONS)));
    sp.insert("notes".into(), Value::String(clean(prop(raw, "notes"), LIMIT_NOTES)));
    sp.insert("symbol".into(), Value::String(pick(prop(raw, "symbol"), &SYMBOLS)));
    sp.insert("model".into(), Value::String(if model_ok(&model) { model } else { String::new() }));
    sp.insert("source".into(), Value::String(source));
    for (k, v) in clean_v2(raw) {
        sp.insert(k, v);
    }
    Cleaned { sp: Some(Value::Object(sp)), why: None }
}

/// `cleanSupply(v)`: one supplied size, or `None`.
pub fn clean_supply(v: &Value) -> Option<Value> {
    if !matches!(v, Value::Object(_)) {
        return None;
    }
    let id = id_of(prop(v, "id"), 40)?;
    let kind = pick(prop(v, "kind"), &SUPPLY_KINDS);
    if kind.is_empty() {
        return None;
    }
    let mut out = Map::new();
    out.insert("id".into(), Value::String(id));
    out.insert("kind".into(), Value::String(kind));
    if let Some(x) = len(prop(v, "volume"), LIMIT_VOLUME, 0.0) {
        out.insert("volume".into(), numv(x));
    }
    if let Some(x) = len(prop(v, "h"), LIMIT_HEIGHT, 0.0) {
        out.insert("h".into(), numv(x));
    }
    if let Some(x) = len(prop(v, "s"), LIMIT_SPREAD, 0.0) {
        out.insert("s".into(), numv(x));
    }
    let g = prop(v, "girth").filter(|g| is_obj(g));
    let gmin = g.and_then(|g| len(prop(g, "min"), LIMIT_GIRTH, 0.0));
    let gmax = g.and_then(|g| len(prop(g, "max"), LIMIT_GIRTH, 0.0));
    if let Some(lo) = gmin {
        let hi = match gmax {
            Some(m) if m >= lo => m,
            _ => lo,
        };
        out.insert("girth".into(), json!({ "min": numv(lo), "max": numv(hi) }));
    }
    if let Some(x) = len(prop(v, "stem"), LIMIT_HEIGHT, 0.0) {
        out.insert("stem".into(), numv(x));
    }
    let notes = clean(prop(v, "notes"), LIMIT_TEXT);
    if !notes.is_empty() {
        out.insert("notes".into(), Value::String(notes));
    }
    Some(Value::Object(out))
}
/// `cleanSupplies(a)`: at most 20 looked at, a repeated id dropped.
pub fn clean_supplies(a: Option<&Value>) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    if let Some(Value::Array(list)) = a {
        for x in list.iter().take(LIMIT_SUPPLIES) {
            if let Some(c) = clean_supply(x) {
                let id = js_str(prop(&c, "id"));
                if seen.insert(id) {
                    out.push(c);
                }
            }
        }
    }
    out
}
/// `cleanV2(raw)`: the version-2 fields a row carries (`supplies`, `cultivars`, `density`, `spec`, `own`), in that order.
pub fn clean_v2(raw: &Value) -> Map<String, Value> {
    let mut o = Map::new();
    let sup = clean_supplies(prop(raw, "supplies"));
    if !sup.is_empty() {
        o.insert("supplies".into(), Value::Array(sup));
    }
    let mut cvs: Vec<Value> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    if let Some(Value::Array(list)) = prop(raw, "cultivars") {
        for c in list.iter().take(LIMIT_CULTIVARS) {
            if !truthy(Some(c)) || !is_obj(c) {
                continue;
            }
            let name = clean(prop(c, "name"), LIMIT_TEXT);
            let key = id_of(prop(c, "key"), 40).or_else(|| id_of(Some(&Value::String(name.clone())), 40));
            let Some(key) = key else { continue };
            if name.is_empty() || seen.contains(&key) {
                continue;
            }
            seen.insert(key.clone());
            let mut cv = Map::new();
            cv.insert("key".into(), Value::String(key));
            cv.insert("name".into(), Value::String(name));
            let n = clean(prop(c, "notes"), LIMIT_NOTES);
            if !n.is_empty() {
                cv.insert("notes".into(), Value::String(n));
            }
            let sp = clean(prop(c, "spec"), LIMIT_SPEC);
            if !sp.is_empty() {
                cv.insert("spec".into(), Value::String(sp));
            }
            if let Some(m) = clean_size(prop_opt(prop(c, "size"), "mature")) {
                cv.insert("size".into(), json!({ "mature": size_v(m) }));
            }
            let cs = clean_supplies(prop(c, "supplies"));
            if !cs.is_empty() {
                cv.insert("supplies".into(), Value::Array(cs));
            }
            cvs.push(Value::Object(cv));
        }
    }
    if !cvs.is_empty() {
        o.insert("cultivars".into(), Value::Array(cvs));
    }
    if let Some(d) = len(prop(raw, "density"), LIMIT_DENSITY, 0.0).filter(|d| *d >= 0.01) {
        o.insert("density".into(), numv(d));
    }
    let spec = clean(prop(raw, "spec"), LIMIT_SPEC);
    if !spec.is_empty() {
        o.insert("spec".into(), Value::String(spec));
    }
    if let Some(own) = prop(raw, "own").filter(|x| truthy(Some(x)) && is_obj(x)) {
        // `/re/.test(x || '')` coerces to a string, and the value kept is the value itself
        let take = |k: &str| -> Value {
            let v = prop(own, k);
            if truthy(v) && word(&js_str(v), 40) { v.cloned().unwrap_or(Value::Null) } else { Value::String(String::new()) }
        };
        let (sym, mdl) = (take("symbol"), take("model"));
        if truthy(Some(&sym)) || truthy(Some(&mdl)) {
            o.insert("own".into(), json!({ "symbol": sym, "model": mdl }));
        }
    }
    o
}

// -------------------------------------------------------------------------------------------------- the version-2 helpers

/// `usesV2(species)`: true when any row has a version-2 field.
pub fn uses_v2(species: &[Value]) -> bool {
    species.iter().any(|s| V2_FIELDS.iter().any(|f| prop(s, f).is_some_and(|v| !v.is_null())))
}
/// `cultivarOf(sp, cv)`: the species' cultivar with that key.
pub fn cultivar_of<'a>(sp: &'a Value, cv: &str) -> Option<&'a Value> {
    if cv.is_empty() {
        return None;
    }
    match prop(sp, "cultivars") {
        Some(Value::Array(l)) => l.iter().find(|c| prop(c, "key").and_then(Value::as_str) == Some(cv)),
        _ => None,
    }
}
/// `suppliesOf(sp, cv)`: the cultivar's own supplied sizes, else the species'.
pub fn supplies_of<'a>(sp: &'a Value, cv: &str) -> &'a [Value] {
    let own = |v: &'a Value| -> Option<&'a [Value]> {
        match prop(v, "supplies") {
            Some(Value::Array(l)) => Some(l.as_slice()),
            _ => None,
        }
    };
    if let Some(l) = cultivar_of(sp, cv).and_then(own).filter(|l| !l.is_empty()) {
        return l;
    }
    own(sp).unwrap_or(&[])
}
/// `supplyOf(sp, cv, id)`.
pub fn supply_of<'a>(sp: &'a Value, cv: &str, id: &str) -> Option<&'a Value> {
    if id.is_empty() {
        return None;
    }
    supplies_of(sp, cv).iter().find(|x| prop(x, "id").and_then(Value::as_str) == Some(id))
}
/// `supplyLabel(sup, words)`: "10 L container, 0.6 m", "rootball, 3 m, 14-16 cm girth, 1.8 m clear stem" (with an en dash). `words`
/// replace the English words (`container`, `rootball`, `wrapped`, `bareroot`, `plug`, `seed`, `girth`, `stem`).
pub fn supply_label(sup: Option<&Value>, words: &[(&str, &str)]) -> String {
    let Some(sup) = sup else { return String::new() };
    let w = |k: &str| -> String {
        if let Some((_, v)) = words.iter().rev().find(|(n, _)| *n == k) {
            return (*v).to_string();
        }
        match k {
            "container" => "container",
            "rootball" => "rootball",
            "wrapped" => "rootball, wrapped",
            "bareroot" => "bare root",
            "plug" => "plug",
            "seed" => "seed",
            "girth" => "cm girth",
            "stem" => "m clear stem",
            _ => "undefined",
        }
        .to_string()
    };
    let present = |k: &str| prop(sup, k).filter(|v| !v.is_null());
    let mut first = String::new();
    if let Some(v) = present("volume") {
        first.push_str(&js_str(Some(v)));
        first.push_str(" L ");
    }
    first.push_str(&w(&js_str(prop(sup, "kind"))));
    let mut parts = vec![first];
    if let Some(h) = present("h") {
        parts.push(format!("{} m", js_str(Some(h))));
    }
    if let Some(g) = prop(sup, "girth").filter(|g| truthy(Some(g))) {
        let (lo, hi) = (prop(g, "min"), prop(g, "max"));
        let more = match (hi, lo) {
            (Some(Value::Number(a)), Some(Value::Number(b))) => a.as_f64() > b.as_f64(),
            _ => false,
        };
        let span = if more { format!("{}\u{2013}{}", js_str(lo), js_str(hi)) } else { js_str(lo) };
        parts.push(format!("{span} {}", w("girth")));
    }
    if let Some(s) = present("stem") {
        parts.push(format!("{} {}", js_str(Some(s)), w("stem")));
    }
    parts.join(", ")
}
/// `densityToSpacing(d, pattern)`: plants per square metre to centre-to-centre spacing (triangular unless `square`).
pub fn density_to_spacing(d: f64, pattern: &str) -> Option<f64> {
    if d.is_finite() && d > 0.0 {
        Some(r3(if pattern == "square" { 1.0 / d.sqrt() } else { (2.0 / (3.0_f64.sqrt() * d)).sqrt() }))
    } else {
        None
    }
}
/// `patchSpecies(sp, patch)`: one change to a row, checked as any untrusted row is. Returns the row and why (None when it took).
pub fn patch_species(sp: &Value, patch: &Value) -> (Value, Option<String>) {
    let mut m = match sp {
        Value::Object(m) => m.clone(),
        _ => Map::new(),
    };
    if let Value::Object(p) = patch {
        for (k, v) in p {
            m.insert(k.clone(), v.clone());
        }
    }
    let r = clean_species(&Value::Object(m), None);
    match r.sp {
        Some(c) => (c, None),
        None => (sp.clone(), r.why),
    }
}
/// `duplicateSpecies(list, key)`: a copy of `key` with a new key (`<key>-copy`, `-copy-2`...) placed after it.
pub fn duplicate_species(list: &[Value], key: &str) -> Vec<Value> {
    let key_of = |s: &Value| prop(s, "key").and_then(Value::as_str).map(str::to_string);
    let Some(i) = list.iter().position(|s| key_of(s).as_deref() == Some(key)) else { return list.to_vec() };
    let keys: HashSet<String> = list.iter().filter_map(key_of).collect();
    let base = js::slice16(key, 50);
    let mut k = format!("{base}-copy");
    let mut n = 2;
    while keys.contains(&k) {
        k = format!("{base}-copy-{n}");
        n += 1;
    }
    let mut c = list.get(i).cloned().unwrap_or(Value::Null);
    if let Value::Object(m) = &mut c {
        m.insert("key".into(), Value::String(k));
    }
    let mut out: Vec<Value> = list.get(..=i).map(<[Value]>::to_vec).unwrap_or_default();
    out.push(c);
    out.extend(list.get(i + 1..).map(<[Value]>::to_vec).unwrap_or_default());
    out
}

/// `readPlants(obj)`: a `plants` file (untrusted) to its library and notes. Errors only when it is not a plants file at all.
pub fn read_plants(obj: &Value) -> Result<Read, PlantsError> {
    if !truthy(Some(obj)) || !is_obj(obj) || prop(obj, "format").and_then(Value::as_str) != Some(PLANTS_FORMAT) {
        return Err(PlantsError::NotPlants);
    }
    let version_ok = match prop(obj, "version") {
        Some(Value::Number(n)) => n.as_f64() == Some(1.0) || n.as_f64() == Some(PLANTS_VERSION as f64),
        _ => false,
    };
    if !version_ok {
        return Err(PlantsError::Newer);
    }
    let mut notes: Vec<Value> = Vec::new();
    let empty = Value::Object(Map::new());
    let lic = prop(obj, "license").filter(|l| truthy(Some(l)) && is_obj(l)).unwrap_or(&empty);
    let lic_id = prop(lic, "id").and_then(Value::as_str).filter(|s| LICENSE_IDS.contains(s)).unwrap_or("OWN");
    let license = json!({
        "id": lic_id,
        "holder": clean(prop(lic, "holder"), LIMIT_TEXT),
        "attribution": clean(prop(lic, "attribution"), 500),
        "url": if https(prop(lic, "url")) { clean(prop(lic, "url"), 500) } else { String::new() },
    });
    let mut sources: Vec<Value> = Vec::new();
    if let Some(Value::Array(list)) = prop(obj, "sources") {
        for s in list.iter().take(200) {
            if !truthy(Some(s)) || !is_obj(s) || !word(&js_str(prop(s, "id")), 40) {
                continue;
            }
            let mut m = Map::new();
            if let Some(id) = prop(s, "id") {
                m.insert("id".into(), id.clone());
            }
            m.insert("text".into(), Value::String(clean(prop(s, "text"), LIMIT_NOTES)));
            m.insert("url".into(), Value::String(if https(prop(s, "url")) { clean(prop(s, "url"), 500) } else { String::new() }));
            sources.push(Value::Object(m));
        }
    }
    let ids: HashSet<String> = sources.iter().filter_map(|s| prop(s, "id").and_then(Value::as_str).map(str::to_string)).collect();
    let raw: &[Value] = match prop(obj, "species") {
        Some(Value::Array(l)) => l.as_slice(),
        _ => &[],
    };
    if raw.len() > LIMIT_SPECIES {
        notes.push(json!({ "code": "capped", "n": raw.len() - LIMIT_SPECIES }));
    }
    let mut species: Vec<Value> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut why: Vec<(String, usize)> = Vec::new();
    for r in raw.iter().take(LIMIT_SPECIES) {
        let c = clean_species(r, Some(&ids));
        let Some(mut sp) = c.sp else {
            let w = c.why.unwrap_or_default();
            match why.iter_mut().find(|(k, _)| *k == w) {
                Some(e) => e.1 += 1,
                None => why.push((w, 1)),
            }
            continue;
        };
        let orig = prop(&sp, "key").and_then(Value::as_str).unwrap_or("").to_string();
        let mut k = orig.clone();
        let mut i = 2;
        while seen.contains(&k) {
            k = format!("{}-{i}", js::slice16(&orig, 56));
            i += 1;
        }
        if k != orig {
            notes.push(json!({ "code": "renamed", "key": orig }));
        }
        if let Value::Object(m) = &mut sp {
            m.insert("key".into(), Value::String(k.clone()));
        }
        seen.insert(k);
        species.push(sp);
    }
    for (w, n) in why {
        notes.push(json!({ "code": format!("dropped-{w}"), "n": n }));
    }
    let name = clean(prop(obj, "name"), LIMIT_TEXT);
    let library = json!({
        "format": PLANTS_FORMAT,
        "version": if uses_v2(&species) { 2 } else { 1 },
        "name": if name.is_empty() { "Plants".to_string() } else { name },
        "description": clean(prop(obj, "description"), LIMIT_NOTES),
        "license": license,
        "sources": sources,
        "species": species,
    });
    Ok(Read { library, notes })
}

/// `slug(v)` of a JSON value, as the oracle tests call it.
pub fn slug_of(v: &Value) -> String {
    slug(if v.is_null() { None } else { Some(v) })
}

// ---- the stages of growth (0.17.0 "Show planting at") ----

/// `STAGES`.
pub const STAGES: [&str; 4] = ["plant", "young", "established", "mature"];
/// `STAGE_GROWN[which]`: the share of the way from the planting size to the mature size, and the share of the years to maturity.
fn stage_grown(which: &str) -> Option<[f64; 2]> {
    match which {
        "young" => Some([0.3, 0.2]),
        "established" => Some([0.65, 0.5]),
        _ => None,
    }
}
fn hs(v: Option<&Value>) -> (f64, f64) {
    let n = |k: &str| v.and_then(|x| x.get(k)).and_then(Value::as_f64).unwrap_or(f64::NAN);
    (n("h"), n("s"))
}
/// `sizeOf(sp, which)`: the plant's size (h, s) in meters at a stage. A plant with no planting size has nothing to estimate from: it stays at mature.
pub fn size_of(sp: &Value, which: &str) -> (f64, f64) {
    let size = sp.get("size");
    let m = size.and_then(|s| s.get("mature"));
    let p = size.and_then(|s| s.get("plant")).filter(|v| !v.is_null());
    if which == "plant" {
        return hs(p.or(m));
    }
    let (mh, ms) = hs(m);
    match (stage_grown(which), p) {
        (Some(g), Some(p)) => {
            let (ph, ps) = hs(Some(p));
            (r3(ph + (mh - ph) * g[0]), r3(ps + (ms - ps) * g[0]))
        }
        _ => (mh, ms),
    }
}
/// `yearsOf(sp, which)`: about how many years after planting a stage is reached, from the growth rate (an estimate; 0 at planting; NaN for a growth rate
/// that is not slow, medium or fast).
pub fn years_of(sp: &Value, which: &str) -> f64 {
    if which == "plant" {
        return 0.0;
    }
    let ty = sp.get("type").and_then(Value::as_str).unwrap_or("");
    let row: [f64; 3] = if ty == "tree" {
        [40.0, 25.0, 15.0]
    } else if matches!(ty, "shrub" | "hedge" | "climber") {
        [12.0, 8.0, 5.0]
    } else {
        [5.0, 3.0, 2.0]
    };
    let growth = sp.get("growth").and_then(Value::as_str).filter(|g| !g.is_empty()).unwrap_or("medium");
    let y = match growth {
        "slow" => row[0],
        "medium" => row[1],
        "fast" => row[2],
        _ => f64::NAN,
    };
    js::max(1.0, js::round(y * stage_grown(which).map_or(1.0, |g| g[1])))
}
/// `yearsRange(species, which)`: the fewest and most years a stage takes among these plants (None for none).
pub fn years_range(species: &[Value], which: &str) -> Option<(f64, f64)> {
    let all: Vec<f64> = species.iter().map(|sp| years_of(sp, which)).collect();
    let first = *all.first()?;
    let fold = |pick: fn(f64, f64) -> f64| all.iter().fold(first, |a, &b| if a.is_nan() || b.is_nan() { f64::NAN } else { pick(a, b) });
    Some((fold(f64::min), fold(f64::max)))
}
/// `stageScale(sp, stage, from)`: what a plant drawn at `from` is multiplied by to show it at `stage` → (s across, h high).
pub fn stage_scale(sp: &Value, stage: &str, from: &str) -> (f64, f64) {
    let (a, b) = (size_of(sp, from), size_of(sp, stage));
    (if a.1 > 0.0 { b.1 / a.1 } else { 1.0 }, if a.0 > 0.0 { b.0 / a.0 } else { 1.0 })
}
/// `planStage(stage, mature)`: the size plan symbols are drawn at: the mature spread (a project's default) or, when the person turns that off, the stage shown.
pub fn plan_stage(stage: &str, mature: bool) -> &str {
    if mature || !STAGES.contains(&stage) { "mature" } else { stage }
}
