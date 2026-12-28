//! views-model.js (BimCraft 0.17.0), the functions on plain data: the parts of a view key (`parseViewKey`), the check of a view range
//! (`checkRange`), a crop box (`cropOf`), the callouts inside a callout (`calloutsInside`) and a placed view's design choice read from its
//! JSON text (`parseChoice`). Everything of views-model.js that reads or writes the model is not here.

#![allow(clippy::arithmetic_side_effects, clippy::indexing_slicing)]

use serde_json::{Map, Value as J, json};

use crate::js;
use crate::jsv::{get, num, sval, truthy};
use crate::work_status_read::js_entries;

/// `parseViewKey(k)`: `{ kind, ref }` or None.
pub fn parse_view_key(k: Option<&J>) -> Option<J> {
    let s = if truthy(k) { sval(k) } else { String::new() };
    let (kind, r) = s.split_once(':')?;
    if !matches!(kind, "plan" | "rcp" | "callout" | "section" | "elevation") {
        return None;
    }
    if r.is_empty() || r.chars().any(|c| matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}')) {
        return None;
    }
    if kind == "elevation" && !matches!(r, "north" | "east" | "south" | "west") {
        return None;
    }
    Some(json!({ "kind": kind, "ref": r }))
}

fn nan_missing(v: Option<&J>) -> f64 {
    match v {
        None => f64::NAN,
        other => num(other),
    }
}
/// `checkRange(r, levelHeight)`: Err is the error key `model.err.vr.order` the JS refuses with.
pub fn check_range(r: &J, level_height: Option<f64>) -> Result<(), String> {
    let lh = level_height.unwrap_or(1e9);
    let (top_v, bottom, cut, depth) =
        (nan_missing(get(r, "top")), nan_missing(get(r, "bottom")), nan_missing(get(r, "cut")), nan_missing(get(r, "depth")));
    let top = if top_v > 0.0 { top_v } else { lh };
    if !(bottom <= cut && cut <= top) || depth.is_nan() || depth < 0.0 {
        return Err("model.err.vr.order".into());
    }
    Ok(())
}
/// `cropOf(c)`: a crop box `[x0, y0, x1, y1]` made safe, or None.
pub fn crop_of(c: Option<&J>) -> Option<[f64; 4]> {
    let a = c?.as_array().filter(|a| a.len() == 4)?;
    let v: Vec<f64> = a.iter().map(|x| num(Some(x))).collect();
    if !v.iter().all(|x| x.is_finite()) {
        return None;
    }
    if v.iter().all(|x| *x == 0.0) {
        return None;
    }
    let r = [v[0].min(v[2]), v[1].min(v[3]), v[0].max(v[2]), v[1].max(v[3])];
    (r[2] - r[0] >= 100.0 && r[3] - r[1] >= 100.0).then_some(r)
}
/// `calloutsInside(callouts, id)`: the ids of the callouts inside one (its children, theirs, ...), not itself.
pub fn callouts_inside(callouts: &[J], id: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    let mut todo: Vec<String> = vec![id.to_string()];
    while let Some(t) = todo.pop() {
        let p = format!("callout:{t}");
        for c in callouts {
            let cid = get(c, "id").and_then(J::as_str);
            if get(c, "parent").and_then(J::as_str) == Some(p.as_str()) {
                if let Some(cid) = cid {
                    if !out.iter().any(|o| o == cid) && cid != id {
                        out.push(cid.to_string());
                        todo.push(cid.to_string());
                    }
                }
            }
        }
    }
    out
}
/// `parseChoice(v)`: `{ set: option }` from the view's JSON text; anything else is no choice (an empty object).
pub fn parse_choice(v: Option<&J>) -> J {
    let text = if truthy(v) { sval(v) } else { String::new() };
    let Ok(J::Object(o)) = serde_json::from_str::<J>(&text) else { return J::Object(Map::new()) };
    let mut m = Map::new();
    for (k, x) in js_entries(&o).into_iter().filter(|(k, x)| x.is_string() && !k.is_empty()).take(50) {
        m.insert(k.clone(), x.clone());
    }
    J::Object(m)
}

