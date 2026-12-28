//! landbook.js (0.17.0): everything the Land records add-on reads from outside, cleaned: a device's fix, a walk file, and
//! the land book a project file carries. Never fails: what cannot be read is dropped. Values are JSON, as the project file
//! holds them.
//!
//! One documented limit: `Object.entries(o.fields).slice(0, 100)` takes the first hundred keys in the JS's own order
//! (insertion order); a JSON object here is ordered by key, so past a hundred fields the ones kept can differ.

use std::collections::HashSet;

use serde_json::{Map, Value};

use crate::js::{self, fin, jnum, number, string_of, truthy};

pub const WALK_FORMAT: &str = "cadcraft-fieldwalk";
pub const WALK_VERSION: f64 = 1.0;
/// `LIMITS`.
pub const LIMITS_POINTS: usize = 2000;
pub const LIMITS_TRACK: usize = 50000;
pub const LIMITS_FIXES: f64 = 600.0;
pub const LIMITS_NAME: i64 = 120;
pub const LIMITS_CODE: i64 = 24;
pub const LIMITS_MAX_ACC: f64 = 10000.0;

fn is_fin(x: f64) -> bool {
    x.is_finite()
}
/// `str(v, n)`: `String(v ?? '')` with control characters turned into spaces, trimmed, cut to `n` UTF-16 units.
pub fn str_(v: Option<&Value>, n: i64) -> String {
    let s = js::string_or_empty(v);
    let s: String = js::strip_controls(&s, " ");
    js::slice16_range(js::trim(&s), 0, Some(n))
}
/// `text(v, n)`: as `str` without the trim, keeping tab, line feed and carriage return.
pub fn text(v: Option<&Value>, n: i64) -> String {
    let s: String = js::string_or_empty(v)
        .chars()
        .map(|c| if (c as u32) <= 8 || (11..=31).contains(&(c as u32)) || c as u32 == 127 { ' ' } else { c })
        .collect();
    js::slice16_range(&s, 0, Some(n))
}
/// `num(v, lo, hi, d)` without the default: None when `v` is null, '' or not a number in range.
fn num_opt(v: Option<&Value>, lo: f64, hi: f64) -> Option<f64> {
    if matches!(v, Some(Value::Null)) || matches!(v, Some(Value::String(s)) if s.is_empty()) {
        return None;
    }
    let x = number(v);
    if is_fin(x) && x >= lo && x <= hi { Some(x) } else { None }
}
fn num(v: Option<&Value>, lo: f64, hi: f64, d: f64) -> f64 {
    num_opt(v, lo, hi).unwrap_or(d)
}
fn obj() -> Map<String, Value> {
    Map::new()
}

/// `cleanFix(f)`: `{ lat, lon, acc, alt, t }` or None.
pub fn clean_fix(f: &Value) -> Option<Value> {
    if !f.is_object() {
        return None;
    }
    let (lat, lon) = (number(f.get("lat")), number(f.get("lon")));
    if !is_fin(lat) || !is_fin(lon) || lat.abs() > 90.0 || lon.abs() > 180.0 {
        return None;
    }
    let opt = |k: &str| match f.get(k) {
        None | Some(Value::Null) => None,
        v => Some(number(v)),
    };
    let (acc, alt) = (opt("acc"), opt("alt"));
    let t = number(f.get("t"));
    Some(crate::jo! {
        "lat" => lat, "lon" => lon, "acc" => acc.filter(|a| is_fin(*a) && *a > 0.0 && *a <= LIMITS_MAX_ACC), "alt" => alt.filter(|a| is_fin(*a) && a.abs() < 1e5),
        "t" => if is_fin(t) && t > 0.0 { t } else { 0.0 },
    })
}

/// `newWalk({ name, t, device })`.
pub fn new_walk(name: Option<&Value>, t: f64, device: Option<&Value>) -> Value {
    let n = str_(name, LIMITS_NAME);
    crate::jo! {
        "format" => WALK_FORMAT, "version" => WALK_VERSION, "name" => if n.is_empty() { "Walk".to_string() } else { n }, "started" => if is_fin(t) && t > 0.0 { t } else { 0.0 },
        "device" => str_(device, 80), "points" => Value::Array(vec![]), "track" => Value::Array(vec![]), "closed" => false, "notes" => "",
    }
}

