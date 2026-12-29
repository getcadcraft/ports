//! parcel-styles.js (0.17.0): parcel styles (0.15): a fill, a hatch pattern with its angle and spacing, and line and label
//! settings, kept by name and given to parcels. A style is `{ id 'std' | 'lot' | 'row' | 'ease' | 'open' | 'ps<n>', name, color
//! ('' = the layer's own), weight (mm, 0 = default), layer, fill 'none' | 'solid' | 'hatch', fillColor, strength (percent),
//! pattern, angle (degrees), spacing (mm on paper), labels }`. The project keeps `state.parcelStyles` only once a style was added,
//! changed or deleted; until then the five ready styles are the list. The patterns are made by rule: families of parallel lines,
//! solid or dashed, anchored at the project's origin so that neighbouring parcels line up.
//!
//! `paintStyled` draws on a canvas: `ui`. The JS keeps a cache of hatches by their inputs (`cachedHatch`); the hatch is a pure
//! function of those inputs, so here it is worked out each time.

use crate::geo::P2;
use crate::js::{self, JsMath};
use crate::parcels::{self, Corner};
use serde_json::{Map, Value, json};
use std::collections::HashMap;

pub const STD: &str = "std";
pub const MAX_STYLES: usize = 200;
/// The most hatch lines (pieces) drawn for one parcel, and for all parcels together; past it the spacing is widened.
pub const MAX_HATCH: f64 = 20000.0;
pub const MAX_HATCH_ALL: f64 = 100000.0;
pub const MIN_SPACING: f64 = 0.3;
pub const MAX_SPACING: f64 = 100.0;
pub const MAX_WEIGHT: f64 = 2.0;
/// mm on paper
pub const HATCH_WIDTH: f64 = 0.13;
pub const FILLS: [&str; 3] = ["none", "solid", "hatch"];
pub const PATTERNS: [&str; 7] = ["lines", "cross", "dash", "dots", "double", "brick", "plus"];

/// One family of lines of a pattern: `a` is added to the angle; `period` and `off` are in spacings across the lines; `dash`
/// is [on, off] along them, with `phase` and `stagger` (every other line) in spacings.
struct Fam {
    a: f64,
    period: Option<f64>,
    off: Option<f64>,
    dash: Option<[f64; 2]>,
    phase: Option<f64>,
    stagger: Option<f64>,
}
const fn fam(a: f64) -> Fam {
    Fam { a, period: None, off: None, dash: None, phase: None, stagger: None }
}
fn rules(pattern: &str) -> Option<Vec<Fam>> {
    Some(match pattern {
        "lines" => vec![fam(0.0)],
        "cross" => vec![fam(0.0), fam(90.0)],
        "dash" => vec![Fam { dash: Some([1.5, 0.75]), stagger: Some(1.125), ..fam(0.0) }],
        "dots" => vec![Fam { dash: Some([0.12, 0.88]), stagger: Some(0.5), ..fam(0.0) }],
        "double" => vec![Fam { period: Some(1.6), ..fam(0.0) }, Fam { period: Some(1.6), off: Some(0.35), ..fam(0.0) }],
        "brick" => vec![fam(0.0), Fam { dash: Some([1.0, 1.0]), stagger: Some(1.0), ..fam(90.0) }],
        "plus" => vec![
            Fam { dash: Some([0.4, 0.6]), phase: Some(-0.2), ..fam(0.0) },
            Fam { dash: Some([0.4, 0.6]), phase: Some(-0.2), ..fam(90.0) },
        ],
        _ => return None,
    })
}

