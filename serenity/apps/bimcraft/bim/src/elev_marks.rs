//! elev-marks.js (MW.712, the JavaScript 0.17.0 `app/elev-marks.js`): marks on doors, windows, walls, services and stair steps in an
//! ELEVATION or a SECTION, with "Tag like this one" and "Tag all untagged" for the view.
//!
//! A mark is kept with the view in the project: set `CadCraft_ViewMarks` on the project, one IfcText per mark ("vmark-<n>", JSON
//! { view, of, el, src, shape, leader, offset }). The rows are read and made here from the rows of that set (`view_marks_of`,
//! `apply_view_marks_rows`, …); the words of a mark come from plan-marks.js (the element's Mark, type name …) and the tag heads from
//! tag-style.js, neither of which is in this tree, so the caller hands them in as [`Words`]. Everything else — what is seen in the
//! view, where each mark stands, the sizes (`mark_paper`), "Tag all untagged" and "Tag like this one" with their nudging — is here.

#![allow(clippy::arithmetic_side_effects, clippy::too_many_arguments)]

use std::collections::{HashMap, HashSet};

use serde_json::{Map, Value as J, json};

use crate::draw::resviews::ELEVATION_DIRS;
use crate::elev_edit::{Frame, is_edit_view, key_eq, view_items_of};
use crate::js::{self, max, min};
use crate::jsv::{get, jnum, num, sval, truthy};
use crate::plan_annos::{MARK_SHAPES, anno_pt};

pub const MARKS_PSET: &str = "CadCraft_ViewMarks";
pub const SERVICE_OF: [&str; 5] = ["duct", "pipe", "terminal", "fixture", "equipment"];
pub const MARK_OF: [&str; 8] = ["door", "window", "wall", "duct", "pipe", "terminal", "fixture", "equipment"];
const MARK_SRC: [&str; 10] = ["mark", "type", "core", "layers", "size", "sys", "full", "flow", "typeflow", "keynote"];
type Pt = [f64; 2];
type R<T> = Result<T, String>;
const _: [(&str, Pt); 4] = ELEVATION_DIRS;

fn list(v: Option<&J>) -> &[J] {
    match v {
        Some(J::Array(a)) => a,
        _ => &[],
    }
}
fn dot(a: Pt, b: Pt) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}
fn or0(v: Option<&J>) -> f64 {
    if truthy(v) { num(v) } else { 0.0 }
}
fn fin(v: Option<&J>) -> bool {
    matches!(v, Some(J::Number(n)) if n.as_f64().is_some_and(f64::is_finite))
}
fn is_pt(v: Option<&J>) -> bool {
    matches!(v, Some(J::Array(a)) if a.len() == 2 && a.iter().all(|x| fin(Some(x))))
}
fn pt(v: Option<&J>) -> Pt {
    match v {
        Some(J::Array(a)) => [num(a.first()), num(a.get(1))],
        _ => [f64::NAN, f64::NAN],
    }
}
fn pj(p: Pt) -> J {
    json!([jnum(p[0]), jnum(p[1])])
}
fn rnd(x: f64) -> J {
    jnum(js::round(x))
}
fn refuse(k: &str) -> String {
    k.to_string()
}
fn merge(base: &J, extra: Vec<(&str, J)>) -> J {
    let mut m: Map<String, J> = base.as_object().cloned().unwrap_or_default();
    for (k, v) in extra {
        m.insert(k.to_string(), v);
    }
    J::Object(m)
}
/// `a || b` over two JSON values as strings (the JavaScript's `o.guid || o.el`).
fn first_text(a: Option<&J>, b: Option<&J>) -> String {
    if truthy(a) { sval(a) } else { sval(b) }
}

pub fn is_run(of: &str) -> bool {
    of == "duct" || of == "pipe"
}
/// MW.1398: a saved 3D view's key.
pub fn key3d(name: &str) -> String {
    format!("3d:{name}")
}
pub fn is_3d_view(k: &str) -> bool {
    let n = k.encode_utf16().count();
    k.starts_with("3d:") && n > 3 && n <= 203
}
pub fn view_kind_of(key: &str) -> &'static str {
    if key.starts_with("section:") {
        "section"
    } else if is_3d_view(key) {
        "3d"
    } else {
        "elevation"
    }
}
/// What tells two marked things apart: the element, and for a stair the step too.
pub fn key_of_marked(o: &J) -> String {
    if get(o, "of").and_then(J::as_str) == Some("step") {
        format!("{}#{}", first_text(get(o, "guid"), get(o, "el")), sval(get(o, "step")))
    } else {
        first_text(get(o, "guid"), get(o, "el"))
    }
}

// plan-marks.js words that decide which words a kind may take
fn service_src(of: &str) -> &'static [&'static str] {
    match of {
        "duct" | "pipe" => &["full", "size", "sys", "keynote"],
        "terminal" => &["typeflow", "type", "flow", "mark", "keynote"],
        _ => &["mark", "type", "keynote"],
    }
}
/// `srcFor(of, src)`.
pub fn src_for(of: &str, src: &str) -> String {
    if SERVICE_OF.contains(&of) {
        let l = service_src(of);
        return if l.contains(&src) { src.to_string() } else { l[0].to_string() };
    }
    if (src == "core" || src == "layers") && of != "wall" {
        return "mark".into();
    }
    if matches!(src, "size" | "sys" | "full" | "flow" | "typeflow") {
        return "mark".into();
    }
    src.to_string()
}
/// `markSrcOf(v)`.
pub fn mark_src_of(v: &str) -> String {
    if MARK_SRC.contains(&v) { v.to_string() } else { "mark".into() }
}
/// `defaultShape(of)`.
pub fn default_shape(of: &str) -> &'static str {
    match of {
        "step" => "none",
        "door" => "circle",
        "window" => "hex",
        _ if SERVICE_OF.contains(&of) => {
            if is_run(of) {
                "none"
            } else if of == "terminal" {
                "circle"
            } else {
                "box"
            }
        }
        _ => "box",
    }
}

