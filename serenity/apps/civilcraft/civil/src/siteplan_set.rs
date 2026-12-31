//! siteplan-set.js (0.17.0): the Site plan set: what there is to draw, the extents and tiles of a plan, the items (in ground
//! units) of each plan kind, the labels laid along lines and at points, and the sheet strokes the legend is drawn with.
//!
//! The project is its `state` (the JSON the project holds). Where the JS asks the project for something that is computed
//! from it (the ground surface, the contours, the network check, the landscape and hardscape scene items) the Rust takes
//! the answer as a parameter, as the other modules of this crate do. `planSheet` / `buildSet` / the title block stand on
//! plot.js (paper, scales, PDF fonts), which is not in this crate: see the ledger.

use crate::js::JsHypot;
use std::collections::HashMap;

use serde_json::{Map, Value, json};

use crate::geo::P2;
use crate::i18n::{F, t};
use crate::js::{self, JsMath, arr, fin, number, number_or0, string_of, truthy};
use crate::parcels::{Corner, centroid, clean_parcel, parcel_labels};
use crate::pipes::Analysis;
use crate::plant_labels::{Box4, Request, place_labels};
use crate::siteplan_words::w;
use crate::tin::Contour;

pub const MAX_TILES: usize = 60;
pub const KINDS: [&str; 7] = ["cover", "site", "grading", "utility", "erosion", "planting", "lighting"];
const INK: &str = "#000000";
const GREY: &str = "#6b6b6b";

fn fixed(v: Option<f64>, n: usize) -> String {
    match v {
        Some(x) if x.is_finite() => js::to_fixed(x, n),
        _ => "-".to_string(),
    }
}
fn xy(x: f64, y: f64) -> Value {
    json!({ "x": x, "y": y })
}
fn pxy(p: &P2) -> Value {
    xy(p.x, p.y)
}
fn pts_of(v: Option<&Value>) -> Vec<P2> {
    arr(v).iter().map(|p| P2 { x: js::numf(p.get("x")), y: js::numf(p.get("y")) }).collect()
}
fn len_of(v: Option<&Value>) -> usize {
    match v {
        Some(Value::Array(a)) => a.len(),
        _ => 0,
    }
}

// ------------------------------------------------------------------ what there is to draw
/// `hasUtility(s)`.
pub fn has_utility(s: &Value) -> bool {
    let n = |a: &str, b: &str| len_of(s.get(a).and_then(|o| o.get(b))) > 0;
    n("network", "pipes") || n("network", "structures") || n("water", "nodes") || n("utilities", "runs") || n("utilities", "nodes")
}
/// `onErosion(s)`: the erosion records that are on.
pub fn on_erosion(s: &Value) -> Vec<Value> {
    arr(s.get("erosion")).iter().filter(|r| truthy(r.get("on"))).cloned().collect()
}
/// `hasPlanting(ls)`.
pub fn has_planting(ls: Option<&Value>) -> bool {
    let Some(ls) = ls.filter(|v| truthy(Some(v))) else { return false };
    ["plants", "beds", "hedges", "areas"].iter().any(|k| len_of(ls.get(k)) > 0)
}
/// `hasSite(s)`.
pub fn has_site(s: &Value) -> bool {
    ["parcels", "pads", "masses", "parking", "alignments"].iter().any(|k| len_of(s.get(k)) > 0)
        || len_of(s.get("landscape").and_then(|l| l.get("hardscape"))) > 0
}

/// `availability(project, { lighting, lightingState })`: for each kind, `null` (it can be drawn) or the reason it cannot.
/// `has_ground` is `project.eg().surface` being there; `lighting` is the add-on's outdoor plan (or none).
pub fn availability(state: &Value, has_ground: bool, lighting: Option<&Value>, lighting_state: &str) -> Value {
    let why = |ok: bool, key: &str| if ok { Value::Null } else { Value::String(w(key, &[])) };
    let lit = lighting.is_some_and(|l| len_of(l.get("luminaires")) > 0);
    json!({
        "cover": null,
        "site": why(has_site(state), "sp.why.site"),
        "grading": why(has_ground, "sp.why.grading"),
        "utility": why(has_utility(state), "sp.why.utility"),
        "erosion": why(!on_erosion(state).is_empty() || len_of(state.get("ponds")) > 0, "sp.why.erosion"),
        "planting": why(has_planting(state.get("landscape")), "sp.why.planting"),
        "lighting": why(lit, if lighting_state == "nolayout" { "sp.why.nolayout" } else { "sp.why.noaddon" }),
    })
}

// ------------------------------------------------------------------ the add-on's outdoor layout, in the project's units
/// A box of extents in ground units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Extents {
    pub min_x: f64,
    pub max_x: f64,
    pub min_y: f64,
    pub max_y: f64,
}

/// `lightingPlan(project, raw)`: the add-on's outdoor layout (millimetres from its area's corner) in the project's units; none
/// when it belongs to another drawing or sits outside the site. `ext` is `siteExtents(project)` (without lighting).
pub fn lighting_plan(state: &Value, raw: &Value, ext: Option<Extents>) -> Option<Value> {
    let origin = raw.get("origin").filter(|o| truthy(Some(o)))?;
    if len_of(raw.get("luminaires")) == 0 {
        return None;
    }
    let units = if state.get("units").and_then(Value::as_str) == Some("m") { "m" } else { "ft" };
    if origin.get("units").and_then(Value::as_str) != Some(units) {
        return None;
    }
    let k = if units == "m" { 1000.0 } else { 304.8 };
    let (ox, oy) = (js::numf(origin.get("x")), js::numf(origin.get("y")));
    let at = |x: f64, y: f64| (ox + x / k, oy + y / k);
    let lums = arr(raw.get("luminaires"));
    let mut names: Vec<Value> = Vec::new();
    for l in lums {
        let n = l.get("name").cloned().unwrap_or(Value::Null);
        if !names.contains(&n) {
            names.push(n);
        }
    }
    let tag_of = |n: Option<&Value>| -> String {
        let i = names.iter().position(|q| Some(q) == n).unwrap_or(0);
        char::from(65 + (i % 26) as u8).to_string()
    };
    let pair = |p: &Value| (js::numf(p.get(0)), js::numf(p.get(1)));
    let outline: Vec<Value> = arr(raw.get("outline"))
        .iter()
        .map(|p| {
            let (x, y) = pair(p);
            let (a, b) = at(x, y);
            xy(a, b)
        })
        .collect();
    let luminaires: Vec<Value> = lums
        .iter()
        .map(|l| {
            let (a, b) = at(js::numf(l.get("x")), js::numf(l.get("y")));
            let mut m = Map::new();
            m.insert("x".into(), js::jnum(a));
            m.insert("y".into(), js::jnum(b));
            m.insert("tag".into(), Value::String(tag_of(l.get("name"))));
            for key in ["name", "lumens", "watts"] {
                if let Some(v) = l.get(key) {
                    m.insert(key.into(), v.clone());
                }
            }
            Value::Object(m)
        })
        .collect();
    let grid: Vec<Value> = arr(raw.get("grid"))
        .iter()
        .map(|p| {
            let (a, b) = at(js::numf(p.get("x")), js::numf(p.get("y")));
            let mut m = Map::new();
            m.insert("x".into(), js::jnum(a));
            m.insert("y".into(), js::jnum(b));
            if let Some(v) = p.get("v") {
                m.insert("v".into(), v.clone());
            }
            Value::Object(m)
        })
        .collect();
    let iso: Vec<Value> = arr(raw.get("iso"))
        .iter()
        .map(|i| {
            let lines: Vec<Value> = arr(i.get("segments"))
                .iter()
                .map(|g| {
                    Value::Array(
                        arr(Some(g))
                            .iter()
                            .map(|p| {
                                let (x, y) = pair(p);
                                let (a, b) = at(x, y);
                                xy(a, b)
                            })
                            .collect(),
                    )
                })
                .collect();
            let mut m = Map::new();
            if let Some(v) = i.get("level") {
                m.insert("level".into(), v.clone());
            }
            m.insert("lines".into(), Value::Array(lines));
            Value::Object(m)
        })
        .collect();
    let schedule: Vec<Value> = names
        .iter()
        .map(|n| {
            let mine: Vec<&Value> = lums.iter().filter(|l| l.get("name") == Some(n)).collect();
            let mut m = Map::new();
            m.insert("tag".into(), Value::String(tag_of(Some(n))));
            m.insert("name".into(), n.clone());
            m.insert("qty".into(), Value::from(mine.len() as u64));
            for key in ["lumens", "watts"] {
                if let Some(v) = mine.first().and_then(|l| l.get(key)) {
                    m.insert(key.into(), v.clone());
                }
            }
            Value::Object(m)
        })
        .collect();
    let mut plan = Map::new();
    plan.insert("outline".into(), Value::Array(outline));
    plan.insert("luminaires".into(), Value::Array(luminaires.clone()));
    plan.insert("grid".into(), Value::Array(grid));
    plan.insert("iso".into(), Value::Array(iso));
    for key in ["min", "max", "avg"] {
        if let Some(v) = raw.get(key) {
            plan.insert(key.into(), v.clone());
        }
    }
    plan.insert("schedule".into(), Value::Array(schedule));
    if let Some(e) = ext {
        let inside = luminaires.iter().any(|p| {
            let (x, y) = (js::numf(p.get("x")), js::numf(p.get("y")));
            x >= e.min_x && x <= e.max_x && y >= e.min_y && y <= e.max_y
        });
        if !inside {
            return None;
        }
    }
    Some(Value::Object(plan))
}

