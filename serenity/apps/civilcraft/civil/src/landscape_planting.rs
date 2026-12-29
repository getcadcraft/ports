//! landscape/planting.js (0.17.0): the planting side of the Landscape workspace that is plain arithmetic: how a bed or a hedge is
//! filled with plants (the grid, the seeded shuffle of the species, the rows of a hedge), the spacing a bed or hedge keeps when the
//! plant list changes, and the words for supplied sizes. A species is the plants library's row as JSON (`key`, `type`, `form`,
//! `size.mature`, `spacing`, `density`); a bed or hedge is the project's `landscape.beds[]` / `landscape.hedges[]` row.
//!
//! Not here: `cleanLandscape` (it calls the cleaners of grading, planted areas, freeform, sections and worksheets, none of which
//! is in this crate yet) and the schedule / scene functions (they need the plants library and the planted areas).

use crate::geo::P2;
use crate::js::{self, JsMath};
use crate::paving_patterns::Seeded;
use serde_json::{Map, Value, json};
use std::collections::HashMap;

pub const MAX_PLANTS: usize = 20000;
pub const MAX_BEDS: usize = 2000;
/// plants filled into one bed or along one hedge
pub const MAX_FILL: usize = 50000;
pub const MAX_SYMBOLS: usize = 3000;
/// 1 = 0.7 (420 species), 2 = 0.7.1 (Black poplar spreading, Lombardy poplar added)
pub const PLANT_LIST: i64 = 2;
/// the spacing (m) a species had in an older edition of the list, where it changed
pub fn list_change(edition: i64, key: &str) -> Option<f64> {
    match (edition, key) {
        (1, "populus-nigra") => Some(6.0),
        _ => None,
    }
}
const FT_M: f64 = 1200.0 / 3937.0;
/// `unitM(units)`: metres per project unit.
pub fn unit_m(units: &str) -> f64 {
    if units == "m" { 1.0 } else { FT_M }
}

/// The species by key (`speciesIndex(seed, palette)`: a palette row replaces a seed row with the same key).
pub type Index = HashMap<String, Value>;
pub fn species_index(seed: &[Value], palette: &[Value]) -> Index {
    let mut m = Index::new();
    for s in seed.iter().chain(palette) {
        m.insert(js::string_of(s.get("key")), s.clone());
    }
    m
}

/// `emptyLandscape()`.
pub fn empty_landscape() -> Value {
    json!({ "palette": [], "plants": [], "beds": [], "hedges": [], "grading": [], "hardscape": [], "show": "mature", "label": "{name}", "labels": true })
}

/// `/^[a-z0-9-]{1,max}$/.test(v)`: the test turns anything into its text first (a missing key is the text "undefined").
fn is_key(v: Option<&Value>, max: usize) -> bool {
    let s = js::string_of(v);
    !s.is_empty() && s.len() <= max && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}
/// `new RegExp('^' + pre + '\\d{1,16}$').test(String(v))`.
fn is_id(v: Option<&Value>, pre: &str) -> bool {
    let s = js::string_of(v);
    s.strip_prefix(pre).is_some_and(|d| !d.is_empty() && d.len() <= 16 && d.bytes().all(|b| b.is_ascii_digit()))
}
/// `cvSup(o)`: a placement's cultivar and supplied size, kept only when they look like keys.
pub fn cv_sup(o: Option<&Value>) -> Map<String, Value> {
    let mut m = Map::new();
    for k in ["cv", "sup"] {
        let v = o.and_then(|o| o.get(k));
        if js::truthy(v) && is_key(v, 40) {
            m.insert(k.into(), v.cloned().unwrap_or(Value::Null));
        }
    }
    m
}
/// `lblStyle(o)`: its own label style, kept only when it is one of ours.
pub fn lbl_style(o: Option<&Value>) -> Map<String, Value> {
    let mut m = Map::new();
    if let Some(s) = o.and_then(|o| o.get("labelStyle")).and_then(Value::as_str) {
        if crate::plant_labels::LABEL_STYLES.contains(&s) {
            m.insert("labelStyle".into(), json!(s));
        }
    }
    m
}