/// The words the host supplies: plan-marks.js `markText` and `stepText`, tag-style's head fields.
pub struct Words<'a> {
    /// `markText(mark, { el, of, svc, names })` → the text
    pub mark_text: &'a dyn Fn(&J, &J) -> String,
    /// `stepText(el, mark, units)` → the text
    pub step_text: &'a dyn Fn(&J, &J) -> String,
    /// a door or window tag head of your own reads these fields (`headWords(e)`), or None when there is none
    pub head_fields: &'a dyn Fn(&J) -> Option<J>,
}
/// `textOf(mark, e, ctx)`.
pub fn text_of(words: &Words<'_>, mark: &J, e: Option<&J>, ctx: Option<&J>) -> String {
    let Some(e) = e else { return String::new() };
    if get(e, "of").and_then(J::as_str) == Some("step") {
        return (words.step_text)(get(e, "el").unwrap_or(&J::Null), mark);
    }
    let of = sval(get(e, "of"));
    let svc = if SERVICE_OF.contains(&of.as_str()) { get(e, "el").cloned().unwrap_or(J::Null) } else { J::Null };
    let names = ctx.and_then(|c| get(c, "names")).filter(|n| truthy(Some(n))).cloned().unwrap_or_else(|| json!({}));
    (words.mark_text)(mark, &json!({"el": get(e, "el"), "of": of, "svc": svc, "names": names}))
}

/// elev-mark-items.js `markPaper(text, shape)` → (w, h) in paper mm.
pub fn mark_paper(text: &str, shape: &str) -> (f64, f64) {
    let pt = anno_pt("tag");
    let mm = pt * (25.4 / 72.0);
    let tw = text.encode_utf16().count() as f64 * 0.62 * mm;
    match shape {
        "circle" => {
            let d = max(tw + 0.8 * mm, 2.2 * mm);
            (d, d)
        }
        "hex" => {
            let d = max(tw + 1.2 * mm, 2.4 * mm);
            (d, d * 3f64.sqrt() / 2.0)
        }
        "box" => (tw + mm, 1.8 * mm),
        _ => (tw + 0.2 * mm, 1.2 * mm),
    }
}
/// The box of a mark in view mm: paper size × the view's ratio.
pub fn size_of(text: &str, shape: &str, ratio: f64) -> (f64, f64) {
    let m = mark_paper(text, shape);
    (m.0 * ratio, m.1 * ratio)
}
/// A door's, window's or wall's mark stands on its point; a service's just above it.
pub fn default_view_offset(e: &J, size: (f64, f64)) -> Pt {
    let of = sval(get(e, "of"));
    if of == "step" {
        let side = if truthy(get(e, "side")) { num(get(e, "side")) } else { -1.0 };
        return [js::round(side * (size.0 / 2.0 + size.1 / 4.0)), 0.0];
    }
    if SERVICE_OF.contains(&of.as_str()) { [0.0, js::round(num(get(e, "h")) / 2.0 + size.1)] } else { [0.0, 0.0] }
}
/// `ratioOf(view)`: no scale of its own: sized for 1:100.
pub fn ratio_of(view: Option<&J>) -> f64 {
    match view.and_then(|v| get(v, "scale")) {
        Some(s) if num(Some(s)) > 0.0 => num(Some(s)),
        _ => 100.0,
    }
}

// ---------------------------------------------------------------------------------------------------------------- what is seen
struct Occ {
    guid: String,
    x0: f64,
    x1: f64,
    y0: f64,
    y1: f64,
    near: f64,
}
fn fold_min(v: &[f64]) -> f64 {
    v.iter().fold(f64::INFINITY, |m, x| min(m, *x))
}
fn fold_max(v: &[f64]) -> f64 {
    v.iter().fold(f64::NEG_INFINITY, |m, x| max(m, *x))
}
/// Every wall as a box in the view's plane with the depth of its nearest face: what can hide something behind it.
fn occluders(f: &Frame, snap: &J) -> Vec<Occ> {
    let mut out = Vec::new();
    for w in list(get(snap, "walls")) {
        let (a, b) = (pt(get(w, "a")), pt(get(w, "b")));
        let d = [b[0] - a[0], b[1] - a[1]];
        let l = d[0].hypot(d[1]);
        if l < 1.0 {
            continue;
        }
        let t = or0(get(w, "t"));
        let n = [-d[1] / l * t / 2.0, d[0] / l * t / 2.0];
        let ring = [[a[0] + n[0], a[1] + n[1]], [a[0] - n[0], a[1] - n[1]], [b[0] + n[0], b[1] + n[1]], [b[0] - n[0], b[1] - n[1]]];
        let xs: Vec<f64> = ring.iter().map(|p| dot(*p, f.right)).collect();
        let ds: Vec<f64> = ring.iter().map(|p| dot([p[0] - f.o[0], p[1] - f.o[1]], f.dir)).collect();
        let mut near = fold_min(&ds);
        if f.kind == "section" {
            if fold_max(&ds) <= 0.0 {
                continue;
            }
            near = max(0.0, near);
        }
        let lv = list(get(snap, "levels")).iter().find(|l| key_eq(get(l, "id"), get(w, "storey")));
        let z0 = lv.map_or(0.0, |l| or0(get(l, "elevation"))) + or0(get(w, "baseOffset")) - f.base;
        let h = if truthy(get(w, "height")) {
            num(get(w, "height"))
        } else if truthy(lv.and_then(|l| get(l, "height"))) {
            num(lv.and_then(|l| get(l, "height")))
        } else {
            3000.0
        };
        out.push(Occ { guid: sval(get(w, "guid")), x0: fold_min(&xs), x1: fold_max(&xs), y0: z0, y1: z0 + h, near });
    }
    out
}
fn hidden(occ: &[Occ], x: f64, y: f64, near: f64, own: Option<&str>) -> bool {
    occ.iter().any(|o| {
        Some(o.guid.as_str()) != own && o.near < near - 1.0 && x > o.x0 + 1.0 && x < o.x1 - 1.0 && y > o.y0 + 1.0 && y < o.y1 - 1.0
    })
}
/// The first of the sample points that no nearer wall covers.
fn first_seen(occ: &[Occ], samples: &[Pt], near: f64, own: Option<&str>, bounds: Option<[f64; 4]>) -> Option<Pt> {
    samples
        .iter()
        .find(|[x, y]| bounds.is_none_or(|b| *x >= b[0] && *x <= b[1] && *y >= b[2] && *y <= b[3]) && !hidden(occ, *x, *y, near, own))
        .copied()
}
/// stair-steps.js `stepInView(step, F, levelElevation)` → { x, y, side, depth, far, mid, box }.
pub struct StepView {
    pub x: f64,
    pub y: f64,
    pub side: f64,
    pub depth: f64,
    pub far: f64,
    pub mid: f64,
    pub bx: [f64; 4],
}
pub fn step_in_view(step: &J, f: &Frame, level_elevation: f64) -> StepView {
    let (a, b, into) = (pt(get(step, "a")), pt(get(step, "b")), pt(get(step, "into")));
    let (xa, xb) = (dot(a, f.right), dot(b, f.right));
    let len = (b[0] - a[0]).hypot(b[1] - a[1]);
    let len = if len != 0.0 { len } else { 1.0 };
    let facing = (xb - xa).abs() / len > 0.5;
    let y0 = level_elevation + num(get(step, "z0")) - f.base;
    let y1 = level_elevation + num(get(step, "z1")) - f.base;
    let x = if facing { min(xa, xb) } else { (xa + xb) / 2.0 };
    let up = dot(into, f.right);
    let side = if facing || up > 0.0 { -1.0 } else { 1.0 };
    let poly: Vec<Pt> = list(get(step, "poly")).iter().map(|p| pt(Some(p))).collect();
    let mut xs = vec![xa, xb];
    xs.extend(poly.iter().map(|p| dot(*p, f.right)));
    let depth_of = |p: Pt| dot([p[0] - f.o[0], p[1] - f.o[1]], f.dir);
    let mut ds = vec![depth_of(a), depth_of(b)];
    ds.extend(poly.iter().map(|p| depth_of(*p)));
    StepView {
        x,
        y: (y0 + y1) / 2.0,
        side,
        depth: fold_min(&ds),
        far: fold_max(&ds),
        mid: (xa + xb) / 2.0,
        bx: [fold_min(&xs), y0, fold_max(&xs), y1],
    }
}