/// `cleanPlace(o)`: where a walk's first corner was put on the drawing's site plane: `{ first: { lat, lon }, anchor: { x, y } }`.
pub fn clean_place(o: &Value) -> Option<Value> {
    if !o.is_object() {
        return None;
    }
    let (lat, lon) = (number(o.get("first").and_then(|f| f.get("lat"))), number(o.get("first").and_then(|f| f.get("lon"))));
    let (x, y) = (number(o.get("anchor").and_then(|f| f.get("x"))), number(o.get("anchor").and_then(|f| f.get("y"))));
    if is_fin(lat) && is_fin(lon) && lat.abs() <= 90.0 && lon.abs() <= 180.0 && is_fin(x) && is_fin(y) && x.abs() < 1e9 && y.abs() < 1e9 {
        Some(crate::jo! { "first" => crate::jo! { "lat" => lat, "lon" => lon }, "anchor" => crate::jo! { "x" => x, "y" => y } })
    } else {
        None
    }
}

/// `cleanPoint(p, n)`.
pub fn clean_point(p: &Value, n: usize) -> Option<Value> {
    let f = clean_fix(p)?;
    let (spread, fixes) = (number(p.get("spread")), number(p.get("fixes")));
    let mut m = obj();
    m.insert("n".into(), n.into());
    for k in ["lat", "lon", "alt", "acc"] {
        m.insert(k.into(), f[k].clone());
    }
    m.insert("spread".into(), if is_fin(spread) && spread >= 0.0 { jnum(spread) } else { Value::Null });
    m.insert("fixes".into(), jnum(if js::is_integer(fixes) && fixes > 0.0 { js::min(fixes, LIMITS_FIXES) } else { 1.0 }));
    m.insert("t".into(), f["t"].clone());
    let code = str_(p.get("code"), LIMITS_CODE);
    m.insert("code".into(), if code.is_empty() { "C".into() } else { code.into() });
    if matches!(p.get("sent"), Some(Value::String(_)) | Some(Value::Number(_))) {
        let s = string_of(p.get("sent"));
        if js::test(crate::re!(r"^[0-9A-Za-z_.-]{1,20}$"), &s) {
            m.insert("sent".into(), s.into());
        }
    }
    Some(Value::Object(m))
}

/// `cleanWalk(o)`: `{ ok, walk, dropped }` or `{ ok: false, why: 'format' | 'newer' }`.
pub fn clean_walk(o: &Value) -> Value {
    if !o.is_object() || o.get("format").and_then(Value::as_str) != Some(WALK_FORMAT) {
        return crate::jo! { "ok" => false, "why" => "format" };
    }
    if o.get("version").and_then(Value::as_f64) != Some(WALK_VERSION) {
        return crate::jo! { "ok" => false, "why" => "newer" };
    }
    let mut w = new_walk(o.get("name"), number(o.get("started")), o.get("device"));
    let mut dropped = 0usize;
    let (mut points, mut track) = (Vec::new(), Vec::new());
    for p in js::arr(o.get("points")).iter().take(LIMITS_POINTS) {
        match clean_point(p, points.len() + 1) {
            Some(c) => points.push(c),
            None => dropped += 1,
        }
    }
    for f in js::arr(o.get("track")).iter().take(LIMITS_TRACK) {
        match clean_fix(f) {
            Some(c) => track.push(c),
            None => dropped += 1,
        }
    }
    if let Some(m) = w.as_object_mut() {
        m.insert("points".into(), Value::Array(points));
        m.insert("track".into(), Value::Array(track));
        m.insert("closed".into(), (o.get("closed") == Some(&Value::Bool(true))).into());
        m.insert("notes".into(), str_(o.get("notes"), 2000).into());
        if let Some(pl) = clean_place(o.get("place").unwrap_or(&Value::Null)) {
            m.insert("place".into(), pl);
        }
    }
    crate::jo! { "ok" => true, "walk" => w, "dropped" => dropped }
}

// -------------------------------------------------------------------------------------------- the land book