fn truthy_num(v: Option<&Value>) -> Option<f64> {
    v.and_then(Value::as_f64).filter(|x| *x != 0.0)
}
fn r3(v: f64) -> f64 {
    js::round(v * 1000.0) / 1000.0
}
/// `densityToSpacing(d, pattern)`.
fn density_to_spacing(d: f64, pattern: &str) -> Option<f64> {
    if d.is_finite() && d > 0.0 {
        Some(r3(if pattern == "square" { 1.0 / d.sqrt() } else { (2.0 / (3f64.sqrt() * d)).sqrt() }))
    } else {
        None
    }
}
/// `defaultsFor(type, form, mature).spacing`: the spacing the seed list fills in.
fn default_spacing(ty: &str, form: &str, mature: Option<&Value>) -> f64 {
    let (h, s) = (mature.and_then(|m| m.get("h")).and_then(Value::as_f64), mature.and_then(|m| m.get("s")).and_then(Value::as_f64));
    let ms = match (h, s) {
        (Some(h), Some(s)) if h.is_finite() && s.is_finite() => s,
        _ => 1.0,
    };
    let step = |v: f64, q: f64| js::max(q, js::round(v / q) * q);
    let sp = match ty {
        "tree" => step(ms, 0.5),
        "hedge" => {
            if ms >= 1.5 {
                0.6
            } else if ms >= 0.8 {
                0.4
            } else {
                0.3
            }
        }
        "shrub" => step(ms * 0.75, 0.05),
        "grass" => {
            if form == "turf" {
                0.0
            } else {
                step(ms * 0.7, 0.05)
            }
        }
        "perennial" => step(ms * 0.6, 0.05),
        "groundcover" => step(ms * 0.5, 0.05),
        "climber" => step(js::min(ms, 3.0) * 0.6, 0.1),
        _ => step(ms * 0.7, 0.05),
    };
    r3(sp)
}
/// plants.js `spacingOf(sp, pattern)`: the species' own spacing, else from its density, else the seed list's default (m).
pub fn spacing_of(sp: &Value, pattern: &str) -> Option<f64> {
    if let Some(s) = sp.get("spacing").filter(|s| !s.is_null()) {
        return s.as_f64();
    }
    if let Some(d) = truthy_num(sp.get("density")) {
        return density_to_spacing(d, pattern);
    }
    Some(default_spacing(
        sp.get("type").and_then(Value::as_str).unwrap_or(""),
        sp.get("form").and_then(Value::as_str).unwrap_or(""),
        sp.get("size").and_then(|s| s.get("mature")),
    ))
}

fn keys_of(it: &Value) -> Vec<Value> {
    match it.get("mix").filter(|m| m.is_array()) {
        Some(m) => js::arr(Some(m)).iter().map(|x| x.get("key").cloned().unwrap_or(Value::Null)).collect(),
        None => vec![it.get("key").cloned().unwrap_or(Value::Null)],
    }
}
fn key_str(v: &Value) -> String {
    js::string_of(Some(v))
}
/// `spacingSig(it)`: what the kept spacing was for (the species and shares).
pub fn spacing_sig(it: &Value) -> String {
    match it.get("mix").filter(|m| m.is_array()) {
        Some(m) => js::arr(Some(m))
            .iter()
            .map(|x| format!("{}:{}", js::string_of(x.get("key")), js::string_of(x.get("pct"))))
            .collect::<Vec<_>>()
            .join(","),
        None => js::string_of(it.get("key")),
    }
}
/// `keptFor(it)`.
pub fn kept_for(it: &Value) -> bool {
    it.get("spacingFor").and_then(Value::as_str) == Some(spacing_sig(it).as_str())
}
/// `listSpacingM(it, index, edition)`: the spacing the plant list gives (m): the current list, or `edition`'s where a species changed since.
pub fn list_spacing_m(it: &Value, index: &Index, edition: i64) -> f64 {
    let pattern = it.get("pattern").and_then(Value::as_str).unwrap_or("triangular");
    let of = |key: &Value| -> Option<f64> {
        let k = key_str(key);
        if edition < PLANT_LIST {
            if let Some(v) = list_change(edition, &k) {
                return Some(v);
            }
        }
        index.get(&k).and_then(|sp| spacing_of(sp, pattern))
    };
    let Some(mix) = it.get("mix").filter(|m| m.is_array()) else {
        return of(it.get("key").unwrap_or(&Value::Null)).unwrap_or(0.4);
    };
    let (mut w, mut s) = (0.0, 0.0);
    for m in js::arr(Some(mix)) {
        let pct = m.get("pct").and_then(Value::as_f64).unwrap_or(f64::NAN);
        if let Some(v) = of(m.get("key").unwrap_or(&Value::Null)) {
            w += pct;
            s += pct * v;
        }
    }
    if w > 0.0 && s > 0.0 { s / w } else { 0.5 }
}
/// `usedSpacingM(it, index)`: the spacing a bed or hedge is filled at (m): its own, else the one it was saved with, else the list's.
pub fn used_spacing_m(it: &Value, index: &Index) -> f64 {
    if let Some(s) = truthy_num(it.get("spacing")) {
        return s;
    }
    if !kept_for(it) {
        return list_spacing_m(it, index, PLANT_LIST);
    }
    if let Some(s) = truthy_num(it.get("spacingUsed")) {
        return s;
    }
    list_spacing_m(it, index, truthy_num(it.get("oldList")).map_or(PLANT_LIST, |e| e as i64))
}
/// `bedSpacingM(bed, index)`.
pub fn bed_spacing_m(bed: &Value, index: &Index) -> f64 {
    used_spacing_m(bed, index)
}
/// `spacingStale(it, index)`: the kept spacing differs from what the list gives now.
pub fn spacing_stale(it: &Value, index: &Index) -> bool {
    truthy_num(it.get("spacing")).is_none()
        && kept_for(it)
        && (truthy_num(it.get("spacingUsed")).is_some() || truthy_num(it.get("oldList")).is_some())
        && (used_spacing_m(it, index) - list_spacing_m(it, index, PLANT_LIST)).abs() > 1e-9
}
/// `dropSpacing(it)`.
pub fn drop_spacing(it: &mut Value) {
    if let Some(o) = it.as_object_mut() {
        o.remove("spacingUsed");
        o.remove("oldList");
        o.remove("spacingFor");
    }
}
/// `freezeSpacing(ls, index)`: for the project file, the edition and each bed's and hedge's spacing as filled (when the list is at hand).
pub fn freeze_spacing(ls: &Value, index: Option<&Index>) -> Value {
    if !js::truthy(Some(ls)) {
        return ls.clone();
    }
    let fix = |it: &Value| -> Value {
        let Some(index) = index else { return it.clone() };
        let old = it.get("oldList").and_then(Value::as_f64).map(|e| e as i64);
        let ok = keys_of(it).iter().all(|k| {
            let ks = key_str(k);
            index.contains_key(&ks) || old.is_some_and(|e| list_change(e, &ks).is_some())
        });
        if truthy_num(it.get("spacing")).is_some() || !ok {
            return it.clone();
        }
        let mut o = it.as_object().cloned().unwrap_or_default();
        o.remove("oldList");
        o.insert("spacingUsed".into(), json!(used_spacing_m(it, index)));
        o.insert("spacingFor".into(), json!(spacing_sig(it)));
        Value::Object(o)
    };
    let mut o = ls.as_object().cloned().unwrap_or_default();
    o.insert("plantList".into(), json!(PLANT_LIST));
    for k in ["beds", "hedges"] {
        o.insert(k.into(), Value::Array(js::arr(ls.get(k)).iter().map(fix).collect()));
    }
    Value::Object(o)
}