/// `seenElements(F, snap, ctx, { bounds })` → [{ guid, of, el, x, y, w, h, … }]. `bounds` = [x0, x1, y0, y1].
pub fn seen_elements(f: &Frame, snap: &J, ctx: &J, bounds: Option<[f64; 4]>) -> Vec<J> {
    let items = view_items_of(f, snap);
    let occ = occluders(f, snap);
    let mut out: Vec<J> = Vec::new();
    let near_of = |guid: &str| occ.iter().find(|o| o.guid == guid).map_or(0.0, |o| o.near);
    let mut wall_el: HashMap<String, &J> = HashMap::new();
    for w in list(get(ctx, "walls")) {
        wall_el.insert(sval(get(w, "guid")), w);
    }
    let mut open_el: HashMap<String, &J> = HashMap::new();
    for o in list(get(ctx, "openings")) {
        open_el.insert(sval(get(o, "guid")), o);
    }
    for o in list(get(&items, "openings")) {
        let own = sval(get(o, "wall"));
        let Some(el) = open_el.get(&sval(get(o, "guid"))) else { continue };
        let (x0, x1, y0, y1) = (num(get(o, "x0")), num(get(o, "x1")), num(get(o, "y0")), num(get(o, "y1")));
        let (mx, my, qx, qy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0, (x1 - x0) / 4.0, (y1 - y0) / 4.0);
        let samples = [[mx, my], [mx - qx, my], [mx + qx, my], [mx, my + qy], [mx, my - qy]];
        if let Some(p) = first_seen(&occ, &samples, near_of(&own), Some(&own), bounds) {
            out.push(json!({"guid": get(o, "guid"), "of": get(o, "kind"), "el": el, "x": jnum(p[0]), "y": jnum(p[1]), "w": jnum(x1 - x0), "h": jnum(y1 - y0)}));
        }
    }
    for it in list(get(&items, "walls")) {
        let guid = sval(get(it, "guid"));
        let Some(el) = wall_el.get(&guid) else { continue };
        if truthy(get(el, "referenceIssue")) {
            continue;
        }
        let (x0, x1, y0, y1) = (num(get(it, "x0")), num(get(it, "x1")), num(get(it, "y0")), num(get(it, "y1")));
        let at = |fx: f64, fy: f64| [x0 + (x1 - x0) * fx, y0 + (y1 - y0) * fy];
        let mut samples = Vec::new();
        for fy in [0.8, 0.5, 0.92, 0.2] {
            for fx in [0.5, 0.3, 0.7, 0.12, 0.88] {
                samples.push(at(fx, fy));
            }
        }
        if let Some(p) = first_seen(&occ, &samples, near_of(&guid), Some(&guid), bounds) {
            out.push(json!({"guid": get(it, "guid"), "of": "wall", "el": el, "x": jnum(p[0]), "y": jnum(p[1]), "w": jnum(x1 - x0), "h": jnum(y1 - y0)}));
        }
    }
    for s in list(get(ctx, "services")) {
        let Some(lv) = list(get(snap, "levels")).iter().find(|l| key_eq(get(l, "id"), get(s, "storey"))) else { continue };
        let mut plan = get(s, "p").cloned().unwrap_or(J::Null);
        let mut z = or0(get(s, "z"));
        let mut length = 2.0 * (if truthy(get(s, "half")) { num(get(s, "half")) } else { 300.0 });
        if is_run(&sval(get(s, "of"))) {
            let pts = list(get(s, "pts"));
            let zs = get(s, "zs");
            let zat = |i: usize| or0(zs.and_then(|a| a.get(i)));
            let mut best = -1.0;
            for i in 0..pts.len().saturating_sub(1) {
                let (a, b) = (pt(pts.get(i)), pt(pts.get(i + 1)));
                let l = (b[0] - a[0]).hypot(b[1] - a[1]);
                if l > best {
                    best = l;
                    plan = pj([(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]);
                    z = (zat(i) + zat(i + 1)) / 2.0;
                    length = l;
                }
            }
        }
        if !is_pt(Some(&plan)) {
            continue;
        }
        let p = pt(Some(&plan));
        let depth = dot([p[0] - f.o[0], p[1] - f.o[1]], f.dir);
        let half = if truthy(get(s, "half")) { num(get(s, "half")) } else { 100.0 };
        if f.kind == "section" && (depth < -half || (f.depth > 0.0 && depth > f.depth + half)) {
            continue;
        }
        let (x, y) = (dot(p, f.right), num(get(lv, "elevation")) + z - f.base);
        if let Some(q) = first_seen(&occ, &[[x, y]], depth - half, None, bounds) {
            out.push(json!({"guid": get(s, "guid"), "of": get(s, "of"), "el": s, "x": jnum(q[0]), "y": jnum(q[1]), "w": jnum(2.0 * half), "h": jnum(2.0 * half), "length": jnum(length)}));
        }
    }
    for st in list(get(ctx, "stairs")) {
        let Some(lv) = list(get(snap, "levels")).iter().find(|l| key_eq(get(l, "id"), get(st, "storey"))) else { continue };
        for s in list(get(st, "steps")) {
            let v = step_in_view(s, f, num(get(lv, "elevation")));
            if f.kind == "section" && (v.far < -1.0 || (f.depth > 0.0 && v.depth > f.depth + 1.0)) {
                continue;
            }
            let near = if f.kind == "section" { max(0.0, v.depth) } else { v.depth };
            if first_seen(&occ, &[[v.x, v.y], [v.mid, v.y]], near, None, bounds).is_none() {
                continue;
            }
            out.push(json!({"guid": get(st, "guid"), "step": get(s, "k"), "of": "step",
                "el": {"k": get(s, "k"), "n": get(st, "n"), "going": get(st, "going"), "rise": get(st, "rise"), "tread": get(s, "tread")},
                "x": jnum(v.x), "y": jnum(v.y), "side": jnum(v.side), "w": jnum(v.bx[2] - v.bx[0]), "h": jnum(v.bx[3] - v.bx[1]),
                "box": [jnum(v.bx[0]), jnum(v.bx[1]), jnum(v.bx[2]), jnum(v.bx[3])]}));
        }
    }
    out
}

// ---------------------------------------------------------------------------------------------------------------- kept in the file
fn mark_shape_ok(s: Option<&J>) -> Option<&'static str> {
    let t = s.and_then(J::as_str)?;
    MARK_SHAPES.iter().find(|m| **m == t).copied()
}
/// `clean(o)`: the mark as it is stored.
pub fn clean_mark(o: &J) -> J {
    let off = pt(get(o, "offset"));
    let of = sval(get(o, "of"));
    if of == "step" {
        let at = pt(get(o, "at"));
        json!({"view": get(o, "view"), "of": "step", "el": sval(get(o, "el")), "step": get(o, "step"), "going": truthy(get(o, "going")), "rise": truthy(get(o, "rise")),
               "num": truthy(get(o, "num")), "shape": mark_shape_ok(get(o, "shape")).unwrap_or("none"), "leader": truthy(get(o, "leader")),
               "offset": [rnd(off[0]), rnd(off[1])], "at": [rnd(at[0]), rnd(at[1])]})
    } else {
        let src = src_for(&of, &mark_src_of(get(o, "src").and_then(J::as_str).unwrap_or("")));
        json!({"view": get(o, "view"), "of": get(o, "of"), "el": sval(get(o, "el")), "src": src,
               "shape": mark_shape_ok(get(o, "shape")).unwrap_or_else(|| default_shape(&of)), "leader": truthy(get(o, "leader")), "offset": [rnd(off[0]), rnd(off[1])]})
    }
}
/// `good(o)`: a mark worth keeping.
pub fn good_mark(o: &J) -> bool {
    if !o.is_object() {
        return false;
    }
    let view = sval(get(o, "view"));
    let of = sval(get(o, "of"));
    let view_ok = (get(o, "view").is_some_and(J::is_string) && is_edit_view(&view))
        || (get(o, "view").is_some_and(J::is_string) && is_3d_view(&view) && of != "step");
    let kind_ok = if of == "step" {
        let st = get(o, "step").and_then(J::as_f64);
        st.is_some_and(|s| s == s.trunc() && s >= 1.0) && is_pt(get(o, "at"))
    } else {
        get(o, "of").is_some_and(J::is_string) && MARK_OF.contains(&of.as_str())
    };
    view_ok && kind_ok && get(o, "el").and_then(J::as_str).is_some_and(|e| !e.is_empty()) && is_pt(get(o, "offset"))
}
fn id_num(id: &str) -> f64 {
    id.rsplit('-').next().and_then(|d| d.parse::<f64>().ok()).unwrap_or(f64::NAN)
}
fn vmark_id(id: &str) -> bool {
    id.strip_prefix("vmark-").is_some_and(|r| !r.is_empty() && r.chars().all(|c| c.is_ascii_digit()))
}
/// `readViewMarks(w, key)` over the rows of the Pset (name, text).
pub fn view_marks_of(rows: &[(String, String)], key: Option<&str>) -> Vec<J> {
    let mut out: Vec<(String, J)> = Vec::new();
    for (id, v) in rows {
        if !vmark_id(id) || v.is_empty() {
            continue;
        }
        let Ok(o) = serde_json::from_str::<J>(v) else { continue };
        if !good_mark(&o) || key.is_some_and(|k| !k.is_empty() && sval(get(&o, "view")) != k) {
            continue;
        }
        let c = clean_mark(&o);
        let mut m = Map::new();
        m.insert("id".into(), json!(id));
        if let J::Object(c) = c {
            m.extend(c);
        }
        out.push((id.clone(), J::Object(m)));
    }
    out.sort_by(|a, b| id_num(&a.0).partial_cmp(&id_num(&b.0)).unwrap_or(std::cmp::Ordering::Equal));
    out.into_iter().map(|x| x.1).collect()
}
fn text_of_json(v: &J) -> R<String> {
    serde_json::to_string(v).map_err(|e| e.to_string())
}
/// `applyViewMarks(list, gone)`: the rows to write, new marks (no id) given the first free ones.
pub fn apply_view_marks_rows(existing: &[(String, String)], marks: &[J], gone: &[String]) -> R<Vec<(String, String)>> {
    if !(!marks.is_empty() || !gone.is_empty()) || !marks.iter().all(good_mark) {
        return Err(refuse("model.err.ev.mark"));
    }
    let taken = |n: u64| existing.iter().any(|(k, v)| *k == format!("vmark-{n}") && !v.is_empty());
    let mut n = 1;
    let mut rows = Vec::new();
    for m in marks {
        let id = if truthy(get(m, "id")) {
            sval(get(m, "id"))
        } else {
            while taken(n) {
                n += 1;
            }
            let id = format!("vmark-{n}");
            n += 1;
            id
        };
        rows.push((id, text_of_json(&clean_mark(m))?));
    }
    for id in gone {
        rows.push((id.clone(), String::new()));
    }
    Ok(rows)
}
/// `saveViewMarks(list)`.
pub fn save_view_marks_rows(existing: &[(String, String)], marks: &[J]) -> R<Vec<(String, String)>> {
    apply_view_marks_rows(existing, marks, &[])
}
/// `moveViewMarks([{ id, by }])`: marks moved by their own [dx, dy] view mm.
pub fn move_view_marks_rows(existing: &[(String, String)], moves: &[(String, Pt)]) -> R<Vec<(String, String)>> {
    let have = view_marks_of(existing, None);
    let find = |id: &str| have.iter().find(|m| get(m, "id").and_then(J::as_str) == Some(id));
    if moves.is_empty() || !moves.iter().all(|(id, _)| find(id).is_some()) {
        return Err(refuse("model.err.gone"));
    }
    let mut rows = Vec::new();
    for (id, by) in moves {
        let Some(m) = find(id) else { return Err(refuse("model.err.gone")) };
        let off = pt(get(m, "offset"));
        let moved = merge(m, vec![("offset", pj([off[0] + by[0], off[1] + by[1]]))]);
        rows.push((id.clone(), text_of_json(&clean_mark(&moved))?));
    }
    Ok(rows)
}
/// `removeViewMarks(ids)`.
pub fn remove_view_marks_rows(existing: &[(String, String)], ids: &[String]) -> R<Vec<(String, String)>> {
    let have: HashSet<String> = view_marks_of(existing, None).iter().map(|m| sval(get(m, "id"))).collect();
    if ids.is_empty() || !ids.iter().all(|i| have.contains(i)) {
        return Err(refuse("model.err.gone"));
    }
    Ok(ids.iter().map(|i| (i.clone(), String::new())).collect())
}
/// `carry3dMarks(w, from, to)`: the marks of the 3D view `from` follow it to the name `to`; no `to` takes them away.
pub fn carry_3d_marks_rows(existing: &[(String, String)], from: &str, to: Option<&str>) -> R<Vec<(String, String)>> {
    let mine = view_marks_of(existing, Some(&key3d(from)));
    let mut rows = Vec::new();
    for m in &mine {
        let id = sval(get(m, "id"));
        let text = match to.filter(|t| !t.is_empty()) {
            Some(t) => text_of_json(&clean_mark(&merge(m, vec![("view", json!(key3d(t)))])))?,
            None => String::new(),
        };
        rows.push((id, text));
    }
    Ok(rows)
}

