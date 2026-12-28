//! bodies.js (0.17.0): the data side of the body tools that the part crate did not have: body names and display, the shape lock,
//! reference bodies and joins, Combine and Weld use tests, the kernel-free arithmetic of Move and Scale body (rotations, frames,
//! lines, faces, equal gaps) and the stations of a path pattern. DOM-free; a part and a rebuild are JSON like the file's own
//! (a rebuild's `results` Map is an object by feature id; its Sets are answered as lists).

use crate::i18n::{F, has, t};
use crate::js;
use crate::jv;
use crate::re;
use serde_json::{Map, Value, json};

type R<T> = Result<T, String>;
type V3 = [f64; 3];
type Mat3 = [[f64; 3]; 3];

/// `+text` for the digits a body id holds.
fn num_of(s: &str) -> f64 {
    s.trim().parse::<f64>().unwrap_or(if s.trim().is_empty() { 0.0 } else { f64::NAN })
}
/// `Number(v)` for the values a file can hold (a number, a numeric text, a flag, null); anything else is NaN.
fn js_num(v: Option<&Value>) -> f64 {
    match v {
        None => f64::NAN,
        Some(Value::Null) => 0.0,
        Some(Value::Bool(b)) => f64::from(u8::from(*b)),
        Some(Value::String(s)) => {
            let t = js::trim(s);
            if t.is_empty() { 0.0 } else { t.parse::<f64>().unwrap_or(f64::NAN) }
        }
        Some(x) => jv::as_num(Some(x)).unwrap_or(f64::NAN),
    }
}
fn feats(part: &Value) -> &[Value] {
    jv::arr(part.get("features"))
}
fn ftype(f: &Value) -> &str {
    f.get("type").and_then(Value::as_str).unwrap_or("")
}
fn strs_of(v: Option<&Value>) -> Vec<String> {
    jv::arr(v).iter().map(|x| js::string_of(Some(x))).collect()
}
fn opt_num(v: Option<&Value>) -> Option<f64> {
    jv::as_num(v)
}
fn gt(v: Option<&Value>, x: f64) -> bool {
    opt_num(v).is_some_and(|n| n > x)
}
fn num_in(v: Option<&Value>, lo: f64, hi: f64) -> bool {
    jv::finite(v).is_some_and(|x| x >= lo && x <= hi)
}
fn some_feature(part: &Value, f: impl Fn(&Value) -> bool) -> bool {
    feats(part).iter().any(f)
}
fn is_t(f: &Value, ty: &str) -> bool {
    ftype(f) == ty
}
fn flag(f: &Value, k: &str) -> bool {
    matches!(f.get(k), Some(Value::Bool(true)))
}
fn truthy(f: &Value, k: &str) -> bool {
    jv::truthy(f.get(k))
}
/// `linkOf(part, key)` (params-part.js): the link whose target is `key`, or null.
pub fn link_of(part: &Value, key: &str) -> bool {
    part.get("params").is_some_and(|p| jv::truthy(Some(p)))
        && jv::arr(part.get("params").and_then(|p| p.get("links"))).iter().any(|l| jv::is_str(l.get("target"), key))
}

// ---------------------------------------------------------------- Weld, Combine and the other "does the part use" tests
fn weld(f: &Value) -> bool {
    is_t(f, "weld")
}
/// `usesWeldPlugPicked(part)`.
pub fn uses_weld_plug_picked(part: &Value) -> bool {
    some_feature(part, |f| weld(f) && (flag(f, "plug") || flag(f, "picked")))
}
/// `isWeldBody(part, id)`: is this body a weld bead.
pub fn is_weld_body(part: &Value, id: &str) -> bool {
    let first = re::body_features(id).into_iter().next();
    feats(part).iter().find(|f| first.as_deref().is_some_and(|x| jv::is_str(f.get("id"), x))).is_some_and(weld)
}
/// `usesWeldAlong(part)`.
pub fn uses_weld_along(part: &Value) -> bool {
    some_feature(part, |f| weld(f) && f.get("along").is_some())
}
/// `usesWeld(part)`.
pub fn uses_weld(part: &Value) -> bool {
    some_feature(part, weld)
}
/// `usesWeldProcess(part)`.
pub fn uses_weld_process(part: &Value) -> bool {
    some_feature(part, |f| weld(f) && truthy(f, "process"))
}
/// `usesWeldStitch(part)`.
pub fn uses_weld_stitch(part: &Value) -> bool {
    some_feature(part, |f| weld(f) && flag(f, "stitch"))
}
/// `usesWeldPasses(part)`.
pub fn uses_weld_passes(part: &Value) -> bool {
    some_feature(part, |f| weld(f) && gt(f.get("passes"), 1.0))
}
/// `usesWeldSpots(part)`.
pub fn uses_weld_spots(part: &Value) -> bool {
    some_feature(part, |f| weld(f) && flag(f, "spots"))
}
/// `usesWeldSeam(part)`.
pub fn uses_weld_seam(part: &Value) -> bool {
    some_feature(part, |f| weld(f) && flag(f, "seam"))
}
/// `usesWeldProjections(part)`.
pub fn uses_weld_projections(part: &Value) -> bool {
    some_feature(part, |f| weld(f) && flag(f, "projections"))
}
/// `usesWeldFlare(part)`.
pub fn uses_weld_flare(part: &Value) -> bool {
    some_feature(part, |f| weld(f) && flag(f, "flare"))
}
/// `projUses(shape, k)`: which of the numbers a projection weld's shape uses.
pub fn proj_uses(shape: &str, k: &str) -> bool {
    k == "projInto"
        || if k == "projDiameter" {
            shape != "oval"
        } else if k == "projRing" {
            shape == "ring"
        } else {
            shape == "oval"
        }
}
/// `readPick(p)`: a picked edge or sketch line of a Weld step from a file, or None.
pub fn read_pick(p: &Value) -> Option<Value> {
    if !jv::truthy(Some(p)) || !p.is_object() {
        return None;
    }
    if let Some(Value::String(sk)) = p.get("sketch") {
        return match p.get("line") {
            Some(Value::String(l)) if js::len16(sk) <= 64 && js::len16(l) <= 64 => Some(json!({"sketch": sk, "line": l})),
            _ => None,
        };
    }
    let e = p.get("edge").filter(|e| jv::truthy(Some(e)))?;
    let body = p.get("body").and_then(Value::as_str).filter(|b| js::len16(b) <= 200)?;
    let faces = jv::as_arr(e.get("faces")).filter(|f| f.len() == 2 && f.iter().all(|x| x.as_str().is_some_and(|s| js::len16(s) <= 300)))?;
    let at = jv::as_arr(e.get("at")).filter(|a| a.len() == 3 && a.iter().all(|x| jv::finite(Some(x)).is_some()))?;
    let mut edge = json!({"faces": faces, "at": at});
    if let Some(l @ Value::Array(a)) = e.get("lines")
        && a.len() <= 8
        && jv::stringify(l).chars().count() <= 2000
    {
        jv::set(&mut edge, "lines", l.clone());
    }
    Some(json!({"body": body, "edge": edge}))
}

/// `cutGap(f)`: the clearance a Combine cuts with (mm), 0 = none.
pub fn cut_gap(f: Option<&Value>) -> f64 {
    match f {
        Some(f) if is_t(f, "combine") && jv::is_str(f.get("op"), "cut") && gt(f.get("gap"), 0.0) => opt_num(f.get("gap")).unwrap_or(0.0),
        _ => 0.0,
    }
}
/// `sidesOf(f)`: which way is height for an Offset body or a Combine's cut gap, or null.
pub fn sides_of(f: Option<&Value>) -> Value {
    match f {
        Some(f) if f.get("sides").is_some_and(|s| jv::truthy(Some(s))) && (is_t(f, "offsetbody") || cut_gap(Some(f)) > 0.0) => {
            f.get("sides").cloned().unwrap_or(Value::Null)
        }
        _ => Value::Null,
    }
}
/// `usesOffsetSides(part)`.
pub fn uses_offset_sides(part: &Value) -> bool {
    some_feature(part, |f| truthy(f, "sides") && (is_t(f, "offsetbody") || is_t(f, "combine")))
}
/// `usesOffsetBody(part)`.
pub fn uses_offset_body(part: &Value) -> bool {
    some_feature(part, |f| {
        is_t(f, "offsetbody")
            || cut_gap(Some(f)) > 0.0
            || (is_t(f, "combine") && link_of(part, &format!("{}.gap", js::string_of(f.get("id")))))
    })
}