// ------------------------------------------------------------------ extents and tiles
/// `siteExtents(project, lighting)`: the box round everything the site holds, 4 % wider. `ground_outline` is the existing
/// ground's outline loops (used only when nothing else gives a point).
pub fn site_extents(state: &Value, lighting: Option<&Value>, ground_outline: &dyn Fn() -> Vec<Vec<P2>>) -> Option<Extents> {
    let mut pts: Vec<(f64, f64)> = Vec::new();
    let mut add = |p: Option<&Value>| {
        if let Some(p) = p
            && let (Some(x), Some(y)) = (fin(p.get("x")), fin(p.get("y")))
        {
            pts.push((x, y));
        }
    };
    for key in ["parcels", "pads", "masses"] {
        for p in arr(state.get(key)) {
            arr(p.get("pts")).iter().for_each(|q| add(Some(q)));
        }
    }
    for r in arr(state.get("parking")) {
        arr(r.get("boundary")).iter().for_each(|q| add(Some(q)));
    }
    for n in arr(state.get("network").and_then(|n| n.get("structures"))) {
        add(Some(n));
    }
    for n in arr(state.get("water").and_then(|n| n.get("nodes"))) {
        add(Some(n));
    }
    for r in arr(state.get("utilities").and_then(|n| n.get("runs"))) {
        arr(r.get("pts")).iter().for_each(|q| add(Some(q)));
    }
    let ls = state.get("landscape");
    for h in arr(ls.and_then(|l| l.get("hardscape"))) {
        arr(h.get("pts")).iter().for_each(|q| add(Some(q)));
    }
    for b in arr(ls.and_then(|l| l.get("beds"))) {
        arr(b.get("pts")).iter().for_each(|q| add(Some(q)));
    }
    for q in arr(ls.and_then(|l| l.get("plants"))) {
        add(Some(q));
    }
    for a in arr(state.get("alignments")) {
        arr(a.get("pis")).iter().for_each(|q| add(Some(q)));
    }
    for r in arr(state.get("erosion")) {
        let g = r.get("geom");
        for q in arr(g.and_then(|g| g.get("pts"))) {
            add(Some(&xy(js::numf(q.get(0)), js::numf(q.get(1)))));
        }
        if let Some(at) = g.and_then(|g| g.get("at")).filter(|a| truthy(Some(a))) {
            add(Some(&xy(js::numf(at.get(0)), js::numf(at.get(1)))));
        }
    }
    for l in arr(lighting.and_then(|l| l.get("luminaires"))) {
        add(Some(l));
    }
    if pts.is_empty() {
        for lp in ground_outline() {
            for p in lp {
                if p.x.is_finite() && p.y.is_finite() {
                    pts.push((p.x, p.y));
                }
            }
        }
    }
    if pts.is_empty() {
        return None;
    }
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for (x, y) in &pts {
        min_x = min_x.min(*x);
        max_x = max_x.max(*x);
        min_y = min_y.min(*y);
        max_y = max_y.max(*y);
    }
    let p = (max_x - min_x).max(max_y - min_y) * 0.04;
    let pad = if p == 0.0 || p.is_nan() { 1.0 } else { p };
    Some(Extents { min_x: min_x - pad, max_x: max_x + pad, min_y: min_y - pad, max_y: max_y + pad })
}

/// A tile of a plan.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tile {
    pub index: usize,
    pub r: usize,
    pub c: usize,
    pub min_x: f64,
    pub max_x: f64,
    pub min_y: f64,
    pub max_y: f64,
}
/// `tileGrid(box, tw, th)`: tiles of `tw` by `th` (ground units) centred over the box; row 0 is the north row.
pub fn tile_grid(b: &Extents, tw: f64, th: f64) -> (usize, usize, Vec<Tile>) {
    let count = |span: f64, size: f64| js::max(1.0, (span / size - 1e-9).ceil());
    let cols = count(b.max_x - b.min_x, tw) as usize;
    let rows = count(b.max_y - b.min_y, th) as usize;
    let x0 = (b.min_x + b.max_x) / 2.0 - (cols as f64 * tw) / 2.0;
    let y1 = (b.min_y + b.max_y) / 2.0 + (rows as f64 * th) / 2.0;
    let mut tiles = Vec::new();
    for r in 0..rows {
        for c in 0..cols {
            tiles.push(Tile {
                index: r * cols + c + 1,
                r,
                c,
                min_x: x0 + c as f64 * tw,
                max_x: x0 + (c + 1) as f64 * tw,
                min_y: y1 - (r + 1) as f64 * th,
                max_y: y1 - r as f64 * th,
            });
        }
    }
    (cols, rows, tiles)
}

// ------------------------------------------------------------------ drawing helpers (page millimetres)
/// The strokes and texts of one sheet, in page millimetres (`sh.chrome`, `sh.chromeTexts`).
#[derive(Clone, Debug, Default)]
pub struct Sheet {
    pub chrome: Vec<Value>,
    pub chrome_texts: Vec<Value>,
}