/// `shares(mix, n)`: whole counts from percentages that add up to exactly n (largest remainder).
pub fn shares(mix: &[f64], n: f64) -> Vec<f64> {
    let tot = {
        let t: f64 = mix.iter().sum();
        if t == 0.0 || t.is_nan() { 1.0 } else { t }
    };
    let raw: Vec<f64> = mix.iter().map(|p| (p / tot) * n).collect();
    let mut out: Vec<f64> = raw.iter().map(|r| r.floor()).collect();
    let mut left = n - out.iter().sum::<f64>();
    let mut order: Vec<(f64, usize)> = raw.iter().enumerate().map(|(i, r)| (r - r.floor(), i)).collect();
    js::sort_by(&mut order, |a, b| {
        let d = b.0 - a.0;
        if d != 0.0 && !d.is_nan() { d } else { a.1 as f64 - b.1 as f64 }
    });
    if order.is_empty() {
        return out;
    }
    let mut k = 0;
    while left > 0.0 {
        out[order[k].1] += 1.0;
        k = (k + 1) % order.len();
        left -= 1.0;
    }
    out
}

fn area_of(pts: &[P2]) -> f64 {
    let mut a = 0.0;
    let n = pts.len();
    let mut j = n.wrapping_sub(1);
    for i in 0..n {
        a += (pts[j].x + pts[i].x) * (pts[j].y - pts[i].y);
        j = i;
    }
    a.abs() / 2.0
}
/// geom2d.js `pointInPolygon(x, y, pts)`.
pub fn inside(x: f64, y: f64, pts: &[P2]) -> bool {
    let mut ins = false;
    let n = pts.len();
    let mut j = n.wrapping_sub(1);
    for i in 0..n {
        let (p, q) = (pts[i], pts[j]);
        if (p.y > y) != (q.y > y) && x < ((q.x - p.x) * (y - p.y)) / (q.y - p.y) + p.x {
            ins = !ins;
        }
        j = i;
    }
    ins
}
fn seg_dist(x: f64, y: f64, a: P2, b: P2) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let l = dx * dx + dy * dy;
    let t0 = if l != 0.0 { js::max(0.0, js::min(1.0, ((x - a.x) * dx + (y - a.y) * dy) / l)) } else { 0.0 };
    js::hypot(x - (a.x + t0 * dx), y - (a.y + t0 * dy))
}
/// `edgeDist(x, y, pts, closed)`: the distance to the nearest edge.
pub fn edge_dist(x: f64, y: f64, pts: &[P2], closed: bool) -> f64 {
    let n = pts.len();
    let mut d = f64::INFINITY;
    let m = if closed { n } else { n.saturating_sub(1) };
    for i in 0..m {
        d = js::min(d, seg_dist(x, y, pts[i], pts[(i + 1) % n]));
    }
    d
}

fn xy_list(v: Option<&Value>) -> Vec<P2> {
    js::arr(v).iter().map(|p| P2 { x: js::number(p.get("x")), y: js::number(p.get("y")) }).collect()
}
/// A plant a fill placed: where, and which species of the mix.
#[derive(Clone, Debug, PartialEq)]
pub struct FillPt {
    pub x: f64,
    pub y: f64,
    pub key: Option<String>,
    pub mi: Option<usize>,
}
/// What `bedFill` gives.
#[derive(Clone, Debug)]
pub struct BedFill {
    pub pts: Vec<FillPt>,
    pub counts: Vec<(String, f64)>,
    pub mix_counts: Vec<f64>,
    pub spacing: f64,
    pub area: f64,
    pub capped: bool,
}
impl BedFill {
    pub fn to_value(&self) -> Value {
        let mut counts = Map::new();
        for (k, v) in &self.counts {
            counts.insert(k.clone(), json!(v));
        }
        json!({
            "pts": self.pts.iter().map(|p| {
                let mut m = Map::new();
                m.insert("x".into(), js::jnum(p.x));
                m.insert("y".into(), js::jnum(p.y));
                if let Some(k) = &p.key { m.insert("key".into(), json!(k)); }
                if let Some(i) = p.mi { m.insert("mi".into(), json!(i)); }
                Value::Object(m)
            }).collect::<Vec<_>>(),
            "counts": counts, "mixCounts": self.mix_counts, "spacing": js::jnum(self.spacing), "area": js::jnum(self.area), "capped": self.capped,
        })
    }
}
fn seeded(seed: Option<&Value>) -> Seeded {
    let s = seed.and_then(Value::as_f64).unwrap_or(0.0);
    let u = js::int32(s) as i32 as u32;
    Seeded::new(if u == 0 { 1.0 } else { f64::from(u) })
}

