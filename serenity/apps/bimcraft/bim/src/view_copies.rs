//! view-copies.js (BimCraft 0.17.0), the reading half: which views can be copied (`isCopySource`, `projectedKind`, `canDepend`), the
//! copies a project keeps beside its callouts (`readCopies`: `{ id, name, of, base, mode, range }`, an own copy's range cleaned by
//! `cleanPlanRange` / `cleanProjected`), the view a copy draws (`copyRoot`) and whose annotations it shows (`annotationKey`).
//! The ops that make, change and delete copies (`duplicateView`, `saveCopy`, `makeOwn`, ...) need `projected-views.js`,
//! `scope-boxes.js`, `wall-dimensions.js` and `res-sheets.js`, which are not in Rust, and are not here.

use std::collections::{HashMap, HashSet};

use serde_json::{Map, Value as J, json};

use crate::api::R;
use crate::depth_cue::clean_cue;
use crate::design_options::clean_choice;
use crate::draw::writer::W;
use crate::js;
use crate::jsv::{fin, get, get_o, jnum, jstr, num, sval, truthy};
use crate::plan_regions::clean_regions;
use crate::plan_turn::clean_turn_json;
use crate::stair_plan_graphics::clean_stair_settings;
use crate::view_display::clean_display;
use crate::view_store::project_pset;
use crate::views_model::{CALLOUTS_PSET, clean_name, range_defaults};
use crate::views_model_pure::{PLAN_DETAILS, crop_of, parse_view_key};
use crate::work_status_read::js_entries;

pub const COPY_MODES: [&str; 3] = ["own", "linked", "dependent"];

/// `isCopySource(k)`: `plan:<guid>`, `rcp:<guid>`, `callout:callout-<n>`, `elevation:<side>` or `section:<guid>`.
pub fn is_copy_source(k: &str) -> bool {
    let guid = |r: &str| r.len() == 22 && r.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'$');
    match k.split_once(':') {
        Some(("plan" | "rcp" | "section", r)) => guid(r),
        Some(("callout", r)) => r.strip_prefix("callout-").is_some_and(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit())),
        Some(("elevation", r)) => matches!(r, "north" | "east" | "south" | "west"),
        _ => false,
    }
}
/// `kindOf(k)`: what comes before the first colon.
pub fn kind_of(k: &str) -> &str {
    k.split(':').next().unwrap_or("")
}
/// `projectedKind(k)`: an elevation or a section.
pub fn projected_kind(k: &str) -> bool {
    matches!(kind_of(k), "elevation" | "section")
}
/// `rangeKind(base)`.
pub fn range_kind(base: &str) -> String {
    if projected_kind(base) { "projected".into() } else { kind_of(base).into() }
}

fn list_of(a: Option<&J>) -> Vec<String> {
    match a {
        Some(J::Array(v)) => v.iter().map(|x| sval(Some(x))).filter(|s| !s.is_empty()).take(5000).collect(),
        _ => vec![],
    }
}
fn strs(v: Vec<String>) -> J {
    J::Array(v.iter().map(|s| jstr(s)).collect())
}
/// `cleanOnly(only, overall)` (projected-views.js): the chosen elements, and whether they stand for the whole view.
fn clean_only(only: Option<&J>, overall: Option<&J>) -> Map<String, J> {
    let list: Vec<String> = match only {
        Some(J::Array(a)) => a.iter().filter_map(|x| x.as_str().filter(|s| !s.is_empty()).map(str::to_string)).take(5000).collect(),
        _ => vec![],
    };
    let mut m = Map::new();
    if !list.is_empty() {
        m.insert("only".into(), strs(list));
        if matches!(overall, Some(J::Bool(true))) {
            m.insert("overall".into(), json!(true));
        }
    }
    m
}
fn detail_of(r: Option<&J>) -> String {
    match get_o(r, "detail").and_then(J::as_str) {
        Some(d) if PLAN_DETAILS.contains(&d) => d.to_string(),
        _ => "coarse".into(),
    }
}
fn crop_json(c: Option<[f64; 4]>) -> J {
    c.map_or(J::Null, |a| J::Array(a.iter().map(|x| jnum(*x)).collect()))
}

