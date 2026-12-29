//! drawing-model.js (0.17.0): what a part's drawing is made of, as saved in the part file, and the operations on it: ids,
//! sheets, views and their layout, breaks and broken-out windows, the hidden bodies of a view, a view's own name, the
//! file-version tests and the margins. A drawing is a JSON object (`serde_json::Value`, keys in the JS order) that the
//! operations change in place, as the JS does.
//!
//! Not here: `readViewSet` (the untrusted-file reader). It stands on drawing-items.js (`readItems`, `pruneAttach`),
//! drawing-favorites.js (`readBlock`), drawing-border.js (`readBorder`), drawing-status.js (`readStatus`, `readStatusStamp`),
//! drawing-cut.js (`readCut`), asm-parts-list.js (`readPartsList`) and drawing-lines.js (`readLines`), none of which is in
//! this crate yet.
//!
//! Spec gaps against the JS: a drawing, view or break that is not the object the JS expects (it throws a TypeError there) is
//! treated as an empty one, or answered with an error saying so; `newId` refuses an entry whose `id` is not a string.

use crate::drawing_body_hide::{added_view, own_hidden, parent_of};
use crate::drawing_ends::{S1_KEYS, sheet_ends, uses_drawing_ends};
use crate::drawing_model_uses::uses_sheet_copy_grid;
use crate::i18n::t;
use crate::{js, jv};
use serde_json::{Map, Value, json};

pub const BUILTIN_VIEWS: [&str; 6] = ["front", "top", "right", "iso", "section", "detail"];
pub const MAX_VIEWS: usize = 60;
pub const MAX_SHEETS: usize = 20;
pub const MAX_BREAKS: usize = 40;
pub const MAX_BODY_KEYS: usize = 2000;
pub const SCALE_MIN: f64 = 0.001;
pub const SCALE_MAX: f64 = 100.0;
pub const BUILT_MARGIN: f64 = 10.0;
pub const MARGIN_KEYS: [&str; 4] = ["l", "r", "t", "b"];
pub const VIEW_NAME_MAX: usize = 80;
pub const GRID_MIN: f64 = 0.5;
pub const GRID_MAX: f64 = 200.0;
pub const LETTERS: &str = "CDEFGHJKLMNPRSTUVWXYZ";
pub const SHADE_MODES: [&str; 2] = ["lines", "only"];
pub const TANGENT_MODES: [&str; 3] = ["off", "thin", "on"];
pub const LONG_KEYS: [&str; 5] = ["a4x3", "a4x4", "a4x5", "a3x3", "a3x4"];
const MAX_OUTLINE_POINTS: usize = 60;

fn num_in(v: Option<&Value>, lo: f64, hi: f64) -> bool {
    jv::finite(v).is_some_and(|x| x >= lo && x <= hi)
}
fn num(v: Option<&Value>) -> bool {
    num_in(v, -1e7, 1e7)
}
fn pt(p: &Value) -> bool {
    p.as_array().is_some_and(|a| a.len() == 2 && num(a.first()) && num(a.get(1)))
}
fn truthy(v: Option<&Value>) -> bool {
    jv::truthy(v)
}
fn obj_len(v: Option<&Value>) -> usize {
    v.and_then(Value::as_object).map_or(0, Map::len)
}

fn digits_ok(s: &str, lo: usize, hi: usize) -> bool {
    (lo..=hi).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit())
}
/// `/^<prefix>[1-9]\d{0,n}$/` (`max` digits after the first).
fn id_like(s: &str, prefix: char, max: usize) -> bool {
    let mut c = s.chars();
    c.next() == Some(prefix) && {
        let rest = c.as_str();
        rest.bytes().next().is_some_and(|b| (b'1'..=b'9').contains(&b)) && digits_ok(rest, 1, max + 1)
    }
}

/// `isViewRef(s)`: a built-in view id or `v<n>`.
pub fn is_view_ref(s: Option<&Value>) -> bool {
    match s.and_then(Value::as_str) {
        Some(s) => BUILTIN_VIEWS.contains(&s) || id_like(s, 'v', 4),
        None => false,
    }
}

/// `validScale(s)` (MW.1011): a typed scale inside the limits.
pub fn valid_scale(s: Option<&Value>) -> bool {
    num_in(s, SCALE_MIN * (1.0 - 1e-9), SCALE_MAX * (1.0 + 1e-9))
}

/// `validFrame(f)` (MW.674): three unit vectors, square to each other, with right × up = dir.
pub fn valid_frame(f: Option<&Value>) -> bool {
    let Some(f) = f.filter(|f| truthy(Some(f))) else { return false };
    let mut v: Vec<[f64; 3]> = Vec::new();
    for k in ["right", "up", "dir"] {
        let Some(a) = f.get(k).and_then(Value::as_array).filter(|a| a.len() == 3) else { return false };
        let mut p = [0.0; 3];
        for (i, x) in a.iter().enumerate() {
            let Some(n) = jv::finite(Some(x)) else { return false };
            p[i] = n;
        }
        v.push(p);
    }
    let (r, u, d) = (v[0], v[1], v[2]);
    let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    if [r, u, d].iter().any(|a| (js::hypot3(a[0], a[1], a[2]) - 1.0).abs() > 1e-6) || dot(r, u).abs() > 1e-6 {
        return false;
    }
    js::hypot3(r[1] * u[2] - r[2] * u[1] - d[0], r[2] * u[0] - r[0] * u[2] - d[1], r[0] * u[1] - r[1] * u[0] - d[2]) <= 1e-6
}

/// `nextLetter(d)`: the next free letter for an added view (no I, O, Q).
pub fn next_letter(d: &Value) -> String {
    let used: Vec<&str> =
        jv::arr(d.get("views")).iter().filter_map(|v| v.get("letter").and_then(Value::as_str)).filter(|s| !s.is_empty()).collect();
    for n in 0..40 {
        for l in LETTERS.chars() {
            let s = if n > 0 { format!("{l}{n}") } else { l.to_string() };
            if !used.contains(&s.as_str()) {
                return s;
            }
        }
    }
    "Z99".to_string()
}

/// `newId(d, prefix)`: one counter for every id of the drawing.
pub fn new_id(d: &mut Value, prefix: &str) -> Result<String, String> {
    let mut n = {
        let nx = jv::as_num(d.get("nextId")).filter(|x| *x != 0.0 && !x.is_nan()).unwrap_or(1.0);
        js::max(nx, if prefix == "s" { 2.0 } else { 1.0 })
    };
    for k in ["views", "sheets", "breaks", "breakouts", "dims", "marks", "items", "ordinates"] {
        for x in jv::arr(d.get(k)) {
            let Some(id) = x.get("id").and_then(Value::as_str) else { return Err("internal: an entry without an id".to_string()) };
            let rest: String = id.chars().skip(1).collect();
            n = js::max(n, js::str_num(&rest) + 1.0);
        }
    }
    jv::set(d, "nextId", jv::num(n + 1.0));
    Ok(format!("{prefix}{}", js::num_str(n)))
}

// ───────────────────────────────────────────────────────────────────────────────────── margins

/// `builtIn()`: the built-in margins.
pub fn built_in() -> Value {
    json!({"l": BUILT_MARGIN, "r": BUILT_MARGIN, "t": BUILT_MARGIN, "b": BUILT_MARGIN})
}

/// What `readMargins` answers: false (not margins), null (the built-in ones) or the margins.
#[derive(Clone, Debug, PartialEq)]
pub enum Margins {
    NotMargins,
    Builtin,
    Own(Value),
}

