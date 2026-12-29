//! cost5d.js — 5D: costs on the 4D schedule (0.8 EG.17; the JavaScript 0.17.0 `app/cost5d.js`). Each element's
//! quantities are priced from a price table (material and labour per unit, a waste allowance), each 4D task collects
//! the cost of its elements, the cost is spread over the task's days, and the days add up to the cash-flow curve.
//! Pure: the model walk (`readElements`) and the project property set (`readCostSettings`, `setCostSettings`) are the
//! IFC reader's half; here the settings come in as the property values.
//!
//! Deviations from the JavaScript: day numbers and element ids are whole numbers (`i64`); a unit or a task field that
//! names an Object.prototype member (`constructor`) is not emulated; `spread` and `cash_flow` give up (empty) on a span
//! of more than 5 million days instead of exhausting memory.

#![allow(clippy::arithmetic_side_effects, clippy::cast_possible_truncation, clippy::cast_precision_loss, clippy::cast_sign_loss)]

use std::collections::{BTreeSet, HashMap, HashSet};

use serde_json::{Map, Value as J};

use crate::carbon::Part;
use crate::carbon_factors::{self as cf, cell, guard, norm, parse_csv, unguard};
use crate::family_recipe::{self as fr, Recipe};
use crate::ifc_4d::{self, Task, day_text};
use crate::js::{self, OMap};
use crate::jsv::{self, jnum, sval};

pub const FORMAT: &str = "cadcraft-price-table";
pub const DEFAULT_CURRENCY: &str = "USD";
pub const PROFILES: [&str; 4] = ["even", "front", "back", "bell"];
pub const LIMIT_ROWS: usize = 5000;
pub const LIMIT_KEYWORDS: usize = 20;
pub const LIMIT_TEXT: usize = 2_000_000;
pub const LIMIT_COST: f64 = 1e12;
pub const PRICE_HEADER: [&str; 12] =
    ["id", "match", "classes", "unit", "density", "mat", "lab", "waste", "source", "note", "name", "chapter"];
pub const TIME_UNITS: [&str; 4] = ["day", "workday", "week", "month"];
pub const TIME_LIMIT_LINES: usize = 500;
pub const TIME_LIMIT_TASKS: usize = 2000;
pub const TIME_LIMIT_DAYS: f64 = 40000.0;
pub const PSET: &str = "CadCraft_Cost5D";
pub const VERSION_FORMAT: &str = "cadcraft-cost-versions";
pub const VERSION_COUNT: usize = 20;

/// `UNITS[unit]`: the quantity a unit measures and its size in metres-based units.
pub fn units(unit: &str) -> Option<(&'static str, f64)> {
    Some(match unit {
        "m3" => ("volume", 1.0),
        "m2" => ("area", 1.0),
        "m" => ("length", 1.0),
        "kg" => ("mass", 1.0),
        "item" => ("count", 1.0),
        "cy" => ("volume", 0.764554858),
        "cf" => ("volume", 0.0283168466),
        "sf" => ("area", 0.09290304),
        "lf" => ("length", 0.3048),
        _ => return None,
    })
}

fn cents(d: f64) -> f64 {
    js::round(d * 100.0)
}
fn money(c: f64) -> f64 {
    js::round(c) / 100.0
}

/// `cleanCurrency(x)`: an ISO 4217 style code (three letters, upper case) or ''.
pub fn clean_currency(x: Option<&J>) -> String {
    let c = js::trim(&sval(x)).to_uppercase();
    if c.chars().count() == 3 && c.chars().all(|ch| ch.is_ascii_uppercase()) { c } else { String::new() }
}

/// `nOr(v, d)`: the number in `v` (a string is trimmed), `d` for nothing or '', NaN for the rest.
fn n_or(v: Option<&J>, d: f64) -> f64 {
    match v {
        None | Some(J::Null) => d,
        Some(J::String(s)) if s.is_empty() => d,
        other => {
            let n = js::str_num(js::trim(&sval(other)));
            if n.is_finite() { n } else { f64::NAN }
        }
    }
}
/// The `t(v, max)` / `clip(v, max)` text cleaner: control and bidi characters to spaces, runs of white space to one.
fn t_clip(v: Option<&J>, max: usize) -> String {
    let s = sval(v);
    let t: String = s
        .chars()
        .map(|c| {
            let u = c as u32;
            if u <= 8
                || u == 0x0b
                || u == 0x0c
                || (0x0e..=0x1f).contains(&u)
                || (0x7f..=0x9f).contains(&u)
                || (0x202a..=0x202e).contains(&u)
                || (0x2066..=0x2069).contains(&u)
            {
                ' '
            } else {
                c
            }
        })
        .collect();
    js::slice16(js::trim(&t.split(cc_cad::js::is_ws).filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" ")), max)
}
fn id_ok(id: &str) -> bool {
    let mut it = id.chars();
    let first_ok = it.next().is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit());
    first_ok && id.len() <= 64 && id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_' | '-'))
}
fn slug(s: &str) -> String {
    let t: String = js::slice16(&norm(s).replace(' ', "-"), 60);
    if t.is_empty() { "item".to_string() } else { t }
}

// ------------------------------------------------------------------------------------------------ the price table
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PriceRow {
    pub id: String,
    pub match_: Vec<String>,
    pub classes: Vec<String>,
    pub unit: String,
    pub density: Option<f64>,
    pub mat: f64,
    pub lab: f64,
    pub waste: f64,
    pub source: String,
    pub note: String,
    /// '' = none
    pub name: String,
    /// '' = none
    pub chapter: String,
}
impl PriceRow {
    pub fn to_json(&self) -> J {
        let mut m = Map::new();
        m.insert("id".into(), J::from(self.id.clone()));
        m.insert("match".into(), J::from(self.match_.clone()));
        m.insert("classes".into(), J::from(self.classes.clone()));
        m.insert("unit".into(), J::from(self.unit.clone()));
        m.insert("density".into(), self.density.map_or(J::Null, jnum));
        m.insert("mat".into(), jnum(self.mat));
        m.insert("lab".into(), jnum(self.lab));
        m.insert("waste".into(), jnum(self.waste));
        m.insert("source".into(), J::from(self.source.clone()));
        m.insert("note".into(), J::from(self.note.clone()));
        if !self.name.is_empty() {
            m.insert("name".into(), J::from(self.name.clone()));
        }
        if !self.chapter.is_empty() {
            m.insert("chapter".into(), J::from(self.chapter.clone()));
        }
        J::Object(m)
    }
}

fn str_list(v: Option<&J>, trim_upper: bool, keep: fn(&str) -> String) -> Vec<String> {
    let _ = trim_upper;
    match v {
        Some(J::Array(a)) => a.iter().map(|x| keep(&if trim_upper { jsv::sstr(Some(x)) } else { sval(Some(x)) })).collect(),
        other => sval(other).split('|').map(keep).collect(),
    }
}

/// `cleanPriceRow(raw)`: the clean row (None when any check fails) and the error codes, in the JavaScript's order.
pub fn clean_price_row(raw: &J) -> (Option<PriceRow>, Vec<String>) {
    if !raw.is_object() && !raw.is_array() {
        return (None, vec!["row".into()]);
    }
    let mut errors: Vec<String> = Vec::new();
    let id = js::lower(js::trim(&sval(jsv::get(raw, "id"))));
    if !id_ok(&id) {
        errors.push("bad-id".into());
    }
    let match_: Vec<String> =
        str_list(jsv::get(raw, "match"), false, |k| js::slice16(&norm(k), 60)).into_iter().filter(|s| !s.is_empty()).collect();
    if match_.is_empty() || match_.len() > LIMIT_KEYWORDS {
        errors.push("match".into());
    }
    let classes: Vec<String> =
        str_list(jsv::get(raw, "classes"), true, |c| js::trim(c).to_uppercase()).into_iter().filter(|s| !s.is_empty()).collect();
    let class_ok =
        |c: &str| c.starts_with("IFC") && (6..=63).contains(&c.len()) && c.chars().all(|x| x.is_ascii_uppercase() || x.is_ascii_digit());
    if classes.iter().any(|c| !class_ok(c)) {
        errors.push("classes".into());
    }
    let unit = js::lower(js::trim(&sval(jsv::get(raw, "unit"))));
    if units(&unit).is_none() {
        errors.push("unit".into());
    }
    let (mat, lab, waste, density) = (
        n_or(jsv::get(raw, "mat"), 0.0),
        n_or(jsv::get(raw, "lab"), 0.0),
        n_or(jsv::get(raw, "waste"), 0.0),
        n_or(jsv::get(raw, "density"), f64::NAN),
    );
    if !(mat >= 0.0 && mat <= 1e9) {
        errors.push("mat".into());
    }
    if !(lab >= 0.0 && lab <= 1e9) {
        errors.push("lab".into());
    }
    if !(waste >= 0.0 && waste <= 5.0) {
        errors.push("waste".into());
    }
    if unit == "kg" && !(density > 0.0 && density <= 30000.0) {
        errors.push("density".into());
    }
    if !(mat > 0.0 || lab > 0.0) {
        errors.push("noprice".into());
    }
    if !errors.is_empty() {
        return (None, errors);
    }
    let source = t_clip(jsv::get(raw, "source"), 200);
    let row = PriceRow {
        id,
        match_,
        classes,
        unit,
        density: if density.is_finite() && density > 0.0 { Some(density) } else { None },
        mat,
        lab,
        waste,
        source: if source.is_empty() { "yours".into() } else { source },
        note: t_clip(jsv::get(raw, "note"), 300),
        name: t_clip(jsv::get(raw, "name"), 200),
        chapter: t_clip(jsv::get(raw, "chapter"), 120),
    };
    (Some(row), errors)
}

/// `priceJson(rows, currency)`: the table as JSON text (two-space indent); every row is cleaned again.
pub fn price_json(rows: &[J], currency: &str) -> String {
    let mut m = Map::new();
    m.insert("format".into(), J::from(FORMAT));
    m.insert("version".into(), J::from(1));
    let c = clean_currency(Some(&J::from(currency)));
    if !c.is_empty() {
        m.insert("currency".into(), J::from(c));
    }
    m.insert("rows".into(), J::Array(rows.iter().filter_map(|r| clean_price_row(r).0).map(|r| r.to_json()).collect()));
    serde_json::to_string_pretty(&J::Object(m)).unwrap_or_default()
}

#[derive(Debug, Clone, PartialEq)]
pub struct IndexErr {
    pub index: i64,
    pub code: String,
}
#[derive(Debug, Clone, PartialEq)]
pub struct LineErr {
    pub line: usize,
    pub code: String,
}
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PriceRead {
    pub rows: Vec<PriceRow>,
    pub errors: Vec<IndexErr>,
    /// None where the JavaScript gives no `currency` key (a refused file)
    pub currency: Option<String>,
}

/// `readPriceJson(src)`: the saved table or a bare array of rows; a bad row or a duplicate is an indexed error.
pub fn read_price_json(src: &str) -> PriceRead {
    let refuse = |code: &str| PriceRead { rows: vec![], errors: vec![IndexErr { index: -1, code: code.into() }], currency: None };
    if js::len16(src) > LIMIT_TEXT {
        return refuse("big");
    }
    let Some(j) = jsv::parse(src.strip_prefix('\u{feff}').unwrap_or(src)) else { return refuse("json") };
    let list: Option<&Vec<J>> = match &j {
        J::Array(a) => Some(a),
        J::Object(_)
            if jsv::get(&j, "format").and_then(J::as_str) == Some(FORMAT) && jsv::get(&j, "version").and_then(J::as_f64) == Some(1.0) =>
        {
            jsv::get(&j, "rows").and_then(J::as_array)
        }
        _ => None,
    };
    let Some(list) = list else { return refuse("format") };
    let (mut rows, mut errors, mut seen) = (Vec::new(), Vec::new(), HashSet::new());
    for (index, raw) in list.iter().take(LIMIT_ROWS).enumerate() {
        let (row, errs) = clean_price_row(raw);
        let Some(row) = row else {
            errors.push(IndexErr { index: index as i64, code: errs.first().cloned().unwrap_or_default() });
            continue;
        };
        if !seen.insert(row.id.clone()) {
            errors.push(IndexErr { index: index as i64, code: "duplicate".into() });
            continue;
        }
        rows.push(row);
    }
    let currency = if j.is_array() { String::new() } else { clean_currency(jsv::get(&j, "currency")) };
    PriceRead { rows, errors, currency: Some(currency) }
}

