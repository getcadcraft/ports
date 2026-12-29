//! units.js (0.17.0): typed lengths (0.6 DF.3). `readLength(text, unit)` reads a plain number (project units), a length with
//! its own marks (12'6", 12' 6 1/2", 6", 3 ft 6 in, 4 7/16, 450 mm, 1.2 m, 90 cm), any other length mark of the shared
//! unit table (3 ch, 2 rd, 0.5 mi, 10 US ft, 1 km) or arithmetic over them (4+7/16, 12'6" + 3/4", (24'-0")/3, 2*450mm)
//! through `cc_cad::lencalc`. Feet and inches are international feet in a metre project and project feet in a feet project.
//! Never for stations: "10+00" is a station (`units::parse_station`).

use crate::i18n::{F, t};
use crate::js::{replace, str_to_number, trim};
use crate::re;
use crate::unit_table;
use crate::units::is_num_str;
use cc_cad::lencalc::{Atom, calc, has_arithmetic};

const M_PER_IN: f64 = 0.0254;

/// `isNum(s)` for a text.
fn is_num(s: &str) -> bool {
    is_num_str(s)
}

/// `tableLength(x, unit)`: any other length mark of the shared table, in project units, or None.
pub fn table_length(x: &str, unit: &str) -> Option<f64> {
    match unit_table::parse_to(x, "length", if unit == "m" { "m" } else { "usft" }, None) {
        unit_table::Parsed::Ok { value, .. } => Some(value),
        unit_table::Parsed::Fail(_) => None,
    }
}

fn frac(q: &str) -> Option<f64> {
    let q = q.trim_matches(|c: char| crate::js::is_ws(c));
    if let Some(f) = crate::js::exec(re!("^(?:(\\d+)[ -])?(\\d+)/(\\d+)$"), q) {
        let g = |i: usize| f.get(i).and_then(|x| x.as_deref());
        if g(3) == Some("0") {
            return None;
        }
        return Some(g(1).map_or(0.0, str_to_number) + str_to_number(g(2).unwrap_or("")) / str_to_number(g(3).unwrap_or("")));
    }
    if is_num(q) { Some(str_to_number(q)) } else { None }
}

/// `oneLength(x, unit)`: one length as CivilCraft reads it, in project units (None when it is not one).
pub fn one_length(x: &str, unit: &str) -> Option<f64> {
    let t1 = trim(x).to_lowercase();
    let mut s = replace(re!("\\s+"), &t1, " ", true);
    if is_num(&s) {
        return Some(str_to_number(&s));
    }
    let to_unit = |metres: f64| if unit == "m" { metres } else { metres / M_PER_IN / 12.0 };
    if let Some(m) = crate::js::exec(re!("^(\\d+(?:\\.\\d*)?|\\.\\d+) ?(mm|cm|m)$"), &s) {
        let k = match m.get(2).and_then(|x| x.as_deref()) {
            Some("mm") => 0.001,
            Some("cm") => 0.01,
            _ => 1.0,
        };
        return Some(to_unit(str_to_number(m.get(1).and_then(|x| x.as_deref()).unwrap_or("")) * k));
    }
    // a number with a fraction: 4 7/16, 4-7/16, 7/16 (in the unit it stands in)
    if let Some(b) = frac(&s) {
        return Some(b);
    }
    // feet and inches: 12'6", 12' 6 1/2", 12'-6", 6", 3 ft 6 in, 3ft, 6 in
    s = replace(re!("\\b(feet|foot|ft)\\b\\.?"), &s, "'", true);
    s = replace(re!("\\b(inches|inch|in)\\b\\.?"), &s, "\"", true);
    s = replace(re!("''"), &s, "\"", true);
    let fi = crate::js::exec(re!("^(?:([\\d./ -]+?) ?')?(?: ?-? ?([\\d./ -]+?) ?\")?$"), &s);
    let (f1, f2) = match &fi {
        Some(g) => (g.get(1).and_then(|x| x.clone()).filter(|v| !v.is_empty()), g.get(2).and_then(|x| x.clone()).filter(|v| !v.is_empty())),
        None => (None, None),
    };
    if fi.is_none() || (f1.is_none() && f2.is_none()) {
        return table_length(x, unit);
    }
    let ft = match &f1 {
        Some(v) => frac(v),
        None => Some(0.0),
    };
    let inch = match &f2 {
        Some(v) => frac(v),
        None => Some(0.0),
    };
    let (ft, inch) = (ft?, inch?);
    let feet = ft + inch / 12.0;
    Some(if unit == "m" { feet * 12.0 * M_PER_IN } else { feet })
}

/// `readLength(text, unit)`: a typed length or sum of lengths in project units, or the error text.
pub fn read_length(text: Option<&str>, unit: &str) -> Result<f64, String> {
    let raw = trim(text.unwrap_or(""));
    let s: String = raw
        .chars()
        .filter(|c| *c != ',')
        .map(|c| match c {
            '\u{2032}' | '\u{2019}' | '\u{2018}' | '`' => '\'',
            '\u{2033}' | '\u{201c}' | '\u{201d}' => '"',
            '\u{2212}' | '\u{2013}' | '\u{2014}' => '-',
            c => c,
        })
        .collect();
    if s.is_empty() {
        return Err(t("cv.len.bad", &[("text", F::S(String::new()))]));
    }
    if has_arithmetic(&s) {
        // a bare number is a plain factor until it is used as a length: then it is in project units (plain 1)
        let atom = |x: &str| -> Option<Atom> {
            let bare = crate::js::test(re!("^[\\d.\\s/-]+$"), x);
            one_length(x, unit).map(|value| Atom { value, unit: !bare })
        };
        let r = calc(&s, &atom, None);
        if r.get("ok") == Some(&serde_json::Value::Bool(true)) {
            return Ok(crate::js::numf(r.get("value")));
        }
        let code = crate::js::string_or_empty(r.get("code"));
        let pos = crate::js::numf(r.get("pos")) + 1.0;
        return Err(t(&format!("calc.err.{code}"), &[("pos", F::N(pos)), ("text", F::S(crate::js::string_or_empty(r.get("text"))))]));
    }
    // a leading sign stays a sign (-5, -6"); hasArithmetic leaves those to us
    let sign = if s.starts_with('-') { -1.0 } else { 1.0 };
    let body = replace(re!("^[+-]"), &s, "", false);
    match one_length(&body, unit) {
        Some(v) => Ok(sign * v),
        None => Err(t("cv.len.bad", &[("text", F::S(s))])),
    }
}

/// `newProjectUnits()`: the unit of a new project (0.7 UNITS): the length unit starred in Settings (`star` = its id) gives
/// metres when it is metric, any other feet; no star, feet.
pub fn new_project_units(star: Option<&str>) -> &'static str {
    match star.and_then(unit_table::unit) {
        Some(u) if u.sys == "metric" => "m",
        _ => "ft",
    }
}

/// `readLength(text, unit)` as the plain value station-offset.js reads: `r.ok ? r.value : NaN` (None for NaN's cause).
pub fn read_length_value(text: &str, unit: &str) -> Option<f64> {
    read_length(Some(text), unit).ok()
}