/// `readMargins(m)`.
pub fn read_margins(m: Option<&Value>) -> Margins {
    let Some(m) = m.filter(|m| m.is_object()) else { return Margins::NotMargins };
    let ok = MARGIN_KEYS.iter().all(|k| m.get(*k).is_some_and(|x| x.is_number()) && num_in(m.get(*k), 0.0, 10000.0));
    if !ok {
        return Margins::NotMargins;
    }
    if MARGIN_KEYS.iter().all(|k| jv::as_num(m.get(*k)) == Some(BUILT_MARGIN)) {
        return Margins::Builtin;
    }
    Margins::Own(json!({"l": m["l"], "r": m["r"], "t": m["t"], "b": m["b"]}))
}

/// `marginsFit(m, W, H)`: do these margins leave at least half of a W × H sheet inside the border, each way?
pub fn margins_fit(m: &Value, w: f64, h: f64) -> bool {
    let g = |k: &str| jv::as_num(m.get(k)).unwrap_or(f64::NAN);
    w - g("l") - g("r") >= w / 2.0 - 1e-9 && h - g("t") - g("b") >= h / 2.0 - 1e-9
}

/// What `frameBox` answers.
#[derive(Clone, Debug, PartialEq)]
pub struct FrameBox {
    pub l: f64,
    pub r: f64,
    pub t: f64,
    pub b: f64,
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
    pub w: f64,
    pub h: f64,
    pub own: bool,
}

/// `frameBox(sheet, W, H)`: the border's frame on a W × H sheet.
pub fn frame_box(sheet: Option<&Value>, w: f64, h: f64) -> FrameBox {
    let own_m = sheet.and_then(|s| s.get("margins")).filter(|m| truthy(Some(m)) && margins_fit(m, w, h));
    let m = own_m.cloned().unwrap_or_else(built_in);
    let g = |k: &str| jv::as_num(m.get(k)).unwrap_or(f64::NAN);
    let (l, r, tt, b) = (g("l"), g("r"), g("t"), g("b"));
    FrameBox { l, r, t: tt, b, x0: l, y0: b, x1: w - r, y1: h - tt, w: w - l - r, h: h - tt - b, own: own_m.is_some() }
}

/// `usesMargins(d)` (MW.1253).
pub fn uses_margins(d: Option<&Value>) -> bool {
    d.is_some_and(|d| truthy(d.get("margins")) || jv::arr(d.get("sheets")).iter().any(|s| truthy(s.get("margins"))))
}

/// `sheetsOf(d)`: every sheet in order, sheet 1 first.
pub fn sheets_of(d: Option<&Value>) -> Vec<Value> {
    let g = |k: &str| d.and_then(|d| d.get(k));
    let mut out = Vec::new();
    let sheet = if truthy(g("sheet")) { g("sheet").cloned().unwrap_or(Value::Null) } else { json!("a3") };
    let mut s1 = json!({"id": "s1", "size": sheet, "portrait": truthy(g("portrait")), "scale": if truthy(g("scale")) { g("scale").cloned().unwrap_or(Value::Null) } else { Value::Null }, "name": ""});
    if truthy(g("margins")) {
        jv::set(&mut s1, "margins", g("margins").cloned().unwrap_or(Value::Null));
    }
    merge(&mut s1, &sheet_ends(d, "s1"));
    out.push(s1);
    for s in jv::arr(g("sheets")) {
        let size = if truthy(s.get("size")) {
            s["size"].clone()
        } else if truthy(g("sheet")) {
            g("sheet").cloned().unwrap_or(Value::Null)
        } else {
            json!("a3")
        };
        let mut o = json!({"id": s.get("id").cloned().unwrap_or(Value::Null), "size": size, "portrait": truthy(s.get("portrait")),
            "scale": if truthy(s.get("scale")) { s["scale"].clone() } else { Value::Null }, "name": if truthy(s.get("name")) { s["name"].clone() } else { json!("") }});
        if truthy(s.get("margins")) {
            jv::set(&mut o, "margins", s["margins"].clone());
        }
        merge(&mut o, &sheet_ends(d, jv::s(s, "id")));
        out.push(o);
    }
    out
}

fn merge(into: &mut Value, from: &Value) {
    if let Some(m) = from.as_object() {
        for (k, v) in m {
            jv::set(into, k, v.clone());
        }
    }
}

// ───────────────────────────────────────────────────────────────────────────────────── layout

/// `layoutOf(d, id)`: the layout entry of a view (empty when none).
pub fn layout_of(d: Option<&Value>, id: &str) -> Value {
    match d.and_then(|d| d.get("layout")).and_then(|l| l.get(id)) {
        Some(l) if l.is_object() => l.clone(),
        _ => json!({}),
    }
}

/// `setLayout(d, id, patch)`: a patch of null / false removes the key (and `sheet: 's1'`); nothing left removes the entry.
pub fn set_layout(d: &mut Value, id: &str, patch: &[(&str, Value)]) {
    let mut next = layout_of(Some(d), id);
    for (k, v) in patch {
        jv::set(&mut next, k, v.clone());
    }
    let drop: Vec<String> = next
        .as_object()
        .map(|m| {
            m.iter()
                .filter(|(k, v)| v.is_null() || **v == Value::Bool(false) || (k.as_str() == "sheet" && v.as_str() == Some("s1")))
                .map(|(k, _)| k.clone())
                .collect()
        })
        .unwrap_or_default();
    for k in &drop {
        jv::del(&mut next, k);
    }
    let mut all = d.get("layout").filter(|l| l.is_object()).cloned().unwrap_or_else(|| json!({}));
    if obj_len(Some(&next)) > 0 {
        jv::set(&mut all, id, next);
    } else {
        jv::del(&mut all, id);
    }
    if obj_len(Some(&all)) > 0 {
        jv::set(d, "layout", all);
    } else {
        jv::del(d, "layout");
    }
}

/// `viewSheet(d, id)`: the sheet a view is on.
pub fn view_sheet(d: &Value, id: &str) -> Result<String, String> {
    view_sheet_depth(d, id, 0)
}
fn view_sheet_depth(d: &Value, id: &str, depth: usize) -> Result<String, String> {
    if depth > 5000 {
        return Err("Maximum call stack size exceeded".to_string());
    }
    let v = added_view(Some(d), id);
    if let Some(v) = v {
        if jv::is_str(v.get("cross"), "revolved") {
            return view_sheet_depth(d, &js::str_of(v.get("of")), depth + 1);
        }
    }
    let l = layout_of(Some(d), id);
    let s = l.get("sheet");
    if let Some(sh) = s.and_then(Value::as_str).filter(|x| !x.is_empty()) {
        if jv::arr(d.get("sheets")).iter().any(|x| jv::is_str(x.get("id"), sh)) {
            return Ok(sh.to_string());
        }
    }
    Ok("s1".to_string())
}

/// `viewIds(d)`: the views this drawing asks for (built-ins that are there and not hidden, then the added ones).
pub fn view_ids(d: Option<&Value>) -> Vec<String> {
    let mut ids: Vec<&str> = vec!["front", "top", "right", "iso"];
    if truthy(d.and_then(|d| d.get("section"))) {
        ids.push("section");
    }
    if truthy(d.and_then(|d| d.get("detail"))) {
        ids.push("detail");
    }
    let mut out: Vec<String> = ids.into_iter().filter(|id| !truthy(layout_of(d, id).get("hidden"))).map(String::from).collect();
    out.extend(jv::arr(d.and_then(|d| d.get("views"))).iter().map(|v| js::str_of(v.get("id"))));
    out
}

