//! profiles.js (0.13 FX.846): several named profiles on one alignment. Every function changes the alignment record (a JSON object)
//! in place; call it inside a project change (one undo step). `a.pvis` stays THE ACTIVE PROFILE; the others sit in `a.profiles`
//! (`{id, name, color, pvis}`, absent while there is only one). Names are unique on an alignment (case ignored); colors are keys of
//! [`PROFILE_COLORS`].

use crate::element_styles;
use crate::js::{self, truthy};
use serde_json::{Map, Value, json};
use std::collections::HashSet;

pub const PROFILE_COLORS: [&str; 8] = ["red", "blue", "green", "orange", "violet", "cyan", "magenta", "ochre"];
pub const MAX_PROFILES: usize = 12;
pub const NAME_MAX: usize = 120;

/// One of the alignment's profiles as [`profiles_of`] lists it.
#[derive(Clone, Debug, PartialEq)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub color: String,
    pub active: bool,
    pub pvis: Value,
}

/// `num(id)`: `Number(String(id).slice(1))`.
fn num(id: &str) -> f64 {
    js::str_to_number(&js::slice16_range(id, 1, None))
}
/// `isId(id)`: `p` and one to four digits.
fn is_id(id: Option<&Value>) -> bool {
    match id.and_then(Value::as_str) {
        Some(s) => s.len() >= 2 && s.len() <= 5 && s.starts_with('p') && s[1..].bytes().all(|b| b.is_ascii_digit()),
        None => false,
    }
}
fn clone_pvis(pvis: Option<&Value>) -> Value {
    match pvis {
        Some(Value::Array(a)) => Value::Array(a.clone()),
        _ => json!([]),
    }
}
/// `cleanName(s)`: control characters to spaces, runs of white space to one, trimmed, at most [`NAME_MAX`] UTF-16 units; "" for a non-string.
pub fn clean_name(s: Option<&Value>) -> String {
    match s.and_then(Value::as_str) {
        Some(t) => {
            let mut out = String::new();
            let mut gap = false;
            for c in t.chars().map(|c| if (c as u32) < 0x20 { ' ' } else { c }) {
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
            // a leading run of white space is trimmed; a trailing one never gets its space
            js::slice16(js::trim(js::trim_start(&out)), NAME_MAX)
        }
        None => String::new(),
    }
}
/// `colorKey(c)`.
pub fn color_key(c: Option<&Value>) -> Option<&'static str> {
    let s = c.and_then(Value::as_str)?;
    PROFILE_COLORS.iter().copied().find(|k| *k == s)
}

fn get<'a>(a: &'a Value, k: &str) -> Option<&'a Value> {
    a.get(k)
}
fn put(a: &mut Value, k: &str, v: Value) {
    if let Some(m) = a.as_object_mut() {
        m.insert(k.to_string(), v);
    }
}
fn del(a: &mut Value, k: &str) {
    if let Some(m) = a.as_object_mut() {
        m.remove(k);
    }
}
fn others(a: &Value) -> &[Value] {
    js::arr(get(a, "profiles"))
}

/// `activeId(a)`: the active profile's id (`p1` when absent).
pub fn active_id(a: &Value) -> String {
    let v = get(a, "profId");
    if is_id(v) { v.and_then(Value::as_str).unwrap_or("p1").to_string() } else { "p1".to_string() }
}
/// `activeColor(a)`.
pub fn active_color(a: &Value) -> String {
    color_key(get(a, "profColor")).unwrap_or("red").to_string()
}
/// `activeName(a, defaultName)`.
pub fn active_name(a: &Value, default_name: &str) -> String {
    let n = clean_name(get(a, "profName"));
    if n.is_empty() { default_name.to_string() } else { n }
}

/// `profilesOf(a, defaultName)`: all the profiles in the order they were made (by the number in the id).
pub fn profiles_of(a: &Value, default_name: &str) -> Vec<Profile> {
    let mut out = vec![Profile {
        id: active_id(a),
        name: active_name(a, default_name),
        color: active_color(a),
        active: true,
        pvis: match get(a, "pvis") {
            Some(Value::Array(v)) => Value::Array(v.clone()),
            _ => json!([]),
        },
    }];
    for p in others(a) {
        let s = |k: &str| js::string_or_empty(p.get(k));
        out.push(Profile {
            id: s("id"),
            name: s("name"),
            color: s("color"),
            active: false,
            pvis: p.get("pvis").cloned().unwrap_or(Value::Null),
        });
    }
    js::sort_by(&mut out, |x, y| num(&x.id) - num(&y.id));
    out
}
/// `countOf(a)`.
pub fn count_of(a: &Value) -> usize {
    1 + others(a).len()
}