// ---- slice f3: the 17 pure functions views-model.js 0.17.0 keeps beside those above ----

use crate::doc_sheet_marks::{clean_cloud_show, clean_clouds, clean_marks};
use crate::hand_lines::norm_hand;
use crate::jsv::{fin, is_fin, jnum, jstr};
use crate::kind_template_store::sets;
use crate::phase_scene::clean_phase_view;
use crate::plan_regions::clean_regions;
use crate::plan_turn::{clean_turn, norm_deg};
use crate::sheet_own_notes::{clean_calc_placed, clean_legend_fit, clean_placed, clean_symbol_place};
use crate::stair_plan_graphics::clean_stair_settings;
use crate::sun_shadows_study::sun_frame;
use crate::view_display::{clean_display, template_display};
use crate::viewport_types::clean_crop;

pub const PLAN_DETAILS: [&str; 3] = ["coarse", "medium", "fine"];
pub const RANGE_CUT: f64 = 1200.0;
pub const RANGE_DEPTH: f64 = 50.0;
pub const RCP_CUT: f64 = 2300.0;

fn is_ifc_word(s: &str) -> bool {
    s.strip_prefix("Ifc").is_some_and(|r| !r.is_empty() && r.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
}
fn scale_of(x: Option<&J>) -> f64 {
    js::max(0.0, js::min(10000.0, js::round(fin(x, 0.0))))
}
/// `phaseOf(x)`: `{ phase?, pale? }` of a template or placed view.
pub fn phase_of(x: Option<&J>) -> Map<String, J> {
    let m = clean_phase_view(x.and_then(|v| get(v, "phase")));
    let mut o = Map::new();
    if m != "all" {
        o.insert("phase".into(), jstr(m));
        if x.and_then(|v| get(v, "pale")) == Some(&J::Bool(true)) {
            o.insert("pale".into(), J::Bool(true));
        }
    }
    o
}
/// `sunOf(x)`: the sun frame text and the named sun a placed view keeps.
pub fn sun_of(x: Option<&J>) -> Map<String, J> {
    let mut o = Map::new();
    let sun = x.and_then(|v| get(v, "sun"));
    let text = if truthy(sun) { sval(sun) } else { String::new() };
    if sun_frame(&text).is_some() {
        o.insert("sun".into(), jstr(&sval(sun)));
    }
    let id = x.and_then(|v| get(v, "sunId"));
    let id = if truthy(id) { sval(id) } else { String::new() };
    let ok =
        id == "project" || id.strip_prefix("sun-").is_some_and(|d| (1..=6).contains(&d.len()) && d.bytes().all(|c| c.is_ascii_digit()));
    if ok {
        o.insert("sunId".into(), jstr(&id));
    }
    o
}
/// `viewportOf(x)`: a placed view's crop and viewport type.
pub fn viewport_of(x: &J) -> Map<String, J> {
    let kind = get(x, "kind").and_then(J::as_str);
    let crop = if matches!(kind, Some("schedule" | "view3d")) { None } else { clean_crop(get(x, "crop")) };
    let ty = js::slice16(js::trim(&sval(get(x, "type"))), 60);
    let mut o = Map::new();
    if let Some(c) = crop {
        o.insert("crop".into(), json!(c));
    }
    if !ty.is_empty() {
        o.insert("type".into(), jstr(&ty));
    }
    o
}
/// `turnRows(v)`: the rows a view's turn is written as: `[name, IFC type, value]`.
pub fn turn_rows(v: Option<&J>) -> Vec<(String, String, J)> {
    let (by, deg) = clean_turn(v);
    vec![("TurnBy".into(), "IFCLABEL".into(), jstr(&by)), ("Turn".into(), "IFCREAL".into(), jnum(deg))]
}
/// `placedTurn(v)`: a placed view's own turn on its sheet; a schedule is not turned.
pub fn placed_turn(v: Option<&J>) -> Map<String, J> {
    let mut o = Map::new();
    if let Some(x) = v.filter(|x| truthy(Some(x))) {
        if get(x, "kind").and_then(J::as_str) != Some("schedule") {
            let t = get(x, "turn");
            let d = norm_deg(if truthy(t) { num(t) } else { 0.0 });
            if d != 0.0 {
                o.insert("turn".into(), jnum(d));
            }
        }
    }
    o
}
/// `cleanPlanTemplate(name, t)`: a floor plan template's record held to what a template may carry.
pub fn clean_plan_template(name: &str, t: &J) -> J {
    let g = |k: &str| get(t, k);
    let mut o = Map::new();
    o.insert("name".into(), jstr(name));
    o.insert("cut".into(), jnum(fin(g("cut"), RANGE_CUT)));
    o.insert("top".into(), jnum(fin(g("top"), 0.0)));
    o.insert("bottom".into(), jnum(fin(g("bottom"), 0.0)));
    o.insert("depth".into(), jnum(fin(g("depth"), RANGE_DEPTH)));
    let hidden: Vec<J> = match g("hidden") {
        Some(J::Array(a)) => a.iter().filter(|c| is_ifc_word(&sval(Some(c)))).cloned().collect(),
        _ => vec![],
    };
    o.insert("hidden".into(), J::Array(hidden));
    o.insert("scale".into(), jnum(scale_of(g("scale"))));
    let detail = g("detail").and_then(J::as_str).filter(|d| PLAN_DETAILS.contains(d)).unwrap_or("coarse");
    o.insert("detail".into(), jstr(detail));
    o.insert("stairs".into(), clean_stair_settings(g("stairs")));
    o.insert("display".into(), template_display(Some(&clean_display(g("display")).json())).json());
    for (k, v) in crate::plan_turn::clean_turn_json(Some(t)) {
        o.insert(k, v);
    }
    for (k, v) in phase_of(Some(t)) {
        o.insert(k, v);
    }
    if let Some(h) = norm_hand(g("hand")) {
        o.insert("hand".into(), h);
    }
    if g("noSheetRef") == Some(&J::Bool(true)) {
        o.insert("noSheetRef".into(), J::Bool(true));
    }
    J::Object(o)
}
/// `sheetExtras(s)`: a sheet's own notes, symbol legend, keynote wrap, clouds and marks; only what the file holds.
pub fn sheet_extras(s: &J) -> Map<String, J> {
    let g = |k: &str| get(s, k);
    let own = clean_placed(g("ownNotes"));
    let sym = clean_symbol_place(g("symbolLegend"));
    let fit = clean_legend_fit(g("legendFit"));
    let calc = clean_calc_placed(g("calcBlocks"));
    let null = J::Null;
    let clouds = clean_clouds(g("clouds").unwrap_or(&null));
    let marks = clean_marks(g("marks").unwrap_or(&null));
    let mut o = Map::new();
    if !own.is_empty() {
        o.insert("ownNotes".into(), J::Array(own));
    }
    if !calc.is_empty() {
        o.insert("calcBlocks".into(), J::Array(calc));
    }
    if let Some(v) = sym {
        o.insert("symbolLegend".into(), v);
    }
    if let Some(v) = fit {
        o.insert("legendFit".into(), v);
    }
    if !clouds.is_empty() {
        let show = if truthy(g("cloudShow")) { clean_cloud_show(g("cloudShow").unwrap_or(&null)) } else { "current" };
        o.insert("clouds".into(), J::Array(clouds.iter().map(|c| c.to_json()).collect()));
        if show != "current" {
            o.insert("cloudShow".into(), jstr(show));
        }
    }
    if !marks.is_empty() {
        o.insert("marks".into(), J::Array(marks.iter().map(|m| m.to_json()).collect()));
    }
    o
}

fn nonneg_index(id: &J) -> Option<usize> {
    let n = match id {
        J::Number(n) => n.as_f64()?,
        other => {
            let s = sval(Some(other));
            if !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit()) { js::str_num(&s) } else { return None }
        }
    };
    (n >= 0.0 && n == n.trunc() && n < 1e9).then_some(n as usize)
}
/// `placedViewTarget(sheet, placedId)`: `{ kind, key, why }` of the view placed at that place on the sheet.
pub fn placed_view_target(sheet: Option<&J>, placed_id: &J) -> J {
    let none = |why: &str| json!({ "kind": null, "key": null, "why": why });
    if let Some(s) = placed_id.as_str() {
        if matches!(s, "titleblock" | "picture" | "note") {
            return none(s);
        }
    }
    let views = sheet.and_then(|s| get(s, "views")).and_then(J::as_array);
    let v = nonneg_index(placed_id).and_then(|i| views.and_then(|a| a.get(i)));
    let Some(v) = v else { return none("none") };
    let rf = match get(v, "ref") {
        Some(J::String(r)) if !r.is_empty() => r.as_str(),
        _ => return none("none"),
    };
    let is_copy = rf.strip_prefix("callout-").is_some_and(|d| !d.is_empty() && d.bytes().all(|c| c.is_ascii_digit()));
    let ok = |kind: &str, key: String| json!({ "kind": kind, "key": key, "why": "" });
    match get(v, "kind").and_then(J::as_str).unwrap_or("") {
        k @ ("plan" | "rcp" | "callout" | "drafting" | "unrolled") => ok(k, format!("{k}:{rf}")),
        "section" if is_copy => none("copy"),
        "section" => ok("section", format!("section:{rf}")),
        "elevation" if matches!(rf, "north" | "east" | "south" | "west") => ok("elevation", format!("elevation:{rf}")),
        "elevation" if is_copy => none("copy"),
        "elevation" => ok("elevation", format!("section:{rf}")),
        "3d" => ok("3d", format!("3d:{rf}")),
        "schedule" => ok("schedule", rf.to_string()),
        _ => none("none"),
    }
}
fn sheet_list(model: &J) -> Vec<&J> {
    match model {
        J::Array(a) => a.iter().collect(),
        other => get(other, "sheets").and_then(J::as_array).map(|a| a.iter().collect()).unwrap_or_default(),
    }
}
/// `sheetsOfView(model, viewKey)`: the sheets a view is placed on, `[{ sheetId, number, name, placedId }]` in sheet order.
pub fn sheets_of_view(model: &J, view_key: Option<&str>) -> Vec<J> {
    let mut out = vec![];
    let Some(key) = view_key.filter(|k| !k.is_empty()) else { return out };
    for s in sheet_list(model) {
        let Some(views) = get(s, "views").filter(|v| truthy(Some(v))).and_then(J::as_array) else { continue };
        for i in 0..views.len() {
            if placed_view_target(Some(s), &json!(i)).get("key").and_then(J::as_str) == Some(key) {
                let n = get(s, "number");
                let t = get(s, "title");
                out.push(json!({ "sheetId": get(s, "id").cloned().unwrap_or(J::Null), "number": if truthy(n) { sval(n) } else { String::new() }, "name": if truthy(t) { sval(t) } else { String::new() }, "placedId": i }));
            }
        }
    }
    out
}
/// `calloutSheetRef(calloutId, sheets)`: `{ number, n, more }` of the sheets that draw a callout larger, or None.
pub fn callout_sheet_ref(callout_id: &str, sheets: &J) -> Option<J> {
    let mut seen: Vec<J> = vec![];
    let mut on: Vec<(String, usize)> = vec![];
    for x in sheets_of_view(sheets, Some(&format!("callout:{callout_id}"))) {
        let id = x.get("sheetId").cloned().unwrap_or(J::Null);
        if seen.contains(&id) {
            continue;
        }
        seen.push(id);
        let num_s = x.get("number").and_then(J::as_str).unwrap_or("");
        let nm = if num_s.is_empty() { x.get("name").and_then(J::as_str).unwrap_or("") } else { num_s };
        on.push((nm.to_string(), x.get("placedId").and_then(J::as_u64).unwrap_or(0) as usize + 1));
    }
    on.sort_by(|a, b| js::locale_cmp(&a.0, &b.0));
    let first = on.first()?;
    Some(json!({ "number": first.0, "n": first.1, "more": on.iter().skip(1).map(|x| x.0.clone()).collect::<Vec<_>>() }))
}
/// `sheetRefOf(sheets, viewKey)`: `{ n, sheet }` of the first sheet that holds the view, or None.
pub fn sheet_ref_of(sheets: &J, view_key: Option<&str>) -> Option<J> {
    let on = sheets_of_view(sheets, view_key).into_iter().next()?;
    let number = on.get("number").and_then(J::as_str).unwrap_or("");
    let sheet = if number.is_empty() { on.get("name").and_then(J::as_str).unwrap_or("") } else { number };
    Some(json!({ "n": on.get("placedId").and_then(J::as_u64).unwrap_or(0) + 1, "sheet": sheet }))
}
/// `calloutRoot(callouts, id, levels, sections)`: where a callout's chain of parents ends (`{ kind, ref|level, chain }`), or None
/// (a missing parent, a loop). `sections` None accepts any section.
pub fn callout_root(callouts: &[J], id: &str, levels: &[String], sections: Option<&[String]>) -> Option<J> {
    let by = |i: &str| callouts.iter().rev().find(|c| get(c, "id").and_then(J::as_str) == Some(i));
    let mut chain: Vec<String> = vec![];
    let mut cur = by(id);
    while let Some(c) = cur {
        if chain.len() >= 50 {
            break;
        }
        let cid = sval(get(c, "id"));
        if chain.contains(&cid) {
            return None;
        }
        chain.insert(0, cid);
        let p = parse_view_key(get(c, "parent"))?;
        let (kind, r) = (p["kind"].as_str().unwrap_or(""), p["ref"].as_str().unwrap_or(""));
        match kind {
            "elevation" => return Some(json!({ "kind": "elevation", "ref": r, "chain": chain })),
            "section" => {
                return if sections.is_none_or(|s| s.iter().any(|x| x == r)) {
                    Some(json!({ "kind": "section", "ref": r, "chain": chain }))
                } else {
                    None
                };
            }
            "callout" => cur = by(r),
            k => return if levels.iter().any(|l| l == r) { Some(json!({ "kind": k, "level": r, "chain": chain })) } else { None },
        }
    }
    None
}