/// `bedFill(bed, index, units, keep)`: the plants of a bed. `keep(x, y, s)` (0.8 LA.5) is a place the fill may use (a planted
/// area clipped around paving); the species shares are counted after it.
pub fn bed_fill(bed: &Value, index: &Index, units: &str, keep: Option<&dyn Fn(f64, f64, f64) -> bool>) -> BedFill {
    let um = unit_m(units);
    let s_m = bed_spacing_m(bed, index);
    let s = s_m / um;
    let pts = xy_list(bed.get("pts"));
    let a_area = area_of(&pts);
    let mut out: Vec<FillPt> = Vec::new();
    let mut capped = false;
    if s > 0.0 && pts.len() >= 3 {
        let ang = js::number(bed.get("angle"));
        let a = (ang * std::f64::consts::PI) / 180.0;
        let (ca, sa) = (a.jcos(), a.jsin());
        let o = pts[0];
        let loc: Vec<P2> =
            pts.iter().map(|p| P2 { x: (p.x - o.x) * ca + (p.y - o.y) * sa, y: -(p.x - o.x) * sa + (p.y - o.y) * ca }).collect();
        let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
        for p in &loc {
            x0 = js::min(x0, p.x);
            y0 = js::min(y0, p.y);
            x1 = js::max(x1, p.x);
            y1 = js::max(y1, p.y);
        }
        let tri = bed.get("pattern").and_then(Value::as_str) != Some("square");
        let dy = if tri { (s * 3f64.sqrt()) / 2.0 } else { s };
        let edge = s / 2.0 - 1e-9;
        let mut row = 0u64;
        let mut y = y0 + s / 2.0;
        while y <= y1 && !capped {
            let shift = if tri && row % 2 == 1 { s / 2.0 } else { 0.0 };
            let mut x = x0 + s / 2.0 + shift;
            while x <= x1 {
                if !inside(x, y, &loc) || edge_dist(x, y, &loc, true) < edge {
                    x += s;
                    continue;
                }
                let (wx, wy) = (o.x + x * ca - y * sa, o.y + x * sa + y * ca);
                if keep.is_some_and(|k| !k(wx, wy, s)) {
                    x += s;
                    continue;
                }
                if out.len() >= MAX_FILL {
                    capped = true;
                    break;
                }
                out.push(FillPt { x: wx, y: wy, key: None, mi: None });
                x += s;
            }
            y += dy;
            row += 1;
        }
        if out.is_empty() {
            // a bed smaller than one spacing still gets one plant, in its middle when that is inside
            let cx = pts.iter().fold(0.0, |v, p| v + p.x) / pts.len() as f64;
            let cy = pts.iter().fold(0.0, |v, p| v + p.y) / pts.len() as f64;
            if inside(cx, cy, &pts) && keep.is_none_or(|k| k(cx, cy, 0.0)) {
                out.push(FillPt { x: cx, y: cy, key: None, mi: None });
            }
        }
    }
    // species by share, at places in a seeded random order (the same bed always fills the same way)
    let mix = js::arr(bed.get("mix"));
    let n = out.len();
    let pcts: Vec<f64> = mix.iter().map(|m| js::number(m.get("pct"))).collect();
    let cnt = shares(&pcts, n as f64);
    let mut order: Vec<usize> = (0..n).collect();
    let mut rng = seeded(bed.get("seed"));
    let mut i = n;
    while i > 1 {
        i -= 1;
        let j = (rng.next_f64() * (i as f64 + 1.0)).floor() as usize;
        order.swap(i, j);
    }
    let mut counts: Vec<(String, f64)> = Vec::new();
    let mut k = 0usize;
    for (mi, m) in mix.iter().enumerate() {
        let key = js::string_of(m.get("key"));
        let c = cnt.get(mi).copied().unwrap_or(0.0);
        let mut done = 0.0;
        while done < c {
            if let Some(q) = order.get(k).and_then(|&ix| out.get_mut(ix)) {
                q.key = Some(key.clone());
                q.mi = Some(mi);
            }
            k += 1;
            done += 1.0;
        }
        match counts.iter_mut().find(|(kk, _)| *kk == key) {
            Some((_, v)) => *v += c,
            None => counts.push((key, c)),
        }
    }
    BedFill { pts: out, counts, mix_counts: cnt, spacing: s, area: a_area, capped }
}