/// `priceCsv(rows)`: the table as CSV (formula cells guarded).
pub fn price_csv(rows: &[PriceRow]) -> String {
    let mut lines = vec![PRICE_HEADER.join(",")];
    for r in rows {
        lines.push(
            [
                cell(&r.id),
                cell(&r.match_.join("|")),
                cell(&r.classes.join("|")),
                r.unit.clone(),
                r.density.filter(|d| d.is_finite()).map_or(String::new(), js::num_str),
                js::num_str(r.mat),
                js::num_str(r.lab),
                js::num_str(r.waste),
                cell(&r.source),
                cell(&r.note),
                cell(&r.name),
                cell(&r.chapter),
            ]
            .join(","),
        );
    }
    lines.join("\r\n") + "\r\n"
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct PriceCsvRead {
    pub rows: Vec<PriceRow>,
    pub errors: Vec<LineErr>,
}
/// `readPriceCsv(src)`: header needs id, match, unit; guarded cells unguarded; a bad row carries its line.
pub fn read_price_csv(src: &str) -> PriceCsvRead {
    let one = |code: &str, line: usize| PriceCsvRead { rows: vec![], errors: vec![LineErr { line, code: code.into() }] };
    if js::len16(src) > LIMIT_TEXT {
        return one("big", 0);
    }
    let all = parse_csv(src);
    let Some(first) = all.first() else { return one("empty", 0) };
    let head: Vec<String> = first.cells.iter().map(|h| js::lower(js::trim(h))).collect();
    let col = |n: &str| head.iter().position(|h| h == n);
    if ["id", "match", "unit"].iter().any(|n| col(n).is_none()) {
        return one("header", first.line);
    }
    let (mut rows, mut errors, mut seen) = (Vec::new(), Vec::new(), HashSet::new());
    for r in all.iter().skip(1).take(LIMIT_ROWS) {
        let g = |n: &str| -> J { J::from(col(n).and_then(|i| r.cells.get(i)).map(|s| unguard(s)).unwrap_or_default()) };
        let mut raw = Map::new();
        for k in ["id", "match", "classes", "unit", "density", "mat", "lab", "waste", "source", "note", "name", "chapter"] {
            raw.insert(k.into(), g(k));
        }
        let (row, errs) = clean_price_row(&J::Object(raw));
        let Some(row) = row else {
            errors.push(LineErr { line: r.line, code: errs.first().cloned().unwrap_or_default() });
            continue;
        };
        if !seen.insert(row.id.clone()) {
            errors.push(LineErr { line: r.line, code: "duplicate".into() });
            continue;
        }
        rows.push(row);
    }
    PriceCsvRead { rows, errors }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct TakeoffRead {
    pub rows: Vec<PriceRow>,
    /// (name, code)
    pub skipped: Vec<(String, String)>,
}
/// `fromTakeoff(json)`: TakeoffCraft's own rates as price rows (a project object, its `items`, or JSON text of either).
pub fn from_takeoff(json: &J) -> TakeoffRead {
    let parsed;
    let src: Option<&J> = match json {
        J::String(s) => {
            parsed = jsv::parse(s);
            parsed.as_ref()
        }
        other => Some(other),
    };
    let items: Option<&J> = src.filter(|s| s.is_object() || s.is_array()).map(|s| match jsv::get(s, "items") {
        Some(i) if jsv::truthy(Some(i)) && (i.is_object() || i.is_array()) => i,
        _ => s,
    });
    let Some(items) = items.filter(|i| i.is_object()) else {
        return TakeoffRead { rows: vec![], skipped: vec![(String::new(), "format".into())] };
    };
    let mut out = TakeoffRead::default();
    let mut seen: HashSet<String> = HashSet::new();
    let Some(map) = items.as_object() else { return out };
    for key in jsv::js_keys(map).into_iter().take(LIMIT_ROWS) {
        let it = map.get(key);
        let name = match jsv::get_o(it, "name") {
            None | Some(J::Null) => key.clone(),
            other => sval(other),
        };
        let unit = match jsv::get_o(it, "type").and_then(J::as_str) {
            Some("linear") => Some("lf"),
            Some("area") => Some("sf"),
            Some("count") | Some("fixed") => Some("item"),
            _ => None,
        };
        let mat = jsv::num(jsv::get_o(it, "mat")) / 10000.0;
        let lab = jsv::num(jsv::get_o(it, "lab")) / 10000.0;
        let w = jsv::num(jsv::get_o(it, "waste"));
        let waste = (if w.is_nan() { 0.0 } else { w }) / 10000.0;
        let Some(unit) = unit.filter(|_| mat > 0.0 || lab > 0.0) else {
            out.skipped.push((name, "norate".into()));
            continue;
        };
        let mut id = slug(&name);
        let mut n = 2;
        while seen.contains(&id) {
            id = format!("{}-{n}", slug(&name));
            n += 1;
        }
        let mut raw = Map::new();
        raw.insert("id".into(), J::from(id.clone()));
        raw.insert("match".into(), J::from(vec![name.clone()]));
        raw.insert("unit".into(), J::from(unit));
        raw.insert("mat".into(), jnum(if mat.is_nan() || mat == 0.0 { 0.0 } else { mat }));
        raw.insert("lab".into(), jnum(if lab.is_nan() || lab == 0.0 { 0.0 } else { lab }));
        raw.insert("waste".into(), jnum(waste));
        raw.insert("source".into(), J::from("TakeoffCraft rates"));
        match clean_price_row(&J::Object(raw)) {
            (Some(row), _) => {
                seen.insert(id);
                out.rows.push(row);
            }
            (None, errs) => out.skipped.push((name, errs.first().cloned().unwrap_or_default())),
        }
    }
    out
}

// ------------------------------------------------------------------------------------------------ pricing the model
/// An element as 5D reads it (carbon-calc.js `readElements`): its express id, parts and, when its size has one, the recipe.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CostItem {
    pub id: i64,
    pub guid: String,
    pub name: String,
    pub cls: String,
    pub storey: String,
    pub parts: Vec<Part>,
    pub recipe: Option<Recipe>,
}

/// The price row `matchRow` picks for a part (the longest matching keyword wins, classes must fit).
pub fn match_price_row<'a>(rows: &'a [PriceRow], material: &str, name: &str, cls: &str) -> Option<&'a PriceRow> {
    let tmp: Vec<cf::Row> = rows
        .iter()
        .map(|r| cf::Row { id: r.id.clone(), match_: r.match_.clone(), classes: r.classes.clone(), ..cf::Row::default() })
        .collect();
    let hit = cf::match_row(&tmp, material, name, cls)?;
    let i = tmp.iter().position(|r| std::ptr::eq(r, hit))?;
    rows.get(i)
}

fn qty_for(row: &PriceRow, part: &Part) -> (f64, &'static str) {
    let Some((kind, k)) = units(&row.unit) else { return (f64::NAN, "") };
    let fin = |o: Option<f64>| o.filter(|x| x.is_finite());
    let q = match kind {
        "mass" => match (fin(part.mass), fin(part.volume)) {
            (Some(m), _) => m,
            (None, Some(v)) => v * row.density.unwrap_or(0.0),
            _ => f64::NAN,
        },
        "count" => fin(part.count).unwrap_or(1.0),
        "volume" => part.volume.unwrap_or(f64::NAN),
        "area" => part.area.unwrap_or(f64::NAN),
        _ => part.length.unwrap_or(f64::NAN),
    };
    (if q.is_finite() { q / k } else { f64::NAN }, kind)
}

/// A priced line of `priceItems` / `priceFixed`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CostLine {
    pub id: i64,
    pub guid: String,
    pub name: String,
    pub cls: String,
    pub storey: String,
    pub price: String,
    pub qty: Option<f64>,
    pub waste: Option<f64>,
    pub bought: Option<f64>,
    pub chapter: Option<String>,
    pub unit: String,
    pub mat: f64,
    pub lab: f64,
    pub cost: f64,
    pub recipe: bool,
    pub n: Option<usize>,
    pub fixed: bool,
}
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Unpriced {
    pub id: i64,
    pub guid: String,
    pub name: String,
    pub cls: String,
    pub material: String,
    pub why: String,
    pub need: Option<String>,
    pub recipe: bool,
}
#[derive(Debug, Clone, Default)]
pub struct Priced {
    pub lines: Vec<CostLine>,
    pub by_id: OMap<i64, f64>,
    pub unpriced: Vec<Unpriced>,
    pub total: f64,
}

/// `priceItems(items, rows)`: the cost of every element, the parts that could not be priced, and the total.
pub fn price_items(items: &[CostItem], rows: &[PriceRow]) -> Priced {
    let mut lines = Vec::new();
    let mut unpriced = Vec::new();
    let mut by_id: OMap<i64, f64> = OMap::new();
    let add = |by_id: &mut OMap<i64, f64>, id: i64, c: f64| {
        let cur = by_id.get(&id).copied().unwrap_or(0.0);
        by_id.set(id, cur + c);
    };
    for it in items {
        if let Some(rec) = &it.recipe {
            let (priced, misses) = fr::price_element(&it.parts, rec, rows);
            for x in priced {
                let cost = money(x.mat + x.lab);
                lines.push(CostLine {
                    id: it.id,
                    guid: it.guid.clone(),
                    name: it.name.clone(),
                    cls: it.cls.clone(),
                    storey: it.storey.clone(),
                    price: x.row.id.clone(),
                    qty: Some(x.qty),
                    waste: Some(x.row.waste),
                    bought: Some(x.qty * (1.0 + x.row.waste)),
                    chapter: Some(x.row.chapter.clone()),
                    unit: x.row.unit.clone(),
                    mat: money(x.mat),
                    lab: money(x.lab),
                    cost,
                    recipe: true,
                    n: Some(x.n),
                    fixed: false,
                });
                add(&mut by_id, it.id, x.mat + x.lab);
            }
            for m in misses {
                unpriced.push(Unpriced {
                    id: it.id,
                    guid: it.guid.clone(),
                    name: it.name.clone(),
                    cls: it.cls.clone(),
                    material: m.label,
                    why: m.why.into(),
                    need: m.need.map(str::to_string),
                    recipe: true,
                });
            }
            continue;
        }
        for part in &it.parts {
            let Some(row) = match_price_row(rows, &part.material, &it.name, &it.cls) else {
                unpriced.push(Unpriced {
                    id: it.id,
                    guid: it.guid.clone(),
                    name: it.name.clone(),
                    cls: it.cls.clone(),
                    material: part.material.clone(),
                    why: "noprice".into(),
                    ..Unpriced::default()
                });
                continue;
            };
            let (qty, kind) = qty_for(row, part);
            if !(qty >= 0.0) {
                unpriced.push(Unpriced {
                    id: it.id,
                    guid: it.guid.clone(),
                    name: it.name.clone(),
                    cls: it.cls.clone(),
                    material: part.material.clone(),
                    why: "noqty".into(),
                    need: Some(kind.into()),
                    recipe: false,
                });
                continue;
            }
            let (mat_c, lab_c) = (cents(qty * (1.0 + row.waste) * row.mat), cents(qty * row.lab));
            lines.push(CostLine {
                id: it.id,
                guid: it.guid.clone(),
                name: it.name.clone(),
                cls: it.cls.clone(),
                storey: it.storey.clone(),
                price: row.id.clone(),
                qty: Some(qty),
                waste: Some(row.waste),
                bought: Some(qty * (1.0 + row.waste)),
                chapter: Some(row.chapter.clone()),
                unit: row.unit.clone(),
                mat: money(mat_c),
                lab: money(lab_c),
                cost: money(mat_c + lab_c),
                ..CostLine::default()
            });
            add(&mut by_id, it.id, mat_c + lab_c);
        }
    }
    let mut total = 0.0;
    let ks: Vec<i64> = by_id.keys.clone();
    for k in ks {
        let c = by_id.get(&k).copied().unwrap_or(0.0);
        by_id.set(k, c / 100.0);
        total += c;
    }
    Priced { lines, by_id, unpriced, total: money(total) }
}

// ------------------------------------------------------------------------------------------------ the estimate by chapter (MW.440)
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Chapter {
    pub code: String,
    pub title: String,
    pub levels: Vec<String>,
}
/// `chapterParts(text)`: '03.20 Masonry' to its code, title and levels ('03', '03.20').
pub fn chapter_parts(text: &str) -> Chapter {
    let t = text.split(cc_cad::js::is_ws).filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" ");
    if t.is_empty() {
        return Chapter::default();
    }
    let title_only = || Chapter { code: String::new(), title: t.clone(), levels: vec![] };
    let rx = regex::Regex::new(r"^([0-9A-Za-z]{1,12}(?:[.\-][0-9A-Za-z]{1,12}){0,2})(?:\s+(.*))?$");
    let Some(caps) = rx.ok().and_then(|r| r.captures(&t)) else { return title_only() };
    let code = caps.get(1).map_or("", |m| m.as_str()).to_string();
    let title = caps.get(2).map(|m| m.as_str().to_string());
    if title.as_deref().is_none_or(str::is_empty) && !code.chars().any(|c| c.is_ascii_digit()) {
        return title_only();
    }
    let mut levels = Vec::new();
    let mut acc = String::new();
    let mut part = String::new();
    let mut sep = None::<char>;
    for c in code.chars().chain(std::iter::once('\0')) {
        if c == '.' || c == '-' || c == '\0' {
            if let Some(s) = sep {
                acc.push(s);
            }
            acc.push_str(&part);
            levels.push(acc.clone());
            part.clear();
            sep = Some(c);
        } else {
            part.push(c);
        }
    }
    Chapter { code, title: title.unwrap_or_default(), levels }
}
fn natural(a: &str, b: &str) -> std::cmp::Ordering {
    js::locale_cmp(a, b)
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct EstItem {
    pub recipe: bool,
    pub id: String,
    pub name: String,
    pub unit: String,
    pub qty: f64,
    pub bought: f64,
    pub waste: f64,
    pub unit_price: Option<f64>,
    pub cents: f64,
    pub cost: f64,
    pub chapter: String,
    pub time: bool,
}
#[derive(Debug, Clone, Default, PartialEq)]
pub struct EstNode {
    pub key: String,
    pub code: String,
    pub title: String,
    pub level: usize,
    pub items: Vec<EstItem>,
    pub children: Vec<EstNode>,
    pub cents: f64,
    pub cost: f64,
    pub share: f64,
}
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Estimate {
    pub tree: Vec<EstNode>,
    pub none: EstNode,
    pub cents: f64,
    pub total: f64,
    pub flat: Vec<EstItem>,
}

/// A time line as the estimate reads it from the result.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TimeCost {
    pub line: TimeLine,
    pub start: Option<i64>,
    pub finish: Option<i64>,
    pub duration: f64,
    pub cents: f64,
    pub cost: f64,
    pub missing: Vec<String>,
    pub problem: String,
    pub days: Vec<(i64, f64)>,
}

