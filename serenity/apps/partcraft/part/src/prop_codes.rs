//! prop-codes.js (0.17.0, 0.16 MW.1021): {codes} in words, and the properties that are worked out from them. No eval.
//!
//!   [`fill_codes`]      each {…} with no brace inside is replaced by the lookup's answer when that gives a string; else it stays
//!   [`fill_note`]       the same for a note's words, which are CAD multi-line text: values are escaped, a code that stays keeps
//!                       its braces, {dia} and {sdia} are the diameter sign
//!   [`value_text_of`]   a property's value as words; a worked-out one is worked out from the part as it is now
//!   [`param_text`]      a parameter's value as words (None = no parameter of that name)
//!
//! A code in a worked-out property is, in this order: a parameter's name; an expression over parameters (expr.js);
//! `prop:Name` or the bare name of another property (any case). A property that reaches itself shows the circle word.
//!
//! Limits of this port: a part is a JSON value; the parameters are read by `params.rs`, which holds no `shared` file copy and
//! no text parameter (a part whose `params.shared` carries variables gets its own variables only). A property is named to
//! `value_text_of` by its place in `part.props.fields` (the JS compares the objects themselves).

use crate::display_units::{INCH, fmt_shop};
use crate::drawing_units::{PICK_MM, Units, per_of, plain, read_units_with};
use crate::expr;
use crate::i18n::t;
use crate::js;
use crate::jv;
use crate::omap::OMap;
use crate::params::{Params, evaluate_vars};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

/// Characters a worked-out value may grow to.
pub const MAX_OUT: usize = 500;
/// Properties in a chain (a part holds 100).
pub const MAX_DEPTH: usize = 100;
/// Symbol names keep their meaning on a drawing: never read as a value.
pub const SYMBOL_NAMES: [&str; 10] = ["dia", "sdia", "square", "proj", "free", "tangent", "unequal", "stat", "cont", "between"];

/// The spans `(start, end)` of `{…}` with no brace inside (`/\{([^{}]*)\}/g`); the text inside is `start+1..end-1`.
fn code_spans(s: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < s.len() {
        let Some(open) = s.get(i..).and_then(|r| r.find('{')).map(|p| p + i) else { break };
        let rest = s.get(open + 1..).unwrap_or("");
        match rest.find(['{', '}']) {
            Some(p) if rest.as_bytes().get(p) == Some(&b'}') => {
                out.push((open, open + 1 + p + 1));
                i = open + 1 + p + 1;
            }
            Some(p) => i = open + 1 + p,
            None => break,
        }
    }
    out
}

/// `fillCodes(text, lookup)`.
pub fn fill_codes(text: &str, lookup: &mut dyn FnMut(&str) -> Option<String>) -> String {
    let mut out = String::new();
    let mut at = 0;
    for (a, b) in code_spans(text) {
        out.push_str(text.get(at..a).unwrap_or(""));
        let inside = text.get(a + 1..b - 1).unwrap_or("");
        match lookup(inside) {
            Some(v) => out.push_str(&v),
            None => out.push_str(text.get(a..b).unwrap_or("")),
        }
        at = b;
    }
    out.push_str(text.get(at..).unwrap_or(""));
    out
}

fn escape_note(s: &str) -> String {
    let mut o = String::new();
    for c in s.chars() {
        if matches!(c, '\\' | '{' | '}') {
            o.push('\\');
        }
        o.push(c);
    }
    o
}

/// `fillNote(text, lookup)`: `(?<!\\)\{([^{}\\]*)\}`.
pub fn fill_note(text: &str, lookup: &mut dyn FnMut(&str) -> Option<String>) -> String {
    if !text.contains('{') {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars.get(i).copied().unwrap_or(' ');
        let after_backslash = i > 0 && chars.get(i - 1) == Some(&'\\');
        if c == '{' && !after_backslash {
            let mut j = i + 1;
            while j < chars.len() && !matches!(chars.get(j), Some('{' | '}' | '\\')) {
                j += 1;
            }
            if chars.get(j) == Some(&'}') {
                let inside: String = chars.get(i + 1..j).unwrap_or(&[]).iter().collect();
                let sign = match inside.as_str() {
                    "dia" => Some("Ø".to_string()),
                    "sdia" => Some("SØ".to_string()),
                    _ => None,
                };
                if let Some(s) = sign {
                    out.push_str(&s);
                } else {
                    let v = if SYMBOL_NAMES.contains(&inside.as_str()) { None } else { lookup(&inside) };
                    match v {
                        Some(v) => out.push_str(&escape_note(&v)),
                        None => {
                            out.push_str("\\{");
                            out.push_str(&inside);
                            out.push_str("\\}");
                        }
                    }
                }
                i = j + 1;
                continue;
            }
        }
        out.push(c);
        i += 1;
    }
    out
}

// ---------------------------------------------------------------------------------------------- parameters

