//! cam-setup-sheet.js — the page the operator reads at the machine (0.17.0): the stand-alone helpers `wholeSeconds`,
//! `margins`, `escapeHtml` and `timeWords`. `sheetData` and `sheetHtml` stand on the program results and the part-units
//! module and are not here.

use crate::i18n::{F, t};
use crate::js;
use crate::jv;
use serde_json::Value;

/// `wholeSeconds(list, total)`: times in whole seconds that add up to the rounded total (the largest remainders are rounded up).
pub fn whole_seconds(list: &[f64], total: Option<f64>) -> Vec<f64> {
    let total = total.unwrap_or_else(|| list.iter().fold(0.0, |a, b| a + b));
    let mut out: Vec<f64> = list.iter().map(|v| v.floor()).collect();
    let mut left = js::round(total) - out.iter().fold(0.0, |a, b| a + b);
    let mut order: Vec<(f64, usize)> = list.iter().enumerate().map(|(i, v)| (v - out[i], i)).collect();
    order.sort_by(|a, b| {
        let d = b.0 - a.0;
        if d != 0.0 && !d.is_nan() {
            return if d < 0.0 { std::cmp::Ordering::Less } else { std::cmp::Ordering::Greater };
        }
        a.1.cmp(&b.1)
    });
    let mut k = 0;
    while left > 0.0 && !order.is_empty() {
        out[order[k % order.len()].1] += 1.0;
        k += 1;
        left -= 1.0;
    }
    out
}

/// `margins(stock, box)`: the stock around the part box (`above`, `below`, `xLo`, `xHi`, `yLo`, `yHi`), None without either.
pub fn margins(stock: Option<&Value>, box_: Option<&Value>) -> Option<Value> {
    let (stock, b) = (stock.filter(|v| !v.is_null())?, box_.filter(|v| !v.is_null())?);
    let g = |v: &Value, w: &str, k: usize| jv::as_num(jv::arr(v.get(w)).get(k)).unwrap_or(f64::NAN);
    Some(jv::obj(vec![
        ("above", jv::num(g(stock, "max", 2) - g(b, "max", 2))),
        ("below", jv::num(g(b, "min", 2) - g(stock, "min", 2))),
        ("xLo", jv::num(g(b, "min", 0) - g(stock, "min", 0))),
        ("xHi", jv::num(g(stock, "max", 0) - g(b, "max", 0))),
        ("yLo", jv::num(g(b, "min", 1) - g(stock, "min", 1))),
        ("yHi", jv::num(g(stock, "max", 1) - g(b, "max", 1))),
    ]))
}

/// `escapeHtml(s)`: `& < > " '` as entities.
pub fn escape_html(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

/// `timeWords(s)`: seconds as "H h M min" from an hour on, else "M min S s".
pub fn time_words(s: f64) -> String {
    let m = (s / 60.0).floor();
    let r = js::round(s - m * 60.0);
    if m >= 60.0 {
        t("mfg.time.h_min", &[("h", F::from((m / 60.0).floor())), ("m", F::from(m % 60.0))])
    } else {
        t("mfg.time.min_s", &[("m", F::from(m)), ("s", F::from(r))])
    }
}