/// What the estimate reads of a result (`calcCost5d`'s).
pub struct EstSource<'a> {
    pub lines: &'a [CostLine],
    pub time_lines: &'a [TimeCost],
}

struct Arena {
    nodes: Vec<EstNode>,
    kids: Vec<Vec<usize>>,
}
impl Arena {
    fn build(&self, i: usize) -> EstNode {
        let mut n = self.nodes.get(i).cloned().unwrap_or_default();
        n.children = self.kids.get(i).map(|k| k.iter().map(|c| self.build(*c)).collect()).unwrap_or_default();
        n
    }
}
fn fin_list(list: &mut Vec<EstNode>, total: f64, by_code: bool) {
    list.sort_by(|a, b| {
        if by_code {
            natural(&a.code, &b.code)
        } else {
            natural(if a.code.is_empty() { &a.title } else { &a.code }, if b.code.is_empty() { &b.title } else { &b.code })
        }
    });
    for n in list.iter_mut() {
        n.cost = money(n.cents);
        n.share = if total != 0.0 { n.cents / total } else { 0.0 };
        for p in n.items.iter_mut() {
            if !p.time {
                p.cost = money(p.cents);
            }
        }
        n.items.sort_by(|a, b| natural(&a.id, &b.id));
        fin_list(&mut n.children, total, by_code);
    }
}
fn est_row_item(l: &CostLine, rows: &HashMap<&str, &PriceRow>) -> EstItem {
    let row = rows.get(l.price.as_str());
    EstItem {
        recipe: l.recipe,
        id: l.price.clone(),
        name: row.map_or(l.price.clone(), |r| {
            if !r.name.is_empty() { r.name.clone() } else { r.match_.first().cloned().unwrap_or_else(|| l.price.clone()) }
        }),
        unit: if l.fixed { String::new() } else { l.unit.clone() },
        qty: 0.0,
        bought: 0.0,
        waste: l.waste.filter(|w| *w != 0.0 && !w.is_nan()).unwrap_or(0.0),
        unit_price: row.map(|r| r.mat),
        cents: 0.0,
        cost: 0.0,
        chapter: l.chapter.clone().filter(|c| !c.is_empty()).or_else(|| row.map(|r| r.chapter.clone())).unwrap_or_default(),
        time: false,
    }
}
fn time_item(t: &TimeCost) -> EstItem {
    EstItem { id: t.line.id.clone(), name: t.line.name.clone(), cents: t.cents, cost: t.cost, time: true, ..EstItem::default() }
}

/// `estimate(res, rows)`: the priced lines grouped by price, and the prices by chapter, as a tree of whole cents.
pub fn estimate(res: &EstSource, rows: &[PriceRow]) -> Estimate {
    let by_row: HashMap<&str, &PriceRow> = rows.iter().map(|r| (r.id.as_str(), r)).collect();
    let mut per: OMap<String, EstItem> = OMap::new();
    for l in res.lines {
        let key = if l.recipe { format!("recipe\u{0}{}", l.price) } else { l.price.clone() };
        if let Some(p) = per.entry(key, || est_row_item(l, &by_row)) {
            if let Some(q) = l.qty.filter(|q| q.is_finite()) {
                p.qty += q;
                p.bought += l.bought.filter(|b| b.is_finite()).unwrap_or(q);
            }
            p.cents += cents(l.cost);
        }
    }
    let mut items: Vec<EstItem> = per
        .vals
        .into_iter()
        .map(|mut p| {
            p.cost = money(p.cents);
            p
        })
        .collect();
    for t in res.time_lines {
        if t.cents != 0.0 {
            items.push(time_item(t));
        }
    }
    let mut ar = Arena { nodes: vec![], kids: vec![] };
    let mut top: Vec<usize> = vec![];
    let mut index: HashMap<String, usize> = HashMap::new();
    let mut none = EstNode::default();
    let mut titles: HashMap<String, String> = HashMap::new();
    for it in &items {
        let c = chapter_parts(&it.chapter);
        if !c.code.is_empty() && !c.title.is_empty() {
            titles.insert(c.code, c.title);
        }
    }
    for it in &items {
        let c = chapter_parts(&it.chapter);
        if c.code.is_empty() && c.title.is_empty() {
            none.items.push(it.clone());
            none.cents += it.cents;
            continue;
        }
        let path: Vec<String> = if c.code.is_empty() { vec![format!("~{}", c.title)] } else { c.levels.clone() };
        let mut list: Option<usize> = None;
        let mut last = 0usize;
        for (i, lv) in path.iter().enumerate() {
            let at = if let Some(&at) = index.get(lv) {
                at
            } else {
                let n = EstNode {
                    key: lv.clone(),
                    code: if c.code.is_empty() { String::new() } else { lv.clone() },
                    title: if c.code.is_empty() { c.title.clone() } else { titles.get(lv).cloned().unwrap_or_default() },
                    level: i + 1,
                    ..EstNode::default()
                };
                ar.nodes.push(n);
                ar.kids.push(vec![]);
                let at = ar.nodes.len() - 1;
                index.insert(lv.clone(), at);
                match list {
                    None => top.push(at),
                    Some(p) => ar.kids[p].push(at),
                }
                at
            };
            ar.nodes[at].cents += it.cents;
            list = Some(at);
            last = at;
        }
        ar.nodes[last].items.push(it.clone());
    }
    let mut tree: Vec<EstNode> = top.iter().map(|i| ar.build(*i)).collect();
    let total = tree.iter().fold(0.0, |s, n| s + n.cents) + none.cents;
    fin_list(&mut tree, total, false);
    none.cost = money(none.cents);
    none.share = if total != 0.0 { none.cents / total } else { 0.0 };
    Estimate { tree, none, cents: total, total: money(total), flat: items }
}

/// `codeParents(system, code)`: the parent codes of a classification code, top level first.
pub fn code_parents(system: &str, code: &str) -> Vec<String> {
    let c = js::trim(code);
    match system {
        "uniclass" => {
            let p: Vec<&str> = c.split('_').collect();
            (1..p.len()).map(|k| p[..k].join("_")).collect()
        }
        "omniclass" => {
            let Some(m) = regex::Regex::new(r"^(\d{2}-\d{2})((?: \d{2})*)$").ok().and_then(|r| r.captures(c)) else { return vec![] };
            let head = m.get(1).map_or("", |x| x.as_str()).to_string();
            let tail = m.get(2).map_or("", |x| x.as_str());
            let parts: Vec<&str> = if tail.is_empty() { vec![] } else { js::trim(tail).split(' ').collect() };
            let mut out = vec![head.clone()];
            for k in 1..parts.len() {
                out.push(format!("{head} {}", parts[..k].join(" ")));
            }
            if parts.is_empty() { vec![] } else { out }
        }
        "uniformat" => {
            let b = c.as_bytes();
            let upper = b.first().is_some_and(u8::is_ascii_uppercase);
            if upper && b.len() >= 5 && b[1..5].iter().all(u8::is_ascii_digit) {
                vec![c[..1].to_string(), c[..3].to_string()]
            } else if upper && b.len() == 3 && b[1..].iter().all(u8::is_ascii_digit) {
                vec![c[..1].to_string()]
            } else {
                vec![]
            }
        }
        _ => vec![],
    }
}

/// `estimateByCode(res, codes, { parentsOf, rows })`: the estimate summed by classification code; `codes` maps an
/// element id to its (code, title).
pub fn estimate_by_code(
    res: &EstSource,
    codes: &HashMap<i64, (String, String)>,
    parents_of: &dyn Fn(&str) -> Vec<String>,
    rows: &[PriceRow],
) -> Estimate {
    let by_row: HashMap<&str, &PriceRow> = rows.iter().map(|r| (r.id.as_str(), r)).collect();
    let mut ar = Arena { nodes: vec![], kids: vec![] };
    let mut top: Vec<usize> = vec![];
    let mut index: HashMap<String, usize> = HashMap::new();
    let mut titles: OMap<String, String> = OMap::new();
    let mut none = EstNode::default();
    let mut per: HashMap<String, (Option<usize>, usize)> = HashMap::new();
    let mut total = 0.0;
    // add(n, l): the node is an arena index, or None for `none`
    fn add(
        ar: &mut Arena,
        none: &mut EstNode,
        per: &mut HashMap<String, (Option<usize>, usize)>,
        by_row: &HashMap<&str, &PriceRow>,
        at: Option<usize>,
        node_key: &str,
        l: &CostLine,
    ) {
        let k = format!("{node_key}\u{0}{}{}", l.price, if l.recipe { "\u{0}recipe" } else { "" });
        let items: &mut Vec<EstItem> = match at {
            Some(i) => &mut ar.nodes[i].items,
            None => &mut none.items,
        };
        let pos = match per.get(&k) {
            Some(&(_, p)) => p,
            None => {
                items.push(est_row_item(l, by_row));
                per.insert(k.clone(), (at, items.len() - 1));
                items.len() - 1
            }
        };
        let p = &mut items[pos];
        if let Some(q) = l.qty.filter(|q| q.is_finite()) {
            p.qty += q;
            p.bought += l.bought.filter(|b| b.is_finite()).unwrap_or(q);
        }
        p.cents += cents(l.cost);
    }
    for l in res.lines {
        let e = codes.get(&l.id);
        let code = e.map(|e| e.0.clone()).unwrap_or_default();
        let c = cents(l.cost);
        total += c;
        if code.is_empty() {
            add(&mut ar, &mut none, &mut per, &by_row, None, "", l);
            none.cents += c;
            continue;
        }
        if let Some(e) = e.filter(|e| !e.1.is_empty())
            && !titles.has(&code)
        {
            titles.set(code.clone(), e.1.clone());
        }
        let mut path: Vec<String> = Vec::new();
        for x in parents_of(&code).into_iter().chain(std::iter::once(code.clone())) {
            if !x.is_empty() && !path.contains(&x) {
                path.push(x);
            }
        }
        let mut list: Option<usize> = None;
        let mut last = 0usize;
        for (i, lv) in path.iter().enumerate() {
            let at = if let Some(&at) = index.get(lv) {
                at
            } else {
                ar.nodes.push(EstNode { key: lv.clone(), code: lv.clone(), level: i + 1, ..EstNode::default() });
                ar.kids.push(vec![]);
                let at = ar.nodes.len() - 1;
                index.insert(lv.clone(), at);
                match list {
                    None => top.push(at),
                    Some(p) => ar.kids[p].push(at),
                }
                at
            };
            ar.nodes[at].cents += c;
            list = Some(at);
            last = at;
        }
        let key = ar.nodes[last].key.clone();
        add(&mut ar, &mut none, &mut per, &by_row, Some(last), &key, l);
    }
    for (code, title) in titles.iter() {
        if let Some(&n) = index.get(code) {
            ar.nodes[n].title = title.clone();
        }
    }
    for t in res.time_lines {
        if t.cents != 0.0 {
            none.items.push(time_item(t));
            none.cents += t.cents;
            total += t.cents;
        }
    }
    let mut tree: Vec<EstNode> = top.iter().map(|i| ar.build(*i)).collect();
    fin_list(&mut tree, total, true);
    for p in none.items.iter_mut() {
        if !p.time {
            p.cost = money(p.cents);
        }
    }
    none.items.sort_by(|a, b| u8::from(a.time).cmp(&u8::from(b.time)).then_with(|| natural(&a.id, &b.id)));
    none.cost = money(none.cents);
    none.share = if total != 0.0 { none.cents / total } else { 0.0 };
    Estimate { tree, none, cents: total, total: money(total), flat: vec![] }
}

/// `priceCodes(res, systems, codesOf, varies)`: per price id, the code its lines' elements share in each system
/// (`varies` when they differ, '' when none has one).
pub fn price_codes(lines: &[CostLine], maps: &[HashMap<i64, String>], varies: &str) -> OMap<String, Vec<String>> {
    let mut sets: OMap<String, Vec<BTreeSet<String>>> = OMap::new();
    for l in lines {
        if let Some(g) = sets.entry(l.price.clone(), || maps.iter().map(|_| BTreeSet::new()).collect()) {
            for (i, m) in maps.iter().enumerate() {
                if let Some(s) = g.get_mut(i) {
                    s.insert(m.get(&l.id).cloned().unwrap_or_default());
                }
            }
        }
    }
    let mut out = OMap::new();
    for (id, g) in sets.iter() {
        out.set(
            id.clone(),
            g.iter().map(|s| if s.len() == 1 { s.iter().next().cloned().unwrap_or_default() } else { varies.to_string() }).collect(),
        );
    }
    out
}