/// `uniqueName(a, base, defaultName, except)`: a name no other profile of the alignment has: `base`, else "base 2", "base 3" ….
pub fn unique_name(a: &Value, base: &str, default_name: &str, except: Option<&str>) -> String {
    let used: HashSet<String> =
        profiles_of(a, default_name).iter().filter(|p| Some(p.id.as_str()) != except).map(|p| js::lower(&p.name)).collect();
    let b0 = clean_name(Some(&Value::String(base.to_string())));
    let b = if b0.is_empty() { default_name.to_string() } else { b0 };
    if !used.contains(&js::lower(&b)) {
        return b;
    }
    for n in 2..1000 {
        let c = js::slice16(&format!("{b} {n}"), NAME_MAX + 4);
        if !used.contains(&js::lower(&c)) {
            return c;
        }
    }
    b
}
fn next_id(a: &Value, default_name: &str) -> String {
    let mut m = 0.0f64;
    for p in profiles_of(a, default_name) {
        let n = num(&p.id);
        m = if m.is_nan() || n.is_nan() { f64::NAN } else { m.max(n) };
    }
    format!("p{}", js::num_to_string(m + 1.0))
}
/// `freeColor(a, defaultName)`: the first color no profile uses, else by count.
pub fn free_color(a: &Value, default_name: &str) -> &'static str {
    let ps = profiles_of(a, default_name);
    let used: HashSet<&str> = ps.iter().map(|p| p.color.as_str()).collect();
    PROFILE_COLORS.iter().copied().find(|c| !used.contains(c)).unwrap_or(PROFILE_COLORS[ps.len() % PROFILE_COLORS.len()])
}

/// `addProfile(a, {name, defaultName, base})`: a copy of the active profile's PVIs (or `base`) with its own name and color; it does
/// not become active. → its id, or `None` at the limit.
pub fn add_profile(a: &mut Value, name: &str, default_name: &str, base: Option<&Value>) -> Option<String> {
    if count_of(a) >= MAX_PROFILES {
        return None;
    }
    let id = next_id(a, default_name);
    let color = free_color(a, default_name);
    let nm = unique_name(a, name, default_name, None);
    let pvis = clone_pvis(base.filter(|b| truthy(Some(b))).or(get(a, "pvis")));
    let entry = json!({ "id": id, "name": nm, "color": color, "pvis": pvis });
    if !matches!(get(a, "profiles"), Some(v) if truthy(Some(v))) {
        put(a, "profiles", json!([]));
    }
    if let Some(l) = a.get_mut("profiles").and_then(Value::as_array_mut) {
        l.push(entry);
    }
    Some(id)
}

/// `renameProfile(a, id, name, defaultName)` → `{ok, name}` | `{ok: false, why: 'empty' | 'taken' | 'missing'}`.
pub fn rename_profile(a: &mut Value, id: &str, name: &str, default_name: &str) -> Value {
    let nm = clean_name(Some(&Value::String(name.to_string())));
    if nm.is_empty() {
        return json!({ "ok": false, "why": "empty" });
    }
    let all = profiles_of(a, default_name);
    let Some(me) = all.iter().find(|p| p.id == id) else { return json!({ "ok": false, "why": "missing" }) };
    if all.iter().any(|p| p.id != id && js::lower(&p.name) == js::lower(&nm)) {
        return json!({ "ok": false, "why": "taken" });
    }
    if me.active {
        put(a, "profName", Value::String(nm.clone()));
    } else if let Some(p) = a
        .get_mut("profiles")
        .and_then(Value::as_array_mut)
        .and_then(|l| l.iter_mut().find(|p| p.get("id").and_then(Value::as_str) == Some(id)))
    {
        put(p, "name", Value::String(nm.clone()));
    }
    json!({ "ok": true, "name": nm })
}

/// `setColor(a, id, color, defaultName)`.
pub fn set_color(a: &mut Value, id: &str, color: &str, _default_name: &str) -> bool {
    let Some(c) = color_key(Some(&Value::String(color.to_string()))) else { return false };
    if id == active_id(a) {
        if c == "red" {
            del(a, "profColor");
        } else {
            put(a, "profColor", json!(c));
        }
        return true;
    }
    match a
        .get_mut("profiles")
        .and_then(Value::as_array_mut)
        .and_then(|l| l.iter_mut().find(|p| p.get("id").and_then(Value::as_str) == Some(id)))
    {
        Some(p) => {
            put(p, "color", json!(c));
            true
        }
        None => false,
    }
}