/// `line(sh, pts, width, color, extra)`.
pub fn line(sh: &mut Sheet, pts: Value, width: f64, color: &str, extra: &[(&str, Value)]) {
    let mut m = Map::new();
    m.insert("color".into(), json!(color));
    m.insert("width".into(), js::jnum(width));
    m.insert("pts".into(), pts);
    for (k, v) in extra {
        m.insert((*k).into(), v.clone());
    }
    sh.chrome.push(Value::Object(m));
}
/// `box(sh, x0, y0, x1, y1, width, color)`: a closed rectangle.
pub fn box_(sh: &mut Sheet, x0: f64, y0: f64, x1: f64, y1: f64, width: f64, color: &str) {
    line(sh, json!([xy(x0, y0), xy(x1, y0), xy(x1, y1), xy(x0, y1)]), width, color, &[("closed", json!(true))]);
}
/// `northArrow(sh, x, y)`.
pub fn north_arrow(sh: &mut Sheet, x: f64, y: f64) {
    line(sh, json!([xy(x, y - 6.0), xy(x, y + 8.0)]), 0.35, INK, &[]);
    line(sh, json!([xy(x - 3.0, y + 3.0), xy(x, y + 8.0), xy(x + 3.0, y + 3.0)]), 0.35, INK, &[]);
    sh.chrome_texts.push(json!({ "color": INK, "x": x, "y": y + 10.0, "h": 3.0, "rot": 0.0, "text": "N", "align": "center" }));
}
/// `mmItems(sh, items, colors)`: scene items in page millimetres drawn as strokes and texts.
pub fn mm_items(sh: &mut Sheet, items: &[Value], colors: &HashMap<String, String>) {
    for it in items {
        let layer = string_of(it.get("layer"));
        let color = match it.get("color") {
            Some(c) if truthy(Some(c)) => string_of(Some(c)),
            _ => colors.get(&layer).filter(|c| !c.is_empty()).cloned().unwrap_or_else(|| INK.to_string()),
        };
        match it.get("kind").and_then(Value::as_str) {
            Some("poly") => {
                let width = match it.get("width") {
                    Some(v) if truthy(Some(v)) => number(Some(v)),
                    _ => 0.25,
                };
                let mut extra = vec![("closed", json!(truthy(it.get("closed"))))];
                if let Some(d) = it.get("dash").filter(|d| truthy(Some(d))) {
                    extra.push(("dash", d.clone()));
                }
                line(sh, it.get("pts").cloned().unwrap_or(Value::Null), width, &color, &extra);
            }
            Some("segs") => {
                let segs: Vec<Value> = arr(it.get("segs"))
                    .iter()
                    .map(|g| json!([xy(js::numf(g.get(0)), js::numf(g.get(1))), xy(js::numf(g.get(2)), js::numf(g.get(3)))]))
                    .collect();
                sh.chrome.push(json!({ "color": color, "width": 0.18, "segs": segs }));
            }
            Some("arc") => {
                let c = it.get("c");
                sh.chrome.push(json!({ "color": color, "width": 0.25, "arc": {
                    "x": c.and_then(|c| c.get("x")).cloned().unwrap_or(Value::Null), "y": c.and_then(|c| c.get("y")).cloned().unwrap_or(Value::Null),
                    "r": it.get("r").cloned().unwrap_or(Value::Null), "a0": it.get("a0").cloned().unwrap_or(Value::Null), "a1": it.get("a1").cloned().unwrap_or(Value::Null) } }));
            }
            Some("text") => {
                let mut m = Map::new();
                m.insert("color".into(), json!(color));
                m.insert("x".into(), it.get("x").cloned().unwrap_or(Value::Null));
                m.insert("y".into(), it.get("y").cloned().unwrap_or(Value::Null));
                m.insert("h".into(), it.get("mm").cloned().unwrap_or(Value::Null));
                m.insert("rot".into(), js::jnum(number_or0(it.get("rot"))));
                m.insert("text".into(), it.get("text").cloned().unwrap_or(Value::Null));
                for k in ["align", "middle"] {
                    if let Some(v) = it.get(k) {
                        m.insert(k.into(), v.clone());
                    }
                }
                sh.chrome_texts.push(Value::Object(m));
            }
            _ => {}
        }
    }
}

// ------------------------------------------------------------------ items (ground units) for each plan
/// `byPrefix(items, list)`: the items whose layer starts with one of the prefixes.
pub fn by_prefix(items: &[Value], list: &[&str]) -> Vec<Value> {
    items
        .iter()
        .filter(|it| {
            let l = string_of(it.get("layer"));
            list.iter().any(|p| l.starts_with(p))
        })
        .cloned()
        .collect()
}
fn merge(m: &mut Map<String, Value>, extra: &[(&str, Value)]) {
    for (k, v) in extra {
        m.insert((*k).into(), v.clone());
    }
}
/// `poly(layer, pts, extra)`.
pub fn poly(layer: &str, pts: Value, extra: &[(&str, Value)]) -> Value {
    let mut m = Map::new();
    m.insert("layer".into(), json!(layer));
    m.insert("kind".into(), json!("poly"));
    m.insert("pts".into(), pts);
    merge(&mut m, extra);
    Value::Object(m)
}
/// `word(layer, x, y, s, extra)`.
pub fn word(layer: &str, x: f64, y: f64, s: &str, extra: &[(&str, Value)]) -> Value {
    let mut m = Map::new();
    for (k, v) in [
        ("layer", json!(layer)),
        ("kind", json!("text")),
        ("x", js::jnum(x)),
        ("y", js::jnum(y)),
        ("rot", json!(0.0)),
        ("mm", json!(1.8)),
        ("align", json!("center")),
        ("middle", json!(true)),
        ("text", json!(s)),
        ("color", json!(INK)),
    ] {
        m.insert(k.into(), v);
    }
    merge(&mut m, extra);
    Value::Object(m)
}
/// `circlePts(c, r, n)`.
pub fn circle_pts(c: &P2, r: f64, n: usize) -> Value {
    Value::Array(
        (0..n)
            .map(|i| {
                let a = 2.0 * std::f64::consts::PI * i as f64 / n as f64;
                xy(c.x + r * a.jcos(), c.y + r * a.jsin())
            })
            .collect(),
    )
}
/// `readable(a)`: the angle turned so that text along it reads left to right.
pub fn readable(a: f64) -> f64 {
    let c = a.jcos();
    if c < -1e-9 || (c.abs() <= 1e-9 && a.jsin() < 0.0) { a + std::f64::consts::PI } else { a }
}
/// `pathLen(pts)`.
pub fn path_len(pts: &[P2]) -> f64 {
    pts.windows(2).fold(0.0, |s, w2| s + (w2[1].x - w2[0].x).hypot2(w2[1].y - w2[0].y))
}
/// A point on a path and the direction of its course there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AtPath {
    pub x: f64,
    pub y: f64,
    pub dir: f64,
}
/// `pointAt(pts, f)`: the point `f` (0..1) of the way along a path. None for an empty path (the JS throws).
pub fn point_at(pts: &[P2], f: f64) -> Option<AtPath> {
    let mut d = f * path_len(pts);
    for i in 1..pts.len() {
        let (a, b) = (pts[i - 1], pts[i]);
        let l = (b.x - a.x).hypot2(b.y - a.y);
        if d <= l || i == pts.len() - 1 {
            let k = if l != 0.0 { js::min(1.0, d / l) } else { 0.0 };
            return Some(AtPath { x: a.x + (b.x - a.x) * k, y: a.y + (b.y - a.y) * k, dir: (b.y - a.y).jatan2(b.x - a.x) });
        }
        d -= l;
    }
    pts.first().map(|p| AtPath { x: p.x, y: p.y, dir: 0.0 })
}
fn overlap(a: &Box4, b: &Box4) -> bool {
    a.x0 < b.x1 && b.x0 < a.x1 && a.y0 < b.y1 && b.y0 < a.y1
}
/// `rotBox(x, y, rot, len, h)`: the box round a rotated label.
pub fn rot_box(x: f64, y: f64, rot: f64, len: f64, h: f64) -> Box4 {
    let (c, s) = (rot.jcos().abs(), rot.jsin().abs());
    let hw = (len * c + h * s) / 2.0;
    let hh = (len * s + h * c) / 2.0;
    Box4 { x0: x - hw, x1: x + hw, y0: y - hh, y1: y + hh }
}
/// `alongLabel(pts, s, { u, mm, off, taken, layer, color })`: a label along a line, tried at several places along it (the middle
/// first) until it sits on no label already there; `taken` grows.
pub fn along_label(pts: &[P2], s: &str, u: f64, mm: f64, off: f64, taken: &mut Vec<Box4>, layer: &str, color: &str) -> Value {
    let h = mm * u;
    let len = js::len16(s) as f64 * h * 0.62;
    let mut first: Option<(Value, Box4)> = None;
    for f in [0.5, 0.35, 0.65, 0.22, 0.78, 0.12, 0.88] {
        let Some(p) = point_at(pts, f) else { break };
        let rot = readable(p.dir);
        let (nx, ny) = (-rot.jsin(), rot.jcos());
        for side in [1.0, -1.0] {
            let x = p.x + nx * side * (off * u + h / 2.0);
            let y = p.y + ny * side * (off * u + h / 2.0);
            let b = rot_box(x, y, rot, len, h);
            let it = word(layer, x, y, s, &[("rot", js::jnum(rot)), ("mm", js::jnum(mm)), ("color", json!(color))]);
            if !taken.iter().any(|q| overlap(q, &b)) {
                taken.push(b);
                return it;
            }
            if first.is_none() {
                first = Some((it, b));
            }
        }
    }
    match first {
        Some((it, b)) => {
            taken.push(b);
            it
        }
        None => Value::Null,
    }
}