pub const BOOK_VERSION: f64 = 1.0;
/// `AREA_UNITS` (m2 per unit).
pub fn area_unit(k: &str) -> Option<f64> {
    match k {
        "m2" => Some(1.0),
        "ha" => Some(10000.0),
        "ft2" => Some(0.092_903_04),
        "ac" => Some(4046.856_422_4),
        _ => None,
    }
}
/// A key `AREA_UNITS[k]` finds on `Object.prototype` (truthy in the JS test `AREA_UNITS[o.areaUnit]`).
fn area_unit_known(k: &str) -> bool {
    area_unit(k).is_some()
        || matches!(
            k,
            "constructor"
                | "toString"
                | "valueOf"
                | "hasOwnProperty"
                | "isPrototypeOf"
                | "propertyIsEnumerable"
                | "toLocaleString"
                | "__proto__"
                | "__defineGetter__"
                | "__defineSetter__"
                | "__lookupGetter__"
                | "__lookupSetter__"
        )
}
pub const STATUSES: [&str; 6] = ["draft", "walked", "surveyed", "agreed", "disputed", "registered"];
pub const KINDS: [&str; 4] = ["subdivision", "consolidation", "boundary", "designation"];
pub const MAX_RECORDS: usize = 5000;
pub const MAX_WALKS: usize = 100;
pub const MAX_PROPOSALS: usize = 500;
pub const MAX_RULES: usize = 200;
pub const MAX_CHILDREN: usize = 200;
pub const MAX_RING: usize = 5000;
pub const MAX_MODELS: usize = 20;
pub const MAX_MODEL_BUILDINGS: usize = 500;
/// `DEFAULT_SETTINGS`: `{ areaTolPct: 1, gapTol: 0.5, maxAcc: 15, averageS: 5, yardM: null }`.
pub fn default_settings() -> Value {
    crate::jo! { "areaTolPct" => 1, "gapTol" => 0.5, "maxAcc" => 15, "averageS" => 5, "yardM" => Value::Null }
}

/// `emptyBook()`.
pub fn empty_book() -> Value {
    crate::jo! { "v" => BOOK_VERSION, "seq" => 1, "records" => Value::Array(vec![]), "walks" => Value::Array(vec![]), "proposals" => Value::Array(vec![]), "rules" => Value::Array(vec![]),
    "settings" => default_settings(), "applicant" => Value::Object(obj()), "fields" => Value::Object(obj()), "place" => "", "models" => Value::Array(vec![]), "sheet" => Value::Null }
}

fn matches_id(v: Option<&Value>, re: Option<&fancy_regex::Regex>) -> bool {
    js::test(re, &string_of(v))
}

/// `cleanRecord(o, id)`.
pub fn clean_record(o: &Value, id: &str) -> Option<Value> {
    if !o.is_object() {
        return None;
    }
    let ra = num_opt(o.get("recordArea"), 0.0, 1e15);
    let parcel =
        if matches_id(o.get("parcel"), crate::re!(r"^r\d{1,16}$")) { Value::String(string_of(o.get("parcel"))) } else { Value::Null };
    let unit = match o.get("areaUnit").and_then(Value::as_str) {
        Some(u) if area_unit_known(u) => u.to_string(),
        _ => "m2".to_string(),
    };
    let status = match o.get("status").and_then(Value::as_str) {
        Some(s) if STATUSES.contains(&s) => s.to_string(),
        _ => "draft".to_string(),
    };
    let parent: Vec<Value> =
        js::arr(o.get("parent")).iter().take(50).map(|x| str_(Some(x), 80)).filter(|s| !s.is_empty()).map(Value::String).collect();
    let mut r = crate::jo! {
        "id" => id, "parcel" => parcel, "ref" => str_(o.get("ref"), 80), "holder" => str_(o.get("holder"), 160), "tenure" => str_(o.get("tenure"), 40),
        "use" => str_(o.get("use"), 80), "zone" => str_(o.get("zone"), 80), "recordArea" => ra.filter(|a| *a > 0.0), "areaUnit" => unit,
        "source" => str_(o.get("source"), 200), "status" => status, "notes" => text(o.get("notes"), 2000), "parent" => Value::Array(parent),
    };
    if matches_id(o.get("by"), crate::re!(r"^lp\d{1,16}$")) {
        if let Some(m) = r.as_object_mut() {
            m.insert("by".into(), string_of(o.get("by")).into());
        }
    }
    Some(r)
}