/// `underlaySegments(sc, T)`: a scene's lines as flat `x0, y0, x1, y1` quads moved by the 4x4 matrix T.
pub fn underlay_segments(sc: &J, t: &[f64]) -> Vec<f64> {
    let tv = |i: usize| t.get(i).copied().unwrap_or(f64::NAN);
    let p = |x: f64, y: f64| [tv(0) * x + tv(4) * y + tv(12), tv(1) * x + tv(5) * y + tv(13)];
    let mut out = vec![];
    let n = |v: Option<&J>| num(v);
    let pt = |v: &J| -> [f64; 2] {
        let a = v.as_array();
        [n(a.and_then(|a| a.first())), n(a.and_then(|a| a.get(1)))]
    };
    let mut line = |a: [f64; 2], b: [f64; 2]| {
        let (pp, qq) = (p(a[0], a[1]), p(b[0], b[1]));
        out.extend_from_slice(&[pp[0], pp[1], qq[0], qq[1]]);
    };
    let mut rings: Vec<&J> = vec![];
    match get(sc, "wallEdges").filter(|v| truthy(Some(v))) {
        Some(J::Array(a)) => rings.extend(a.iter()),
        Some(_) => {}
        None => {
            for w in get(sc, "walls").and_then(J::as_array).into_iter().flatten() {
                rings.extend(get(w, "pieces").and_then(J::as_array).into_iter().flatten());
            }
        }
    }
    for pl in rings {
        let pts: Vec<[f64; 2]> = pl.as_array().map(|a| a.iter().map(&pt).collect()).unwrap_or_default();
        for i in 0..pts.len() {
            line(pts[i], pts[(i + 1) % pts.len()]);
        }
    }
    let segs = |f: Option<&J>, line: &mut dyn FnMut([f64; 2], [f64; 2])| {
        let a: Vec<f64> = f.and_then(J::as_array).map(|a| a.iter().map(|x| n(Some(x))).collect()).unwrap_or_default();
        let mut i = 0;
        while i + 3 < a.len() {
            line([a[i], a[i + 1]], [a[i + 2], a[i + 3]]);
            i += 4;
        }
    };
    for c in get(sc, "cut").and_then(J::as_array).into_iter().flatten() {
        segs(get(c, "segs"), &mut line);
    }
    for s in get(sc, "symbols").and_then(J::as_array).into_iter().flatten() {
        for l in
            get(s, "lines").and_then(J::as_array).into_iter().flatten().chain(get(s, "thin").and_then(J::as_array).into_iter().flatten())
        {
            segs(Some(l), &mut line);
        }
        for a in get(s, "arcs").and_then(J::as_array).into_iter().flatten() {
            let (a0, a1, r) = (n(get(a, "a0")), n(get(a, "a1")), n(get(a, "r")));
            let c = get(a, "c").map(&pt).unwrap_or([f64::NAN; 2]);
            for i in 0..12 {
                let (t0, t1) = (a0 + (a1 - a0) * f64::from(i) / 12.0, a0 + (a1 - a0) * f64::from(i + 1) / 12.0);
                line([c[0] + r * t0.cos(), c[1] + r * t0.sin()], [c[0] + r * t1.cos(), c[1] + r * t1.sin()]);
            }
        }
    }
    out
}