fn fin(v: Option<&Value>) -> Option<f64> {
    v.and_then(Value::as_f64).filter(|x| x.is_finite())
}
fn clamp(v: Option<&Value>, lo: f64, hi: f64, d: f64) -> f64 {
    fin(v).map_or(d, |x| js::min(hi, js::max(lo, x)))
}
fn hex(v: Option<&Value>, d: &str) -> String {
    match v.and_then(Value::as_str) {
        Some(s) if s.len() == 7 && s.starts_with('#') && s[1..].bytes().all(|b| b.is_ascii_hexdigit()) => s.to_lowercase(),
        _ => d.to_string(),
    }
}
/// `cleanStyleId(v)`: the id when it is one of ours.
pub fn clean_style_id(v: Option<&Value>) -> Option<String> {
    let s = v.and_then(Value::as_str)?;
    let ok = ["std", "lot", "row", "ease", "open"].contains(&s)
        || s.strip_prefix("ps").is_some_and(|d| !d.is_empty() && d.len() <= 16 && d.bytes().all(|b| b.is_ascii_digit()));
    ok.then(|| s.to_string())
}
/// `cleanName(v)`.
pub fn clean_name(v: Option<&Value>) -> String {
    let s: String =
        js::string_or_empty(v).chars().map(|c| if (c as u32) <= 0x1f || (0x7f..=0x9f).contains(&(c as u32)) { ' ' } else { c }).collect();
    js::slice16(js::trim(&s), 60)
}
/// `cleanLayer(v)`: a layer name a DXF table takes.
pub fn clean_layer(v: Option<&Value>) -> String {
    let s = js::upper(js::trim(&js::string_or_empty(v)));
    let s = js::replace(crate::re!("[^A-Z0-9$_-]+"), &s, "-", true);
    let s = js::slice16(&s, 26);
    if s.is_empty() { "V-PROP".into() } else { s }
}
/// `hatchLayer(style)`.
pub fn hatch_layer(style: &Style) -> String {
    format!("{}-PATT", style.layer)
}
/// `textLayer(style)`: labels go to the style's layer; Standard's own V-PROP keeps its labels on V-PROP-TEXT as always.
pub fn text_layer(style: &Style) -> String {
    if style.layer == "V-PROP" { "V-PROP-TEXT".into() } else { style.layer.clone() }
}

/// A parcel style.
#[derive(Clone, Debug, PartialEq)]
pub struct Style {
    pub id: String,
    pub name: String,
    pub color: String,
    pub weight: f64,
    pub layer: String,
    pub fill: String,
    pub fill_color: String,
    pub strength: f64,
    pub pattern: String,
    pub angle: f64,
    pub spacing: f64,
    pub labels: bool,
}
impl Style {
    pub fn to_value(&self) -> Value {
        json!({ "id": self.id, "name": self.name, "color": self.color, "weight": self.weight, "layer": self.layer, "fill": self.fill,
            "fillColor": self.fill_color, "strength": self.strength, "pattern": self.pattern, "angle": self.angle, "spacing": self.spacing, "labels": self.labels })
    }
}
/// `cleanStyle(o)`: an untrusted style (the project file, a form) → a style | null.
pub fn clean_style(o: &Value) -> Option<Style> {
    if !o.is_object() {
        return None;
    }
    let id = clean_style_id(o.get("id"))?;
    let angle = clamp(o.get("angle"), -3600.0, 3600.0, 45.0);
    let name = clean_name(o.get("name"));
    Some(Style {
        id,
        name: if name.is_empty() { crate::i18n::t0("pcs.name.new") } else { name },
        color: hex(o.get("color"), ""),
        weight: match fin(o.get("weight")) {
            Some(w) if w > 0.0 => js::min(MAX_WEIGHT, js::max(0.05, w)),
            _ => 0.0,
        },
        layer: clean_layer(o.get("layer")),
        fill: o.get("fill").and_then(Value::as_str).filter(|f| FILLS.contains(f)).unwrap_or("none").to_string(),
        fill_color: hex(o.get("fillColor"), "#707070"),
        strength: clamp(o.get("strength"), 5.0, 100.0, 20.0),
        pattern: o.get("pattern").and_then(Value::as_str).filter(|p| PATTERNS.contains(p)).unwrap_or("lines").to_string(),
        angle: ((angle % 360.0) + 360.0) % 360.0,
        spacing: clamp(o.get("spacing"), MIN_SPACING, MAX_SPACING, 3.0),
        labels: o.get("labels") != Some(&json!(false)),
    })
}
/// `readyStyles()`: the five ready styles.
pub fn ready_styles() -> Vec<Style> {
    let s = |id: &str, extra: Value| -> Style {
        let mut m = extra.as_object().cloned().unwrap_or_default();
        m.insert("id".into(), json!(id));
        m.insert("name".into(), json!(crate::i18n::t0(&format!("pcs.ready.{id}"))));
        clean_style(&Value::Object(m)).unwrap_or_else(|| unreachable_style(id))
    };
    vec![
        s("std", json!({})),
        s("lot", json!({ "weight": 0.35, "layer": "V-PROP-LOT", "fill": "solid", "fillColor": "#c99a1e", "strength": 18 })),
        s(
            "row",
            json!({ "color": "#8a6d3b", "layer": "V-PROP-RWAY", "fill": "hatch", "fillColor": "#8a6d3b", "pattern": "dash", "angle": 0, "spacing": 3 }),
        ),
        s(
            "ease",
            json!({ "color": "#c05000", "layer": "V-PROP-ESMT", "fill": "hatch", "fillColor": "#c05000", "pattern": "lines", "angle": 45, "spacing": 3 }),
        ),
        s(
            "open",
            json!({ "color": "#2e7d32", "layer": "V-PROP-OPEN", "fill": "hatch", "fillColor": "#2e7d32", "pattern": "plus", "angle": 0, "spacing": 5 }),
        ),
    ]
}
/// Only for the ids above, which `clean_style` always accepts.
fn unreachable_style(id: &str) -> Style {
    Style {
        id: id.into(),
        name: String::new(),
        color: String::new(),
        weight: 0.0,
        layer: "V-PROP".into(),
        fill: "none".into(),
        fill_color: "#707070".into(),
        strength: 20.0,
        pattern: "lines".into(),
        angle: 45.0,
        spacing: 3.0,
        labels: true,
    }
}
/// `cleanStyles(list)`: an untrusted list → styles with their ids once each, Standard always among them (first when it was missing).
pub fn clean_styles(list: Option<&Value>) -> Vec<Style> {
    let mut out: Vec<Style> = Vec::new();
    for o in js::arr(list).iter().take(MAX_STYLES) {
        if let Some(s) = clean_style(o) {
            if !out.iter().any(|x| x.id == s.id) {
                out.push(s);
            }
        }
    }
    if !out.iter().any(|s| s.id == STD) {
        out.insert(0, ready_styles().remove(0));
    }
    out
}
/// `stylesOf(state)`: the project's list, else the ready ones. (The stored styles are read through `cleanStyle`, which leaves a clean one as it is.)
pub fn styles_of(state: &Value) -> Vec<Style> {
    match state.get("parcelStyles").filter(|l| !js::arr(Some(l)).is_empty()) {
        Some(l) => js::arr(Some(l)).iter().filter_map(clean_style).collect(),
        None => ready_styles(),
    }
}
/// `styleOf(parcel, styles)`: the parcel's style, else Standard.
pub fn style_of(parcel_style: Option<&str>, styles: &[Style]) -> Style {
    styles
        .iter()
        .find(|s| Some(s.id.as_str()) == parcel_style)
        .or_else(|| styles.iter().find(|s| s.id == STD))
        .cloned()
        .unwrap_or_else(|| ready_styles().remove(0))
}