/// `descendants(d, id)`: the view and every view made from it, directly or through another.
pub fn descendants(d: &Value, id: &str) -> Vec<String> {
    let mut out = vec![id.to_string()];
    let mut i = 0;
    while i < out.len() {
        let mut keys = vec!["detail".to_string()];
        keys.extend(jv::arr(d.get("views")).iter().map(|v| js::str_of(v.get("id"))));
        for k in keys {
            if parent_of(Some(d), &k).as_deref() == Some(out[i].as_str()) && !out.contains(&k) {
                out.push(k);
            }
        }
        i += 1;
    }
    out
}

/// `defaultAlign(d, id)`: what a view lines up with when the person has not said otherwise.
pub fn default_align(d: Option<&Value>, id: &str) -> Option<Value> {
    if id == "top" || id == "right" {
        return Some(json!({"to": "front", "axis": "fold"}));
    }
    let v = added_view(d, id);
    if let Some(v) = v {
        if truthy(v.get("cross")) {
            return None;
        }
        let ty = jv::as_str(v.get("type")).unwrap_or("");
        if (ty == "aux" && !truthy(v.get("face"))) || ty == "proj" || (ty == "section" && truthy(v.get("line"))) {
            return Some(json!({"to": v.get("of").cloned().unwrap_or(Value::Null), "axis": "fold"}));
        }
    }
    None
}

/// `alignOf(d, id)`: the alignment in force.
pub fn align_of(d: Option<&Value>, id: &str) -> Option<Value> {
    let l = layout_of(d, id);
    if truthy(l.get("align")) {
        return l.get("align").cloned();
    }
    if truthy(l.get("free")) { None } else { default_align(d, id) }
}

// ───────────────────────────────────────────────────────────────────────────────────── views

fn drop_from(d: &mut Value, key: &str, keep: &dyn Fn(&Value) -> bool) {
    if !truthy(d.get(key)) {
        return;
    }
    let kept: Vec<Value> = jv::arr(d.get(key)).iter().filter(|x| keep(x)).cloned().collect();
    if kept.is_empty() {
        jv::del(d, key);
    } else {
        jv::set(d, key, Value::Array(kept));
    }
}

/// `addView(d, def, sheetId)`: add a view (def without id) to a sheet → its id. Sections, details and auxiliary views get a letter.
pub fn add_view(d: &mut Value, def: &Value, sheet_id: &str) -> Result<String, String> {
    if jv::arr(d.get("views")).len() >= MAX_VIEWS {
        return Err(t("draw.err.too_many_views", &[("n", MAX_VIEWS.into())]));
    }
    let id = new_id(d, "v")?;
    let mut v = json!({"id": id});
    merge(&mut v, def);
    let ty = jv::as_str(v.get("type")).unwrap_or("").to_string();
    if ["section", "detail", "aux"].contains(&ty.as_str()) && !truthy(v.get("letter")) {
        let l = next_letter(d);
        jv::set(&mut v, "letter", json!(l));
    }
    let mut views = jv::arr(d.get("views")).to_vec();
    views.push(v.clone());
    jv::set(d, "views", Value::Array(views));
    let vid = js::str_of(v.get("id"));
    if sheet_id != "s1" {
        set_layout(d, &vid, &[("sheet", json!(sheet_id))]);
    }
    let from = if truthy(v.get("of")) {
        v.get("of").cloned()
    } else if ty == "section" {
        v.get("look").cloned()
    } else {
        None
    };
    let from = from.filter(|f| truthy(Some(f)));
    inherit_hidden(d, &vid, from.as_ref().map(|f| js::str_of(Some(f))).as_deref());
    Ok(vid)
}

/// `cleanHidden(raw)`: the list of body keys a view leaves out, as typed or read.
pub fn clean_hidden(raw: Option<&Value>) -> Vec<Value> {
    let Some(a) = raw.and_then(Value::as_array) else { return Vec::new() };
    let mut out: Vec<Value> = Vec::new();
    for x in a {
        if x.as_str().is_some_and(|s| !s.is_empty() && js::len16(s) <= 400) && !out.contains(x) {
            out.push(x.clone());
        }
    }
    out.truncate(MAX_BODY_KEYS);
    out
}

/// `setHideBodies(d, id, list)` (MW.1580).
pub fn set_hide_bodies(d: &mut Value, id: &str, list: Option<&Value>) {
    let all = clean_hidden(list);
    set_layout(d, id, &[("hideBodies", if all.is_empty() { Value::Null } else { Value::Array(all) })]);
}

/// `inheritHidden(d, id, from)`: a view made from another starts with a copy of what that one leaves out.
pub fn inherit_hidden(d: &mut Value, id: &str, from: Option<&str>) {
    let Some(from) = from.filter(|f| !f.is_empty()) else { return };
    let own = own_hidden(Some(d), from).to_vec();
    if !own.is_empty() {
        set_hide_bodies(d, id, Some(&Value::Array(own)));
    }
}

/// `usesHiddenBodies(d)` (MW.1580).
pub fn uses_hidden_bodies(d: Option<&Value>) -> bool {
    d.and_then(|d| d.get("layout")).and_then(Value::as_object).is_some_and(|l| l.values().any(|e| !jv::arr(e.get("hideBodies")).is_empty()))
}

/// `removeView(d, id)`: a view away, with the views made from it, their breaks, notes and placements → the ids gone.
pub fn remove_view(d: &mut Value, id: &str) -> Vec<String> {
    let gone = descendants(d, id);
    let is_gone = |v: Option<&Value>| v.and_then(Value::as_str).is_some_and(|s| gone.iter().any(|g| g == s));
    for k in &gone {
        if k == "section" {
            jv::set(d, "section", Value::Null);
        } else if k == "detail" {
            jv::set(d, "detail", Value::Null);
        }
        drop_from(d, "breaks", &|b| !jv::is_str(b.get("of"), k));
        drop_from(d, "breakouts", &|b| !jv::is_str(b.get("of"), k));
        if ["front", "top", "right", "iso"].contains(&k.as_str()) {
            set_layout(d, k, &[("hidden", json!(true)), ("at", Value::Null), ("align", Value::Null)]);
            continue;
        }
        if d.get("layout").is_some_and(|l| l.is_object()) {
            if let Some(l) = d.get_mut("layout") {
                jv::del(l, k);
            }
            if obj_len(d.get("layout")) == 0 {
                jv::del(d, "layout");
            }
        }
    }
    drop_from(d, "views", &|v| !is_gone(v.get("id")));
    let notes: Vec<Value> = jv::arr(d.get("notes")).iter().filter(|n| !is_gone(n.get("view"))).cloned().collect();
    jv::set(d, "notes", Value::Array(notes));
    drop_from(d, "dims", &|q| !is_gone(q.get("view")));
    drop_from(d, "marks", &|q| !is_gone(q.get("view")));
    drop_from(d, "ordinates", &|q| !is_gone(q.get("view")));
    drop_from(d, "items", &|q| !truthy(q.get("view")) || !is_gone(q.get("view")));
    if d.get("holeTable").is_some_and(|h| truthy(Some(h)) && is_gone(h.get("view"))) {
        jv::del(d, "holeTable");
    }
    let entries: Vec<(String, Value)> =
        d.get("layout").and_then(Value::as_object).map(|m| m.iter().map(|(k, v)| (k.clone(), v.clone())).collect()).unwrap_or_default();
    for (k, l) in entries {
        if truthy(l.get("align")) && is_gone(l["align"].get("to")) {
            set_layout(d, &k, &[("align", Value::Null)]);
        }
    }
    gone
}

