//! dim-figures.js (MW.188 / MW.456 / MW.1169 / MW.1365, 0.17.0): the small rules the drawing's ordinate dimensions and the dimensions
//! standing on the part share: the digits of a figure, a size's tolerance (on the part, in a sketch), fit classes, and the places of
//! the numbers along an ordinate row.

use crate::i18n::{F, t};
use crate::js;
use crate::jv;
use serde_json::{Map, Value, json};

/// `ORD_TEXT`: the size the sheet's "Dimension the holes" numbers have.
pub const ORD_TEXT: f64 = 2.5;
/// `ORD_GAP`: the least room between two numbers along the row (sheet mm).
pub const ORD_GAP: f64 = ORD_TEXT + 0.8;
/// `TOL_KEYS`.
pub const TOL_KEYS: [&str; 5] = ["plus", "minus", "upper", "lower", "dec"];
/// `MARK_KEYS`.
pub const MARK_KEYS: [&str; 3] = ["fit", "basic", "ref"];

/// `fmtNum(v, dec)`: the digits of a figure: `dec` decimals, or up to two with no trailing zeros.
pub fn fmt_num(v: f64, dec: Option<usize>) -> String {
    match dec {
        Some(d) => js::to_fixed(v, d),
        None => js::num_str(js::fixed_num(v, 2)),
    }
}

enum Size {
    Unset,
    Bad,
    Num(f64),
}
fn size(v: Option<&Value>) -> Size {
    match v {
        None | Some(Value::Null) => Size::Unset,
        Some(Value::String(s)) if s.is_empty() => Size::Unset,
        Some(x) => match x.as_f64() {
            Some(n) if n.is_finite() && n.abs() <= 1e6 => Size::Num(n),
            _ => Size::Bad,
        },
    }
}
fn blank(v: Option<&Value>) -> bool {
    matches!(v, None | Some(Value::Null)) || matches!(v, Some(Value::String(s)) if s.is_empty())
}

/// `tolFields(src)`: clean a tolerance of untrusted fields → `{ fields }` (only what is set) or `{ error: language key }`.
pub fn tol_fields(src: &Value) -> Value {
    let mut o = Map::new();
    for k in ["plus", "minus", "upper", "lower"] {
        match size(src.get(k)) {
            Size::Bad => return json!({"error": "annot.err.size_number"}),
            Size::Num(v) => {
                o.insert(k.into(), jv::num(v));
            }
            Size::Unset => {}
        }
    }
    let has = |k: &str| o.contains_key(k);
    let pm = has("plus") || has("minus");
    let lim = has("upper") || has("lower");
    if pm && lim {
        return json!({"error": "annot.err.size_both"});
    }
    let g = |k: &str| o.get(k).and_then(Value::as_f64).unwrap_or(f64::NAN);
    if lim && has("upper") && has("lower") && g("upper") < g("lower") {
        return json!({"error": "annot.err.size_limits"});
    }
    if !blank(src.get("dec")) {
        match jv::int(src.get("dec")).filter(|d| (0.0..=4.0).contains(d)) {
            Some(d) => {
                o.insert("dec".into(), jv::num(d));
            }
            None => return json!({"error": "annot.err.dec"}),
        }
    }
    json!({"fields": Value::Object(o)})
}

/// `isFit(s)`: an ISO 286 fit class: a position letter and a standard tolerance grade.
pub fn is_fit(v: Option<&Value>) -> bool {
    let Some(s) = v.and_then(Value::as_str) else { return false };
    const POS: &[&str] = &[
        "A", "B", "C", "CD", "D", "E", "EF", "F", "FG", "G", "H", "JS", "J", "K", "M", "N", "P", "R", "S", "T", "U", "V", "X", "Y", "Z",
        "ZA", "ZB", "ZC", "a", "b", "c", "cd", "d", "e", "ef", "f", "fg", "g", "h", "js", "j", "k", "m", "n", "p", "r", "s", "t", "u", "v",
        "x", "y", "z", "za", "zb", "zc",
    ];
    // the alternation takes the first position that lets the grade match, backtracking as a regular expression does
    POS.iter().any(|p| s.strip_prefix(p).is_some_and(grade_ok))
}
fn grade_ok(g: &str) -> bool {
    // (01|0|1[0-8]|[1-9])$
    matches!(g, "01" | "0")
        || (g.len() == 2 && g.starts_with('1') && matches!(g.as_bytes()[1], b'0'..=b'8'))
        || (g.len() == 1 && matches!(g.as_bytes()[0], b'1'..=b'9'))
}

/// `markFields(src)`: clean the marks of untrusted fields → `{ fields }` or `{ error: language key }`.
pub fn mark_fields(src: &Value) -> Value {
    let mut o = Map::new();
    if !blank(src.get("fit")) {
        let f = js::trim(&js::string_of(src.get("fit"))).to_string();
        if !is_fit(Some(&Value::String(f.clone()))) {
            return json!({"error": "mw1365.err.fit"});
        }
        o.insert("fit".into(), Value::String(f));
    }
    if jv::is_true(src.get("basic")) {
        o.insert("basic".into(), true.into());
    }
    if jv::is_true(src.get("ref")) {
        o.insert("ref".into(), true.into());
    }
    let (basic, reference, fit) = (o.contains_key("basic"), o.contains_key("ref"), o.contains_key("fit"));
    if basic && reference {
        return json!({"error": "mw1365.err.both"});
    }
    if (basic || reference) && (fit || ["plus", "minus", "upper", "lower"].iter().any(|k| !blank(src.get(*k)))) {
        return json!({"error": "mw1365.err.marked_tol"});
    }
    json!({"fields": Value::Object(o)})
}