// ------------------------------------------------------------------ changes (inside one project.change each)

fn ensure(state: &mut Value) -> Option<&mut Vec<Value>> {
    if !state.is_object() {
        *state = json!({});
    }
    if !js::truthy(state.get("parcelStyles")) {
        state["parcelStyles"] = Value::Array(ready_styles().iter().map(Style::to_value).collect());
    }
    state.get_mut("parcelStyles").and_then(Value::as_array_mut)
}
/// `addStyle(state, id, name, from)`: a new style with the settings of `from` (Standard when none). None: the list is full.
pub fn add_style(state: &mut Value, id: &str, name: &str, from: Option<&Value>) -> Option<Style> {
    let list = ensure(state)?;
    if list.len() >= MAX_STYLES {
        return None;
    }
    let base = from
        .cloned()
        .or_else(|| list.iter().find(|x| x.get("id").and_then(Value::as_str) == Some(STD)).cloned())
        .unwrap_or_else(|| json!({}));
    let mut m = base.as_object().cloned().unwrap_or_default();
    m.insert("id".into(), json!(id));
    m.insert("name".into(), json!(name));
    let s = clean_style(&Value::Object(m))?;
    list.push(s.to_value());
    Some(s)
}
/// `updateStyle(state, id, patch)`.
pub fn update_style(state: &mut Value, id: &str, patch: &Value) -> bool {
    let Some(list) = ensure(state) else { return false };
    let Some(i) = list.iter().position(|s| s.get("id").and_then(Value::as_str) == Some(id)) else { return false };
    let mut m = list[i].as_object().cloned().unwrap_or_default();
    if let Some(p) = patch.as_object() {
        m.extend(p.clone());
    }
    m.insert("id".into(), json!(id));
    if let Some(n) = patch.get("name") {
        if clean_name(Some(n)).is_empty() {
            m.insert("name".into(), list[i].get("name").cloned().unwrap_or(Value::Null));
        }
    }
    if let Some(s) = clean_style(&Value::Object(m)) {
        list[i] = s.to_value();
    }
    true
}
/// `deleteStyle(state, id, give)`: takes a style out; the parcels that had it get `give`. Standard stays.
pub fn delete_style(state: &mut Value, id: &str, give: &str) -> bool {
    if id == STD {
        return false;
    }
    let Some(list) = ensure(state).map(|l| l.clone()) else { return false };
    if !list.iter().any(|s| s.get("id").and_then(Value::as_str) == Some(id)) {
        return false;
    }
    let kept: Vec<Value> = list.into_iter().filter(|s| s.get("id").and_then(Value::as_str) != Some(id)).collect();
    let to = if kept.iter().any(|s| s.get("id").and_then(Value::as_str) == Some(give)) { give.to_string() } else { STD.to_string() };
    state["parcelStyles"] = Value::Array(kept);
    let ids: Vec<Value> = js::arr(state.get("parcels"))
        .iter()
        .filter(|p| p.get("style").and_then(Value::as_str) == Some(id))
        .map(|p| p.get("id").cloned().unwrap_or(Value::Null))
        .collect();
    set_parcel_style(state, &ids, &to);
    true
}
/// `setParcelStyle(state, ids, styleId)`.
pub fn set_parcel_style(state: &mut Value, ids: &[Value], style_id: &str) {
    if let Some(Value::Array(ps)) = state.get_mut("parcels") {
        for p in ps.iter_mut() {
            if p.get("id").is_some_and(|i| ids.contains(i)) {
                if let Some(o) = p.as_object_mut() {
                    if style_id == STD {
                        o.remove("style");
                    } else {
                        o.insert("style".into(), json!(style_id));
                    }
                }
            }
        }
    }
}
/// `parcelsUsing(state, id)`.
pub fn parcels_using(state: &Value, id: &str) -> Vec<Value> {
    js::arr(state.get("parcels")).iter().filter(|p| p.get("style").and_then(Value::as_str) == Some(id)).cloned().collect()
}