#[derive(Debug, Clone, PartialEq)]
pub enum Cell {
    S(String),
    N(f64),
}
#[derive(Debug, Clone, PartialEq)]
pub struct EstRow {
    pub kind: &'static str,
    pub level: Option<usize>,
    pub cells: Vec<Cell>,
}
/// The words `estimateRows` prints (the panel passes its own).
pub struct Words<'a> {
    pub head: Vec<String>,
    pub none: String,
    pub sub: String,
    pub total: String,
    pub extra_head: Vec<String>,
    pub extra: Option<&'a dyn Fn(&EstItem) -> Vec<Cell>>,
    pub by_recipe: String,
}
impl Default for Words<'_> {
    fn default() -> Self {
        Words {
            head: ["Chapter", "Article", "Text", "Unit", "Model quantity", "Waste %", "Bought quantity", "Unit price", "Cost", "Share %"]
                .iter()
                .map(|s| (*s).to_string())
                .collect(),
            none: "No chapter".into(),
            sub: "Subtotal".into(),
            total: "Total".into(),
            extra_head: vec![],
            extra: None,
            by_recipe: String::new(),
        }
    }
}
fn s(x: &str) -> Cell {
    Cell::S(x.to_string())
}
/// `estimateRows(est, L)`: the estimate as rows of cells in print order.
pub fn estimate_rows(est: &Estimate, w: &Words) -> Vec<EstRow> {
    let pc = |c: f64| if est.cents != 0.0 { js::round(c / est.cents * 10000.0) / 100.0 } else { 0.0 };
    let mut out = vec![EstRow { kind: "head", level: None, cells: w.head.iter().map(|h| s(h)).collect() }];
    let line_row = |it: &EstItem| EstRow {
        kind: "line",
        level: None,
        cells: vec![
            s(&it.chapter),
            s(&it.id),
            Cell::S(if it.recipe && !w.by_recipe.is_empty() { format!("{} ({})", it.name, w.by_recipe) } else { it.name.clone() }),
            s(&it.unit),
            if it.time { s("") } else { Cell::N(it.qty) },
            if it.time { s("") } else { Cell::N(js::round(it.waste * 10000.0) / 100.0) },
            if it.time { s("") } else { Cell::N(it.bought) },
            it.unit_price.map_or(s(""), Cell::N),
            Cell::N(it.cost),
            Cell::N(pc(it.cents)),
        ],
    };
    fn walk(n: &EstNode, out: &mut Vec<EstRow>, line_row: &dyn Fn(&EstItem) -> EstRow, w: &Words, pc: &dyn Fn(f64) -> f64) {
        let label = [n.code.as_str(), n.title.as_str()].iter().filter(|x| !x.is_empty()).copied().collect::<Vec<_>>().join(" ");
        let blank = |c: Cell| {
            let mut v = vec![c];
            v.extend((0..9).map(|_| s("")));
            v
        };
        out.push(EstRow { kind: "chapter", level: Some(n.level), cells: blank(s(&label)) });
        for it in &n.items {
            out.push(line_row(it));
        }
        for c in &n.children {
            walk(c, out, line_row, w, pc);
        }
        out.push(EstRow {
            kind: "subtotal",
            level: Some(n.level),
            cells: vec![s(&label), s(""), s(&w.sub), s(""), s(""), s(""), s(""), s(""), Cell::N(n.cost), Cell::N(pc(n.cents))],
        });
    }
    for n in &est.tree {
        walk(n, &mut out, &line_row, w, &pc);
    }
    if !est.none.items.is_empty() {
        let mut v = vec![s(&w.none)];
        v.extend((0..9).map(|_| s("")));
        out.push(EstRow { kind: "chapter", level: Some(1), cells: v });
        for it in &est.none.items {
            out.push(line_row(it));
        }
        out.push(EstRow {
            kind: "subtotal",
            level: Some(1),
            cells: vec![
                s(&w.none),
                s(""),
                s(&w.sub),
                s(""),
                s(""),
                s(""),
                s(""),
                s(""),
                Cell::N(est.none.cost),
                Cell::N(pc(est.none.cents)),
            ],
        });
    }
    out.push(EstRow {
        kind: "total",
        level: None,
        cells: vec![
            s(""),
            s(""),
            s(&w.total),
            s(""),
            s(""),
            s(""),
            s(""),
            s(""),
            Cell::N(est.total),
            Cell::N(if est.cents != 0.0 { 100.0 } else { 0.0 }),
        ],
    });
    if let Some(extra) = w.extra.filter(|_| !w.extra_head.is_empty()) {
        let blank: Vec<Cell> = w.extra_head.iter().map(|_| s("")).collect();
        for r in out.iter_mut() {
            let add: Vec<Cell> = match r.kind {
                "head" => w.extra_head.iter().map(|h| s(h)).collect(),
                _ => blank.clone(),
            };
            r.cells.extend(add);
        }
        // line rows get the callback's cells (the item is the one printed on that row)
        let mut items: Vec<&EstItem> = Vec::new();
        fn collect<'a>(n: &'a EstNode, v: &mut Vec<&'a EstItem>) {
            v.extend(n.items.iter());
            for c in &n.children {
                collect(c, v);
            }
        }
        for n in &est.tree {
            collect(n, &mut items);
        }
        items.extend(est.none.items.iter());
        let mut it = items.into_iter();
        let nb = blank.len();
        for r in out.iter_mut() {
            if r.kind == "line"
                && let Some(item) = it.next()
            {
                if !item.time {
                    let cells = extra(item);
                    let at = r.cells.len() - nb;
                    r.cells.truncate(at);
                    r.cells.extend(cells);
                }
            }
        }
    }
    out
}
/// `estimateCsv(est, L)`.
pub fn estimate_csv(est: &Estimate, w: &Words) -> String {
    estimate_rows(est, w)
        .iter()
        .map(|r| {
            r.cells
                .iter()
                .map(|c| match c {
                    Cell::N(n) => js::num_str(*n),
                    Cell::S(t) => cell(t),
                })
                .collect::<Vec<_>>()
                .join(",")
        })
        .collect::<Vec<_>>()
        .join("\r\n")
        + "\r\n"
}

// ------------------------------------------------------------------------------------------------ lines priced by time (MW.258)
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TimeLine {
    pub id: String,
    pub name: String,
    pub rate: f64,
    pub per: String,
    pub source: String,
    pub note: String,
    pub tasks: Option<Vec<String>>,
    pub stage: Option<String>,
    pub package: Option<String>,
}
impl TimeLine {
    pub fn to_json(&self) -> J {
        let mut m = Map::new();
        m.insert("id".into(), J::from(self.id.clone()));
        m.insert("kind".into(), J::from("time"));
        m.insert("name".into(), J::from(self.name.clone()));
        m.insert("rate".into(), jnum(self.rate));
        m.insert("per".into(), J::from(self.per.clone()));
        m.insert("source".into(), J::from(self.source.clone()));
        m.insert("note".into(), J::from(self.note.clone()));
        if let Some(t) = &self.tasks {
            m.insert("tasks".into(), J::from(t.clone()));
        }
        if let Some(t) = &self.stage {
            m.insert("stage".into(), J::from(t.clone()));
        }
        if let Some(t) = &self.package {
            m.insert("package".into(), J::from(t.clone()));
        }
        J::Object(m)
    }
}

/// `cleanTimeLine(raw)`.
pub fn clean_time_line(raw: &J) -> (Option<TimeLine>, Vec<String>) {
    if !raw.is_object() && !raw.is_array() {
        return (None, vec!["row".into()]);
    }
    let mut errors = Vec::new();
    let name = t_clip(jsv::get(raw, "name"), 200);
    let mut id = js::lower(js::trim(&sval(jsv::get(raw, "id"))));
    if id.is_empty() {
        id = slug(&name);
    }
    if !id_ok(&id) {
        errors.push("bad-id".into());
    }
    if name.is_empty() {
        errors.push("name".into());
    }
    let rate = n_or(jsv::get(raw, "rate"), f64::NAN);
    if !(rate > 0.0 && rate <= 1e9) {
        errors.push("rate".into());
    }
    let per = js::lower(js::trim(&sval(jsv::get(raw, "per"))));
    if !TIME_UNITS.contains(&per.as_str()) {
        errors.push("per".into());
    }
    if !errors.is_empty() {
        return (None, errors);
    }
    let mut row = TimeLine {
        id,
        name,
        rate,
        per,
        source: t_clip(jsv::get(raw, "source"), 200),
        note: t_clip(jsv::get(raw, "note"), 300),
        ..TimeLine::default()
    };
    if row.source.is_empty() {
        row.source = "yours".into();
    }
    let mut tasks: Vec<String> = Vec::new();
    if let Some(a) = jsv::get(raw, "tasks").and_then(J::as_array) {
        for x in a {
            let c = t_clip(Some(x), 200);
            if !c.is_empty() && !tasks.contains(&c) {
                tasks.push(c);
            }
        }
    }
    tasks.truncate(TIME_LIMIT_TASKS);
    let (stage, pkg) = (t_clip(jsv::get(raw, "stage"), 200), t_clip(jsv::get(raw, "package"), 200));
    if !tasks.is_empty() {
        row.tasks = Some(tasks);
    } else {
        if !stage.is_empty() {
            row.stage = Some(stage);
        }
        if !pkg.is_empty() {
            row.package = Some(pkg);
        }
    }
    (Some(row), errors)
}
/// `cleanTimeLines(list)`: at most 500, ids unique, bad ones dropped.
pub fn clean_time_lines(list: &[J]) -> Vec<TimeLine> {
    let mut out: Vec<TimeLine> = Vec::new();
    for raw in list.iter().take(TIME_LIMIT_LINES) {
        if let (Some(r), _) = clean_time_line(raw)
            && !out.iter().any(|x| x.id == r.id)
        {
            out.push(r);
        }
    }
    out
}

pub struct Span {
    pub start: i64,
    pub finish: i64,
    pub missing: Vec<String>,
}
/// `timeSpan(line, tasks)`: earliest start to latest finish of the line's tasks; None when it names none that exist.
pub fn time_span(line: &TimeLine, tasks: &[Task]) -> Option<Span> {
    let names: Option<&Vec<String>> = line.tasks.as_ref().filter(|t| !t.is_empty());
    let hit: Vec<&Task> = tasks
        .iter()
        .filter(|t| match names {
            Some(n) => n.contains(&t.name),
            None => {
                line.stage.as_ref().is_none_or(|s| s.is_empty() || t.stage == *s)
                    && line.package.as_ref().is_none_or(|p| p.is_empty() || t.package == *p)
            }
        })
        .collect();
    let missing: Vec<String> =
        names.map(|n| n.iter().filter(|x| !hit.iter().any(|t| t.name == **x)).cloned().collect()).unwrap_or_default();
    if hit.is_empty() {
        return None;
    }
    Some(Span { start: hit.iter().map(|t| t.start).min()?, finish: hit.iter().map(|t| t.finish).max()?, missing })
}
/// `isWorkday(day)`: 0 = Monday.
pub fn is_workday(day: i64) -> bool {
    (day + 3).rem_euclid(7) < 5
}
/// `daysInMonth(day)`.
pub fn days_in_month(day: i64) -> i64 {
    let (y, m, _) = civil(day);
    month_len(y, m)
}
fn month_len(y: i64, m: i64) -> i64 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ => {
            if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 {
                29
            } else {
                28
            }
        }
    }
}
fn civil(day: i64) -> (i64, i64, i64) {
    let z = day + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}
/// `dayWeight(day, per)`.
pub fn day_weight(day: i64, per: &str) -> f64 {
    match per {
        "workday" => f64::from(u8::from(is_workday(day))),
        "month" => 1.0 / days_in_month(day) as f64,
        _ => 1.0,
    }
}
/// `duration(start, finish, per)`: days, Monday-to-Friday days, days / 7, or calendar months.
pub fn duration(start: i64, finish: i64, per: &str) -> f64 {
    if !(finish >= start) || (finish - start) as f64 >= TIME_LIMIT_DAYS {
        return 0.0;
    }
    match per {
        "day" => (finish - start + 1) as f64,
        "week" => (finish - start + 1) as f64 / 7.0,
        "workday" => (start..=finish).filter(|d| is_workday(*d)).count() as f64,
        _ => {
            let mut total = 0.0;
            let mut d = start;
            while d <= finish {
                let (y, m, dom) = civil(d);
                let n = month_len(y, m);
                let k = (finish - d + 1).min(n - dom + 1);
                total += k as f64 / n as f64;
                d += k;
            }
            total
        }
    }
}
/// `shareCents(total, w)`: whole cents over weights by the largest-remainder rule.
pub fn share_cents(total: f64, w: &[f64]) -> Vec<f64> {
    let big_w: f64 = w.iter().sum();
    if !(big_w > 0.0) {
        return w.iter().map(|_| 0.0).collect();
    }
    let raw: Vec<f64> = w.iter().map(|x| total * x / big_w).collect();
    let mut base: Vec<f64> = raw.iter().map(|x| x.floor()).collect();
    let mut left = total - base.iter().sum::<f64>();
    let mut order: Vec<(f64, usize)> = raw.iter().enumerate().map(|(i, x)| (if w[i] > 0.0 { x - x.floor() } else { -1.0 }, i)).collect();
    order.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal).then(a.1.cmp(&b.1)));
    for (_, i) in order {
        if left > 0.0 && w[i] > 0.0 {
            base[i] += 1.0;
            left -= 1.0;
        }
    }
    base
}
/// `priceTime(lines, tasks)`: each time line priced by the schedule as it stands.
pub fn price_time(lines: &[J], tasks: &[Task]) -> Vec<TimeCost> {
    clean_time_lines(lines)
        .into_iter()
        .map(|line| {
            let Some(sp) = time_span(&line, tasks) else {
                let missing = line.tasks.clone().unwrap_or_default();
                return TimeCost {
                    line,
                    start: None,
                    finish: None,
                    duration: 0.0,
                    cents: 0.0,
                    cost: 0.0,
                    missing,
                    problem: "notasks".into(),
                    days: vec![],
                };
            };
            let dur = duration(sp.start, sp.finish, &line.per);
            let c = js::round(line.rate * dur * 100.0).min(cents(LIMIT_COST));
            let n = if dur > 0.0 { sp.finish - sp.start + 1 } else { 0 };
            let weights: Vec<f64> = (0..n).map(|i| day_weight(sp.start + i, &line.per)).collect();
            let share = share_cents(c, &weights);
            let problem = if dur > 0.0 { if sp.missing.is_empty() { "" } else { "missing" } } else { "noduration" };
            TimeCost {
                start: Some(sp.start),
                finish: Some(sp.finish),
                duration: dur,
                cents: c,
                cost: money(c),
                missing: sp.missing,
                problem: problem.into(),
                days: share.iter().enumerate().map(|(i, x)| (sp.start + i as i64, *x)).collect(),
                line,
            }
        })
        .collect()
}

