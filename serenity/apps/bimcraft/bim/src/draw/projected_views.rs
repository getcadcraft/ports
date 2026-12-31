//! projected-views.js (0.17.0): the settings of a section view or an elevation view, kept as `CadCraft_ProjectedViews` on the project
//! (one JSON record per view key `section:<GlobalId>` | `elevation:<side>`). Reads (own settings, or with the template the view follows
//! laid over them) and the write `setProjectedIn` / `setProjectedView`.

use serde_json::{Map, Value as J, json};

use crate::api::{JsErr, R};
use crate::depth_cue::clean_cue;
use crate::design_options::clean_choice;
use crate::draw::resops::read_sections;
use crate::draw::wall_assemblies::{parse_record, read_record_pset, record_error};
use crate::draw::writer::{Journal, W, row};
use crate::jsv::{get, stringify, truthy};
use crate::kind_template_store::{followed, overlay_projected};
use crate::phase_scene::clean_phase_view;
use crate::view_display::{clean_display, is_empty_display};
use crate::views_model_pure::PLAN_DETAILS;
use crate::wapi::P;

pub const PROJECTED_PSET: &str = "CadCraft_ProjectedViews";

/// `PROJECTED_DEFAULTS`
pub fn defaults() -> J {
    json!({ "version": 1, "detail": "coarse", "scale": 0, "crop": null, "cutPriority": true })
}

/// `validKey`: `/^section:[0-3][0-9A-Za-z_$]{21}$|^elevation:(north|east|south|west)$/`
fn valid_key(k: &str) -> bool {
    if let Some(r) = k.strip_prefix("section:") {
        let c: Vec<char> = r.chars().collect();
        return c.len() == 22 && matches!(c[0], '0'..='3') && c.iter().skip(1).all(|x| x.is_ascii_alphanumeric() || *x == '_' || *x == '$');
    }
    matches!(k.strip_prefix("elevation:"), Some("north" | "east" | "south" | "west"))
}

/// `cleanOnly(only, overall)`: the elements a view is limited to and whether it shows their overall sizes; none = no field.
pub fn clean_only(only: Option<&J>, overall: Option<&J>) -> Map<String, J> {
    let list: Vec<J> = match only {
        Some(J::Array(a)) => a.iter().filter(|g| g.as_str().is_some_and(|s| !s.is_empty())).take(5000).cloned().collect(),
        _ => Vec::new(),
    };
    let mut m = Map::new();
    if !list.is_empty() {
        m.insert("only".into(), J::Array(list));
        if overall == Some(&J::Bool(true)) {
            m.insert("overall".into(), J::Bool(true));
        }
    }
    m
}

fn corrupt() -> JsErr {
    record_error("projected", "corrupt").into()
}

/// `validate(v)`: the record as used, or the corrupt error.
fn validate(v: &J) -> R<J> {
    let detail_ok = v.get("detail").and_then(J::as_str).is_some_and(|d| PLAN_DETAILS.contains(&d));
    let scale_ok =
        matches!(v.get("scale"), Some(J::Number(n)) if n.as_f64().is_some_and(|s| s.is_finite() && (0.0..=10000.0).contains(&s)));
    let crop_ok = match v.get("crop") {
        Some(J::Null) => true,
        Some(J::Array(c)) => {
            let n: Vec<f64> = c.iter().filter_map(|x| if let J::Number(n) = x { n.as_f64() } else { None }).collect();
            c.len() == 4 && n.len() == 4 && n[2] > n[0] && n[3] > n[1]
        }
        _ => false,
    };
    if !(detail_ok && scale_ok && crop_ok) {
        return Err(corrupt());
    }
    let mut out = Map::new();
    if let J::Object(o) = v {
        for (k, x) in o {
            if !matches!(k.as_str(), "display" | "designChoice" | "phase" | "pale" | "only" | "overall") {
                out.insert(k.clone(), x.clone());
            }
        }
    }
    let phase = clean_phase_view(v.get("phase"));
    let display = clean_display(v.get("display"));
    let choice = clean_choice(v.get("designChoice"));
    if phase != "all" {
        out.insert("phase".into(), json!(phase));
        if v.get("pale") == Some(&J::Bool(true)) {
            out.insert("pale".into(), J::Bool(true));
        }
    }
    if let Some(c) = choice {
        out.insert("designChoice".into(), c);
    }
    let dj = display.json();
    if !is_empty_display(Some(&dj)) {
        out.insert("display".into(), dj);
    }
    out.insert("cutPriority".into(), J::Bool(v.get("cutPriority") != Some(&J::Bool(false))));
    // `depthCue: undefined` is a key with no value (null once shown as JSON)
    out.insert("depthCue".into(), clean_cue(v.get("depthCue")).map_or(J::Null, |c| c.json()));
    out.insert("floodLine".into(), J::Bool(v.get("floodLine") != Some(&J::Bool(false))));
    for (k, x) in clean_only(v.get("only"), v.get("overall")) {
        out.insert(k, x);
    }
    Ok(J::Object(out))
}