/// A point label request: where, the symbol radius (none = 1.2 mm on paper) and the lines.
#[derive(Clone, Debug)]
pub struct PointReq {
    pub x: f64,
    pub y: f64,
    pub r: Option<f64>,
    pub lines: Vec<String>,
}
/// `pointLabels(reqs, { u, mm, taken, layer, color })`: point labels placed by the landscape label placer.
pub fn point_labels(reqs: &[PointReq], u: f64, mm: f64, taken: &mut Vec<Box4>, layer: &str, color: &str) -> Vec<Value> {
    let h = mm * u;
    let mut out = Vec::new();
    if reqs.is_empty() {
        return out;
    }
    let rs: Vec<Request> = reqs
        .iter()
        .enumerate()
        .map(|(i, r)| Request { id: i, ax: r.x, ay: r.y, r: r.r.unwrap_or(1.2 * u), lines: r.lines.clone(), leader: false })
        .collect();
    for p in place_labels(&rs, h, taken, 500) {
        taken.push(p.bx);
        for (k, l) in p.lines.iter().enumerate() {
            out.push(word(
                layer,
                p.x,
                p.y - k as f64 * h * 1.25,
                l,
                &[("mm", js::jnum(mm)), ("align", json!(p.align)), ("middle", json!(false)), ("color", json!(color))],
            ));
        }
        if let Some((from, to)) = p.leader {
            out.push(poly(layer, json!([xy(from.0, from.1), xy(to.0, to.1)]), &[("color", json!(GREY)), ("width", json!(0.1))]));
        }
    }
    out
}

/// `landscapeItems(project, u, index, { plants, paving })`: the paving's and the planting's scene items. The two lists are the
/// hardscape module's `hardSceneItems` and the planting module's `sceneItems`, given by the caller (computed there).
pub fn landscape_items(
    state: &Value,
    paving: bool,
    plants: bool,
    hard: &dyn Fn() -> Vec<Value>,
    plant: &dyn Fn() -> Vec<Value>,
) -> Vec<Value> {
    let mut items = Vec::new();
    if !state.get("landscape").is_some_and(|l| truthy(Some(l))) {
        return items;
    }
    if paving {
        items.extend(hard());
    }
    if plants {
        items.extend(plant());
    }
    items
}

/// `computeLot(rec, { units })` (parking-apply.js) without a street list: the layout, drains and graded dish of a record.
pub fn compute_lot(rec: &Value, units: &str) -> Value {
    let o = rec.get("opts").filter(|v| truthy(Some(v))).cloned().unwrap_or_else(|| json!({}));
    let u = if units == "m" { "m" } else { "ft" };
    let angle = match o.get("angle") {
        Some(a) if truthy(Some(a)) => a.clone(),
        _ => json!(90),
    };
    let region = o.get("region").and_then(Value::as_str).unwrap_or("");
    let mut dopts = Map::new();
    if let Some(r) = o.get("region") {
        dopts.insert("region".into(), r.clone());
    }
    dopts.insert("angle".into(), angle);
    if let Some(tr) = o.get("traffic") {
        dopts.insert("traffic".into(), tr.clone());
    }
    let d = crate::parking::defaults(u, Some(&Value::Object(dopts)));
    let mut lopts = o.as_object().cloned().unwrap_or_default();
    lopts.insert("units".into(), json!(u));
    let boundary = rec.get("boundary");
    let mut layout = crate::parking::layout(boundary, Some(&Value::Object(lopts)));
    let drains: Value = if len_of(o.get("drains")) > 0 {
        o.get("drains").cloned().unwrap_or(Value::Null)
    } else {
        let spacing = match o.get("drainSpacing") {
            Some(s) if truthy(Some(s)) => number(Some(s)),
            _ => number(d.get("drainSpacing")),
        };
        Value::Array(crate::parking::pick_drains(&layout, boundary.unwrap_or(&Value::Null), spacing))
    };
    let reg = crate::parking::region_of(region);
    let a = reg.get("accessible");
    let max_slope = match a.and_then(|a| a.get("maxSlope")) {
        Some(s) if truthy(Some(s)) => number(Some(s)),
        _ => 0.0208333,
    };
    let mut grade = if o.get("grade") == Some(&Value::Bool(false)) {
        Value::Null
    } else {
        let fall = match o.get("fallPct") {
            Some(f) if truthy(Some(f)) => number(Some(f)),
            _ => number(d.get("fallPct")),
        };
        crate::parking::dish_grade(
            boundary.unwrap_or(&Value::Null),
            &drains,
            None,
            Some(&json!({ "fallPct": fall, "units": u, "maxFallPct": max_slope * 100.0 })),
        )
    };
    let acc = number_or0(layout.get("counts").and_then(|c| c.get("accessible")));
    let have = number(grade.get("fallPct"));
    if grade.is_object()
        && acc != 0.0
        && have > max_slope * 100.0 + 1e-9
        && !arr(grade.get("problems")).iter().any(|p| p.get("code").and_then(Value::as_str) == Some("fall.steep"))
    {
        if let Some(ps) = grade.get_mut("problems").and_then(Value::as_array_mut) {
            ps.push(json!({ "code": "fall.steep", "have": have, "limit": max_slope * 100.0 }));
        }
    }
    if truthy(reg.get("unread"))
        && !arr(layout.get("problems")).iter().any(|p| p.get("code").and_then(Value::as_str) == Some("region.unread"))
    {
        let src = reg.get("source").cloned().unwrap_or(Value::Null);
        if let Some(ns) = layout.get_mut("notes").and_then(Value::as_array_mut) {
            ns.push(json!({ "code": "region.unread", "source": src }));
        }
    }
    json!({ "layout": layout, "drains": drains, "grade": grade, "access": null })
}

/// `parkingItems(project, u)`: each lot's scene items and its outline.
pub fn parking_items(state: &Value, u: f64) -> Vec<Value> {
    let units = state.get("units").and_then(Value::as_str).unwrap_or("ft");
    let mut out = Vec::new();
    for rec in arr(state.get("parking")) {
        let r = compute_lot(rec, units);
        out.extend(crate::parking::scene_items(r.get("layout").unwrap_or(&Value::Null), r.get("drains").unwrap_or(&Value::Null), 1.0 / u));
        out.push(poly(
            "C-SITE-PARK",
            rec.get("boundary").cloned().unwrap_or(Value::Null),
            &[("closed", json!(true)), ("width", json!(0.35))],
        ));
    }
    out
}
/// `lotStalls(project)`: `{ at, n, a, name }` for each lot.
pub fn lot_stalls(state: &Value) -> Vec<Value> {
    let units = state.get("units").and_then(Value::as_str).unwrap_or("ft");
    let mut out = Vec::new();
    for rec in arr(state.get("parking")) {
        let r = compute_lot(rec, units);
        let layout = r.get("layout").unwrap_or(&Value::Null);
        let c = layout.get("counts");
        let n = match c.and_then(|c| c.get("total")) {
            Some(v) if !v.is_null() => number(Some(v)),
            _ => len_of(layout.get("stalls")) as f64,
        };
        let corners: Vec<Corner> =
            arr(rec.get("boundary")).iter().map(|p| Corner { x: js::numf(p.get("x")), y: js::numf(p.get("y")), b: None }).collect();
        let at = centroid(&corners);
        let name = match rec.get("name") {
            Some(v) if truthy(Some(v)) => v.clone(),
            _ => json!(""),
        };
        out.push(json!({ "at": pxy(&at), "n": js::jnum(n), "a": js::jnum(number_or0(c.and_then(|c| c.get("accessible")))), "name": name }));
    }
    out
}