// ------------------------------------------------------------------------------------------------ fixed amounts and tasks
/// A fixed cost line of an IFC file (`{ id, name, amount, guids }`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Fixed {
    pub id: String,
    pub name: String,
    pub amount: f64,
    pub guids: Vec<String>,
}
#[derive(Debug, Clone, Default)]
pub struct FixedPriced {
    pub lines: Vec<CostLine>,
    pub by_id: OMap<i64, f64>,
    pub loose: f64,
    pub total: f64,
}
/// `priceFixed(items, fixed)`: fixed amounts shared evenly by each line's elements (whole cents).
pub fn price_fixed(items: &[CostItem], fixed: &[Fixed]) -> FixedPriced {
    let mut by_guid: HashMap<&str, &CostItem> = HashMap::new();
    for it in items {
        by_guid.insert(it.guid.as_str(), it);
    }
    let mut out = FixedPriced::default();
    let (mut loose, mut total) = (0.0, 0.0);
    for f in fixed {
        let c = cents(f.amount);
        let els: Vec<&CostItem> = f.guids.iter().filter_map(|g| by_guid.get(g.as_str()).copied()).collect();
        if !c.is_finite() || c < 0.0 {
            continue;
        }
        total += c;
        if els.is_empty() {
            loose += c;
            continue;
        }
        for (i, x) in share_cents(c, &els.iter().map(|_| 1.0).collect::<Vec<_>>()).into_iter().enumerate() {
            let it = els[i];
            out.lines.push(CostLine {
                id: it.id,
                guid: it.guid.clone(),
                name: it.name.clone(),
                cls: it.cls.clone(),
                storey: it.storey.clone(),
                price: f.id.clone(),
                cost: money(x),
                fixed: true,
                ..CostLine::default()
            });
            let cur = out.by_id.get(&it.id).copied().unwrap_or(0.0);
            out.by_id.set(it.id, cur + x);
        }
    }
    let ks: Vec<i64> = out.by_id.keys.clone();
    for k in ks {
        let c = out.by_id.get(&k).copied().unwrap_or(0.0);
        out.by_id.set(k, c / 100.0);
    }
    out.loose = money(loose);
    out.total = money(total);
    out
}

/// A task with its cost (`taskCosts`'s `tasks`; a time line carries its own days).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CTask {
    pub name: String,
    pub stage: String,
    pub package: String,
    pub start: i64,
    pub finish: i64,
    pub keys: Vec<i64>,
    pub cents: f64,
    pub cost: f64,
    pub days: Option<Vec<(i64, f64)>>,
}
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TaskCosts {
    pub tasks: Vec<CTask>,
    pub scheduled: f64,
    pub unscheduled: f64,
}
/// `taskCosts(matched, byKey)`: each matched task's cost; an element in n tasks counts 1/n in each.
pub fn task_costs(matched: &[Task], by_key: &OMap<i64, f64>) -> TaskCosts {
    let mut n: HashMap<i64, f64> = HashMap::new();
    for t in matched {
        for k in &t.keys {
            *n.entry(*k).or_insert(0.0) += 1.0;
        }
    }
    let mut tasks = Vec::new();
    let mut in_task: HashSet<i64> = HashSet::new();
    for t in matched {
        let mut c = 0.0;
        for k in &t.keys {
            let v = by_key.get(k).copied().unwrap_or(0.0);
            if v != 0.0 && !v.is_nan() {
                c += cents(v) / n.get(k).copied().unwrap_or(1.0);
                in_task.insert(*k);
            }
        }
        let rc = js::round(c);
        tasks.push(CTask {
            name: t.name.clone(),
            stage: t.stage.clone(),
            package: t.package.clone(),
            start: t.start,
            finish: t.finish,
            keys: t.keys.clone(),
            cents: rc,
            cost: money(rc),
            days: None,
        });
    }
    let mut un = 0.0;
    for (k, v) in by_key.iter() {
        if !in_task.contains(k) {
            un += cents(*v);
        }
    }
    TaskCosts { scheduled: money(tasks.iter().fold(0.0, |s, t| s + t.cents)), unscheduled: money(un), tasks }
}

// ------------------------------------------------------------------------------------------------ spreading over days
/// `weightsFor(D, profile)`.
pub fn weights_for(d: i64, profile: &str) -> Vec<f64> {
    if d <= 1 {
        return vec![1.0];
    }
    (0..d)
        .map(|i| match profile {
            "front" => (d - i) as f64,
            "back" => (i + 1) as f64,
            "bell" => (std::f64::consts::PI * (i as f64 + 0.5) / d as f64).sin(),
            _ => 1.0,
        })
        .collect()
}
/// `spread(task, profile)`: a task's cents over start..finish, whole cents by the largest-remainder rule.
pub fn spread(task: &CTask, profile: &str) -> Vec<(i64, f64)> {
    if let Some(d) = &task.days {
        return d.clone();
    }
    let d = task.finish - task.start + 1;
    if d > 5_000_000 {
        return vec![];
    }
    let p = if PROFILES.contains(&profile) { profile } else { "even" };
    let w = weights_for(d, p);
    let big_w: f64 = w.iter().sum();
    let raw: Vec<f64> = w.iter().map(|x| task.cents * x / big_w).collect();
    let mut base: Vec<f64> = raw.iter().map(|x| x.floor()).collect();
    let mut left = task.cents - base.iter().sum::<f64>();
    let mut order: Vec<(f64, usize)> = raw.iter().enumerate().map(|(i, x)| (x - x.floor(), i)).collect();
    order.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal).then(a.1.cmp(&b.1)));
    for (_, i) in order {
        if left > 0.0 {
            base[i] += 1.0;
            left -= 1.0;
        }
    }
    base.iter().enumerate().map(|(i, c)| (task.start + i as i64, *c)).collect()
}
/// `monday(day)`.
pub fn monday(day: i64) -> i64 {
    day - ((day + 3) % 7)
}
/// `monthOf(day)`: 'YYYY-MM'.
pub fn month_of(day: i64) -> String {
    day_text(day as f64).map(|t| js::slice16(&t, 7)).unwrap_or_default()
}
#[derive(Debug, Clone, PartialEq)]
pub struct Point {
    pub label: String,
    pub from: i64,
    pub to: i64,
    pub cost: f64,
    pub cum: f64,
}
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CashFlow {
    pub points: Vec<Point>,
    pub total: f64,
    pub first: Option<i64>,
    pub last: Option<i64>,
}
/// `cashFlow(tasks, { profile, per })`.
pub fn cash_flow(tasks: &[CTask], profile: &str, per: &str) -> CashFlow {
    let mut days: OMap<i64, f64> = OMap::new();
    for t in tasks {
        for (d, c) in spread(t, profile) {
            let cur = days.get(&d).copied().unwrap_or(0.0);
            days.set(d, cur + c);
        }
    }
    if days.is_empty() {
        return CashFlow::default();
    }
    let first = days.keys.iter().copied().min().unwrap_or(0);
    let last = days.keys.iter().copied().max().unwrap_or(0);
    if last - first > 5_000_000 {
        return CashFlow::default();
    }
    let key = |d: i64| -> String {
        match per {
            "week" => monday(d).to_string(),
            "month" => month_of(d),
            _ => d.to_string(),
        }
    };
    let mut groups: OMap<String, (i64, i64, f64)> = OMap::new();
    for d in first..=last {
        if let Some(g) = groups.entry(key(d), || (d, d, 0.0)) {
            g.1 = d;
            g.2 += days.get(&d).copied().unwrap_or(0.0);
        }
    }
    let mut cum = 0.0;
    let mut points = Vec::new();
    for (_, g) in groups.iter() {
        cum += g.2;
        let label =
            if per == "month" { month_of(g.0) } else { day_text(if per == "week" { monday(g.0) } else { g.0 } as f64).unwrap_or_default() };
        points.push(Point { label, from: g.0, to: g.1, cost: money(g.2), cum: money(cum) });
    }
    CashFlow { points, total: money(cum), first: Some(first), last: Some(last) }
}