fn num4(v: f64) -> String {
    js::num_str(js::fixed_num(v, 4))
}
/// `tolWords(a, T)`: the words after a figure: "+0.1 −0.05", or "max 40.1 min 39.9"; '' without a tolerance.
pub fn tol_words(a: &Value) -> String {
    let g = |k: &str| jv::as_num(a.get(k));
    if a.get("upper").is_some() || a.get("lower").is_some() {
        let mut parts = Vec::new();
        if a.get("upper").is_some() {
            parts.push(t("annot.size.upper", &[("v", F::S(num4(g("upper").unwrap_or(f64::NAN))))]));
        }
        if a.get("lower").is_some() {
            parts.push(t("annot.size.lower", &[("v", F::S(num4(g("lower").unwrap_or(f64::NAN))))]));
        }
        return parts.into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ");
    }
    let sg = |v: f64| format!("{}{}", if v >= 0.0 { "+" } else { "\u{2212}" }, num4(v.abs()));
    let mut parts = Vec::new();
    if let Some(p) = g("plus") {
        parts.push(sg(p.abs()));
    }
    if let Some(m) = g("minus") {
        parts.push(sg(-m.abs()));
    }
    parts.join(" ")
}

/// `sketchTol(c)`: a sketch dimension keeps `tol` and `dec`, both optional. Cleaned; anything bad is dropped.
pub fn sketch_tol(c: Option<&Value>) -> Value {
    let tol = c.and_then(|c| c.get("tol")).filter(|t| t.is_object());
    let empty = Value::Object(Map::new());
    let t = tol.unwrap_or(&empty);
    let r = tol_fields(&json!({"plus": t.get("plus"), "minus": t.get("minus"), "upper": t.get("upper"), "lower": t.get("lower")}));
    let fields = if r.get("error").is_some() { Value::Object(Map::new()) } else { r["fields"].clone() };
    let mut out = Map::new();
    if fields.as_object().is_some_and(|m| !m.is_empty()) {
        out.insert("tol".into(), fields);
    }
    if let Some(d) = jv::int(c.and_then(|c| c.get("dec"))).filter(|d| (0.0..=4.0).contains(d)) {
        out.insert("dec".into(), jv::num(d));
    }
    Value::Object(out)
}

/// `drawingTol(c, value, T)`: a sketch dimension's tolerance as a drawing dimension holds one. none = none.
pub fn drawing_tol(c: Option<&Value>, value: f64) -> Option<Value> {
    let st = sketch_tol(c);
    let tol = st.get("tol")?;
    let g = |k: &str| jv::as_num(tol.get(k));
    if tol.get("upper").is_some() || tol.get("lower").is_some() {
        if let (Some(u), Some(l)) = (g("upper"), g("lower")) {
            return Some(json!({"kind": "limits", "plus": jv::num(u - value), "minus": jv::num(l - value)}));
        }
        return Some(json!({"kind": "fit", "code": tol_words(tol)}));
    }
    let plus = g("plus").map_or(0.0, f64::abs);
    let minus = -g("minus").map_or(0.0, f64::abs);
    if plus != 0.0 && plus == -minus {
        Some(json!({"kind": "sym", "v": jv::num(plus)}))
    } else {
        Some(json!({"kind": "dev", "plus": jv::num(plus), "minus": jv::num(minus)}))
    }
}

/// An item of `spread`: where the point is, and a dragged number's own place.
#[derive(Clone, Copy, Debug)]
pub struct SpreadItem {
    pub at: f64,
    /// `fixed` is set (not undefined); its value (null = none) when it is.
    pub fixed: Option<Option<f64>>,
}

/// `spread(items, gap)`: places along the row, at least `gap` apart and each as near its point as that allows.
pub fn spread(items: &[SpreadItem], gap: f64) -> Vec<f64> {
    struct Q {
        i: usize,
        t: f64,
        w: f64,
    }
    let q: Vec<Q> = items
        .iter()
        .enumerate()
        .map(|(i, it)| Q { i, t: it.fixed.flatten().unwrap_or(it.at), w: if it.fixed.is_none() { 1.0 } else { 1e9 } })
        .collect();
    // sort((a, b) => a.t - b.t || a.i - b.i), stable
    let mut order: Vec<&Q> = Vec::new();
    for x in &q {
        let mut at = order.len();
        while at > 0 {
            let a = order[at - 1];
            let c = {
                let d = a.t - x.t;
                if d == 0.0 || d.is_nan() { a.i as f64 - x.i as f64 } else { d }
            };
            if c > 0.0 {
                at -= 1;
            } else {
                break;
            }
        }
        order.insert(at, x);
    }
    struct B {
        sum: f64,
        w: f64,
        n: f64,
        ids: Vec<usize>,
    }
    let mut blocks: Vec<B> = Vec::new();
    for x in order {
        let mut b = B { sum: x.t * x.w, w: x.w, n: 1.0, ids: vec![x.i] };
        while let Some(prev) = blocks.last() {
            if !(prev.sum / prev.w + prev.n * gap > b.sum / b.w + 1e-9) {
                break;
            }
            let prev = blocks.pop().unwrap_or(B { sum: 0.0, w: 1.0, n: 0.0, ids: Vec::new() });
            let mut ids = prev.ids.clone();
            ids.extend(&b.ids);
            b = B { sum: prev.sum + b.sum - b.w * prev.n * gap, w: prev.w + b.w, n: prev.n + b.n, ids };
        }
        blocks.push(b);
    }
    let mut out = vec![f64::NAN; items.len()];
    for b in &blocks {
        for (k, &i) in b.ids.iter().enumerate() {
            if let Some(slot) = out.get_mut(i) {
                *slot = b.sum / b.w + (k as f64) * gap;
            }
        }
    }
    out
}
