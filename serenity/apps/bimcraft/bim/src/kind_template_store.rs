//! kind-template-store.js (MW.289), view templates for ceiling plans, elevations, sections and 3D views: what each kind carries and
//! how a followed template is laid over a view; what the project holds of them is read here too (the JavaScript 0.17.0
//! `app/kind-template-store.js`). The ops that change them are `kind-templates.js`.

use serde_json::{Map, Value as J, json};

use crate::api::R;
use crate::ctx_cloud_crop::{decode_crop, encode_crop, normalize_crop};
use crate::depth_cue::clean_cue;
use crate::design_options::clean_choice;
use crate::doc_view_looks::clean_spec;
use crate::draw::writer::W;
use crate::explode_trade::norm_spec;
use crate::hand_lines::norm_hand;
use crate::jsv::{get, jnum, jstr, num, sval, truthy};
use crate::looks3d::{clean_look as clean_look3d, clean_time};
use crate::phase_scene::clean_phase_view;
use crate::plan_turn::clean_turn_json;
use crate::services_row::{Services, decode_services, encode_services};
use crate::view_display::{clean_display, template_display};
use crate::views_model_pure::PLAN_DETAILS;
use crate::wapi::P;

pub const KIND_PSET: &str = "CadCraft_KindTemplates";
pub const REFS_PSET: &str = "CadCraft_ViewTemplateRefs";
pub const KINDS: [&str; 4] = ["rcp", "elevation", "section", "3d"];

/// `TEMPLATE_KEYS[kind]`: the view settings a template of each kind carries (None for a kind without a table).
pub fn template_keys(kind: &str) -> Option<&'static [&'static str]> {
    Some(match kind {
        "plan" => &["cut", "top", "bottom", "depth", "hidden", "scale", "detail", "stairs", "display", "turn", "phase", "hand"],
        "rcp" => &["cut", "top", "scale", "detail", "hidden", "display", "underlay", "turn", "hand", "look"],
        "elevation" => &["detail", "scale", "crop", "depthCue", "display", "designChoice", "phase", "hand", "look", "noSheetRef"],
        "section" => {
            &["detail", "scale", "crop", "cutPriority", "depthCue", "display", "designChoice", "phase", "hand", "look", "noSheetRef"]
        }
        "3d" => &["look", "phase", "explode", "designChoice", "crop"],
        _ => return None,
    })
}
/// `sets(template, key)`: does the template set this key for a follower? (A crop, line style or look it does not have stays the
/// view's own.)
pub fn sets(template: Option<&J>, key: &str) -> bool {
    let Some(t) = template.filter(|t| truthy(Some(t))) else { return false };
    let kind = get(t, "kind").and_then(J::as_str).unwrap_or("");
    if !template_keys(kind).is_some_and(|k| k.contains(&key)) {
        return false;
    }
    !(matches!(key, "crop" | "hand" | "look") && !truthy(get(t, "settings").and_then(|s| get(s, key))))
}

// ------------------------------------------------------------------------------------------------- the record, read from the project