// ------------------------------------------------------------------ the hatch

struct Lines {
    dx: f64,
    dy: f64,
    uv: Vec<(f64, f64)>,
    p: f64,
    off: f64,
}
/// `familyLines(ring, angle, f, s)`.
fn family_lines(ring: &[P2], angle: f64, f: &Fam, s: f64) -> Lines {
    let th = ((angle + f.a) * std::f64::consts::PI) / 180.0;
    let snap = |v: f64| if v.abs() < 1e-12 { 0.0 } else { v };
    let (dx, dy) = (snap(th.jcos()), snap(th.jsin()));
    Lines {
        dx,
        dy,
        uv: ring.iter().map(|p| (p.x * dx + p.y * dy, p.y * dx - p.x * dy)).collect(),
        p: f.period.unwrap_or(1.0) * s,
        off: f.off.unwrap_or(0.0) * s,
    }
}
/// About how many pieces a pattern gives at spacing s (the crossings of the outline halved, plus the dashes).
fn estimate(ring: &[P2], area: f64, pattern: &str, angle: f64, s: f64) -> f64 {
    let mut n = 0.0;
    for f in rules(pattern).unwrap_or_default() {
        let l = family_lines(ring, angle, &f, s);
        let mut cross = 0.0;
        for i in 0..l.uv.len() {
            cross += (l.uv[(i + 1) % l.uv.len()].1 - l.uv[i].1).abs();
        }
        n += cross / (2.0 * l.p) + f.dash.map_or(0.0, |d| area / (l.p * (d[0] + d[1]) * s));
    }
    n
}
/// The pieces of the pattern at spacing s inside the ring, or None when there would be more than `max`.
fn generate(ring: &[P2], pattern: &str, angle: f64, s: f64, max: f64) -> Option<Vec<[f64; 4]>> {
    let mut out: Vec<[f64; 4]> = Vec::new();
    for f in rules(pattern).unwrap_or_default() {
        let Lines { dx, dy, uv, p, off } = family_lines(ring, angle, &f, s);
        let mut order: Vec<i64> = Vec::new();
        let mut rows: HashMap<i64, Vec<f64>> = HashMap::new();
        for i in 0..uv.len() {
            let (a, b) = (uv[i], uv[(i + 1) % uv.len()]);
            if a.1 == b.1 {
                continue;
            }
            let k1 = ((js::max(a.1, b.1) - off) / p).ceil() as i64;
            let mut k = ((js::min(a.1, b.1) - off) / p).ceil() as i64 - 1;
            while k <= k1 {
                let c = off + k as f64 * p;
                if (a.1 <= c) != (b.1 <= c) {
                    let u = a.0 + ((b.0 - a.0) * (c - a.1)) / (b.1 - a.1);
                    rows.entry(k)
                        .or_insert_with(|| {
                            order.push(k);
                            Vec::new()
                        })
                        .push(u);
                }
                k += 1;
            }
        }
        for k in order {
            let Some(mut us) = rows.remove(&k) else { continue };
            js::sort_by(&mut us, |m, n| m - n);
            let v = off + k as f64 * p;
            let push = |out: &mut Vec<[f64; 4]>, u0: f64, u1: f64| {
                if u1 - u0 > s * 1e-6 {
                    out.push([u0 * dx - v * dy, u0 * dy + v * dx, u1 * dx - v * dy, u1 * dy + v * dx]);
                }
            };
            let mut j = 0;
            while j + 1 < us.len() {
                match f.dash {
                    None => push(&mut out, us[j], us[j + 1]),
                    Some(d) => {
                        let on = d[0] * s;
                        let dd = (d[0] + d[1]) * s;
                        let ph = f.phase.unwrap_or(0.0) * s + if (k % 2).abs() == 1 { f.stagger.unwrap_or(0.0) * s } else { 0.0 };
                        let mut m = ((us[j] - ph) / dd).floor();
                        while m * dd + ph < us[j + 1] {
                            let u0 = js::max(us[j], m * dd + ph);
                            let u1 = js::min(us[j + 1], m * dd + ph + on);
                            push(&mut out, u0, u1);
                            if out.len() as f64 > max {
                                return None;
                            }
                            m += 1.0;
                        }
                    }
                }
                if out.len() as f64 > max {
                    return None;
                }
                j += 2;
            }
        }
    }
    Some(out)
}
fn ring_area(r: &[P2]) -> f64 {
    let mut a = 0.0;
    for i in 0..r.len() {
        let (p, q) = (r[i], r[(i + 1) % r.len()]);
        a += (p.x - r[0].x) * (q.y - r[0].y) - (q.x - r[0].x) * (p.y - r[0].y);
    }
    a.abs() / 2.0
}
/// What `hatchSegments` gives: the pieces and the factor the spacing had to be widened by to stay within `max` pieces.
#[derive(Clone, Debug)]
pub struct Hatch {
    pub segs: Vec<[f64; 4]>,
    pub factor: f64,
}
/// `hatchSegments(ring, { pattern, angle, spacing, max })`: the hatch of a closed ring of straight pieces (spacing in project units).
pub fn hatch_segments(ring: &[P2], pattern: &str, angle: f64, spacing: f64, max: f64) -> Hatch {
    let Some(rs) = rules(pattern) else {
        return Hatch { segs: Vec::new(), factor: 1.0 };
    };
    if ring.len() < 3 || !(spacing > 0.0) || !spacing.is_finite() {
        return Hatch { segs: Vec::new(), factor: 1.0 };
    }
    let area = ring_area(ring);
    let dashed = rs.iter().any(|f| f.dash.is_some());
    let mut factor = 1.0;
    for _ in 0..6 {
        let est = estimate(ring, area, pattern, angle, spacing * factor);
        if est <= max {
            break;
        }
        factor *= if dashed { (est / max).sqrt() } else { est / max };
    }
    for _ in 0..60 {
        if let Some(segs) = generate(ring, pattern, angle, spacing * factor, max) {
            return Hatch { segs, factor };
        }
        factor *= 1.15;
    }
    Hatch { segs: Vec::new(), factor }
}
fn wanted(ring: &[P2], style: &Style, unit_per_mm: f64) -> f64 {
    estimate(ring, ring_area(ring), &style.pattern, style.angle, style.spacing * unit_per_mm)
}
fn ring_value(ring: &[P2]) -> Value {
    Value::Array(ring.iter().map(|p| json!({ "x": p.x, "y": p.y })).collect())
}