/// What `hedgeFill` gives.
#[derive(Clone, Debug)]
pub struct HedgeFill {
    pub pts: Vec<FillPt>,
    pub length: f64,
    pub spacing: f64,
    pub capped: bool,
}
impl HedgeFill {
    pub fn to_value(&self) -> Value {
        json!({
            "pts": self.pts.iter().map(|p| json!({ "x": js::jnum(p.x), "y": js::jnum(p.y), "key": p.key })).collect::<Vec<_>>(),
            "length": js::jnum(self.length), "spacing": js::jnum(self.spacing), "capped": self.capped,
        })
    }
}
/// `hedgeFill(hedge, index, units)`: one row centred along the line (the ends get the same margin); a second row sits beside it,
/// between the first row's plants.
pub fn hedge_fill(hedge: &Value, index: &Index, units: &str) -> HedgeFill {
    let um = unit_m(units);
    let s = used_spacing_m(hedge, index) / um;
    let gap = js::number(hedge.get("rowGap")) / um;
    let p = xy_list(hedge.get("pts"));
    let key = hedge.get("key").and_then(Value::as_str).map(str::to_string);
    let mut length = 0.0;
    for w in p.windows(2) {
        length += js::hypot(w[1].x - w[0].x, w[1].y - w[0].y);
    }
    let mut out = Vec::new();
    if !(s > 0.0) || length <= 0.0 {
        return HedgeFill { pts: out, length, spacing: s, capped: false };
    }
    let along = |d: f64| -> Option<(f64, f64, f64, f64)> {
        let mut acc = 0.0;
        for i in 0..p.len().saturating_sub(1) {
            let l = js::hypot(p[i + 1].x - p[i].x, p[i + 1].y - p[i].y);
            if d <= acc + l || i + 2 == p.len() {
                let f = if l != 0.0 { (d - acc) / l } else { 0.0 };
                let (ux, uy) = if l != 0.0 { ((p[i + 1].x - p[i].x) / l, (p[i + 1].y - p[i].y) / l) } else { (1.0, 0.0) };
                return Some((p[i].x + f * (p[i + 1].x - p[i].x), p[i].y + f * (p[i + 1].y - p[i].y), ux, uy));
            }
            acc += l;
        }
        None
    };
    let max = MAX_FILL as f64;
    let n = js::min(max, js::max(1.0, (length / s + 1e-9).floor() + 1.0));
    let start = (length - (n - 1.0) * s) / 2.0;
    let capped = n == max;
    let rows: Vec<(f64, f64, f64)> = if hedge.get("rows").and_then(Value::as_f64) == Some(2.0) {
        vec![(-gap / 2.0, 0.0, n), (gap / 2.0, s / 2.0, js::min(n - 1.0, max - n))]
    } else {
        vec![(0.0, 0.0, n)]
    };
    for (off, shift, count) in rows {
        let mut k = 0.0;
        while k < count {
            if let Some((qx, qy, ux, uy)) = along(start + shift + k * s) {
                out.push(FillPt { x: qx - uy * off, y: qy + ux * off, key: key.clone(), mi: None });
            }
            k += 1.0;
        }
    }
    HedgeFill { pts: out, length, spacing: s, capped }
}

/// `supplyWords()`: the supplied-size words in the app's language (a key with no text is left out).
pub fn supply_words() -> Vec<(String, String)> {
    let mut w = Vec::new();
    for k in ["container", "rootball", "wrapped", "bareroot", "plug", "seed", "girth", "stem"] {
        let key = format!("ls.sup.{k}");
        let v = crate::i18n::t0(&key);
        if !v.is_empty() && v != key {
            w.push((k.to_string(), v));
        }
    }
    w
}

// ---- the project file's landscape (untrusted) ----