fn pad_name(p: &Value) -> String {
    match p.get("name") {
        Some(n) if truthy(Some(n)) => string_of(Some(n)),
        _ => t("scene.pad.default", &[]),
    }
}
fn recolor(items: Vec<Value>, color: &str) -> Vec<Value> {
    items
        .into_iter()
        .map(|mut it| {
            if let Some(o) = it.as_object_mut() {
                o.insert("color".into(), json!(color));
            }
            it
        })
        .collect()
}
fn ink_default(items: Vec<Value>) -> Vec<Value> {
    items
        .into_iter()
        .map(|mut it| {
            if let Some(o) = it.as_object_mut()
                && !truthy(o.get("color"))
            {
                o.insert("color".into(), json!(INK));
            }
            it
        })
        .collect()
}
fn is_pad_text(it: &Value) -> bool {
    it.get("kind").and_then(Value::as_str) == Some("text") && it.get("layer").and_then(Value::as_str) == Some("C-GRAD-PADS")
}
fn parcel_outlines(state: &Value, items: &mut Vec<Value>) {
    for p in arr(state.get("parcels")) {
        items.push(poly(
            "V-PROP",
            p.get("pts").cloned().unwrap_or(Value::Null),
            &[("closed", json!(true)), ("color", json!(GREY)), ("width", json!(0.3))],
        ));
    }
}
fn pad_outlines(state: &Value, items: &mut Vec<Value>, width: Option<f64>) {
    for p in arr(state.get("pads")) {
        let mut extra = vec![("closed", json!(true)), ("color", json!("#9a9a9a"))];
        if let Some(wd) = width {
            extra.push(("width", json!(wd)));
        }
        items.push(poly("C-GRAD-PADS", p.get("pts").cloned().unwrap_or(Value::Null), &extra));
    }
}

/// `siteItems(project, scene, u, index)`: the site plan's items. `scene_items` is the scene's item list at the sheet's scale;
/// `landscape` is `landscapeItems(..., { plants: false })`.
pub fn site_items(state: &Value, scene_items: &[Value], u: f64, landscape: Vec<Value>) -> Vec<Value> {
    let units = if state.get("units").and_then(Value::as_str) == Some("m") { "m" } else { "ft" };
    let mut items: Vec<Value> =
        ink_default(by_prefix(scene_items, &["C-GRAD-PADS", "C-GRAD-WALL", "C-ROAD-"]).into_iter().filter(|it| !is_pad_text(it)).collect());
    items.extend(recolor(landscape, "#555555"));
    items.extend(recolor(parking_items(state, u), "#444444"));
    for p in arr(state.get("pads")) {
        let corners: Vec<Corner> =
            arr(p.get("pts")).iter().map(|q| Corner { x: js::numf(q.get("x")), y: js::numf(q.get("y")), b: None }).collect();
        let c = centroid(&corners);
        let low = corners.iter().fold(f64::INFINITY, |m, q| js::min(m, q.y));
        let text = format!("{}  {}", pad_name(p), w("sp.padz", &[("z", F::from(fixed(Some(number(p.get("z"))), 2)))]));
        items.push(word("C-GRAD-PADS", c.x, low + 2.2 * u, &text, &[("mm", json!(1.7)), ("mask", json!(true))]));
    }
    for p in arr(state.get("parcels")) {
        let Some(pc) = clean_parcel(p) else { continue };
        for mut it in parcel_labels(&pc, units, u) {
            let is_text = it.get("kind").and_then(Value::as_str) == Some("text");
            if let Some(o) = it.as_object_mut() {
                o.insert("color".into(), json!(if is_text { INK } else { "#1a1a1a" }));
                if is_text {
                    o.remove("width");
                } else {
                    o.insert("width".into(), json!(0.6));
                }
            }
            items.push(it);
        }
    }
    for z in arr(state.get("zoning")) {
        let pid = z.get("parcel");
        let Some(p) = arr(state.get("parcels")).iter().find(|q| q.get("id") == pid) else { continue };
        let (Some(pc), Some(zone)) = (clean_parcel(p), crate::zoning::clean_zone(z, units)) else { continue };
        let env = crate::zoning::envelope(&pc.pts, &zone);
        let Some(poly_pts) = env.poly.filter(|q| q.len() >= 3) else { continue };
        let pv: Vec<Value> = poly_pts.iter().map(pxy).collect();
        items.push(poly(
            "C-SITE-SETB",
            Value::Array(pv),
            &[("closed", json!(true)), ("dash", json!([2.5, 1.5])), ("color", json!("#7a1f7a")), ("width", json!(0.3))],
        ));
        if let Some(q) = point_at(&poly_pts[..2], 0.5) {
            items.push(word(
                "C-SITE-SETB",
                q.x,
                q.y + 1.2 * u,
                &w("sp.setback", &[]),
                &[("mm", json!(1.5)), ("rot", js::jnum(readable(q.dir))), ("color", json!("#7a1f7a"))],
            ));
        }
    }
    for m in arr(state.get("masses")) {
        let Some(mass) = crate::massing::clean_mass(m, units) else { continue };
        for mut it in crate::massing::plan_items(&mass, units, u) {
            if let Some(o) = it.as_object_mut() {
                o.insert("color".into(), json!(INK));
                o.insert("width".into(), json!(0.7));
            }
            items.push(it);
        }
    }
    for l in lot_stalls(state) {
        let at = l.get("at").cloned().unwrap_or(Value::Null);
        let (ax, ay) = (js::numf(at.get("x")), js::numf(at.get("y")));
        items.push(word("C-SITE-PARK", ax, ay, &string_of(l.get("name")), &[("mm", json!(2.2)), ("mask", json!(true))]));
        let txt = w("sp.stalls", &[("n", F::from(number(l.get("n")))), ("a", F::from(number(l.get("a"))))]);
        items.push(word("C-SITE-PARK", ax, ay - 3.4 * u, &txt, &[("mm", json!(1.8)), ("mask", json!(true))]));
    }
    items
}

/// `changedRuns(c, eg, tol)`: the runs of a contour where the graded ground differs from the existing ground. `elev` is
/// `eg.elevationAt(x, y)` (NaN when there is none).
pub fn changed_runs(pts_in: &[P2], closed: bool, z: f64, elev: &dyn Fn(f64, f64) -> f64, tol: f64) -> Vec<Vec<P2>> {
    let mut pts: Vec<P2> = pts_in.to_vec();
    if closed && let Some(f) = pts_in.first() {
        pts.push(*f);
    }
    let mut runs: Vec<Vec<P2>> = Vec::new();
    let mut open = false;
    let mut prev: Option<P2> = None;
    for p in pts {
        let e = elev(p.x, p.y);
        let d = !e.is_finite() || (e - z).abs() > tol;
        if d {
            if !open {
                runs.push(prev.into_iter().collect());
                open = true;
            }
            if let Some(r) = runs.last_mut() {
                r.push(p);
            }
        } else if open {
            if let Some(r) = runs.last_mut() {
                r.push(p);
            }
            open = false;
        }
        prev = Some(p);
    }
    runs.into_iter().filter(|r| r.len() >= 2).collect()
}

