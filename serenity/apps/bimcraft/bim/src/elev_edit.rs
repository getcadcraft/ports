//! elev-edit.js — editing in elevation and section views (0.9 SU.1123; the JavaScript 0.17.0 `app/elev-edit.js`): the plan's edit
//! tools working in the view's plane. The view geometry is pure and is here in full; the edits come back as the change the
//! JavaScript hands to model-ops.js (`{ op, guid, change }`), because the operations themselves (changeWall, changeBeam, …) live
//! in the model-ops module, which this tree does not have; the notes and dimensions of a view are Pset rows, read and written
//! through the writer (`read_view_notes`, `read_view_dims`) or as rows (`add_view_note_rows`, …).
//!
//! A view's plane: x along the view's right ([dir.y, −dir.x]), y = height above the ground level (elevations) or above the
//! section line's level (sections). Snapshots are the JavaScript's plain records, as `serde_json::Value`.

#![allow(clippy::arithmetic_side_effects, clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::too_many_arguments)]

use std::collections::HashMap;
use std::sync::OnceLock;

use regex::Regex;
use serde_json::{Map, Value as J, json};

use crate::draw::resops::{Section, section_dir};
use crate::draw::resviews::ELEVATION_DIRS;
use crate::draw::writer::W;
use crate::js::{self, max, min, num_str};
use crate::jsv::{get, jnum, num, sval, truthy};
use crate::views_model_pure::callout_root;
use crate::wapi::P;

pub const NOTES_PSET: &str = "CadCraft_ViewNotes";
pub const DIMS_PSET: &str = "CadCraft_ViewDims";
type Pt = [f64; 2];
type R<T> = Result<T, String>;

fn re(cell: &'static OnceLock<Option<Regex>>, src: &str) -> Option<&'static Regex> {
    cell.get_or_init(|| Regex::new(src).ok()).as_ref()
}
/// `isEditView(k)`: an elevation, a section or a callout of one.
pub fn is_edit_view(k: &str) -> bool {
    static R: OnceLock<Option<Regex>> = OnceLock::new();
    re(&R, r"^(?:elevation:(north|east|south|west)|section:[0-9A-Za-z_$]{22}|callout:callout-\d+)$").is_some_and(|r| r.is_match(k))
}
/// MW.762: views that hold notes and dimensions: the above, and an unrolled elevation.
pub fn holds_notes(k: &str) -> bool {
    static R: OnceLock<Option<Regex>> = OnceLock::new();
    is_edit_view(k) || re(&R, r"^unrolled:unrolled-\d{1,4}$").is_some_and(|r| r.is_match(k))
}
fn dot(a: Pt, b: Pt) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}
fn pt(v: Option<&J>) -> Pt {
    match v {
        Some(J::Array(a)) => [num(a.first()), num(a.get(1))],
        _ => [f64::NAN, f64::NAN],
    }
}
fn pts(v: Option<&J>) -> Vec<Pt> {
    match v {
        Some(J::Array(a)) => a.iter().map(|p| pt(Some(p))).collect(),
        _ => Vec::new(),
    }
}
fn list(v: Option<&J>) -> &[J] {
    match v {
        Some(J::Array(a)) => a,
        _ => &[],
    }
}
fn or0(v: Option<&J>) -> f64 {
    if truthy(v) { num(v) } else { 0.0 }
}
fn key(v: Option<&J>) -> String {
    match v {
        None => "u".into(),
        Some(J::Null) => "n".into(),
        Some(J::String(s)) => format!("s{s}"),
        Some(J::Number(n)) => format!("d{}", num_str(n.as_f64().unwrap_or(f64::NAN))),
        Some(o) => format!("o{o}"),
    }
}
fn sign(x: f64) -> f64 {
    if x > 0.0 {
        1.0
    } else if x < 0.0 {
        -1.0
    } else {
        x
    }
}

/// The frame of a view.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    pub kind: String,
    pub key: String,
    pub dir: Pt,
    pub right: Pt,
    pub o: Pt,
    /// the level's elevation the view's y starts at
    pub base: f64,
    pub storey: Option<J>,
    pub depth: f64,
}

