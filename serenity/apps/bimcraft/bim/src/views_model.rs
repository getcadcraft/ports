//! views-model.js (BimCraft 0.17.0), the part that reads and writes the model: each plan's view range and what it shows
//! (`CadCraft_PlanView`, `CadCraft_CeilingPlan` on each level), view templates, sheets, callouts, note sets, calculation sets, viewport types,
//! saved sheet positions and the sheet order, and the project's true north. The functions on plain data are in `views_model_pure.rs`.
//!
//! Records are JSON values with the JavaScript's keys; every writer is an `op` (one undo step). `saveNoteSet` takes a number from 5000 up at
//! random for a private set (`Math.random`): the caller gives the source of random numbers.

#![allow(clippy::arithmetic_side_effects)]

use std::collections::HashMap;

use cc_io_ifc::model::Id;
use serde_json::{Map, Value as J, json};

use crate::api::{JsErr, R};
use crate::doc_sheet_notes::clean_sheet_notes;
use crate::draw::levels::{Level, read_levels};
use crate::draw::wall_ops::{Ctx, op};
use crate::draw::writer::{Row, W, key_err, round_d, round6};
use crate::js;
use crate::jsv::{get, jnum, jstr, num, sval, truthy};
use crate::kind_template_store::{KIND_PSET, followed_all};
use crate::plan_regions::{clean_regions, parse_regions, region_problem, serialize_regions};
use crate::plan_turn::{clean_turn_json, north_angle, north_of_angle};
use crate::sheet_order::{ORDER_ROW, clean_sheet_order_json, sheet_order};
use crate::sheet_own_notes::{MAX_CALC_SETS, MAX_SETS, clean_calc_set, clean_set};
use crate::stair_plan_graphics::{clean_stair_settings, stair_settings};
use crate::view_display::{parse_display, serialize_display, template_display};
use crate::view_filters::{read_view_filters, tpl_key};
use crate::view_store::{copy_filters_in, project_id, project_pset, set_filters_in, set_hand_in};
use crate::viewport_types::{MAX_TYPES, clean_type};
use crate::views_model_pure::{
    PLAN_DETAILS, RANGE_CUT, RANGE_DEPTH, RCP_CUT, callouts_inside, check_range, clean_plan_template, crop_of, parse_choice,
    parse_view_key, phase_of, placed_turn, sun_of, turn_rows, viewport_of,
};
use crate::wapi::P;

pub const PLANVIEW_PSET: &str = "CadCraft_PlanView";
pub const TEMPLATES_PSET: &str = "CadCraft_ViewTemplates";
pub const SHEETS_PSET: &str = "CadCraft_Sheets";
pub const CEILINGPLAN_PSET: &str = "CadCraft_CeilingPlan";
pub const CALLOUTS_PSET: &str = "CadCraft_CalloutViews";
pub const NOTESETS_PSET: &str = "CadCraft_NoteSets";
pub const CALCSETS_PSET: &str = "CadCraft_CalcSets";
pub const VPTYPES_PSET: &str = "CadCraft_ViewportTypes";
pub const POSITIONS_ROW: &str = "positions";
pub const SHEET_KINDS: [&str; 12] =
    ["plan", "rcp", "callout", "drafting", "elevation", "section", "schedule", "view3d", "unrolled", "site", "roofplan", "buildup"];

fn pset_of(kind: &str) -> &'static str {
    if kind == "rcp" { CEILINGPLAN_PSET } else { PLANVIEW_PSET }
}
/// `RANGE_DEFAULTS` / `RCP_DEFAULTS` (the keys `cut, top, bottom, depth, scale, detail`, and `stairs` for a plan).
pub fn range_defaults(kind: &str) -> J {
    if kind == "rcp" {
        json!({ "cut": RCP_CUT, "top": 0, "bottom": 0, "depth": 0, "scale": 0, "detail": "coarse" })
    } else {
        json!({ "cut": RANGE_CUT, "top": 0, "bottom": 0, "depth": RANGE_DEPTH, "scale": 0, "detail": "coarse", "stairs": stair_settings() })
    }
}

// ------------------------------------------------------------------------------------------------- small helpers
fn pnum(p: Option<&P>) -> f64 {
    p.map_or(f64::NAN, P::number)
}
fn fin_p(p: Option<&P>, d: f64) -> f64 {
    let n = pnum(p);
    if n.is_finite() { n } else { d }
}
fn ptext(p: Option<&P>) -> String {
    match p {
        Some(v) if v.truthy() => v.string(),
        _ => String::new(),
    }
}
fn list(s: &str) -> Vec<J> {
    s.split(',').map(str::trim).filter(|x| !x.is_empty()).map(jstr).collect()
}
fn json_obj(s: &str) -> Option<J> {
    let t = if s.is_empty() { "null" } else { s };
    serde_json::from_str::<J>(t).ok().filter(|v| v.is_object() || v.is_array())
}
fn scale_of_p(p: Option<&P>) -> f64 {
    js::max(0.0, js::min(10000.0, js::round(fin_p(p, 0.0))))
}
fn scale_of(x: Option<&J>) -> f64 {
    let n = num(x);
    let n = if n.is_finite() { n } else { 0.0 };
    js::max(0.0, js::min(10000.0, js::round(n)))
}
/// `cleanName(s)`: control characters and runs of blanks become one space, trimmed, 60 characters.
pub(crate) fn clean_name(s: &str) -> String {
    let t: String = s.chars().map(|c| if c < ' ' || c == '\u{7f}' { ' ' } else { c }).collect();
    let mut out = String::new();
    let mut gap = false;
    for c in t.chars() {
        if c.is_whitespace() || c == '\u{feff}' {
            gap = true;
        } else {
            if gap && !out.is_empty() {
                out.push(' ');
            }
            gap = false;
            out.push(c);
        }
    }
    js::slice16(&out, 60)
}
fn fin_j(x: Option<&J>, d: f64) -> f64 {
    let n = num(x);
    if n.is_finite() { n } else { d }
}
fn j_text(x: Option<&J>) -> String {
    match x {
        None | Some(J::Null) => String::new(),
        other => sval(other),
    }
}
fn project(w: &W) -> R<Id> {
    project_id(w)
}
fn done(w: &W) -> R<J> {
    Ok(json!({ "id": project(w)?, "ids": [] }))
}
fn none_done() -> J {
    json!({ "id": null, "ids": [] })
}
fn text_row(name: &str, text: &str) -> Row {
    (name.to_string(), "IFCTEXT".to_string(), P::s(text))
}
fn obj_rows(v: &J) -> Vec<(String, J)> {
    v.as_object().map(|m| m.iter().map(|(k, x)| (k.clone(), x.clone())).collect()).unwrap_or_default()
}
/// `JSON.stringify(v)`: a whole number is written without a fraction, as JavaScript does.
fn whole(v: &J) -> J {
    match v {
        J::Number(n) => match n.as_f64() {
            Some(f) if n.is_f64() => jnum(f),
            _ => v.clone(),
        },
        J::Array(a) => J::Array(a.iter().map(whole).collect()),
        J::Object(m) => J::Object(m.iter().map(|(k, x)| (k.clone(), whole(x))).collect()),
        other => other.clone(),
    }
}
fn stringify(v: &J) -> R<String> {
    Ok(crate::jsv::stringify(&whole(v)))
}
fn merged(a: &J, b: &J) -> J {
    let mut m = a.as_object().cloned().unwrap_or_default();
    if let Some(o) = b.as_object() {
        for (k, v) in o {
            m.insert(k.clone(), v.clone());
        }
    }
    J::Object(m)
}
fn sheets_obj(w: &mut W) -> R<J> {
    Ok(project_pset(w, SHEETS_PSET)?.unwrap_or_else(|| json!({})))
}
fn row_json(set: &J, key: &str) -> Option<J> {
    get(set, key).and_then(J::as_str).and_then(json_obj)
}

// ------------------------------------------------------------------------------------------------- plan views
/// `readStairSettings(ps)`: a view's stairs setting from its property set; a file from before has none and reads as the start value.
fn read_stair_settings(ps: &HashMap<String, P>) -> J {
    let flag = |p: Option<&P>, d: bool| -> bool {
        match p {
            None | Some(P::Null | P::Undef) => d,
            Some(P::Str(s)) if s.lossy().is_empty() => d,
            Some(P::Bool(b)) => *b,
            Some(v) => {
                let t = v.string().to_lowercase();
                matches!(t.as_str(), "t" | ".t." | ".t" | "t." | "true")
            }
        }
    };
    let pj = |p: Option<&P>| -> Option<J> {
        match p {
            None | Some(P::Undef) => None,
            Some(P::Null) => Some(J::Null),
            Some(P::Bool(b)) => Some(J::Bool(*b)),
            Some(P::Num(n)) => Some(jnum(*n)),
            Some(v) => Some(jstr(&v.string())),
        }
    };
    let mut m = Map::new();
    if let Some(v) = pj(ps.get("StairDetail")) {
        m.insert("detail".into(), v);
    }
    m.insert("text".into(), J::Bool(flag(ps.get("StairText"), false)));
    if let Some(v) = pj(ps.get("StairNumbers")) {
        m.insert("numbers".into(), v);
    }
    m.insert("breakLine".into(), J::Bool(flag(ps.get("StairBreak"), true)));
    m.insert("above".into(), J::Bool(flag(ps.get("StairAbove"), true)));
    clean_stair_settings(Some(&J::Object(m)))
}
fn stair_rows(st: Option<&J>) -> Vec<Row> {
    let c = clean_stair_settings(st);
    let s = |k: &str| P::s(c.get(k).and_then(J::as_str).unwrap_or(""));
    let b = |k: &str| P::Bool(c.get(k).and_then(J::as_bool).unwrap_or(false));
    vec![
        ("StairDetail".into(), "IFCLABEL".into(), s("detail")),
        ("StairText".into(), "IFCBOOLEAN".into(), b("text")),
        ("StairNumbers".into(), "IFCLABEL".into(), s("numbers")),
        ("StairBreak".into(), "IFCBOOLEAN".into(), b("breakLine")),
        ("StairAbove".into(), "IFCBOOLEAN".into(), b("above")),
    ]
}
fn turn_row_list(v: Option<&J>) -> Vec<Row> {
    turn_rows(v).into_iter().map(|(n, t, x)| (n, t, if let Some(s) = x.as_str() { P::s(s) } else { P::Num(num(Some(&x))) })).collect()
}