/// `combineMergeLevel(v)`: '' | 'flat' | 'all'.
pub fn combine_merge_level(v: Option<&Value>) -> &'static str {
    match v {
        Some(Value::Bool(true)) => "all",
        Some(Value::String(s)) if s == "all" => "all",
        Some(Value::String(s)) if s == "flat" => "flat",
        _ => "",
    }
}
/// `combineOpts(f)`: { tol, merge, each } (tol as the file holds it when it is above 0, else 0).
pub fn combine_opts(f: Option<&Value>) -> (Value, &'static str, bool) {
    let o = f.filter(|f| is_t(f, "combine")).and_then(|f| f.get("opts")).filter(|o| jv::truthy(Some(o)) && o.is_object());
    let tol = o.and_then(|o| o.get("tol")).filter(|t| js_num(Some(t)) > 0.0).cloned().unwrap_or_else(|| jv::num(0.0));
    (tol, combine_merge_level(o.and_then(|o| o.get("merge"))), o.is_some_and(|o| flag(o, "each")))
}
/// `sharedFaces(f)`.
pub fn shared_faces(f: Option<&Value>) -> &'static str {
    match f {
        Some(f) if is_t(f, "combine") && jv::is_str(f.get("shared"), "surface") => "surface",
        Some(f) if is_t(f, "combine") && jv::is_str(f.get("shared"), "identical") => "identical",
        _ => "",
    }
}
/// `usesCombineOpts(part)`.
pub fn uses_combine_opts(part: &Value) -> bool {
    some_feature(part, |f| {
        let o = combine_opts(Some(f));
        js_num(Some(&o.0)) > 0.0 || !o.1.is_empty() || o.2
    })
}
/// `usesFlatMerge(part)`.
pub fn uses_flat_merge(part: &Value) -> bool {
    some_feature(part, |f| combine_opts(Some(f)).1 == "flat")
}
/// `combineTolMax(size)`: the largest tolerance a Combine may take for bodies this big.
pub fn combine_tol_max(size: f64) -> f64 {
    js::max(1e-9, 0.01 * size)
}
/// `cleanCombineOpts(o)`: the options as the file writes them, or null when nothing is set.
pub fn clean_combine_opts(o: Option<&Value>) -> Value {
    let mut out = Map::new();
    let truthy_o = o.filter(|x| jv::truthy(Some(x)));
    if let Some(tol) = truthy_o.and_then(|o| o.get("tol")).filter(|t| js_num(Some(t)) > 0.0) {
        out.insert("tol".into(), tol.clone());
    }
    match combine_merge_level(truthy_o.and_then(|o| o.get("merge"))) {
        "all" => {
            out.insert("merge".into(), Value::Bool(true));
        }
        "flat" => {
            out.insert("merge".into(), Value::String("flat".into()));
        }
        _ => {}
    }
    if truthy_o.is_some_and(|o| flag(o, "each")) {
        out.insert("each".into(), Value::Bool(true));
    }
    if out.is_empty() { Value::Null } else { Value::Object(out) }
}
/// `combineTargets(f)`: every target of a Combine, the main one first (no repeats).
pub fn combine_targets(f: Option<&Value>) -> Vec<String> {
    let Some(f) = f.filter(|f| is_t(f, "combine") && truthy(f, "target")) else { return Vec::new() };
    let mut out = vec![js::string_of(f.get("target"))];
    for x in jv::arr(f.get("targets")) {
        let s = js::string_of(Some(x));
        if !out.contains(&s) {
            out.push(s);
        }
    }
    out
}
/// `keptOriginalId(f, target)`.
pub fn kept_original_id(f: &Value, target: &str) -> String {
    format!("{target}@{}#1", js::string_of(f.get("id")))
}
/// `usesCombineTargets(part)`.
pub fn uses_combine_targets(part: &Value) -> bool {
    some_feature(part, |f| is_t(f, "combine") && (flag(f, "keepTarget") || !jv::arr(f.get("targets")).is_empty()))
}
/// `newOriginals(before, after)`: the originals `after` leaves that `before` did not.
pub fn new_originals(before: Option<&Value>, after: Option<&Value>) -> Vec<String> {
    match after {
        Some(a) if flag(a, "keepTarget") => {
            let was: Vec<String> = if before.is_some_and(|b| flag(b, "keepTarget")) { combine_targets(before) } else { Vec::new() };
            combine_targets(after).into_iter().filter(|id| !was.contains(id)).collect()
        }
        _ => Vec::new(),
    }
}
/// `usesWebDraft(part)` (MW.1478).
pub fn uses_web_draft(part: &Value) -> bool {
    some_feature(part, |f| is_t(f, "web") && gt(f.get("draft"), 0.0))
}
/// `canKeepRemoved(f)` (MW.680).
pub fn can_keep_removed(f: Option<&Value>) -> bool {
    f.is_some_and(|f| (is_t(f, "extrude") || is_t(f, "revolve") || is_t(f, "combine")) && jv::is_str(f.get("op"), "cut"))
}
/// `keepsRemoved(f)`.
pub fn keeps_removed(f: Option<&Value>) -> bool {
    f.is_some_and(|f| flag(f, "keepRemoved")) && can_keep_removed(f)
}
/// `usesKeepRemoved(part)`.
pub fn uses_keep_removed(part: &Value) -> bool {
    some_feature(part, |f| keeps_removed(Some(f)))
}
macro_rules! uses_type {
    ($(#[$m:meta])* $name:ident, $ty:expr) => {
        $(#[$m])*
        pub fn $name(part: &Value) -> bool {
            some_feature(part, |f| is_t(f, $ty))
        }
    };
}
uses_type!(
    /// `usesSeparate(part)` (0.16 MW.1207).
    uses_separate,
    "separate"
);
uses_type!(
    /// `usesBoundaryFill(part)`.
    uses_boundary_fill,
    "boundaryfill"
);
uses_type!(
    /// `usesSlidePocket(part)` (0.15 MW.735).
    uses_slide_pocket,
    "slidepocket"
);
/// `usesSplitPieces(part)`.
pub fn uses_split_pieces(part: &Value) -> bool {
    some_feature(part, |f| {
        is_t(f, "split")
            && (f.get("pieces").and_then(|v| opt_num(Some(v))).is_some_and(|x| x > 1.0)
                || !f.get("connector").is_none_or(|c| c.is_null() || jv::is_str(Some(c), "none")))
    })
}
/// `usesSplitOffset(part)`.
pub fn uses_split_offset(part: &Value) -> bool {
    some_feature(part, |f| is_t(f, "split") && (truthy(f, "offset") || link_of(part, &format!("{}.offset", js::string_of(f.get("id"))))))
}
/// `usesSplitDepth(part)`.
pub fn uses_split_depth(part: &Value) -> bool {
    some_feature(part, |f| is_t(f, "split") && (gt(f.get("depth"), 0.0) || link_of(part, &format!("{}.depth", js::string_of(f.get("id"))))))
}
/// `usesSplit(part)`.
pub fn uses_split(part: &Value) -> bool {
    flag(part, "exportVisibleOnly")
        || some_feature(part, |f| ["split", "separate", "removebody", "envelope", "cells", "web", "panels"].contains(&ftype(f)))
}
/// `usesPathLength(part)`.
pub fn uses_path_length(part: &Value) -> bool {
    some_feature(part, |f| is_t(f, "pathpattern") && jv::is_str(f.get("spacing"), "length"))
}
/// `usesPathChord(part)`.
pub fn uses_path_chord(part: &Value) -> bool {
    some_feature(part, |f| is_t(f, "pathpattern") && jv::is_str(f.get("spacing"), "chord"))
}
/// `usesMoveFrames(part)`.
pub fn uses_move_frames(part: &Value) -> bool {
    some_feature(part, |f| {
        (is_t(f, "scalebody") && truthy(f, "match"))
            || (is_t(f, "movebody")
                && (jv::is_str(f.get("mode"), "frames")
                    || jv::is_str(f.get("mode"), "space")
                    || f.get("align").is_some()
                    || truthy(f, "gap")
                    || truthy(f, "fromFrame")
                    || truthy(f, "toFrame")
                    || truthy(f, "lines")))
    })
}
/// `usesMoveOffset(part)`.
pub fn uses_move_offset(part: &Value) -> bool {
    some_feature(part, |f| is_t(f, "movebody") && truthy(f, "offset"))
}
/// `usesSnapMarks(part)`.
pub fn uses_snap_marks(part: &Value) -> bool {
    some_feature(part, |f| {
        (is_t(f, "movebody") && flag(f, "slide"))
            || ["from", "to"].iter().any(|k| f.get(k).is_some_and(|r| jv::is_str(r.get("kind"), "mark")))
    })
}

// ---------------------------------------------------------------- imported reference bodies (refimport.js, the parts bodies.js reads)
/// `carvedSolids(f)`: the solids of an import marked apart as reference bodies (sorted indexes).
pub fn carved_solids(f: &Value) -> Vec<usize> {
    let op_add = match f.get("op") {
        None => true,
        Some(v) if !jv::truthy(Some(v)) => true,
        Some(v) => jv::is_str(Some(v), "add"),
    };
    if !is_t(f, "import") || !truthy(f, "mesh") || flag(f, "reference") || !op_add {
        return Vec::new();
    }
    let (Some(rs), Some(solids)) = (jv::as_arr(f.get("refSolids")), jv::as_arr(f.get("solids"))) else { return Vec::new() };
    let mut out: Vec<usize> = Vec::new();
    for k in rs {
        if let Some(n) = jv::int(Some(k))
            && n >= 0.0
            && n < solids.len() as f64
            && !out.contains(&(n as usize))
        {
            out.push(n as usize);
        }
    }
    out.sort_unstable();
    out
}
/// `solidId(f, k)`.
pub fn solid_id(f: &Value, k: usize) -> String {
    if k > 0 { format!("{}:{}", js::string_of(f.get("id")), k + 1) } else { js::string_of(f.get("id")) }
}
/// `isReferenceImport(f)`.
pub fn is_reference_import(f: &Value) -> bool {
    is_t(f, "import") && truthy(f, "mesh") && flag(f, "reference") && !truthy(f, "suppressed")
}
/// `usesReferenceImport(part)`.
pub fn uses_reference_import(part: &Value) -> bool {
    some_feature(part, |f| {
        jv::truthy(Some(f)) && is_t(f, "import") && truthy(f, "mesh") && (flag(f, "reference") || !carved_solids(f).is_empty())
    })
}
/// `carvedIds(part)`.
pub fn carved_ids(part: &Value) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for f in feats(part) {
        if jv::truthy(Some(f)) && !truthy(f, "suppressed") {
            for k in carved_solids(f) {
                let id = solid_id(f, k);
                if !out.contains(&id) {
                    out.push(id);
                }
            }
        }
    }
    out
}
/// `importReferenceIds(part)`.
pub fn import_reference_ids(part: &Value) -> Vec<String> {
    let mut out = carved_ids(part);
    for f in feats(part).iter().filter(|f| is_reference_import(f)) {
        let id = js::string_of(f.get("id"));
        if !out.contains(&id) {
            out.push(id);
        }
    }
    out
}

// ---------------------------------------------------------------- body names, hiding, display and the shape lock
/// `BODY_NAME_MAX`.
pub const BODY_NAME_MAX: usize = 1000;
/// `WHOLE_PART`.
pub const WHOLE_PART: &str = "f0";
/// `OPACITY_MIN`.
pub const OPACITY_MIN: f64 = 0.1;
/// `STEP_FADE`.
pub const STEP_FADE: f64 = 0.12;
/// `REF_OPACITY`.
pub const REF_OPACITY: f64 = 0.35;

/// `cleanBodyName(s)`: `String(s ?? '')` without control characters, trimmed, at most 1000 UTF-16 units.
pub fn clean_body_name(v: Option<&Value>) -> String {
    let s = match v {
        None | Some(Value::Null) => String::new(),
        Some(x) => js::string_of(Some(x)),
    };
    let kept: String = s.chars().filter(|c| !matches!(c, '\u{0}'..='\u{1f}' | '\u{7f}')).collect();
    js::slice16(js::trim(&kept), BODY_NAME_MAX)
}
/// `goodOpacity(v)`.
pub fn good_opacity(v: Option<&Value>) -> bool {
    jv::finite(v).is_some_and(|x| x >= OPACITY_MIN && x < 1.0)
}
/// `keeps(e)`: does a bodyInfo entry say anything.
fn keeps(e: &Value) -> bool {
    ["name", "hidden", "nopick", "wire", "ref", "shapeLocked", "material"].iter().any(|k| truthy(e, k)) || e.get("opacity").is_some()
}
fn info_entry<'a>(part: &'a Value, id: &str) -> Option<&'a Value> {
    part.get("bodyInfo").and_then(|b| b.get(id))
}
/// The entry of `id` copied (or `{}`), after `part.bodyInfo || (part.bodyInfo = {})`.
fn open_entry(part: &mut Value, id: &str) -> Map<String, Value> {
    if !part.get("bodyInfo").is_some_and(|b| jv::truthy(Some(b)) && b.is_object()) {
        jv::set(part, "bodyInfo", json!({}));
    }
    info_entry(part, id).and_then(Value::as_object).cloned().unwrap_or_default()
}
/// Write the entry back (or drop it when empty) and drop an empty `bodyInfo`.
fn close_entry(part: &mut Value, id: &str, e: Map<String, Value>) {
    let e = Value::Object(e);
    if let Some(Value::Object(info)) = part.get_mut("bodyInfo") {
        if keeps(&e) {
            info.insert(id.to_string(), e);
        } else {
            info.remove(id);
        }
    }
    drop_empty_info(part);
}
fn drop_empty_info(part: &mut Value) {
    if part.get("bodyInfo").and_then(Value::as_object).is_some_and(Map::is_empty) {
        jv::del(part, "bodyInfo");
    }
}
/// `setBodyName(part, id, name)`: set (or clear, with '') a body's name in place.
pub fn set_body_name(part: &mut Value, id: &str, name: Option<&Value>) {
    let n = clean_body_name(name);
    let mut e = open_entry(part, id);
    if !n.is_empty() && n != auto_body_label(part, id) {
        e.insert("name".into(), Value::String(n));
    } else {
        e.remove("name");
    }
    close_entry(part, id, e);
}
/// `setBodyMaterial(part, id, material)`: give a body a material of its own, or take it away (null).
pub fn set_body_material(part: &mut Value, id: &str, material: Option<&Value>) {
    let mut e = open_entry(part, id);
    match material.filter(|m| jv::truthy(Some(m))) {
        Some(m) => {
            e.insert("material".into(), m.clone());
        }
        None => {
            e.remove("material");
        }
    }
    close_entry(part, id, e);
}
/// `usesBodyMaterial(part)`.
pub fn uses_body_material(part: &Value) -> bool {
    part.get("bodyInfo").and_then(Value::as_object).is_some_and(|o| o.values().any(|e| truthy(e, "material")))
}
/// `setBodiesHidden(part, ids, hidden)`.
pub fn set_bodies_hidden(part: &mut Value, ids: &[String], hidden: bool) {
    open_entry(part, "");
    for id in ids {
        let mut e = open_entry(part, id);
        if hidden {
            e.insert("hidden".into(), Value::Bool(true));
        } else {
            e.remove("hidden");
        }
        close_entry_keep(part, id, e);
    }
    drop_empty_info(part);
}
/// `close_entry` without dropping an empty `bodyInfo` yet (the loops do that once at the end).
fn close_entry_keep(part: &mut Value, id: &str, e: Map<String, Value>) {
    let e = Value::Object(e);
    if let Some(Value::Object(info)) = part.get_mut("bodyInfo") {
        if keeps(&e) {
            info.insert(id.to_string(), e);
        } else {
            info.remove(id);
        }
    }
}
/// `isBodyHidden(part, id)`.
pub fn is_body_hidden(part: &Value, id: &str) -> bool {
    info_entry(part, id).is_some_and(|e| flag(e, "hidden"))
}
/// `invertHiddenPlan(part, regen, extraIds)` → { show, hide, left, nothing }.
pub fn invert_hidden_plan(part: &Value, regen: Option<&Value>, extra: &[String]) -> Value {
    let mut all: Vec<String> = jv::arr(regen.and_then(|r| r.get("bodies"))).iter().map(|b| js::string_of(b.get("id"))).collect();
    all.extend(extra.iter().cloned());
    let ids: Vec<String> = if regen.is_some_and(|r| truthy(r, "faceBody")) { all.clone() } else { Vec::new() };
    let show: Vec<String> = ids.iter().filter(|id| is_body_hidden(part, id)).cloned().collect();
    let hide: Vec<String> = ids.iter().filter(|id| !is_body_hidden(part, id)).cloned().collect();
    let nothing = show.is_empty() && hide.len() < 2;
    json!({"show": show, "hide": if nothing { Vec::new() } else { hide }, "left": all.len() - ids.len(), "nothing": nothing})
}
/// `invertBodiesHidden(part, plan)`.
pub fn invert_bodies_hidden(part: &mut Value, plan: &Value) {
    set_bodies_hidden(part, &strs_of(plan.get("hide")), true);
    set_bodies_hidden(part, &strs_of(plan.get("show")), false);
}
/// `setBodyDisplay(part, id, key, value)`: one display field of a body (or WHOLE_PART) in place.
pub fn set_body_display(part: &mut Value, id: &str, key: &str, value: Option<&Value>) {
    let mut e = open_entry(part, id);
    if key == "opacity" {
        match value.and_then(Value::as_f64).filter(|v| *v < 1.0) {
            Some(v) => {
                e.insert("opacity".into(), jv::num(js::max(OPACITY_MIN, js::round(v * 100.0) / 100.0)));
            }
            None => {
                e.remove("opacity");
            }
        }
    } else if key == "nopick" || key == "wire" {
        if jv::truthy(value) {
            e.insert(key.into(), Value::Bool(true));
        } else {
            e.remove(key);
        }
    }
    close_entry(part, id, e);
}
/// `bodiesListed(regen)`.
pub fn bodies_listed(regen: Option<&Value>) -> bool {
    let bs = jv::arr(regen.and_then(|r| r.get("bodies")));
    bs.len() >= 2 || bs.iter().any(|b| truthy(b, "colour") || truthy(b, "name"))
}
/// `displayIds(regen)`.
pub fn display_ids(regen: Option<&Value>) -> Vec<String> {
    if !bodies_listed(regen) {
        return vec![WHOLE_PART.to_string()];
    }
    match regen {
        Some(r) if truthy(r, "faceBody") || truthy(r, "importFaceBody") => {
            jv::arr(r.get("bodies")).iter().map(|b| js::string_of(b.get("id"))).collect()
        }
        _ => Vec::new(),
    }
}
/// `hasDisplay(e)`.
pub fn has_display(e: Option<&Value>) -> bool {
    e.is_some_and(|e| e.get("opacity").is_some() || flag(e, "nopick") || flag(e, "wire"))
}
/// `resetBodyDisplay(part, ids)`.
pub fn reset_body_display(part: &mut Value, ids: &[String]) {
    for id in ids {
        for k in ["opacity", "nopick", "wire"] {
            if info_entry(part, id).is_some_and(|e| jv::truthy(Some(e))) {
                set_body_display(part, id, k, None);
            }
        }
    }
}
/// `stepIds(part, regen, hiddenToo)`.
pub fn step_ids(part: &Value, regen: Option<&Value>, hidden_too: bool) -> Vec<String> {
    if !regen.is_some_and(|r| truthy(r, "faceBody")) {
        return Vec::new();
    }
    jv::arr(regen.and_then(|r| r.get("bodies")))
        .iter()
        .map(|b| js::string_of(b.get("id")))
        .filter(|id| hidden_too || !is_body_hidden(part, id))
        .collect()
}
/// `stepNext(ids, cur, dir, order)`: the id after (dir 1) or before (dir -1) `cur` among `ids`.
pub fn step_next(ids: &[String], cur: Option<&str>, dir: i64, order: &[String]) -> Option<String> {
    let n = ids.len() as i64;
    if n == 0 {
        return None;
    }
    let pick = |list: &[String], at: i64| -> Option<String> { usize::try_from(at).ok().and_then(|i| list.get(i)).cloned() };
    if let Some(i) = cur.and_then(|c| ids.iter().position(|x| x == c)) {
        return pick(ids, (i as i64 + dir + n) % n);
    }
    let Some(at) = cur.and_then(|c| order.iter().position(|x| x == c)) else { return pick(ids, if dir > 0 { 0 } else { n - 1 }) };
    let l = order.len() as i64;
    for k in 1..=l {
        if let Some(id) = pick(order, (at as i64 + dir * k + l * k) % l)
            && ids.contains(&id)
        {
            return Some(id);
        }
    }
    None
}
/// `isShapeLocked(part, id)`.
pub fn is_shape_locked(part: &Value, id: &str) -> bool {
    info_entry(part, id).is_some_and(|e| flag(e, "shapeLocked"))
}
/// `lockedIds(part)`.
pub fn locked_ids(part: &Value) -> Vec<String> {
    part.get("bodyInfo")
        .and_then(Value::as_object)
        .map(|o| o.iter().filter(|(_, e)| flag(e, "shapeLocked")).map(|(k, _)| k.clone()).collect())
        .unwrap_or_default()
}
/// `usesShapeLock(part)`.
pub fn uses_shape_lock(part: &Value) -> bool {
    !locked_ids(part).is_empty()
}
/// `bodyEditable(part, id)`: None = yes, else the key of the reason.
pub fn body_editable(part: &Value, id: &str) -> Option<&'static str> {
    if is_shape_locked(part, id) { Some("bodies.locked.why") } else { None }
}
/// `setShapeLock(part, ids, on)`.
pub fn set_shape_lock(part: &mut Value, ids: &[String], on: bool) {
    open_entry(part, "");
    for id in ids {
        let mut e = open_entry(part, id);
        if on {
            e.insert("shapeLocked".into(), Value::Bool(true));
        } else {
            e.remove("shapeLocked");
        }
        close_entry_keep(part, id, e);
    }
    drop_empty_info(part);
}
/// `setBodyReference(part, ids, on)`.
pub fn set_body_reference(part: &mut Value, ids: &[String], on: bool) {
    open_entry(part, "");
    for id in ids {
        let mut e = open_entry(part, id);
        if on {
            e.insert("ref".into(), Value::Bool(true));
        } else {
            e.remove("ref");
        }
        close_entry_keep(part, id, e);
    }
    drop_empty_info(part);
}
/// `isReferenceBody(part, id)`.
pub fn is_reference_body(part: &Value, id: &str) -> bool {
    info_entry(part, id).is_some_and(|e| flag(e, "ref")) || import_reference_ids(part).iter().any(|x| x == id)
}
/// `usesReferenceBodies(part)`.
pub fn uses_reference_bodies(part: &Value) -> bool {
    part.get("bodyInfo").and_then(Value::as_object).is_some_and(|o| o.values().any(|e| flag(e, "ref"))) || uses_reference_import(part)
}
/// `usesBodies(part)`: anything a version-2 reader would refuse.
pub fn uses_bodies(part: &Value) -> bool {
    part.get("bodyInfo").and_then(Value::as_object).is_some_and(|o| !o.is_empty())
        || some_feature(part, |f| {
            keeps_removed(Some(f))
                || body_label_type(ftype(f))
                || ((is_t(f, "extrude") || is_t(f, "revolve")) && (jv::is_str(f.get("op"), "new") || jv::is_str(f.get("op"), "intersect")))
                || !jv::arr(f.get("bodies")).is_empty()
        })
}
/// Is this feature type one of `BODY_LABELS`?
pub fn body_label_type(ty: &str) -> bool {
    [
        "combine",
        "movebody",
        "scalebody",
        "pathpattern",
        "split",
        "separate",
        "removebody",
        "offsetbody",
        "envelope",
        "cells",
        "web",
        "panels",
        "weld",
        "slidepocket",
        "boundaryfill",
    ]
    .contains(&ty)
}