/// `frameOf(key, { levels, sections, callouts })`: `levels` [{ id, guid, elevation }], `sections` the section lines
/// [{ guid, storey, a, b, look, depth }].
pub fn frame_of(key: &str, levels: &[J], sections: &[J], callouts: &[J]) -> Option<Frame> {
    if !is_edit_view(key) {
        return None;
    }
    if let Some(id) = key.strip_prefix("callout:") {
        let secs: Vec<String> = sections.iter().map(|s| sval(get(s, "guid"))).collect();
        let r = callout_root(callouts, id, &[], Some(&secs))?;
        let kind = sval(get(&r, "kind"));
        if kind == "section" || kind == "elevation" {
            let f = frame_of(&format!("{kind}:{}", sval(get(&r, "ref"))), levels, sections, &[])?;
            return Some(Frame { key: key.to_string(), ..f });
        }
        return None;
    }
    let mut ground: Option<&J> = levels.iter().find(|l| num(get(l, "elevation")).abs() < 1.0);
    if ground.is_none() {
        let mut v: Vec<&J> = levels.iter().collect();
        v.sort_by(|a, b| num(get(a, "elevation")).abs().partial_cmp(&num(get(b, "elevation")).abs()).unwrap_or(std::cmp::Ordering::Equal));
        ground = v.first().copied();
    }
    if let Some(side) = key.strip_prefix("elevation:") {
        let dir = ELEVATION_DIRS.iter().find(|d| d.0 == side)?.1;
        return Some(Frame {
            kind: "elevation".into(),
            key: key.into(),
            dir,
            right: [dir[1], -dir[0]],
            o: [0.0, 0.0],
            base: ground.map_or(0.0, |g| or0(get(g, "elevation"))),
            storey: ground.and_then(|g| get(g, "id")).cloned(),
            depth: f64::NAN,
        });
    }
    let sl = sections.iter().find(|s| format!("section:{}", sval(get(s, "guid"))) == key)?;
    let sec = Section {
        id: 0.0,
        guid: sval(get(sl, "guid")),
        storey: None,
        level: String::new(),
        name: String::new(),
        a: pt(get(sl, "a")),
        // MW.491: a jogged line looks along its first piece
        b: match get(sl, "points").filter(|p| truthy(Some(p))) {
            Some(p) => pt(p.get(1)),
            None => pt(get(sl, "b")),
        },
        look: sval(get(sl, "look")),
        depth: num(get(sl, "depth")),
        kind: String::new(),
        points: None,
        hidden: false,
    };
    let (o, dir, _) = section_dir(&sec);
    let lv = levels.iter().find(|l| key_eq(get(l, "id"), get(sl, "storey")));
    Some(Frame {
        kind: "section".into(),
        key: key.into(),
        dir,
        right: [dir[1], -dir[0]],
        o,
        base: lv.map_or(0.0, |l| or0(get(l, "elevation"))),
        storey: get(sl, "storey").cloned(),
        depth: num(get(sl, "depth")),
    })
}
pub(crate) fn key_eq(a: Option<&J>, b: Option<&J>) -> bool {
    key(a) == key(b)
}
/// `toView(F, p, z)`.
pub fn to_view(f: &Frame, p: Pt, z: f64) -> Pt {
    [dot(p, f.right), z - f.base]
}
/// A plan point on the view's plane at view x: a section's line; an elevation has no depth (x only).
pub fn from_view(f: &Frame, x: f64) -> Pt {
    let k = x - dot(f.o, f.right);
    [f.o[0] + f.right[0] * k, f.o[1] + f.right[1] * k]
}
fn level_of<'a>(snap: &'a J, id: Option<&J>) -> Option<&'a J> {
    list(get(snap, "levels")).iter().find(|l| key_eq(get(l, "id"), id))
}
fn hyp(a: f64, b: f64) -> f64 {
    a.hypot(b)
}

/// `viewItemsOf(F, snap)` → { walls, openings, levels, slabs, beams, columns, stairs }.
pub fn view_items_of(f: &Frame, snap: &J) -> J {
    let sin10 = (10.0 * std::f64::consts::PI / 180.0).sin();
    let mut walls: Vec<J> = Vec::new();
    let mut seen: HashMap<String, (f64, f64)> = HashMap::new();
    for w in list(get(snap, "walls")) {
        let (a, b) = (pt(get(w, "a")), pt(get(w, "b")));
        let d = [b[0] - a[0], b[1] - a[1]];
        let l = hyp(d[0], d[1]);
        if l < 1.0 {
            continue;
        }
        let u = [d[0] / l, d[1] / l];
        if dot(u, f.dir).abs() > sin10 {
            continue;
        }
        let t = or0(get(w, "t"));
        if f.kind == "section" {
            let m = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
            let ahead = dot([m[0] - f.o[0], m[1] - f.o[1]], f.dir);
            if ahead < -t || (f.depth > 0.0 && ahead > f.depth + t) {
                continue;
            }
        }
        let lv = level_of(snap, get(w, "storey"));
        let z0 = lv.map_or(0.0, |l| or0(get(l, "elevation"))) + or0(get(w, "baseOffset"));
        let (xa, xb) = (to_view(f, a, 0.0)[0], to_view(f, b, 0.0)[0]);
        let h = if truthy(get(w, "height")) {
            num(get(w, "height"))
        } else if truthy(lv.and_then(|l| get(l, "height"))) {
            num(lv.and_then(|l| get(l, "height")))
        } else {
            3000.0
        };
        let al = sign(dot(u, f.right));
        let along = if al == 0.0 || al.is_nan() { 1.0 } else { al };
        seen.insert(key(get(w, "id")), (xa, along));
        walls.push(json!({"guid": get(w, "guid"), "id": get(w, "id"), "x0": jnum(min(xa, xb)), "x1": jnum(max(xa, xb)), "y0": jnum(z0 - f.base), "y1": jnum(z0 - f.base + h),
                          "along": along, "xa": jnum(xa), "u": [jnum(u[0]), jnum(u[1])]}));
    }
    let mut openings: Vec<J> = Vec::new();
    for o in list(get(snap, "openings")) {
        let Some(&(xa, along)) = seen.get(&key(get(o, "wall"))) else { continue };
        let Some(w) = list(get(snap, "walls")).iter().find(|x| key_eq(get(x, "id"), get(o, "wall"))) else { continue };
        let lv = level_of(snap, get(w, "storey"));
        let xs = xa + along * num(get(o, "offset"));
        let xe = xs + along * num(get(o, "width"));
        let y0 = lv.map_or(0.0, |l| or0(get(l, "elevation"))) - f.base + or0(get(o, "sill"));
        openings.push(json!({"guid": get(o, "guid"), "wall": get(w, "guid"), "kind": get(o, "kind"), "x0": jnum(min(xs, xe)), "x1": jnum(max(xs, xe)), "y0": jnum(y0), "y1": jnum(y0 + num(get(o, "height")))}));
    }
    let levels: Vec<J> = list(get(snap, "levels"))
        .iter()
        .map(|l| json!({"guid": get(l, "guid"), "id": get(l, "id"), "name": get(l, "name"), "y": jnum(num(get(l, "elevation")) - f.base)}))
        .collect();
    let mut out = Map::new();
    out.insert("walls".into(), J::Array(walls));
    out.insert("openings".into(), J::Array(openings));
    out.insert("levels".into(), J::Array(levels));
    if let J::Object(k) = kind_items(f, snap) {
        out.extend(k);
    }
    J::Object(out)
}