fn point_ok(p: &Value) -> bool {
    matches!((fin(p.get("x")), fin(p.get("y"))), (Some(x), Some(y)) if x.abs() < 1e9 && y.abs() < 1e9)
}
/// `ringOf(pts)`: the points with finite coordinates under 1e9, as `{ x, y }`.
pub fn ring_of(pts: Option<&Value>) -> Vec<Value> {
    js::arr(pts)
        .iter()
        .take(MAX_RING)
        .filter(|p| p.is_object() && point_ok(p))
        .map(|p| crate::jo! { "x" => p.get("x").cloned(), "y" => p.get("y").cloned() })
        .collect()
}
/// `curvedOf(pts)`: a proposal's lot keeps its curved sides (`b` = the bulge of the side that starts at the corner).
fn curved_of(pts: Option<&Value>) -> Vec<Value> {
    js::arr(pts)
        .iter()
        .take(MAX_RING)
        .filter(|p| p.is_object() && point_ok(p))
        .map(|p| match fin(p.get("b")) {
            Some(b) if b != 0.0 && b.abs() <= 1.0 => crate::jo! { "x" => p.get("x").cloned(), "y" => p.get("y").cloned(), "b" => b },
            _ => crate::jo! { "x" => p.get("x").cloned(), "y" => p.get("y").cloned() },
        })
        .collect()
}
fn desig(o: Option<&Value>) -> Value {
    crate::jo! { "use" => str_(o.and_then(|x| x.get("use")), 80), "zone" => str_(o.and_then(|x| x.get("zone")), 80) }
}
fn id_list(v: &[Value], re: Option<&fancy_regex::Regex>) -> Vec<Value> {
    v.iter().map(|x| js::to_js_string(x)).filter(|s| js::test(re, s)).map(Value::String).collect()
}

/// `cleanProposal(o, id)`.
pub fn clean_proposal(o: &Value, id: &str) -> Option<Value> {
    let kind = o.get("kind").and_then(Value::as_str).filter(|k| KINDS.contains(k))?;
    let mut children = Vec::new();
    for c in js::arr(o.get("children")).iter().take(MAX_CHILDREN) {
        let pts = curved_of(c.get("pts"));
        if pts.len() >= 3 || (pts.len() == 2 && pts.iter().any(|p| truthy(p.get("b")))) {
            let name = str_(c.get("name"), 120);
            let d = desig(Some(c));
            children.push(crate::jo! { "name" => if name.is_empty() { "Lot".to_string() } else { name }, "pts" => Value::Array(pts), "use" => d["use"].clone(), "zone" => d["zone"].clone() });
        }
    }
    let re_r = crate::re!(r"^r\d{1,16}$");
    let mut r = crate::jo! {
        "id" => id, "kind" => kind, "title" => str_(o.get("title"), 160), "parents" => Value::Array(id_list(&js::arr(o.get("parents"))[..js::arr(o.get("parents")).len().min(200)], re_r)),
        "children" => Value::Array(children), "from" => desig(o.get("from")), "to" => desig(o.get("to")), "reason" => text(o.get("reason"), 4000),
        "status" => if o.get("status").and_then(Value::as_str) == Some("applied") { "applied" } else { "draft" }, "made" => num(o.get("made"), 1.0, 1e14, 0.0),
    };
    if let Some(m) = r.as_object_mut() {
        if let Some(res) = o.get("result").and_then(Value::as_array) {
            m.insert("result".into(), Value::Array(id_list(&res[..res.len().min(MAX_CHILDREN)], re_r)));
        }
        if let Some(a) = o.get("parentNames").and_then(Value::as_array) {
            m.insert("parentNames".into(), Value::Array(a.iter().take(200).map(|x| Value::String(str_(Some(x), 120))).collect()));
        }
        if let Some(a) = o.get("parentAreas").and_then(Value::as_array) {
            m.insert("parentAreas".into(), Value::Array(a.iter().take(200).map(|x| jnum(num(Some(x), 0.0, 1e15, 0.0))).collect()));
        }
    }
    Some(r)
}