/// `copyTargetLook(part, f, ids, regen)`: the kept originals take the target's material, lock, see-through state and face colors.
pub fn copy_target_look(part: &mut Value, f: &Value, ids: &[String], regen: Option<&Value>) {
    for target in ids {
        let to = kept_original_id(f, target);
        let from = info_entry(part, target).cloned();
        if let Some(from) = from.filter(|x| jv::truthy(Some(x)))
            && info_entry(part, &to).is_none_or(|x| !jv::truthy(Some(x)))
        {
            let mut e = Map::new();
            for k in ["material", "shapeLocked", "opacity", "ref"] {
                if let Some(v) = from.get(k) {
                    e.insert(k.into(), v.clone());
                }
            }
            if !e.is_empty()
                && let Some(Value::Object(info)) = part.get_mut("bodyInfo")
            {
                info.insert(to.clone(), Value::Object(e));
            }
        }
        let colors = jv::arr(part.get("faceColors")).to_vec();
        if !colors.is_empty()
            && let Some(r) = regen.filter(|r| truthy(r, "faces") && truthy(r, "faceBody"))
        {
            let fb = jv::arr(r.get("faceBody"));
            let names: Vec<String> = jv::arr(r.get("faces"))
                .iter()
                .enumerate()
                .filter(|(i, _)| fb.get(*i).is_some_and(|b| jv::is_str(Some(b), target)))
                .map(|(_, x)| js::string_of(x.get("name")))
                .collect();
            let fid = js::string_of(f.get("id"));
            let mut more: Vec<Value> = Vec::new();
            for c in colors.iter().filter(|c| names.contains(&js::string_of(c.get("name")))) {
                let mut c2 = c.clone();
                jv::set(&mut c2, "name", Value::String(format!("{}@{fid}#1", js::string_of(c.get("name")))));
                let nm = js::string_of(c2.get("name"));
                if !colors.iter().any(|x| js::string_of(x.get("name")) == nm) {
                    more.push(c2);
                }
            }
            if !more.is_empty() {
                let mut all = colors.clone();
                all.extend(more);
                jv::set(part, "faceColors", Value::Array(all));
            }
        }
    }
}

// ---------------------------------------------------------------- the shape of a body and what a rebuild says about bodies
fn faces_of_body(regen: &Value, id: &str) -> (usize, Vec<String>) {
    let fb = jv::arr(regen.get("faceBody"));
    let faces = jv::arr(regen.get("faces"));
    let mut n = 0;
    let mut names = Vec::new();
    for (i, x) in fb.iter().enumerate() {
        if jv::is_str(Some(x), id) {
            n += 1;
            if let Some(f) = faces.get(i).filter(|f| jv::truthy(Some(f))) {
                names.push(js::string_of(f.get("name")));
            }
        }
    }
    (n, names)
}
fn cmp_print(a: &[f64; 3], b: &[f64; 3]) -> std::cmp::Ordering {
    let d = [a[0] - b[0], a[2] - b[2], a[1] - b[1]];
    let v = d.iter().copied().find(|x| *x != 0.0 && !x.is_nan()).unwrap_or(d[2]);
    if v < 0.0 {
        std::cmp::Ordering::Less
    } else if v > 0.0 {
        std::cmp::Ordering::Greater
    } else {
        std::cmp::Ordering::Equal
    }
}
/// `shapePrint(regen, id)`: a body's shape in numbers that a move as a whole does not change, or null.
pub fn shape_print(regen: Option<&Value>, id: &str) -> Value {
    let Some(regen) = regen else { return Value::Null };
    let Some(b) = jv::arr(regen.get("bodies")).iter().find(|x| jv::is_str(x.get("id"), id)) else { return Value::Null };
    if !truthy(regen, "faceBody") || !truthy(regen, "faces") {
        return Value::Null;
    }
    let (faces, names) = faces_of_body(regen, id);
    let es: Vec<&Value> = jv::arr(regen.get("edges"))
        .iter()
        .filter(|e| {
            truthy(e, "at")
                && jv::as_arr(e.get("faces")).is_some_and(|f| !f.is_empty() && f.iter().all(|n| names.contains(&js::string_of(Some(n)))))
        })
        .collect();
    let at = |e: &Value, k: usize| jv::as_num(e.get("at").and_then(|a| a.get(k))).unwrap_or(f64::NAN);
    let cnt = if es.is_empty() { 1.0 } else { es.len() as f64 };
    let mid: Vec<f64> = (0..3).map(|k| es.iter().fold(0.0, |a, e| a + at(e, k)) / cnt).collect();
    let mut edges: Vec<[f64; 3]> = es
        .iter()
        .map(|e| {
            let len = e.get("len").filter(|v| !v.is_null()).and_then(|v| jv::as_num(Some(v))).unwrap_or(0.0);
            let r = e.get("circ").and_then(|c| c.get("r")).filter(|v| !v.is_null()).and_then(|v| jv::as_num(Some(v))).unwrap_or(0.0);
            [len, r, ((at(e, 0) - mid[0]).powi(2) + (at(e, 1) - mid[1]).powi(2) + (at(e, 2) - mid[2]).powi(2)).sqrt()]
        })
        .collect();
    edges.sort_by(cmp_print);
    let bb = |m: &str, k: usize| jv::as_num(b.get("bbox").and_then(|x| x.get(m)).and_then(|a| a.get(k))).unwrap_or(0.0);
    let size =
        ((bb("max", 0) - bb("min", 0)).powi(2) + (bb("max", 1) - bb("min", 1)).powi(2) + (bb("max", 2) - bb("min", 2)).powi(2)).sqrt();
    let mut out = json!({"faces": faces, "edges": edges.iter().map(|e| jv::nums(e)).collect::<Vec<_>>(), "size": size});
    if let Some(v) = b.get("volume") {
        jv::set(&mut out, "volume", v.clone());
    }
    out
}
/// `samePrint(a, b)`: are two prints the same shape.
pub fn same_print(a: &Value, b: &Value) -> bool {
    if a.is_null() || b.is_null() {
        return a == b;
    }
    let (ea, eb) = (jv::arr(a.get("edges")), jv::arr(b.get("edges")));
    if jv::as_num(a.get("faces")) != jv::as_num(b.get("faces")) || ea.len() != eb.len() {
        return false;
    }
    let (va, vb) = (jv::as_num(a.get("volume")).unwrap_or(f64::NAN), jv::as_num(b.get("volume")).unwrap_or(f64::NAN));
    if (va - vb).abs() > 1e-6 * js::max(va.abs(), 1e-9) {
        return false;
    }
    let tol = 1e-6 * js::max(js::max(jv::as_num(a.get("size")).unwrap_or(f64::NAN), jv::as_num(b.get("size")).unwrap_or(f64::NAN)), 1.0);
    let g = |e: &Value, k: usize| jv::as_num(e.get(k)).unwrap_or(f64::NAN);
    let mut used = vec![false; eb.len()];
    let mut from = 0usize;
    for e in ea {
        while from < eb.len() && g(&eb[from], 0) < g(e, 0) - tol {
            from += 1;
        }
        let mut hit: Option<usize> = None;
        let mut j = from;
        while j < eb.len() && g(&eb[j], 0) <= g(e, 0) + tol {
            if !used[j] && (g(&eb[j], 1) - g(e, 1)).abs() <= tol && (g(&eb[j], 2) - g(e, 2)).abs() <= tol {
                hit = Some(j);
                break;
            }
            j += 1;
        }
        match hit {
            Some(j) => used[j] = true,
            None => return false,
        }
    }
    true
}
/// `lockPrints(part, regen)`: the prints of every locked body the rebuild has, by id.
pub fn lock_prints(part: &Value, regen: Option<&Value>) -> Vec<(String, Value)> {
    locked_ids(part)
        .into_iter()
        .map(|id| {
            let p = shape_print(regen, &id);
            (id, p)
        })
        .filter(|(_, p)| jv::truthy(Some(p)))
        .collect()
}
/// `lockBroken(part, regen, prints)`: the first locked body that is gone or another shape, or None.
pub fn lock_broken(part: &Value, regen: Option<&Value>, prints: &[(String, Value)]) -> Option<String> {
    prints.iter().find(|(id, was)| is_shape_locked(part, id) && !same_print(was, &shape_print(regen, id))).map(|(id, _)| id.clone())
}