/// What else a view offers to pick: { slabs, beams, columns, stairs }, each with its box in the view's plane.
pub fn kind_items(f: &Frame, snap: &J) -> J {
    let sin10 = (10.0 * std::f64::consts::PI / 180.0).sin();
    let (mut slabs, mut beams, mut columns, mut stairs): (Vec<J>, Vec<J>, Vec<J>, Vec<J>) = (vec![], vec![], vec![], vec![]);
    let seen = |m: Pt, half: f64| -> bool {
        if f.kind != "section" {
            return true;
        }
        let ahead = dot([m[0] - f.o[0], m[1] - f.o[1]], f.dir);
        !(ahead < -half || (f.depth > 0.0 && ahead > f.depth + half))
    };
    let spans = get(snap, "spans");
    let derived = get(snap, "derived");
    for fl in list(get_o(derived, "floors")) {
        let sp = get_o(spans, &sval(get(fl, "guid"))).filter(|s| truthy(Some(s)));
        let l = level_of(snap, get(fl, "storey"));
        let (Some(sp), Some(l)) = (sp, l) else { continue };
        let sp = pt(Some(sp));
        let top = num(get(l, "elevation")) + or0(get(fl, "offset")) - f.base;
        slabs.push(json!({"guid": get(fl, "guid"), "kind": "floor", "storey": get(fl, "storey"), "x0": jnum(sp[0]), "x1": jnum(sp[1]), "y0": jnum(top - or0(get(fl, "thickness"))), "y1": jnum(top), "offset": jnum(or0(get(fl, "offset")))}));
    }
    for r in list(get_o(derived, "roofs")) {
        let sp = get_o(spans, &sval(get(r, "guid"))).filter(|s| truthy(Some(s)));
        let wl = list(get(snap, "levels")).iter().find(|x| get(x, "guid") == get(r, "walls"));
        let (Some(sp), Some(wl)) = (sp, wl) else { continue };
        let sp = pt(Some(sp));
        let mut tall = 0.0;
        for x in list(get(snap, "walls")) {
            if key_eq(get(x, "storey"), get(wl, "id")) {
                tall = max(tall, or0(get(x, "baseOffset")) + or0(get(x, "height")));
            }
        }
        let tall = if tall != 0.0 && !tall.is_nan() {
            tall
        } else if truthy(get(wl, "height")) {
            num(get(wl, "height"))
        } else {
            3000.0
        };
        let plate = num(get(r, "plate"));
        let eave = num(get(wl, "elevation")) + (if plate > 0.0 { plate } else { tall }) - f.base;
        let half = (sp[1] - sp[0]) / 2.0;
        let sh = get(r, "shape").filter(|s| truthy(Some(s)));
        let kind = sh.map(|s| sval(get(s, "kind"))).unwrap_or_default();
        let thick = or0(get(r, "thickness"));
        let rise = match sh {
            Some(s) if kind == "barrel" || kind == "profile" => num(get(s, "rise")) + thick,
            Some(s) if kind == "mansard" => {
                let (brk, lower, upper) = (num(get(s, "brk")), num(get(s, "lower")), num(get(s, "upper")));
                brk + max(0.0, half - brk / (lower * std::f64::consts::PI / 180.0).tan()) * (upper * std::f64::consts::PI / 180.0).tan()
            }
            _ => {
                let pitch = if truthy(get(r, "pitch")) { num(get(r, "pitch")) } else { 20.0 };
                (min(80.0, max(1.0, pitch)) * std::f64::consts::PI / 180.0).tan() * half
            }
        };
        let th = if truthy(get(r, "thickness")) { num(get(r, "thickness")) } else { 100.0 };
        slabs.push(json!({"guid": get(r, "guid"), "kind": "roof", "storey": get(wl, "id"), "x0": jnum(sp[0]), "x1": jnum(sp[1]), "y0": jnum(eave), "y1": jnum(eave + max(rise, th)), "eave": jnum(eave + f.base), "level": get(wl, "guid")}));
    }
    for b in list(get(snap, "beams")) {
        let Some(l) = level_of(snap, get(b, "storey")) else { continue };
        let (a, bb) = (pt(get(b, "a")), pt(get(b, "b")));
        let len = hyp(bb[0] - a[0], bb[1] - a[1]);
        let width = or0(get(b, "width"));
        if len < 1.0 || !seen([(a[0] + bb[0]) / 2.0, (a[1] + bb[1]) / 2.0], width) {
            continue;
        }
        let u = [(bb[0] - a[0]) / len, (bb[1] - a[1]) / len];
        let (xa, xb) = (dot(a, f.right), dot(bb, f.right));
        let pad = width / 2.0 * dot(u, f.dir).abs();
        let top = num(l.get("elevation")) + num(get(b, "top")) - f.base;
        let depth = if num(get(b, "depth")) > 0.0 { num(get(b, "depth")) } else { 300.0 };
        let rise = or0(get(b, "endRise"));
        beams.push(json!({"guid": get(b, "guid"), "x0": jnum(min(xa, xb) - pad), "x1": jnum(max(xa, xb) + pad), "y0": jnum(top - depth + min(0.0, rise)), "y1": jnum(top + max(0.0, rise)),
                          "xa": jnum(xa), "xb": jnum(xb), "inPlane": !truthy(get(b, "bulge")) && dot(u, f.dir).abs() <= sin10}));
    }
    for c in list(get(snap, "columns")) {
        let Some(l) = level_of(snap, get(c, "storey")) else { continue };
        let at = pt(get(c, "at"));
        let (width, cdepth) = (num(get(c, "width")), or0(get(c, "depth")));
        if !seen(at, max(width, cdepth) / 2.0) {
            continue;
        }
        let th = or0(get(c, "angle")) * std::f64::consts::PI / 180.0 - f.right[1].atan2(f.right[0]);
        let hw = or0(get(c, "width")) / 2.0;
        let round = get(c, "shape").and_then(J::as_str) == Some("round");
        let hd = (if round {
            num(get(c, "width"))
        } else if truthy(get(c, "depth")) {
            num(get(c, "depth"))
        } else {
            num(get(c, "width"))
        }) / 2.0;
        let half = if round { hw } else { hw * th.cos().abs() + hd * th.sin().abs() };
        let x = dot(at, f.right);
        let el = num(get(l, "elevation"));
        let base = el + or0(get(c, "baseOffset"));
        columns.push(json!({"guid": get(c, "guid"), "x0": jnum(x - half), "x1": jnum(x + half), "y0": jnum(base - f.base), "y1": jnum(el + num(get(c, "h")) - f.base), "base": jnum(base), "top": jnum(el + num(get(c, "h")))}));
    }
    for st in list(get(snap, "stairs")) {
        let Some(l) = level_of(snap, get(st, "storey")) else { continue };
        let outline = list(get(st, "outline"));
        if outline.is_empty() {
            continue;
        }
        let ps: Vec<Pt> = outline.iter().flat_map(|r| pts(Some(r))).collect();
        if !ps.iter().any(|p| seen(*p, 0.0)) {
            continue;
        }
        let xs: Vec<f64> = ps.iter().map(|p| dot(*p, f.right)).collect();
        let x0 = xs.iter().fold(f64::INFINITY, |m, x| min(m, *x));
        let x1 = xs.iter().fold(f64::NEG_INFINITY, |m, x| max(m, *x));
        let (el, h) = (num(get(l, "elevation")), num(get(st, "height")));
        stairs.push(json!({"guid": get(st, "guid"), "x0": jnum(x0), "x1": jnum(x1), "y0": jnum(el - f.base), "y1": jnum(el + h - f.base), "height": jnum(h), "top": jnum(el + h)}));
    }
    json!({"slabs": slabs, "beams": beams, "columns": columns, "stairs": stairs})
}
fn get_o<'a>(v: Option<&'a J>, k: &str) -> Option<&'a J> {
    v.and_then(|x| get(x, k))
}