// ---------------------------------------------------------------------------------------------------------------- where they stand
/// `placeMarks(marks, seen, ctx, ratio)` → the marks whose element is seen and has words, with x, y, to, text, size.
pub fn place_marks(words: &Words<'_>, marks: &[J], seen: &[J], ctx: Option<&J>, ratio: f64) -> Vec<J> {
    let mut by: HashMap<String, &J> = HashMap::new();
    for e in seen {
        by.insert(key_of_marked(e), e);
    }
    let size_json = |t: &str, shape: Option<&J>| {
        let s = size_of(t, &sval(shape), ratio);
        json!({"w": jnum(s.0), "h": jnum(s.1)})
    };
    let mut out = Vec::new();
    for m in marks {
        let e = by.get(&key_of_marked(m)).copied();
        let m_of = sval(get(m, "of"));
        if e.is_none() && m_of == "step" {
            let s = list(ctx.and_then(|c| get(c, "stairs"))).iter().find(|x| get(x, "guid") == get(m, "el"));
            if s.is_some_and(|s| num(get(m, "step")) <= num(get(s, "n"))) {
                continue;
            }
            let (at, off) = (pt(get(m, "at")), pt(get(m, "offset")));
            out.push(merge(
                m,
                vec![
                    ("leader", json!(false)),
                    ("gone", json!(true)),
                    ("x", jnum(at[0] + off[0])),
                    ("y", jnum(at[1] + off[1])),
                    ("to", pj(at)),
                    ("text", json!("?")),
                    ("size", size_json("?", get(m, "shape"))),
                ],
            ));
            continue;
        }
        let Some(e) = e else { continue };
        if get(e, "of") != get(m, "of") {
            continue;
        }
        let text = text_of(words, m, Some(e), ctx);
        if text.is_empty() {
            continue;
        }
        let of = sval(get(e, "of"));
        let fields = if of == "door" || of == "window" { (words.head_fields)(e) } else { None };
        let off = pt(get(m, "offset"));
        let (ex, ey) = (num(get(e, "x")), num(get(e, "y")));
        let mut extra = vec![
            ("x", jnum(ex + off[0])),
            ("y", jnum(ey + off[1])),
            ("to", pj([ex, ey])),
            ("text", json!(text)),
            ("size", size_json(&text, get(m, "shape"))),
        ];
        if let Some(fl) = fields {
            extra.push(("fields", fl));
        }
        out.push(merge(m, extra));
    }
    out
}
/// `stepsChosen(n, choice)`: 'all' | 'fifth' | 'ends'.
pub fn steps_chosen(n: u64, choice: &str) -> Vec<u64> {
    (1..=n)
        .filter(|k| {
            if choice == "fifth" {
                k % 5 == 0
            } else if choice == "ends" {
                *k == 1 || *k == n
            } else {
                true
            }
        })
        .collect()
}
/// `stepSpec(e, { key, going, rise, num, leader, shape, ratio })`: a new mark of a seen step.
pub fn step_spec(words: &Words<'_>, e: &J, key: &str, going: bool, rise: bool, num_only: bool, leader: bool, shape: &str, ratio: f64) -> J {
    let spec = json!({"view": key, "of": "step", "el": get(e, "guid"), "step": get(e, "step"), "going": going, "rise": rise, "num": num_only, "shape": shape, "leader": leader,
                      "offset": [0, 0], "at": [get(e, "x"), get(e, "y")]});
    let t = text_of(words, &spec, Some(e), None);
    let size = size_of(&t, shape, ratio);
    let offset = if num_only {
        default_view_offset(e, size)
    } else {
        let side = if truthy(get(e, "side")) { num(get(e, "side")) } else { -1.0 };
        [js::round(side * (size.0 / 2.0 + 6.0 * ratio)), js::round(5.0 * ratio)]
    };
    merge(&spec, vec![("offset", pj(offset))])
}
/// `numberPlan({ marks, seen, key, stair, choice, ratio })` → { specs, remove, n }.
pub fn number_plan(words: &Words<'_>, marks: &[J], seen: &[J], key: &str, stair: &str, choice: &str, ratio: f64) -> J {
    let mut steps: Vec<&J> = seen
        .iter()
        .filter(|e| get(e, "of").and_then(J::as_str) == Some("step") && get(e, "guid").and_then(J::as_str) == Some(stair))
        .collect();
    steps.sort_by(|a, b| num(get(a, "step")).partial_cmp(&num(get(b, "step"))).unwrap_or(std::cmp::Ordering::Equal));
    let Some(first) = steps.first() else { return json!({"specs": [], "remove": [], "n": 0}) };
    let want: HashSet<u64> = steps_chosen(num(get_o(get(first, "el"), "n")) as u64, choice).into_iter().collect();
    let mine: Vec<&J> = marks
        .iter()
        .filter(|m| get(m, "of").and_then(J::as_str) == Some("step") && get(m, "el").and_then(J::as_str) == Some(stair))
        .collect();
    let have: HashSet<u64> = mine.iter().map(|m| num(get(m, "step")) as u64).collect();
    let remove: Vec<J> = mine
        .iter()
        .filter(|m| truthy(get(m, "num")) && !want.contains(&(num(get(m, "step")) as u64)))
        .map(|m| get(m, "id").cloned().unwrap_or(J::Null))
        .collect();
    let specs: Vec<J> = steps
        .iter()
        .filter(|e| {
            let k = num(get(e, "step")) as u64;
            want.contains(&k) && !have.contains(&k)
        })
        .map(|e| step_spec(words, e, key, false, false, true, false, "none", ratio))
        .collect();
    json!({"specs": specs, "remove": remove, "n": want.len()})
}
fn get_o<'a>(v: Option<&'a J>, k: &str) -> Option<&'a J> {
    v.and_then(|x| get(x, k))
}
/// `viewMarkNotes(placed)`: notes for the sheets.
pub fn view_mark_notes(placed: &[J]) -> Vec<J> {
    placed
        .iter()
        .map(|m| {
            let mut o = json!({"t": "vmark", "x": get(m, "x"), "y": get(m, "y"), "to": get(m, "to"), "s": get(m, "text"), "shape": get(m, "shape"), "leader": get(m, "leader"), "of": get(m, "of"), "el": get(m, "el")});
            if truthy(get(m, "fields")) {
                if let (J::Object(x), Some(f)) = (&mut o, get(m, "fields")) {
                    x.insert("fields".into(), f.clone());
                }
            }
            o
        })
        .collect()
}
/// `boxOfMark(m)`.
pub fn box_of_mark(m: &J) -> [f64; 4] {
    let (x, y) = (num(get(m, "x")), num(get(m, "y")));
    let (w, h) = (num(get_o(get(m, "size"), "w")), num(get_o(get(m, "size"), "h")));
    [x - w / 2.0, y - h / 2.0, x + w / 2.0, y + h / 2.0]
}