/// `hiddenGeometry(part, regen, shown, ids)`: what the view hides for these bodies.
pub fn hidden_geometry(part: &Value, regen: Option<&Value>, shown: Option<&str>, ids: Option<&[String]>) -> Value {
    let Some(regen) = regen else { return Value::Null };
    if !(part.get("bodyInfo").is_some_and(|b| jv::truthy(Some(b))) || ids.is_some())
        || !truthy(regen, "faceBody")
        || !truthy(regen, "faces")
    {
        return Value::Null;
    }
    let mut hid: Vec<String> = Vec::new();
    for b in jv::arr(regen.get("bodies")) {
        let id = js::string_of(b.get("id"));
        let keep = Some(id.as_str()) != shown
            && match ids {
                Some(l) => l.contains(&id),
                None => is_body_hidden(part, &id),
            };
        if keep && !hid.contains(&id) {
            hid.push(id);
        }
    }
    if hid.is_empty() {
        return Value::Null;
    }
    let faces_list = jv::arr(regen.get("faces"));
    let mut faces: Vec<usize> = Vec::new();
    let mut names: Vec<String> = Vec::new();
    for (i, b) in jv::arr(regen.get("faceBody")).iter().enumerate() {
        if hid.contains(&js::string_of(Some(b))) {
            faces.push(i);
            if let Some(f) = faces_list.get(i).filter(|f| jv::truthy(Some(f))) {
                names.push(js::string_of(f.get("name")));
            }
        }
    }
    let edges: Vec<usize> = jv::arr(regen.get("edges"))
        .iter()
        .enumerate()
        .filter(|(_, e)| {
            jv::as_arr(e.get("faces")).is_some_and(|f| !f.is_empty() && f.iter().all(|n| names.contains(&js::string_of(Some(n)))))
        })
        .map(|(i, _)| i)
        .collect();
    json!({"faces": faces, "edges": edges, "bodies": hid})
}
/// `bodyEdgeSet(regen, under)`: the exact edges of the body under the pointer, or null.
pub fn body_edge_set(regen: Option<&Value>, under: Option<&Value>) -> Value {
    let (Some(regen), Some(under)) = (regen, under.filter(|u| jv::truthy(Some(u)))) else { return Value::Null };
    if !truthy(regen, "faceBody") || !truthy(regen, "faces") || !truthy(regen, "edges") {
        return Value::Null;
    }
    let fb = jv::arr(regen.get("faceBody"));
    let faces = jv::arr(regen.get("faces"));
    let regen_edges = jv::arr(regen.get("edges"));
    let mut names: Vec<(String, String)> = Vec::new();
    for (i, b) in fb.iter().enumerate() {
        if jv::truthy(Some(b))
            && let Some(f) = faces.get(i).filter(|f| jv::truthy(Some(f)))
        {
            let n = js::string_of(f.get("name"));
            let body = js::string_of(Some(b));
            match names.iter_mut().find(|x| x.0 == n) {
                Some(x) => x.1 = body,
                None => names.push((n, body)),
            }
        }
    }
    let body_of = |n: &str| names.iter().find(|x| x.0 == n).map(|x| x.1.clone());
    let mut edges: Vec<(String, Vec<usize>)> = Vec::new();
    for (i, e) in regen_edges.iter().enumerate() {
        for n in jv::arr(e.get("faces")) {
            let Some(b) = body_of(&js::string_of(Some(n))) else { continue };
            match edges.iter_mut().find(|x| x.0 == b) {
                Some(x) => {
                    if !x.1.contains(&i) {
                        x.1.push(i);
                    }
                }
                None => edges.push((b, vec![i])),
            }
        }
    }
    if edges.len() < 2 {
        return Value::Null;
    }
    let mut body: Option<String> = under
        .get("face")
        .and_then(|f| jv::as_num(Some(f)))
        .and_then(|i| fb.get(i as usize))
        .filter(|b| jv::truthy(Some(b)))
        .map(|b| js::string_of(Some(b)));
    if body.is_none()
        && let Some(i) = under.get("edge").and_then(|e| jv::as_num(Some(e)))
    {
        body = regen_edges
            .get(i as usize)
            .and_then(|e| jv::as_arr(e.get("faces")))
            .and_then(|fs| fs.iter().filter_map(|n| body_of(&js::string_of(Some(n)))).next());
    }
    match body.and_then(|b| edges.iter().find(|x| x.0 == b).map(|x| (b.clone(), x.1.clone()))) {
        Some((key, es)) => json!({"key": key, "edges": es}),
        None => Value::Null,
    }
}
/// `bodyLook(part, regen, focus)`: how the view shows the bodies now.
pub fn body_look(part: &Value, regen: Option<&Value>, focus: Option<&str>) -> Value {
    if focus.is_none() && !part.get("bodyInfo").is_some_and(|b| jv::truthy(Some(b))) {
        return Value::Null;
    }
    let ref_ids: Vec<String> = if regen.is_some_and(|r| truthy(r, "faceBody")) { reference_ids(part, regen) } else { Vec::new() };
    let refs = !ref_ids.is_empty();
    if !bodies_listed(regen) && !refs {
        let e = info_entry(part, WHOLE_PART);
        if !has_display(e) {
            return Value::Null;
        }
        let e = e.cloned().unwrap_or(Value::Null);
        let clear = if e.get("opacity").is_some() { vec![json!({"opacity": e["opacity"], "faces": Value::Null})] } else { Vec::new() };
        return json!({"clear": clear, "nopick": if truthy(&e, "nopick") { json!("all") } else { Value::Null }, "noEdges": Value::Null, "wire": if truthy(&e, "wire") { json!("all") } else { Value::Null }});
    }
    let Some(regen) = regen else { return Value::Null };
    let fb_v =
        regen.get("faceBody").filter(|v| jv::truthy(Some(v))).or_else(|| regen.get("importFaceBody").filter(|v| jv::truthy(Some(v))));
    let Some(fb_v) = fb_v else { return Value::Null };
    if !truthy(regen, "faces") {
        return Value::Null;
    }
    let fb = jv::arr(Some(fb_v));
    // (opacity, tint, nopick, wire) of every body
    let of = |id: &str| -> (f64, bool, bool, bool) {
        let e = info_entry(part, id).cloned().unwrap_or(Value::Null);
        let eo = e.get("opacity").and_then(|v| jv::as_num(Some(v))).unwrap_or(1.0);
        let hidden = flag(&e, "hidden");
        match focus {
            None if ref_ids.iter().any(|x| x == id) => (js::min(eo, REF_OPACITY), true, flag(&e, "nopick"), flag(&e, "wire") && !hidden),
            None => (eo, false, flag(&e, "nopick"), flag(&e, "wire") && !hidden),
            Some(f) if f == id => (1.0, false, false, flag(&e, "wire")),
            Some(_) => (STEP_FADE, false, true, flag(&e, "wire") && !hidden),
        }
    };
    let looks: Vec<(String, (f64, bool, bool, bool))> = jv::arr(regen.get("bodies"))
        .iter()
        .map(|b| js::string_of(b.get("id")))
        .map(|id| {
            let l = of(&id);
            (id, l)
        })
        .collect();
    let faces_list = jv::arr(regen.get("faces"));
    let mut clear: Vec<(f64, Vec<usize>)> = Vec::new();
    let mut tinted: Vec<(f64, Vec<usize>)> = Vec::new();
    let mut nopick: Vec<usize> = Vec::new();
    let mut names: Vec<String> = Vec::new();
    let mut wire: Vec<usize> = Vec::new();
    for (i, b) in fb.iter().enumerate() {
        let id = js::string_of(Some(b));
        let Some((_, l)) = looks.iter().rev().find(|x| x.0 == id).or_else(|| looks.iter().find(|x| x.0 == id)) else { continue };
        let l = *l;
        if l.0 < 1.0 {
            let into = if l.1 { &mut tinted } else { &mut clear };
            match into.iter_mut().find(|x| x.0 == l.0) {
                Some(x) => x.1.push(i),
                None => into.push((l.0, vec![i])),
            }
        }
        if l.2 {
            nopick.push(i);
            if let Some(f) = faces_list.get(i).filter(|f| jv::truthy(Some(f))) {
                names.push(js::string_of(f.get("name")));
            }
        }
        if l.3 {
            wire.push(i);
        }
    }
    if clear.is_empty() && tinted.is_empty() && nopick.is_empty() && wire.is_empty() {
        return Value::Null;
    }
    let no_edges: Vec<usize> = jv::arr(regen.get("edges"))
        .iter()
        .enumerate()
        .filter(|(_, e)| {
            jv::as_arr(e.get("faces")).is_some_and(|f| !f.is_empty() && f.iter().all(|n| names.contains(&js::string_of(Some(n)))))
        })
        .map(|(i, _)| i)
        .collect();
    let mut list: Vec<Value> = clear.iter().map(|(o, f)| json!({"opacity": o, "faces": f})).collect();
    list.extend(tinted.iter().map(|(o, f)| json!({"opacity": o, "faces": f, "tint": true})));
    let opt = |v: Vec<usize>| if v.is_empty() { Value::Null } else { json!(v) };
    json!({"clear": list, "nopick": opt(nopick), "noEdges": opt(no_edges), "wire": opt(wire)})
}