/// `cleanModel(o, id)`: buildings read from an IFC model, kept as outlines in the drawing's own coordinates.
pub fn clean_model(o: &Value, id: &str) -> Option<Value> {
    if !o.is_object() {
        return None;
    }
    let buildings: Vec<Value> = js::arr(o.get("buildings"))
        .iter()
        .take(MAX_MODEL_BUILDINGS)
        .filter_map(|b| {
            let pts = ring_of(b.get("pts"));
            if pts.len() < 3 {
                return None;
            }
            let name = str_(b.get("name"), 120);
            let from = match b.get("gfaFrom").and_then(Value::as_str) {
                Some(s @ ("stated" | "slabs" | "footprint")) => s,
                _ => "footprint",
            };
            Some(crate::jo! { "name" => if name.is_empty() { "Building".to_string() } else { name }, "pts" => Value::Array(pts), "floors" => js::round(num(b.get("floors"), 1.0, 500.0, 1.0)),
                "height" => num(b.get("height"), 0.0, 1e5, 0.0), "gfa" => num(b.get("gfa"), 0.0, 1e12, 0.0), "gfaFrom" => from })
        })
        .collect();
    if buildings.is_empty() {
        return None;
    }
    let name = str_(o.get("name"), 160);
    Some(
        crate::jo! { "id" => id, "name" => if name.is_empty() { "Model".to_string() } else { name }, "cell" => num(o.get("cell"), 0.0, 1000.0, 0.0), "georef" => o.get("georef") == Some(&Value::Bool(true)),
        "added" => num(o.get("added"), 1.0, 1e14, 0.0), "buildings" => Value::Array(buildings) },
    )
}