/// `cleanPlanRange(r, kind)`: a range as kept (own copies of plans and ceiling plans): numbers clamped, lists cleaned.
pub fn clean_plan_range(r: Option<&J>, kind: &str) -> J {
    let d = range_defaults(if kind == "rcp" { "rcp" } else { "plan" });
    let dn = |k: &str| num(get(&d, k));
    let mut m = Map::new();
    m.insert("cut".into(), jnum(fin(get_o(r, "cut"), dn("cut"))));
    m.insert("top".into(), jnum(fin(get_o(r, "top"), 0.0)));
    m.insert("bottom".into(), jnum(fin(get_o(r, "bottom"), 0.0)));
    m.insert("depth".into(), jnum(fin(get_o(r, "depth"), dn("depth"))));
    m.insert("scale".into(), jnum(js::max(0.0, js::min(10000.0, js::round(fin(get_o(r, "scale"), 0.0))))));
    for (k, v) in clean_turn_json(r) {
        m.insert(k, v);
    }
    m.insert("detail".into(), jstr(&detail_of(r)));
    m.insert("stairs".into(), clean_stair_settings(get_o(r, "stairs")));
    m.insert("crop".into(), crop_json(crop_of(get_o(r, "crop"))));
    let underlay = if truthy(get_o(r, "underlay")) { sval(get_o(r, "underlay")) } else { String::new() };
    m.insert("underlay".into(), jstr(&js::slice16(&underlay, 22)));
    let ifc =
        |c: &String| c.strip_prefix("Ifc").is_some_and(|t| !t.is_empty() && t.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '_'));
    m.insert("hiddenClasses".into(), strs(list_of(get_o(r, "hiddenClasses")).into_iter().filter(ifc).collect()));
    m.insert("hiddenGuids".into(), strs(list_of(get_o(r, "hiddenGuids"))));
    let tpl = if truthy(get_o(r, "template")) { sval(get_o(r, "template")) } else { String::new() };
    m.insert("template".into(), jstr(&clean_name(&tpl)));
    if matches!(get_o(r, "noSheetRef"), Some(J::Bool(true))) {
        m.insert("noSheetRef".into(), json!(true));
    }
    m.insert("display".into(), clean_display(get_o(r, "display")).json());
    m.insert("regions".into(), J::Array(clean_regions(get_o(r, "regions"))));
    let mut dc = Map::new();
    let choice = get_o(r, "designChoice").filter(|v| v.is_object() || v.is_array());
    let entries: Vec<(String, J)> = match choice {
        Some(J::Object(o)) => js_entries(o).into_iter().map(|(k, v)| (k.clone(), v.clone())).collect(),
        Some(J::Array(a)) => a.iter().enumerate().map(|(i, v)| (i.to_string(), v.clone())).collect(),
        _ => vec![],
    };
    for (k, x) in entries.into_iter().filter(|(k, x)| !k.is_empty() && x.is_string()).take(50) {
        dc.insert(k, x);
    }
    m.insert("designChoice".into(), J::Object(dc));
    for (k, v) in clean_only(get_o(r, "only"), get_o(r, "overall")) {
        m.insert(k, v);
    }
    let has_only = match get_o(r, "only") {
        Some(J::Array(a)) => !a.is_empty(),
        Some(J::String(s)) => !s.is_empty(),
        _ => false,
    };
    if has_only && let Some(J::Array(ax)) = get_o(r, "axis") {
        let nums: Vec<f64> = ax.iter().filter_map(|x| x.as_f64().filter(|v| v.is_finite())).collect();
        if ax.len() == 2 && nums.len() == 2 {
            m.insert("axis".into(), json!([jnum(nums[0]), jnum(nums[1])]));
        }
    }
    J::Object(m)
}

/// `cleanProjected(r)`: the record of an elevation's or a section's own copy.
pub fn clean_projected(r: Option<&J>) -> J {
    let crop = match get_o(r, "crop") {
        Some(J::Array(a)) if a.len() == 4 && a.iter().all(|v| num(Some(v)).is_finite()) => {
            let n: Vec<f64> = a.iter().map(|v| num(Some(v))).collect();
            if n[2] > n[0] && n[3] > n[1] { J::Array(n.iter().map(|x| jnum(*x)).collect()) } else { J::Null }
        }
        _ => J::Null,
    };
    let mut m = Map::new();
    m.insert("detail".into(), jstr(&detail_of(r)));
    m.insert("scale".into(), jnum(js::max(0.0, js::min(10000.0, fin(get_o(r, "scale"), 0.0)))));
    m.insert("crop".into(), crop);
    m.insert("cutPriority".into(), json!(!matches!(get_o(r, "cutPriority"), Some(J::Bool(false)))));
    m.insert("floodLine".into(), json!(!matches!(get_o(r, "floodLine"), Some(J::Bool(false)))));
    m.insert("depthCue".into(), clean_cue(get_o(r, "depthCue")).map_or(J::Null, |c| c.json()));
    m.insert("display".into(), clean_display(get_o(r, "display")).json());
    if let Some(c) = clean_choice(get_o(r, "designChoice")) {
        m.insert("designChoice".into(), c);
    }
    for (k, v) in clean_only(get_o(r, "only"), get_o(r, "overall")) {
        m.insert(k, v);
    }
    J::Object(m)
}