/// `bodyJoins(part, regen)`: where the rebuild made one body out of several.
pub fn body_joins(part: &Value, regen: Option<&Value>) -> Vec<Value> {
    const NOT_A_JOIN: [&str; 13] = [
        "boundaryfill",
        "slidepocket",
        "offsetbody",
        "removebody",
        "split",
        "separate",
        "cells",
        "movebody",
        "scalebody",
        "envelope",
        "web",
        "panels",
        "weld",
    ];
    let mut out: Vec<Value> = Vec::new();
    let mut before: Vec<String> = Vec::new();
    let Some(regen) = regen else { return out };
    for f in feats(part) {
        let fid = js::string_of(f.get("id"));
        let Some(r) = regen.get("results").and_then(|m| m.get(&fid)).filter(|r| jv::truthy(Some(r))) else { continue };
        if !jv::is_str(r.get("status"), "ok") {
            continue;
        }
        let Some(rb) = jv::as_arr(r.get("bodies")) else { continue };
        let rb_ids: Vec<String> = rb.iter().map(|x| js::string_of(Some(x))).collect();
        if is_t(f, "combine") {
            if jv::is_str(f.get("op"), "join") && truthy(f, "target") {
                let mut from = combine_targets(Some(f));
                from.extend(strs_of(f.get("tools")));
                out.push(json!({"feature": fid, "into": f.get("target").cloned().unwrap_or(Value::Null), "from": from}));
            }
        } else if !NOT_A_JOIN.contains(&ftype(f)) {
            let mut taken: Vec<(Option<String>, Vec<String>)> = Vec::new();
            for id in before.iter().filter(|id| !rb_ids.contains(id)) {
                let maker = format!("{}.", re::body_features(id).into_iter().next().unwrap_or_else(|| "undefined".into()));
                let fb = jv::arr(regen.get("faceBody"));
                let i = jv::arr(regen.get("faces")).iter().enumerate().position(|(k, x)| {
                    js::string_of(x.get("name")).starts_with(&maker) && !fb.get(k).is_some_and(|b| jv::is_str(Some(b), id))
                });
                let into = i.and_then(|i| fb.get(i)).map(|b| js::string_of(Some(b)));
                match taken.iter_mut().find(|x| x.0 == into) {
                    Some(x) => x.1.push(id.clone()),
                    None => taken.push((into, vec![id.clone()])),
                }
            }
            for (into, from) in taken {
                let list = match &into {
                    Some(i) => std::iter::once(i.clone()).chain(from).collect::<Vec<_>>(),
                    None => from,
                };
                out.push(json!({"feature": fid, "into": into, "from": list}));
            }
        }
        before = rb_ids;
    }
    out
}
/// `mixedJoins(part, regen)`: the joins of a reference body with a normal one.
pub fn mixed_joins(part: &Value, regen: Option<&Value>) -> Vec<Value> {
    if !uses_reference_bodies(part) {
        return Vec::new();
    }
    body_joins(part, regen)
        .into_iter()
        .filter(|j| {
            let from = strs_of(j.get("from"));
            from.iter().any(|id| is_reference_body(part, id)) && !from.iter().all(|id| is_reference_body(part, id))
        })
        .collect()
}
/// `referenceIds(part, regen)`: the built bodies that count as reference bodies.
pub fn reference_ids(part: &Value, regen: Option<&Value>) -> Vec<String> {
    if !uses_reference_bodies(part) {
        return Vec::new();
    }
    let normal: Vec<Option<String>> =
        mixed_joins(part, regen).iter().map(|j| j.get("into").and_then(Value::as_str).map(str::to_string)).collect();
    jv::arr(regen.and_then(|r| r.get("bodies")))
        .iter()
        .map(|b| js::string_of(b.get("id")))
        .filter(|id| is_reference_body(part, id) && !normal.contains(&Some(id.clone())))
        .collect()
}
/// `joinedWith(part, regen, id)`: a body and every body that was joined into it.
pub fn joined_with(part: &Value, regen: Option<&Value>, id: &str) -> Vec<String> {
    let mut out = vec![id.to_string()];
    let joins = body_joins(part, regen);
    let mut grew = true;
    while grew {
        grew = false;
        for j in &joins {
            if j.get("into").and_then(Value::as_str).is_some_and(|i| out.iter().any(|x| x == i)) {
                for x in strs_of(j.get("from")) {
                    if !out.contains(&x) {
                        out.push(x);
                        grew = true;
                    }
                }
            }
        }
    }
    out
}

// ---------------------------------------------------------------- body labels (the language catalog's words)
const CHANNEL_WORDS: [(&str, &str); 2] = [("hardware.body.channel", "{name} channel"), ("hardware.body.channel_lid", "{name} lid")];
/// `channelWords(key, vars)` (cable-path-words.js): the language's string, else the English above.
fn channel_words(key: &str, name: &str) -> String {
    if has(key) {
        return t(key, &[("name", F::S(name.to_string()))]);
    }
    match CHANNEL_WORDS.iter().find(|x| x.0 == key) {
        Some((_, text)) => text.replace("{name}", name),
        None => t(key, &[("name", F::S(name.to_string()))]),
    }
}
/// `panelWords(f, n, block)` (0.14 MW.427): the name of a board of Panels from a body.
pub fn panel_words(f: &Value, n: &str, block: &str) -> String {
    let steps = jv::arr(f.get("steps"));
    let k = steps.iter().position(|s| js::string_of(s.get("n")) == n);
    let nn = num_of(n);
    if nn == 0.0 {
        return t("model.bodies.panel_inside", &[("name", F::S(block.to_string()))]);
    }
    let Some(k) = k else { return t("model.bodies.panel_n", &[("i", F::S(n.to_string()))]) };
    match steps.get(k).and_then(|s| s.get("name")).filter(|x| jv::truthy(Some(x))) {
        Some(name) => js::string_of(Some(name)),
        None => t("model.bodies.panel_n", &[("i", F::N((k + 1) as f64))]),
    }
}
/// `(f\d+)(:\d+)?((@f\d+#\d+)*)` over the whole id: (feature, copy number, copy chain with the position of each link).
fn parse_body_id(id: &str) -> Option<(String, Option<String>, String)> {
    let b = id.as_bytes();
    let digits = |from: usize| b.get(from..).map_or(0, |r| r.iter().take_while(|c| c.is_ascii_digit()).count());
    if b.first() != Some(&b'f') {
        return None;
    }
    let n = digits(1);
    if n == 0 {
        return None;
    }
    let mut at = 1 + n;
    let feature = id.get(0..at)?.to_string();
    let mut copy = None;
    if b.get(at) == Some(&b':') {
        let m = digits(at + 1);
        if m > 0 {
            copy = Some(id.get(at + 1..at + 1 + m)?.to_string());
            at += 1 + m;
        }
    }
    let chain = id.get(at..)?;
    let cb = chain.as_bytes();
    let mut p = 0;
    while p < cb.len() {
        if cb.get(p) != Some(&b'@') || cb.get(p + 1) != Some(&b'f') {
            return None;
        }
        let d1 = cb.get(p + 2..).map_or(0, |r| r.iter().take_while(|c| c.is_ascii_digit()).count());
        if d1 == 0 || cb.get(p + 2 + d1) != Some(&b'#') {
            return None;
        }
        let d2 = cb.get(p + 3 + d1..).map_or(0, |r| r.iter().take_while(|c| c.is_ascii_digit()).count());
        if d2 == 0 {
            return None;
        }
        p += 3 + d1 + d2;
    }
    Some((feature, copy, chain.to_string()))
}
fn feature_by_id<'a>(part: &'a Value, fid: &str) -> Option<&'a Value> {
    feats(part).iter().find(|f| jv::is_str(f.get("id"), fid))
}
/// `bodyLabel(part, id)`: a body in words.
pub fn body_label(part: &Value, id: &str) -> String {
    match info_entry(part, id).and_then(|e| e.get("name")).filter(|n| jv::truthy(Some(n))) {
        Some(n) => js::string_of(Some(n)),
        None => auto_body_label(part, id),
    }
}
/// `autoBodyLabel(part, id)`: the body's name from the features that made it.
pub fn auto_body_label(part: &Value, id: &str) -> String {
    let nm = |fid: &str| -> String {
        match feature_by_id(part, fid).and_then(|f| f.get("name")).filter(|n| jv::truthy(Some(n))) {
            Some(n) => js::string_of(Some(n)),
            None => t("model.bodies.deleted_feature", &[]),
        }
    };
    let Some((feat, copy, chain)) = parse_body_id(id) else { return id.to_string() };
    if chain.is_empty() {
        let fe = feature_by_id(part, &feat);
        if let Some(fe) = fe
            && is_t(fe, "import")
            && let Some(solids) = jv::as_arr(fe.get("solids"))
        {
            let k = copy.as_deref().map_or(0.0, |c| num_of(c) - 1.0);
            let sd = if k >= 0.0 { solids.get(k as usize) } else { None };
            if let Some(name) = sd.and_then(|s| s.get("name")).filter(|n| jv::truthy(Some(n))) {
                return js::string_of(Some(name));
            }
        }
        if let Some(hw) = fe.filter(|f| is_t(f, "hardware")) {
            let hname = js::string_of(hw.get("name"));
            if jv::is_str(hw.get("kind"), "clamp") && flag(hw, "standoff") {
                let key = if copy.is_some() { "hardware.body.standoff_plate" } else { "hardware.body.strap" };
                return t(key, &[("name", F::S(hname))]);
            }
            if jv::is_str(hw.get("kind"), "cablechannel") && jv::is_str(hw.get("fitting"), "path") {
                let k = copy.as_deref().map_or(1.0, num_of);
                let per = if matches!(hw.get("lid"), Some(Value::Bool(false))) { 1.0 } else { 2.0 };
                let piece = f64::ceil(k / per);
                let s =
                    channel_words(if per == 2.0 && k % 2.0 == 0.0 { "hardware.body.channel_lid" } else { "hardware.body.channel" }, &hname);
                return if piece > 1.0 { format!("{s} ({})", js::num_str(piece)) } else { s };
            }
        }
        if let (Some(c), Some(dw)) = (copy.as_deref(), fe)
            && is_t(dw, "split")
        {
            return t("model.bodies.dowel_n", &[("i", F::S(c.to_string()))]);
        }
    }
    let kept = keeps_removed(feature_by_id(part, &feat));
    let mut s = if kept { t("model.bodies.removed", &[("name", F::S(nm(&feat)))]) } else { nm(&feat) };
    if let Some(c) = &copy {
        s.push_str(&format!(" ({c})"));
    }
    // the links of the chain, each `@f<digits>#<digits>`, with where it begins in the chain
    let mut p = 0usize;
    let cb = chain.as_bytes();
    while p < cb.len() {
        let d1 = cb[p + 2..].iter().take_while(|c| c.is_ascii_digit()).count();
        let d2 = cb[p + 3 + d1..].iter().take_while(|c| c.is_ascii_digit()).count();
        let (kf, kn) = (&chain[p + 1..p + 2 + d1], &chain[p + 3 + d1..p + 3 + d1 + d2]);
        let index = p;
        p += 3 + d1 + d2;
        let mk = feature_by_id(part, kf);
        if let Some(mk) = mk {
            if is_t(mk, "combine") && flag(mk, "keepTarget") && kn == "1" {
                // `id.slice(0, id.length - m[3].length + k.index)`
                let cut = id.len() - chain.len() + index;
                s = t("model.bodies.original_of", &[("name", F::S(body_label(part, id.get(..cut).unwrap_or(""))))]);
                continue;
            }
            if is_t(mk, "panels") {
                s = panel_words(mk, kn, &s);
                continue;
            }
            if is_t(mk, "separate") {
                s.push_str(&t("model.bodies.separate_n", &[("i", F::S(kn.to_string())), ("name", F::S(nm(kf)))]));
                continue;
            }
        }
        let add = match mk {
            Some(mk) if is_t(mk, "cells") => t("model.bodies.cell_n", &[("i", F::S(kn.to_string())), ("name", F::S(nm(kf)))]),
            Some(mk) if is_t(mk, "split") => {
                if mk.get("tool").is_some_and(|tl| jv::truthy(Some(tl)) && jv::is_str(tl.get("kind"), "sketch"))
                    || gt(mk.get("pieces"), 1.0)
                {
                    t("model.bodies.piece_n", &[("i", F::S(kn.to_string())), ("name", F::S(nm(kf)))])
                } else {
                    t(if kn == "1" { "model.bodies.piece_positive" } else { "model.bodies.piece_negative" }, &[("name", F::S(nm(kf)))])
                }
            }
            _ => t("model.bodies.copy_of", &[("i", F::S(kn.to_string())), ("name", F::S(nm(kf)))]),
        };
        s.push_str(&add);
    }
    s
}