/// `contourSets(project)`: `{ existing, proposed, interval }`. `existing` is the existing ground's contours (none = no ground),
/// `graded` the graded ground's when it is not the existing ground; `elev` is the existing ground's `elevationAt`.
pub fn contour_sets(display: &Value, existing: Option<&[Contour]>, graded: Option<&[Contour]>, elev: &dyn Fn(f64, f64) -> f64) -> Value {
    let interval = match number_or0(display.get("interval")) {
        0.0 => 1.0,
        i => i,
    };
    let major = interval
        * match number_or0(display.get("major")) {
            0.0 => 5.0,
            m => m,
        };
    let is_major = |z: f64| (z / major - js::round(z / major)).abs() < 1e-6;
    let mut ex = Vec::new();
    if let Some(list) = existing {
        for c in list {
            ex.push(
                json!({ "z": js::jnum(c.z), "pts": c.pts.iter().map(pxy).collect::<Vec<_>>(), "closed": c.closed, "major": is_major(c.z) }),
            );
        }
    }
    let mut proposed = Vec::new();
    if existing.is_some()
        && let Some(list) = graded
    {
        for c in list {
            for run in changed_runs(&c.pts, c.closed, c.z, elev, js::max(0.02, interval * 0.02)) {
                proposed.push(json!({ "z": js::jnum(c.z), "pts": run.iter().map(pxy).collect::<Vec<_>>(), "major": is_major(c.z) }));
            }
        }
    }
    json!({ "existing": ex, "proposed": proposed, "interval": js::jnum(interval) })
}

fn value_pts(v: Option<&Value>) -> Vec<P2> {
    pts_of(v)
}

/// `gradingItems(project, scene, u)` → `{ items, sets }`.
pub fn grading_items(state: &Value, scene_items: &[Value], u: f64, sets: Value) -> (Vec<Value>, Value) {
    let prefixes = ["C-GRAD-PADS", "C-GRAD-WALL", "C-GRAD-DAYL", "C-GRAD-SLOP", "L-GRAD-", "C-ROAD-CORR"];
    let mut items: Vec<Value> = ink_default(by_prefix(scene_items, &prefixes).into_iter().filter(|it| !is_pad_text(it)).collect());
    parcel_outlines(state, &mut items);
    let interval = number(sets.get("interval"));
    let dec = if interval % 1.0 != 0.0 { 2 } else { 0 };
    let mut taken: Vec<Box4> = Vec::new();
    for (list, ex) in [(sets.get("existing"), true), (sets.get("proposed"), false)] {
        for c in arr(list) {
            let is_major = truthy(c.get("major"));
            let layer = if ex { "C-TOPO-EXST" } else { "C-TOPO-PROP" };
            let width = if is_major {
                if ex { 0.3 } else { 0.55 }
            } else if ex {
                0.13
            } else {
                0.22
            };
            let mut extra = vec![
                ("closed", json!(truthy(c.get("closed")) && ex)),
                ("color", json!(if ex { "#808080" } else { INK })),
                ("width", json!(width)),
            ];
            if ex {
                extra.push(("dash", json!([1.6, 1])));
            }
            items.push(poly(layer, c.get("pts").cloned().unwrap_or(Value::Null), &extra));
            let pts = value_pts(c.get("pts"));
            if is_major && path_len(&pts) > 25.0 * u {
                items.push(along_label(
                    &pts,
                    &fixed(Some(number(c.get("z"))), dec),
                    u,
                    1.8,
                    -0.9,
                    &mut taken,
                    layer,
                    if ex { "#606060" } else { INK },
                ));
            }
        }
    }
    let mut spots: Vec<PointReq> = Vec::new();
    for p in arr(state.get("pads")) {
        let corners: Vec<Corner> =
            arr(p.get("pts")).iter().map(|q| Corner { x: js::numf(q.get("x")), y: js::numf(q.get("y")), b: None }).collect();
        let c = centroid(&corners);
        items.push(word("C-GRAD-PADS", c.x, c.y + 1.4 * u, &pad_name(p), &[("mm", json!(2.2)), ("mask", json!(true))]));
        let zt = w("sp.padz", &[("z", F::from(fixed(Some(number(p.get("z"))), 2)))]);
        items.push(word("C-GRAD-PADS", c.x, c.y - 1.8 * u, &zt, &[("mm", json!(2)), ("mask", json!(true))]));
        taken.push(Box4 { x0: c.x - 14.0 * u, x1: c.x + 14.0 * u, y0: c.y - 4.0 * u, y1: c.y + 4.0 * u });
        for q in arr(p.get("pts")) {
            let (qx, qy) = (js::numf(q.get("x")), js::numf(q.get("y")));
            let z = fin(q.get("z")).unwrap_or_else(|| number(p.get("z")));
            items.push(poly("C-GRAD-SPOT", json!([xy(qx - 0.8 * u, qy), xy(qx + 0.8 * u, qy)]), &[("color", json!(INK))]));
            items.push(poly("C-GRAD-SPOT", json!([xy(qx, qy - 0.8 * u), xy(qx, qy + 0.8 * u)]), &[("color", json!(INK))]));
            spots.push(PointReq { x: qx, y: qy, r: None, lines: vec![fixed(Some(z), 2)] });
        }
    }
    items.extend(point_labels(&spots, u, 1.6, &mut taken, "C-GRAD-SPOT", INK));
    (items, sets)
}

fn letter_of(kind: &str) -> &'static str {
    match kind {
        "storm" => "SD",
        "sanitary" => "SS",
        "water" => "W",
        "sewer" => "SS",
        "gas" => "G",
        "power" => "E",
        "telecom" => "T",
        _ => "",
    }
}
/// `STYLE[kind]` (storm's for a kind it has none for): `(color, width, dash)`.
pub fn style_of_kind(kind: &str) -> (&'static str, f64, Option<Vec<f64>>) {
    match kind {
        "sanitary" | "sewer" => ("#3a7a1f", 0.6, Some(vec![6.0, 1.5])),
        "water" => ("#1e48c8", 0.45, Some(vec![3.0, 1.2])),
        "gas" => ("#a07800", 0.4, Some(vec![1.5, 1.0])),
        "power" => ("#b00000", 0.4, Some(vec![4.0, 1.0, 0.5, 1.0])),
        "telecom" => ("#8a1f86", 0.4, Some(vec![1.0, 1.0])),
        _ => ("#0b6a75", 0.6, None),
    }
}

