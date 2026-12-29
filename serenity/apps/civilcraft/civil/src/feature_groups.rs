//! feature-groups.js — feature groups (0.13 FX.777, suggestion #2408 recommendation 1): a design object made of feature
//! lines (and survey points) that grades as ONE object, like a pad. A group IS a terrain made of design lines: its own
//! surface is built by the same `buildTerrain` and laid in by the same `terrainItem`.

use crate::i18n::t;
use crate::js::{arr, fin, slice16, string_of, strip_controls, trim};
use crate::re;
use crate::terrains;
use serde_json::{Value, json};

pub const MAX_GROUPS: usize = 200;
pub const KINDS: [&str; 5] = ["line", "point", "template", "offset", "curve"];
const MAX_MEMBERS: usize = 5000;

fn line_id(v: Option<&Value>) -> Option<String> {
    let s = string_of(v);
    crate::js::test(re!(r"^f\d{1,16}$"), &s).then_some(s)
}

/// An add-on's definition of an intersection corridor: plain data, kept word for word (at most 400,000 characters), never read here.
fn keep_def(d: Option<&Value>) -> Option<Value> {
    let d = d.filter(|d| d.is_object())?;
    let by = string_of(d.get("by"));
    if !crate::js::test(re!(r"^[a-z][a-z0-9-]{1,63}$"), &by) {
        return None;
    }
    (crate::project::js_stringify(d).len() <= 400_000).then(|| d.clone())
}

/// `cleanGroup(obj)` (untrusted: the project file).
pub fn clean_group(o: Option<&Value>) -> Option<Value> {
    let o = o.filter(|o| o.is_object())?;
    let ix = o.get("ix") == Some(&Value::Bool(true));
    let ixg = o.get("ixg") == Some(&Value::Bool(true));
    let mut seen: Vec<String> = Vec::new();
    let mut members: Vec<Value> = Vec::new();
    for m in arr(o.get("members")).iter().take(MAX_MEMBERS * 2) {
        if !m.is_object() {
            continue;
        }
        let Some(kind) = m.get("kind").and_then(Value::as_str).filter(|k| KINDS.contains(k)) else { continue };
        let ms = string_of(m.get("id"));
        let id = match kind {
            "line" => line_id(m.get("id")).unwrap_or_default(),
            "template" => {
                if crate::js::test(re!(r"^ft\d{1,16}$"), &ms) {
                    ms
                } else {
                    String::new()
                }
            }
            // (offset, curve: an intersection corridor's) any line but a curve return or a feature line
            "offset" => {
                if ix && crate::js::test(re!(r"^[a-z]+\d{1,16}$"), &ms) && !ms.starts_with("rt") && !crate::js::test(re!(r"^f\d"), &ms) {
                    ms
                } else {
                    String::new()
                }
            }
            "curve" => {
                if ix && crate::js::test(re!(r"^rt\d{1,16}$"), &ms) {
                    ms
                } else {
                    String::new()
                }
            }
            // (a point: its row name, kept as it is when it is not blank)
            _ => match m.get("id") {
                Some(Value::String(_) | Value::Number(_)) if !trim(&ms).is_empty() => slice16(&ms, 60),
                _ => String::new(),
            },
        };
        if id.is_empty() || seen.contains(&format!("{kind}:{id}")) {
            continue;
        }
        seen.push(format!("{kind}:{id}"));
        let mut mm = serde_json::Map::new();
        mm.insert("kind".into(), json!(kind));
        mm.insert("id".into(), json!(id));
        if kind == "offset" {
            if let Some(Value::Object(l)) = crate::line_limits::clean_limits(Some(m)) {
                mm.extend(l);
            }
            let meet = string_of(m.get("meet"));
            if m.get("meet").is_some() && crate::js::test(re!(r"^[a-z]+\d{1,16}$"), &meet) {
                mm.insert("meet".into(), json!(meet));
            }
        }
        if ix && m.get("plan") == Some(&Value::Bool(true)) {
            mm.insert("plan".into(), json!(true));
        }
        members.push(Value::Object(mm));
        if members.len() >= MAX_MEMBERS {
            break;
        }
    }
    let id_s = string_of(o.get("id"));
    let id = if crate::js::test(re!(r"^fg\d{1,16}$"), &id_s) { Some(Value::String(id_s)) } else { None };
    let raw_name = crate::js::string_or_empty(o.get("name"));
    let name = slice16(trim(&strip_controls(&raw_name, " ")), 120);
    let name = if name.is_empty() { t("fg.name.default", &[]) } else { name };
    let mut out = serde_json::Map::new();
    out.insert("id".into(), id.unwrap_or(Value::Null));
    out.insert("name".into(), json!(name));
    out.insert("on".into(), json!(o.get("on") != Some(&Value::Bool(false))));
    out.insert("members".into(), Value::Array(members));
    out.insert("boundary".into(), line_id(o.get("boundary")).map_or(Value::Null, Value::String));
    if ix {
        out.insert("ix".into(), json!(true)); // s-3311: an intersection corridor (intersection-corridor.js)
    } else if ixg {
        out.insert("ixg".into(), json!(true)); // a plain feature group that the Intersection grading panel also lists
    }
    if (ix || ixg)
        && let Some(Value::Array(h)) = o.get("holes")
    {
        let mut ids: Vec<String> = Vec::new();
        for x in h.iter().take(200) {
            if let Some(l) = line_id(Some(x))
                && !ids.contains(&l)
            {
                ids.push(l);
            }
        }
        if !ids.is_empty() {
            out.insert("holes".into(), json!(ids));
        }
    }
    if ix && o.get("plan") == Some(&Value::Bool(true)) {
        out.insert("plan".into(), json!(true));
    }
    if ix && let Some(d) = keep_def(o.get("def")) {
        out.insert("def".into(), d);
    }
    if ix && let Some(Value::Object(ab)) = o.get("about") {
        let mut about = serde_json::Map::new();
        for (k, v) in ab.iter().take(20) {
            if !crate::js::test(re!(r"^[a-z]{1,20}$"), k) {
                continue;
            }
            match v {
                Value::String(sv) => {
                    let c: String = sv.chars().map(|c| if (c as u32) < 0x20 || c as u32 == 0x7f { ' ' } else { c }).collect();
                    about.insert(k.clone(), json!(slice16(&c, 80)));
                }
                Value::Number(n) if n.as_f64().is_some_and(f64::is_finite) => {
                    about.insert(k.clone(), v.clone());
                }
                _ => {}
            }
        }
        out.insert("about".into(), Value::Object(about));
    }
    Some(Value::Object(out))
}