/// `paramValues(part)`: the evaluated parameters of the part (none when it has no `vars` and no `shared`).
pub fn param_values(part: &Value) -> OMap<f64> {
    let p = part.get("params");
    if jv::truthy(p.and_then(|p| p.get("vars"))) || jv::truthy(p.and_then(|p| p.get("shared"))) {
        if let Some(p) = p {
            return evaluate_vars(&Params::from_json(p), None).values;
        }
    }
    OMap::new()
}

fn has_unit_after_digit(s: &str) -> bool {
    let cs: Vec<char> = s.chars().collect();
    for (i, c) in cs.iter().enumerate() {
        if !c.is_ascii_digit() {
            continue;
        }
        let mut j = i + 1;
        while cs.get(j).is_some_and(|c| js::is_ws(*c)) {
            j += 1;
        }
        let rest: String = cs.get(j..).unwrap_or(&[]).iter().take(3).collect();
        if rest.starts_with("deg") || rest.starts_with("rad") || rest.starts_with('°') {
            return true;
        }
    }
    false
}

fn angle_target(target: &str) -> bool {
    let Some(p) = target.rfind('.') else { return false };
    let seg = target.get(p + 1..).unwrap_or("");
    ["count", "countBack", "count2", "countBack2", "layers", "taper", "teeth", "turns"].contains(&seg)
        || (seg.chars().all(|c| c.is_ascii_alphabetic()) && (seg.contains("angle") || seg.contains("Angle")))
}

/// `isLength(part, name)`: 'count' and 'angle' parameters are not lengths.
fn is_length(part: &Value, name: &str) -> bool {
    let params = part.get("params");
    let find = |list: Option<&Value>| jv::arr(list).iter().find(|x| x.get("name").and_then(Value::as_str) == Some(name)).cloned();
    let v = find(params.and_then(|p| p.get("vars"))).or_else(|| find(params.and_then(|p| p.get("shared")).and_then(|s| s.get("vars"))));
    if let Some(v) = &v {
        if has_unit_after_digit(&js::str_of(v.get("expr"))) {
            return false;
        }
        if v.get("measure").and_then(|m| m.get("kind")).and_then(Value::as_str) == Some("angle") {
            return false;
        }
    }
    !jv::arr(params.and_then(|p| p.get("links")))
        .iter()
        .any(|l| js::trim(&js::str_of(l.get("expr"))) == name && angle_target(&js::str_of(l.get("target"))))
}

fn figure(v: f64) -> String {
    js::num_str(js::prec_num(v, 6) + 0.0)
}

/// `show(mm, 'length', u)` of part-units.js 0.17 for a plain (non-mm or dual) unit.
fn show_length(mm: f64, u: &Units) -> String {
    if !mm.is_finite() {
        return String::new();
    }
    let per_unit = |u: &Units| {
        let p = per_of(Some(u));
        if u.unit == "mm" {
            1.0
        } else if p > 0.0 {
            p
        } else {
            INCH
        }
    };
    let fraction = u.style.as_deref() == Some("fraction");
    if let Some(pl) = u.places
        && !fraction
    {
        return if u.unit == "ftin" {
            fmt_shop(mm, "ftin", "decimal", None, Some(pl))
        } else {
            js::to_fixed(mm / per_unit(u), pl as usize)
        };
    }
    if u.unit == "cm" || u.unit == "m" {
        let k = PICK_MM.iter().find(|(n, _)| *n == u.unit).map_or(1.0, |p| p.1);
        return js::num_str(js::prec_num(mm / k, 12) + 0.0);
    }
    let per = per_of(Some(u));
    if per > 0.0 {
        return js::num_str(js::fixed_num(mm / per, if u.unit == "ft" { 6 } else { 8 }) + 0.0);
    }
    if fraction {
        return fmt_shop(mm, &u.unit, "fraction", u.step, None);
    }
    if u.unit == "ftin" {
        return fmt_shop(mm, "ftin", "decimal", None, Some(3));
    }
    js::num_str(js::fixed_num(mm / INCH, 4))
}

/// `lengthText(mm, units)`: a length in the given unit ({ unit, places … } as part.sizeUnits) with its places; millimeters by default.
pub fn length_text(mm: f64, units: Option<&Value>) -> String {
    let r = units.filter(|u| jv::truthy(Some(u))).and_then(|u| read_units_with(Some(u), true));
    if let Some(u) = plain(r.as_ref()) {
        return show_length(mm, &u);
    }
    match r.as_ref().and_then(|r| r.places) {
        Some(pl) => js::to_fixed(mm, pl as usize),
        None => js::num_str(js::fixed_num(mm, 4) + 0.0),
    }
}

/// `paramText(part, name, units, values)`: a parameter's value as words (None = no parameter of that name). `units` is
/// `part.sizeUnits` when not given.
pub fn param_text(part: &Value, name: &str, units: Option<&Value>, values: Option<&OMap<f64>>) -> Option<String> {
    let own;
    let vals = match values {
        Some(v) => v,
        None => {
            own = param_values(part);
            &own
        }
    };
    let v = *vals.get(name)?;
    Some(if is_length(part, name) { length_text(v, units) } else { figure(v) })
}