fn id_key(v: Option<&Value>) -> String {
    string_of(v)
}
/// `utilityData(project)`: the networks a project holds: `{ runs, points, rows, used }`. `check` is `project.networkCheck()`.
pub fn utility_data(state: &Value, check: Option<&Analysis>) -> Value {
    let u = if state.get("units").and_then(Value::as_str) == Some("m") { "mm" } else { "in" };
    let mut runs: Vec<Value> = Vec::new();
    let mut points: Vec<Value> = Vec::new();
    let mut rows: Vec<Value> = Vec::new();
    let mut used: Vec<String> = Vec::new();
    let mut use_kind = |k: String, used: &mut Vec<String>| {
        if !used.contains(&k) {
            used.push(k);
        }
    };
    let net = state.get("network").filter(|n| truthy(Some(n)));
    if let Some(net) = net.filter(|n| len_of(n.get("structures")) > 0) {
        let kind = if net.get("type").and_then(Value::as_str) == Some("sanitary") { "sanitary" } else { "storm" };
        let by: HashMap<String, &Value> = arr(net.get("structures")).iter().map(|x| (id_key(x.get("id")), x)).collect();
        use_kind(kind.to_string(), &mut used);
        let pipes = arr(net.get("pipes"));
        for p in pipes {
            let (Some(a), Some(b)) = (by.get(&id_key(p.get("from"))), by.get(&id_key(p.get("to")))) else { continue };
            let slope = check.and_then(|c| c.pipes.iter().find(|(k, _)| *k == id_key(p.get("id")))).and_then(|(_, i)| i.slope);
            let mut label = format!("{} {} {}", string_of(p.get("name")), fixed(Some(number(p.get("dia"))), 0), u);
            if let Some(s) = slope.filter(|s| s.is_finite()) {
                label.push_str(&format!(" @ {}%", fixed(Some(s * 100.0), 2)));
            }
            runs.push(json!({ "kind": kind, "pts": [pxy(&P2 { x: js::numf(a.get("x")), y: js::numf(a.get("y")) }), pxy(&P2 { x: js::numf(b.get("x")), y: js::numf(b.get("y")) })], "label": label }));
        }
        for x in arr(net.get("structures")) {
            let st = check.and_then(|c| c.structs.iter().find(|(k, _)| *k == id_key(x.get("id")))).map(|(_, s)| s);
            let pi = |pid: &str| pipes.iter().find(|p| id_key(p.get("id")) == pid);
            let ins: Vec<f64> =
                st.map(|s| s.ins.iter().filter_map(|i| pi(i).and_then(|p| fin(p.get("invDn")))).collect()).unwrap_or_default();
            let outs: Vec<f64> =
                st.map(|s| s.outs.iter().filter_map(|i| pi(i).and_then(|p| fin(p.get("invUp")))).collect()).unwrap_or_default();
            points.push(json!({ "kind": kind, "x": x.get("x").cloned().unwrap_or(Value::Null), "y": x.get("y").cloned().unwrap_or(Value::Null), "name": x.get("name").cloned().unwrap_or(Value::Null), "structure": true }));
            let rim = st.and_then(|s| s.rim).or_else(|| fin(x.get("rim")));
            let join = |v: &[f64]| {
                if v.is_empty() { "-".to_string() } else { v.iter().map(|q| fixed(Some(*q), 2)).collect::<Vec<_>>().join(", ") }
            };
            rows.push(json!([
                x.get("name").cloned().unwrap_or(Value::Null),
                format!("{} ({})", w("sp.type.structure", &[]), letter_of(kind)),
                fixed(rim, 2),
                join(&ins),
                join(&outs)
            ]));
        }
    }
    let water = state.get("water");
    if let Some(wt) = water.filter(|x| len_of(x.get("nodes")) > 0) {
        use_kind("water".into(), &mut used);
        let by: HashMap<String, &Value> = arr(wt.get("nodes")).iter().map(|n| (id_key(n.get("id")), n)).collect();
        for p in arr(wt.get("pipes")) {
            let (Some(a), Some(b)) = (by.get(&id_key(p.get("a"))), by.get(&id_key(p.get("b")))) else { continue };
            let name = match p.get("name") {
                Some(n) if truthy(Some(n)) => format!("{} ", string_of(Some(n))),
                _ => String::new(),
            };
            let size = match p.get("d") {
                Some(d) if truthy(Some(d)) => format!("{} {} W", fixed(Some(number(Some(d))), 0), u),
                _ => "W".to_string(),
            };
            runs.push(json!({ "kind": "water", "pts": [pxy(&P2 { x: js::numf(a.get("x")), y: js::numf(a.get("y")) }), pxy(&P2 { x: js::numf(b.get("x")), y: js::numf(b.get("y")) })], "label": format!("{name}{size}") }));
        }
        for n in arr(wt.get("nodes")) {
            let name = match n.get("name") {
                Some(v) if truthy(Some(v)) => v.clone(),
                _ => n.get("id").cloned().unwrap_or(Value::Null),
            };
            let kind = match n.get("kind") {
                Some(v) if truthy(Some(v)) => string_of(Some(v)),
                _ => "junction".to_string(),
            };
            points.push(json!({ "kind": "water", "x": n.get("x").cloned().unwrap_or(Value::Null), "y": n.get("y").cloned().unwrap_or(Value::Null), "name": name, "structure": n.get("kind").and_then(Value::as_str) != Some("junction") }));
            rows.push(json!([name, w(&format!("sp.type.{kind}"), &[]), fixed(fin(n.get("z")), 2), "-", "-"]));
        }
        for f in arr(wt.get("fittings")) {
            let Some(n) = by.get(&id_key(f.get("node"))) else { continue };
            let name = match f.get("name") {
                Some(v) if truthy(Some(v)) => v.clone(),
                _ => f.get("kind").cloned().unwrap_or(Value::Null),
            };
            points.push(json!({ "kind": "water", "x": n.get("x").cloned().unwrap_or(Value::Null), "y": n.get("y").cloned().unwrap_or(Value::Null), "name": name, "structure": true, "fitting": true }));
        }
    }
    let ut = state.get("utilities");
    for r in arr(ut.and_then(|x| x.get("runs"))) {
        let svc = string_of(r.get("service"));
        use_kind(svc.clone(), &mut used);
        let lt = match letter_of(&svc) {
            "" => svc.clone(),
            l => l.to_string(),
        };
        let size = match r.get("size") {
            Some(s) if truthy(Some(s)) => format!(" {} mm", string_of(Some(s))),
            _ => String::new(),
        };
        let pts: Vec<Value> = pts_of(r.get("pts")).iter().map(pxy).collect();
        runs.push(json!({ "kind": svc, "pts": pts, "label": format!("{lt}{size}") }));
    }
    for n in arr(ut.and_then(|x| x.get("nodes"))) {
        let svc = string_of(n.get("service"));
        use_kind(svc.clone(), &mut used);
        let name = match n.get("name") {
            Some(v) if truthy(Some(v)) => v.clone(),
            _ => n.get("kind").cloned().unwrap_or(Value::Null),
        };
        points.push(json!({ "kind": svc, "x": n.get("x").cloned().unwrap_or(Value::Null), "y": n.get("y").cloned().unwrap_or(Value::Null), "name": name, "structure": true }));
        let lt = match letter_of(&svc) {
            "" => svc.clone(),
            l => l.to_string(),
        };
        rows.push(json!([name, format!("{} ({})", string_of(n.get("kind")), lt), fixed(fin(n.get("z")), 2), "-", "-"]));
    }
    // a field the JS leaves undefined is not in its JSON
    for p in &mut points {
        if let Some(o) = p.as_object_mut() {
            o.retain(|_, v| !v.is_null());
        }
    }
    json!({ "runs": runs, "points": points, "rows": rows, "used": used })
}