/// Where a dragged height catches: a level's line first, then the edges of what the view shows, within `tol` mm.
/// → { y, what: 'level' | 'edge', name?, guid?, of? } | null
pub fn catch_height(items: &J, y: f64, tol: f64, skip: Option<&str>) -> J {
    let mut best: Option<(f64, J)> = None;
    for l in list(get(items, "levels")) {
        let ly = num(get(l, "y"));
        if (ly - y).abs() <= tol && best.as_ref().is_none_or(|b| (ly - y).abs() < (b.0 - y).abs()) {
            best = Some((ly, json!({"y": jnum(ly), "what": "level", "name": get(l, "name"), "guid": get(l, "guid")})));
        }
    }
    if let Some(b) = best {
        return b.1;
    }
    let mut edge = |it: &J, of: &str, best: &mut Option<(f64, J)>| {
        if skip.is_some() && get(it, "guid").and_then(J::as_str) == skip {
            return;
        }
        for k in ["y0", "y1"] {
            let v = num(get(it, k));
            if (v - y).abs() <= tol && best.as_ref().is_none_or(|b| (v - y).abs() < (b.0 - y).abs()) {
                *best = Some((v, json!({"y": jnum(v), "what": "edge", "of": of})));
            }
        }
    };
    for w in list(get(items, "walls")) {
        edge(w, "wall", &mut best);
    }
    for o in list(get(items, "openings")) {
        edge(o, &sval(get(o, "kind")), &mut best);
    }
    for c in list(get(items, "ceilings")) {
        edge(c, "ceiling", &mut best);
    }
    for k in ["slabs", "beams", "columns", "stairs", "curtains", "ramps", "footings"] {
        for it in list(get(items, k)) {
            let of = if k == "slabs" { sval(get(it, "kind")) } else { k[..k.len() - 1].to_string() };
            edge(it, &of, &mut best);
        }
    }
    best.map_or(J::Null, |b| b.1)
}
/// `snapTargets(items)` → { xs, ys } (each value once, in first-seen order).
pub fn snap_targets(items: &J) -> (Vec<f64>, Vec<f64>) {
    let (mut xs, mut ys): (Vec<f64>, Vec<f64>) = (vec![], vec![]);
    let mut add = |v: &mut Vec<f64>, x: f64| {
        if !v.iter().any(|y| *y == x || (x.is_nan() && y.is_nan())) {
            v.push(x);
        }
    };
    for w in list(get(items, "walls")) {
        add(&mut xs, num(get(w, "x0")));
        add(&mut xs, num(get(w, "x1")));
        add(&mut ys, num(get(w, "y0")));
        add(&mut ys, num(get(w, "y1")));
    }
    for o in list(get(items, "openings")) {
        add(&mut xs, num(get(o, "x0")));
        add(&mut xs, num(get(o, "x1")));
        add(&mut ys, num(get(o, "y0")));
        add(&mut ys, num(get(o, "y1")));
    }
    for l in list(get(items, "levels")) {
        add(&mut ys, num(get(l, "y")));
    }
    (xs, ys)
}
/// `v` moved onto the nearest target within `tol` mm, else to the nearest 10 mm.
pub fn snap_to(v: f64, targets: &[f64], tol: f64) -> f64 {
    let mut best: Option<f64> = None;
    for q in targets {
        if (q - v).abs() <= tol && best.is_none_or(|b| (q - v).abs() < (b - v).abs()) {
            best = Some(*q);
        }
    }
    best.unwrap_or_else(|| js::round(v / 10.0) * 10.0)
}
/// The level whose elevation is within 1 mm of z.
pub fn by_level(levels: &[J], z: f64) -> Option<&J> {
    levels.iter().find(|l| (num(get(l, "elevation")) - z).abs() < 1.0)
}
/// The level a height in the view stands on (the highest at or below it).
pub fn level_at<'a>(f: &Frame, snap: &'a J, y: f64) -> Option<&'a J> {
    let z = y + f.base;
    let mut v: Vec<&J> = list(get(snap, "levels")).iter().collect();
    v.sort_by(|a, b| num(get(b, "elevation")).partial_cmp(&num(get(a, "elevation"))).unwrap_or(std::cmp::Ordering::Equal));
    v.into_iter().find(|l| num(get(l, "elevation")) <= z + 1.0)
}