// ---------------------------------------------------------------- dependsOn
fn feature_refs(s: &str) -> Vec<String> {
    re::body_features(s)
}
/// `moveRefDeps(v, out)` (0.14 MW.183): the features the frames and lines of a Move body name (face names, sketches, reference features).
pub fn move_ref_deps(v: Option<&Value>, out: &mut Vec<String>) {
    let mut add = |x: String| {
        if !out.contains(&x) {
            out.push(x);
        }
    };
    let Some(v) = v.filter(|v| jv::truthy(Some(v)) && (v.is_object() || v.is_array())) else { return };
    if let Value::Array(a) = v {
        for x in a {
            move_ref_deps(Some(x), out);
        }
        return;
    }
    let mut add2 = |s: String| add(s);
    if (jv::is_str(v.get("kind"), "ref") || jv::is_str(v.get("kind"), "axis")) && truthy(v, "feature") {
        add2(js::string_of(v.get("feature")));
    }
    if truthy(v, "sketch") {
        add2(js::string_of(v.get("sketch")));
    }
    let mut names: Vec<String> = strs_of(v.get("faces").filter(|f| f.is_array()));
    if let Some(Value::String(n)) = v.get("name") {
        names.push(n.clone());
    }
    for n in names {
        for k in feature_refs(&n) {
            add2(k);
        }
    }
    let mut inner: Vec<Value> = Vec::new();
    if let Value::Object(o) = v {
        for x in o.values() {
            if jv::truthy(Some(x)) && (x.is_object() || x.is_array()) {
                inner.push(x.clone());
            }
        }
    }
    for x in &inner {
        move_ref_deps(Some(x), out);
    }
}
/// `bodiesDeps(f)`: the feature ids the body fields of a feature depend on.
pub fn bodies_deps_full(f: &Value) -> Vec<String> {
    let mut d: Vec<String> = Vec::new();
    let mut add = |d: &mut Vec<String>, x: String| {
        if !d.contains(&x) {
            d.push(x);
        }
    };
    let ty = ftype(f);
    if ty == "weld" {
        if let Some(a) = jv::as_arr(f.get("along")) {
            for x in a {
                add(&mut d, js::string_of(x.get("sketch")));
            }
        }
        if flag(f, "projections") && truthy(f, "projSketch") {
            add(&mut d, js::string_of(f.get("projSketch")));
        }
        if flag(f, "plug") && truthy(f, "studSketch") {
            add(&mut d, js::string_of(f.get("studSketch")));
        }
        if flag(f, "picked") {
            for p in jv::arr(f.get("picks")) {
                if truthy(p, "sketch") {
                    add(&mut d, js::string_of(p.get("sketch")));
                } else if crate::readers::good_body(p.get("body")) {
                    for x in re::body_features(&js::string_of(p.get("body"))) {
                        add(&mut d, x);
                    }
                }
            }
        }
    }
    let mut ids: Vec<&Value> = Vec::new();
    ids.extend(jv::arr(f.get("bodies")));
    ids.extend(jv::arr(f.get("tools")));
    if let Some(Value::String(_)) = f.get("target") {
        ids.extend(f.get("target"));
    }
    if ty == "combine" {
        ids.extend(jv::arr(f.get("targets")));
    }
    if body_label_type(ty) || ty == "lpattern" || ty == "cpattern" {
        for b in ids {
            if crate::readers::good_body(Some(b)) {
                for x in re::body_features(&js::string_of(Some(b))) {
                    add(&mut d, x);
                }
            }
        }
    }
    let tools: Vec<&Value> = match ty {
        "split" => f.get("tool").into_iter().collect(),
        "cells" | "boundaryfill" => jv::arr(f.get("planes")).iter().collect(),
        _ => Vec::new(),
    };
    for tool in tools {
        if !jv::truthy(Some(tool)) || !tool.is_object() {
            continue;
        }
        let kind = tool.get("kind").and_then(Value::as_str);
        if kind == Some("ref") {
            add(&mut d, js::string_of(tool.get("feature")));
        }
        if kind == Some("sketch") {
            add(&mut d, js::string_of(tool.get("sketch")));
        }
        if kind == Some("face") {
            add(&mut d, js::string_of(tool.get("feature")));
            let name =
                tool.get("name").map(|n| if jv::truthy(Some(n)) { js::string_of(Some(n)) } else { String::new() }).unwrap_or_default();
            for k in re::body_features(&name) {
                add(&mut d, k);
            }
        }
    }
    let mut mv: Vec<String> = Vec::new();
    if ty == "slidepocket" {
        let dir = f.get("dir");
        let pick = match dir {
            Some(x) if jv::is_str(x.get("kind"), "face") => x.get("face"),
            Some(x) if jv::is_str(x.get("kind"), "edge") => x.get("edge"),
            other => other,
        };
        move_ref_deps(Some(&Value::Array(vec![pick.cloned().unwrap_or(Value::Null)])), &mut mv);
    }
    if let Some(r) = f.get("sides").and_then(|s| s.get("ref")) {
        move_ref_deps(Some(r), &mut mv);
    }
    if ty == "movebody" {
        let edge = if jv::is_str(f.get("mode"), "space") { f.get("edge").cloned().unwrap_or(Value::Null) } else { Value::Null };
        let list = Value::Array(vec![
            f.get("fromFrame").cloned().unwrap_or(Value::Null),
            f.get("toFrame").cloned().unwrap_or(Value::Null),
            f.get("lines").cloned().unwrap_or(Value::Null),
            edge,
        ]);
        move_ref_deps(Some(&list), &mut mv);
    }
    if ty == "scalebody" {
        let list = Value::Array(vec![f.get("match").cloned().unwrap_or(Value::Null), f.get("fixed").cloned().unwrap_or(Value::Null)]);
        move_ref_deps(Some(&list), &mut mv);
    }
    for x in mv {
        add(&mut d, x);
    }
    if ty == "movebody" || ty == "scalebody" {
        for k in ["axis", "from", "to", "point"] {
            let Some(r) = f.get(k).filter(|r| jv::truthy(Some(r)) && r.is_object()) else { continue };
            let kind = r.get("kind").and_then(Value::as_str);
            if matches!(kind, Some("ref" | "axis")) {
                add(&mut d, js::string_of(r.get("feature")));
            }
            if matches!(kind, Some("line" | "sketch")) {
                add(&mut d, js::string_of(r.get("sketch")));
            }
            if kind == Some("mark") {
                let mut mk: Vec<String> = Vec::new();
                move_ref_deps(
                    Some(&Value::Array(vec![r.get("edge").cloned().unwrap_or(Value::Null), r.get("face").cloned().unwrap_or(Value::Null)])),
                    &mut mk,
                );
                for x in mk {
                    add(&mut d, x);
                }
                for b in jv::arr(r.get("bodies")) {
                    for x in re::body_features(&js::string_of(Some(b))) {
                        add(&mut d, x);
                    }
                }
            }
            if kind == Some("vertex")
                && let Some(e) = r.get("edge").filter(|e| jv::truthy(Some(e)))
                && let Some(fs) = jv::as_arr(e.get("faces"))
            {
                for n in fs {
                    for x in re::body_features(&js::string_of(Some(n))) {
                        add(&mut d, x);
                    }
                }
            }
        }
    }
    d
}

// ---------------------------------------------------------------- arithmetic shared with the tests (kernel-free)
fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn len(a: V3) -> f64 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}
fn mul(a: V3, s: f64) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
/// `scaleAbout(c, sx, sy, sz)`: column-major 4 x 4 of p -> c + diag(sx, sy, sz)(p - c).
pub fn scale_about(c: V3, sx: f64, sy: f64, sz: f64) -> [f64; 16] {
    [sx, 0.0, 0.0, 0.0, 0.0, sy, 0.0, 0.0, 0.0, 0.0, sz, 0.0, c[0] * (1.0 - sx), c[1] * (1.0 - sy), c[2] * (1.0 - sz), 1.0]
}
/// `axisRotation(k, ang)`: 3 x 3 rotation (rows) about unit axis k by `ang` radians.
pub fn axis_rotation(k: V3, ang: f64) -> Mat3 {
    let (c, s) = (ang.cos(), ang.sin());
    let t = 1.0 - c;
    let [x, y, z] = k;
    [
        [t * x * x + c, t * x * y - s * z, t * x * z + s * y],
        [t * x * y + s * z, t * y * y + c, t * y * z - s * x],
        [t * x * z - s * y, t * y * z + s * x, t * z * z + c],
    ]
}
/// `minimalRotation(a, b, perp)`: the 3 x 3 rotation (rows) taking unit a to unit b by the smallest turn.
pub fn minimal_rotation(a: V3, b: V3, perp: Option<V3>) -> Mat3 {
    let v = cross(a, b);
    let c = dot(a, b);
    let s = len(v);
    let (k, ang);
    if s < 1e-12 {
        if c > 0.0 {
            return [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        }
        let p = perp.unwrap_or_else(|| if a[0].abs() < 0.9 { cross(a, [1.0, 0.0, 0.0]) } else { cross(a, [0.0, 1.0, 0.0]) });
        k = mul(p, 1.0 / len(p));
        ang = std::f64::consts::PI;
    } else {
        k = mul(v, 1.0 / s);
        ang = s.atan2(c);
    }
    axis_rotation(k, ang)
}
/// `mat3Mul(A, B)`.
pub fn mat3_mul(a: &Mat3, b: &Mat3) -> Mat3 {
    let mut o = [[0.0; 3]; 3];
    for (i, r) in a.iter().enumerate() {
        for j in 0..3 {
            o[i][j] = r[0] * b[0][j] + r[1] * b[1][j] + r[2] * b[2][j];
        }
    }
    o
}
/// `mat3Apply(A, v)`.
pub fn mat3_apply(a: &Mat3, v: V3) -> V3 {
    [dot(a[0], v), dot(a[1], v), dot(a[2], v)]
}
/// `rigid(R, c, t)`: column-major 4 x 4 of p -> R(p - c) + c + t.
pub fn rigid(r: &Mat3, c: V3, t: V3) -> [f64; 16] {
    let o = add(sub(c, mat3_apply(r, c)), t);
    [r[0][0], r[1][0], r[2][0], 0.0, r[0][1], r[1][1], r[2][1], 0.0, r[0][2], r[1][2], r[2][2], 0.0, o[0], o[1], o[2], 1.0]
}
/// A right-handed frame: origin and the three unit axes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame3 {
    pub o: V3,
    pub x: V3,
    pub y: V3,
    pub z: V3,
}
/// `frameFromVectors(o, xv, yv)`: null when they are in line or of no length.
pub fn frame_from_vectors(o: V3, xv: V3, yv: V3) -> Option<Frame3> {
    let (lx, ly) = (len(xv), len(yv));
    if !(lx > 1e-9) || !(ly > 1e-9) {
        return None;
    }
    let x = mul(xv, 1.0 / lx);
    let v = mul(yv, 1.0 / ly);
    let z0 = cross(x, v);
    let s = len(z0);
    if !(s > 1e-6) {
        return None;
    }
    let z = mul(z0, 1.0 / s);
    Some(Frame3 { o, x, y: cross(z, x), z })
}
/// `frameRotation(F)`: the columns of a frame as a 3 x 3 rotation (rows).
pub fn frame_rotation(f: &Frame3) -> Mat3 {
    [[f.x[0], f.y[0], f.z[0]], [f.x[1], f.y[1], f.z[1]], [f.x[2], f.y[2], f.z[2]]]
}
fn transpose(m: &Mat3) -> Mat3 {
    let mut o = [[0.0; 3]; 3];
    for (i, r) in o.iter_mut().enumerate() {
        for (j, x) in r.iter_mut().enumerate() {
            *x = m[j][i];
        }
    }
    o
}
/// `frameMatrix(from, to, offset, turn)`: target * offset * turn * inverse(source), column-major 4 x 4.
pub fn frame_matrix(from: &Frame3, to: &Frame3, offset: V3, turn: V3) -> [f64; 16] {
    let rot = |k: V3, deg: f64| -> Mat3 {
        let mut m = axis_rotation(k, deg * (std::f64::consts::PI / 180.0));
        for r in m.iter_mut() {
            for v in r.iter_mut() {
                if (*v - js::round(*v)).abs() < 1e-15 {
                    *v = js::round(*v);
                }
            }
        }
        m
    };
    let tt = mat3_mul(&rot([0.0, 0.0, 1.0], turn[2]), &mat3_mul(&rot([0.0, 1.0, 0.0], turn[1]), &rot([1.0, 0.0, 0.0], turn[0])));
    let to_r = frame_rotation(to);
    let m = mat3_mul(&to_r, &mat3_mul(&tt, &transpose(&frame_rotation(from))));
    rigid(&m, from.o, add(sub(to.o, from.o), mat3_apply(&to_r, offset)))
}
/// A line: a point on it and a unit direction.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Line3 {
    pub o: V3,
    pub d: V3,
}
/// `lineMatrix(a, b, flip, about)`: line a onto line b.
pub fn line_matrix(a: &Line3, b: &Line3, flip: bool, about: Option<V3>) -> [f64; 16] {
    let o = match about {
        Some(ab) => add(a.o, mul(a.d, dot(sub(ab, a.o), a.d))),
        None => a.o,
    };
    let want = if (dot(a.d, b.d) < 0.0) != flip { mul(b.d, -1.0) } else { b.d };
    let rm = minimal_rotation(a.d, want, None);
    let w = sub(b.o, o);
    rigid(&rm, o, sub(w, mul(b.d, dot(w, b.d))))
}
/// `faceMatrix(a, b, flip, gap)`: face onto face (`a`, `b` = { o, n, center }).
pub fn face_matrix(a_o: V3, a_n: V3, a_center: Option<V3>, b_o: V3, b_n: V3, flip: bool, gap: f64) -> [f64; 16] {
    let n = mul(b_n, 1.0 / len(b_n));
    let an = mul(a_n, 1.0 / len(a_n));
    let p = cross(an, if an[0].abs() < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] });
    let perp = mul(p, 1.0 / len(p));
    let rm = minimal_rotation(an, if flip { n } else { mul(n, -1.0) }, Some(perp));
    let c = a_center.unwrap_or(a_o);
    rigid(&rm, c, mul(n, dot(sub(b_o, c), n) + gap))
}
/// `edgeOntoPlane(e, p, gap, R)`: a straight edge laid onto a flat face or plane; Err in words as `R.fail` throws.
pub fn edge_onto_plane(ea: V3, eb: V3, po: V3, pn: V3, gap: f64) -> R<[f64; 16]> {
    let v = sub(eb, ea);
    let lv = len(v);
    let ln = len(pn);
    if !(lv > 1e-9) {
        return Err(t("model.bodies.line.no_length", &[]));
    }
    if !(ln > 1e-12) {
        return Err(t("model.bodies.edgeface.no_plane", &[]));
    }
    let d = mul(v, 1.0 / lv);
    let n = mul(pn, 1.0 / ln);
    let s = dot(d, n);
    if s.abs() > 1.0 - 1e-9 {
        return Err(t("model.bodies.edgeface.square", &[]));
    }
    let m = mul(add(ea, eb), 0.5);
    let rm = if s.abs() < 1e-12 {
        [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]
    } else {
        let w = sub(d, mul(n, s));
        minimal_rotation(d, mul(w, 1.0 / len(w)), None)
    };
    let h = dot(sub(m, po), n);
    let side = if h < -1e-9 { -1.0 } else { 1.0 };
    Ok(rigid(&rm, m, mul(n, side * (if gap.is_nan() || gap == 0.0 { 0.0 } else { gap }) - h)))
}
/// `scaleCentre(c, fixed)`: the centre a scale turns about.
pub fn scale_centre(c: V3, fixed: Option<(V3, V3)>) -> V3 {
    match fixed {
        Some((n, o)) => sub(c, mul(n, dot(sub(c, o), n))),
        None => c,
    }
}
/// `spaceShifts(items)`: equal gaps; items `(id, lo, hi)`. → (gap, shifts by id in the order first, last, the middle ones).
pub fn space_shifts(items: &[(String, f64, f64)]) -> (f64, Vec<(String, f64)>) {
    let mut s: Vec<&(String, f64, f64)> = items.iter().collect();
    s.sort_by(|a, b| {
        let d = [(a.1 + a.2) - (b.1 + b.2), a.1 - b.1];
        let v = d.iter().copied().find(|x| *x != 0.0 && !x.is_nan()).unwrap_or(d[1]);
        v.partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal)
    });
    let n = s.len();
    let (Some(&first), Some(&last)) = (s.first(), s.last()) else { return (f64::NAN, Vec::new()) };
    let mid = s.get(1..n.saturating_sub(1)).unwrap_or(&[]);
    let gap = (last.1 - first.2 - mid.iter().fold(0.0, |a, x| a + (x.2 - x.1))) / (n as f64 - 1.0);
    let mut shifts: Vec<(String, f64)> = vec![(first.0.clone(), 0.0), (last.0.clone(), 0.0)];
    let mut at = first.2;
    for x in mid {
        shifts.push((x.0.clone(), at + gap - x.1));
        at += gap + (x.2 - x.1);
    }
    (gap, shifts)
}
/// `alongX(d)`: the turn that carries direction d onto +X, column-major 4 x 4.
pub fn along_x(d: V3) -> [f64; 16] {
    rigid(&minimal_rotation(mul(d, 1.0 / len(d)), [1.0, 0.0, 0.0], None), [0.0; 3], [0.0; 3])
}
/// `unmove(M, p)`: the inverse of a rigid column-major 4 x 4 applied to a point.
pub fn unmove(m: &[f64; 16], p: V3) -> V3 {
    let q = [p[0] - m[12], p[1] - m[13], p[2] - m[14]];
    [m[0] * q[0] + m[1] * q[1] + m[2] * q[2], m[4] * q[0] + m[5] * q[1] + m[6] * q[2], m[8] * q[0] + m[9] * q[1] + m[10] * q[2]]
}
/// `withOffset(f, M4)` (0.16 MW.1498).
pub fn with_offset(f: &Value, m4: &[f64; 16]) -> [f64; 16] {
    let mut out = *m4;
    if !truthy(f, "offset") || jv::is_str(f.get("mode"), "translate") || jv::is_str(f.get("mode"), "space") {
        return out;
    }
    for (k, o) in out.iter_mut().skip(12).take(3).enumerate() {
        *o += jv::as_num(f.get("offset").and_then(|a| a.get(k))).unwrap_or(f64::NAN);
    }
    out
}

