//! quantities/rules.js — the measurement rules shared by BimCraft and TakeoffCraft, as BimCraft's wall code uses them:
//! `measure`, `wallSide` (one face of a wall less its openings and a cut), `deducts` (BK.42: not above the method's minimum size),
//! `outlineArea`, `finishFaces` and `addMeasures`. (TakeoffCraft has the same file over JSON values in `cc-takeoff`.)

use serde_json::Value as J;

/// `RULE_VERSION`
pub const RULE_VERSION: i64 = 1;

/// `num(v)`: a positive finite number, else 0.
pub fn num(v: f64) -> f64 {
    if v.is_finite() && v > 0.0 { v } else { 0.0 }
}

/// `{ gross, deductions, net }`
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Measure {
    pub gross: f64,
    pub deductions: f64,
    pub net: f64,
}

/// `measure(gross, deductions)` with a list of deductions.
pub fn measure(gross: f64, deductions: &[f64]) -> Measure {
    let g = num(gross);
    let d: f64 = deductions.iter().fold(0.0, |s, v| s + num(*v));
    let net = if g - d > 0.0 { g - d } else { 0.0 };
    Measure { gross: g, deductions: g - net, net }
}

/// A rule `{ minArea, inclusive }` (BK.42).
#[derive(Clone, Copy, Debug, Default)]
pub struct Rule {
    pub min_area: f64,
    /// `inclusive === false` is `Some(false)`
    pub inclusive: Option<bool>,
}

/// `deducts(area, rule)`
pub fn deducts(area: f64, rule: Option<&Rule>) -> bool {
    let min = match rule {
        Some(r) if r.min_area > 0.0 => r.min_area,
        _ => 0.0,
    };
    if !(min > 0.0) {
        return true;
    }
    let eps = min * 2e-4;
    if (area - min).abs() <= eps {
        return rule.is_some_and(|r| r.inclusive == Some(false));
    }
    area > min
}

/// An opening `{ id?, width, height }` or `{ id?, area }`.
#[derive(Clone, Debug, Default)]
pub struct QOpening {
    /// the opening's `id`, as text with its type (two openings with the same one are one)
    pub id: Option<String>,
    pub area: Option<f64>,
    pub width: f64,
    pub height: f64,
}

/// What `wallSide` answers: the three numbers and, with a rule or a cut, the extras.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Side {
    pub m: Measure,
    /// `junctions`, `deducted`, `notDeducted`, `notDeductedArea` (None = the plain three numbers)
    pub extra: Option<SideExtra>,
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SideExtra {
    pub junctions: f64,
    pub deducted: usize,
    pub not_deducted: usize,
    pub not_deducted_area: f64,
}

/// `wallSide({ length, height, gross, openings, rule, cut })`
pub fn wall_side(length: f64, height: f64, gross: Option<f64>, openings: &[Option<QOpening>], rule: Option<&Rule>, cut: f64) -> Side {
    let mut seen: Vec<&str> = Vec::new();
    let mut cuts: Vec<f64> = Vec::new();
    let (mut kept, mut kept_area) = (0usize, 0.0);
    for o in openings.iter().flatten() {
        if let Some(id) = &o.id {
            if seen.contains(&id.as_str()) {
                continue;
            }
            seen.push(id);
        }
        let a = match o.area {
            Some(a) => num(a),
            None => num(o.width) * num(o.height),
        };
        if rule.is_some() && a > 0.0 && !deducts(a, rule) {
            kept += 1;
            kept_area += a;
            continue;
        }
        cuts.push(a);
    }
    let g = match gross {
        Some(x) => num(x),
        None => num(length) * num(height),
    };
    let mm = measure(if g - num(cut) > 0.0 { g - num(cut) } else { 0.0 }, &cuts);
    if rule.is_none() && !(cut > 0.0) {
        return Side { m: mm, extra: None };
    }
    let junctions = if g < num(cut) { g } else { num(cut) };
    Side { m: mm, extra: Some(SideExtra { junctions, deducted: cuts.len(), not_deducted: kept, not_deducted_area: kept_area }) }
}

/// `outlineArea(outer, holes, rule)`
pub fn outline_area(outer: f64, holes: &[f64], rule: Option<&Rule>) -> Measure {
    let list: Vec<f64> = match rule {
        Some(_) => holes.iter().copied().filter(|a| deducts(num(*a), rule)).collect(),
        None => holes.to_vec(),
    };
    measure(outer, &list)
}

/// A face that carries a finish.
#[derive(Clone, Debug, PartialEq)]
pub struct FinishFace {
    pub index: usize,
    pub mat: String,
    pub material_id: J,
    pub side: &'static str,
}

fn lay_t(l: &J) -> f64 {
    match l.get("t").and_then(J::as_f64) {
        Some(t) if t > 0.0 => t,
        _ => 0.0,
    }
}
fn truthy(v: Option<&J>) -> bool {
    match v {
        None | Some(J::Null) => false,
        Some(J::Bool(b)) => *b,
        Some(J::Number(n)) => n.as_f64().is_some_and(|x| x != 0.0),
        Some(J::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

/// `finishFaces(layers)`
pub fn finish_faces(layers: &[J]) -> Vec<FinishFace> {
    let cores: Vec<usize> = layers.iter().enumerate().filter(|(_, l)| truthy(l.get("core"))).map(|(i, _)| i).collect();
    let has_core = !cores.is_empty();
    let (first, last) = (cores.first().copied().unwrap_or(0), cores.last().copied().unwrap_or(0));
    let total: f64 = layers.iter().fold(0.0, |s, l| s + lay_t(l));
    let mut out = Vec::new();
    let mut start = 0.0;
    for (index, l) in layers.iter().enumerate() {
        let centre = start + lay_t(l) / 2.0;
        start += lay_t(l);
        if l.get("function").and_then(J::as_str) != Some("finish")
            || l.get("kind").and_then(J::as_str) == Some("cavity")
            || !(lay_t(l) > 0.0)
        {
            continue;
        }
        if has_core && index >= first && index <= last {
            continue;
        }
        let exterior = if !has_core { centre <= total / 2.0 + 1e-9 } else { index < first };
        let mat = match l.get("mat") {
            None | Some(J::Null) => String::new(),
            Some(J::String(s)) => s.clone(),
            Some(o) => o.to_string(),
        };
        let material_id = match l.get("materialId") {
            None => J::Null,
            Some(v) => v.clone(),
        };
        out.push(FinishFace { index, mat, material_id, side: if exterior { "exterior" } else { "interior" } });
    }
    out
}

/// `addMeasures(list)`
pub fn add_measures(list: &[Option<Measure>]) -> Measure {
    let mut o = Measure::default();
    for m in list.iter().flatten() {
        o.gross += num(m.gross);
        o.deductions += num(m.deductions);
        o.net += num(m.net);
    }
    o
}