fn fin_v(v: Option<&Value>) -> Option<f64> {
    v.and_then(Value::as_f64).filter(|x| x.is_finite())
}
/// `str(v, n)`: `String(v ?? '')` with control characters turned to spaces, cut to `n` UTF-16 units.
fn str_n(v: Option<&Value>, n: usize) -> String {
    js::slice16(&js::strip_controls(&js::string_or_empty(v), " "), n)
}
fn xy(q: Option<&Value>) -> Option<Value> {
    let q = q.filter(|q| q.is_object())?;
    let (x, y) = (fin_v(q.get("x"))?, fin_v(q.get("y"))?);
    (x.abs() < 1e9 && y.abs() < 1e9).then(|| json!({ "x": x, "y": y }))
}
fn list<'a>(v: Option<&'a Value>, max: usize) -> &'a [Value] {
    let a = js::arr(v);
    &a[..a.len().min(max)]
}
/// stack.js `cleanOrder(order)`: the ids of the ground modifiers' order.
pub fn clean_order(order: Option<&Value>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for x in js::arr(order) {
        let Some(s) = x.as_str() else { continue };
        let b = s.as_bytes();
        let letters = b.iter().take_while(|c| c.is_ascii_lowercase()).count();
        let digits = &b[letters..];
        if (1..=8).contains(&letters)
            && (1..=16).contains(&digits.len())
            && digits.iter().all(u8::is_ascii_digit)
            && !out.iter().any(|o| o == s)
        {
            out.push(s.to_string());
        }
    }
    out.truncate(5000);
    out
}
/// stack.js `cleanLevels(list)`: spot levels and gradient arrows.
pub fn clean_levels(levels: Option<&Value>) -> Vec<Value> {
    let xy_ok = |v: Option<&Value>| fin_v(v).filter(|x| x.abs() < 1e9);
    let mut out = Vec::new();
    for l in list(levels, 5000) {
        let id = js::string_of(l.get("id"));
        let b = id.as_bytes();
        let letters = b.iter().take_while(|c| c.is_ascii_lowercase()).count();
        let digits = &b[letters..];
        if !l.is_object() || !((1..=8).contains(&letters) && (1..=16).contains(&digits.len()) && digits.iter().all(u8::is_ascii_digit)) {
            continue;
        }
        let (Some(x), Some(y)) = (xy_ok(l.get("x")), xy_ok(l.get("y"))) else { continue };
        let on = if l.get("on").and_then(Value::as_str) == Some("existing") { "existing" } else { "proposed" };
        if l.get("kind").and_then(Value::as_str) == Some("grade") {
            if let (Some(x2), Some(y2)) = (xy_ok(l.get("x2")), xy_ok(l.get("y2"))) {
                if js::hypot(x2 - x, y2 - y) > 1e-9 {
                    out.push(json!({ "id": id, "kind": "grade", "x": x, "y": y, "x2": x2, "y2": y2, "on": on }));
                }
            }
        } else {
            out.push(json!({ "id": id, "kind": "spot", "x": x, "y": y, "on": on }));
        }
    }
    out
}
/// `cleanAssets(obj)`: a project's own plant symbols and 3D models (untrusted: shapes checked, sizes capped).
pub fn clean_assets(obj: &Value) -> Value {
    let mut out = Map::new();
    let mut tris = 0.0;
    let entries: Vec<(String, &Value)> = match obj {
        Value::Object(m) => m.iter().map(|(k, v)| (k.clone(), v)).collect(),
        Value::Array(a) => a.iter().enumerate().map(|(i, v)| (i.to_string(), v)).collect(),
        _ => Vec::new(),
    };
    for (id, a) in entries.into_iter().take(200) {
        if !is_key(Some(&json!(id)), 40) || !a.is_object() {
            continue;
        }
        let name = str_n(a.get("name"), 120);
        let kind = a.get("kind").and_then(Value::as_str);
        if kind == Some("symbol") && a.get("entities").is_some_and(Value::is_array) {
            let ok = |v: Option<&Value>| fin_v(v).is_some_and(|x| x.abs() <= 2.0);
            let fi = |v: Option<&Value>| fin_v(v).is_some();
            let mut ents: Vec<Value> = Vec::new();
            for e in list(a.get("entities"), 2000) {
                let ty = e.get("type").and_then(Value::as_str);
                let good = e.is_object()
                    && match ty {
                        Some("circle") => ok(e.get("x")) && ok(e.get("y")) && ok(e.get("r")),
                        Some("arc") => ok(e.get("x")) && ok(e.get("y")) && ok(e.get("r")) && fi(e.get("a0")) && fi(e.get("a1")),
                        Some("line") => ok(e.get("x1")) && ok(e.get("y1")) && ok(e.get("x2")) && ok(e.get("y2")),
                        Some("poly") => {
                            let p = js::arr(e.get("pts"));
                            e.get("pts").is_some_and(Value::is_array)
                                && p.len() >= 2
                                && p.len() <= 20000
                                && p.iter().all(|q| q.is_array() && ok(q.get(0)) && ok(q.get(1)))
                        }
                        _ => false,
                    };
                if !good {
                    continue;
                }
                if ty == Some("poly") {
                    let pts: Vec<Value> = js::arr(e.get("pts")).iter().map(|p| json!([p[0], p[1]])).collect();
                    ents.push(json!({ "type": "poly", "pts": pts, "closed": js::truthy(e.get("closed")) }));
                } else {
                    ents.push(e.clone());
                }
            }
            if !ents.is_empty() {
                out.insert(id, json!({ "kind": "symbol", "name": name, "entities": ents }));
            }
        } else if kind == Some("model") && a.get("positions").is_some_and(Value::is_array) && a.get("indices").is_some_and(Value::is_array)
        {
            let (pos, idx) = (js::arr(a.get("positions")), js::arr(a.get("indices")));
            let (n, t) = (pos.len() as f64 / 3.0, idx.len() as f64 / 3.0);
            if !js::is_integer(n) || !js::is_integer(t) || t < 1.0 || tris + t > 200000.0 || !pos.iter().all(|v| fin_v(Some(v)).is_some()) {
                continue;
            }
            if !idx.iter().all(|i| i.as_f64().is_some_and(|x| js::is_integer(x) && x >= 0.0 && x < n)) {
                continue;
            }
            tris += t;
            out.insert(id, json!({ "kind": "model", "name": name, "positions": pos, "indices": idx }));
        }
    }
    Value::Object(out)
}

/// The cleaners of the other landscape lists, which this crate does not hold yet (grading, planted areas, freeform, sections,
/// worksheets) and the plants library's `readPlants` for the palette: `cleanLandscape` calls each exactly where the JS does.
pub struct Cleaners<'a> {
    pub palette: Option<&'a dyn Fn(&[Value]) -> Vec<Value>>,
    pub grading: &'a dyn Fn(Option<&Value>, &str) -> Value,
    pub freeform: &'a dyn Fn(&Value) -> Value,
    pub areas: &'a dyn Fn(&Value, &str) -> Value,
    pub sections: &'a dyn Fn(&Value, &str) -> Value,
    pub worksheet: &'a dyn Fn(&Value) -> Option<Value>,
}