/// What `parcelItems` gives.
#[derive(Clone, Debug)]
pub struct Items {
    pub items: Vec<Value>,
    pub count: usize,
    pub factor: f64,
}
fn merge(mut a: Value, b: Value) -> Value {
    if let (Some(x), Some(y)) = (a.as_object_mut(), b.as_object()) {
        x.extend(y.clone());
    }
    a
}
/// `parcelItems(parcel, style, { units, unitPerMm, max })`: one parcel's scene items in its style: the fill or hatch, then the
/// outline and (labels on) the labels.
pub fn parcel_items(parcel: &Value, style: &Style, units: &str, unit_per_mm: f64, max: f64) -> Items {
    let p = parcels::read_parcel(parcel);
    parcel_items_of(&p, style, units, unit_per_mm, max)
}
fn parcel_items_of(parcel: &parcels::Parcel, style: &Style, units: &str, unit_per_mm: f64, max: f64) -> Items {
    let mut items: Vec<Value> = Vec::new();
    let (mut count, mut factor) = (0usize, 1.0);
    if style.fill != "none" {
        let ring = parcels::flatten_outline(&parcel.pts, parcels::ROW_TOL);
        if style.fill == "solid" {
            items.push(json!({ "layer": style.layer, "kind": "fill", "pts": ring_value(&ring), "color": style.fill_color, "strength": style.strength }));
        } else {
            let h = hatch_segments(&ring, &style.pattern, style.angle, style.spacing * unit_per_mm, max);
            count = h.segs.len();
            factor = h.factor;
            if count > 0 {
                items.push(
                    json!({ "layer": hatch_layer(style), "kind": "segs", "segs": h.segs, "color": style.fill_color, "width": HATCH_WIDTH }),
                );
            }
        }
    }
    let mut line = Map::new();
    if !style.color.is_empty() {
        line.insert("color".into(), json!(style.color));
    }
    if style.weight != 0.0 {
        line.insert("width".into(), json!(style.weight));
    }
    for it in parcels::parcel_labels(parcel, units, unit_per_mm) {
        if it.get("layer").and_then(Value::as_str) == Some("V-PROP") {
            let mut o = merge(it.clone(), Value::Object(line.clone()));
            if js::truthy(it.get("inner")) {
                o["width"] = json!((if style.weight != 0.0 { style.weight } else { 0.25 }) / 2.0);
            }
            o["layer"] = json!(style.layer);
            items.push(o);
        } else if style.labels {
            let mut o = it.clone();
            if !style.color.is_empty() {
                o["color"] = json!(style.color);
            }
            o["layer"] = json!(text_layer(style));
            items.push(o);
        }
    }
    Items { items, count, factor }
}