/// `membersOf(g)` → `{ lines, points, templates }`.
pub fn members_of(g: &Value) -> Value {
    let mut lines: Vec<Value> = Vec::new();
    let mut points: Vec<Value> = Vec::new();
    let mut templates: Vec<Value> = Vec::new();
    for m in arr(g.get("members")) {
        let id = m.get("id").cloned().unwrap_or(Value::Null);
        match m.get("kind").and_then(Value::as_str) {
            Some("line") => lines.push(id),
            Some("point") => points.push(id),
            Some("template") => templates.push(id),
            _ => {}
        }
    }
    json!({ "lines": lines, "points": points, "templates": templates })
}

/// The group as the terrain-shaped record `terrains.js` builds and lays in.
pub fn group_as_terrain(g: &Value) -> Value {
    let m = members_of(g);
    json!({ "id": g.get("id").cloned().unwrap_or(Value::Null), "name": g.get("name").cloned().unwrap_or(Value::Null),
        "on": g.get("on") != Some(&Value::Bool(false)), "features": m.get("lines").cloned().unwrap_or(Value::Array(Vec::new())),
        "points": m.get("points").cloned().unwrap_or(Value::Array(Vec::new())), "boundary": g.get("boundary").cloned().unwrap_or(Value::Null), "holes": g.get("holes").filter(|h| crate::js::truthy(Some(h))).cloned().unwrap_or(json!([])) })
}

fn used(g: &Value) -> Vec<String> {
    let m = members_of(g);
    let mut out: Vec<String> = arr(m.get("lines")).iter().filter_map(|x| x.as_str().map(str::to_string)).collect();
    out.extend(arr(g.get("holes")).iter().filter_map(|x| x.as_str().map(str::to_string)));
    if let Some(b) = g.get("boundary").and_then(Value::as_str) {
        out.push(b.to_string());
    }
    out
}

/// `groupDeps(state, pointsVersion)`: what the groups depend on (for the project's memo keys).
pub fn group_deps(state: &Value, points_version: u64) -> String {
    let groups = arr(state.get("featureGroups"));
    if groups.is_empty() {
        return String::new();
    }
    let mut ids: Vec<String> = Vec::new();
    for g in groups {
        for id in used(g) {
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
    }
    let mut gl: Vec<Value> = Vec::new();
    for g in groups {
        let mut o = g.as_object().cloned().unwrap_or_default();
        o.shift_remove("name");
        gl.push(Value::Object(o));
    }
    let feats: Vec<Value> = arr(state.get("features"))
        .iter()
        .filter(|f| f.get("id").and_then(Value::as_str).is_some_and(|id| ids.iter().any(|x| x == id)))
        .map(|f| json!([f.get("id"), f.get("pts"), f.get("closed"), f.get("stroke")]))
        .collect();
    let any_pts = groups.iter().any(|g| !arr(members_of(g).get("points")).is_empty());
    let v = json!(["fg", gl, feats, state.get("units"), if any_pts { json!(points_version) } else { json!(0) }]);
    crate::project::js_stringify(&v)
}

/// `groupBuilt(g)`: a group's own surface and figures.
pub fn group_built(state: &Value, points: &[crate::points::Pt], units: &str, g: &Value) -> terrains::TerrainBuild {
    let tn = group_as_terrain(g);
    let feats = arr(state.get("features"));
    let pts: Vec<crate::points::Pt> = if arr(tn.get("points")).is_empty() { Vec::new() } else { points.to_vec() };
    terrains::build_terrain(&tn, feats, &pts, units)
}

/// `groupOutline(id)`: a group's outline in plan: its outer ring, or null when it has no surface.
pub fn group_outline(state: &Value, points: &[crate::points::Pt], units: &str, id: &str) -> Option<Vec<Value>> {
    let g = arr(state.get("featureGroups")).iter().find(|g| g.get("id").and_then(Value::as_str) == Some(id))?.clone();
    let b = group_built(state, points, units, &g);
    let outer = b.outer?;
    (outer.len() >= 3).then(|| outer.iter().map(|p| json!({ "x": p.x, "y": p.y })).collect())
}

#[allow(dead_code)]
fn _unused(v: Option<&Value>) -> bool {
    fin(v).is_some()
}