/// `showView(d, id)`: bring a hidden built-in main view back.
pub fn show_view(d: &mut Value, id: &str) {
    set_layout(d, id, &[("hidden", Value::Null)]);
}

/// `moveToSheet(d, id, sheetId)`.
pub fn move_to_sheet(d: &mut Value, id: &str, sheet_id: &str) {
    set_layout(d, id, &[("sheet", json!(sheet_id)), ("at", Value::Null), ("align", Value::Null)]);
}

/// `canShade(d, id)` (MW.1051): a view that may be shown shaded.
pub fn can_shade(d: Option<&Value>, id: &str) -> bool {
    match added_view(d, id) {
        Some(v) => jv::is_str(v.get("type"), "standard") || jv::is_str(v.get("type"), "proj"),
        None => ["front", "top", "right", "iso"].contains(&id),
    }
}

/// `shadeOf(d, id)`: 'lines', 'only' or none.
pub fn shade_of(d: Option<&Value>, id: &str) -> Option<&'static str> {
    let m = d.and_then(|d| d.get("layout")).and_then(|l| l.get(id)).and_then(|l| l.get("shade")).and_then(Value::as_str)?;
    let mode = SHADE_MODES.iter().find(|x| **x == m)?;
    if can_shade(d, id) { Some(mode) } else { None }
}

/// `usesShadedViews(d)` (MW.1051).
pub fn uses_shaded_views(d: Option<&Value>) -> bool {
    d.filter(|d| truthy(Some(d)))
        .is_some_and(|dd| dd.get("layout").and_then(Value::as_object).is_some_and(|l| l.keys().any(|id| shade_of(Some(dd), id).is_some())))
}

// ───────────────────────────────────────────────────────────────────────────────────── names

/// `cleanViewName(text)` → (name, cut, lines): line breaks become spaces, other control characters go, cut at VIEW_NAME_MAX.
pub fn clean_view_name(text: Option<&Value>) -> (String, bool, bool) {
    let raw = js::str_of(text);
    let is_nl = |c: char| matches!(c, '\r' | '\n' | '\u{85}' | '\u{2028}' | '\u{2029}');
    let lines = js::trim(&raw).chars().any(is_nl);
    let mut spaced = String::new();
    let mut in_run = false;
    for c in raw.chars() {
        if c == '\t' || is_nl(c) {
            if !in_run {
                spaced.push(' ');
            }
            in_run = true;
        } else {
            in_run = false;
            spaced.push(c);
        }
    }
    let stripped: String = spaced.chars().filter(|&c| !(c <= '\u{1f}' || ('\u{7f}'..='\u{9f}').contains(&c))).collect();
    let all: Vec<char> = js::trim(&stripped).chars().collect();
    let name: String = all.iter().take(VIEW_NAME_MAX).collect();
    (js::trim(&name).to_string(), all.len() > VIEW_NAME_MAX, lines)
}

/// `viewNameOf(d, id)`: a view's name of the person's own ('' = the automatic name).
pub fn view_name_of(d: Option<&Value>, id: &str) -> String {
    match d {
        Some(d) => {
            let n = layout_of(Some(d), id).get("name").cloned();
            if truthy(n.as_ref()) { js::str_of(n.as_ref()) } else { String::new() }
        }
        None => String::new(),
    }
}

/// `setViewName(d, id, text)`.
pub fn set_view_name(d: &mut Value, id: &str, text: Option<&Value>) {
    let n = clean_view_name(text).0;
    set_layout(d, id, &[("name", if n.is_empty() { Value::Null } else { json!(n) })]);
}

/// `usesViewNames(d)`.
pub fn uses_view_names(d: Option<&Value>) -> bool {
    d.and_then(|d| d.get("layout")).and_then(Value::as_object).is_some_and(|l| l.values().any(|e| truthy(e.get("name"))))
}

// ───────────────────────────────────────────────────────────────────────────────────── sheets

/// `addSheet(d, props)` → the new sheet's id.
pub fn add_sheet(d: &mut Value, props: &Value) -> Result<String, String> {
    if jv::arr(d.get("sheets")).len() + 1 >= MAX_SHEETS {
        return Err(t("draw.err.too_many_sheets", &[("n", MAX_SHEETS.into())]));
    }
    let id = new_id(d, "s")?;
    let mut s = json!({"id": id});
    merge(&mut s, props);
    let mut all = jv::arr(d.get("sheets")).to_vec();
    all.push(s.clone());
    jv::set(d, "sheets", Value::Array(all));
    Ok(js::str_of(s.get("id")))
}

/// `setSheet(d, id, patch)`: a null, false or empty value takes a setting away.
pub fn set_sheet(d: &mut Value, id: &str, patch: &Value) {
    fn set(o: &mut Value, k: &str, v: &Value) {
        if v.is_null() || *v == Value::Bool(false) || v.as_str() == Some("") {
            jv::del(o, k);
        } else {
            jv::set(o, k, v.clone());
        }
    }
    let Some(entries) = patch.as_object() else { return };
    if id == "s1" {
        for (k, v) in entries {
            let key = if k == "size" {
                "sheet".to_string()
            } else {
                S1_KEYS.iter().find(|(a, _)| a == k).map_or(k.clone(), |(_, b)| (*b).to_string())
            };
            if k == "size" && v.as_str() == Some("a3") {
                set(d, &key, &Value::Null);
            } else {
                set(d, &key, v);
            }
        }
        return;
    }
    if let Some(sh) = d.get_mut("sheets").and_then(Value::as_array_mut).and_then(|a| a.iter_mut().find(|x| jv::is_str(x.get("id"), id))) {
        for (k, v) in entries {
            set(sh, k, v);
        }
    }
}

/// `removeSheet(d, id)`: the views on it go back to sheet 1 → how many views moved.
pub fn remove_sheet(d: &mut Value, id: &str) -> Result<usize, String> {
    if id == "s1" {
        return Ok(0);
    }
    let mut moved = 0;
    for k in view_ids(Some(d)) {
        if view_sheet(d, &k)? == id {
            moved += 1;
        }
    }
    let entries: Vec<(String, Value)> =
        d.get("layout").and_then(Value::as_object).map(|m| m.iter().map(|(k, v)| (k.clone(), v.clone())).collect()).unwrap_or_default();
    for (k, l) in entries {
        if jv::is_str(l.get("sheet"), id) {
            set_layout(d, &k, &[("sheet", Value::Null), ("at", Value::Null)]);
        }
    }
    if let Some(items) = d.get_mut("items").and_then(Value::as_array_mut) {
        for q in items {
            if jv::is_str(q.get("sheet"), id) {
                jv::set(q, "sheet", json!("s1"));
            }
        }
    }
    if d.get("partsList").is_some_and(|p| jv::is_str(p.get("sheet"), id)) {
        if let Some(p) = d.get_mut("partsList") {
            jv::del(p, "sheet");
            jv::del(p, "at");
        }
    }
    drop_from(d, "sheets", &|s| !jv::is_str(s.get("id"), id));
    Ok(moved)
}

// ───────────────────────────────────────────────────────────────────────────────────── windows (drawing-shapes2d.js, the parts this needs)

type P2 = [f64; 2];