/// `utilityItems(project, scene, u)` → `{ items, data }`.
pub fn utility_items(state: &Value, scene_items: &[Value], u: f64, data: Value) -> (Vec<Value>, Value) {
    let mut items: Vec<Value> = Vec::new();
    let mut taken: Vec<Box4> = Vec::new();
    parcel_outlines(state, &mut items);
    for mut it in by_prefix(scene_items, &["C-ROAD-CORR", "C-GRAD-PADS"])
        .into_iter()
        .filter(|it| it.get("kind").and_then(Value::as_str) != Some("text"))
    {
        if let Some(o) = it.as_object_mut() {
            o.insert("color".into(), json!("#9a9a9a"));
            o.insert("width".into(), json!(0.2));
        }
        items.push(it);
    }
    for m in arr(state.get("masses")) {
        items.push(poly("A-MASS", m.get("pts").cloned().unwrap_or(Value::Null), &[("closed", json!(true)), ("color", json!("#9a9a9a"))]));
    }
    for p in arr(data.get("points")) {
        let (color, _, _) = style_of_kind(p.get("kind").and_then(Value::as_str).unwrap_or(""));
        let r = if truthy(p.get("structure")) { 1.4 } else { 0.6 } * u;
        let c = P2 { x: js::numf(p.get("x")), y: js::numf(p.get("y")) };
        items.push(poly("C-UTIL-STRC", circle_pts(&c, r, 16), &[("closed", json!(true)), ("color", json!(color)), ("width", json!(0.35))]));
        taken.push(Box4 { x0: c.x - r, x1: c.x + r, y0: c.y - r, y1: c.y + r });
    }
    for run in arr(data.get("runs")) {
        let kind = run.get("kind").and_then(Value::as_str).unwrap_or("");
        let (color, width, dash) = style_of_kind(kind);
        let pts = pts_of(run.get("pts"));
        let l = path_len(&pts);
        let mut extra = vec![("color", json!(color)), ("width", json!(width))];
        if let Some(d) = dash {
            extra.push(("dash", json!(d)));
        }
        items.push(poly("C-UTIL-RUN", Value::Array(pts.iter().map(pxy).collect()), &extra));
        let letter = letter_of(kind);
        let mut d = 22.0 * u;
        while d < l - 12.0 * u && !letter.is_empty() {
            if let Some(q) = point_at(&pts, d / l) {
                items.push(word(
                    "C-UTIL-RUN",
                    q.x,
                    q.y,
                    letter,
                    &[("mm", json!(1.7)), ("color", json!(color)), ("rot", js::jnum(readable(q.dir))), ("mask", json!(true))],
                ));
            }
            d += 60.0 * u;
        }
        items.push(along_label(&pts, &string_of(run.get("label")), u, 1.7, 1.4, &mut taken, "C-UTIL-TEXT", color));
    }
    let reqs: Vec<PointReq> = arr(data.get("points"))
        .iter()
        .map(|p| PointReq {
            x: js::numf(p.get("x")),
            y: js::numf(p.get("y")),
            r: Some(if truthy(p.get("structure")) { 1.4 } else { 0.6 } * u),
            lines: vec![string_of(p.get("name"))],
        })
        .collect();
    items.extend(point_labels(&reqs, u, 1.8, &mut taken, "C-UTIL-TEXT", INK));
    (items, data)
}

/// `layerColors(state)`: the erosion layer of each kind and its colour.
pub fn layer_colors(state: &Value) -> HashMap<String, String> {
    crate::erosion::kinds_of(state).iter().map(|k| (crate::erosion::layer_of(state, k), k.color.clone())).collect()
}

/// `erosionPlanItems(project, scene, scale)`: `mm_per_unit` is the scale's.
pub fn erosion_plan_items(state: &Value, scene_items: &[Value], mm_per_unit: f64) -> Vec<Value> {
    let colors = layer_colors(state);
    let mut items: Vec<Value> = Vec::new();
    parcel_outlines(state, &mut items);
    pad_outlines(state, &mut items, Some(0.2));
    items.extend(recolor(by_prefix(scene_items, &["C-ROAD-CORR"]), "#9a9a9a"));
    let units = state.get("units").and_then(Value::as_str).unwrap_or("ft");
    let words = crate::erosion::Words::from_i18n(units);
    for mut it in crate::erosion::erosion_items(state, mm_per_unit, "", &words) {
        let layer = string_of(it.get("layer"));
        let is_poly = it.get("kind").and_then(Value::as_str) == Some("poly");
        if let Some(o) = it.as_object_mut() {
            if !truthy(o.get("color")) {
                let c = colors.get(&layer).filter(|c| !c.is_empty()).cloned().unwrap_or_else(|| INK.to_string());
                o.insert("color".into(), json!(c));
            }
            if is_poly {
                o.insert("width".into(), json!(0.4));
            }
        }
        items.push(it);
    }
    items
}

/// `plantingItems(project, scene, u, index)`: the landscape items (both kinds) and the parcel and pad outlines.
pub fn planting_items(state: &Value, landscape: Vec<Value>) -> Vec<Value> {
    let mut items = landscape;
    parcel_outlines(state, &mut items);
    pad_outlines(state, &mut items, None);
    items
}

/// `lightingItems(project, plan, u, scale)`: `mm_per_unit` is the scale's.
pub fn lighting_items(state: &Value, plan: &Value, u: f64, mm_per_unit: f64) -> Vec<Value> {
    let mut items: Vec<Value> = Vec::new();
    parcel_outlines(state, &mut items);
    pad_outlines(state, &mut items, None);
    for r in arr(state.get("parking")) {
        items.push(poly(
            "C-SITE-PARK",
            r.get("boundary").cloned().unwrap_or(Value::Null),
            &[("closed", json!(true)), ("color", json!("#9a9a9a"))],
        ));
    }
    if len_of(plan.get("outline")) > 0 {
        items.push(poly(
            "E-LITE-AREA",
            plan.get("outline").cloned().unwrap_or(Value::Null),
            &[("closed", json!(true)), ("color", json!(GREY)), ("width", json!(0.25)), ("dash", json!([3, 1.5]))],
        ));
    }
    let pts = arr(plan.get("grid"));
    if !pts.is_empty() {
        let mut xs: Vec<f64> = Vec::new();
        for p in pts {
            let r = js::round(js::numf(p.get("x")) * 100.0) / 100.0;
            if !xs.contains(&r) {
                xs.push(r);
            }
        }
        js::sort_by(&mut xs, |a, b| a - b);
        let step = if xs.len() > 1 { xs[1] - xs[0] } else { 1.0 };
        let every = js::max(1.0, ((7.0 / mm_per_unit) / js::max(step, 1e-9)).ceil());
        let (x0, y0) = (js::numf(pts[0].get("x")), js::numf(pts[0].get("y")));
        for p in pts {
            let (px, py, v) = (js::numf(p.get("x")), js::numf(p.get("y")), js::numf(p.get("v")));
            if js::round((px - x0) / step) % every == 0.0 && js::round((py - y0) / step) % every == 0.0 {
                let text = if v >= 10.0 { js::num_to_string(js::round(v)) } else { js::to_fixed(v, 1) };
                items.push(word("E-LITE-VAL", px, py, &text, &[("mm", json!(1.4)), ("color", json!("#505050"))]));
            }
        }
    }
    let mut placed: Vec<AtPath> = Vec::new();
    for iso in arr(plan.get("iso")) {
        let mut best: Option<AtPath> = None;
        let mut far = -1.0;
        for l in arr(iso.get("lines")) {
            items.push(poly("E-LITE-ISO", l.clone(), &[("color", json!("#c05000")), ("width", json!(0.25))]));
        }
        for l in arr(iso.get("lines")) {
            let Some(q) = point_at(&pts_of(Some(l)), 0.5) else { continue };
            let d = placed.iter().fold(1e12, |m, p| js::min(m, (p.x - q.x).hypot2(p.y - q.y)));
            if d > far {
                far = d;
                best = Some(q);
            }
        }
        if let Some(b) = best.filter(|_| far > 5.0 * u) {
            placed.push(b);
            let lv = js::round(number(iso.get("level")) * 10.0) / 10.0;
            items.push(word(
                "E-LITE-ISO",
                b.x,
                b.y,
                &js::num_to_string(lv),
                &[("mm", json!(1.6)), ("color", json!("#c05000")), ("rot", js::jnum(readable(b.dir))), ("mask", json!(true))],
            ));
        }
    }
    for l in arr(plan.get("luminaires")) {
        let r = 1.3 * u;
        let c = P2 { x: js::numf(l.get("x")), y: js::numf(l.get("y")) };
        items.push(poly("E-LITE-LUM", circle_pts(&c, r, 16), &[("closed", json!(true)), ("color", json!(INK)), ("width", json!(0.4))]));
        items.push(poly("E-LITE-LUM", json!([xy(c.x - r, c.y), xy(c.x + r, c.y)]), &[("color", json!(INK)), ("width", json!(0.4))]));
        items.push(poly("E-LITE-LUM", json!([xy(c.x, c.y - r), xy(c.x, c.y + r)]), &[("color", json!(INK)), ("width", json!(0.4))]));
        items.push(word(
            "E-LITE-LUM",
            c.x + 2.0 * u,
            c.y + 2.0 * u,
            &string_of(l.get("tag")),
            &[("mm", json!(1.8)), ("align", json!("left"))],
        ));
    }
    items
}
