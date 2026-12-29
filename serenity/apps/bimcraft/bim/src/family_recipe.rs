//! family-recipe.js — the cost recipe of one family size (MW.1178; the JavaScript 0.17.0 `app/family-recipe.js`): the
//! price list rows one placed element of that size takes. Pure: `read_recipe` takes the text of the size's `Recipe`
//! property (the IFC walk that finds it is the model reader's half).

use serde_json::{Map, Value as J, json};

use crate::carbon::Part;
use crate::carbon_factors::norm;
use crate::cost5d::{PriceRow, units};
use crate::js::{self, OMap};
use crate::jsv;

pub const RECIPE_PSET: &str = "CadCraft_CostRecipe";
pub const RECIPE_FORMAT: &str = "cadcraft-family-recipe";
pub const LIMIT_LINES: usize = 40;
pub const LIMIT_ARTICLE: usize = 80;
pub const LIMIT_TEXT: usize = 200;
pub const LIMIT_AMOUNT: f64 = 1e9;
pub const LIMIT_JSON: usize = 40000;
pub const PER: [&str; 2] = ["each", "quantity"];

/// `fold(text)`: lower case, accents off, anything but letters and digits is a space.
pub fn fold(s: &str) -> String {
    norm(s)
}
fn tidy(s: &str, max: usize) -> String {
    let t: String = s
        .chars()
        .map(|c| {
            let u = c as u32;
            if u <= 0x1f || (0x7f..=0x9f).contains(&u) || (0x202a..=0x202e).contains(&u) || (0x2066..=0x2069).contains(&u) {
                ' '
            } else {
                c
            }
        })
        .collect();
    js::slice16(js::trim(&t.split(cc_cad::js::is_ws).filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" ")), max)
}

#[derive(Debug, Clone, PartialEq)]
pub struct RowRef {
    pub article: String,
    pub text: String,
}
#[derive(Debug, Clone, PartialEq)]
pub struct RecipeLine {
    pub row: RowRef,
    pub amount: f64,
    pub per: String,
}
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Recipe {
    pub lines: Vec<RecipeLine>,
}
impl Recipe {
    pub fn to_json(&self) -> J {
        json!({ "format": RECIPE_FORMAT, "lines": self.lines.iter().map(|l| json!({ "row": { "article": l.row.article, "text": l.row.text }, "amount": jsv::jnum(l.amount), "per": l.per })).collect::<Vec<_>>() })
    }
}

/// `cleanRecipe(raw)`: the recipe (None when it has no lines or any line is bad) and the error codes.
pub fn clean_recipe(raw: &J) -> (Option<Recipe>, Vec<String>) {
    let Some(arr) = raw.get("lines").and_then(J::as_array) else {
        return (None, vec!["recipe".into()]);
    };
    if !raw.is_object() {
        return (None, vec!["recipe".into()]);
    }
    if arr.len() > LIMIT_LINES {
        return (None, vec!["many".into()]);
    }
    let (mut lines, mut errors) = (Vec::new(), Vec::new());
    for l in arr {
        let row = jsv::get(l, "row");
        let article = tidy(&jsv::sval(jsv::get_o(row, "article")), LIMIT_ARTICLE);
        let text = tidy(&jsv::sval(jsv::get_o(row, "text")), LIMIT_TEXT);
        if fold(&article).is_empty() && fold(&text).is_empty() {
            errors.push("row".to_string());
            continue;
        }
        let given = jsv::get(l, "amount");
        let amount = match given {
            Some(J::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
            other => {
                let s = jsv::sval(other);
                if js::trim(&s).is_empty() { f64::NAN } else { js::str_num(&js::trim(&s).replacen(',', ".", 1)) }
            }
        };
        if !(amount >= 0.0 && amount <= LIMIT_AMOUNT) {
            errors.push("amount".to_string());
            continue;
        }
        let per = match jsv::get(l, "per") {
            Some(J::String(p)) if PER.contains(&p.as_str()) => p.clone(),
            _ => {
                errors.push("per".to_string());
                continue;
            }
        };
        lines.push(RecipeLine { row: RowRef { article, text }, amount, per });
    }
    if !errors.is_empty() || lines.is_empty() {
        return (None, errors);
    }
    (Some(Recipe { lines }), errors)
}

/// `readRecipe(w, typeId)` once the `Recipe` property's text is found: the clean recipe or None.
pub fn read_recipe_text(src: &str) -> Option<Recipe> {
    if js::len16(src) > LIMIT_JSON {
        return None;
    }
    let j = jsv::parse(src)?;
    if jsv::get(&j, "format").and_then(J::as_str) != Some(RECIPE_FORMAT) {
        return None;
    }
    clean_recipe(&j).0
}

/// `findRow(rows, ref)`: by the article number (the row's id), else by the text, both folded.
pub fn find_row<'a>(rows: &'a [PriceRow], r: &RowRef) -> Option<&'a PriceRow> {
    let (article, text) = (fold(&r.article), fold(&r.text));
    let mut row = if article.is_empty() { None } else { rows.iter().find(|x| fold(&x.id) == article) };
    if row.is_none() && !text.is_empty() {
        row = rows
            .iter()
            .find(|x| fold(&if x.name.is_empty() { x.match_.first().cloned().unwrap_or_default() } else { x.name.clone() }) == text);
    }
    row
}
/// `lineLabel(l)`.
pub fn line_label(l: &RecipeLine) -> String {
    if l.row.text.is_empty() { l.row.article.clone() } else { l.row.text.clone() }
}