/// `ceilingGrid(poly, holes, pattern)`: a ceiling pattern's grid lines inside the outline as flat `x0, y0, x1, y1` quads.
/// `pattern` is `(u, v)` in mm; a step so small that the line count would pass a million is refused (the JavaScript would not return).
pub fn ceiling_grid(poly: &[[f64; 2]], holes: &[Vec<[f64; 2]>], pattern: Option<(f64, f64)>) -> Vec<f64> {
    let mut out = vec![];
    let Some((pu, pv)) = pattern else { return out };
    if !(pu > 0.0 && pv > 0.0) || poly.is_empty() {
        return out;
    }
    let mut rings: Vec<&[[f64; 2]]> = vec![poly];
    rings.extend(holes.iter().map(Vec::as_slice));
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for [x, y] in poly {
        x0 = js::min(x0, *x);
        x1 = js::max(x1, *x);
        y0 = js::min(y0, *y);
        y1 = js::max(y1, *y);
    }
    let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    let spans = |k: f64, vertical: bool, out: &mut Vec<f64>| {
        let mut xs: Vec<f64> = vec![];
        for r in &rings {
            for i in 0..r.len() {
                let (a, b) = (r[i], r[(i + 1) % r.len()]);
                let (pa, qa, pb, qb) = if vertical { (a[0], a[1], b[0], b[1]) } else { (a[1], a[0], b[1], b[0]) };
                if (pa > k) == (pb > k) {
                    continue;
                }
                xs.push(qa + (qb - qa) * (k - pa) / (pb - pa));
            }
        }
        xs.sort_by(|m, n| m.partial_cmp(n).unwrap_or(std::cmp::Ordering::Equal));
        let mut i = 0;
        while i + 1 < xs.len() {
            if xs[i + 1] - xs[i] > 0.5 {
                if vertical {
                    out.extend_from_slice(&[k, xs[i], k, xs[i + 1]]);
                } else {
                    out.extend_from_slice(&[xs[i], k, xs[i + 1], k]);
                }
            }
            i += 2;
        }
    };
    let lines = |c: f64, lo: f64, hi: f64, m: f64, vertical: bool, out: &mut Vec<f64>| {
        let mut k = c + m / 2.0 - ((c + m / 2.0 - lo) / m).ceil() * m;
        let mut guard = 0u32;
        while k <= hi && guard < 1_000_000 {
            if k > lo + 1e-6 && k < hi - 1e-6 {
                spans(k, vertical, out);
            }
            k += m;
            guard += 1;
        }
    };
    lines(cx, x0, x1, pu, true, &mut out);
    lines(cy, y0, y1, pv, false, &mut out);
    out
}