/// `readPlanViews(w, kind)`: level id → the view of that level (a level without the set has none), in the order of the levels.
pub fn read_plan_views(w: &mut W, kind: &str) -> R<Vec<(Id, J)>> {
    let mut out: Vec<(Id, J)> = Vec::new();
    let unit = w.unit_mm;
    let d = range_defaults(kind);
    let dn = |k: &str| num(get(&d, k));
    for l in read_levels(w)? {
        let Some(ps) = w.read_pset(l.id, pset_of(kind))? else { continue };
        let g = |k: &str| ps.get(k);
        let detail = ptext(g("Detail"));
        let crop4: Vec<J> = ["CropX0", "CropY0", "CropX1", "CropY1"].iter().map(|k| jnum(fin_p(g(k), 0.0) * unit)).collect();
        let mut v = Map::new();
        v.insert("level".into(), l.guid.as_deref().map_or(J::Null, jstr));
        v.insert("kind".into(), jstr(kind));
        v.insert("cut".into(), jnum(fin_p(g("Cut"), dn("cut") / unit) * unit));
        v.insert("top".into(), jnum(fin_p(g("Top"), 0.0) * unit));
        v.insert("bottom".into(), jnum(fin_p(g("Bottom"), 0.0) * unit));
        v.insert("depth".into(), jnum(fin_p(g("Depth"), dn("depth") / unit) * unit));
        v.insert("hiddenClasses".into(), J::Array(list(&ptext(g("HiddenClasses")))));
        v.insert("hiddenGuids".into(), J::Array(list(&ptext(g("HiddenElements")))));
        v.insert("template".into(), jstr(&ptext(g("Template"))));
        v.insert("detail".into(), jstr(if PLAN_DETAILS.contains(&detail.as_str()) { &detail } else { "coarse" }));
        v.insert("scale".into(), jnum(scale_of_p(g("Scale"))));
        v.insert("crop".into(), crop_of(Some(&J::Array(crop4))).map_or(J::Null, |c| json!(c)));
        v.insert("underlay".into(), jstr(&ptext(g("Underlay"))));
        v.insert("stairs".into(), read_stair_settings(&ps));
        let disp = ps.get("Display").filter(|p| p.truthy()).map(P::string);
        v.insert("display".into(), parse_display(disp.as_deref()).json());
        let dopt = ps.get("DesignOptions").filter(|p| p.truthy()).map(|p| jstr(&p.string()));
        v.insert("designChoice".into(), parse_choice(dopt.as_ref()));
        let turn = json!({ "turnBy": ptext(g("TurnBy")), "turnDeg": fin_p(g("Turn"), 0.0) });
        for (k, x) in clean_turn_json(Some(&turn)) {
            v.insert(k, x);
        }
        let regions = ps.get("Regions").filter(|p| !matches!(p, P::Null | P::Undef)).map(P::string);
        v.insert("regions".into(), J::Array(parse_regions(regions.as_deref())));
        if matches!(g("SheetRef"), Some(P::Str(s)) if s.lossy() == "off") {
            v.insert("noSheetRef".into(), J::Bool(true));
        }
        out.push((l.id, J::Object(v)));
    }
    if kind == "rcp" {
        // MW.289: a ceiling plan that follows a template is listed with it, whether or not it has settings of its own
        let by = followed_all(w)?;
        if !by.is_empty() {
            for l in read_levels(w)? {
                let key = format!("rcp:{}", l.guid.clone().unwrap_or_default());
                let Some((_, t)) = by.iter().find(|(k, _)| *k == key) else { continue };
                let base = match out.iter().position(|(i, _)| cc_io_ifc::model::id_key(*i) == cc_io_ifc::model::id_key(l.id)) {
                    Some(p) => out[p].1.clone(),
                    None => {
                        let mut m = range_defaults("rcp").as_object().cloned().unwrap_or_default();
                        let mut b = Map::new();
                        b.insert("level".into(), l.guid.as_deref().map_or(J::Null, jstr));
                        b.insert("kind".into(), jstr("rcp"));
                        b.append(&mut m);
                        b.insert("hiddenClasses".into(), json!([]));
                        b.insert("hiddenGuids".into(), json!([]));
                        b.insert("template".into(), jstr(""));
                        b.insert("crop".into(), J::Null);
                        b.insert("underlay".into(), jstr(""));
                        J::Object(b)
                    }
                };
                let mut with = base.as_object().cloned().unwrap_or_default();
                with.insert("follow".into(), t.clone());
                match out.iter().position(|(i, _)| cc_io_ifc::model::id_key(*i) == cc_io_ifc::model::id_key(l.id)) {
                    Some(p) => out[p].1 = J::Object(with),
                    None => out.push((l.id, J::Object(with))),
                }
            }
        }
    }
    Ok(out)
}
fn view_of(views: &[(Id, J)], id: Id) -> Option<J> {
    views.iter().find(|(i, _)| cc_io_ifc::model::id_key(*i) == cc_io_ifc::model::id_key(id)).map(|x| x.1.clone())
}

/// `readTrueNorth(w, placed)` → `(north, set)`: the project's true north (the direction in the file's axes) and whether it is a real answer.
pub fn read_true_north(w: &mut W, placed: bool) -> R<([f64; 2], bool)> {
    for id in w.ids("IFCGEOMETRICREPRESENTATIONCONTEXT") {
        let Some(l) = w.line(id)? else { continue };
        let Some(d) = l.a("TrueNorth").href() else { continue };
        let Some(dl) = w.line(d)? else { continue };
        let r: Vec<f64> = match dl.a("DirectionRatios") {
            crate::wapi::JV::L(v) => v.iter().map(|x| x.val().number()).collect(),
            _ => Vec::new(),
        };
        let len = if r.len() >= 2 { r[0].hypot(r[1]) } else { 0.0 };
        if len > 1e-9 {
            let north = [r[0] / len, r[1] / len];
            return Ok((north, placed || north_angle(Some(north)).abs() > 1e-7));
        }
    }
    Ok(([0.0, 1.0], false))
}
/// `setTrueNorth(deg)`: degrees counter-clockwise from the model's +Y; one undo step.
pub fn set_true_north(w: &mut W, ctx: &mut Ctx<'_>, deg: &J) -> R<J> {
    op(w, ctx, |w, _| {
        let d = num(Some(deg));
        if !d.is_finite() {
            return Err(key_err("model.err.vr.turn"));
        }
        let ctxs = w.ids("IFCGEOMETRICREPRESENTATIONCONTEXT");
        if ctxs.is_empty() {
            return Err(key_err("model.err.vr.turn"));
        }
        let n = north_of_angle(d);
        for id in ctxs {
            let dir = w.make("IFCDIRECTION", vec![crate::wapi::JV::L(vec![crate::wapi::JV::Num(n[0]), crate::wapi::JV::Num(n[1])])])?;
            let mut c = w.touch(id)?;
            c.set("TrueNorth", crate::wapi::JV::H(dir));
            w.write(&mut c)?;
        }
        Ok(json!({ "id": project(w)?, "ids": [] }))
    })
}