/// `styledParcels(parcels, styles, { units, unitPerMm })`: every parcel's items, and the report (parcel id → pieces and widening
/// factor) for the hatched ones.
pub fn styled_parcels(parcels_in: &[Value], styles: &[Style], units: &str, unit_per_mm: f64) -> (Vec<Value>, Vec<(Value, usize, f64)>) {
    let mut items = Vec::new();
    let mut report: Vec<(Value, usize, f64)> = Vec::new();
    let read: Vec<parcels::Parcel> = parcels_in.iter().map(parcels::read_parcel).collect();
    let mut want: Vec<Option<f64>> = vec![None; read.len()];
    let mut total = 0.0;
    for (i, p) in read.iter().enumerate() {
        let s = style_of(p.style.as_deref(), styles);
        if s.fill != "hatch" {
            continue;
        }
        let n = js::min(MAX_HATCH, wanted(&parcels::flatten_outline(&p.pts, parcels::ROW_TOL), &s, unit_per_mm));
        want[i] = Some(n);
        total += n;
    }
    for (i, p) in read.iter().enumerate() {
        let n = want[i];
        let max = match n {
            Some(n) if total > MAX_HATCH_ALL => js::max(10.0, (n / total * MAX_HATCH_ALL).floor()),
            _ => MAX_HATCH,
        };
        let r = parcel_items_of(p, &style_of(p.style.as_deref(), styles), units, unit_per_mm, max);
        // element styles: a parcel with a style of its own (or marked existing) gets its outline and labels from it (element-scene.js)
        let raw = &parcels_in[i];
        let st = (js::truthy(raw.get("es")) || js::truthy(raw.get("existing"))).then(|| json!({ "type": "Ownership", "name": if js::truthy(raw.get("es")) { raw["es"].clone() } else { json!("") }, "existing": js::truthy(raw.get("existing")) }));
        for mut it in r.items {
            let kind = it.get("kind").and_then(Value::as_str).unwrap_or("");
            if let (Some(st), true) = (&st, kind != "fill" && kind != "segs") {
                it["st"] = st.clone();
            }
            items.push(it);
        }
        if n.is_some() {
            let id = raw.get("id").cloned().unwrap_or(Value::Null);
            match report.iter_mut().find(|(k, _, _)| *k == id) {
                Some(e) => *e = (id, r.count, r.factor),
                None => report.push((id, r.count, r.factor)),
            }
        }
    }
    (items, report)
}