// ------------------------------------------------------------------------------------------------ the edits (as the changes)
fn refuse(key: &str) -> String {
    key.to_string()
}
/// `{ op, guid, change }`: the edit the JavaScript hands to model-ops.js.
fn edit(op: &str, guid: &str, change: J) -> J {
    json!({"op": op, "guid": guid, "change": change})
}
/// `moveWallInView(F, snap, guid, dx)` → the changeWall edit.
pub fn move_wall_in_view(f: &Frame, snap: &J, guid: &str, dx: f64) -> R<J> {
    let w = list(get(snap, "walls"))
        .iter()
        .find(|x| get(x, "guid").and_then(J::as_str) == Some(guid))
        .ok_or_else(|| refuse("model.err.gone"))?;
    if !dx.is_finite() {
        return Err(refuse("model.err.length"));
    }
    let m = |p: Pt| [jnum(p[0] + f.right[0] * dx), jnum(p[1] + f.right[1] * dx)];
    Ok(edit("changeWall", guid, json!({"a": m(pt(get(w, "a"))), "b": m(pt(get(w, "b")))})))
}
/// `moveOpeningInView(F, snap, guid, dx, dy)` → the changeOpening edit.
pub fn move_opening_in_view(f: &Frame, snap: &J, guid: &str, dx: f64, dy: f64) -> R<J> {
    let o = list(get(snap, "openings"))
        .iter()
        .find(|x| get(x, "guid").and_then(J::as_str) == Some(guid))
        .ok_or_else(|| refuse("model.err.gone"))?;
    let w = list(get(snap, "walls")).iter().find(|x| key_eq(get(x, "id"), get(o, "wall"))).ok_or("no wall")?;
    let (a, b) = (pt(get(w, "a")), pt(get(w, "b")));
    let l = hyp(b[0] - a[0], b[1] - a[1]);
    let al = sign(((b[0] - a[0]) * f.right[0] + (b[1] - a[1]) * f.right[1]) / (if l != 0.0 { l } else { 1.0 }));
    let along = if al == 0.0 || al.is_nan() { 1.0 } else { al };
    let width = num(get(o, "width"));
    let dxv = if dx != 0.0 && !dx.is_nan() { dx } else { 0.0 };
    let mut ch = Map::new();
    ch.insert("offset".into(), jnum(max(0.0, min(l - width, num(get(o, "offset")) + along * dxv))));
    if get(o, "kind").and_then(J::as_str) == Some("window") && dy != 0.0 && !dy.is_nan() {
        ch.insert("sill".into(), jnum(max(0.0, or0(get(o, "sill")) + dy)));
    }
    Ok(edit("changeOpening", guid, J::Object(ch)))
}
/// `moveLevelInView(snap, guid, dz)` → the changeLevel edit.
pub fn move_level_in_view(snap: &J, guid: &str, dz: f64) -> R<J> {
    let l = list(get(snap, "levels"))
        .iter()
        .find(|x| get(x, "guid").and_then(J::as_str) == Some(guid))
        .ok_or_else(|| refuse("model.err.nolevel"))?;
    if !dz.is_finite() {
        return Err(refuse("model.err.length"));
    }
    Ok(edit("changeLevel", guid, json!({"elevation": jnum(num(get(l, "elevation")) + dz)})))
}
/// `levelInView(F, snap, { y, name })` → the newLevel edit.
pub fn level_in_view(f: &Frame, snap: &J, y: f64, name: Option<&str>) -> R<J> {
    if !y.is_finite() {
        return Err(refuse("model.err.length"));
    }
    let elevation = js::round((y + f.base) / 10.0) * 10.0;
    let lv = list(get(snap, "levels"));
    if lv.iter().any(|l| (num(get(l, "elevation")) - elevation).abs() < 50.0) {
        return Err(refuse("model.err.ev.levelnear"));
    }
    let mut above: Vec<f64> = lv.iter().map(|l| num(get(l, "elevation"))).filter(|e| *e > elevation).collect();
    above.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let height = above.first().map_or(3000.0, |a| a - elevation);
    let nm = js::trim(name.unwrap_or("")).to_string();
    let nm = if nm.is_empty() { format!("Level {}", lv.len() + 1) } else { nm };
    Ok(json!({"op": "newLevel", "change": {"name": nm, "elevation": jnum(elevation), "height": jnum(height)}}))
}
/// `wallInView(F, snap, { x0, x1, y, typeKey })` → the drawWalls edit.
pub fn wall_in_view(f: &Frame, snap: &J, x0: f64, x1: f64, y: f64, type_key: Option<&str>) -> R<J> {
    if f.kind != "section" {
        return Err(refuse("model.err.ev.wall"));
    }
    if !((x1 - x0).abs() >= 100.0) {
        return Err(refuse("model.err.length"));
    }
    let lv = level_at(f, snap, y).ok_or_else(|| refuse("model.err.ev.level"))?;
    let (a, b) = (from_view(f, x0), from_view(f, x1));
    let mut spec = json!({"storey": get(lv, "guid"), "segs": [{"a": [jnum(a[0]), jnum(a[1])], "b": [jnum(b[0]), jnum(b[1])]}]});
    if let (Some(t), J::Object(m)) = (type_key.filter(|t| !t.is_empty()), &mut spec) {
        m.insert("typeKey".into(), json!(t));
    }
    Ok(json!({"op": "drawWalls", "change": spec}))
}
/// `openingInView(F, snap, { wall, x, y, typeKey, width })` → the placeOpening edit.
pub fn opening_in_view(f: &Frame, snap: &J, wall: &str, x: f64, y: f64, type_key: &str, width: f64) -> R<J> {
    let items = view_items_of(f, snap);
    let it = list(get(&items, "walls"))
        .iter()
        .find(|w| get(w, "guid").and_then(J::as_str) == Some(wall))
        .ok_or_else(|| refuse("model.err.ev.wall"))?;
    let w = list(get(snap, "walls")).iter().find(|q| get(q, "guid").and_then(J::as_str) == Some(wall)).ok_or("no wall")?;
    let (a, b) = (pt(get(w, "a")), pt(get(w, "b")));
    let l = hyp(b[0] - a[0], b[1] - a[1]);
    let offset = max(0.0, min(l - width, (x - num(get(it, "xa"))) * num(get(it, "along")) - width / 2.0));
    let lv = level_of(snap, get(w, "storey"));
    let sill = max(0.0, y + f.base - lv.map_or(0.0, |l| or0(get(l, "elevation"))));
    let mut spec = json!({"wall": wall, "typeKey": type_key, "offset": jnum(offset), "face": "left"});
    if type_key.starts_with("win") {
        if let J::Object(m) = &mut spec {
            m.insert("sill".into(), jnum(sill));
        }
    }
    Ok(json!({"op": "placeOpening", "change": spec}))
}
/// `moveBeamInView(F, guid, dx, dz, end)` for a beam record of `readBeams` → the changeBeam edit.
pub fn move_beam_in_view(f: &Frame, beam: &J, dx: f64, dz: f64, end: Option<&str>) -> R<J> {
    let sin10 = (10.0 * std::f64::consts::PI / 180.0).sin();
    let (dxv, dzv) = (if dx.is_nan() { 0.0 } else { dx }, if dz.is_nan() { 0.0 } else { dz });
    if !dxv.is_finite() || !dzv.is_finite() {
        return Err(refuse("model.err.length"));
    }
    let mut ch = Map::new();
    if dxv != 0.0 {
        let (a, b) = (pt(get(beam, "a")), pt(get(beam, "b")));
        let l = hyp(b[0] - a[0], b[1] - a[1]);
        let l = if l != 0.0 { l } else { 1.0 };
        if truthy(get(beam, "bulge")) || (((b[0] - a[0]) * f.dir[0] + (b[1] - a[1]) * f.dir[1]) / l).abs() > sin10 {
            return Err(refuse("model.err.ev.beamplane"));
        }
        let m = |p: Pt| [jnum(p[0] + f.right[0] * dxv), jnum(p[1] + f.right[1] * dxv)];
        ch.insert("a".into(), if end == Some("b") { json!([jnum(a[0]), jnum(a[1])]) } else { json!(m(a)) });
        ch.insert("b".into(), if end == Some("a") { json!([jnum(b[0]), jnum(b[1])]) } else { json!(m(b)) });
    }
    if dzv != 0.0 {
        ch.insert("topOffset".into(), jnum(or0(get(beam, "topOffset")) + dzv));
    }
    if ch.is_empty() {
        return Err(refuse("model.err.length"));
    }
    Ok(edit("changeBeam", &sval(get(beam, "guid")), J::Object(ch)))
}
/// `moveSlabInView(guid, dz, { level })` for the floor record of `readDerived` and the levels → the changeDerived edit.
pub fn move_slab_in_view(floor: &J, levels: &[J], dz: f64, level: Option<&str>) -> R<J> {
    if !dz.is_finite() {
        return Err(refuse("model.err.length"));
    }
    let own = levels.iter().find(|l| key_eq(get(l, "id"), get(floor, "storey"))).ok_or_else(|| refuse("model.err.nolevel"))?;
    let to = level.and_then(|g| levels.iter().find(|l| get(l, "guid").and_then(J::as_str) == Some(g)));
    let offset = match to {
        Some(t) => num(get(t, "elevation")) - num(get(own, "elevation")),
        None => or0(get(floor, "offset")) + dz,
    };
    Ok(edit("changeDerived", &sval(get(floor, "guid")), json!({"offset": jnum(offset)})))
}
/// `roofInView(guid, { eave })` for the roof record and the levels → the changeDerived edit.
pub fn roof_in_view(roof: &J, levels: &[J], eave: f64) -> R<J> {
    let wl = levels.iter().find(|l| get(l, "guid") == get(roof, "walls")).ok_or_else(|| refuse("model.err.nolevel"))?;
    if !eave.is_finite() || eave - num(get(wl, "elevation")) < 100.0 {
        return Err(refuse("model.err.ev.eave"));
    }
    Ok(edit("changeDerived", &sval(get(roof, "guid")), json!({"plate": jnum(js::round(eave - num(get(wl, "elevation"))))})))
}
/// `columnEndsInView(guid, { base, top })` for a column record and the levels → the changeColumn edit.
pub fn column_ends_in_view(col: &J, levels: &[J], base: Option<f64>, top: Option<f64>) -> R<J> {
    let me = levels.iter().find(|l| key_eq(get(l, "id"), get(col, "storey"))).ok_or_else(|| refuse("model.err.nolevel"))?;
    let mut ch = Map::new();
    let me_el = num(get(me, "elevation"));
    if let Some(b) = base.filter(|b| b.is_finite()) {
        ch.insert("baseOffset".into(), jnum(b - me_el));
    }
    if let Some(t) = top.filter(|t| t.is_finite()) {
        let hit = by_level(levels, t);
        let tl = sval(get(col, "topLevel"));
        let cur = if truthy(get(col, "topLevel")) {
            levels.iter().find(|l| get(l, "guid").and_then(J::as_str) == Some(tl.as_str()))
        } else {
            None
        };
        if let Some(h) = hit.filter(|h| num(get(h, "elevation")) > me_el) {
            ch.insert("topLevel".into(), jopt(get(h, "guid")));
            ch.insert("topOffset".into(), json!(0));
        } else if let Some(c) = cur.filter(|c| num(get(c, "elevation")) > me_el) {
            ch.insert("topOffset".into(), jnum(t - num(get(c, "elevation"))));
        } else {
            ch.insert("topLevel".into(), json!(""));
            ch.insert("topOffset".into(), json!(0));
            ch.insert("height".into(), jnum(t - me_el));
        }
    }
    Ok(edit("changeColumn", &sval(get(col, "guid")), J::Object(ch)))
}
fn jopt(v: Option<&J>) -> J {
    v.cloned().unwrap_or(J::Null)
}
/// `stairTopInView(guid, dz, { level })` → the changeStair edit; `stair_height` = stairHeight(w, st, levels).height of the
/// stair (its computed height; stair-model code the caller runs).
pub fn stair_top_in_view(stair: &J, levels: &[J], stair_height: f64, dz: f64, level: Option<&str>) -> R<J> {
    if !dz.is_finite() {
        return Err(refuse("model.err.length"));
    }
    let me = levels.iter().find(|l| key_eq(get(l, "id"), get(stair, "storey"))).ok_or_else(|| refuse("model.err.nolevel"))?;
    let to = level.and_then(|g| levels.iter().find(|l| get(l, "guid").and_then(J::as_str) == Some(g)));
    let guid = sval(get(stair, "guid"));
    if let Some(t) = to {
        if !(num(get(t, "elevation")) > num(get(me, "elevation")) + 100.0) {
            return Err(refuse("model.err.ev.stairtop"));
        }
        return Ok(edit("changeStair", &guid, json!({"top": "level", "topLevel": get(t, "guid")})));
    }
    Ok(edit("changeStair", &guid, json!({"top": "rise", "rise": jnum(stair_height + or0(get(stair, "baseOffset")) + dz)})))
}
/// `removeKindInView(kind, guid)` → the removal edit.
pub fn remove_kind_in_view(kind: &str, guid: &str) -> J {
    match kind {
        "beam" => json!({"op": "removeBeams", "guids": [guid]}),
        "column" => json!({"op": "removeColumns", "guids": [guid]}),
        "stair" => json!({"op": "removeStairs", "guids": [guid]}),
        _ => json!({"op": "removeElements", "derived": [guid]}),
    }
}

