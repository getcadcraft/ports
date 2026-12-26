//! spaces.js — Spaces (0.4 K17): every markup on a sheet is "in" the smallest space holding the middle of its bounds.
//! sketch.js — sketch to scale (0.4 K18): the next point typed as a real length and an angle.
//! legend.js — a markup legend that counts as you go (0.4 K21).

use crate::collate::locale_compare;
use crate::holes::{in_ring, ring_area};
use crate::model::Markup;
use crate::units::{Cal, parse_length};

pub type P = [f64; 2];

/// `spaceAt(p, spaces)` → the index of the smallest space whose outline holds p.
pub fn space_at(p: P, spaces: &[&Markup]) -> Option<usize> {
    let mut best = None;
    let mut area = f64::INFINITY;
    for (i, s) in spaces.iter().enumerate() {
        let Some(pts) = s.pts.as_ref() else { continue };
        if pts.len() < 3 || !in_ring(p, pts) {
            continue;
        }
        let a = ring_area(pts);
        if a < area {
            best = Some(i);
            area = a;
        }
    }
    best
}

/// `spaceOf(m, spacesOnSheet, boundsOf)` → the space's name ('' when none; spaces are in none).
pub fn space_of(m: &Markup, spaces: &[&Markup], bounds_of: &dyn Fn(&Markup) -> Option<[f64; 4]>) -> String {
    if m.kind == "space" || spaces.is_empty() {
        return String::new();
    }
    let Some(b) = bounds_of(m) else { return String::new() };
    match space_at([(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0], spaces).and_then(|i| spaces.get(i)) {
        Some(s) => s.label.clone(),
        None => String::new(),
    }
}

/// `sketchPoint(from, toward, text, cal, rot)` → `Ok(pt)` or `Err(language key)`.
pub fn sketch_point(from: P, toward: P, text: &str, cal: Option<&Cal>, rot: f64) -> Result<P, &'static str> {
    let Some(cal) = cal.filter(|c| c.mm_per_pt > 0.0) else { return Err("sketch.err.scale") };
    let mut parts = text.split(['<', '@']);
    let len_text = parts.next().unwrap_or("");
    let ang_text = parts.next();
    let mm = parse_length(len_text, &cal.unit).unwrap_or(f64::NAN);
    if !(mm > 0.0) {
        return Err("sketch.err.length");
    }
    let len = mm / cal.mm_per_pt;
    let (dx, dy);
    match ang_text.map(crate::js::trim).filter(|a| !a.is_empty()) {
        Some(a) => {
            let a = a.strip_suffix('°').unwrap_or(a);
            let deg = crate::js::str_to_number(a);
            if !deg.is_finite() {
                return Err("sketch.err.angle");
            }
            let r = if rot != 0.0 && !rot.is_nan() { rot } else { 0.0 };
            let ang = ((deg + r) * std::f64::consts::PI) / 180.0;
            dx = crate::js::JsMath::jcos(ang);
            dy = crate::js::JsMath::jsin(ang);
        }
        None => {
            let (vx, vy) = (toward[0] - from[0], toward[1] - from[1]);
            let d = crate::js::hypot(vx, vy);
            if d < 1e-9 {
                return Err("sketch.err.direction");
            }
            dx = vx / d;
            dy = vy / d;
        }
    }
    Ok([from[0] + dx * len, from[1] + dy * len])
}

/// One legend row.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub label: String,
    pub color: String,
    pub kind: String,
    pub n: f64,
}

/// A legend filter (WB.3): what to leave out. A markup is left out when its type or layer is listed, or its name, type name,
/// label, subject or layer contains one of the words of `text` (separated by commas: any one matches).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LegendFilter {
    pub types: Vec<String>,
    pub layers: Vec<String>,
    pub text: String,
}

/// `cleanLegendFilter(f)`: a clean filter: known shapes only, short lists, no duplicates; none when it leaves nothing out.
pub fn clean_legend_filter(f: &serde_json::Value) -> Option<LegendFilter> {
    use serde_json::Value;
    if !f.is_object() {
        return None;
    }
    let list = |v: Option<&Value>, n: usize| -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for x in v.and_then(Value::as_array).map_or(&[][..], Vec::as_slice) {
            let Some(t) = x.as_str() else { continue };
            let t = crate::js::slice16(t, 60);
            if !out.contains(&t) {
                out.push(t);
            }
        }
        out.truncate(n);
        out
    };
    let types: Vec<String> =
        list(f.get("types"), 40).into_iter().filter(|x| !x.is_empty() && x.bytes().all(|b| b.is_ascii_lowercase())).collect();
    let layers = list(f.get("layers"), 100);
    let text = match f.get("text").and_then(Value::as_str) {
        Some(t) => {
            let cleaned: String = t.chars().filter(|c| (*c as u32) > 0x1f).collect();
            crate::js::slice16(crate::js::trim(&cleaned), 120)
        }
        None => String::new(),
    };
    (!types.is_empty() || !layers.is_empty() || !text.is_empty()).then_some(LegendFilter { types, layers, text })
}