fn p2s(v: Option<&Value>) -> Vec<P2> {
    jv::arr(v).iter().map(|p| [jv::as_num(p.get(0)).unwrap_or(f64::NAN), jv::as_num(p.get(1)).unwrap_or(f64::NAN)]).collect()
}
fn cross2(a: P2, b: P2) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}
fn sub2(a: P2, b: P2) -> P2 {
    [a[0] - b[0], a[1] - b[1]]
}
fn dot2(a: P2, b: P2) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

/// `smoothClosed(pts)`: a closed centripetal Catmull-Rom curve through the points, as a polygon.
fn smooth_closed(pts: &[P2]) -> Vec<P2> {
    let n = pts.len();
    let steps = 12usize;
    let mut out = Vec::new();
    let lerp = |a: P2, b: P2, ta: f64, tb: f64, t: f64| -> P2 {
        let k = (t - ta) / (tb - ta);
        [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k]
    };
    for i in 0..n {
        let p = [pts[(i + n - 1) % n], pts[i], pts[(i + 1) % n], pts[(i + 2) % n]];
        let mut tt = [0.0; 4];
        for k in 1..4 {
            tt[k] = tt[k - 1] + js::max(1e-9, js::hypot2(p[k][0] - p[k - 1][0], p[k][1] - p[k - 1][1]).sqrt());
        }
        for s in 0..steps {
            let t = tt[1] + (tt[2] - tt[1]) * s as f64 / steps as f64;
            let a: Vec<P2> = (0..3).map(|k| lerp(p[k], p[k + 1], tt[k], tt[k + 1], t)).collect();
            let b = [lerp(a[0], a[1], tt[0], tt[2], t), lerp(a[1], a[2], tt[1], tt[3], t)];
            out.push(if s > 0 { lerp(b[0], b[1], tt[1], tt[2], t) } else { p[1] });
        }
    }
    out
}

fn poly_area(poly: &[P2]) -> f64 {
    let n = poly.len();
    poly.iter().enumerate().fold(0.0, |s, (i, p)| s + cross2(*p, poly[(i + 1) % n])) / 2.0
}

/// `outlinePoly(b)`: the window of a broken-out section as a counter-clockwise polygon (None for the round one).
pub fn outline_poly(b: &Value) -> Result<Option<Vec<P2>>, String> {
    if !truthy(b.get("shape")) || jv::is_str(b.get("shape"), "circle") {
        return Ok(None);
    }
    let pts = p2s(b.get("pts"));
    if jv::is_str(b.get("shape"), "rect") {
        let (Some(a), Some(c)) = (pts.first(), pts.get(1)) else { return Err("Invalid destructuring assignment target".to_string()) };
        let (u0, u1, v0, v1) = (js::min(a[0], c[0]), js::max(a[0], c[0]), js::min(a[1], c[1]), js::max(a[1], c[1]));
        return Ok(Some(vec![[u0, v0], [u1, v0], [u1, v1], [u0, v1]]));
    }
    let mut poly = if truthy(b.get("smooth")) { smooth_closed(&pts) } else { pts };
    if poly_area(&poly) < 0.0 {
        poly.reverse();
    }
    Ok(Some(poly))
}

fn on_seg(a: P2, b: P2, p: P2) -> bool {
    cross2(sub2(b, a), sub2(p, a)).abs() <= 1e-9 * js::max(1.0, js::hypot2(b[0] - a[0], b[1] - a[1]))
        && dot2(sub2(p, a), sub2(p, b)) <= 1e-9
}
fn meet(a: P2, b: P2, c: P2, d: P2) -> bool {
    let s = |p: P2, q: P2, r: P2| js::sign(cross2(sub2(q, p), sub2(r, p)));
    let (s1, s2, s3, s4) = (s(a, b, c), s(a, b, d), s(c, d, a), s(c, d, b));
    if s1 * s2 < 0.0 && s3 * s4 < 0.0 {
        return true;
    }
    on_seg(a, b, c) || on_seg(a, b, d) || on_seg(c, d, a) || on_seg(c, d, b)
}

/// `selfCrossing(poly)`: a closed polygon crosses or touches itself, or encloses nothing.
pub fn self_crossing(poly: &[P2]) -> bool {
    let n = poly.len();
    if n < 3 || !(poly_area(poly).abs() > 1e-6) {
        return true;
    }
    for i in 0..n {
        for j in i + 2..n {
            if i == 0 && j == n - 1 {
                continue;
            }
            if meet(poly[i], poly[(i + 1) % n], poly[j], poly[(j + 1) % n]) {
                return true;
            }
        }
    }
    false
}

/// `windowRound(b)`: a window's middle and the radius round it.
pub fn window_round(b: &Value) -> Result<(P2, f64, P2), String> {
    let Some(poly) = outline_poly(b)? else { return Err("Cannot read properties of null (reading 'map')".to_string()) };
    let fold = |f: fn(f64, f64) -> f64, k: usize| poly.iter().map(|p| p[k]).fold(if poly.is_empty() { f64::NAN } else { poly[0][k] }, f);
    let (u0, u1, v0, v1) = (fold(js::min, 0), fold(js::max, 0), fold(js::min, 1), fold(js::max, 1));
    let (u0, u1, v0, v1) =
        if poly.is_empty() { (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY) } else { (u0, u1, v0, v1) };
    let r3 = |x: f64| js::round(x * 1000.0) / 1000.0;
    Ok(([r3((u0 + u1) / 2.0), r3((v0 + v1) / 2.0)], r3(js::hypot2(u1 - u0, v1 - v0) / 2.0), [r3(u1 - u0), r3(v1 - v0)]))
}

/// `setWindow(q)` (MW.193): refuse a window that crosses itself or opens nothing, and keep `at` and `r` round it.
pub fn set_window(q: &mut Value) -> Result<(), String> {
    if jv::is_str(q.get("shape"), "rect") {
        let pts = p2s(q.get("pts"));
        let (Some(a), Some(c)) = (pts.first(), pts.get(1)) else { return Err("Invalid destructuring assignment target".to_string()) };
        if !((a[0] - c[0]).abs() > 1e-3 && (a[1] - c[1]).abs() > 1e-3) {
            return Err(t("draw.err.window_empty", &[]));
        }
    } else {
        let Some(poly) = outline_poly(q)? else { return Err("Cannot read properties of null (reading 'length')".to_string()) };
        if self_crossing(&poly) {
            return Err(t("draw.err.outline_crosses", &[]));
        }
    }
    let (at, r, _) = window_round(q)?;
    jv::set(q, "at", json!([jv::num(at[0]), jv::num(at[1])]));
    jv::set(q, "r", jv::num(r));
    Ok(())
}

fn copy_pts(v: Option<&Value>) -> Value {
    Value::Array(jv::arr(v).iter().map(|p| Value::Array(jv::arr(Some(p)).to_vec())).collect())
}

/// `reshapeDetail(def, { shape, pts, at, r })` (MW.661): the region of a detail view. The window is checked before the view is touched.
pub fn reshape_detail(def: &mut Value, spec: &Value) -> Result<(), String> {
    if jv::is_str(spec.get("shape"), "rect") || jv::is_str(spec.get("shape"), "outline") {
        let mut q = json!({"shape": spec["shape"].clone(), "pts": copy_pts(spec.get("pts"))});
        set_window(&mut q)?;
        merge(def, &q);
    } else {
        jv::del(def, "shape");
        jv::del(def, "pts");
        if truthy(spec.get("at")) {
            jv::set(def, "at", Value::Array(jv::arr(spec.get("at")).to_vec()));
        }
        if truthy(spec.get("r")) {
            jv::set(def, "r", spec["r"].clone());
        }
    }
    Ok(())
}