/// `setActive(a, id, defaultName)`: profile `id` becomes the active one (its PVIs, name and color move into `pvis` / `profName` /
/// `profColor`, the old active one into `profiles`).
pub fn set_active(a: &mut Value, id: &str, default_name: &str) -> bool {
    if id == active_id(a) {
        return true;
    }
    let Some(i) = others(a).iter().position(|p| p.get("id").and_then(Value::as_str) == Some(id)) else { return false };
    let next = others(a)[i].clone();
    let mut old = Map::new();
    old.insert("id".into(), json!(active_id(a)));
    old.insert("name".into(), json!(active_name(a, default_name)));
    old.insert("color".into(), json!(active_color(a)));
    old.insert(
        "pvis".into(),
        match get(a, "pvis") {
            Some(v) if truthy(Some(v)) => v.clone(),
            _ => json!([]),
        },
    );
    if let Some(es) = get(a, "profEs").filter(|v| truthy(Some(v))) {
        old.insert("es".into(), es.clone());
    }
    if let Some(l) = a.get_mut("profiles").and_then(Value::as_array_mut) {
        l[i] = Value::Object(old);
    }
    match next.get("pvis") {
        Some(v) => put(a, "pvis", v.clone()),
        None => del(a, "pvis"),
    }
    put(a, "profId", next.get("id").cloned().unwrap_or(Value::Null));
    put(a, "profName", next.get("name").cloned().unwrap_or(Value::Null));
    if next.get("color").and_then(Value::as_str) == Some("red") {
        del(a, "profColor");
    } else {
        put(a, "profColor", next.get("color").cloned().unwrap_or(Value::Null));
    }
    if get(a, "profId").and_then(Value::as_str) == Some("p1") {
        del(a, "profId");
    }
    match next.get("es").filter(|v| truthy(Some(v))) {
        Some(es) => put(a, "profEs", es.clone()),
        None => del(a, "profEs"),
    }
    true
}

/// `deleteProfile(a, id, defaultName)`: never the last one; deleting the active one makes the earliest other profile active.
pub fn delete_profile(a: &mut Value, id: &str, default_name: &str) -> bool {
    if count_of(a) < 2 {
        return false;
    }
    let keep = |a: &mut Value, id: &str| {
        let kept: Vec<Value> =
            js::arr(a.get("profiles")).iter().filter(|p| p.get("id").and_then(Value::as_str) != Some(id)).cloned().collect();
        put(a, "profiles", Value::Array(kept));
    };
    if id == active_id(a) {
        let mut l: Vec<Value> = others(a).to_vec();
        js::sort_by(&mut l, |x, y| {
            num(x.get("id").and_then(Value::as_str).unwrap_or("")) - num(y.get("id").and_then(Value::as_str).unwrap_or(""))
        });
        let Some(first) = l.first().and_then(|p| p.get("id")).and_then(Value::as_str).map(str::to_string) else { return false };
        set_active(a, &first, default_name);
        keep(a, id);
    } else {
        if !others(a).iter().any(|p| p.get("id").and_then(Value::as_str) == Some(id)) {
            return false;
        }
        keep(a, id);
    }
    if others(a).is_empty() {
        del(a, "profiles");
    }
    true
}