// ---------------------------------------------------------------------------------------------------------------- tag-like.js (the part marks use)
/// One mark to be placed: its element's point (`seed`), its offset from it and its own box (`size`).
#[derive(Clone, Debug)]
struct Item {
    target: String,
    seed: Pt,
    offset: Pt,
    w: f64,
    h: f64,
    gap: f64,
    lines: Vec<String>,
}
impl Item {
    fn to_json(&self) -> J {
        json!({"target": self.target, "seed": pj(self.seed), "offset": pj(self.offset), "size": {"w": jnum(self.w), "h": jnum(self.h), "gap": jnum(self.gap)}, "lines": self.lines})
    }
}
fn box_of(it: &Item) -> [f64; 4] {
    let (cx, cy) = (it.seed[0] + it.offset[0], it.seed[1] + it.offset[1]);
    [cx - it.w / 2.0, cy - it.h / 2.0, cx + it.w / 2.0, cy + it.h / 2.0]
}
fn overlap(a: &[f64; 4], b: &[f64; 4]) -> bool {
    a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3]
}
fn clash_of(it: &Item, boxes: &[[f64; 4]]) -> bool {
    let b = box_of(it);
    boxes.iter().any(|o| overlap(&b, o))
}
/// `clashes(items, others)`: the targets whose box meets another's.
fn clashes(items: &[Item], others: &[[f64; 4]]) -> Vec<String> {
    let boxes: Vec<[f64; 4]> = items.iter().map(box_of).collect();
    let mut bad: Vec<String> = Vec::new();
    for (i, it) in items.iter().enumerate() {
        if (others.iter().any(|o| overlap(&boxes[i], o)) || boxes.iter().enumerate().any(|(j, b)| j != i && overlap(&boxes[i], b)))
            && !bad.contains(&it.target)
        {
            bad.push(it.target.clone());
        }
    }
    bad
}
/// `nudge(items, others)` → (items, moved, stuck): the nearest free place.
fn nudge(items: &[Item], others: &[[f64; 4]]) -> (Vec<Item>, u64, u64) {
    let mut placed: Vec<[f64; 4]> = others.to_vec();
    let mut out: Vec<Item> = Vec::new();
    let (mut moved, mut stuck) = (0, 0);
    for (i, it) in items.iter().enumerate() {
        let later: Vec<[f64; 4]> = items[i + 1..].iter().map(box_of).collect();
        let all: Vec<[f64; 4]> = placed.iter().chain(later.iter()).copied().collect();
        if !clash_of(it, &all) {
            out.push(it.clone());
            placed.push(box_of(it));
            continue;
        }
        let [ox, oy] = it.offset;
        let mut tries: Vec<Pt> = vec![[-ox, oy], [ox, -oy], [-ox, -oy]];
        for k in 1..=6 {
            for (sx, sy) in [(0.0, 1.0), (0.0, -1.0), (1.0, 0.0), (-1.0, 0.0)] {
                tries.push([ox + sx * it.w * f64::from(k) * 0.6, oy + sy * it.gap * f64::from(k)]);
            }
        }
        let best = tries.into_iter().map(|o| Item { offset: o, ..it.clone() }).find(|c| !clash_of(c, &all));
        match best {
            Some(b) => {
                placed.push(box_of(&b));
                out.push(b);
                moved += 1;
            }
            None => {
                out.push(it.clone());
                placed.push(box_of(it));
                stuck += 1;
            }
        }
    }
    (out, moved, stuck)
}
fn boxes_of(v: &[J]) -> Vec<[f64; 4]> {
    v.iter().map(|b| [num(b.get(0)), num(b.get(1)), num(b.get(2)), num(b.get(3))]).collect()
}
fn item_of(words: &Words<'_>, spec: &J, e: &J, ctx: Option<&J>, ratio: f64) -> Item {
    let text = text_of(words, spec, Some(e), ctx);
    let s = size_of(&text, &sval(get(spec, "shape")), ratio);
    Item {
        target: sval(get(e, "guid")),
        seed: [num(get(e, "x")), num(get(e, "y"))],
        offset: pt(get(spec, "offset")),
        w: s.0,
        h: s.1,
        gap: s.1 * 1.15,
        lines: vec![text],
    }
}
fn with_offset(spec: &J, it: &Item) -> J {
    merge(spec, vec![("offset", pj([js::round(it.offset[0]), js::round(it.offset[1])]))])
}