fn records(w: &mut W<'_>) -> R<Option<std::collections::HashMap<String, P>>> {
    let Some(id) = w.ids("IFCPROJECT").first().copied() else { return Ok(None) };
    Ok(read_record_pset(w, id, PROJECTED_PSET, "projected")?)
}

/// `readOwnProjectedView(w, key)`: the view's own settings, the defaults for none, or the defaults with `issue` for a bad record.
pub fn read_own_projected_view(w: &mut W<'_>, key: &str) -> J {
    let r = (|| -> R<J> {
        if !valid_key(key) {
            return Err(corrupt());
        }
        let ps = records(w)?;
        match ps.as_ref().and_then(|p| p.get(key)) {
            Some(raw) => validate(&parse_record(raw, "projected", false)?),
            None => Ok(defaults()),
        }
    })();
    r.unwrap_or_else(|e| {
        let mut d = defaults();
        if let Some(o) = d.as_object_mut() {
            o.insert("issue".into(), J::String(e.0));
        }
        d
    })
}

/// `readProjectedView(w, key)`: the view's settings as used: its own, with the template it follows laid over them (MW.289).
pub fn read_projected_view(w: &mut W<'_>, key: &str) -> R<J> {
    let own = read_own_projected_view(w, key);
    if own.get("issue").is_some_and(|i| truthy(Some(i))) {
        return Ok(own);
    }
    match followed(w, key)? {
        Some(t) => validate(&overlay_projected(&own, Some(&t))),
        None => Ok(own),
    }
}

/// `setProjectedIn(w, key, changes)`: the same inside another change. Only the view's own record is changed, never its template's.
pub fn set_projected_in(w: &mut W<'_>, key: &str, changes: &J) -> R<J> {
    if !valid_key(key) {
        return Err(corrupt());
    }
    let ps = records(w)?;
    // refuse to rewrite any unknown or corrupt record in this scoped container
    for (k, raw) in ps.iter().flatten() {
        if !valid_key(k) {
            return Err(corrupt());
        }
        validate(&parse_record(raw, "projected", false)?)?;
    }
    if let Some(g) = key.strip_prefix("section:")
        && !read_sections(w)?.iter().any(|s| s.guid == g)
    {
        return Err(record_error("projected", "missing").into());
    }
    let mut merged = read_own_projected_view(w, key).as_object().cloned().unwrap_or_default();
    if let Some(c) = changes.as_object() {
        for (k, v) in c {
            merged.insert(k.clone(), v.clone());
        }
    }
    merged.insert("version".into(), json!(1));
    let next = validate(&J::Object(merged))?;
    if let Some(v) = changes.get("version")
        && v.as_f64() != Some(1.0)
    {
        return Err(record_error("projected", "unsupported").into());
    }
    let id = w.ids("IFCPROJECT").first().copied().ok_or_else(|| JsErr("TypeError: no project".into()))?;
    let mut rec = Map::new();
    rec.insert("version".into(), json!(1));
    for k in ["detail", "scale", "crop"] {
        rec.insert(k.into(), next.get(k).cloned().unwrap_or(J::Null));
    }
    if next.get("cutPriority") == Some(&J::Bool(false)) {
        rec.insert("cutPriority".into(), J::Bool(false));
    }
    if next.get("floodLine") == Some(&J::Bool(false)) {
        rec.insert("floodLine".into(), J::Bool(false));
    }
    for k in ["depthCue", "display", "designChoice"] {
        if let Some(v) = next.get(k).filter(|v| truthy(Some(v))) {
            rec.insert(k.into(), v.clone());
        }
    }
    if let Some(p) = next.get("phase").filter(|v| truthy(Some(v))) {
        rec.insert("phase".into(), p.clone());
        if next.get("pale").is_some_and(|v| truthy(Some(v))) {
            rec.insert("pale".into(), J::Bool(true));
        }
    }
    if next.get("noSheetRef") == Some(&J::Bool(true)) {
        rec.insert("noSheetRef".into(), J::Bool(true));
    }
    for (k, v) in clean_only(next.get("only"), next.get("overall")) {
        rec.insert(k, v);
    }
    w.upsert_pset(id, PROJECTED_PSET, &[row(key, "IFCTEXT", P::s(&stringify(&J::Object(rec))))])?;
    Ok(json!({ "id": id, "ids": [] }))
}

/// `setProjectedView(key, changes)`: one change (the journal comes back with the result).
pub fn set_projected_view(w: &mut W<'_>, key: &str, changes: &J) -> R<(J, Journal)> {
    w.run(|w| set_projected_in(w, key, changes))
}

/// `projectedBox(v)`: `{ x0, y0, x1, y1 }` of the crop, or None.
pub fn projected_box(v: &J) -> Option<[f64; 4]> {
    let c = v.get("crop")?.as_array()?;
    let n = |i: usize| c.get(i).and_then(J::as_f64);
    Some([n(0)?, n(1)?, n(2)?, n(3)?])
}