/// `cleanProfileKeys(raw, cleanPvi, defaultName, limit)`: the profile keys of a raw alignment read from a file (untrusted):
/// `{profId?, profColor?, profEs?, profiles?}` to merge into the cleaned alignment. `clean_pvi` is the active profile's own cleaner
/// (`None` drops the entry).
pub fn clean_profile_keys(raw: &Value, clean_pvi: &dyn Fn(&Value) -> Option<Value>, default_name: &str, limit: usize) -> Value {
    let mut out = Map::new();
    let mut used: HashSet<String> = HashSet::new();
    let mut names: HashSet<String> = HashSet::new();
    let pid = if is_id(raw.get("profId")) { js::string_or_empty(raw.get("profId")) } else { "p1".to_string() };
    used.insert(pid.clone());
    let nm0 = clean_name(raw.get("profName"));
    let active_nm = if nm0.is_empty() { default_name.to_string() } else { nm0 };
    names.insert(js::lower(&active_nm));
    let col = color_key(raw.get("profColor"));
    if pid != "p1" {
        out.insert("profId".into(), json!(pid));
    }
    if let Some(c) = col.filter(|c| *c != "red") {
        out.insert("profColor".into(), json!(c));
    }
    let es = element_styles::clean_name(raw.get("profEs"));
    if !es.is_empty() {
        out.insert("profEs".into(), json!(es));
    }
    let mut list: Vec<Value> = Vec::new();
    let src: Vec<&Value> = match raw.get("profiles") {
        Some(Value::Array(a)) => a.iter().take(MAX_PROFILES - 1).collect(),
        _ => Vec::new(),
    };
    for p in src {
        if !(p.is_object() || p.is_array()) {
            continue;
        }
        let pvis: Vec<Value> = match p.get("pvis") {
            Some(Value::Array(a)) => a.iter().take(limit).filter_map(clean_pvi).filter(|v| truthy(Some(v))).collect(),
            _ => Vec::new(),
        };
        let id = match p.get("id") {
            v if is_id(v) && !used.contains(v.and_then(Value::as_str).unwrap_or("")) => v.and_then(Value::as_str).unwrap_or("").to_string(),
            _ => {
                let mut n = 1;
                while used.contains(&format!("p{n}")) {
                    n += 1;
                }
                format!("p{n}")
            }
        };
        used.insert(id.clone());
        let c = clean_name(p.get("name"));
        let mut nm = if c.is_empty() { format!("{default_name} {}", list.len() + 2) } else { c };
        if names.contains(&js::lower(&nm)) {
            let mut n = 2;
            while names.contains(&js::lower(&format!("{nm} {n}"))) {
                n += 1;
            }
            nm = format!("{nm} {n}");
        }
        names.insert(js::lower(&nm));
        let es = element_styles::clean_name(p.get("es"));
        let color = color_key(p.get("color")).unwrap_or(PROFILE_COLORS[(list.len() + 1) % PROFILE_COLORS.len()]);
        let mut e = Map::new();
        e.insert("id".into(), json!(id));
        e.insert("name".into(), json!(nm));
        e.insert("color".into(), json!(color));
        e.insert("pvis".into(), Value::Array(pvis));
        if !es.is_empty() {
            e.insert("es".into(), json!(es));
        }
        list.push(Value::Object(e));
    }
    if !list.is_empty() {
        out.insert("profiles".into(), Value::Array(list));
    }
    Value::Object(out)
}

/// `importProfiles(list, defaultName)`: LandXML import — the file's profiles of one alignment (`[{name, pvis}]`) as the alignment's
/// keys: the first is the active profile, the others follow by name. → `{pvis, profName?, profiles?}`.
pub fn import_profiles(list: &[Value], default_name: &str) -> Value {
    let src: Vec<&Value> = list.iter().take(MAX_PROFILES).collect();
    let Some(first) = src.first() else { return json!({ "pvis": [] }) };
    let mut names: HashSet<String> = HashSet::new();
    let mut out = Map::new();
    if let Some(p) = first.get("pvis") {
        out.insert("pvis".into(), p.clone());
    }
    let mut uniq = |raw: Option<&Value>, fallback: &str| -> String {
        let c = clean_name(raw);
        let mut nm = if c.is_empty() { fallback.to_string() } else { c };
        if names.contains(&js::lower(&nm)) {
            let mut n = 2;
            while names.contains(&js::lower(&format!("{nm} {n}"))) {
                n += 1;
            }
            nm = format!("{nm} {n}");
        }
        names.insert(js::lower(&nm));
        nm
    };
    let first_name = uniq(first.get("name"), default_name);
    if !clean_name(first.get("name")).is_empty() {
        out.insert("profName".into(), json!(first_name));
    }
    if src.len() > 1 {
        let mut l = Vec::new();
        for (i, p) in src[1..].iter().enumerate() {
            let name = uniq(p.get("name"), &format!("{default_name} {}", i + 2));
            l.push(json!({ "id": format!("p{}", i + 2), "name": name, "color": PROFILE_COLORS[(i + 1) % PROFILE_COLORS.len()],
                "pvis": p.get("pvis").cloned().unwrap_or(Value::Null) }));
        }
        out.insert("profiles".into(), Value::Array(l));
    }
    Value::Object(out)
}