// ------------------------------------------------------------------------------------------------ notes and dimensions
/// `cleanText(s)`: control characters but a tab-less set made spaces, trimmed, at most 400 UTF-16 units.
pub fn clean_text(s: &str) -> String {
    let t: String =
        s.chars().map(|c| if (c as u32) <= 9 || (11..=31).contains(&(c as u32)) || c as u32 == 127 { ' ' } else { c }).collect();
    js::slice16(js::trim(&t), 400)
}
fn finite(v: Option<&J>) -> Option<f64> {
    match v {
        Some(J::Number(n)) => n.as_f64().filter(|x| x.is_finite()),
        _ => None,
    }
}
fn numeric_id(prefix: &str, id: &str) -> bool {
    id.strip_prefix(prefix).is_some_and(|r| !r.is_empty() && r.chars().all(|c| c.is_ascii_digit()))
}
fn id_num(id: &str) -> f64 {
    id.rsplit('-').next().and_then(|d| d.parse::<f64>().ok()).unwrap_or(f64::NAN)
}
/// `readViewNotes(w, key)` over the Pset rows (id → JSON text), in the order the JavaScript returns them.
pub fn view_notes_of(rows: &[(String, String)], view_key: Option<&str>) -> Vec<J> {
    let mut out: Vec<(String, J)> = Vec::new();
    for (id, v) in rows {
        if !numeric_id("note-", id) || v.is_empty() {
            continue;
        }
        let Ok(o) = serde_json::from_str::<J>(v) else { continue };
        let view = sval(get(&o, "view"));
        let (Some(x), Some(y)) = (finite(get(&o, "x")), finite(get(&o, "y"))) else { continue };
        if !truthy(Some(&o)) || !holds_notes(&view) || clean_text(&sval(get(&o, "text"))).is_empty() {
            continue;
        }
        if view_key.is_some_and(|k| !k.is_empty() && view != k) {
            continue;
        }
        out.push((id.clone(), json!({"id": id, "view": view, "x": jnum(x), "y": jnum(y), "text": clean_text(&sval(get(&o, "text")))})));
    }
    out.sort_by(|a, b| id_num(&a.0).partial_cmp(&id_num(&b.0)).unwrap_or(std::cmp::Ordering::Equal));
    out.into_iter().map(|x| x.1).collect()
}
fn pset_rows(w: &mut W<'_>, name: &str) -> R<Vec<(String, String)>> {
    let Some(pj) = w.ids("IFCPROJECT").first().copied() else { return Ok(Vec::new()) };
    let rows = w.read_pset_rows(pj, name).map_err(|e| format!("{e:?}"))?.unwrap_or_default();
    Ok(rows
        .into_iter()
        .map(|(k, v)| {
            let s = match &v {
                P::Str(s) => s.lossy().to_string(),
                P::Num(n) => num_str(*n),
                P::Bool(b) => b.to_string(),
                _ => String::new(),
            };
            (k, s)
        })
        .collect())
}
/// `readViewNotes(w, key)`.
pub fn read_view_notes(w: &mut W<'_>, view_key: Option<&str>) -> R<Vec<J>> {
    Ok(view_notes_of(&pset_rows(w, NOTES_PSET)?, view_key))
}
/// `readViewDims(w, key)`.
pub fn read_view_dims(w: &mut W<'_>, view_key: Option<&str>) -> R<Vec<J>> {
    Ok(view_dims_of(&pset_rows(w, DIMS_PSET)?, view_key))
}
/// `readViewDims(w, key)` over the Pset rows.
pub fn view_dims_of(rows: &[(String, String)], view_key: Option<&str>) -> Vec<J> {
    let mut out: Vec<(String, J)> = Vec::new();
    let ok_pt = |v: Option<&J>| matches!(v, Some(J::Array(a)) if a.len() == 2 && a.iter().all(|x| finite(Some(x)).is_some()));
    for (id, v) in rows {
        if !numeric_id("dim-", id) || v.is_empty() {
            continue;
        }
        let Ok(o) = serde_json::from_str::<J>(v) else { continue };
        let view = sval(get(&o, "view"));
        if !truthy(Some(&o)) || !holds_notes(&view) || !ok_pt(get(&o, "a")) || !ok_pt(get(&o, "b")) {
            continue;
        }
        let Some(off) = finite(get(&o, "off")) else { continue };
        if view_key.is_some_and(|k| !k.is_empty() && view != k) {
            continue;
        }
        let (a, b) = (pt(get(&o, "a")), pt(get(&o, "b")));
        out.push((id.clone(), json!({"id": id, "view": view, "a": [jnum(a[0]), jnum(a[1])], "b": [jnum(b[0]), jnum(b[1])], "off": jnum(off), "len": jnum(hyp(b[0] - a[0], b[1] - a[1]))})));
    }
    out.sort_by(|a, b| id_num(&a.0).partial_cmp(&id_num(&b.0)).unwrap_or(std::cmp::Ordering::Equal));
    out.into_iter().map(|x| x.1).collect()
}
fn next_id(rows: &[(String, String)], prefix: &str) -> String {
    let mut n = 1;
    while rows.iter().any(|(k, v)| *k == format!("{prefix}{n}") && !v.is_empty()) {
        n += 1;
    }
    format!("{prefix}{n}")
}
/// `addViewNote({ view, x, y, text, id })`: the id and the text to put in the Pset row, or the refusal.
pub fn add_view_note_rows(
    existing: &[(String, String)],
    view: &str,
    x: f64,
    y: f64,
    text: &str,
    fixed: Option<&str>,
) -> R<(String, String)> {
    if !holds_notes(view) {
        return Err(refuse("model.err.ev.view"));
    }
    if clean_text(text).is_empty() || !x.is_finite() || !y.is_finite() {
        return Err(refuse("model.err.ev.note"));
    }
    let id = match fixed.filter(|f| !f.is_empty()) {
        Some(f) => f.to_string(),
        None => next_id(existing, "note-"),
    };
    let v = json!({"view": view, "x": jnum(js::round(x)), "y": jnum(js::round(y)), "text": clean_text(text)});
    Ok((id, serde_json::to_string(&v).map_err(|e| e.to_string())?))
}
/// `changeViewNote(id, ch)`: the row to write. `existing` = the rows of the Pset.
pub fn change_view_note_row(
    existing: &[(String, String)],
    id: &str,
    x: Option<f64>,
    y: Option<f64>,
    text: Option<&str>,
) -> R<(String, String)> {
    let n = view_notes_of(existing, None)
        .into_iter()
        .find(|n| get(n, "id").and_then(J::as_str) == Some(id))
        .ok_or_else(|| refuse("model.err.gone"))?;
    let nx = x.filter(|v| v.is_finite()).unwrap_or_else(|| num(get(&n, "x")));
    let ny = y.filter(|v| v.is_finite()).unwrap_or_else(|| num(get(&n, "y")));
    let nt = text.map_or_else(|| sval(get(&n, "text")), clean_text);
    if nt.is_empty() {
        return Err(refuse("model.err.ev.note"));
    }
    let v = json!({"view": get(&n, "view"), "x": jnum(js::round(nx)), "y": jnum(js::round(ny)), "text": nt});
    Ok((id.to_string(), serde_json::to_string(&v).map_err(|e| e.to_string())?))
}
/// `removeViewNote(id)`: the row (an empty text) to write.
pub fn remove_view_note_row(existing: &[(String, String)], id: &str) -> R<(String, String)> {
    if !view_notes_of(existing, None).iter().any(|n| get(n, "id").and_then(J::as_str) == Some(id)) {
        return Err(refuse("model.err.gone"));
    }
    Ok((id.to_string(), String::new()))
}
/// `addViewDim({ view, a, b, off })`: a horizontal or vertical dimension: the axis the two ends differ along most is kept.
pub fn add_view_dim_row(existing: &[(String, String)], view: &str, a: Pt, b: Pt, off: Option<f64>) -> R<(String, String)> {
    if !holds_notes(view) {
        return Err(refuse("model.err.ev.view"));
    }
    if !(a.iter().chain(b.iter()).all(|v| v.is_finite())) {
        return Err(refuse("model.err.ev.dim"));
    }
    let horiz = (b[0] - a[0]).abs() >= (b[1] - a[1]).abs();
    let a2 = [js::round(a[0]), js::round(a[1])];
    let b2 = if horiz { [js::round(b[0]), a2[1]] } else { [a2[0], js::round(b[1])] };
    if hyp(b2[0] - a2[0], b2[1] - a2[1]) < 10.0 {
        return Err(refuse("model.err.ev.dim"));
    }
    let off = off.filter(|o| o.is_finite()).unwrap_or(8.0);
    let id = next_id(existing, "dim-");
    let v = json!({"view": view, "a": [jnum(a2[0]), jnum(a2[1])], "b": [jnum(b2[0]), jnum(b2[1])], "off": jnum(off)});
    Ok((id, serde_json::to_string(&v).map_err(|e| e.to_string())?))
}
/// `removeViewDim(id)`: the row to write.
pub fn remove_view_dim_row(existing: &[(String, String)], id: &str) -> R<(String, String)> {
    if !view_dims_of(existing, None).iter().any(|n| get(n, "id").and_then(J::as_str) == Some(id)) {
        return Err(refuse("model.err.gone"));
    }
    Ok((id.to_string(), String::new()))
}
/// `removeViewItems({ dims, notes })`: the rows to write in the dimension Pset and in the note Pset.
pub fn remove_view_items_rows(
    dims_rows: &[(String, String)],
    notes_rows: &[(String, String)],
    dims: &[String],
    notes: &[String],
) -> R<(Vec<(String, String)>, Vec<(String, String)>)> {
    let have_d: Vec<String> = view_dims_of(dims_rows, None).iter().map(|x| sval(get(x, "id"))).collect();
    let have_n: Vec<String> = view_notes_of(notes_rows, None).iter().map(|x| sval(get(x, "id"))).collect();
    if !dims.iter().all(|i| have_d.contains(i)) || !notes.iter().all(|i| have_n.contains(i)) || dims.len() + notes.len() == 0 {
        return Err(refuse("model.err.gone"));
    }
    Ok((dims.iter().map(|i| (i.clone(), String::new())).collect(), notes.iter().map(|i| (i.clone(), String::new())).collect()))
}