#[derive(Debug, Clone, PartialEq)]
pub struct MonthRow {
    pub month: String,
    pub model: f64,
    pub time: f64,
    pub cost: f64,
    pub cum: f64,
}
/// `monthTable(taskList, timeList, profile)`.
pub fn month_table(task_list: &[CTask], time_list: &[CTask], profile: &str) -> Vec<MonthRow> {
    let model = cash_flow(task_list, profile, "month").points;
    let time = cash_flow(time_list, "even", "month").points;
    let all_tasks: Vec<CTask> = task_list.iter().chain(time_list.iter()).cloned().collect();
    let all = cash_flow(&all_tasks, profile, "month").points;
    let m: HashMap<&str, f64> = model.iter().map(|p| (p.label.as_str(), p.cost)).collect();
    let t: HashMap<&str, f64> = time.iter().map(|p| (p.label.as_str(), p.cost)).collect();
    all.iter()
        .map(|p| MonthRow {
            month: p.label.clone(),
            model: m.get(p.label.as_str()).copied().unwrap_or(0.0),
            time: t.get(p.label.as_str()).copied().unwrap_or(0.0),
            cost: p.cost,
            cum: p.cum,
        })
        .collect()
}
#[derive(Debug, Clone, PartialEq)]
pub struct GroupCost {
    pub key: String,
    pub kind: &'static str,
    pub name: String,
    pub stage: String,
    pub start: i64,
    pub finish: i64,
    pub cost: f64,
}
/// `inGroup(tasks, key)` over cost tasks.
fn in_group_c<'a>(tasks: &'a [CTask], key: &str) -> Vec<&'a CTask> {
    if key.is_empty() {
        return tasks.iter().collect();
    }
    if let Some(st) = key.strip_prefix("s:") {
        return tasks.iter().filter(|t| t.stage == st).collect();
    }
    if let Some(rest) = key.strip_prefix("p:") {
        let (st, pkg) = match rest.split_once('\u{0}') {
            Some((a, b)) => (a, b.split('\u{0}').next().unwrap_or("")),
            None => (rest, ""),
        };
        return tasks.iter().filter(|t| t.stage == st && t.package == pkg).collect();
    }
    Vec::new()
}
/// `byGroup(tasks)`: stages and work packages with their cost.
pub fn by_group(tasks: &[CTask]) -> Vec<GroupCost> {
    let t4: Vec<Task> = tasks
        .iter()
        .map(|t| Task {
            name: t.name.clone(),
            start: t.start,
            finish: t.finish,
            stage: t.stage.clone(),
            package: t.package.clone(),
            ..Task::default()
        })
        .collect();
    ifc_4d::groups_of(&t4)
        .into_iter()
        .map(|g| {
            let c: f64 = in_group_c(tasks, &g.key).iter().fold(0.0, |s, t| s + t.cents);
            GroupCost { key: g.key, kind: g.kind, name: g.name, stage: g.stage, start: g.start, finish: g.finish, cost: money(c) }
        })
        .collect()
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ValueAt {
    pub planned: f64,
    pub built: f64,
    pub running: f64,
    pub remaining: f64,
    pub earned: Option<f64>,
}
/// `valueAt(tasks, day, { profile, progress })`: planned, built, running and remaining on a day; earned value when
/// the person typed progress (`progress` maps a task name to 0..1).
pub fn value_at(tasks: &[CTask], day: i64, profile: &str, progress: Option<&J>) -> ValueAt {
    let (mut planned, mut built, mut running, mut remaining, mut earned) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for t in tasks {
        for (d, c) in spread(t, profile) {
            if d <= day {
                planned += c;
            }
        }
        if day > t.finish {
            built += t.cents;
        } else if day >= t.start {
            running += t.cents;
        } else {
            remaining += t.cents;
        }
        if let Some(p) = progress {
            let v = jsv::num(jsv::get(p, &t.name));
            let v = if v.is_nan() { 0.0 } else { v };
            earned += t.cents * v.clamp(0.0, 1.0);
        }
    }
    ValueAt {
        planned: money(planned),
        built: money(built),
        running: money(running),
        remaining: money(remaining),
        earned: progress.map(|_| money(js::round(earned))),
    }
}

/// What `calcCost5d` gives back.
#[derive(Debug, Clone, Default)]
pub struct Cost5d {
    pub lines: Vec<CostLine>,
    pub by_id: OMap<i64, f64>,
    pub unpriced: Vec<Unpriced>,
    pub total: f64,
    pub tasks: Vec<CTask>,
    pub scheduled: f64,
    pub unscheduled: f64,
    pub flow: CashFlow,
    pub groups: Vec<GroupCost>,
    pub profile: String,
    pub per: String,
    pub time_lines: Vec<TimeCost>,
    pub time_total: f64,
    pub months: Vec<MonthRow>,
    pub grand: f64,
}
/// `calcCost5d(items, rows, matched, { keyBase, profile, per, time, fixed })`: one object with all of the above.
pub fn calc_cost5d(
    items: &[CostItem],
    rows: &[PriceRow],
    matched: &[Task],
    key_base: i64,
    profile: &str,
    per: &str,
    time: &[J],
    fixed: &[Fixed],
) -> Cost5d {
    let mut priced = price_items(items, rows);
    let mut loose = 0.0;
    if rows.is_empty() && !fixed.is_empty() {
        let f = price_fixed(items, fixed);
        let unpriced = priced.unpriced.into_iter().filter(|u| !f.by_id.has(&u.id)).collect();
        priced = Priced { lines: f.lines, by_id: f.by_id, unpriced, total: f.total };
        loose = f.loose;
    }
    let mut by_key: OMap<i64, f64> = OMap::new();
    for (id, c) in priced.by_id.iter() {
        by_key.set(key_base + id, *c);
    }
    let mut tc = task_costs(matched, &by_key);
    tc.unscheduled = money(cents(tc.unscheduled) + cents(loose));
    let time_lines = price_time(time, matched);
    let time_tasks: Vec<CTask> = time_lines
        .iter()
        .filter(|l| !l.days.is_empty())
        .map(|l| CTask {
            name: l.line.name.clone(),
            start: l.start.unwrap_or(0),
            finish: l.finish.unwrap_or(0),
            cents: l.cents,
            cost: l.cost,
            days: Some(l.days.clone()),
            ..CTask::default()
        })
        .collect();
    let time_total = money(time_lines.iter().fold(0.0, |s, l| s + l.cents));
    let all: Vec<CTask> = tc.tasks.iter().chain(time_tasks.iter()).cloned().collect();
    let flow = cash_flow(&all, profile, per);
    let groups = by_group(&tc.tasks);
    let months = month_table(&tc.tasks, &time_tasks, profile);
    let grand = money(cents(tc.scheduled) + cents(tc.unscheduled) + cents(time_total));
    Cost5d {
        lines: priced.lines,
        by_id: priced.by_id,
        unpriced: priced.unpriced,
        total: priced.total,
        tasks: tc.tasks,
        scheduled: tc.scheduled,
        unscheduled: tc.unscheduled,
        flow,
        groups,
        profile: profile.to_string(),
        per: per.to_string(),
        time_lines,
        time_total,
        months,
        grand,
    }
}

/// `costTotal(w, ...)` once the elements are read: the plain figure for the status bar.
pub fn cost_total(
    items: &[CostItem],
    rows: &[PriceRow],
    time: &[J],
    fixed: &[Fixed],
    matched: &[Task],
    key_base: i64,
) -> (f64, f64, f64, usize, &'static str) {
    let r = calc_cost5d(items, rows, matched, key_base, "even", "week", time, fixed);
    (r.grand, r.scheduled, r.unscheduled, r.unpriced.len(), DEFAULT_CURRENCY)
}

fn cm(c: f64) -> String {
    js::to_fixed(c / 100.0, 2)
}
fn tf2(x: f64) -> String {
    js::to_fixed(x, 2)
}
fn dtx(d: i64) -> String {
    day_text(d as f64).unwrap_or_default()
}
/// The month table beside a version (`monthsVsVersion`).
#[derive(Debug, Clone, PartialEq)]
pub enum MonthsVs {
    Refused { from: String, to: String },
    Rows { rows: Vec<VsRow>, undated: Triple, total: Triple },
}
#[derive(Debug, Clone, PartialEq)]
pub struct VsRow {
    pub month: String,
    pub cost: f64,
    pub reference: f64,
    pub diff: f64,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Triple {
    pub cost: f64,
    pub reference: f64,
    pub diff: f64,
}

/// `costCsv(res, currency, vs)`: the result as CSV text (vs = `months_vs_version`'s answer when a reference version is set).
pub fn cost_csv(res: &Cost5d, currency: &str, vs: Option<&MonthsVs>) -> String {
    let cur = clean_currency(Some(&J::from(currency)));
    let mut lines =
        vec![format!("stage,package,task,start,finish,cost{}", if cur.is_empty() { String::new() } else { format!(" ({cur})") })];
    for t in &res.tasks {
        lines.push([cell(&t.stage), cell(&t.package), cell(&t.name), dtx(t.start), dtx(t.finish), tf2(t.cost)].join(","));
    }
    lines.push(["", "", "scheduled", "", "", &tf2(res.scheduled)].join(","));
    lines.push(["", "", "not in any task", "", "", &tf2(res.unscheduled)].join(","));
    if !res.time_lines.is_empty() {
        lines.push(String::new());
        lines.push("time line,rate,per,start,finish,duration,cost".into());
        for l in &res.time_lines {
            lines.push(
                [
                    cell(&l.line.name),
                    js::num_str(l.line.rate),
                    l.line.per.clone(),
                    l.start.map_or(String::new(), dtx),
                    l.finish.map_or(String::new(), dtx),
                    js::num_str(js::round(l.duration * 10000.0) / 10000.0),
                    tf2(l.cost),
                ]
                .join(","),
            );
        }
    }
    lines.push(String::new());
    lines.push("period,cost,cumulative".into());
    for p in &res.flow.points {
        lines.push([p.label.clone(), tf2(p.cost), tf2(p.cum)].join(","));
    }
    if !res.months.is_empty() {
        let ok = match vs {
            Some(MonthsVs::Rows { .. }) => vs,
            _ => None,
        };
        let by_m: HashMap<&str, &VsRow> = match ok {
            Some(MonthsVs::Rows { rows, .. }) => rows.iter().map(|r| (r.month.as_str(), r)).collect(),
            _ => HashMap::new(),
        };
        let ex = |reference: f64, diff: f64| if ok.is_some() { format!(",{},{}", cm(reference), cm(diff)) } else { String::new() };
        lines.push(String::new());
        lines.push(format!("month,cost,cumulative,model lines,time lines{}", if ok.is_some() { ",baseline,difference" } else { "" }));
        for m in &res.months {
            let (r, d) = by_m.get(m.month.as_str()).map_or((0.0, 0.0), |x| (x.reference, x.diff));
            lines.push([m.month.clone(), tf2(m.cost), tf2(m.cum), tf2(m.model), tf2(m.time)].join(",") + &ex(r, d));
        }
        if let Some(MonthsVs::Rows { rows, undated, total }) = ok {
            for r in rows {
                if !res.months.iter().any(|m| m.month == r.month) {
                    lines.push(
                        [r.month.clone(), "0.00".into(), String::new(), "0.00".into(), "0.00".into()].join(",") + &ex(r.reference, r.diff),
                    );
                }
            }
            if res.unscheduled != 0.0 {
                lines.push(
                    ["not in any task".into(), tf2(res.unscheduled), tf2(res.grand), tf2(res.unscheduled), "0.00".into()].join(",")
                        + &ex(undated.reference, undated.diff),
                );
            }
            lines.push(
                [
                    "total".into(),
                    tf2(res.grand),
                    tf2(res.grand),
                    tf2((cents(res.grand) - cents(res.time_total)) / 100.0),
                    tf2(res.time_total),
                ]
                .join(",")
                    + &ex(total.reference, total.diff),
            );
        } else {
            if res.unscheduled != 0.0 {
                lines.push(["not in any task".into(), tf2(res.unscheduled), tf2(res.grand), tf2(res.unscheduled), "0.00".into()].join(","));
            }
            lines.push(
                [
                    "total".into(),
                    tf2(res.grand),
                    tf2(res.grand),
                    tf2((cents(res.grand) - cents(res.time_total)) / 100.0),
                    tf2(res.time_total),
                ]
                .join(","),
            );
        }
    }
    lines.join("\r\n") + "\r\n"
}

// ------------------------------------------------------------------------------------------------ saved versions (MW.561)
#[derive(Debug, Clone, PartialEq)]
pub struct VTask {
    pub name: String,
    pub start: f64,
    pub finish: f64,
    pub cents: f64,
}
#[derive(Debug, Clone, PartialEq)]
pub struct VPoint {
    pub label: String,
    pub from: f64,
    pub to: f64,
    pub cost: f64,
    pub cum: f64,
}
#[derive(Debug, Clone, PartialEq)]
pub struct VMonth {
    pub month: String,
    pub model: f64,
    pub time: f64,
    pub cost: f64,
    pub cum: f64,
}
#[derive(Debug, Clone, PartialEq)]
pub struct VLine {
    pub key: String,
    pub name: String,
    pub qty: f64,
    pub unit: String,
    pub cents: f64,
    pub rate: String,
    pub time: bool,
}
#[derive(Debug, Clone, PartialEq)]
pub struct VTotals {
    pub grand: f64,
    pub scheduled: f64,
    pub unscheduled: f64,
    pub time: f64,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Version {
    pub id: String,
    pub name: String,
    pub date: String,
    pub currency: String,
    pub profile: String,
    pub per: String,
    pub rows: Vec<PriceRow>,
    pub time: Vec<TimeLine>,
    pub tasks: Vec<VTask>,
    pub points: Vec<VPoint>,
    pub months: Vec<VMonth>,
    pub lines: Vec<VLine>,
    pub totals: VTotals,
}
fn v_text(x: Option<&J>, n: usize) -> String {
    let s: String = sval(x).chars().map(|c| if (c as u32) <= 0x1f || c as u32 == 0x7f { ' ' } else { c }).collect();
    js::slice16(js::trim(&s), n)
}
fn v_int(x: Option<&J>) -> f64 {
    let n = jsv::num(x);
    if n.is_finite() && n.abs() <= 1e14 { js::round(n) } else { f64::NAN }
}
fn v_day(x: Option<&J>) -> f64 {
    let n = jsv::num(x);
    if n.is_finite() && n == n.trunc() && n.abs() < 1e6 { n } else { f64::NAN }
}
fn v_list(x: Option<&J>, max: usize) -> Option<&Vec<J>> {
    x.and_then(J::as_array).filter(|a| a.len() <= max)
}
fn month_ok(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 7 && b[4] == b'-' && b[..4].iter().all(u8::is_ascii_digit) && b[5..].iter().all(u8::is_ascii_digit)
}
fn date_ok(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 10 && b[4] == b'-' && b[7] == b'-' && b.iter().enumerate().all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit())
}
/// `cleanVersion(raw)`: the clean version, or None (any bad part refuses the whole version).
pub fn clean_version(raw: &J) -> Option<Version> {
    if !raw.is_object() && !raw.is_array() {
        return None;
    }
    let id = js::lower(js::trim(&sval(jsv::get(raw, "id"))));
    let name = v_text(jsv::get(raw, "name"), 80);
    if !id_ok(&id) || name.is_empty() {
        return None;
    }
    let tasks = v_list(jsv::get(raw, "tasks"), 2000)?;
    let points = v_list(jsv::get(raw, "points"), 5000)?;
    let months = v_list(jsv::get(raw, "months"), 600)?;
    let lines = v_list(jsv::get(raw, "lines"), 5000)?;
    let empty = J::Array(vec![]);
    let time_src = match jsv::get(raw, "time") {
        None | Some(J::Null) => &empty,
        Some(o) => o,
    };
    let time = v_list(Some(time_src), 500)?;
    let totals = jsv::get(raw, "totals").filter(|t| jsv::truthy(Some(t)) && (t.is_object() || t.is_array()))?;
    let rows_src = match jsv::get(raw, "rows") {
        None | Some(J::Null) => &empty,
        Some(o) => o,
    };
    let rows: Vec<PriceRow> =
        v_list(Some(rows_src), LIMIT_ROWS).map(|l| l.iter().filter_map(|r| clean_price_row(r).0).collect()).unwrap_or_default();
    let date_s = sstr_date(jsv::get(raw, "date"));
    let profile = jsv::get(raw, "profile").and_then(J::as_str).filter(|p| PROFILES.contains(p)).unwrap_or("even").to_string();
    let per = jsv::get(raw, "per").and_then(J::as_str).filter(|p| ["day", "week", "month"].contains(p)).unwrap_or("week").to_string();
    let mut out = Version {
        id,
        name,
        date: if date_ok(&date_s) { date_s } else { String::new() },
        currency: clean_currency(jsv::get(raw, "currency")),
        profile,
        per,
        rows,
        time: time.iter().filter_map(|t| clean_time_line(t).0).collect(),
        tasks: tasks
            .iter()
            .map(|t| VTask {
                name: v_text(jsv::get(t, "name"), 200),
                start: v_day(jsv::get(t, "start")),
                finish: v_day(jsv::get(t, "finish")),
                cents: v_int(jsv::get(t, "cents")),
            })
            .collect(),
        points: points
            .iter()
            .map(|p| VPoint {
                label: v_text(jsv::get(p, "label"), 12),
                from: v_day(jsv::get(p, "from")),
                to: v_day(jsv::get(p, "to")),
                cost: v_int(jsv::get(p, "cost")),
                cum: v_int(jsv::get(p, "cum")),
            })
            .collect(),
        months: months
            .iter()
            .map(|m| VMonth {
                month: v_text(jsv::get(m, "month"), 7),
                model: v_int(jsv::get(m, "model")),
                time: v_int(jsv::get(m, "time")),
                cost: v_int(jsv::get(m, "cost")),
                cum: v_int(jsv::get(m, "cum")),
            })
            .collect(),
        lines: lines
            .iter()
            .map(|l| {
                let q = jsv::num(jsv::get(l, "qty"));
                VLine {
                    key: v_text(jsv::get(l, "key"), 120),
                    name: v_text(jsv::get(l, "name"), 200),
                    qty: if q.is_finite() { js::round(q * 1e6) / 1e6 } else { 0.0 },
                    unit: v_text(jsv::get(l, "unit"), 12),
                    cents: v_int(jsv::get(l, "cents")),
                    rate: v_text(jsv::get(l, "rate"), 80),
                    time: jsv::truthy(jsv::get(l, "time")),
                }
            })
            .collect(),
        totals: VTotals {
            grand: v_int(jsv::get(totals, "grand")),
            scheduled: v_int(jsv::get(totals, "scheduled")),
            unscheduled: v_int(jsv::get(totals, "unscheduled")),
            time: v_int(jsv::get(totals, "time")),
        },
    };
    let fin = |xs: &[f64]| xs.iter().all(|x| x.is_finite());
    if out.tasks.iter().any(|x| x.name.is_empty() || !fin(&[x.start, x.finish, x.cents]) || x.finish < x.start)
        || out.points.iter().any(|p| !fin(&[p.from, p.to, p.cost, p.cum]))
        || out.months.iter().any(|m| !month_ok(&m.month) || !fin(&[m.model, m.time, m.cost, m.cum]))
        || out.lines.iter().any(|l| l.key.is_empty() || !l.cents.is_finite())
        || !fin(&[out.totals.grand, out.totals.scheduled, out.totals.unscheduled, out.totals.time])
    {
        return None;
    }
    out.points.sort_by(|a, b| a.from.partial_cmp(&b.from).unwrap_or(std::cmp::Ordering::Equal));
    Some(out)
}
fn sstr_date(v: Option<&J>) -> String {
    jsv::sstr(v)
}
impl Version {
    pub fn to_json(&self) -> J {
        let mut m = Map::new();
        m.insert("id".into(), J::from(self.id.clone()));
        m.insert("name".into(), J::from(self.name.clone()));
        m.insert("date".into(), J::from(self.date.clone()));
        m.insert("currency".into(), J::from(self.currency.clone()));
        m.insert("profile".into(), J::from(self.profile.clone()));
        m.insert("per".into(), J::from(self.per.clone()));
        m.insert("rows".into(), J::Array(self.rows.iter().map(PriceRow::to_json).collect()));
        m.insert("time".into(), J::Array(self.time.iter().map(TimeLine::to_json).collect()));
        m.insert(
            "tasks".into(),
            J::Array(
                self.tasks
                    .iter()
                    .map(|t| {
                        jsv::jobj(vec![
                            ("name", J::from(t.name.clone())),
                            ("start", jnum(t.start)),
                            ("finish", jnum(t.finish)),
                            ("cents", jnum(t.cents)),
                        ])
                    })
                    .collect(),
            ),
        );
        m.insert(
            "points".into(),
            J::Array(
                self.points
                    .iter()
                    .map(|p| {
                        jsv::jobj(vec![
                            ("label", J::from(p.label.clone())),
                            ("from", jnum(p.from)),
                            ("to", jnum(p.to)),
                            ("cost", jnum(p.cost)),
                            ("cum", jnum(p.cum)),
                        ])
                    })
                    .collect(),
            ),
        );
        m.insert(
            "months".into(),
            J::Array(
                self.months
                    .iter()
                    .map(|p| {
                        jsv::jobj(vec![
                            ("month", J::from(p.month.clone())),
                            ("model", jnum(p.model)),
                            ("time", jnum(p.time)),
                            ("cost", jnum(p.cost)),
                            ("cum", jnum(p.cum)),
                        ])
                    })
                    .collect(),
            ),
        );
        m.insert(
            "lines".into(),
            J::Array(
                self.lines
                    .iter()
                    .map(|l| {
                        let mut v = vec![
                            ("key", J::from(l.key.clone())),
                            ("name", J::from(l.name.clone())),
                            ("qty", jnum(l.qty)),
                            ("unit", J::from(l.unit.clone())),
                            ("cents", jnum(l.cents)),
                            ("rate", J::from(l.rate.clone())),
                        ];
                        if l.time {
                            v.push(("time", J::Bool(true)));
                        }
                        jsv::jobj(v)
                    })
                    .collect(),
            ),
        );
        m.insert(
            "totals".into(),
            jsv::jobj(vec![
                ("grand", jnum(self.totals.grand)),
                ("scheduled", jnum(self.totals.scheduled)),
                ("unscheduled", jnum(self.totals.unscheduled)),
                ("time", jnum(self.totals.time)),
            ]),
        );
        J::Object(m)
    }
}

/// `vHash(s)`: `h = (h * 31 + code) | 0` over the UTF-16 units.
pub fn v_hash(s: &str) -> i32 {
    s.encode_utf16().fold(0i32, |h, c| h.wrapping_mul(31).wrapping_add(i32::from(c)))
}
fn base36(mut n: u64) -> String {
    if n == 0 {
        return "0".into();
    }
    let mut out = Vec::new();
    while n > 0 {
        out.push(b"0123456789abcdefghijklmnopqrstuvwxyz"[(n % 36) as usize]);
        n /= 36;
    }
    out.reverse();
    String::from_utf8(out).unwrap_or_default()
}

/// The options of `makeVersion`.
#[derive(Debug, Clone, Default)]
pub struct VersionOpts {
    pub id: String,
    pub name: String,
    pub date: String,
    pub currency: String,
    pub profile: String,
    pub per: String,
    pub rows: Vec<PriceRow>,
    pub time: Vec<J>,
}
/// `makeVersion(res, opts)`: freeze a priced result as a version, or the error ('toobig' | 'name').
pub fn make_version(res: &Cost5d, o: &VersionOpts) -> Result<Version, &'static str> {
    let sig: HashMap<&str, String> =
        o.rows.iter().map(|r| (r.id.as_str(), [js::num_str(r.mat), js::num_str(r.lab), js::num_str(r.waste)].join("|"))).collect();
    let mut seen: HashMap<String, usize> = HashMap::new();
    let mut key = |base: String| {
        let n = seen.entry(base.clone()).or_insert(0);
        *n += 1;
        if *n > 1 { format!("{base}#{n}") } else { base }
    };
    let mut lines: Vec<J> = Vec::new();
    for l in &res.lines {
        let k = key(format!("{}|{}", if l.guid.is_empty() { l.id.to_string() } else { l.guid.clone() }, l.price));
        lines.push(jsv::jobj(vec![
            ("key", J::from(k)),
            ("name", J::from(if l.name.is_empty() { l.id.to_string() } else { l.name.clone() })),
            ("qty", jnum(l.qty.unwrap_or(0.0))),
            ("unit", J::from(l.unit.clone())),
            ("cents", jnum(cents(l.cost))),
            ("rate", J::from(if l.fixed { "fixed".to_string() } else { sig.get(l.price.as_str()).cloned().unwrap_or_default() })),
        ]));
    }
    for l in &res.time_lines {
        let k = key(format!("time:{}", l.line.id));
        lines.push(jsv::jobj(vec![
            ("key", J::from(k)),
            ("name", J::from(l.line.name.clone())),
            ("qty", jnum(l.duration)),
            ("unit", J::from(l.line.per.clone())),
            ("cents", jnum(l.cents)),
            ("rate", J::from(format!("{}/{}", js::num_str(l.line.rate), l.line.per))),
            ("time", J::Bool(true)),
        ]));
    }
    let id = if o.id.is_empty() {
        format!("v{}", base36(u64::from(v_hash(&format!("{}{}", o.name, o.date)).unsigned_abs())))
    } else {
        o.id.clone()
    };
    let raw = jsv::jobj(vec![
        ("id", J::from(id)),
        ("name", J::from(o.name.clone())),
        ("date", J::from(o.date.clone())),
        ("currency", J::from(o.currency.clone())),
        ("profile", J::from(o.profile.clone())),
        ("per", J::from(o.per.clone())),
        ("rows", J::Array(o.rows.iter().map(PriceRow::to_json).collect())),
        ("time", J::Array(o.time.clone())),
        (
            "tasks",
            J::Array(
                res.tasks
                    .iter()
                    .map(|t| {
                        jsv::jobj(vec![
                            ("name", J::from(t.name.clone())),
                            ("start", jnum(t.start as f64)),
                            ("finish", jnum(t.finish as f64)),
                            ("cents", jnum(t.cents)),
                        ])
                    })
                    .collect(),
            ),
        ),
        (
            "points",
            J::Array(
                res.flow
                    .points
                    .iter()
                    .map(|p| {
                        jsv::jobj(vec![
                            ("label", J::from(p.label.clone())),
                            ("from", jnum(p.from as f64)),
                            ("to", jnum(p.to as f64)),
                            ("cost", jnum(cents(p.cost))),
                            ("cum", jnum(cents(p.cum))),
                        ])
                    })
                    .collect(),
            ),
        ),
        (
            "months",
            J::Array(
                res.months
                    .iter()
                    .map(|m| {
                        jsv::jobj(vec![
                            ("month", J::from(m.month.clone())),
                            ("model", jnum(cents(m.model))),
                            ("time", jnum(cents(m.time))),
                            ("cost", jnum(cents(m.cost))),
                            ("cum", jnum(cents(m.cum))),
                        ])
                    })
                    .collect(),
            ),
        ),
        ("lines", J::Array(lines)),
        (
            "totals",
            jsv::jobj(vec![
                ("grand", jnum(cents(res.grand))),
                ("scheduled", jnum(cents(res.scheduled))),
                ("unscheduled", jnum(cents(res.unscheduled))),
                ("time", jnum(cents(res.time_total))),
            ]),
        ),
    ]);
    match clean_version(&raw) {
        Some(v) => Ok(v),
        None => Err(if v_text(Some(&J::from(o.name.clone())), 80).is_empty() { "name" } else { "toobig" }),
    }
}

/// `readVersions(text)`: the kept versions and the baseline id ('' when it is not in the list).
pub fn read_versions(text: &str) -> (Vec<Version>, String) {
    let j = jsv::parse(text);
    let mut list: Vec<Version> = Vec::new();
    if let Some(a) = j.as_ref().and_then(|j| jsv::get(j, "list")).and_then(J::as_array) {
        for r in a {
            if let Some(v) = clean_version(r)
                && !list.iter().any(|x| x.id == v.id)
                && list.len() < VERSION_COUNT
            {
                list.push(v);
            }
        }
    }
    let b = sval(j.as_ref().and_then(|j| jsv::get(j, "baseline")));
    let baseline = if list.iter().any(|v| v.id == b) { b } else { String::new() };
    (list, baseline)
}
/// `versionsJson(list, baseline)`: the text to keep, or the catalog key of the refusal.
pub fn versions_json(list: &[J], baseline: &str) -> Result<String, &'static str> {
    let clean: Vec<Option<Version>> = list.iter().map(clean_version).collect();
    if clean.iter().any(Option::is_none) {
        return Err("cost5d.err.version");
    }
    let clean: Vec<Version> = clean.into_iter().flatten().collect();
    if clean.len() > VERSION_COUNT {
        return Err("cost5d.err.versions.limit");
    }
    if clean.iter().map(|v| v.id.as_str()).collect::<HashSet<_>>().len() != clean.len() {
        return Err("cost5d.err.duplicate");
    }
    let m = jsv::jobj(vec![
        ("format", J::from(VERSION_FORMAT)),
        ("version", J::from(1)),
        ("baseline", J::from(if clean.iter().any(|v| v.id == baseline) { baseline } else { "" })),
        ("list", J::Array(clean.iter().map(Version::to_json).collect())),
    ]);
    Ok(jsv::stringify(&m))
}
/// `versionCumAt(v, day)`: the version's running total on `day`.
pub fn version_cum_at(v: &Version, day: f64) -> f64 {
    let mut prev = 0.0;
    for p in &v.points {
        if day < p.from {
            return prev;
        }
        if day <= p.to {
            return prev + js::round((p.cum - prev) * (day - p.from + 1.0) / (p.to - p.from + 1.0));
        }
        prev = p.cum;
    }
    prev
}
/// `referenceCurve(points, v)`: one running total (money) per point, read at the point's last day.
pub fn reference_curve(points: &[Point], v: &Version) -> Vec<f64> {
    points.iter().map(|p| money(version_cum_at(v, p.to as f64))).collect()
}
/// `monthsVsVersion(res, v, shownIn)`.
pub fn months_vs_version(res: &Cost5d, v: &Version, shown_in: &str) -> MonthsVs {
    let a = if v.currency.is_empty() { DEFAULT_CURRENCY.to_string() } else { v.currency.clone() };
    let c = clean_currency(Some(&J::from(shown_in)));
    let b = if c.is_empty() { DEFAULT_CURRENCY.to_string() } else { c };
    if a != b {
        return MonthsVs::Refused { from: a, to: b };
    }
    let now: HashMap<&str, f64> = res.months.iter().map(|m| (m.month.as_str(), cents(m.cost))).collect();
    let was: HashMap<&str, f64> = v.months.iter().map(|m| (m.month.as_str(), m.cost)).collect();
    let mut all: Vec<&str> = now.keys().chain(was.keys()).copied().collect::<BTreeSet<_>>().into_iter().collect();
    all.sort_by(|x, y| x.encode_utf16().cmp(y.encode_utf16()));
    let rows = all
        .into_iter()
        .map(|m| {
            let (c, b) = (now.get(m).copied().unwrap_or(0.0), was.get(m).copied().unwrap_or(0.0));
            VsRow { month: m.to_string(), cost: c, reference: b, diff: c - b }
        })
        .collect();
    let (u, ub, g) = (cents(res.unscheduled), v.totals.unscheduled, cents(res.grand));
    MonthsVs::Rows {
        rows,
        undated: Triple { cost: u, reference: ub, diff: u - ub },
        total: Triple { cost: g, reference: v.totals.grand, diff: g - v.totals.grand },
    }
}