// ------------------------------------------------------------------ layers

const ACI_RGB: [(i64, f64, f64, f64); 9] = [
    (1, 255.0, 0.0, 0.0),
    (2, 255.0, 255.0, 0.0),
    (3, 0.0, 255.0, 0.0),
    (4, 0.0, 255.0, 255.0),
    (5, 0.0, 0.0, 255.0),
    (6, 255.0, 0.0, 255.0),
    (7, 0.0, 0.0, 0.0),
    (8, 128.0, 128.0, 128.0),
    (30, 255.0, 127.0, 0.0),
];
/// `nearestAci(color)`: the nearest of the basic drawing colors (a DXF layer takes a color number).
pub fn nearest_aci(color: Option<&str>) -> i64 {
    let Some(c) = color.filter(|c| c.len() == 7 && c.starts_with('#') && c[1..].bytes().all(|b| b.is_ascii_hexdigit())) else { return 7 };
    let ch = |i: usize| f64::from(u8::from_str_radix(&c[i..i + 2], 16).unwrap_or(0));
    let rgb = (ch(1), ch(3), ch(5));
    let (mut best, mut bd) = (7, f64::INFINITY);
    for (n, r, g, b) in ACI_RGB {
        let d = (rgb.0 - r).powi(2) + (rgb.1 - g).powi(2) + (rgb.2 - b).powi(2);
        if d < bd {
            bd = d;
            best = n;
        }
    }
    best
}
/// `withStyleLayers(layers, items)`: `layers` (the drawing's own list) with the layers the items add, in the items' styles' colors.
pub fn with_style_layers(layers: &[Value], items: &[Value]) -> Vec<Value> {
    let mut have: Vec<String> = layers.iter().map(|l| js::string_of(l.get("name"))).collect();
    let mut more = Vec::new();
    for it in items {
        if !it.is_object() {
            continue;
        }
        let name = js::string_of(it.get("layer"));
        if have.contains(&name) {
            continue;
        }
        have.push(name);
        more.push(json!({ "name": it.get("layer").cloned().unwrap_or(Value::Null), "token": "ink2", "aci": nearest_aci(it.get("color").and_then(Value::as_str)), "label": it.get("layer").cloned().unwrap_or(Value::Null) }));
    }
    if more.is_empty() { layers.to_vec() } else { layers.iter().cloned().chain(more).collect() }
}
/// `isStyled(it)`: a fill, a hatch, or an outline carrying its style's color or width: drawn by paintStyled, not by the layer's own pass.
pub fn is_styled(it: &Value) -> bool {
    let kind = it.get("kind").and_then(Value::as_str);
    kind == Some("fill")
        || kind == Some("segs")
        || ((kind == Some("poly") || kind == Some("arc"))
            && (it.get("color").is_some() || it.get("width").is_some() || it.get("dash").is_some()))
}
/// `swatchItems(style, w, h)`: a preview of a style, w × h mm: a rectangle parcel through the same code as the plan (no labels).
pub fn swatch_items(style: &Style, w: f64, h: f64) -> Vec<Value> {
    let m = 0.6;
    let pts: Vec<Corner> = [(m, m), (w - m, m), (w - m, h - m), (m, h - m)].iter().map(|&(x, y)| Corner { x, y, b: None }).collect();
    let parcel = parcels::Parcel { id: None, name: String::new(), pts, pob: None, style: None, es: None, existing: false, members: None };
    let mut s = style.clone();
    s.labels = false;
    parcel_items_of(&parcel, &s, "ft", 1.0, 2000.0).items
}