/// `markAll({ seen, marks, ctx, key, kinds, shape, wallSrc, leader, ratio, taken, minRun })` → { specs, counts, skipped, noKeynote, stuck }.
pub struct MarkAll<'a> {
    pub seen: &'a [J],
    pub marks: &'a [J],
    pub ctx: Option<&'a J>,
    pub key: &'a str,
    pub kinds: Vec<String>,
    pub shape: &'a str,
    pub wall_src: &'a str,
    pub leader: bool,
    pub ratio: f64,
    pub taken: Vec<[f64; 4]>,
    pub min_run: f64,
}
impl<'a> MarkAll<'a> {
    pub fn new(seen: &'a [J], marks: &'a [J], ctx: Option<&'a J>, key: &'a str) -> Self {
        MarkAll {
            seen,
            marks,
            ctx,
            key,
            kinds: vec!["door".into(), "window".into(), "wall".into()],
            shape: "auto",
            wall_src: "mark",
            leader: true,
            ratio: 100.0,
            taken: Vec::new(),
            min_run: 600.0,
        }
    }
}
/// "Tag all untagged" for the view: a new mark for every seen element of the ticked kinds that has none here.
pub fn mark_all(words: &Words<'_>, p: &MarkAll<'_>) -> J {
    let have: HashSet<String> = p.marks.iter().map(|m| sval(get(m, "el"))).collect();
    let mut counts = Map::new();
    let mut list_items: Vec<Item> = Vec::new();
    let mut specs: Vec<J> = Vec::new();
    let (mut skipped, mut no_keynote) = (0u64, 0u64);
    for of in MARK_OF {
        if !p.kinds.iter().any(|k| k == of) {
            continue;
        }
        counts.insert(of.to_string(), json!(0));
        let mut els: Vec<&J> = p.seen.iter().filter(|x| get(x, "of").and_then(J::as_str) == Some(of)).collect();
        els.sort_by(|a, b| {
            let d = num(get(a, "x")) - num(get(b, "x"));
            let d = if d != 0.0 && !d.is_nan() { d } else { num(get(a, "y")) - num(get(b, "y")) };
            d.partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal)
        });
        for e in els {
            if have.contains(&sval(get(e, "guid"))) {
                continue;
            }
            if is_run(of) && num(get(e, "length")) < p.min_run {
                skipped += 1;
                continue;
            }
            let src_in = if p.wall_src == "keynote" {
                "keynote".to_string()
            } else if of == "wall" {
                mark_src_of(p.wall_src)
            } else {
                "mark".to_string()
            };
            let shape = if p.shape == "auto" || !MARK_SHAPES.contains(&p.shape) { default_shape(of) } else { p.shape };
            let spec = json!({"view": p.key, "of": of, "el": get(e, "guid"), "src": src_for(of, &src_in), "shape": shape, "leader": p.leader, "offset": [0, 0]});
            let text = text_of(words, &spec, Some(e), p.ctx);
            if text.is_empty() {
                if p.wall_src == "keynote" {
                    no_keynote += 1;
                }
                continue;
            }
            let spec = merge(&spec, vec![("offset", pj(default_view_offset(e, size_of(&text, shape, p.ratio))))]);
            list_items.push(item_of(words, &spec, e, p.ctx, p.ratio));
            specs.push(spec);
            let c = counts.get(of).and_then(J::as_u64).unwrap_or(0);
            counts.insert(of.to_string(), json!(c + 1));
        }
    }
    let mut others: Vec<[f64; 4]> = place_marks(words, p.marks, p.seen, p.ctx, p.ratio).iter().map(box_of_mark).collect();
    others.extend(p.taken.iter().copied());
    let (items, _moved, stuck) = nudge(&list_items, &others);
    let specs: Vec<J> = specs.iter().zip(&items).map(|(s, it)| with_offset(s, it)).collect();
    json!({"specs": specs, "counts": counts, "skipped": skipped, "noKeynote": no_keynote, "stuck": stuck})
}