// ------------------------------------------------------------------------------------------------- templates
/// `readTemplates(w)`: the project's floor plan templates, sorted by name.
pub fn read_templates(w: &mut W) -> R<Vec<J>> {
    let ps = project_pset(w, TEMPLATES_PSET)?;
    let mut out: Vec<J> = Vec::new();
    for (name, v) in obj_rows(&ps.unwrap_or(J::Null)) {
        let Some(t) = v.as_str().and_then(json_obj) else { continue };
        out.push(clean_plan_template(&name, &t));
    }
    out.sort_by(|a, b| js::locale_cmp_plain(&sval(get(a, "name")), &sval(get(b, "name"))));
    Ok(out)
}
fn level_by_guid(levels: &[Level], guid: &str) -> Option<Level> {
    levels.iter().find(|l| l.guid.as_deref() == Some(guid)).cloned()
}
/// `writePlanView(w, levelGuid, c, kind)`: one level's view changed (inside an op) → `{ id, ids }`.
pub fn write_plan_view(w: &mut W, level_guid: &str, c: &J, kind: &str) -> R<J> {
    let levels = read_levels(w)?;
    let Some(l) = level_by_guid(&levels, level_guid) else { return Err(key_err("model.err.nolevel")) };
    let cur = match view_of(&read_plan_views(w, kind)?, l.id) {
        Some(v) => v,
        None => {
            let mut m = range_defaults(kind).as_object().cloned().unwrap_or_default();
            m.insert("hiddenClasses".into(), json!([]));
            m.insert("hiddenGuids".into(), json!([]));
            m.insert("template".into(), jstr(""));
            m.insert("crop".into(), J::Null);
            m.insert("underlay".into(), jstr(""));
            J::Object(m)
        }
    };
    let mut nv = merged(&cur, c);
    let has = |k: &str| c.as_object().is_some_and(|m| m.contains_key(k));
    if kind == "rcp" && truthy(get(c, "template")) {
        return Err(key_err("model.err.vr.template"));
    }
    if truthy(get(c, "template")) {
        let name = get(c, "template").cloned();
        if !read_templates(w)?.iter().any(|t| get(t, "name") == name.as_ref()) {
            return Err(key_err("model.err.vr.template"));
        }
    }
    if kind == "rcp" && !(num(get(&nv, "cut")) > 0.0) {
        return Err(key_err("model.err.vr.order"));
    }
    check_range(&nv, Some(l.height)).map_err(|k| key_err(&k))?;
    if let Some(regs) = get(c, "regions") {
        let bad = match regs.as_array() {
            None => true,
            Some(a) => a.len() != clean_regions(Some(regs)).len() || a.iter().any(|r| region_problem(r, l.height).is_some()),
        };
        if bad {
            return Err(key_err("model.err.pr.bad"));
        }
    }
    let detail = get(&nv, "detail").and_then(J::as_str).unwrap_or("").to_string();
    if !PLAN_DETAILS.contains(&detail.as_str()) {
        return Err(key_err("model.err.vr.detail"));
    }
    if let Some(st) = get(c, "stairs")
        && !(truthy(Some(st)) && (st.is_object() || st.is_array()))
    {
        return Err(key_err("model.err.vr.detail"));
    }
    let stairs = clean_stair_settings(Some(&merged(
        get(&cur, "stairs").unwrap_or(&J::Null),
        get(c, "stairs").filter(|s| truthy(Some(s))).unwrap_or(&J::Null),
    )));
    if let Some(m) = nv.as_object_mut() {
        m.insert("stairs".into(), stairs.clone());
    }
    if has("crop") && get(c, "crop").is_some_and(|x| !x.is_null()) && crop_of(get(c, "crop")).is_none() {
        return Err(key_err("model.err.vr.crop"));
    }
    if has("scale") {
        let n = num(get(c, "scale"));
        if !(n.is_finite() && (0.0..=10000.0).contains(&n)) {
            return Err(key_err("model.err.vr.scale"));
        }
    }
    let underlay = j_text(get(&nv, "underlay"));
    if !underlay.is_empty() && (underlay == level_guid || !levels.iter().any(|x| x.guid.as_deref() == Some(underlay.as_str()))) {
        return Err(key_err("model.err.vr.underlay"));
    }
    let crop = crop_of(get(&nv, "crop")).unwrap_or([0.0; 4]);
    let len = |x: f64| P::Num(round6(w.u(x)));
    let hidden_classes: Vec<String> = {
        let mut seen: Vec<String> = Vec::new();
        for x in get(&nv, "hiddenClasses").and_then(J::as_array).into_iter().flatten() {
            let s = sval(Some(x));
            if !seen.contains(&s) {
                seen.push(s);
            }
        }
        seen.into_iter()
            .filter(|x| x.strip_prefix("Ifc").is_some_and(|r| !r.is_empty() && r.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')))
            .collect()
    };
    let hidden_guids: Vec<String> = {
        let mut seen: Vec<String> = Vec::new();
        for x in get(&nv, "hiddenGuids").and_then(J::as_array).into_iter().flatten() {
            let s = sval(Some(x));
            if !seen.contains(&s) {
                seen.push(s);
            }
        }
        seen
    };
    let top = if truthy(get(&nv, "top")) { num(get(&nv, "top")) } else { 0.0 };
    let mut rows: Vec<Row> = vec![
        ("Cut".into(), "IFCLENGTHMEASURE".into(), len(num(get(&nv, "cut")))),
        ("Top".into(), "IFCLENGTHMEASURE".into(), len(top)),
        ("Bottom".into(), "IFCLENGTHMEASURE".into(), len(num(get(&nv, "bottom")))),
        ("Depth".into(), "IFCLENGTHMEASURE".into(), len(num(get(&nv, "depth")))),
        ("HiddenClasses".into(), "IFCTEXT".into(), P::s(&hidden_classes.join(","))),
        ("HiddenElements".into(), "IFCTEXT".into(), P::s(&hidden_guids.join(","))),
        ("Template".into(), "IFCLABEL".into(), P::s(&j_truthy_text(get(&nv, "template")))),
        ("Scale".into(), "IFCINTEGER".into(), P::Num(scale_of(get(&nv, "scale")))),
    ];
    for (k, i) in [("CropX0", 0), ("CropY0", 1), ("CropX1", 2), ("CropY1", 3)] {
        rows.push((k.into(), "IFCLENGTHMEASURE".into(), len(crop[i])));
    }
    rows.push(("Underlay".into(), "IFCLABEL".into(), P::s(&underlay)));
    rows.push(("Detail".into(), "IFCLABEL".into(), P::s(&detail)));
    rows.extend(stair_rows(Some(&stairs)));
    rows.push(("Display".into(), "IFCTEXT".into(), P::s(&serialize_display(get(&nv, "display")))));
    if truthy(get(&nv, "turnBy")) || truthy(get(&cur, "turnBy")) {
        rows.extend(turn_row_list(Some(&nv)));
    }
    let nonempty = |v: Option<&J>| v.and_then(J::as_object).is_some_and(|m| !m.is_empty());
    if nonempty(get(&nv, "designChoice")) || nonempty(get(&cur, "designChoice")) {
        let dc = get(&nv, "designChoice").cloned().unwrap_or_else(|| json!({}));
        let txt = stringify(&dc)?;
        rows.push(("DesignOptions".into(), "IFCTEXT".into(), P::s(&stringify(&parse_choice(Some(&jstr(&txt))))?)));
    }
    let len_of = |v: Option<&J>| v.and_then(J::as_array).map_or(0, Vec::len);
    if len_of(get(&nv, "regions")) > 0 || len_of(get(&cur, "regions")) > 0 {
        rows.push(("Regions".into(), "IFCTEXT".into(), P::s(&serialize_regions(get(&nv, "regions")))));
    }
    if truthy(get(&nv, "noSheetRef")) || truthy(get(&cur, "noSheetRef")) {
        rows.push(("SheetRef".into(), "IFCLABEL".into(), P::s(if truthy(get(&nv, "noSheetRef")) { "off" } else { "" })));
    }
    w.upsert_pset(l.id, pset_of(kind), &rows)?;
    Ok(json!({ "id": l.id, "ids": [] }))
}
fn j_truthy_text(x: Option<&J>) -> String {
    if truthy(x) { sval(x) } else { String::new() }
}
/// `setPlanView(levelGuid, change, kind)`: one level's view range and what it shows; one undo step.
pub fn set_plan_view(w: &mut W, ctx: &mut Ctx<'_>, level_guid: &str, change: &J, kind: &str) -> R<J> {
    op(w, ctx, |w, _| write_plan_view(w, level_guid, change, kind))
}
/// `copyPlanRegions(regions, levelGuids)`: copies of plan regions added to the floor plans of other levels, in one undo step.
pub fn copy_plan_regions(w: &mut W, ctx: &mut Ctx<'_>, regions: &J, level_guids: &[String]) -> R<J> {
    let add = clean_regions(Some(regions));
    op(w, ctx, |w, _| {
        let mut done: Option<J> = None;
        for guid in level_guids {
            let levels = read_levels(w)?;
            let Some(l) = level_by_guid(&levels, guid) else { return Err(key_err("model.err.nolevel")) };
            let have: Vec<J> = view_of(&read_plan_views(w, "plan")?, l.id)
                .and_then(|v| get(&v, "regions").and_then(J::as_array).cloned())
                .unwrap_or_default();
            let mut n = 1;
            let mut all = have.clone();
            for r in &add {
                while have.iter().chain(all.iter()).any(|x| get(x, "id").and_then(J::as_str) == Some(format!("r{n}").as_str())) {
                    n += 1;
                }
                let mut m = r.as_object().cloned().unwrap_or_default();
                m.insert("id".into(), jstr(&format!("r{n}")));
                n += 1;
                all.push(J::Object(m));
            }
            // the JavaScript checks against the regions the level had before this copy, then numbers each new one
            done = Some(write_plan_view(w, guid, &json!({ "regions": all }), "plan")?);
        }
        done.ok_or_else(|| key_err("model.err.nolevel"))
    })
}
/// `saveTemplate(t, oldName)`: a floor plan template made or changed; one undo step.
pub fn save_template(w: &mut W, ctx: &mut Ctx<'_>, t: &J, old_name: Option<&str>) -> R<J> {
    let name = clean_name(&j_text(get(t, "name")));
    op(w, ctx, |w, _| {
        if let Some(d) = get(t, "detail")
            && !d.is_null()
            && !d.as_str().is_some_and(|s| PLAN_DETAILS.contains(&s))
        {
            return Err(key_err("model.err.vr.detail"));
        }
        if name.is_empty() {
            return Err(key_err("model.err.vr.name"));
        }
        let all = read_templates(w)?;
        if all.iter().any(|x| sval(get(x, "name")) == name && Some(name.as_str()) != old_name) {
            return Err(key_err("model.err.vr.name"));
        }
        let kinds = project_pset(w, KIND_PSET)?;
        if kinds.as_ref().and_then(|k| get(k, &name)).is_some_and(|v| truthy(Some(v))) {
            return Err(key_err("model.err.vr.name"));
        }
        let (cut, top, bottom, depth) =
            (fin_j(get(t, "cut"), 1200.0), fin_j(get(t, "top"), 0.0), fin_j(get(t, "bottom"), 0.0), fin_j(get(t, "depth"), 50.0));
        check_range(&json!({ "cut": cut, "top": top, "bottom": bottom, "depth": depth }), None).map_err(|k| key_err(&k))?;
        let pj = project(w)?;
        let mut rec = Map::new();
        rec.insert("cut".into(), jnum(cut));
        rec.insert("top".into(), jnum(top));
        rec.insert("bottom".into(), jnum(bottom));
        rec.insert("depth".into(), jnum(depth));
        let hidden: Vec<J> = get(t, "hidden")
            .and_then(J::as_array)
            .map(|a| a.iter().filter(|c| is_ifc_word(&sval(Some(c)))).cloned().collect())
            .unwrap_or_default();
        rec.insert("hidden".into(), J::Array(hidden));
        rec.insert("scale".into(), jnum(scale_of(get(t, "scale"))));
        rec.insert("detail".into(), jstr(&if truthy(get(t, "detail")) { sval(get(t, "detail")) } else { "coarse".to_string() }));
        rec.insert("stairs".into(), clean_stair_settings(get(t, "stairs")));
        let tdisp = template_display(get(t, "display")).json();
        if !serialize_display(Some(&tdisp)).is_empty() {
            rec.insert("display".into(), tdisp);
        }
        let turn = clean_turn_json(Some(t));
        if truthy(turn.get("turnBy")) {
            for (k, v) in turn {
                rec.insert(k, v);
            }
        }
        for (k, v) in phase_of(Some(t)) {
            rec.insert(k, v);
        }
        if let Some(h) = crate::hand_lines::norm_hand(get(t, "hand")) {
            rec.insert("hand".into(), h);
        }
        if get(t, "noSheetRef") == Some(&J::Bool(true)) {
            rec.insert("noSheetRef".into(), J::Bool(true));
        }
        let mut rows: Vec<Row> = vec![text_row(&name, &stringify(&J::Object(rec))?)];
        if let Some(old) = old_name
            && old != name
        {
            rows.push(text_row(old, ""));
            for (lid, v) in read_plan_views(w, "plan")? {
                if sval(get(&v, "template")) == old {
                    w.upsert_pset(lid, PLANVIEW_PSET, &[("Template".into(), "IFCLABEL".into(), P::s(&name))])?;
                }
            }
            let fps = project_pset(w, crate::view_filters::FILTERS_PSET)?;
            let fl = read_view_filters(fps.as_ref()).into_iter().find(|(k, _)| *k == tpl_key(&jstr(old))).map(|x| x.1);
            if let Some(f) = fl {
                set_filters_in(w, &tpl_key(&jstr(&name)), Some(&J::Array(f)))?;
                set_filters_in(w, &tpl_key(&jstr(old)), None)?;
            }
        }
        w.upsert_pset(pj, TEMPLATES_PSET, &rows)?;
        Ok(json!({ "id": pj, "ids": [] }))
    })
}
fn is_ifc_word(s: &str) -> bool {
    s.strip_prefix("Ifc").is_some_and(|r| !r.is_empty() && r.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
}
/// `deleteTemplate(name)`: the views that used it keep its settings as their own; one undo step.
pub fn delete_template(w: &mut W, ctx: &mut Ctx<'_>, name: &str) -> R<J> {
    op(w, ctx, |w, _| {
        let Some(t) = read_templates(w)?.into_iter().find(|x| sval(get(x, "name")) == name) else {
            return Err(key_err("model.err.vr.template"));
        };
        for (lid, v) in read_plan_views(w, "plan")? {
            if sval(get(&v, "template")) != name {
                continue;
            }
            let tn = |k: &str| num(get(&t, k));
            let len = |x: f64| P::Num(round6(w.u(x)));
            let hidden: Vec<String> =
                get(&t, "hidden").and_then(J::as_array).map(|a| a.iter().map(|x| sval(Some(x))).collect()).unwrap_or_default();
            let by = serde_json::json!({ "byElement": get(&v, "display").and_then(|d| get(d, "byElement")), "byCategory": get(&t, "display").and_then(|d| get(d, "byCategory")) });
            let mut rows: Vec<Row> = vec![
                ("Cut".into(), "IFCLENGTHMEASURE".into(), len(tn("cut"))),
                ("Top".into(), "IFCLENGTHMEASURE".into(), len(tn("top"))),
                ("Bottom".into(), "IFCLENGTHMEASURE".into(), len(tn("bottom"))),
                ("Depth".into(), "IFCLENGTHMEASURE".into(), len(tn("depth"))),
                ("HiddenClasses".into(), "IFCTEXT".into(), P::s(&hidden.join(","))),
                ("Scale".into(), "IFCINTEGER".into(), P::Num(if truthy(get(&t, "scale")) { tn("scale") } else { 0.0 })),
                ("Template".into(), "IFCLABEL".into(), P::s("")),
                (
                    "Detail".into(),
                    "IFCLABEL".into(),
                    P::s(&if truthy(get(&t, "detail")) { sval(get(&t, "detail")) } else { "coarse".into() }),
                ),
            ];
            rows.extend(stair_rows(get(&t, "stairs")));
            rows.extend(turn_row_list(Some(&t)));
            rows.push(("Display".into(), "IFCTEXT".into(), P::s(&serialize_display(Some(&by)))));
            if truthy(get(&t, "noSheetRef")) || truthy(get(&v, "noSheetRef")) {
                rows.push(("SheetRef".into(), "IFCLABEL".into(), P::s(if truthy(get(&t, "noSheetRef")) { "off" } else { "" })));
            }
            w.upsert_pset(lid, PLANVIEW_PSET, &rows)?;
            if let Some(h) = get(&t, "hand").filter(|h| truthy(Some(h))) {
                let key = format!("plan:{}", w.guid_of(lid)?.unwrap_or_default());
                set_hand_in(w, &key, Some(h))?;
            }
            let fps = project_pset(w, crate::view_filters::FILTERS_PSET)?;
            if read_view_filters(fps.as_ref()).iter().any(|(k, _)| *k == tpl_key(&jstr(name))) {
                let key = format!("plan:{}", w.guid_of(lid)?.unwrap_or_default());
                copy_filters_in(w, &tpl_key(&jstr(name)), &key)?;
            }
        }
        set_filters_in(w, &tpl_key(&jstr(name)), None)?;
        let pj = project(w)?;
        w.upsert_pset(pj, TEMPLATES_PSET, &[text_row(name, "")])?;
        Ok(none_done())
    })
}

// ------------------------------------------------------------------------------------------------- note sets, calculation sets
fn id_digits(id: &str, prefix: &str, max: usize) -> bool {
    id.strip_prefix(prefix).is_some_and(|d| !d.is_empty() && d.len() <= max && d.bytes().all(|b| b.is_ascii_digit()))
}
fn sets_sorted(mut out: Vec<J>, cap: usize) -> Vec<J> {
    out.sort_by(|a, b| {
        js::locale_cmp(&sval(get(a, "name")), &sval(get(b, "name"))).then_with(|| js::locale_cmp(&sval(get(a, "id")), &sval(get(b, "id"))))
    });
    out.truncate(cap);
    out
}
/// `readNoteSets(w)`: the project's note sets (one IfcText per set "notes-<n>").
pub fn read_note_sets(w: &mut W) -> R<Vec<J>> {
    let ps = project_pset(w, NOTESETS_PSET)?;
    let mut out = Vec::new();
    for (id, v) in obj_rows(&ps.unwrap_or(J::Null)) {
        if let Some(s) = v.as_str().and_then(json_obj)
            && id_digits(&id, "notes-", 4)
        {
            out.push(clean_set(Some(&merged(&s, &json!({ "id": id })))));
        }
    }
    Ok(sets_sorted(out, MAX_SETS))
}
/// `writeNoteSet(w, raw)`: the write of `saveNoteSet`, for an op that does more → the set's id. `random` stands in for `Math.random`.
pub fn write_note_set(w: &mut W, raw: &J, random: &mut dyn FnMut() -> f64) -> R<String> {
    let s = clean_set(Some(raw));
    let mut fixed = j_text(get(&s, "id"));
    if sval(get(&s, "name")).is_empty() {
        return Err(key_err("model.err.ns.name"));
    }
    let have = read_note_sets(w)?;
    let was = have.iter().find(|x| sval(get(x, "id")) == fixed).cloned();
    if was.is_none() {
        if have.len() >= MAX_SETS {
            return Err(key_err("model.err.ns.many"));
        }
        if fixed.is_empty() {
            let mut n = 1;
            while have.iter().any(|x| sval(get(x, "id")) == format!("notes-{n}")) {
                n += 1;
            }
            fixed = format!("notes-{n}");
        }
    }
    let pj = project(w)?;
    let party: J = if get(raw, "privateTo").is_none() {
        was.as_ref().and_then(|x| get(x, "privateTo")).cloned().unwrap_or(J::Null)
    } else {
        get(&s, "privateTo").cloned().unwrap_or(J::Null)
    };
    let old = fixed.clone();
    let num_of = |f: &str| js::str_num(f.get(6..).unwrap_or(""));
    if truthy(Some(&party)) && num_of(&fixed) < 5000.0 {
        loop {
            fixed = format!("notes-{}", js::num_str(5000.0 + (random() * 5000.0).floor()));
            if !have.iter().any(|x| sval(get(x, "id")) == fixed) {
                break;
            }
        }
    }
    let mut rec = Map::new();
    rec.insert("name".into(), get(&s, "name").cloned().unwrap_or(J::Null));
    rec.insert("text".into(), get(&s, "text").cloned().unwrap_or(J::Null));
    if truthy(Some(&party)) {
        rec.insert("privateTo".into(), party);
    }
    w.upsert_pset(pj, NOTESETS_PSET, &[text_row(&fixed, &stringify(&J::Object(rec))?)])?;
    if was.is_some() && old != fixed {
        // the sheets that show it follow, and the old entry goes empty
        let sheets = sheets_obj(w)?;
        let mut rows: Vec<Row> = Vec::new();
        for (sid, v) in obj_rows(&sheets) {
            let Some(mut sh) = v.as_str().and_then(json_obj) else { continue };
            let shows = get(&sh, "ownNotes")
                .and_then(J::as_array)
                .is_some_and(|a| a.iter().any(|p| get(p, "set").and_then(J::as_str) == Some(old.as_str())));
            if !shows {
                continue;
            }
            let moved: Vec<J> = get(&sh, "ownNotes")
                .and_then(J::as_array)
                .map(|a| {
                    a.iter()
                        .map(|p| {
                            if get(p, "set").and_then(J::as_str) == Some(old.as_str()) {
                                merged(p, &json!({ "set": fixed }))
                            } else {
                                p.clone()
                            }
                        })
                        .collect()
                })
                .unwrap_or_default();
            if let Some(m) = sh.as_object_mut() {
                m.insert("ownNotes".into(), J::Array(moved));
            }
            rows.push(text_row(&sid, &stringify(&sh)?));
        }
        if !rows.is_empty() {
            w.upsert_pset(pj, SHEETS_PSET, &rows)?;
        }
        w.upsert_pset(pj, NOTESETS_PSET, &[text_row(&old, "")])?;
    }
    Ok(fixed)
}
/// `saveNoteSet(set)`: a note set made or changed → `{ id, ids, noteSet }`.
pub fn save_note_set(w: &mut W, ctx: &mut Ctx<'_>, set: &J, random: &mut dyn FnMut() -> f64) -> R<J> {
    let s = clean_set(Some(set));
    op(w, ctx, |w, _| {
        let mut raw = s.clone();
        if let (Some(m), Some(p)) = (raw.as_object_mut(), get(set, "privateTo")) {
            m.insert("privateTo".into(), p.clone());
        } else if let Some(m) = raw.as_object_mut() {
            m.remove("privateTo");
        }
        let id = write_note_set(w, &raw, random)?;
        Ok(json!({ "id": project(w)?, "ids": [], "noteSet": id }))
    })
}
/// `readCalcSets(w)`: the project's calculation sets ("calc-<n>").
pub fn read_calc_sets(w: &mut W) -> R<Vec<J>> {
    let ps = project_pset(w, CALCSETS_PSET)?;
    let mut out = Vec::new();
    for (id, v) in obj_rows(&ps.unwrap_or(J::Null)) {
        if let Some(s) = v.as_str().and_then(json_obj)
            && id_digits(&id, "calc-", 4)
        {
            out.push(clean_calc_set(Some(&merged(&s, &json!({ "id": id })))));
        }
    }
    Ok(sets_sorted(out, MAX_CALC_SETS))
}
/// `saveCalcSet(set)`: a calculation set made or changed → `{ id, ids, calcSet }`.
pub fn save_calc_set(w: &mut W, ctx: &mut Ctx<'_>, set: &J) -> R<J> {
    let s = clean_calc_set(Some(set));
    let mut fixed = j_text(get(&s, "id"));
    op(w, ctx, |w, _| {
        if sval(get(&s, "name")).is_empty() {
            return Err(key_err("model.err.cs.name"));
        }
        let have = read_calc_sets(w)?;
        if !have.iter().any(|x| sval(get(x, "id")) == fixed) {
            if have.len() >= MAX_CALC_SETS {
                return Err(key_err("model.err.cs.many"));
            }
            if fixed.is_empty() {
                let mut n = 1;
                while have.iter().any(|x| sval(get(x, "id")) == format!("calc-{n}")) {
                    n += 1;
                }
                fixed = format!("calc-{n}");
            }
        }
        let pj = project(w)?;
        let rec = json!({ "name": get(&s, "name"), "text": get(&s, "text") });
        w.upsert_pset(pj, CALCSETS_PSET, &[text_row(&fixed, &stringify(&rec)?)])?;
        Ok(json!({ "id": pj, "ids": [], "calcSet": fixed }))
    })
}
fn drop_from_sheets(w: &mut W, field: &str, id: &str) -> R<()> {
    let pj = project(w)?;
    let sheets = sheets_obj(w)?;
    let mut rows: Vec<Row> = Vec::new();
    for (sid, v) in obj_rows(&sheets) {
        let Some(mut sh) = v.as_str().and_then(json_obj) else { continue };
        let on = get(&sh, field).and_then(J::as_array).is_some_and(|a| a.iter().any(|p| get(p, "set").and_then(J::as_str) == Some(id)));
        if !on {
            continue;
        }
        let kept: Vec<J> = get(&sh, field)
            .and_then(J::as_array)
            .map(|a| a.iter().filter(|p| get(p, "set").and_then(J::as_str) != Some(id)).cloned().collect())
            .unwrap_or_default();
        if let Some(m) = sh.as_object_mut() {
            if kept.is_empty() {
                m.shift_remove(field);
            } else {
                m.insert(field.into(), J::Array(kept));
            }
        }
        rows.push(text_row(&sid, &stringify(&sh)?));
    }
    if !rows.is_empty() {
        w.upsert_pset(pj, SHEETS_PSET, &rows)?;
    }
    Ok(())
}
/// `deleteCalcSet(id)`: a calculation set deleted and taken off every sheet that shows it, in one step.
pub fn delete_calc_set(w: &mut W, ctx: &mut Ctx<'_>, id: &str) -> R<J> {
    op(w, ctx, |w, _| {
        if !read_calc_sets(w)?.iter().any(|x| sval(get(x, "id")) == id) {
            return Err(key_err("model.err.cs.gone"));
        }
        drop_from_sheets(w, "calcBlocks", id)?;
        let pj = project(w)?;
        w.upsert_pset(pj, CALCSETS_PSET, &[text_row(id, "")])?;
        Ok(json!({ "id": pj, "ids": [] }))
    })
}
/// `deleteNoteSet(id)`: a note set deleted and taken off every sheet that shows it, in one step.
pub fn delete_note_set(w: &mut W, ctx: &mut Ctx<'_>, id: &str) -> R<J> {
    op(w, ctx, |w, _| {
        if !read_note_sets(w)?.iter().any(|x| sval(get(x, "id")) == id) {
            return Err(key_err("model.err.ns.gone"));
        }
        drop_from_sheets(w, "ownNotes", id)?;
        let pj = project(w)?;
        w.upsert_pset(pj, NOTESETS_PSET, &[text_row(id, "")])?;
        Ok(json!({ "id": pj, "ids": [] }))
    })
}

// ------------------------------------------------------------------------------------------------- viewport types
/// `readViewportTypes(w)`: the project's own viewport types ("type-<n>"), sorted by name.
pub fn read_viewport_types(w: &mut W) -> R<Vec<J>> {
    let ps = project_pset(w, VPTYPES_PSET)?;
    let mut out: Vec<J> = Vec::new();
    for (id, v) in obj_rows(&ps.unwrap_or(J::Null)) {
        let c = if id.strip_prefix("type-").is_some_and(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit())) {
            clean_type(v.as_str().and_then(json_obj).as_ref())
        } else {
            None
        };
        if let Some(c) = c
            && !out.iter().any(|x| get(x, "name") == get(&c, "name"))
        {
            out.push(merged(&json!({ "id": id }), &c));
        }
    }
    out.sort_by(|a, b| js::locale_cmp(&sval(get(a, "name")), &sval(get(b, "name"))));
    Ok(out)
}
/// `saveViewportType(type, oldName)`: a type added, or the one now called `oldName` changed (a new name moves every placed view using it).
pub fn save_viewport_type(w: &mut W, ctx: &mut Ctx<'_>, ty: &J, old_name: Option<&str>) -> R<J> {
    op(w, ctx, |w, _| {
        let c = clean_type(Some(ty));
        let have = read_viewport_types(w)?;
        let old = old_name.and_then(|n| have.iter().find(|x| sval(get(x, "name")) == n)).cloned();
        let Some(c) = c else { return Err(key_err("model.err.vp.name")) };
        let lower = sval(get(&c, "name")).to_lowercase();
        if have.iter().any(|x| Some(x) != old.as_ref() && sval(get(x, "name")).to_lowercase() == lower) {
            return Err(key_err("model.err.vp.name"));
        }
        if old.is_none() && have.len() >= MAX_TYPES {
            return Err(key_err("model.err.vp.full"));
        }
        let mut n = 1;
        while have.iter().any(|x| sval(get(x, "id")) == format!("type-{n}")) {
            n += 1;
        }
        let pj = project(w)?;
        let id = old.as_ref().map_or_else(|| format!("type-{n}"), |o| sval(get(o, "id")));
        w.upsert_pset(pj, VPTYPES_PSET, &[text_row(&id, &stringify(&c)?)])?;
        if let Some(o) = &old
            && get(o, "name") != get(&c, "name")
        {
            let oname = sval(get(o, "name"));
            for s in read_sheets(w)? {
                let views = get(&s, "views").and_then(J::as_array).cloned().unwrap_or_default();
                if views.iter().any(|v| sval(get(v, "type")) == oname) {
                    let nv: Vec<J> = views
                        .iter()
                        .map(|v| if sval(get(v, "type")) == oname { merged(v, &json!({ "type": get(&c, "name") })) } else { v.clone() })
                        .collect();
                    write_sheet(w, &merged(&s, &json!({ "views": nv })))?;
                }
            }
        }
        Ok(json!({ "id": pj, "ids": [] }))
    })
}
/// `deleteViewportType(name)`
pub fn delete_viewport_type(w: &mut W, ctx: &mut Ctx<'_>, name: &str) -> R<J> {
    op(w, ctx, |w, _| {
        let old = read_viewport_types(w)?.into_iter().find(|x| sval(get(x, "name")) == name);
        let pj = project(w)?;
        let Some(old) = old else { return Err(key_err("model.err.vp.gone")) };
        if read_sheets(w)?
            .iter()
            .any(|s| get(s, "views").and_then(J::as_array).is_some_and(|a| a.iter().any(|v| sval(get(v, "type")) == name)))
        {
            return Err(key_err("model.err.vp.used"));
        }
        w.upsert_pset(pj, VPTYPES_PSET, &[text_row(&sval(get(&old, "id")), "")])?;
        Ok(json!({ "id": pj, "ids": [] }))
    })
}

// ------------------------------------------------------------------------------------------------- sheets
fn ratio_of(v: Option<&J>) -> f64 {
    let r = fin_j(v, 0.0);
    if r > 0.0 { js::min(100000.0, js::round(r * 1000.0) / 1000.0) } else { 0.0 }
}
/// `boxOf(x)`: a placed 3D view's box, mm; other kinds have none.
fn box_of(x: &J) -> Map<String, J> {
    let mut o = Map::new();
    if get(x, "kind").and_then(J::as_str) == Some("view3d") {
        o.insert("w".into(), jnum(round_d(js::min(2000.0, js::max(20.0, fin_j(get(x, "w"), 160.0))), 2)));
        o.insert("h".into(), jnum(round_d(js::min(2000.0, js::max(20.0, fin_j(get(x, "h"), 110.0))), 2)));
        if get(x, "draw").and_then(J::as_str) == Some("lines") {
            o.insert("draw".into(), jstr("lines"));
        }
    }
    o
}
fn clip(s: &str, n: usize) -> String {
    js::slice16(s, n)
}
/// `readSheets(w)`: the project's sheets in the project's order.
pub fn read_sheets(w: &mut W) -> R<Vec<J>> {
    let Some(ps) = project_pset(w, SHEETS_PSET)? else { return Ok(sheet_order(&[], Some(&clean_sheet_order_json(None)))) };
    let mut out: Vec<J> = Vec::new();
    for (id, v) in obj_rows(&ps) {
        let Some(s) = v.as_str().and_then(json_obj) else { continue };
        if !id.strip_prefix("sheet-").is_some_and(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit())) {
            continue;
        }
        let g = |k: &str| get(&s, k);
        let views: Vec<J> = g("views")
            .and_then(J::as_array)
            .map(|a| {
                a.iter()
                    .filter(|x| {
                        get(x, "kind").and_then(J::as_str).is_some_and(|k| SHEET_KINDS.contains(&k))
                            && get(x, "ref").is_some_and(J::is_string)
                    })
                    .map(|x| {
                        let kind = sval(get(x, "kind"));
                        let mut m = Map::new();
                        m.insert("kind".into(), jstr(&kind));
                        m.insert("ref".into(), jstr(&clip(&sval(get(x, "ref")), if kind == "view3d" { 80 } else { 64 })));
                        m.insert("x".into(), jnum(fin_j(get(x, "x"), 0.0)));
                        m.insert("y".into(), jnum(fin_j(get(x, "y"), 0.0)));
                        m.insert("ratio".into(), jnum(ratio_of(get(x, "ratio"))));
                        if get(x, "locked") == Some(&J::Bool(true)) {
                            m.insert("locked".into(), J::Bool(true));
                        }
                        for part in [placed_turn(Some(x)), phase_of(Some(x)), sun_of(Some(x)), box_of(x), viewport_of(x)] {
                            for (k, val) in part {
                                m.insert(k, val);
                            }
                        }
                        J::Object(m)
                    })
                    .collect()
            })
            .unwrap_or_default();
        let tb = j_truthy_text(g("titleBlock"));
        let title_block = if tb == "strip" || tb == "side" || id_digits(&tb, "titleblock-", 20) { tb } else { String::new() };
        let mut fields = Map::new();
        if let Some(f) = g("fields").filter(|f| f.is_object()).and_then(J::as_object) {
            for (k, v) in crate::work_status_read::js_entries(f).into_iter().take(30) {
                let key = clip(&sval(Some(&jstr(k))), 52);
                let val = clip(&j_text(Some(v)), 120);
                let ok =
                    (!key.is_empty() && key.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')) || at_key(&key);
                if ok && !val.is_empty() {
                    fields.insert(key, jstr(&val));
                }
            }
        }
        let legend: Vec<J> = g("legend")
            .and_then(J::as_array)
            .map(|a| {
                a.iter()
                    .take(60)
                    .enumerate()
                    .map(|(i, e)| {
                        let kind = get(e, "kind").and_then(J::as_str).unwrap_or("");
                        let key = j_truthy_text(get(e, "key"));
                        let n: J = if kind == "keynote" { jstr(&clip(&key, 40)) } else { jnum((i + 1) as f64) };
                        let text = if truthy(get(e, "text")) { sval(get(e, "text")) } else { key.clone() };
                        json!({ "n": n, "kind": if kind == "classification" || kind == "keynote" { kind } else { "layer" }, "key": clip(&key, 80), "text": clip(&text, 160),
                            "count": js::max(0.0, js::round(fin_j(get(e, "count"), 0.0))) })
                    })
                    .filter(|e| !sval(get(e, "key")).is_empty())
                    .collect()
            })
            .unwrap_or_default();
        let mut m = Map::new();
        m.insert("id".into(), jstr(&id));
        m.insert("number".into(), jstr(&clip(&j_truthy_text(g("number")), 20)));
        m.insert("title".into(), jstr(&clip(&j_truthy_text(g("title")), 120)));
        m.insert("paper".into(), jstr(&j_truthy_text(g("paper"))));
        m.insert("views".into(), J::Array(views));
        m.insert("titleBlock".into(), jstr(&title_block));
        m.insert("fields".into(), J::Object(fields));
        m.insert("legend".into(), J::Array(legend));
        if let Some(n) = clean_sheet_notes(g("notes").unwrap_or(&J::Null)) {
            m.insert("notes".into(), n.json());
        }
        for (k, v) in crate::views_model_pure::sheet_extras(&s) {
            m.insert(k, v);
        }
        out.push(J::Object(m));
    }
    out.sort_by(|a, b| {
        js::locale_cmp(&sval(get(a, "number")), &sval(get(b, "number"))).then_with(|| sval(get(a, "id")).cmp(&sval(get(b, "id"))))
    });
    let ordering = row_json(&ps, ORDER_ROW);
    Ok(sheet_order(&out, Some(&clean_sheet_order_json(ordering.as_ref()))))
}
fn at_key(k: &str) -> bool {
    let Some(r) = k.strip_prefix('@') else { return false };
    let Some((a, b)) = r.split_once('.') else { return false };
    let ok = |s: &str| !s.is_empty() && s.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit());
    ok(a) && ok(b)
}
/// `readSheetOrder(w)`: how this project orders its sheets (`{ by, list }`).
pub fn read_sheet_order(w: &mut W) -> R<J> {
    let ps = project_pset(w, SHEETS_PSET)?;
    Ok(clean_sheet_order_json(ps.as_ref().and_then(|p| row_json(p, ORDER_ROW)).as_ref()))
}
/// `saveSheetOrder(setting)`
pub fn save_sheet_order(w: &mut W, ctx: &mut Ctx<'_>, setting: &J) -> R<J> {
    let s = clean_sheet_order_json(Some(setting));
    op(w, ctx, |w, _| {
        let pj = project(w)?;
        w.upsert_pset(pj, SHEETS_PSET, &[text_row(ORDER_ROW, &stringify(&s)?)])?;
        Ok(json!({ "id": pj, "ids": [] }))
    })
}
/// `readSheetPositions(w)`: the project's saved view positions.
pub fn read_sheet_positions(w: &mut W) -> R<Vec<J>> {
    let ps = project_pset(w, SHEETS_PSET)?;
    let list = ps.as_ref().and_then(|p| row_json(p, POSITIONS_ROW)).and_then(|j| get(&j, "list").cloned()).unwrap_or(J::Null);
    Ok(crate::doc_sheet_positions::clean_positions(&list))
}
/// `saveSheetPositions(list)`: the saved positions replaced (new ones without an id get "pos-<n>") → `{ id, ids, positions }`.
pub fn save_sheet_positions(w: &mut W, ctx: &mut Ctx<'_>, list_in: &J) -> R<J> {
    let l: Vec<J> = list_in.as_array().cloned().unwrap_or_default();
    op(w, ctx, |w, _| {
        let have = read_sheet_positions(w)?;
        let mut n = 1;
        let mut used: Vec<String> = have.iter().chain(l.iter()).map(|p| sval(get(p, "id"))).collect();
        let mut fixed: Vec<J> = Vec::new();
        for p in l.iter().take(crate::doc_sheet_positions::MAX_POSITIONS) {
            if truthy(get(p, "id")) {
                fixed.push(p.clone());
                continue;
            }
            while used.contains(&format!("pos-{n}")) {
                n += 1;
            }
            used.push(format!("pos-{n}"));
            fixed.push(merged(p, &json!({ "id": format!("pos-{n}") })));
        }
        let clean = crate::doc_sheet_positions::clean_positions(&J::Array(fixed));
        let pj = project(w)?;
        let text = if clean.is_empty() { String::new() } else { stringify(&json!({ "list": clean }))? };
        w.upsert_pset(pj, SHEETS_PSET, &[text_row(POSITIONS_ROW, &text)])?;
        Ok(json!({ "id": pj, "ids": [], "positions": clean }))
    })
}
/// `moveSheetViews(moves, lock)`: placed views moved or locked on several sheets in ONE undo step → `{ id, ids, moved }`.
pub fn move_sheet_views(w: &mut W, ctx: &mut Ctx<'_>, moves: &J, lock: &J) -> R<J> {
    let (m, k): (Vec<J>, Vec<J>) = (moves.as_array().cloned().unwrap_or_default(), lock.as_array().cloned().unwrap_or_default());
    op(w, ctx, |w, _| {
        let pj = project(w)?;
        let sheets = read_sheets(w)?;
        let raw_set = sheets_obj(w)?;
        let mut rows: Vec<Row> = Vec::new();
        let mut moved = 0;
        let mut ids: Vec<String> = Vec::new();
        for x in m.iter().chain(k.iter()) {
            let s = sval(get(x, "sheet"));
            if !ids.contains(&s) {
                ids.push(s);
            }
        }
        for id in ids {
            let raw = row_json(&raw_set, &id);
            let cur = sheets.iter().find(|s| sval(get(s, "id")) == id);
            let (Some(raw), Some(cur)) = (raw, cur) else { continue };
            let mut views: Vec<J> = get(cur, "views").and_then(J::as_array).cloned().unwrap_or_default();
            for x in &m {
                if sval(get(x, "sheet")) != id {
                    continue;
                }
                let Some(i) = index_of(get(x, "i")).filter(|i| *i < views.len()) else { continue };
                let nx = round_d(fin_j(get(&views[i], "x"), 0.0) + fin_j(get(x, "dx"), 0.0), 2);
                let ny = round_d(fin_j(get(&views[i], "y"), 0.0) + fin_j(get(x, "dy"), 0.0), 2);
                views[i] = merged(&views[i], &json!({ "x": nx, "y": ny }));
                moved += 1;
            }
            for x in &k {
                if sval(get(x, "sheet")) != id {
                    continue;
                }
                let Some(i) = index_of(get(x, "i")).filter(|i| *i < views.len()) else { continue };
                if truthy(get(x, "locked")) {
                    views[i] = merged(&views[i], &json!({ "locked": true }));
                } else if let Some(o) = views[i].as_object_mut() {
                    o.shift_remove("locked");
                }
            }
            rows.push(text_row(&id, &stringify(&merged(&raw, &json!({ "views": views })))?));
        }
        if !rows.is_empty() {
            w.upsert_pset(pj, SHEETS_PSET, &rows)?;
        }
        Ok(json!({ "id": pj, "ids": [], "moved": moved }))
    })
}
fn index_of(v: Option<&J>) -> Option<usize> {
    let n = num(v);
    (n >= 0.0 && n == n.trunc() && n < 1e9).then_some(n as usize)
}
/// `saveSheet(sheet)`: a sheet made or changed → `{ id, ids, sheet }`.
pub fn save_sheet(w: &mut W, ctx: &mut Ctx<'_>, sheet: &J) -> R<J> {
    op(w, ctx, |w, _| {
        let fixed = write_sheet(w, sheet)?;
        Ok(json!({ "id": project(w)?, "ids": [], "sheet": fixed }))
    })
}
/// `writeSheet(w, S)`: `saveSheet`'s write, for an op that makes several sheets in one undo step → the sheet's id.
pub fn write_sheet(w: &mut W, s: &J) -> R<String> {
    let pj = project(w)?;
    let mut fixed = j_truthy_text(get(s, "id"));
    if fixed.is_empty() {
        let have = read_sheets(w)?;
        let mut n = 1;
        while have.iter().any(|x| sval(get(x, "id")) == format!("sheet-{n}")) {
            n += 1;
        }
        fixed = format!("sheet-{n}");
    }
    let views: Vec<J> = get(s, "views")
        .and_then(J::as_array)
        .map(|a| {
            a.iter()
                .filter(|x| get(x, "kind").and_then(J::as_str).is_some_and(|k| SHEET_KINDS.contains(&k)))
                .map(|x| {
                    let mut m = Map::new();
                    m.insert("kind".into(), jstr(&sval(get(x, "kind"))));
                    m.insert("ref".into(), jstr(&sval(get(x, "ref"))));
                    m.insert("x".into(), jnum(round_d(fin_j(get(x, "x"), 0.0), 2)));
                    m.insert("y".into(), jnum(round_d(fin_j(get(x, "y"), 0.0), 2)));
                    m.insert("ratio".into(), jnum(ratio_of(get(x, "ratio"))));
                    if get(x, "locked") == Some(&J::Bool(true)) {
                        m.insert("locked".into(), J::Bool(true));
                    }
                    for part in [placed_turn(Some(x)), phase_of(Some(x)), sun_of(Some(x)), box_of(x), viewport_of(x)] {
                        for (k, val) in part {
                            m.insert(k, val);
                        }
                    }
                    J::Object(m)
                })
                .collect()
        })
        .unwrap_or_default();
    let mut rec = Map::new();
    rec.insert("number".into(), jstr(&clip(&j_truthy_text(get(s, "number")), 20)));
    rec.insert("title".into(), jstr(&clip(&j_truthy_text(get(s, "title")), 120)));
    rec.insert("paper".into(), jstr(&j_truthy_text(get(s, "paper"))));
    rec.insert("views".into(), J::Array(views));
    if truthy(get(s, "titleBlock")) {
        rec.insert("titleBlock".into(), jstr(&sval(get(s, "titleBlock"))));
    }
    if let Some(f) = get(s, "fields").and_then(J::as_object)
        && f.values().any(|v| truthy(Some(v)))
    {
        let mut m = Map::new();
        for (k, v) in crate::work_status_read::js_entries(f) {
            if truthy(Some(v)) {
                m.insert(k.clone(), jstr(&clip(&sval(Some(v)), 120)));
            }
        }
        rec.insert("fields".into(), J::Object(m));
    }
    if let Some(l) = get(s, "legend").and_then(J::as_array).filter(|l| !l.is_empty()) {
        let items: Vec<J> = l
            .iter()
            .take(60)
            .map(|e| {
                json!({ "kind": get(e, "kind"), "key": clip(&sval(get(e, "key")), 80), "text": clip(&j_truthy_text(get(e, "text")), 160), "count": js::round(fin_j(get(e, "count"), 0.0)) })
            })
            .collect();
        rec.insert("legend".into(), J::Array(items));
    }
    if let Some(n) = clean_sheet_notes(get(s, "notes").unwrap_or(&J::Null)) {
        rec.insert("notes".into(), n.json());
    }
    for (k, v) in crate::views_model_pure::sheet_extras(s) {
        rec.insert(k, v);
    }
    w.upsert_pset(pj, SHEETS_PSET, &[text_row(&fixed, &stringify(&J::Object(rec))?)])?;
    Ok(fixed)
}
/// `deleteSheet(id)`
pub fn delete_sheet(w: &mut W, ctx: &mut Ctx<'_>, id: &str) -> R<J> {
    op(w, ctx, |w, _| {
        if !read_sheets(w)?.iter().any(|x| sval(get(x, "id")) == id) {
            return Err(key_err("model.err.sheet.none"));
        }
        let pj = project(w)?;
        w.upsert_pset(pj, SHEETS_PSET, &[text_row(id, "")])?;
        Ok(none_done())
    })
}

// ------------------------------------------------------------------------------------------------- callouts
/// `readCallouts(w)`: the project's callouts `[{ id, name, parent, crop, scale }]`, sorted by name.
pub fn read_callouts(w: &mut W) -> R<Vec<J>> {
    let ps = project_pset(w, CALLOUTS_PSET)?;
    let mut out: Vec<J> = Vec::new();
    for (id, v) in obj_rows(&ps.unwrap_or(J::Null)) {
        let Some(c) = v.as_str().and_then(json_obj) else { continue };
        if !id_digits(&id, "callout-", 40) || truthy(get(&c, "copy")) || parse_view_key(get(&c, "parent")).is_none() {
            continue;
        }
        let crop_in = get(&c, "crop").and_then(J::as_array).map(|a| J::Array(a.iter().map(|x| jnum(num(Some(x)))).collect()));
        let Some(crop) = crop_of(crop_in.as_ref()) else { continue };
        let name = clean_name(&j_text(get(&c, "name")));
        out.push(json!({ "id": id, "name": if name.is_empty() { id.clone() } else { name }, "parent": clip(&sval(get(&c, "parent")), 80), "crop": crop, "scale": scale_of(get(&c, "scale")) }));
    }
    out.sort_by(|a, b| {
        js::locale_cmp(&sval(get(a, "name")), &sval(get(b, "name"))).then_with(|| js::locale_cmp(&sval(get(a, "id")), &sval(get(b, "id"))))
    });
    Ok(out)
}
/// `nextViewId(w)`: the next free "callout-<n>" of the set, counting callouts, duplicated views and removed ones' names alike.
pub fn next_view_id(w: &mut W) -> R<String> {
    let ps = project_pset(w, CALLOUTS_PSET)?;
    let used: Vec<String> = obj_rows(&ps.unwrap_or(J::Null)).into_iter().filter(|(_, v)| truthy(Some(v))).map(|x| x.0).collect();
    let mut n = 1;
    while used.contains(&format!("callout-{n}")) {
        n += 1;
    }
    Ok(format!("callout-{n}"))
}
/// `writeCallout(w, C)`: `saveCallout`'s write, for an op that does more → `{ id, ids, callout }`.
pub fn write_callout(w: &mut W, c: &J) -> R<J> {
    let mut fixed = if truthy(get(c, "id")) { Some(sval(get(c, "id"))) } else { None };
    let pj = project(w)?;
    let all = read_callouts(w)?;
    let was = fixed.as_ref().and_then(|f| all.iter().find(|x| sval(get(x, "id")) == *f)).cloned();
    if fixed.is_some() && was.is_none() && truthy(get(c, "id")) {
        return Err(key_err("model.err.co.gone"));
    }
    let has = |k: &str| c.as_object().is_some_and(|m| m.contains_key(k));
    let name = clean_name(&match get(c, "name") {
        None | Some(J::Null) => j_text(was.as_ref().and_then(|x| get(x, "name"))),
        Some(v) => sval(Some(v)),
    });
    let parent = match get(c, "parent") {
        None | Some(J::Null) => was.as_ref().and_then(|x| get(x, "parent")).cloned(),
        Some(v) => Some(v.clone()),
    };
    let crop: Option<[f64; 4]> = if has("crop") { crop_of(get(c, "crop")) } else { was.as_ref().and_then(|x| crop_of(get(x, "crop"))) };
    let scale: J = if has("scale") {
        get(c, "scale").cloned().unwrap_or(J::Null)
    } else {
        match was.as_ref().and_then(|x| get(x, "scale")) {
            Some(v) if !v.is_null() => v.clone(),
            _ => json!(0),
        }
    };
    if name.is_empty() {
        return Err(key_err("model.err.co.name"));
    }
    let Some(crop) = crop else { return Err(key_err("model.err.vr.crop")) };
    let sn = num(Some(&scale));
    if !(sn.is_finite() && (0.0..=10000.0).contains(&sn)) {
        return Err(key_err("model.err.vr.scale"));
    }
    let Some(p) = parse_view_key(parent.as_ref()) else { return Err(key_err("model.err.co.parent")) };
    let (kind, rf) = (sval(get(&p, "kind")), sval(get(&p, "ref")));
    if kind == "callout" {
        if !all.iter().any(|x| sval(get(x, "id")) == rf)
            || fixed.as_deref() == Some(rf.as_str())
            || fixed.as_ref().is_some_and(|f| callouts_inside(&all, f).contains(&rf))
        {
            return Err(key_err("model.err.co.parent"));
        }
    } else if kind == "section" {
        if w.by_guid(&rf)?.is_none() {
            return Err(key_err("model.err.co.parent"));
        }
    } else if kind != "elevation" && !read_levels(w)?.iter().any(|l| l.guid.as_deref() == Some(rf.as_str())) {
        return Err(key_err("model.err.co.parent"));
    }
    let id = match fixed.take() {
        Some(f) => f,
        None => next_view_id(w)?,
    };
    let rec = json!({ "name": name, "parent": sval(parent.as_ref()), "crop": crop.iter().map(|v| round_d(*v, 2)).collect::<Vec<_>>(), "scale": scale_of(Some(&scale)) });
    w.upsert_pset(pj, CALLOUTS_PSET, &[text_row(&id, &stringify(&rec)?)])?;
    Ok(json!({ "id": pj, "ids": [], "callout": id }))
}
/// `saveCallout(c)`: a callout made or changed; one undo step.
pub fn save_callout(w: &mut W, ctx: &mut Ctx<'_>, c: &J) -> R<J> {
    op(w, ctx, |w, _| write_callout(w, c))
}
/// `dropCalloutsIn(w, gone)`: these callouts, the drafting, notes and dimensions drawn in them, and their places in folders → drafting removed.
pub fn drop_callouts_in(w: &mut W, gone: &[String]) -> R<usize> {
    let pj = project(w)?;
    let keys: std::collections::HashSet<String> = gone.iter().map(|g| format!("callout:{g}")).collect();
    let rows: Vec<Row> = gone.iter().map(|g| text_row(g, "")).collect();
    w.upsert_pset(pj, CALLOUTS_PSET, &rows)?;
    let drafting = crate::drafting::remove_drafting_in_views(w, &keys)?;
    for set in ["CadCraft_ViewNotes", "CadCraft_ViewDims"] {
        let ps = project_pset(w, set)?;
        let rows: Vec<Row> = obj_rows(&ps.unwrap_or(J::Null))
            .into_iter()
            .filter(|(_, v)| {
                v.as_str()
                    .and_then(json_obj)
                    .and_then(|o| get(&o, "view").and_then(J::as_str).map(str::to_string))
                    .is_some_and(|v| keys.contains(&v))
            })
            .map(|(k, _)| text_row(&k, ""))
            .collect();
        if !rows.is_empty() {
            w.upsert_pset(pj, set, &rows)?;
        }
    }
    let mut key_list: Vec<String> = keys.into_iter().collect();
    key_list.sort();
    let order: Vec<String> = gone.iter().map(|g| format!("callout:{g}")).collect();
    let _ = key_list;
    crate::doc_view_folders::drop_views_in(w, &order)?;
    Ok(drafting)
}
/// `deleteCallout(id)`: a callout, the callouts inside it and the drafting drawn in any of them, in one step.
pub fn delete_callout(w: &mut W, ctx: &mut Ctx<'_>, id: &str) -> R<J> {
    op(w, ctx, |w, _| {
        let all = read_callouts(w)?;
        if !all.iter().any(|x| sval(get(x, "id")) == id) {
            return Err(key_err("model.err.co.gone"));
        }
        let mut gone = vec![id.to_string()];
        gone.extend(callouts_inside(&all, id));
        let drafting = drop_callouts_in(w, &gone)?;
        Ok(json!({ "id": null, "ids": [], "callouts": gone, "drafting": drafting }))
    })
}
/// `removeCalloutsOf(w, keys)`: inside an op, when section lines go: the callouts drawn on them, and those inside them, go too → their ids.
pub fn remove_callouts_of(w: &mut W, keys: &[String]) -> R<Vec<String>> {
    let all = read_callouts(w)?;
    let top: Vec<String> = all.iter().filter(|c| keys.contains(&sval(get(c, "parent")))).map(|c| sval(get(c, "id"))).collect();
    let mut gone: Vec<String> = Vec::new();
    for id in top {
        for x in std::iter::once(id.clone()).chain(callouts_inside(&all, &id)) {
            if !gone.contains(&x) {
                gone.push(x);
            }
        }
    }
    if !gone.is_empty() {
        drop_callouts_in(w, &gone)?;
    }
    Ok(gone)
}