/// `readCopies(w)`: the copies of the project, sorted by name.
pub fn read_copies(w: &mut W) -> R<Vec<J>> {
    let Some(J::Object(ps)) = project_pset(w, CALLOUTS_PSET)? else { return Ok(vec![]) };
    let mut out: Vec<J> = Vec::new();
    for (id, v) in js_entries(&ps) {
        let Some(c) = v.as_str().filter(|s| !s.is_empty()).and_then(|s| serde_json::from_str::<J>(s).ok()).filter(|x| x.is_object()) else {
            continue;
        };
        let id_ok = id.strip_prefix("callout-").is_some_and(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()));
        let Some(cp) = get(&c, "copy").filter(|x| x.is_object() || x.is_array()) else { continue };
        if !id_ok {
            continue;
        }
        let text = |k: &str| if truthy(get(cp, k)) { sval(get(cp, k)) } else { String::new() };
        let (of, base) = (text("of"), text("base"));
        if !is_copy_source(&of) || !is_copy_source(&base) || kind_of(&base) == "callout" {
            continue;
        }
        let mode = match get(cp, "mode").and_then(J::as_str) {
            Some("linked") => "linked",
            Some("dependent") => "dependent",
            _ => "own",
        };
        let range = match mode {
            "own" if projected_kind(&base) => clean_projected(get(&c, "range")),
            "own" => clean_plan_range(get(&c, "range"), kind_of(&base)),
            "dependent" => json!({ "crop": crop_json(crop_of(get_o(get(&c, "range"), "crop"))) }),
            _ => J::Null,
        };
        let name = clean_name(&if get(&c, "name").is_none_or(|n| n.is_null()) { String::new() } else { sval(get(&c, "name")) });
        out.push(json!({ "id": id, "name": if name.is_empty() { id.clone() } else { name }, "of": of, "base": base, "mode": mode, "range": range }));
    }
    out.sort_by(|a, b| {
        js::locale_cmp(&sval(get(a, "name")), &sval(get(b, "name"))).then_with(|| js::locale_cmp(&sval(get(a, "id")), &sval(get(b, "id"))))
    });
    Ok(out)
}

/// `copyRoot(copies, callouts, id, { levels, sections })`: the view a copy draws and how it got there `{ kind, ref, chain }` (the chain's ids, the
/// copy last), or None when a view on the way is gone. `sections` None: any section will do.
pub fn copy_root(copies: &[J], callouts: &[J], id: &str, levels: &HashSet<String>, sections: Option<&HashSet<String>>) -> Option<J> {
    let by_c: HashMap<String, &J> = copies.iter().map(|c| (sval(get(c, "id")), c)).collect();
    let by_o: HashMap<String, &J> = callouts.iter().map(|c| (sval(get(c, "id")), c)).collect();
    let mut chain: Vec<String> = Vec::new();
    let mut key = format!("callout:{id}");
    while chain.len() < 60 {
        let p = parse_view_key(Some(&jstr(&key))).or_else(|| {
            let (k, r) = key.split_once(':')?;
            matches!(k, "elevation" | "section").then(|| json!({ "kind": k, "ref": r }))
        })?;
        let (kind, rf) = (sval(get(&p, "kind")), sval(get(&p, "ref")));
        let chain_json = || strs(chain.clone());
        match kind.as_str() {
            "plan" | "rcp" => return levels.contains(&rf).then(|| json!({ "kind": kind, "ref": rf, "chain": chain_json() })),
            "elevation" => {
                return matches!(rf.as_str(), "north" | "east" | "south" | "west")
                    .then(|| json!({ "kind": "elevation", "ref": rf, "chain": chain_json() }));
            }
            "section" => {
                return sections.is_none_or(|s| s.contains(&rf)).then(|| json!({ "kind": "section", "ref": rf, "chain": chain_json() }));
            }
            _ => {}
        }
        if chain.contains(&rf) {
            return None; // a loop (a file edited by hand)
        }
        chain.insert(0, rf.clone());
        key = if let Some(c) = by_c.get(&rf) {
            sval(get(c, "of"))
        } else if let Some(o) = by_o.get(&rf) {
            sval(get(o, "parent"))
        } else {
            return None;
        };
    }
    None
}

/// `annotationKey(copies, id)`: whose annotations a copy shows: its own (own copy) or, down a chain of linked copies, the first view that has its own.
pub fn annotation_key(copies: &[J], id: &str) -> String {
    let by: HashMap<String, &J> = copies.iter().map(|c| (sval(get(c, "id")), c)).collect();
    let Some(mut cur) = by.get(id).copied() else { return format!("callout:{id}") };
    let mut n = 0;
    while sval(get(cur, "mode")) != "own" {
        n += 1;
        if n > 60 {
            break;
        }
        let of = sval(get(cur, "of"));
        let p = parse_view_key(Some(&jstr(&of)));
        let next = p.as_ref().filter(|p| sval(get(p, "kind")) == "callout").and_then(|p| by.get(&sval(get(p, "ref"))).copied());
        match next {
            Some(nx) => cur = nx,
            None => return of,
        }
    }
    format!("callout:{}", sval(get(cur, "id")))
}

/// `canDepend(key, copies)`: what a dependent view may be made from: a level's plan or ceiling plan, an elevation or a section, or an own copy of one.
pub fn can_depend(key: &str, copies: &[J]) -> bool {
    let p = parse_view_key(Some(&jstr(key)));
    let kind = p.as_ref().map(|p| sval(get(p, "kind"))).unwrap_or_default();
    if kind == "plan" || kind == "rcp" || projected_kind(key) {
        return true;
    }
    kind == "callout"
        && p.as_ref().is_some_and(|p| {
            let r = sval(get(p, "ref"));
            copies.iter().find(|x| sval(get(x, "id")) == r).is_some_and(|c| sval(get(c, "mode")) == "own")
        })
}