/// What "Tag like this one" copies: `parts` = { place, shape, text, leader } each on unless false.
#[derive(Clone, Copy, Debug)]
pub struct Parts {
    pub place: bool,
    pub shape: bool,
    pub text: bool,
    pub leader: bool,
}
impl Default for Parts {
    fn default() -> Self {
        Parts { place: true, shape: true, text: true, leader: true }
    }
}
/// `markLike({ seen, marks, ctx, example, parts, scope, replace, ratio, key })` → { specs, items, fixed, left, bad } (the plan of
/// the JavaScript; `bad` the targets whose boxes meet).
pub fn mark_like(
    words: &Words<'_>,
    seen: &[J],
    marks: &[J],
    ctx: Option<&J>,
    example: &J,
    parts: Parts,
    scope: &str,
    replace: bool,
    ratio: f64,
    key: &str,
) -> J {
    let empty = || json!({"specs": [], "items": [], "left": 0, "bad": []});
    // tagExample: needs a point offset
    if !example.is_object() || !is_pt_loose(get(example, "offset")) {
        return empty();
    }
    let ex_of = if truthy(get(example, "of")) {
        sval(get(example, "of"))
    } else if get(example, "kind").and_then(J::as_str) == Some("area") {
        "area".into()
    } else {
        "room".into()
    };
    if sval(get(example, "of")) == "step" {
        return empty();
    }
    let ex_off = [num(get_o(Some(example), "offset").and_then(|o| o.get(0))), num(get_o(Some(example), "offset").and_then(|o| o.get(1)))];
    let ex_el = seen.iter().find(|e| get(e, "guid") == get(example, "el"));
    let type_of = |e: Option<&J>| -> String {
        let Some(e) = e else { return String::new() };
        let el = get(e, "el");
        for k in ["typeKey", "typeName", "name"] {
            if truthy(get_o(el, k)) {
                return sval(get_o(el, k));
            }
        }
        String::new()
    };
    let ex_type = type_of(ex_el);
    // candidates, in the order seen
    let mut cands: Vec<&J> = Vec::new();
    for e in seen {
        let of = sval(get(e, "of"));
        if of == "step" || get(e, "guid") == get(example, "el") {
            continue;
        }
        if scope == "type" && type_of(Some(e)) != ex_type {
            continue;
        }
        if is_run(&of) && !(num(get(e, "length")) >= 600.0) {
            continue;
        }
        cands.push(e);
    }
    // tagLikePlan (view != plan): the example's kind, a finite seed, the tag a target already has
    let by_target: HashMap<String, &J> = marks.iter().map(|m| (sval(get(m, "el")), m)).collect();
    let mut plan_items: Vec<(String, Option<String>, Pt)> = Vec::new();
    let mut left = 0u64;
    let example_id = get(example, "id");
    for c in cands {
        if sval(get(c, "of")) != ex_of || !(fin(get(c, "x")) && fin(get(c, "y"))) {
            continue;
        }
        let have = by_target.get(&sval(get(c, "guid")));
        if have.is_some_and(|h| get(h, "id") == example_id) {
            continue;
        }
        if have.is_some() && !replace {
            left += 1;
            continue;
        }
        plan_items.push((sval(get(c, "guid")), have.map(|h| sval(get(h, "id"))), if parts.place { ex_off } else { [0.0, 0.0] }));
    }
    let mut specs: Vec<J> = Vec::new();
    let mut items: Vec<Item> = Vec::new();
    for (target, existing, offset) in plan_items {
        let Some(e) = seen.iter().find(|x| sval(get(x, "guid")) == target) else { continue };
        let old = existing.as_ref().and_then(|id| marks.iter().find(|m| sval(get(m, "id")) == *id));
        let e_of = sval(get(e, "of"));
        let mut spec = Map::new();
        if let Some(o) = old {
            spec.insert("id".into(), get(o, "id").cloned().unwrap_or(J::Null));
        }
        spec.insert("view".into(), json!(key));
        spec.insert("of".into(), json!(e_of));
        spec.insert("el".into(), get(e, "guid").cloned().unwrap_or(J::Null));
        spec.insert(
            "shape".into(),
            if parts.shape { get(example, "shape").cloned().unwrap_or(J::Null) } else { json!(default_shape(&e_of)) },
        );
        spec.insert(
            "src".into(),
            json!(src_for(&e_of, if parts.text { get(example, "src").and_then(J::as_str).unwrap_or("") } else { "mark" })),
        );
        spec.insert("leader".into(), if parts.leader { get(example, "leader").cloned().unwrap_or(J::Null) } else { json!(false) });
        spec.insert("offset".into(), pj(offset));
        let mut spec = J::Object(spec);
        let text = text_of(words, &spec, Some(e), ctx);
        if text.is_empty() {
            continue;
        }
        if !parts.place {
            let sz = size_of(&text, &sval(get(&spec, "shape")), ratio);
            spec = merge(&spec, vec![("offset", pj(default_view_offset(e, sz)))]);
        }
        items.push(item_of(words, &spec, e, ctx, ratio));
        specs.push(spec);
    }
    let changing: HashSet<String> = specs.iter().map(|s| sval(get(s, "el"))).collect();
    let rest: Vec<J> = marks.iter().filter(|m| !changing.contains(&sval(get(m, "el")))).cloned().collect();
    let fixed: Vec<[f64; 4]> = place_marks(words, &rest, seen, ctx, ratio).iter().map(box_of_mark).collect();
    let bad = clashes(&items, &fixed);
    json!({"specs": specs, "items": items.iter().map(Item::to_json).collect::<Vec<_>>(), "fixed": fixed.iter().map(|b| json!(b.iter().map(|v| jnum(*v)).collect::<Vec<_>>())).collect::<Vec<_>>(),
           "left": left, "bad": bad})
}
fn is_pt_loose(v: Option<&J>) -> bool {
    matches!(v, Some(J::Array(a)) if a.len() >= 2 && fin(a.first()) && fin(a.get(1)))
}
/// `nudgeLike(plan)`: the clashing ones of a `mark_like` plan moved to the nearest free place → { specs, moved, stuck }.
pub fn nudge_like(plan: &J) -> J {
    let items: Vec<Item> = list(get(plan, "items"))
        .iter()
        .map(|i| Item {
            target: sval(get(i, "target")),
            seed: pt(get(i, "seed")),
            offset: pt(get(i, "offset")),
            w: num(get_o(get(i, "size"), "w")),
            h: num(get_o(get(i, "size"), "h")),
            gap: num(get_o(get(i, "size"), "gap")),
            lines: Vec::new(),
        })
        .collect();
    let fixed = boxes_of(list(get(plan, "fixed")));
    let (out, moved, stuck) = nudge(&items, &fixed);
    let specs: Vec<J> = list(get(plan, "specs")).iter().zip(&out).map(|(s, it)| with_offset(s, it)).collect();
    json!({"specs": specs, "moved": moved, "stuck": stuck})
}