/// What `R.edge(ref)` etc. answer for the matching and the frames: kept as plain values here, the page's part is not ported.
pub struct Size {
    pub kind: &'static str,
    pub v: f64,
    pub d: Option<V3>,
    pub names: Vec<String>,
}
/// `chordStations({ L, s0, closed, count, d, dir, room, pointAt })`: stations spaced by the STRAIGHT distance d between neighboring
/// copies' points; Err in words.
#[allow(clippy::too_many_arguments)]
pub fn chord_stations(
    l: f64,
    s0: f64,
    closed: bool,
    count: usize,
    d: f64,
    dir: f64,
    room: f64,
    point_at: &dyn Fn(f64) -> V3,
) -> R<Vec<f64>> {
    if !(d > 0.0) || !d.is_finite() {
        return Err(t("model.bodies.path.chord_zero", &[]));
    }
    let at = |w: f64| -> f64 {
        let s = s0 + dir * w;
        if closed { ((s % l) + l) % l } else { js::max(0.0, js::min(l, s)) }
    };
    let dist = |p: V3, w: f64| -> f64 {
        let q = point_at(at(w));
        ((q[0] - p[0]).powi(2) + (q[1] - p[1]).powi(2) + (q[2] - p[2]).powi(2)).sqrt()
    };
    let step = l / 2000.0;
    let tol = 1e-9 * js::max(1.0, l);
    let reach = d - 1e-9 * js::max(1.0, d);
    let mut out = vec![s0];
    let mut walked = 0.0;
    let fixed6 = |x: f64| num_of(&js::to_fixed(x, 6));
    while out.len() < count {
        let p = point_at(at(walked));
        let mut lo = walked;
        let mut hi: Option<f64> = None;
        while lo < room - tol {
            let w = js::min(room, lo + step);
            if dist(p, w) >= reach {
                hi = Some(w);
                break;
            }
            lo = w;
        }
        if let Some(mut h) = hi {
            let mut k = 0;
            while k < 60 && h - lo > tol {
                let m = (lo + h) / 2.0;
                if dist(p, m) >= d {
                    h = m;
                } else {
                    lo = m;
                }
                k += 1;
            }
            hi = Some(h);
        }
        if hi.is_none() && !closed && d * (count as f64 - 1.0) > room * (1.0 + 1e-9) {
            return Err(t(
                "model.bodies.path.too_short",
                &[
                    ("count", F::N(count as f64)),
                    ("d", F::N(fixed6(d))),
                    ("need", F::N(fixed6(d * (count as f64 - 1.0)))),
                    ("left", F::N(fixed6(room))),
                ],
            ));
        }
        if hi.is_none() || (closed && hi.is_some_and(|h| h >= l - tol)) {
            return Err(if closed {
                t(
                    "model.bodies.path.chord_round",
                    &[("count", F::N(count as f64)), ("d", F::N(fixed6(d))), ("fit", F::N(out.len() as f64))],
                )
            } else {
                t(
                    "model.bodies.path.chord_short",
                    &[("count", F::N(count as f64)), ("d", F::N(fixed6(d))), ("left", F::N(fixed6(room))), ("fit", F::N(out.len() as f64))],
                )
            });
        }
        walked = hi.unwrap_or(walked);
        out.push(at(walked));
    }
    Ok(out)
}

/// `pathStations({ L, s0, closed, count, spacing, d, reverse, pointAt })`: where the instances of a path pattern sit, along a path of
/// total length L, the seed's own spot at arc length s0. → arc lengths (instance 0 = the seed), or Err in words.
#[allow(clippy::too_many_arguments)]
pub fn path_stations(
    l: f64,
    s0: f64,
    closed: bool,
    count: f64,
    spacing: &str,
    d: f64,
    reverse: bool,
    point_at: &dyn Fn(f64) -> V3,
) -> R<Vec<f64>> {
    let dir = if reverse { -1.0 } else { 1.0 };
    let room = if closed {
        l
    } else if dir > 0.0 {
        l - s0
    } else {
        s0
    };
    let fixed6 = |x: f64| num_of(&js::to_fixed(x, 6));
    if count < 2.0 {
        return if spacing == "length" { Err(t("model.bodies.path.length_count", &[])) } else { Ok(vec![s0]) };
    }
    if spacing == "chord" {
        return chord_stations(l, s0, closed, count as usize, d, dir, room, point_at);
    }
    let step;
    if spacing == "equal" {
        if !closed && room <= 1e-9 * js::max(1.0, l) {
            return Err(if dir > 0.0 { t("model.bodies.path.seed_at_end", &[]) } else { t("model.bodies.path.seed_at_start", &[]) });
        }
        step = if closed { l / count } else { room / (count - 1.0) };
    } else if spacing == "length" {
        if !(d > 0.0) || !d.is_finite() {
            return Err(t("model.bodies.path.length_zero", &[]));
        }
        let tol = 1e-9 * js::max(1.0, l);
        if closed {
            if d > l + tol {
                return Err(t("model.bodies.path.length_long", &[("d", F::N(fixed6(d))), ("L", F::N(fixed6(l)))]));
            }
            if d >= l - tol {
                return Err(t("model.bodies.path.length_round", &[("L", F::N(fixed6(l)))]));
            }
        } else if d > room + tol {
            return Err(if room < l - tol {
                t("model.bodies.path.length_long_left", &[("d", F::N(fixed6(d))), ("L", F::N(fixed6(l))), ("left", F::N(fixed6(room)))])
            } else {
                t("model.bodies.path.length_long", &[("d", F::N(fixed6(d))), ("L", F::N(fixed6(l)))])
            });
        }
        step = d / (count - 1.0);
    } else {
        step = d;
        if !closed && step * (count - 1.0) > room * (1.0 + 1e-9) + 1e-9 {
            return Err(t(
                "model.bodies.path.too_short",
                &[
                    ("count", F::N(count)),
                    ("d", F::N(fixed6(d))),
                    ("need", F::N(fixed6(step * (count - 1.0)))),
                    ("left", F::N(fixed6(room))),
                ],
            ));
        }
    }
    let mut out = Vec::new();
    let mut i = 0.0;
    while i < count {
        let mut s = s0 + dir * step * i;
        if closed {
            s = ((s % l) + l) % l;
        }
        out.push(s);
        i += 1.0;
    }
    Ok(out)
}