fn fin_or(v: Option<&J>, d: f64) -> f64 {
    let n = num(v);
    if n.is_finite() { n } else { d }
}
fn scale_of(v: Option<&J>) -> f64 {
    fin_or(v, 0.0).clamp(0.0, 10000.0)
}
/// `box(c)`: four finite numbers, the far corner past the near one, or None.
fn box_of(c: Option<&J>) -> Option<J> {
    let a = c?.as_array()?;
    if a.len() != 4 || !a.iter().all(|v| num(Some(v)).is_finite()) {
        return None;
    }
    let n: Vec<f64> = a.iter().map(|v| num(Some(v))).collect();
    (n[2] > n[0] && n[3] > n[1]).then(|| J::Array(n.into_iter().map(jnum).collect()))
}
/// `cloudBox(c)`: a 3D view's crop box through its text form, or None.
fn cloud_box(c: Option<&J>) -> Option<J> {
    let c = c.filter(|v| truthy(Some(v)))?;
    let enc = encode_crop(&normalize_crop(Some(c)));
    decode_crop(&enc).map(|x| x.to_json())
}
fn is_ifc_class(v: &J) -> bool {
    let s = sval(Some(v));
    s.len() > 3 && s.starts_with("Ifc") && s[3..].chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// `cleanKey(kind, key, s)`: one setting of a template, checked (None = the key has no table entry).
fn clean_key(kind: &str, key: &str, s: &J) -> Option<J> {
    let g = |k: &str| get(s, k);
    Some(match key {
        "cut" => jnum(fin_or(g("cut"), 2300.0)),
        "top" => jnum(fin_or(g("top"), 0.0).max(0.0)),
        "scale" => jnum(scale_of(g("scale"))),
        "detail" => jstr(g("detail").and_then(J::as_str).filter(|d| PLAN_DETAILS.contains(d)).unwrap_or("coarse")),
        "hidden" => match g("hidden").and_then(J::as_array) {
            Some(a) => {
                let mut out: Vec<J> = Vec::new();
                for c in a.iter().filter(|c| is_ifc_class(c)) {
                    if !out.contains(c) {
                        out.push(c.clone());
                    }
                }
                J::Array(out)
            }
            None => json!([]),
        },
        "display" => template_display(Some(&clean_display(g("display")).json())).json(),
        "underlay" => {
            let u = if truthy(g("underlay")) { sval(g("underlay")) } else { String::new() };
            jstr(&crate::js::slice16(&u, 64))
        }
        "turn" => J::Object(clean_turn_json(g("turn"))),
        "crop" => (if kind == "3d" { cloud_box(g("crop")) } else { box_of(g("crop")) }).unwrap_or(J::Null),
        "cutPriority" => J::Bool(g("cutPriority") != Some(&J::Bool(false))),
        "noSheetRef" => J::Bool(g("noSheetRef") == Some(&J::Bool(true))),
        "depthCue" => clean_cue(g("depthCue")).map_or(J::Null, |c| c.json()),
        "designChoice" => clean_choice(g("designChoice")).unwrap_or_else(|| json!({})),
        "phase" => {
            let ph = g("phase");
            let view = clean_phase_view(ph.and_then(|p| get(p, "view")));
            json!({ "view": view, "pale": ph.and_then(|p| get(p, "pale")) == Some(&J::Bool(true)) && view != "all" })
        }
        "hand" => norm_hand(g("hand")).unwrap_or(J::Null),
        "look" => {
            if kind == "3d" {
                let l = g("look");
                let time = match l.and_then(|x| get(x, "time")) {
                    Some(t) if !t.is_null() => t.clone(),
                    _ => json!(12),
                };
                let mut m = Map::new();
                m.insert("look".into(), jstr(clean_look3d(l.and_then(|x| get(x, "look")))));
                m.insert("time".into(), jnum(clean_time(Some(&time))));
                if l.and_then(|x| get(x, "soft")) == Some(&J::Bool(true)) {
                    m.insert("soft".into(), J::Bool(true));
                }
                J::Object(m)
            } else {
                clean_spec(g("look")).unwrap_or(J::Null)
            }
        }
        "explode" => match g("explode") {
            Some(e) if truthy(Some(e)) && norm_spec(Some(e)).pct > 0.0 => norm_spec(Some(e)).json(),
            _ => J::Null,
        },
        _ => return None,
    })
}
/// `cleanSettings(kind, s)`: the settings a template of this kind carries (`{}` for an unknown kind), checked.
pub fn clean_settings(kind: &str, s: Option<&J>) -> J {
    let mut out = Map::new();
    let empty = json!({});
    let src = match s {
        Some(v) if v.is_object() || v.is_array() => v,
        _ => &empty,
    };
    if !KINDS.contains(&kind) {
        return J::Object(out);
    }
    for key in template_keys(kind).unwrap_or(&[]) {
        if let Some(v) = clean_key(kind, key, src) {
            out.insert((*key).to_string(), v);
        }
    }
    // MW.1704: a 3D template made while the Services view was on carries it
    if kind == "3d"
        && let Some(sv) = get(src, "services").filter(|v| truthy(Some(v)))
    {
        let spec = Services {
            storey: get(sv, "storey").filter(|v| truthy(Some(v))).map(|v| sval(Some(v))),
            hidden: get(sv, "hidden").and_then(J::as_array).map(|a| a.iter().map(|v| sval(Some(v))).collect()).unwrap_or_default(),
        };
        if let Some(d) = decode_services(&encode_services(Some(&spec))) {
            out.insert("services".into(), d.json());
        }
    }
    J::Object(out)
}

fn project_rows(w: &mut W, pset: &str) -> R<Vec<(String, P)>> {
    let Some(pj) = w.ids("IFCPROJECT").first().copied() else { return Ok(Vec::new()) };
    Ok(w.read_pset_rows(pj, pset)?.unwrap_or_default())
}
/// `readKindTemplates(w)`: `[{ name, kind, settings }]` sorted by name.
pub fn read_kind_templates(w: &mut W) -> R<Vec<J>> {
    let mut out: Vec<J> = Vec::new();
    for (name, v) in project_rows(w, KIND_PSET)? {
        let text = if v.truthy() { v.string() } else { "null".to_string() };
        let Ok(t) = serde_json::from_str::<J>(&text) else { continue };
        let Some(kind) = get(&t, "kind").and_then(J::as_str).filter(|k| KINDS.contains(k)) else { continue };
        out.push(json!({ "name": name, "kind": kind, "settings": clean_settings(kind, get(&t, "settings")) }));
    }
    out.sort_by(|a, b| crate::js::locale_cmp_plain(sval(get(a, "name")).as_str(), sval(get(b, "name")).as_str()));
    Ok(out)
}
/// `readTemplateRefs(w)`: view key → template name for ceiling plans, elevations and sections.
pub fn read_template_refs(w: &mut W) -> R<Vec<(String, String)>> {
    let mut out: Vec<(String, String)> = Vec::new();
    for (key, v) in project_rows(w, REFS_PSET)? {
        let ok = ["rcp:", "section:", "elevation:"]
            .iter()
            .any(|p| key.strip_prefix(p).is_some_and(|r| !r.is_empty() && !r.contains(['\n', '\r'])));
        if v.truthy() && ok {
            out.push((key, v.string()));
        }
    }
    Ok(out)
}
fn kind_fits(key: &str, kind: &str) -> bool {
    if key.split(':').next() == Some("rcp") { kind == "rcp" } else { kind == "elevation" || kind == "section" }
}
/// `followed(w, key)`: the template a view follows, or None: none, deleted, or of another kind.
pub fn followed(w: &mut W, key: &str) -> R<Option<J>> {
    let Some(name) = read_template_refs(w)?.into_iter().find(|(k, _)| k == key).map(|x| x.1) else { return Ok(None) };
    let Some(t) = read_kind_templates(w)?.into_iter().find(|x| sval(get(x, "name")) == name) else { return Ok(None) };
    Ok(kind_fits(key, &sval(get(&t, "kind"))).then_some(t))
}
/// `followedAll(w)`: every following ceiling plan, elevation and section → (key, template).
pub fn followed_all(w: &mut W) -> R<Vec<(String, J)>> {
    let refs = read_template_refs(w)?;
    if refs.is_empty() {
        return Ok(Vec::new());
    }
    let all = read_kind_templates(w)?;
    let mut out = Vec::new();
    for (key, name) in refs {
        if let Some(t) = all.iter().find(|t| sval(get(t, "name")) == name)
            && kind_fits(&key, &sval(get(t, "kind")))
        {
            out.push((key, t.clone()));
        }
    }
    Ok(out)
}
/// `overlayProjected(own, t)`: an elevation's or section's record with its template laid over it.
pub fn overlay_projected(own: &J, t: Option<&J>) -> J {
    let Some(t) = t.filter(|x| truthy(Some(x))) else { return own.clone() };
    let s = get(t, "settings").cloned().unwrap_or(J::Null);
    let mut out = own.as_object().cloned().unwrap_or_default();
    for key in ["detail", "scale", "cutPriority", "depthCue", "designChoice", "noSheetRef"] {
        if sets(Some(t), key) {
            out.insert(key.into(), get(&s, key).cloned().unwrap_or(J::Null));
        }
    }
    if sets(Some(t), "crop") {
        out.insert("crop".into(), get(&s, "crop").cloned().unwrap_or(J::Null));
    }
    if sets(Some(t), "display") {
        let by_el = get(own, "display").and_then(|d| get(d, "byElement")).filter(|v| truthy(Some(v))).cloned().unwrap_or_else(|| json!({}));
        let by_cat =
            get(&s, "display").and_then(|d| get(d, "byCategory")).filter(|v| truthy(Some(v))).cloned().unwrap_or_else(|| json!({}));
        out.insert("display".into(), json!({ "byElement": by_el, "byCategory": by_cat }));
    }
    if sets(Some(t), "phase") {
        out.insert("phase".into(), get(&s, "phase").and_then(|p| get(p, "view")).cloned().unwrap_or(J::Null));
        out.insert("pale".into(), get(&s, "phase").and_then(|p| get(p, "pale")).cloned().unwrap_or(J::Null));
    }
    J::Object(out)
}
/// `overlayView3d(view, templates)`: a saved 3D view with the template it follows laid over it.
pub fn overlay_view3d(view: &J, templates: &[J]) -> J {
    let tname = get(view, "template").filter(|v| truthy(Some(v))).map(|v| sval(Some(v)));
    let t = tname.and_then(|n| templates.iter().find(|x| sval(get(x, "name")) == n && sval(get(x, "kind")) == "3d"));
    let Some(t) = t else { return view.clone() };
    let s = get(t, "settings").cloned().unwrap_or(J::Null);
    let mut out = view.as_object().cloned().unwrap_or_default();
    let look = get(&s, "look").cloned().unwrap_or(J::Null);
    out.insert("look".into(), get(&look, "look").cloned().unwrap_or(J::Null));
    out.insert("time".into(), get(&look, "time").cloned().unwrap_or(J::Null));
    out.shift_remove("soft");
    if truthy(get(&look, "soft")) {
        out.insert("soft".into(), J::Bool(true));
    }
    for k in ["phase", "pale", "explode", "designChoice"] {
        out.shift_remove(k);
    }
    let ph = get(&s, "phase").cloned().unwrap_or(J::Null);
    if get(&ph, "view").and_then(J::as_str) != Some("all") {
        out.insert("phase".into(), get(&ph, "view").cloned().unwrap_or(J::Null));
        if truthy(get(&ph, "pale")) {
            out.insert("pale".into(), J::Bool(true));
        }
    }
    if truthy(get(&s, "explode")) {
        out.insert("explode".into(), get(&s, "explode").cloned().unwrap_or(J::Null));
    }
    if truthy(get(&s, "services")) {
        out.insert("services".into(), get(&s, "services").cloned().unwrap_or(J::Null));
    }
    if get(&s, "designChoice").and_then(J::as_object).is_some_and(|m| !m.is_empty()) {
        out.insert("designChoice".into(), get(&s, "designChoice").cloned().unwrap_or(J::Null));
    }
    if truthy(get(&s, "crop")) {
        out.insert("crop".into(), get(&s, "crop").cloned().unwrap_or(J::Null));
    }
    J::Object(out)
}