/// `compareVersions(a, b)`: what changed from version `a` to version `b`, as JSON of the JavaScript's shape.
pub fn compare_versions(a: &Version, b: &Version) -> J {
    use serde_json::json;
    let ca = if a.currency.is_empty() { DEFAULT_CURRENCY } else { a.currency.as_str() };
    let cb = if b.currency.is_empty() { DEFAULT_CURRENCY } else { b.currency.as_str() };
    if ca != cb {
        return json!({ "refused": "currency", "from": ca, "to": cb });
    }
    let (mut la, mut lb): (OMap<&str, &VLine>, OMap<&str, &VLine>) = (OMap::new(), OMap::new());
    for l in &a.lines {
        la.set(l.key.as_str(), l);
    }
    for l in &b.lines {
        lb.set(l.key.as_str(), l);
    }
    let (mut added, mut removed, mut repriced, mut qty) = (vec![], vec![], vec![], vec![]);
    for (k, l) in lb.iter() {
        if !la.has(k) {
            added.push(json!({ "key": k, "name": l.name, "cents": jnum(l.cents), "time": l.time }));
        }
    }
    for (k, l) in la.iter() {
        let Some(n) = lb.get(k) else {
            removed.push(json!({ "key": k, "name": l.name, "cents": jnum(l.cents), "time": l.time }));
            continue;
        };
        if l.rate != n.rate {
            repriced.push(json!({ "key": k, "name": l.name, "from": jnum(l.cents), "to": jnum(n.cents), "rateFrom": l.rate, "rateTo": n.rate, "time": l.time }));
        }
        if !l.time && (l.qty - n.qty).abs() > 1e-6 {
            qty.push(json!({ "key": k, "name": l.name, "unit": l.unit, "from": jnum(l.qty), "to": jnum(n.qty), "centsFrom": jnum(l.cents), "centsTo": jnum(n.cents) }));
        }
    }
    let (mut ta, mut tb): (OMap<&str, &VTask>, OMap<&str, &VTask>) = (OMap::new(), OMap::new());
    for t in &a.tasks {
        ta.set(t.name.as_str(), t);
    }
    for t in &b.tasks {
        tb.set(t.name.as_str(), t);
    }
    let (mut moved, mut tasks_added, mut tasks_removed) = (vec![], vec![], vec![]);
    for (n, t) in tb.iter() {
        match ta.get(n) {
            None => tasks_added.push(json!({ "name": n, "start": jnum(t.start), "finish": jnum(t.finish) })),
            Some(o) if o.start != t.start || o.finish != t.finish => {
                moved.push(json!({ "name": n, "startFrom": jnum(o.start), "startTo": jnum(t.start), "finishFrom": jnum(o.finish), "finishTo": jnum(t.finish) }));
            }
            _ => {}
        }
    }
    for (n, t) in ta.iter() {
        if !tb.has(n) {
            tasks_removed.push(json!({ "name": n, "start": jnum(t.start), "finish": jnum(t.finish) }));
        }
    }
    let (mut ma, mut mb): (HashMap<&str, f64>, HashMap<&str, f64>) = (HashMap::new(), HashMap::new());
    for m in &a.months {
        ma.insert(m.month.as_str(), m.cost);
    }
    for m in &b.months {
        mb.insert(m.month.as_str(), m.cost);
    }
    let mut keys: Vec<&str> = ma.keys().chain(mb.keys()).copied().collect::<BTreeSet<_>>().into_iter().collect();
    keys.sort_by(|x, y| x.encode_utf16().cmp(y.encode_utf16()));
    let months: Vec<J> = keys
        .into_iter()
        .map(|m| {
            let (x, y) = (ma.get(m).copied().unwrap_or(0.0), mb.get(m).copied().unwrap_or(0.0));
            json!({ "month": m, "from": jnum(x), "to": jnum(y), "diff": jnum(y - x) })
        })
        .collect();
    let (ua, ub) = (a.totals.unscheduled, b.totals.unscheduled);
    let same = added.is_empty()
        && removed.is_empty()
        && repriced.is_empty()
        && qty.is_empty()
        && moved.is_empty()
        && tasks_added.is_empty()
        && tasks_removed.is_empty()
        && a.totals.grand == b.totals.grand;
    json!({
        "added": added, "removed": removed, "repriced": repriced, "qty": qty, "moved": moved, "tasksAdded": tasks_added, "tasksRemoved": tasks_removed, "months": months,
        "undated": { "from": jnum(ua), "to": jnum(ub), "diff": jnum(ub - ua) },
        "total": { "from": jnum(a.totals.grand), "to": jnum(b.totals.grand), "diff": jnum(b.totals.grand - a.totals.grand) },
        "same": same
    })
}
/// `compareCsv(c, { from, to })`: Compare as CSV (`c` is `compare_versions`' answer).
pub fn compare_csv(c: &J, from: &str, to: &str) -> Option<String> {
    if c.get("refused").is_some() {
        return None; // the JavaScript reads `c.added` of a refusal and throws
    }
    let arr = |k: &str| c.get(k).and_then(J::as_array).cloned().unwrap_or_default();
    let n = |v: &J, k: &str| jsv::num(v.get(k));
    let sv = |v: &J, k: &str| sval(v.get(k));
    let dd = |d: f64| day_text(d).unwrap_or_default();
    let mut out = vec![["compare".to_string(), cell(from), cell(to)].join(","), "change,name,from,to,difference".to_string()];
    for l in arr("added") {
        out.push(["added".into(), cell(&sv(&l, "name")), String::new(), cm(n(&l, "cents")), cm(n(&l, "cents"))].join(","));
    }
    for l in arr("removed") {
        out.push(["removed".into(), cell(&sv(&l, "name")), cm(n(&l, "cents")), String::new(), cm(-n(&l, "cents"))].join(","));
    }
    for l in arr("repriced") {
        out.push(["repriced".into(), cell(&sv(&l, "name")), cm(n(&l, "from")), cm(n(&l, "to")), cm(n(&l, "to") - n(&l, "from"))].join(","));
    }
    for l in arr("qty") {
        out.push(
            [
                "quantity".into(),
                cell(&sv(&l, "name")),
                js::num_str(n(&l, "from")),
                js::num_str(n(&l, "to")),
                cm(n(&l, "centsTo") - n(&l, "centsFrom")),
            ]
            .join(","),
        );
    }
    for t in arr("moved") {
        out.push(
            [
                "task moved".into(),
                cell(&sv(&t, "name")),
                format!("{} \u{2013} {}", dd(n(&t, "startFrom")), dd(n(&t, "finishFrom"))),
                format!("{} \u{2013} {}", dd(n(&t, "startTo")), dd(n(&t, "finishTo"))),
                String::new(),
            ]
            .join(","),
        );
    }
    for t in arr("tasksAdded") {
        out.push(
            [
                "task added".into(),
                cell(&sv(&t, "name")),
                String::new(),
                format!("{} \u{2013} {}", dd(n(&t, "start")), dd(n(&t, "finish"))),
                String::new(),
            ]
            .join(","),
        );
    }
    for t in arr("tasksRemoved") {
        out.push(
            [
                "task removed".into(),
                cell(&sv(&t, "name")),
                format!("{} \u{2013} {}", dd(n(&t, "start")), dd(n(&t, "finish"))),
                String::new(),
                String::new(),
            ]
            .join(","),
        );
    }
    out.push(String::new());
    out.push("month,from,to,difference".into());
    for m in arr("months") {
        out.push([sv(&m, "month"), cm(n(&m, "from")), cm(n(&m, "to")), cm(n(&m, "diff"))].join(","));
    }
    let (u, t) = (c.get("undated").cloned().unwrap_or(J::Null), c.get("total").cloned().unwrap_or(J::Null));
    out.push(["not in any task".into(), cm(n(&u, "from")), cm(n(&u, "to")), cm(n(&u, "diff"))].join(","));
    out.push(["total".into(), cm(n(&t, "from")), cm(n(&t, "to")), cm(n(&t, "diff"))].join(","));
    Some(out.join("\r\n") + "\r\n")
}