// ---------------------------------------------------------------- frames, lines and Match size (0.14 MW.183, MW.555)
/// What `R.edge(ref)` answers: its type ('line', 'circle', ...), its ends and (a circle's) axis.
#[derive(Debug, Clone)]
pub struct EdgeG {
    pub ty: String,
    pub a: V3,
    pub b: V3,
    pub axis: Option<Line3>,
}
/// What `R.face(ref)` answers.
#[derive(Debug, Clone)]
pub struct FaceG {
    pub ty: String,
    pub n: Option<V3>,
    pub at: Option<V3>,
    pub o: Option<V3>,
    pub axis: Option<Line3>,
    pub r: Option<f64>,
}
/// What a kernel (or the page, for the preview) answers with; an `Err` is `R.fail(words)` (it throws in the JS).
pub trait Refs {
    fn point(&self, r: &Value) -> R<V3>;
    fn edge(&self, r: &Value) -> R<EdgeG>;
    fn face(&self, r: &Value) -> R<FaceG>;
    fn dir(&self, r: &Value) -> R<Line3>;
    /// The body a face belongs to (by name), or None.
    fn body_of(&self, name: &str) -> Option<String>;
}
fn bad(key: &str) -> String {
    t(key, &[])
}
fn straight(r: &dyn Refs, v: &Value) -> R<EdgeG> {
    let e = r.edge(v)?;
    if e.ty != "line" {
        return Err(bad("model.bodies.frame.straight"));
    }
    Ok(e)
}
/// `frameOf(ref, R)`: the frame a FrameRef means now.
pub fn frame_of(rf: &Value, r: &dyn Refs) -> R<Frame3> {
    let in_line = || bad("model.bodies.frame.in_line");
    let g = |k: &str| rf.get(k).unwrap_or(&Value::Null);
    match rf.get("kind").and_then(Value::as_str) {
        Some("corner") => {
            let a = straight(r, g("x"))?;
            let b = straight(r, g("y"))?;
            let tol = 1e-6 * js::max(1.0, js::max(len(sub(a.b, a.a)), len(sub(b.b, b.a))));
            for (o, far) in [(a.a, a.b), (a.b, a.a)] {
                for (q, far2) in [(b.a, b.b), (b.b, b.a)] {
                    if len(sub(o, q)) > tol {
                        continue;
                    }
                    return frame_from_vectors(o, sub(far, o), sub(far2, o)).ok_or_else(in_line);
                }
            }
            Err(bad("model.bodies.frame.no_corner"))
        }
        Some("face") => {
            let fc = r.face(g("face"))?;
            let e = straight(r, g("edge"))?;
            let n = match fc.n {
                Some(n) if fc.ty == "plane" => n,
                _ => return Err(bad("model.bodies.frame.flat")),
            };
            let (o, far) = if jv::as_num(rf.get("end")) == Some(1.0) { (e.b, e.a) } else { (e.a, e.b) };
            let n = mul(n, 1.0 / len(n));
            let along = sub(far, o);
            let x = sub(along, mul(n, dot(along, n)));
            if !(len(x) > 1e-6 * js::max(1e-9, len(along))) {
                return Err(in_line());
            }
            frame_from_vectors(o, x, cross(n, x)).ok_or_else(in_line)
        }
        _ => {
            let o = r.point(g("origin"))?;
            let px = r.point(g("x"))?;
            let pxy = r.point(g("xy"))?;
            frame_from_vectors(o, sub(px, o), sub(pxy, o)).ok_or_else(in_line)
        }
    }
}
/// `frameMove(f, R)`: both frames of a frames move and its matrix.
pub fn frame_move(f: &Value, r: &dyn Refs) -> R<(Frame3, Frame3, [f64; 16])> {
    if !truthy(f, "fromFrame") || !truthy(f, "toFrame") {
        return Err(bad("model.bodies.frame.pick_both"));
    }
    let from = frame_of(f.get("fromFrame").unwrap_or(&Value::Null), r)?;
    let to = frame_of(f.get("toFrame").unwrap_or(&Value::Null), r)?;
    let n = |k: &str| if truthy(f, k) { js_num(f.get(k)) } else { 0.0 };
    Ok((from, to, frame_matrix(&from, &to, [n("ox"), n("oy"), n("oz")], [n("rx"), n("ry"), n("rz")])))
}
/// `lineOf(ref, R)`: the line a LineRef means now: a point on it and a unit direction.
pub fn line_of(rf: &Value, r: &dyn Refs) -> R<Line3> {
    let unit = |v: V3| -> R<V3> {
        let l = len(v);
        if !(l > 1e-9) {
            return Err(bad("model.bodies.line.no_length"));
        }
        Ok(mul(v, 1.0 / l))
    };
    match rf.get("kind").and_then(Value::as_str) {
        Some("edge") => {
            let e = r.edge(rf.get("edge").unwrap_or(&Value::Null))?;
            if e.ty == "line" {
                return Ok(Line3 { o: mul(add(e.a, e.b), 0.5), d: unit(sub(e.b, e.a))? });
            }
            match (e.ty.as_str(), e.axis) {
                ("circle", Some(ax)) => Ok(Line3 { o: ax.o, d: unit(ax.d)? }),
                _ => Err(bad("model.bodies.line.curve")),
            }
        }
        Some("round") => {
            let fc = r.face(rf.get("face").unwrap_or(&Value::Null))?;
            match fc.axis {
                Some(ax) if fc.ty == "cylinder" || fc.ty == "cone" => Ok(Line3 { o: ax.o, d: unit(ax.d)? }),
                _ => Err(bad("model.bodies.line.face")),
            }
        }
        _ => {
            let a = r.dir(rf)?;
            Ok(Line3 { o: a.o, d: unit(a.d)? })
        }
    }
}
/// `sizeOf(sp, R)`: the size a SizeRef means now.
pub fn size_of(sp: Option<&Value>, r: &dyn Refs) -> R<Size> {
    let Some(sp) = sp.filter(|x| jv::truthy(Some(x))) else { return Err(bad("model.bodies.match.pick_both")) };
    if truthy(sp, "edge") {
        let e = r.edge(sp.get("edge").unwrap_or(&Value::Null))?;
        if e.ty != "line" {
            return Err(bad("model.bodies.match.straight"));
        }
        let v = sub(e.b, e.a);
        let l = len(v);
        if !(l > 1e-9) {
            return Err(bad("model.bodies.line.no_length"));
        }
        return Ok(Size { kind: "edge", v: l, d: Some(mul(v, 1.0 / l)), names: strs_of(sp.get("edge").and_then(|e| e.get("faces"))) });
    }
    if truthy(sp, "face") {
        let fc = r.face(sp.get("face").unwrap_or(&Value::Null))?;
        if fc.ty != "cylinder" || !fc.r.is_some_and(|x| x > 0.0) {
            return Err(bad("model.bodies.match.round"));
        }
        return Ok(Size {
            kind: "diam",
            v: 2.0 * fc.r.unwrap_or(f64::NAN),
            d: None,
            names: vec![js::string_of(sp.get("face").and_then(|x| x.get("name")))],
        });
    }
    if let Some(fs) = jv::as_arr(sp.get("faces")).filter(|f| f.len() == 2) {
        let p = r.face(&fs[0])?;
        let q = r.face(&fs[1])?;
        let (Some(pn), Some(qn)) = (p.n, q.n) else { return Err(bad("model.bodies.match.flat")) };
        if p.ty != "plane" || q.ty != "plane" {
            return Err(bad("model.bodies.match.flat"));
        }
        let n = mul(pn, 1.0 / len(pn));
        let m = mul(qn, 1.0 / len(qn));
        if len(cross(n, m)) > 1e-6 {
            return Err(bad("model.bodies.match.parallel"));
        }
        let o = |x: &FaceG| x.at.or(x.o).unwrap_or([f64::NAN; 3]);
        let v = dot(sub(o(&q), o(&p)), n).abs();
        if !(v > 1e-9) {
            return Err(bad("model.bodies.match.no_gap"));
        }
        return Ok(Size { kind: "dist", v, d: Some(n), names: fs.iter().map(|x| js::string_of(x.get("name"))).collect() });
    }
    Err(bad("model.bodies.match.pick_both"))
}
/// What `matchScale` answers: the factors, the two sizes and the fixed face's normal and point.
pub struct Matched {
    pub s: V3,
    pub from: f64,
    pub to: f64,
    pub fixed: Option<(V3, V3)>,
}
/// `matchScale(f, R, own)` (0.14 MW.555): Match size.
pub fn match_scale(f: &Value, r: &dyn Refs, own: &[String]) -> R<Matched> {
    let m = f.get("match").filter(|m| jv::truthy(Some(m)));
    let (Some(m), true) = (m, m.is_some_and(|m| truthy(m, "a") && truthy(m, "b"))) else { return Err(bad("model.bodies.match.pick_both")) };
    let a = size_of(m.get("a"), r)?;
    let b = size_of(m.get("b"), r)?;
    if a.kind != b.kind {
        return Err(bad("model.bodies.match.kinds"));
    }
    for n in &a.names {
        match r.body_of(n) {
            Some(id) if own.contains(&id) => {}
            _ => return Err(bad("model.bodies.match.own")),
        }
    }
    for n in &b.names {
        if r.body_of(n).is_some_and(|id| own.contains(&id)) {
            return Err(bad("model.bodies.match.loop"));
        }
    }
    let along = flag(m, "along");
    if along && a.kind == "diam" {
        return Err(bad("model.bodies.match.diam_even"));
    }
    let k = b.v / a.v;
    if !(k > 0.0) || !k.is_finite() {
        return Err(bad("model.brep_bodies.scale.factor_positive"));
    }
    let mut s = [k, k, k];
    if along {
        let d = a.d.unwrap_or([f64::NAN; 3]);
        let Some(i) = (0..3).find(|&j| d[j].abs() > 1.0 - 1e-9) else { return Err(bad("model.bodies.match.axis")) };
        s = [1.0, 1.0, 1.0];
        s[i] = k;
    }
    let mut fixed = None;
    if truthy(f, "fixed") {
        let fc = r.face(f.get("fixed").unwrap_or(&Value::Null))?;
        match fc.n {
            Some(n) if fc.ty == "plane" => fixed = Some((mul(n, 1.0 / len(n)), fc.at.or(fc.o).unwrap_or([f64::NAN; 3]))),
            _ => return Err(bad("model.bodies.match.fixed_flat")),
        }
    }
    Ok(Matched { s, from: a.v, to: b.v, fixed })
}

// ---------------------------------------------------------------- reading what a file holds
/// `badRef()`: a reference in a file that is not one (throws in the JS).
pub fn bad_ref() -> String {
    t("model.bodies.bad_ref", &[])
}
/// `readSketchTool(r, c)`: a sketch as the cutting tool; `ids` = the file's feature ids, `types` = id and type of each.
pub fn read_sketch_tool(r: &Value, ids: &[String], types: &[(String, String)]) -> R<Value> {
    let sk = js::string_of(r.get("sketch"));
    let known = r.get("sketch").is_some() && ids.iter().any(|x| *x == sk);
    if !known || !types.iter().any(|(k, ty)| *k == sk && ty == "sketch") {
        return Err(t("model.bodies.sketch_tool_bad", &[]));
    }
    Ok(json!({"kind": "sketch", "sketch": sk}))
}
/// `readPanelSteps(v)` (0.14 MW.427): the steps of Panels from a body.
pub fn read_panel_steps(v: &[Value]) -> R<Vec<Value>> {
    let mut seen: Vec<f64> = Vec::new();
    let mut out = Vec::new();
    for s in v {
        let n = jv::int(s.get("n")).filter(|n| *n >= 1.0 && *n <= 9999.0 && !seen.contains(n));
        let dir = jv::as_arr(s.get("dir")).filter(|d| d.len() == 3 && d.iter().all(|x| jv::finite(Some(x)).is_some()));
        let d_ok = match s.get("d") {
            Some(Value::Null) => true,
            other => jv::finite(other).is_some(),
        };
        let t_ok = match s.get("t") {
            None | Some(Value::Null) => true,
            other => num_in(other, 1e-6, 1e6),
        };
        let setback = match s.get("setback") {
            None | Some(Value::Null) => json!(0),
            Some(x) => x.clone(),
        };
        let ok = jv::truthy(Some(s))
            && (s.is_object() || s.is_array())
            && n.is_some()
            && dir.is_some()
            && d_ok
            && t_ok
            && num_in(Some(&setback), 0.0, 1e6);
        let dirv = dir.map(|d| v3(d)).unwrap_or([0.0; 3]);
        if !ok || !((len(dirv) - 1.0).abs() < 1e-6) {
            return Err(t("model.bodies.bad_step", &[]));
        }
        let n = n.unwrap_or(0.0);
        seen.push(n);
        let mut o = json!({"n": n, "dir": dir.cloned().unwrap_or_default(), "d": s.get("d").cloned().unwrap_or(Value::Null), "t": s.get("t").cloned().unwrap_or(Value::Null), "setback": setback, "skip": flag(s, "skip")});
        if let Some(Value::String(name)) = s.get("name").filter(|x| jv::truthy(Some(x))) {
            jv::set(&mut o, "name", Value::String(js::slice16(name, 80)));
        }
        out.push(o);
    }
    Ok(out)
}
fn v3(a: &[Value]) -> V3 {
    [jv::as_num(a.first()).unwrap_or(f64::NAN), jv::as_num(a.get(1)).unwrap_or(f64::NAN), jv::as_num(a.get(2)).unwrap_or(f64::NAN)]
}
/// `exportView(part, id)` (MW.1272): the saved view whose bodies an export holds; `id` None = the part's own choice.
pub fn export_view(part: &Value, id: Option<&Value>) -> Value {
    let want = match id {
        None => part.get("exportSavedView"),
        other => other,
    };
    jv::arr(part.get("savedViews")).iter().find(|v| jv::strict_eq(v.get("id"), want)).cloned().unwrap_or(Value::Null)
}