/// `leftOut(m, f, name)`: is this markup left out of the legend by the filter?
pub fn left_out(m: &Markup, f: Option<&LegendFilter>, name: &dyn Fn(&Markup) -> String) -> bool {
    let Some(f) = f else { return false };
    if f.types.contains(&m.kind) || f.layers.contains(&m.layer) {
        return true;
    }
    let lower = |x: &str| crate::js::lower(x);
    let words: Vec<String> = lower(&f.text).split(',').map(|w| crate::js::trim(w).to_string()).filter(|w| !w.is_empty()).collect();
    if words.is_empty() {
        return false;
    }
    let hay: Vec<String> =
        [m.subject.clone(), name(m), m.kind.clone(), m.label.clone(), m.layer.clone()].iter().map(|x| lower(x)).collect();
    words.iter().any(|w| hay.iter().any(|h| h.contains(w.as_str())))
}

/// What a filter can name: the types and the layers of the markups a legend would count.
#[derive(Debug, Clone, PartialEq)]
pub struct LegendKinds {
    /// `(type, its name, how many)`, by name
    pub types: Vec<(String, String, f64)>,
    /// `(layer, how many)`, by layer name ('' = no layer)
    pub layers: Vec<(String, f64)>,
}

/// `legendKinds(markups, {sheet, scope, name})`.
pub fn legend_kinds(markups: &[&Markup], sheet: Option<&str>, scope: &str, name: &dyn Fn(&Markup) -> String) -> LegendKinds {
    let mut types: Vec<(String, String, f64)> = Vec::new();
    let mut layers: Vec<(String, f64)> = Vec::new();
    for m in markups {
        if matches!(m.kind.as_str(), "legend" | "foreign" | "space") || m.locked {
            continue;
        }
        if scope != "set" && m.sheet.as_deref() != sheet {
            continue;
        }
        match types.iter_mut().find(|t| t.0 == m.kind) {
            Some(t) => t.2 += 1.0,
            None => types.push((m.kind.clone(), name(m), 1.0)),
        }
        match layers.iter_mut().find(|l| l.0 == m.layer) {
            Some(l) => l.1 += 1.0,
            None => layers.push((m.layer.clone(), 1.0)),
        }
    }
    let ord = |d: f64| d.partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal);
    types.sort_by(|a, b| ord(locale_compare(&a.1, &b.1)));
    layers.sort_by(|a, b| ord(locale_compare(&a.0, &b.0)));
    LegendKinds { types, layers }
}

/// `legendRows(markups, {sheet, scope, name})` (most first, ≤ 40).
pub fn legend_rows(markups: &[&Markup], sheet: Option<&str>, scope: &str, name: &dyn Fn(&Markup) -> String) -> Vec<Row> {
    legend_rows_filtered(markups, sheet, scope, name, None)
}

/// `legendRows(markups, {sheet, scope, name, filter})`: one row per kind of markup (its subject or type name, its color and its
/// type), with how many there are (a count group counts its marks); what the filter leaves out is not counted.
pub fn legend_rows_filtered(
    markups: &[&Markup],
    sheet: Option<&str>,
    scope: &str,
    name: &dyn Fn(&Markup) -> String,
    filter: Option<&LegendFilter>,
) -> Vec<Row> {
    let mut by: Vec<(String, Row)> = Vec::new();
    for m in markups {
        if matches!(m.kind.as_str(), "legend" | "foreign" | "space") || m.locked {
            continue;
        }
        if scope != "set" && m.sheet.as_deref() != sheet {
            continue;
        }
        if left_out(m, filter, name) {
            continue;
        }
        let nm = name(m);
        let base = if m.subject.is_empty() { nm.clone() } else { m.subject.clone() };
        let t = crate::js::trim(&base);
        let label = if t.is_empty() { nm } else { t.to_string() };
        let color = if m.style.color.is_empty() { "#000000".to_string() } else { m.style.color.clone() };
        let k = format!("{label}\u{0}{color}\u{0}{}", m.kind);
        let n = if m.kind == "count" { m.pts.as_ref().map_or(0.0, |p| p.len() as f64) } else { 1.0 };
        match by.iter_mut().find(|(kk, _)| *kk == k) {
            Some((_, r)) => r.n += n,
            None => by.push((k, Row { label, color, kind: m.kind.clone(), n })),
        }
    }
    let mut rows: Vec<Row> = by.into_iter().map(|(_, r)| r).collect();
    rows.sort_by(|a, b| {
        let d = b.n - a.n;
        let d = if d != 0.0 && !d.is_nan() { d } else { locale_compare(&a.label, &b.label) };
        d.partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal)
    });
    rows.truncate(40);
    rows
}

/// `rowsKey(rows)`.
pub fn rows_key(rows: &[Row]) -> String {
    rows.iter().map(|r| format!("{}:{}:{}:{}", r.label, r.color, r.kind, crate::js::num_to_string(r.n))).collect::<Vec<_>>().join("|")
}