// ------------------------------------------------------------------------------------------------ kept in the file (IfcProject, CadCraft_Cost5D)
#[derive(Debug, Clone, Default)]
pub struct CostSettings {
    pub rows: Vec<PriceRow>,
    pub time: Vec<TimeLine>,
    pub versions: Vec<Version>,
    pub baseline: String,
    pub has_time: bool,
    pub profile: String,
    pub currency: String,
    pub currency_defaulted: bool,
    pub shown_in: String,
}
/// `readCostSettings(w)` once the project's `CadCraft_Cost5D` property values are read (`p`, an object or None).
pub fn read_cost_settings(p: Option<&J>) -> CostSettings {
    let get = |k: &str| p.and_then(|p| jsv::get(p, k)).filter(|v| jsv::truthy(Some(v)));
    let rows = get("Table").map(|t| read_price_json(&sval(Some(t))).rows).unwrap_or_default();
    let currency = clean_currency(p.and_then(|p| jsv::get(p, "Currency")));
    let time = get("TimeLines")
        .and_then(|t| jsv::parse(&sval(Some(t))))
        .map(|j| clean_time_lines(&j.as_array().cloned().unwrap_or_default()))
        .unwrap_or_default();
    let (versions, baseline) = get("Versions").map(|t| read_versions(&sval(Some(t)))).unwrap_or_default();
    let has_time = !matches!(p.and_then(|p| jsv::get(p, "TimeLines")), None | Some(J::Null));
    let profile = p.and_then(|p| jsv::get(p, "Profile")).and_then(J::as_str).filter(|s| PROFILES.contains(s)).unwrap_or("even").to_string();
    CostSettings {
        rows,
        time,
        versions,
        baseline,
        has_time,
        profile,
        currency_defaulted: currency.is_empty(),
        shown_in: if currency.is_empty() { DEFAULT_CURRENCY.into() } else { currency.clone() },
        currency,
    }
}
/// The property values `setCostSettings` writes: (name, IFC type, value), or the catalog key of the refusal.
pub fn set_cost_settings_rows(
    rows: Option<&[J]>,
    profile: Option<&str>,
    currency: Option<&str>,
    time: Option<&[J]>,
    versions: Option<&[J]>,
    baseline: &str,
) -> Result<Vec<(&'static str, &'static str, String)>, String> {
    let key = |k: String| k;
    let mut clean_t: Option<Vec<TimeLine>> = None;
    if let Some(t) = time {
        let mut v = Vec::new();
        for r in t {
            let (row, errs) = clean_time_line(r);
            match row {
                Some(r) => v.push(r),
                None => return Err(key(format!("cost5d.err.time.{}", errs.first().cloned().unwrap_or_default()))),
            }
        }
        if v.iter().map(|r| r.id.as_str()).collect::<HashSet<_>>().len() != v.len() {
            return Err("cost5d.err.duplicate".into());
        }
        clean_t = Some(v);
    }
    if let Some(c) = currency
        && !c.is_empty()
        && clean_currency(Some(&J::from(c))).is_empty()
    {
        return Err("cost5d.err.currency".into());
    }
    let mut clean: Option<Vec<PriceRow>> = None;
    if let Some(r) = rows {
        let mut v = Vec::new();
        for x in r {
            let (row, errs) = clean_price_row(x);
            match row {
                Some(r) => v.push(r),
                None => return Err(key(format!("cost5d.err.row.{}", errs.first().cloned().unwrap_or_default()))),
            }
        }
        if v.iter().map(|r| r.id.as_str()).collect::<HashSet<_>>().len() != v.len() {
            return Err("cost5d.err.duplicate".into());
        }
        clean = Some(v);
    }
    if let Some(p) = profile
        && !PROFILES.contains(&p)
    {
        return Err("cost5d.err.profile".into());
    }
    let mut out = Vec::new();
    if let Some(c) = &clean {
        out.push((
            "Table",
            "IFCTEXT",
            jsv::stringify(&jsv::jobj(vec![
                ("format", J::from(FORMAT)),
                ("version", J::from(1)),
                ("rows", J::Array(c.iter().map(PriceRow::to_json).collect())),
            ])),
        ));
    }
    if let Some(t) = &clean_t {
        out.push(("TimeLines", "IFCTEXT", jsv::stringify(&J::Array(t.iter().map(TimeLine::to_json).collect()))));
    }
    if let Some(v) = versions {
        out.push(("Versions", "IFCTEXT", versions_json(v, baseline).map_err(str::to_string)?));
    }
    if let Some(p) = profile.filter(|p| !p.is_empty()) {
        out.push(("Profile", "IFCLABEL", p.to_string()));
    }
    if let Some(c) = currency {
        let cc = clean_currency(Some(&J::from(c)));
        if !cc.is_empty() {
            out.push(("Currency", "IFCLABEL", cc));
        }
    }
    Ok(out)
}
