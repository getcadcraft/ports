//! sheet-order.js (MW.269) — the order a project's sheets run in: `cleanSheetOrder`, `parseDisciplines` and
//! `sheetOrder` ('made', 'number' or 'discipline'). No DOM, no imports (the JavaScript 0.17.0 `app/sheet-order.js`).

use std::cmp::Ordering;

use regex::Regex;
use serde_json::Value as J;

use crate::js::locale_cmp;
use crate::jsv::{get, get_o, jstr, jobj, sval};

pub const ORDER_ROW: &str = "order";
pub const ORDER_BY: [&str; 3] = ["made", "number", "discipline"];
pub const DISCIPLINES: [&str; 10] = ["G", "C", "L", "S", "A", "I", "F", "P", "M", "E"];

fn lead_letters(s: &str) -> Option<String> {
    let t = s.trim_start_matches(cc_cad::js::is_ws);
    let l: String = t.chars().take_while(|c| c.is_alphabetic()).collect();
    if l.is_empty() { None } else { Some(l) }
}

/// `parseDisciplines(text)`: an array or a text split at spaces, commas, semicolons and `>`; 1 to 4 letters each, upper case, no repeats, at most 40.
pub fn parse_disciplines(text: Option<&J>) -> Vec<String> {
    let items: Vec<String> = match text {
        Some(J::Array(a)) => a.iter().map(|x| crate::jsv::sstr(Some(x))).collect(),
        other => sval(other).split(|c: char| cc_cad::js::is_ws(c) || c == ',' || c == ';' || c == '>').map(str::to_string).collect(),
    };
    let mut out: Vec<String> = Vec::new();
    for x in items {
        let u = cc_cad::js::trim(&x).to_uppercase();
        let n = u.chars().count();
        if (1..=4).contains(&n) && u.chars().all(char::is_alphabetic) && !out.contains(&u) {
            out.push(u);
        }
    }
    out.truncate(40);
    out
}

/// `cleanSheetOrder(o)` → `{ by, list }`.
pub fn clean_sheet_order(o: Option<&J>) -> (String, Vec<String>) {
    let list = parse_disciplines(get_o(o, "list"));
    let by = match get_o(o, "by") {
        Some(J::String(s)) if ORDER_BY.contains(&s.as_str()) => s.clone(),
        _ => "made".to_string(),
    };
    (by, if list.is_empty() { DISCIPLINES.iter().map(|s| s.to_string()).collect() } else { list })
}
/// The same as a JSON record.
pub fn clean_sheet_order_json(o: Option<&J>) -> J {
    let (by, list) = clean_sheet_order(o);
    jobj(vec![("by", jstr(&by)), ("list", J::Array(list.iter().map(|s| jstr(s)).collect()))])
}

fn by_number(a: &J, b: &J) -> Ordering {
    locale_cmp(&sval(get(a, "number")), &sval(get(b, "number")))
}

/// `sheetOrder(sheets, setting)`: a new list.
pub fn sheet_order(sheets: &[J], setting: Option<&J>) -> Vec<J> {
    let (by, list) = clean_sheet_order(setting);
    let mut out: Vec<J> = sheets.to_vec();
    if by == "made" {
        return out;
    }
    if by == "number" {
        out.sort_by(by_number);
        return out;
    }
    let rank = |sheet: &J| -> usize {
        let letters = lead_letters(&sval(get(sheet, "number"))).map(|l| l.to_uppercase()).unwrap_or_default();
        if letters.is_empty() {
            return list.len() + 1;
        }
        let mut i = list.iter().position(|x| *x == letters);
        if i.is_none() {
            let first: String = letters.chars().take(1).collect();
            i = list.iter().position(|x| *x == first);
        }
        i.unwrap_or(list.len())
    };
    out.sort_by(|a, b| rank(a).cmp(&rank(b)).then_with(|| by_number(a, b)));
    out
}