/// `cleanBook(o)`: the land book a project file carries, every field in range; an unreadable book is the empty one.
pub fn clean_book(o: &Value) -> Value {
    let mut b = empty_book();
    if !o.is_object() || o.get("v").and_then(Value::as_f64) != Some(BOOK_VERSION) {
        return b;
    }
    let mut ids: HashSet<String> = HashSet::new();
    let mut seq: f64 = 1.0;
    let seq_in = o.get("seq").and_then(Value::as_f64);
    seq = match seq_in {
        Some(s) if js::is_integer(s) && s > 0.0 && s < 1e9 => s,
        _ => seq,
    };
    let mut id_of = |raw: Option<&Value>, prefix: &str, seq: &mut f64| -> String {
        let re = js::js_regex(&format!(r"^{prefix}\d{{1,16}}$"), false);
        let r = string_of(raw);
        let id = if js::test(re.as_ref(), &r) && !ids.contains(&r) {
            r
        } else {
            loop {
                let id = format!("{prefix}{}", js::num_to_string(*seq));
                *seq += 1.0;
                if !ids.contains(&id) {
                    break id;
                }
            }
        };
        ids.insert(id.clone());
        id
    };
    let (mut records, mut walks, mut proposals, mut rules, mut models) = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let mut seen: HashSet<String> = HashSet::new();
    for r in js::arr(o.get("records")).iter().take(MAX_RECORDS) {
        let id = id_of(r.get("id"), "lr", &mut seq);
        let Some(mut c) = clean_record(r, &id) else { continue };
        if let Some(p) = c.get("parcel").and_then(Value::as_str).map(str::to_string) {
            if !seen.insert(p) {
                c["parcel"] = Value::Null;
            }
        }
        records.push(c);
    }
    for w in js::arr(o.get("walks")).iter().take(MAX_WALKS) {
        let mut c = clean_walk(w);
        if c.get("ok") == Some(&Value::Bool(true)) {
            let id = id_of(w.get("id"), "lw", &mut seq);
            c["walk"]["id"] = id.into();
            walks.push(c["walk"].clone());
        }
    }
    for p in js::arr(o.get("proposals")).iter().take(MAX_PROPOSALS) {
        let id = id_of(p.get("id"), "lp", &mut seq);
        if let Some(c) = clean_proposal(p, &id) {
            proposals.push(c);
        }
    }
    for r in js::arr(o.get("rules")).iter().take(MAX_RULES) {
        if r.is_object() {
            let id = id_of(r.get("id"), "lu", &mut seq);
            rules.push(crate::jo! { "id" => id, "use" => str_(r.get("use"), 80), "minArea" => num(r.get("minArea"), 0.0, 1e12, 0.0), "minFrontage" => num(r.get("minFrontage"), 0.0, 1e6, 0.0) });
        }
    }
    let empty = Value::Object(obj());
    let s = o.get("settings").filter(|v| truthy(Some(v))).unwrap_or(&empty);
    let ds = default_settings();
    let dflt = |k: &str| ds.get(k).and_then(Value::as_f64);
    let settings = crate::jo! {
        "areaTolPct" => num_opt(s.get("areaTolPct"), 0.0, 100.0).or(dflt("areaTolPct")), "gapTol" => num_opt(s.get("gapTol"), 0.0, 1000.0).or(dflt("gapTol")),
        "maxAcc" => num_opt(s.get("maxAcc"), 0.01, 10000.0).or(dflt("maxAcc")), "averageS" => num_opt(s.get("averageS"), 1.0, 120.0).or(dflt("averageS")),
        "yardM" => num_opt(s.get("yardM"), 0.0, 1000.0).or(dflt("yardM")),
    };
    let mut applicant = obj();
    if let Some(a) = o.get("applicant").filter(|a| a.is_object()) {
        for k in ["name", "agent", "address", "contact", "authority", "site"] {
            let v = str_(a.get(k), 300);
            if !v.is_empty() {
                applicant.insert(k.into(), v.into());
            }
        }
    }
    let mut fields = obj();
    if let Some(f) = o.get("fields").and_then(Value::as_object) {
        for (k, v) in f.iter().take(100) {
            let val = str_(Some(v), 600);
            if js::test(crate::re!(r"^[a-z][a-z0-9_]{0,40}$"), k) && !val.is_empty() {
                fields.insert(k.clone(), val.into());
            }
        }
    }
    for m in js::arr(o.get("models")).iter().take(MAX_MODELS) {
        let id = id_of(m.get("id"), "lm", &mut seq);
        if let Some(c) = clean_model(m, &id) {
            models.push(c);
        }
    }
    let mut sheet = Value::Null;
    if let Some(sh) = o.get("sheet").filter(|s| s.is_object()) {
        let (a, bx, by) = (number(sh.get("a")), number(sh.get("bx")), number(sh.get("by")));
        if is_fin(a) && a > 0.0 && is_fin(bx) && is_fin(by) {
            sheet = crate::jo! { "file" => str_(sh.get("file"), 160), "a" => a, "bx" => bx, "by" => by };
        }
    }
    let place = match o.get("place").and_then(Value::as_str) {
        Some(p) if js::test(crate::re!(r"^[a-z][a-z0-9-]{1,40}$"), p) => p.to_string(),
        _ => String::new(),
    };
    for id in &ids {
        if let Some(c) = crate::re!(r"(\d+)$").and_then(|re| re.captures(id).ok().flatten()) {
            let n = js::str_to_number(c.get(1).map_or("", |m| m.as_str()));
            if n >= seq {
                seq = n + 1.0;
            }
        }
    }
    if let Some(m) = b.as_object_mut() {
        m.insert("seq".into(), jnum(seq));
        m.insert("records".into(), Value::Array(records));
        m.insert("walks".into(), Value::Array(walks));
        m.insert("proposals".into(), Value::Array(proposals));
        m.insert("rules".into(), Value::Array(rules));
        m.insert("settings".into(), settings);
        m.insert("applicant".into(), Value::Object(applicant));
        m.insert("fields".into(), Value::Object(fields));
        m.insert("models".into(), Value::Array(models));
        m.insert("sheet".into(), sheet);
        m.insert("place".into(), place.into());
    }
    b
}

/// `bookEmpty(b)`: true when a book holds nothing worth writing into a project file.
pub fn book_empty(b: &Value) -> bool {
    if !truthy(Some(b)) {
        return true;
    }
    let len = |k: &str| js::arr(b.get(k)).len();
    let keys = |k: &str| b.get(k).and_then(Value::as_object).map_or(0, Map::len);
    let ds = default_settings();
    let settings = b.get("settings");
    len("records") == 0
        && len("walks") == 0
        && len("proposals") == 0
        && len("rules") == 0
        && keys("applicant") == 0
        && keys("fields") == 0
        && !truthy(b.get("place"))
        && len("models") == 0
        && !truthy(b.get("sheet"))
        && ds.as_object().is_some_and(|d| {
            d.iter().all(|(k, v)| match (settings.and_then(|s| s.get(k)), v.as_f64()) {
                (Some(Value::Null), None) => true,
                (Some(x), Some(dv)) => x.as_f64() == Some(dv),
                _ => false,
            })
        })
}