/// `readDetailRegion(src, out, need)` (MW.661): the region and border of a detail read from an untrusted file, onto `out`.
/// Err = the file is damaged (`need(false)`).
pub fn read_detail_region(src: &Value, out: &mut Value) -> Result<(), String> {
    let bad = || t("draw.err.file_bad", &[]);
    if src.get("shape").is_some() && !jv::is_str(src.get("shape"), "circle") {
        let rect = jv::is_str(src.get("shape"), "rect");
        let pts = src.get("pts").and_then(Value::as_array);
        let ok = (rect || jv::is_str(src.get("shape"), "outline"))
            && pts.is_some_and(|p| p.iter().all(pt) && if rect { p.len() == 2 } else { p.len() >= 3 && p.len() <= MAX_OUTLINE_POINTS });
        if !ok {
            return Err(bad());
        }
        reshape_detail(out, src).map_err(|_| bad())?;
    }
    if let Some(b) = src.get("border") {
        if b.as_str() != Some("shape") {
            if !(b.as_str() == Some("circle") || b.as_str() == Some("none")) {
                return Err(bad());
            }
            jv::set(out, "border", b.clone());
        }
    }
    Ok(())
}

/// `usesStepsFacesWindows(d)` (MW.193): a stepped section, a view on a face, or a window that is not round.
pub fn uses_steps_faces_windows(d: Option<&Value>) -> bool {
    let Some(d) = d else { return false };
    jv::arr(d.get("views")).iter().any(|v| {
        truthy(v.get("face"))
            || (jv::is_str(v.get("type"), "section") && v.get("line").and_then(Value::as_array).is_some_and(|l| l.len() >= 4))
    }) || jv::arr(d.get("breakouts")).iter().any(|b| truthy(b.get("shape")))
}

// ───────────────────────────────────────────────────────────────────────────────────── breaks

fn overlaps(list: &[Value], b: &Value) -> bool {
    let g = |v: &Value, k: &str| jv::as_num(v.get(k)).unwrap_or(f64::NAN);
    list.iter().any(|q| {
        jv::strict_eq(q.get("of"), b.get("of"))
            && jv::strict_eq(q.get("axis"), b.get("axis"))
            && g(b, "from") < g(q, "to") - 1e-9
            && g(b, "to") > g(q, "from") + 1e-9
    })
}

/// `addBreak(d, b)` → the new break's id.
pub fn add_break(d: &mut Value, b: &Value) -> Result<String, String> {
    let (f, to0) = (jv::as_num(b.get("from")).unwrap_or(f64::NAN), jv::as_num(b.get("to")).unwrap_or(f64::NAN));
    let (from, to) = (js::min(f, to0), js::max(f, to0));
    let mut next = json!({});
    if let Some(of) = b.get("of") {
        jv::set(&mut next, "of", of.clone());
    }
    if let Some(ax) = b.get("axis") {
        jv::set(&mut next, "axis", ax.clone());
    }
    jv::set(&mut next, "from", jv::num(from));
    jv::set(&mut next, "to", jv::num(to));
    if !(to - from > 1e-6) {
        return Err(t("draw.err.break_empty", &[]));
    }
    if overlaps(jv::arr(d.get("breaks")), &next) {
        return Err(t("draw.err.break_overlap", &[]));
    }
    if jv::arr(d.get("breaks")).len() >= MAX_BREAKS {
        return Err(t("draw.err.too_many_views", &[("n", MAX_BREAKS.into())]));
    }
    let id = new_id(d, "b")?;
    let mut q = json!({"id": id});
    merge(&mut q, &next);
    let mut all = jv::arr(d.get("breaks")).to_vec();
    all.push(q);
    jv::set(d, "breaks", Value::Array(all));
    Ok(id_of_last(d, "breaks"))
}

fn id_of_last(d: &Value, key: &str) -> String {
    jv::arr(d.get(key)).last().map(|x| js::str_of(x.get("id"))).unwrap_or_default()
}

/// `removeBreak(d, id)`.
pub fn remove_break(d: &mut Value, id: &str) {
    drop_from(d, "breaks", &|b| !jv::is_str(b.get("id"), id));
}

/// `addBreakout(d, b)` → the new broken-out section's id. A window that is refused still used up its id (as in the JS).
pub fn add_breakout(d: &mut Value, b: &Value) -> Result<String, String> {
    if jv::arr(d.get("breakouts")).len() >= MAX_BREAKS {
        return Err(t("draw.err.too_many_views", &[("n", MAX_BREAKS.into())]));
    }
    let id = new_id(d, "k")?;
    let mut q = json!({"id": id});
    for k in ["of", "at", "r"] {
        if let Some(v) = b.get(k) {
            jv::set(&mut q, k, v.clone());
        }
    }
    if let Some(dp) = b.get("depth").filter(|x| !x.is_null()) {
        jv::set(&mut q, "depth", dp.clone());
    }
    if truthy(b.get("shape")) && !jv::is_str(b.get("shape"), "circle") {
        jv::set(&mut q, "shape", b["shape"].clone());
        jv::set(&mut q, "pts", copy_pts(b.get("pts")));
        if jv::is_str(b.get("shape"), "outline") && truthy(b.get("smooth")) {
            jv::set(&mut q, "smooth", json!(true));
        }
        set_window(&mut q)?;
    }
    let mut all = jv::arr(d.get("breakouts")).to_vec();
    all.push(q);
    jv::set(d, "breakouts", Value::Array(all));
    Ok(id_of_last(d, "breakouts"))
}

/// `removeBreakout(d, id)`.
pub fn remove_breakout(d: &mut Value, id: &str) {
    drop_from(d, "breakouts", &|b| !jv::is_str(b.get("id"), id));
}

/// `breaksFor(d, id)`: the breaks a view is drawn with: its own, and (so the views stay lined up) front's across breaks on the top
/// view and its up breaks on the right view, and the same the other way round, while those two are lined up with front.
pub fn breaks_for(d: Option<&Value>, id: &str) -> Result<Vec<Value>, String> {
    let all: Vec<Value> = jv::arr(d.and_then(|d| d.get("breaks"))).to_vec();
    let mut own: Vec<Value> = all.iter().filter(|b| jv::is_str(b.get("of"), id)).cloned().collect();
    let empty = json!({});
    let dd = d.unwrap_or(&empty);
    let lined = |k: &str| -> Result<bool, String> {
        let fold = align_of(d, k).is_some_and(|a| jv::is_str(a.get("axis"), "fold"));
        Ok(fold
            && view_sheet(dd, k)? == view_sheet(dd, "front")?
            && !truthy(layout_of(d, k).get("scale"))
            && !truthy(layout_of(d, "front").get("scale")))
    };
    let add = |own: &mut Vec<Value>, of: &str, axis: &str| {
        for b in &all {
            if jv::is_str(b.get("of"), of) && jv::is_str(b.get("axis"), axis) {
                let mut c = b.clone();
                jv::set(&mut c, "of", json!(id));
                if !overlaps(own, &c) {
                    own.push(c);
                }
            }
        }
    };
    if id == "top" && lined("top")? {
        add(&mut own, "front", "u");
    }
    if id == "right" && lined("right")? {
        add(&mut own, "front", "v");
    }
    if id == "front" {
        if lined("top")? {
            add(&mut own, "top", "u");
        }
        if lined("right")? {
            add(&mut own, "right", "v");
        }
    }
    own.sort_by(|a, b| {
        js::cmp16(jv::s(a, "axis"), jv::s(b, "axis")).then_with(|| {
            let (x, y) = (jv::as_num(a.get("from")).unwrap_or(f64::NAN), jv::as_num(b.get("from")).unwrap_or(f64::NAN));
            x.partial_cmp(&y).unwrap_or(std::cmp::Ordering::Equal)
        })
    });
    Ok(own)
}