// ---------------------------------------------------------------------------------------------- worked-out properties

fn fields(part: &Value) -> &[Value] {
    jv::arr(part.get("props").and_then(|p| p.get("fields")))
}
fn by_name(part: &Value, name: &str) -> Option<usize> {
    let n = js::lower(js::trim(name));
    fields(part).iter().position(|f| js::lower(&js::str_of(f.get("name"))) == n)
}

enum Read {
    Param(String),
    Number(f64),
    Field(usize),
}

/// What the words inside one pair of braces are.
fn read(part: &Value, inside: &str, vals: &OMap<f64>) -> Option<Read> {
    let s = js::trim(inside);
    if let Some(rest) = s.strip_prefix("prop:") {
        return by_name(part, rest).map(Read::Field);
    }
    if vals.has(s) {
        return Some(Read::Param(s.to_string()));
    }
    if let Ok((v, _)) = expr::compute(s, vals) {
        return Some(Read::Number(v));
    }
    by_name(part, s).map(Read::Field)
}

fn refs_of(part: &Value, f: &Value, vals: &OMap<f64>) -> Vec<usize> {
    if f.get("kind").and_then(Value::as_str) != Some("formula") {
        return Vec::new();
    }
    let text = js::str_of(f.get("value"));
    code_spans(&text)
        .iter()
        .filter_map(|(a, b)| match read(part, text.get(a + 1..b - 1).unwrap_or(""), vals) {
            Some(Read::Field(i)) => Some(i),
            _ => None,
        })
        .collect()
}

/// `inCircle(part, f)`: does this property use itself, straight or through others? `f` is the property's place.
pub fn in_circle(part: &Value, f: usize, vals: &OMap<f64>) -> bool {
    let list = fields(part);
    let Some(fv) = list.get(f) else { return false };
    let mut todo = refs_of(part, fv, vals);
    let mut seen: HashSet<usize> = HashSet::new();
    while let Some(g) = todo.pop() {
        if g == f {
            return true;
        }
        if !seen.insert(g) {
            continue;
        }
        if let Some(gv) = list.get(g) {
            todo.extend(refs_of(part, gv, vals));
        }
    }
    false
}

fn plain_value(f: &Value) -> String {
    if f.get("kind").and_then(Value::as_str) == Some("yesno") {
        t(if jv::truthy(f.get("value")) { "pprops.yes" } else { "pprops.no" }, &[])
    } else {
        js::string_of(f.get("value"))
    }
}

struct Work<'a> {
    part: &'a Value,
    vals: OMap<f64>,
    memo: std::cell::RefCell<HashMap<usize, String>>,
}

impl Work<'_> {
    fn go(&self, i: usize, depth: usize) -> String {
        let Some(f) = fields(self.part).get(i) else { return String::new() };
        if f.get("kind").and_then(Value::as_str) != Some("formula") {
            return plain_value(f);
        }
        if let Some(m) = self.memo.borrow().get(&i) {
            return m.clone();
        }
        if depth > MAX_DEPTH || in_circle(self.part, i, &self.vals) {
            let w = t("pprops.circle", &[]);
            self.memo.borrow_mut().insert(i, w.clone());
            return w;
        }
        let text = js::str_of(f.get("value"));
        let part = self.part;
        let units = part.get("sizeUnits");
        let mut lookup = |inside: &str| -> Option<String> {
            match read(part, inside, &self.vals)? {
                Read::Param(p) => param_text(part, &p, units, Some(&self.vals)),
                Read::Number(n) => Some(figure(n)),
                Read::Field(g) => Some(self.go(g, depth + 1)),
            }
        };
        let out = js::slice16(&fill_codes(&text, &mut lookup), MAX_OUT);
        self.memo.borrow_mut().insert(i, out.clone());
        out
    }
}

/// `valueTextOf(part, field)`: a property's value as words; `field` is its place in `part.props.fields`.
pub fn value_text_of(part: &Value, field: usize) -> String {
    let w = Work { part, vals: param_values(part), memo: std::cell::RefCell::new(HashMap::new()) };
    w.go(field, 0)
}

/// `partLookup(part, units)`: the lookup for the codes a drawing takes from the part: `prop:Name` and `param:name`.
pub fn part_lookup<'a>(part: &'a Value, units: Option<&'a Value>) -> impl FnMut(&str) -> Option<String> + 'a {
    let mut vals: Option<OMap<f64>> = None;
    move |inside: &str| {
        let s = js::trim(inside);
        if let Some(rest) = s.strip_prefix("prop:") {
            return by_name(part, rest).map(|i| value_text_of(part, i));
        }
        if let Some(rest) = s.strip_prefix("param:") {
            let v = vals.get_or_insert_with(|| param_values(part));
            let mm = serde_json::json!({ "unit": "mm" });
            return param_text(part, js::trim(rest), Some(units.filter(|u| jv::truthy(Some(u))).unwrap_or(&mm)), Some(v));
        }
        None
    }
}