fn or_empty(v: Option<&J>) -> Vec<J> {
    match v {
        Some(J::Array(a)) => a.clone(),
        _ => vec![],
    }
}
fn set_of(v: Vec<J>) -> J {
    let mut out: Vec<J> = vec![];
    for x in v {
        if !out.contains(&x) {
            out.push(x);
        }
    }
    J::Array(out)
}
/// `effectiveView(view, templates, levelHeight, kind)`: what a view is drawn with (its template over its own settings). `kind` None
/// is the view's own kind, else 'plan'. The two `Set`s are arrays without repeats.
pub fn effective_view(view: Option<&J>, templates: &[J], level_height: f64, kind: Option<&str>) -> J {
    let own_kind = view.and_then(|v| get(v, "kind")).filter(|k| truthy(Some(k))).map(|k| sval(Some(k)));
    let kind = kind.map(str::to_string).or(own_kind).unwrap_or_else(|| "plan".into());
    let tpl_name = view.and_then(|v| get(v, "template")).filter(|t| truthy(Some(t)));
    let t = if kind != "rcp" { tpl_name.and_then(|n| templates.iter().find(|x| get(x, "name") == Some(n))) } else { None };
    if kind == "rcp" {
        if let Some(f) = view.and_then(|v| get(v, "follow")).filter(|f| truthy(Some(f))) {
            return followed_ceiling(view.unwrap_or(&J::Null), f, level_height);
        }
    }
    let dflt = if kind == "rcp" {
        json!({ "cut": RCP_CUT, "top": 0, "bottom": 0, "depth": 0, "scale": 0, "detail": "coarse" })
    } else {
        json!({ "cut": RANGE_CUT, "top": 0, "bottom": 0, "depth": RANGE_DEPTH, "scale": 0, "detail": "coarse" })
    };
    let src: &J = t.or(view).unwrap_or(&dflt);
    let sg = |k: &str| get(src, k);
    let or0 = |k: &str| -> J { if truthy(sg(k)) { sg(k).cloned().unwrap_or(J::Null) } else { json!(0) } };
    let nn = |k: &str, d: &J| -> J {
        match sg(k) {
            None | Some(J::Null) => d.clone(),
            Some(v) => v.clone(),
        }
    };
    let top = if num(Some(&or0("top"))) > 0.0 { or0("top") } else { jnum(level_height) };
    let mut o = Map::new();
    o.insert("kind".into(), jstr(&kind));
    for (k, v) in crate::plan_turn::clean_turn_json(Some(src)) {
        o.insert(k, v);
    }
    o.insert("detail".into(), if truthy(sg("detail")) { sg("detail").cloned().unwrap_or(J::Null) } else { jstr("coarse") });
    o.insert("stairs".into(), clean_stair_settings(sg("stairs")));
    o.insert("cut".into(), nn("cut", &dflt["cut"]));
    o.insert("top".into(), top);
    o.insert("bottom".into(), nn("bottom", &json!(0)));
    o.insert("depth".into(), nn("depth", &json!(RANGE_DEPTH)));
    o.insert("scale".into(), or0("scale"));
    o.insert("crop".into(), view.and_then(|v| get(v, "crop")).filter(|c| truthy(Some(c))).cloned().unwrap_or(J::Null));
    o.insert("underlay".into(), view.and_then(|v| get(v, "underlay")).filter(|c| truthy(Some(c))).cloned().unwrap_or_else(|| jstr("")));
    if let Some(t) = t {
        for (k, v) in phase_of(Some(t)) {
            o.insert(k, v);
        }
    }
    let vd = view.and_then(|v| get(v, "display"));
    let disp = if let Some(t) = t {
        let mut m = Map::new();
        m.insert("byElement".into(), vd.and_then(|d| get(d, "byElement")).cloned().unwrap_or(J::Null));
        m.insert("byCategory".into(), get(t, "display").and_then(|d| get(d, "byCategory")).cloned().unwrap_or(J::Null));
        clean_display(Some(&J::Object(m)))
    } else {
        clean_display(vd)
    };
    o.insert("display".into(), disp.json());
    let hidden = if let Some(t) = t { or_empty(get(t, "hidden")) } else { or_empty(view.and_then(|v| get(v, "hiddenClasses"))) };
    o.insert("hiddenClasses".into(), set_of(hidden));
    o.insert("hiddenGuids".into(), set_of(or_empty(view.and_then(|v| get(v, "hiddenGuids")))));
    o.insert("template".into(), t.map_or_else(|| jstr(""), |t| get(t, "name").cloned().unwrap_or(J::Null)));
    o.insert(
        "designChoice".into(),
        view.and_then(|v| get(v, "designChoice")).filter(|c| truthy(Some(c))).cloned().unwrap_or_else(|| json!({})),
    );
    o.insert("regions".into(), J::Array(clean_regions(view.and_then(|v| get(v, "regions")))));
    if truthy(t.or(view).and_then(|x| get(x, "noSheetRef"))) {
        o.insert("noSheetRef".into(), J::Bool(true));
    }
    J::Object(o)
}
/// `followedCeiling(view, levelHeight)`: a ceiling plan that follows a template: the template's keys, the view's own hidden elements,
/// crop and picked elements. `t` is the template the view follows (`view.follow`).
pub fn followed_ceiling(view: &J, t: &J, level_height: f64) -> J {
    let mut own = view.as_object().cloned().unwrap_or_default();
    own.remove("follow");
    let s = get(t, "settings").unwrap_or(&J::Null);
    let sg = |k: &str| get(s, k).cloned().unwrap_or(J::Null);
    let own_disp = own.get("display").and_then(|d| get(d, "byElement")).cloned().unwrap_or(J::Null);
    let under = if get(s, "underlay") == own.get("level") { jstr("") } else { sg("underlay") };
    let mut m = own.clone();
    m.insert("cut".into(), sg("cut"));
    m.insert("top".into(), sg("top"));
    m.insert("scale".into(), sg("scale"));
    m.insert("detail".into(), sg("detail"));
    m.insert("hiddenClasses".into(), sg("hidden"));
    m.insert(
        "display".into(),
        json!({ "byElement": own_disp, "byCategory": get(s, "display").and_then(|d| get(d, "byCategory")).cloned().unwrap_or(J::Null) }),
    );
    m.insert("underlay".into(), under);
    if sets(Some(t), "turn") {
        if let Some(J::Object(tn)) = get(s, "turn") {
            for (k, v) in tn {
                m.insert(k.clone(), v.clone());
            }
        }
    }
    let mut e = effective_view(Some(&J::Object(m)), &[], level_height, Some("rcp"));
    if let Some(o) = e.as_object_mut() {
        o.insert("template".into(), get(t, "name").cloned().unwrap_or(J::Null));
    }
    e
}
/// Whether `x` is a finite number the way `Number.isFinite(Number(x))` reads it (re-exported for callers of this module).
pub fn is_finite_num(x: Option<&J>) -> bool {
    is_fin(x)
}