/// `cleanLandscape(obj, units, cleanPalette)`: the project file's `landscape` (untrusted). Returns a fresh state; bad items are dropped.
pub fn clean_landscape(obj: Option<&Value>, units: &str, c: &Cleaners) -> Value {
    let mut s = empty_landscape();
    let Some(obj) = obj.filter(|o| o.is_object()) else { return s };
    let in_range = |v: Option<&Value>, lo: f64, hi: f64| fin_v(v).filter(|x| *x >= lo && *x <= hi);
    let ed = obj
        .get("plantList")
        .and_then(Value::as_f64)
        .filter(|e| js::is_integer(*e) && *e >= 1.0 && *e <= PLANT_LIST as f64)
        .map_or(1, |e| e as i64);
    // 0.7.1: the spacing a bed or hedge was filled at (saved), or, from a file of an older plant list, which edition it was
    let kept = |o: &Value, item: &Value| -> Map<String, Value> {
        let mut m = Map::new();
        let keys = keys_of(item);
        let sig = spacing_sig(item);
        let sf = o.get("spacingFor").and_then(Value::as_str);
        if let (Some(u), Some(f)) = (in_range(o.get("spacingUsed"), 0.05, 50.0), sf) {
            m.insert("spacingUsed".into(), json!(u));
            m.insert("spacingFor".into(), json!(js::slice16(f, 2000)));
            return m;
        }
        let e = o
            .get("oldList")
            .and_then(Value::as_f64)
            .filter(|e| js::is_integer(*e) && *e >= 1.0 && *e < PLANT_LIST as f64)
            .map_or(ed, |e| e as i64);
        if e < PLANT_LIST && keys.iter().any(|k| e <= 1 && list_change(1, &key_str(k)).is_some()) {
            m.insert("oldList".into(), json!(e));
            m.insert("spacingFor".into(), json!(sf.map_or(sig, |f| js::slice16(f, 2000))));
        }
        m
    };
    if let (Some(clean), Some(p)) = (c.palette, obj.get("palette").filter(|p| p.is_array())) {
        s["palette"] = Value::Array(clean(list(Some(p), 5000)));
    }
    let mut plants = Vec::new();
    for p in list(obj.get("plants"), MAX_PLANTS) {
        let Some(q) = xy(Some(p)) else { continue };
        if !is_key(p.get("key"), 64) || !is_id(p.get("id"), "l") {
            continue;
        }
        let mut m = Map::new();
        m.insert("id".into(), p.get("id").cloned().unwrap_or(Value::Null));
        m.insert("key".into(), p.get("key").cloned().unwrap_or(Value::Null));
        m.extend(cv_sup(Some(p)));
        m.extend(q.as_object().cloned().unwrap_or_default());
        m.insert("z".into(), fin_v(p.get("z")).filter(|z| z.abs() < 1e6).map_or(Value::Null, |z| json!(z)));
        if js::truthy(p.get("label")) {
            m.insert("label".into(), json!(str_n(p.get("label"), 200)));
        }
        m.extend(lbl_style(Some(p)));
        plants.push(Value::Object(m));
    }
    s["plants"] = Value::Array(plants);
    let mut beds = Vec::new();
    for b in list(obj.get("beds"), MAX_BEDS) {
        let pts: Vec<Value> = list(b.get("pts"), 5000).iter().filter_map(|p| xy(Some(p))).collect();
        if pts.len() < 3 || !is_id(b.get("id"), "l") {
            continue;
        }
        let mut mix = Vec::new();
        for m in list(b.get("mix"), 20) {
            if m.is_object() && is_key(m.get("key"), 64) && fin_v(m.get("pct")).is_some_and(|p| p > 0.0 && p <= 100.0) {
                let mut o = Map::new();
                o.insert("key".into(), m.get("key").cloned().unwrap_or(Value::Null));
                o.insert("pct".into(), m.get("pct").cloned().unwrap_or(Value::Null));
                o.extend(cv_sup(Some(m)));
                mix.push(Value::Object(o));
            }
        }
        if mix.is_empty() {
            continue;
        }
        let name = str_n(b.get("name"), 120);
        let angle = fin_v(b.get("angle")).map_or(0.0, |a| ((a % 360.0) + 360.0) % 360.0);
        let seed =
            b.get("seed").and_then(Value::as_f64).filter(|x| js::is_integer(*x)).map_or(1.0, |x| f64::from(js::int32(x) as i32 as u32));
        let mut o = Map::new();
        o.insert("id".into(), b.get("id").cloned().unwrap_or(Value::Null));
        o.insert("name".into(), json!(if name.is_empty() { crate::i18n::t0("ls.bed.default") } else { name }));
        o.insert("pts".into(), Value::Array(pts));
        o.insert("mix".into(), Value::Array(mix.clone()));
        o.insert("spacing".into(), in_range(b.get("spacing"), 0.05, 50.0).map_or(Value::Null, |x| json!(x)));
        o.insert("pattern".into(), json!(if b.get("pattern").and_then(Value::as_str) == Some("square") { "square" } else { "triangular" }));
        o.insert("angle".into(), json!(angle));
        o.insert("seed".into(), json!(seed));
        o.extend(lbl_style(Some(b)));
        o.extend(kept(b, &json!({ "mix": mix })));
        if let Some(l) = crate::hardscape::clean_link(b.get("link")) {
            o.insert("link".into(), l);
        }
        beds.push(Value::Object(o));
    }
    s["beds"] = Value::Array(beds);
    let mut hedges = Vec::new();
    for h in list(obj.get("hedges"), MAX_BEDS) {
        let pts: Vec<Value> = list(h.get("pts"), 5000).iter().filter_map(|p| xy(Some(p))).collect();
        if pts.len() < 2 || !is_id(h.get("id"), "l") || !is_key(h.get("key"), 64) {
            continue;
        }
        let name = str_n(h.get("name"), 120);
        let mut o = Map::new();
        o.insert("id".into(), h.get("id").cloned().unwrap_or(Value::Null));
        o.insert("name".into(), json!(if name.is_empty() { crate::i18n::t0("ls.hedge.default") } else { name }));
        o.insert("pts".into(), Value::Array(pts));
        o.insert("key".into(), h.get("key").cloned().unwrap_or(Value::Null));
        o.extend(cv_sup(Some(h)));
        o.insert("spacing".into(), in_range(h.get("spacing"), 0.05, 50.0).map_or(Value::Null, |x| json!(x)));
        o.insert("rows".into(), json!(if h.get("rows").and_then(Value::as_f64) == Some(2.0) { 2 } else { 1 }));
        o.insert("rowGap".into(), json!(fin_v(h.get("rowGap")).filter(|g| *g > 0.0 && *g <= 10.0).unwrap_or(0.4)));
        o.extend(lbl_style(Some(h)));
        o.extend(kept(h, &json!({ "key": h.get("key") })));
        if let Some(l) = crate::hardscape::clean_link(h.get("link")) {
            o.insert("link".into(), l);
        }
        hedges.push(Value::Object(o));
    }
    s["hedges"] = Value::Array(hedges);
    s["grading"] = (c.grading)(obj.get("grading"), units);
    s["hardscape"] = Value::Array(crate::hardscape::clean_hardscape(obj.get("hardscape"), units));
    if js::truthy(obj.get("irrigation")) {
        s["irrigation"] = crate::landscape_irrigation::clean_irrigation(obj.get("irrigation").unwrap_or(&Value::Null)).to_json();
    }
    if let Some(f) = obj.get("freeform").filter(|f| js::truthy(Some(f))) {
        s["freeform"] = (c.freeform)(f);
    }
    if let Some(a) = obj.get("areas").filter(|a| js::truthy(Some(a))) {
        s["areas"] = (c.areas)(a, units);
    }
    if obj.get("stack").is_some_and(Value::is_array) {
        s["stack"] = json!(clean_order(obj.get("stack")));
    }
    if obj.get("levels").is_some_and(Value::is_array) {
        s["levels"] = Value::Array(clean_levels(obj.get("levels")));
    }
    if let Some(ss) = obj.get("symbolScale").filter(|v| v.is_object() || v.is_array()) {
        let sv = |v: Option<&Value>| in_range(v, 1.0, 1e6);
        let (a, b) = (sv(ss.get("simple")), sv(ss.get("outline")));
        if a.is_some() || b.is_some() {
            let simple = a.unwrap_or(500.0);
            s["symbolScale"] = json!({ "simple": simple, "outline": js::min(b.unwrap_or(200.0), simple) });
        }
    }
    if let Some(l) = obj.get("symbolLevel").and_then(Value::as_str).filter(|l| ["simple", "outline", "detailed"].contains(l)) {
        s["symbolLevel"] = json!(l);
    }
    if obj.get("sections").is_some_and(Value::is_array) {
        s["sections"] = (c.sections)(obj.get("sections").unwrap_or(&Value::Null), units);
    }
    if let Some(p) = obj.get("plants3d").and_then(Value::as_str).filter(|p| ["simple", "forms", "own"].contains(p)) {
        s["plants3d"] = json!(p);
    }
    if let Some(a) = obj.get("assets").filter(|a| a.is_object() || a.is_array()) {
        s["assets"] = clean_assets(a);
    }
    if obj.get("worksheets").is_some_and(Value::is_array) {
        s["worksheets"] = Value::Array(list(obj.get("worksheets"), 200).iter().filter_map(|w| (c.worksheet)(w)).collect());
    }
    if let Some(sh) = obj.get("show").and_then(Value::as_str).filter(|v| ["plant", "young", "established", "mature"].contains(v)) {
        s["show"] = json!(sh);
    }
    if obj.get("planMature") == Some(&json!(false)) {
        s["planMature"] = json!(false);
    }
    if let Some(l) = obj.get("label").and_then(Value::as_str) {
        let t = str_n(Some(&json!(l)), 200);
        s["label"] = json!(if t.is_empty() { "{name}".to_string() } else { t });
    }
    if obj.get("labels") == Some(&json!(false)) {
        s["labels"] = json!(false);
    }
    if let Some(l) = obj.get("labelStyle").and_then(Value::as_str).filter(|l| crate::plant_labels::LABEL_STYLES.contains(l) && *l != "text")
    {
        s["labelStyle"] = json!(l);
    }
    s
}