/// `recipeStatus(recipe, rows)`: 'none' | 'complete' | 'incomplete' | 'nolist' and the labels with no price.
pub fn recipe_status(recipe: Option<&Recipe>, rows: &[PriceRow]) -> (&'static str, Vec<String>) {
    let Some(r) = recipe.filter(|r| !r.lines.is_empty()) else {
        return ("none", vec![]);
    };
    if rows.is_empty() {
        return ("nolist", vec![]);
    }
    let missing: Vec<String> = r.lines.iter().filter(|l| find_row(rows, &l.row).is_none()).map(line_label).collect();
    (if missing.is_empty() { "complete" } else { "incomplete" }, missing)
}

/// An item as `priceElement` reads it: its parts and its recipe.
fn quantity_of(parts: &[Part], row: &PriceRow) -> (f64, &'static str) {
    let Some((kind, k)) = units(&row.unit) else { return (f64::NAN, "") };
    let sum = |of: &dyn Fn(&Part) -> f64| if parts.is_empty() { f64::NAN } else { parts.iter().fold(0.0, |s, p| s + of(p)) };
    let q = match kind {
        "mass" => sum(&|p| match (p.mass, p.volume) {
            (Some(m), _) if m.is_finite() => m,
            (_, Some(v)) if v.is_finite() => v * row.density.unwrap_or(0.0),
            _ => f64::NAN,
        }),
        "count" => 1.0,
        "volume" => sum(&|p| p.volume.filter(|v| v.is_finite()).unwrap_or(f64::NAN)),
        "area" => parts.first().and_then(|p| p.area).unwrap_or(f64::NAN),
        _ => parts.first().and_then(|p| p.length).unwrap_or(f64::NAN),
    };
    (if q.is_finite() { q / k } else { f64::NAN }, kind)
}

#[derive(Debug, Clone, PartialEq)]
pub struct PricedLine {
    pub row: PriceRow,
    pub qty: f64,
    pub mat: f64,
    pub lab: f64,
    pub n: usize,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Miss {
    pub label: String,
    pub why: &'static str,
    pub need: Option<&'static str>,
}

/// `priceElement(item, rows, units)`: the price rows the element's recipe takes (cents per line, lines on one price
/// row merged) and the lines it could not price.
pub fn price_element(parts: &[Part], recipe: &Recipe, rows: &[PriceRow]) -> (Vec<PricedLine>, Vec<Miss>) {
    let mut by_row: OMap<String, PricedLine> = OMap::new();
    let mut misses = Vec::new();
    for l in &recipe.lines {
        let Some(row) = find_row(rows, &l.row) else {
            misses.push(Miss { label: line_label(l), why: "noprice", need: None });
            continue;
        };
        let mut qty = l.amount;
        if l.per == "quantity" {
            let (q, kind) = quantity_of(parts, row);
            if !(q >= 0.0) {
                misses.push(Miss { label: line_label(l), why: "noqty", need: Some(kind) });
                continue;
            }
            qty = l.amount * q;
        }
        if let Some(out) = by_row.entry(row.id.clone(), || PricedLine { row: row.clone(), qty: 0.0, mat: 0.0, lab: 0.0, n: 0 }) {
            out.qty += qty;
            out.mat += js::round(qty * (1.0 + row.waste) * row.mat * 100.0);
            out.lab += js::round(qty * row.lab * 100.0);
            out.n += 1;
        }
    }
    (by_row.vals, misses)
}

pub fn recipe_object(r: &Recipe) -> Map<String, J> {
    r.to_json().as_object().cloned().unwrap_or_default()
}