// ───────────────────────────────────────────────────────────────────────────────────── copying a view

/// `copyView(d, id, sheetId)`: a second copy of a view on a sheet → the new view's id (its breaks and broken-out sections come along;
/// notes do not).
pub fn copy_view(d: &mut Value, id: &str, sheet_id: &str) -> Result<String, String> {
    let def: Value;
    if let Some(v) = added_view(Some(d), id) {
        let mut c = v.clone();
        jv::del(&mut c, "id");
        def = c;
    } else if ["front", "top", "right", "iso"].contains(&id) {
        def = json!({"type": "standard", "std": id});
    } else if id == "section" && truthy(d.get("section")) {
        let s = d["section"].clone();
        let mut o = json!({"type": "section"});
        if let Some(x) = s.get("of") {
            jv::set(&mut o, "look", x.clone());
        }
        jv::set(&mut o, "letter", json!("A"));
        if let Some(x) = s.get("at") {
            jv::set(&mut o, "at", x.clone());
        }
        def = o;
    } else if id == "detail" && truthy(d.get("detail")) {
        let s = d["detail"].clone();
        let mut o = json!({"type": "detail"});
        for (k, from) in [("of", "of"), ("at", "at"), ("r", "r"), ("scale", "scale")] {
            if let Some(x) = s.get(from) {
                jv::set(&mut o, k, if k == "at" { Value::Array(jv::arr(Some(x)).to_vec()) } else { x.clone() });
            }
        }
        jv::set(&mut o, "letter", json!("B"));
        if truthy(s.get("shape")) {
            jv::set(&mut o, "shape", s["shape"].clone());
            jv::set(&mut o, "pts", copy_pts(s.get("pts")));
        }
        if truthy(s.get("border")) {
            jv::set(&mut o, "border", s["border"].clone());
        }
        def = o;
    } else {
        return Err(t("draw.err.no_view", &[]));
    }
    let made = add_view(d, &def, sheet_id)?;
    let l = layout_of(Some(d), id);
    if truthy(l.get("scale")) {
        set_layout(d, &made, &[("scale", l["scale"].clone())]);
    }
    for k in ["tangent", "hiddenEdges", "lines", "name", "perBody", "saved"] {
        if truthy(l.get(k)) {
            set_layout(d, &made, &[(k, l[k].clone())]);
        }
    }
    if truthy(l.get("hideBodies")) {
        set_hide_bodies(d, &made, l.get("hideBodies"));
    }
    let breaks: Vec<Value> = jv::arr(d.get("breaks")).iter().filter(|q| jv::is_str(q.get("of"), id)).cloned().collect();
    for b in breaks {
        let mut nb = json!({"of": made});
        for k in ["axis", "from", "to"] {
            if let Some(x) = b.get(k) {
                jv::set(&mut nb, k, x.clone());
            }
        }
        add_break(d, &nb)?;
    }
    let outs: Vec<Value> = jv::arr(d.get("breakouts")).iter().filter(|q| jv::is_str(q.get("of"), id)).cloned().collect();
    for b in outs {
        let mut nb = b.clone();
        jv::set(&mut nb, "of", json!(made));
        add_breakout(d, &nb)?;
    }
    Ok(made)
}

// ───────────────────────────────────────────────────────────────────────────────────── per body, saved views

fn body_key(k: &str) -> bool {
    (1..=120).contains(&k.chars().count()) && k.chars().all(|c| c.is_ascii_alphanumeric() || "_:@#-".contains(c))
}

/// `asksPerBody(d)` (drawing-tangent.js MW.1272): some view has per-body choices.
pub fn asks_per_body(d: Option<&Value>) -> bool {
    d.and_then(|d| d.get("layout"))
        .and_then(Value::as_object)
        .is_some_and(|l| l.values().any(|e| truthy(e.get("perBody")) && obj_len(e.get("perBody")) > 0))
}

/// `setPerBody(d, id, body, patch)` (MW.1272): say how view `id` draws body `body` (null takes a say back).
pub fn set_per_body(d: &mut Value, id: &str, body: &str, patch: &[(&str, Value)]) {
    let mut all = layout_of(Some(d), id).get("perBody").filter(|p| truthy(Some(p))).cloned().unwrap_or_else(|| json!({}));
    let mut next = all.get(body).filter(|p| truthy(Some(p))).cloned().unwrap_or_else(|| json!({}));
    for (k, v) in patch {
        jv::set(&mut next, k, v.clone());
    }
    let drop: Vec<String> =
        next.as_object().map(|m| m.iter().filter(|(_, v)| !truthy(Some(v))).map(|(k, _)| k.clone()).collect()).unwrap_or_default();
    for k in drop {
        jv::del(&mut next, &k);
    }
    if obj_len(Some(&next)) > 0 {
        jv::set(&mut all, body, next);
    } else {
        jv::del(&mut all, body);
    }
    set_layout(d, id, &[("perBody", if obj_len(Some(&all)) > 0 { all } else { Value::Null })]);
}

/// `readPerBody(raw)` (MW.1272): the per-body choices of a file, or None.
pub fn read_per_body(raw: Option<&Value>) -> Option<Value> {
    let m = raw?.as_object()?;
    let mut out = Map::new();
    for (k, e) in m.iter().take(MAX_BODY_KEYS) {
        if !body_key(k) || !e.is_object() && !e.is_array() {
            continue;
        }
        let mut o = Map::new();
        if matches!(e.get("hiddenEdges").and_then(Value::as_str), Some("on" | "off")) {
            o.insert("hiddenEdges".into(), e["hiddenEdges"].clone());
        }
        if e.get("tangent").and_then(Value::as_str).is_some_and(|x| TANGENT_MODES.contains(&x)) {
            o.insert("tangent".into(), e["tangent"].clone());
        }
        if !o.is_empty() {
            out.insert(k.clone(), Value::Object(o));
        }
    }
    if out.is_empty() { None } else { Some(Value::Object(out)) }
}

/// `readSaved(raw)`: `layout[view].saved` of a file → { id, follow, gone?, hide: { bodies } } or None.
pub fn read_saved(raw: Option<&Value>) -> Option<Value> {
    let raw = raw.filter(|r| r.is_object() || r.is_array())?;
    let id = raw.get("id").and_then(Value::as_str).filter(|s| id_like(s, 'v', 8))?;
    let bodies: Vec<Value> = match raw.get("hide").and_then(|h| h.get("bodies")).and_then(Value::as_array) {
        Some(a) => a.iter().filter(|x| x.as_str().is_some_and(|s| !s.is_empty() && js::len16(s) <= 400)).take(50000).cloned().collect(),
        None => Vec::new(),
    };
    let gone = raw.get("gone") == Some(&Value::Bool(true));
    let mut o = json!({"id": id, "follow": raw.get("follow") == Some(&Value::Bool(true)) && !gone});
    if gone {
        jv::set(&mut o, "gone", json!(true));
    }
    jv::set(&mut o, "hide", json!({"bodies": bodies}));
    Some(o)
}

/// `geometryKey(d)`: what the geometry of the added views depends on (the views must be made again when this changes).
pub fn geometry_key(d: Option<&Value>) -> String {
    let get = |k: &str| d.and_then(|d| d.get(k)).filter(|v| truthy(Some(v))).cloned();
    let mut a: Vec<Value> = vec![
        get("section").unwrap_or(Value::Null),
        get("views").unwrap_or_else(|| json!([])),
        get("breakouts").unwrap_or_else(|| json!([])),
    ];
    if let Some(cut) = get("cut") {
        a.push(json!([
            true,
            truthy(cut.get("fasteners")),
            if truthy(cut.get("uncut")) { cut["uncut"].clone() } else { json!([]) },
            if truthy(cut.get("views")) { cut["views"].clone() } else { json!({}) }
        ]));
    }
    let layout = d.and_then(|d| d.get("layout")).and_then(Value::as_object);
    let rows: Vec<Value> = layout
        .map(|l| {
            l.iter()
                .filter(|(_, e)| truthy(e.get("saved")))
                .map(|(k, e)| {
                    json!([
                        k,
                        e["saved"]
                            .get("hide")
                            .and_then(|h| h.get("bodies"))
                            .filter(|b| truthy(Some(b)))
                            .cloned()
                            .unwrap_or_else(|| json!([]))
                    ])
                })
                .collect()
        })
        .unwrap_or_default();
    let own: Vec<Value> = layout
        .map(|l| l.iter().filter(|(_, e)| !jv::arr(e.get("hideBodies")).is_empty()).map(|(k, e)| json!([k, e["hideBodies"]])).collect())
        .unwrap_or_default();
    let per = asks_per_body(d);
    if per || !rows.is_empty() || !own.is_empty() {
        let mut row = vec![json!("by-body"), json!(per), Value::Array(rows)];
        if !own.is_empty() {
            row.push(Value::Array(own));
        }
        a.push(Value::Array(row));
    }
    jv::stringify(&Value::Array(a))
}

// ───────────────────────────────────────────────────────────────────────────────────── grid

/// `snapTo(v, step)`: the grid point nearest v (v itself when the grid is off).
pub fn snap_to(v: f64, step: f64) -> f64 {
    if step > 0.0 { js::round(js::round(v / step) * step * 1e6) / 1e6 } else { v }
}

/// `snapMove(p, dx, dy, step)`: a move changed so the point lands on the grid.
pub fn snap_move(p: [f64; 2], dx: f64, dy: f64, step: f64) -> [f64; 2] {
    if step > 0.0 { [snap_to(p[0] + dx, step) - p[0], snap_to(p[1] + dy, step) - p[1]] } else { [dx, dy] }
}

// ───────────────────────────────────────────────────────────────────────────────────── file version

/// `customDims(key)` (drawing-papers.js): [w, h] of a `custom:<w>x<h>` key, or None.
pub fn custom_dims(key: Option<&Value>) -> Option<[f64; 2]> {
    let k = key?.as_str()?.strip_prefix("custom:")?;
    let (a, b) = k.split_once('x')?;
    let side = |s: &str| -> Option<f64> {
        let (int, frac) = match s.split_once('.') {
            Some((i, f)) => (i, Some(f)),
            None => (s, None),
        };
        if !digits_ok(int, 3, 4) || frac.is_some_and(|f| !digits_ok(f, 1, 3)) {
            return None;
        }
        let v = js::str_num(s);
        if v.is_finite() && (150.0..=5000.0).contains(&v) { Some(v) } else { None }
    };
    Some([side(a)?, side(b)?])
}

/// `usesFlatDims(d)` (MW.1109): a dimension on the axis of a round face (an angle) or on a circle, arc or bend line of a flat pattern view.
pub fn uses_flat_dims(d: Option<&Value>) -> bool {
    let Some(d) = d.filter(|d| truthy(Some(d))) else { return false };
    jv::arr(d.get("dims")).iter().any(|m| {
        jv::arr(m.get("refs")).iter().any(|a| {
            matches!(a.get("k").and_then(Value::as_str), Some("fc" | "fb"))
                || (jv::is_str(a.get("k"), "axis") && jv::is_str(m.get("type"), "angle"))
        })
    })
}

/// `usesEdgeSymbol(d)` (MW.726): an edge symbol on the sheet.
pub fn uses_edge_symbol(d: Option<&Value>) -> bool {
    d.is_some_and(|d| jv::arr(d.get("notes")).iter().any(|n| jv::is_str(n.get("kind"), "edge")))
}

/// `usesSheetControls(d)` (MW.654, MW.724): a long or custom sheet, a text height, model line colors.
pub fn uses_sheet_controls(d: Option<&Value>) -> bool {
    let Some(d) = d.filter(|d| truthy(Some(d))) else { return false };
    if truthy(d.get("textHeight")) || truthy(d.get("labelHeight")) || truthy(d.get("lineColors")) {
        return true;
    }
    let mut keys: Vec<Option<&Value>> = vec![d.get("sheet")];
    keys.extend(jv::arr(d.get("sheets")).iter().map(|s| s.get("size")));
    if keys.iter().any(|k| k.and_then(Value::as_str).is_some_and(|s| LONG_KEYS.contains(&s)) || custom_dims(*k).is_some()) {
        return true;
    }
    jv::arr(d.get("dims")).iter().any(|m| truthy(m.get("th"))) || jv::arr(d.get("ordinates")).iter().any(|m| truthy(m.get("th")))
}

/// `usesViewSet(d)`: true when a drawing uses anything of this model (the file then says version 3).
pub fn uses_view_set(d: Option<&Value>) -> bool {
    let Some(d) = d.filter(|d| truthy(Some(d))) else { return false };
    let g = |k: &str| truthy(d.get(k));
    let len = |k: &str| !jv::arr(d.get(k)).is_empty();
    let notes = |f: &dyn Fn(&Value) -> bool| jv::arr(d.get("notes")).iter().any(f);
    uses_drawing_ends(Some(d))
        || uses_sheet_controls(Some(d))
        || uses_margins(Some(d))
        || uses_sheet_copy_grid(Some(d))
        || g("border")
        || g("cut")
        || g("colors")
        || notes(&|n| truthy(n.get("color")))
        || [
            "units",
            "tangent",
            "hiddenEdges",
            "status",
            "statusStamp",
            "projection",
            "standard",
            "dimText",
            "decimal",
            "zeros",
            "viewNames",
            "lineGroup",
            "font",
            "language",
            "portrait",
            "scale",
        ]
        .iter()
        .any(|k| g(k))
        || len("sheets")
        || len("views")
        || len("breaks")
        || len("breakouts")
        || obj_len(d.get("layout")) > 0 && truthy(d.get("layout"))
        || len("dims")
        || len("marks")
        || len("ordinates")
        || g("noOverall")
        || g("stamp")
        || notes(&|n| truthy(n.get("ref")))
        || len("favorites")
        || len("items")
        || g("partsList")
        || jv::arr(d.get("revisions")).iter().any(|r| truthy(r.get("rid")) || truthy(r.get("issued")))
        || notes(&|n| {
            matches!(n.get("kind").and_then(Value::as_str), Some("weld" | "edge"))
                || truthy(n.get("param"))
                || truthy(n.get("lay"))
                || truthy(n.get("allowance"))
        })
}
