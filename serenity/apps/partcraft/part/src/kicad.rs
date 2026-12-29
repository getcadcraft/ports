//! kicad.js (0.17.0) — a KiCad board (`.kicad_pcb`) as PartCraft reads it: the S-expression reader (`parse_sexp`), the height
//! guess from a reference letter, a footprint's `(model …)` block (`read_model`), a model point placed on the board
//! (`model_point`) and the arc through three points (`three_point`). Units are mm. The board's outline / footprint reader
//! (`readBoard`), `boardPart`, `boxPart`, `addLayers` and `importKicad` stand on kicad-layers.js and the sketch/part writers
//! and are not here.

use crate::js;
use crate::jv;
use serde_json::{Map, Value};

/// `new KicadError(message)`'s message.
pub type KicadError = String;

/// The tokenizer's text of a parsed node's head: a plain atom is its string, a quoted string `{ s }` its `s`.
fn txt(x: Option<&Value>) -> Option<&Value> {
    match x {
        Some(Value::Object(o)) => o.get("s"),
        other => other,
    }
}

fn is_ws(c: char) -> bool {
    js::is_ws(c)
}

/// S-expression tokens → nested arrays. Strings in quotes become `{ s }`.
pub fn parse_sexp(text: &str) -> Result<Value, KicadError> {
    let src: Vec<char> = text.strip_prefix('\u{feff}').unwrap_or(text).chars().collect();
    let n = src.len();
    let mut i = 0;
    // the open lists, innermost last; a finished list is pushed into its parent
    let mut stack: Vec<Vec<Value>> = vec![Vec::new()];
    while i < n {
        let c = src[i];
        if c == '(' {
            stack.push(Vec::new());
            i += 1;
            if stack.len() > 200 {
                return Err("nested too deeply".into());
            }
        } else if c == ')' {
            if stack.len() < 2 {
                return Err("unbalanced \")\"".into());
            }
            let done = stack.pop().unwrap_or_default();
            if let Some(top) = stack.last_mut() {
                top.push(Value::Array(done));
            }
            i += 1;
        } else if c == '"' {
            let mut s = String::new();
            i += 1;
            while i < n && src[i] != '"' {
                if src[i] == '\\' && i + 1 < n {
                    i += 1;
                    if src[i] == 'n' {
                        s.push('\n');
                    } else {
                        s.push(src[i]);
                    }
                } else {
                    s.push(src[i]);
                }
                i += 1;
            }
            if i >= n {
                return Err("unterminated string".into());
            }
            i += 1;
            let mut m = Map::new();
            m.insert("s".into(), Value::String(s));
            if let Some(top) = stack.last_mut() {
                top.push(Value::Object(m));
            }
        } else if is_ws(c) {
            i += 1;
        } else {
            let mut j = i;
            while j < n && !(is_ws(src[j]) || src[j] == '(' || src[j] == ')' || src[j] == '"') {
                j += 1;
            }
            let atom: String = src[i..j].iter().collect();
            if let Some(top) = stack.last_mut() {
                top.push(Value::String(atom));
            }
            i = j;
        }
    }
    if stack.len() != 1 {
        return Err("unbalanced \"(\"".into());
    }
    Ok(Value::Array(stack.pop().unwrap_or_default()))
}

/// `parseFloat(s)` for a string (NaN when it starts with no number).
pub fn parse_float(s: &str) -> f64 {
    let t = js::trim_start(s);
    let b: Vec<char> = t.chars().collect();
    let mut i = 0;
    if i < b.len() && (b[i] == '+' || b[i] == '-') {
        i += 1;
    }
    let neg = b.first() == Some(&'-');
    let rest: String = b[i..].iter().take(8).collect();
    if rest.starts_with("Infinity") {
        return if neg { f64::NEG_INFINITY } else { f64::INFINITY };
    }
    let d0 = i;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    let mut digits = i - d0;
    if i < b.len() && b[i] == '.' {
        let mut k = i + 1;
        while k < b.len() && b[k].is_ascii_digit() {
            k += 1;
        }
        digits += k - i - 1;
        if digits > 0 {
            i = k;
        }
    }
    if digits == 0 {
        return f64::NAN;
    }
    if i < b.len() && (b[i] == 'e' || b[i] == 'E') {
        let mut k = i + 1;
        if k < b.len() && (b[k] == '+' || b[k] == '-') {
            k += 1;
        }
        let e0 = k;
        while k < b.len() && b[k].is_ascii_digit() {
            k += 1;
        }
        if k > e0 {
            i = k;
        }
    }
    let lit: String = b[..i].iter().collect();
    let lit = lit.strip_prefix('+').unwrap_or(&lit);
    let lit = if lit.starts_with('.') {
        format!("0{lit}")
    } else if lit.starts_with("-.") {
        format!("-0{}", &lit[1..])
    } else {
        lit.to_string()
    };
    let lit = lit.replace(".e", ".0e").replace(".E", ".0E");
    let lit = if lit.ends_with('.') { format!("{lit}0") } else { lit };
    lit.parse::<f64>().unwrap_or(f64::NAN)
}

/// `num(x, d)`: the number a node reads as, else `d`.
fn num(x: Option<&Value>, d: f64) -> f64 {
    let v = match txt(x) {
        Some(Value::String(s)) => parse_float(s),
        Some(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
        // parseFloat(String(array)) / of an object: an array of one atom reads as that atom's text; keep it simple and exact
        Some(Value::Array(a)) => parse_float(&array_text(a)),
        Some(Value::Bool(_) | Value::Null) | Some(Value::Object(_)) | None => f64::NAN,
    };
    if v.is_finite() { v } else { d }
}

/// `String(array)` of parsed nodes: elements joined by ",", a quoted string is "[object Object]".
fn array_text(a: &[Value]) -> String {
    a.iter()
        .map(|x| match x {
            Value::String(s) => s.clone(),
            Value::Array(b) => array_text(b),
            _ => "[object Object]".to_string(),
        })
        .collect::<Vec<_>>()
        .join(",")
}

fn rad(deg: f64) -> f64 {
    deg * std::f64::consts::PI / 180.0
}

/// Height guesses by reference letters (mm). Placeholders: the person edits them.
pub fn guess_height(reference: &str) -> f64 {
    // `String(ref).replace(/[^A-Za-z].*$/, '')`: the leftmost non-letter from which no line terminator follows to the end
    let cs: Vec<char> = reference.chars().collect();
    let term = |c: char| matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}');
    let end = (0..cs.len()).find(|&p| !cs[p].is_ascii_alphabetic() && !cs[p + 1..].iter().any(|&c| term(c))).unwrap_or(cs.len());
    let letters = cs[..end].iter().collect::<String>().to_uppercase();
    let l = letters.as_str();
    let is_ic = l == "U" || l == "IC" || (l.starts_with("IC") && l[2..].chars().all(|c| c.is_ascii_digit()));
    if matches!(l, "R" | "RN" | "FB" | "F" | "D" | "LED") {
        1.0
    } else if matches!(l, "C" | "CP" | "L" | "Q" | "TP" | "Y" | "X") {
        2.5
    } else if is_ic {
        2.0
    } else if matches!(l, "J" | "P" | "CN" | "USB" | "JP") {
        8.0
    } else if matches!(l, "SW" | "S" | "BT" | "K" | "RV" | "RLY") {
        6.0
    } else {
        3.0
    }
}

/// The nodes of `node` that are lists whose head reads as `key`.
fn kids<'a>(node: &'a [Value], key: &str) -> Vec<&'a Vec<Value>> {
    node.iter()
        .filter_map(|x| match x {
            Value::Array(a) if matches!(txt(a.first()), Some(Value::String(s)) if s == key) => Some(a),
            _ => None,
        })
        .collect()
}
fn kid<'a>(node: &'a [Value], key: &str) -> Option<&'a Vec<Value>> {
    kids(node, key).into_iter().next()
}

/// A footprint's model block: path, offset (mm), scale, rotate (degrees) and whether it is hidden.
#[derive(Debug, Clone, PartialEq)]
pub struct KicadModel {
    pub path: String,
    pub offset: [f64; 3],
    pub scale: [f64; 3],
    pub rotate: [f64; 3],
    pub hidden: bool,
}

/// `String(txt(x) || '')` for the model path: a string atom, else '' (a nested list reads as its text).
fn path_text(x: Option<&Value>) -> String {
    match txt(x) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(a)) if !a.is_empty() => array_text(a),
        Some(Value::Array(_)) => String::new(),
        _ => String::new(),
    }
}

/// A footprint's `(model "path" (offset (xyz x y z)) (scale (xyz …)) (rotate (xyz …)))` block. The older `(at (xyz …))` is in
/// inches, `offset` in mm. None when it names no path.
pub fn read_model(m: &[Value]) -> Option<KicadModel> {
    let path = path_text(m.get(1));
    if path.is_empty() {
        return None;
    }
    let v3 = |key: &str, d: [f64; 3]| -> Option<[f64; 3]> {
        let holder = kid(m, key)?;
        let n = kid(holder, "xyz")?;
        Some([num(n.get(1), d[0]), num(n.get(2), d[1]), num(n.get(3), d[2])])
    };
    let inch = kid(m, "offset").is_none() && kid(m, "at").is_some();
    let off = v3("offset", [0.0; 3]).unwrap_or_else(|| {
        if inch {
            let a = v3("at", [0.0; 3]).unwrap_or([0.0; 3]);
            [a[0] * 25.4, a[1] * 25.4, a[2] * 25.4]
        } else {
            [0.0; 3]
        }
    });
    let hidden = m.iter().any(|x| match x {
        Value::String(s) => s == "hide",
        Value::Array(a) => {
            matches!(txt(a.first()), Some(Value::String(s)) if s == "hide") && !matches!(txt(a.get(1)), Some(Value::String(s)) if s == "no")
        }
        _ => false,
    });
    Some(KicadModel {
        path,
        offset: off,
        scale: v3("scale", [1.0; 3]).unwrap_or([1.0; 3]),
        rotate: v3("rotate", [0.0; 3]).unwrap_or([0.0; 3]),
        hidden,
    })
}

/// The footprint a model hangs on: its board position (file frame, Y down), angle in degrees and side ('B' = back).
#[derive(Debug, Clone, PartialEq)]
pub struct KicadPart {
    pub at: [f64; 2],
    pub rot: f64,
    pub back: bool,
}

/// A model point (the model file's mm, Z up) → a board point [x, y, z] (mm, Y up, z up from the top face).
pub fn model_point(part: &KicadPart, m: &KicadModel, thickness: f64, p: [f64; 3]) -> [f64; 3] {
    let (mut x, mut y, mut z) = (p[0] * m.scale[0], p[1] * m.scale[1], p[2] * m.scale[2]);
    let [ax, ay, az] = m.rotate.map(|d| -rad(d));
    (y, z) = (y * js::cos(ax) - z * js::sin(ax), y * js::sin(ax) + z * js::cos(ax));
    (z, x) = (z * js::cos(ay) - x * js::sin(ay), z * js::sin(ay) + x * js::cos(ay));
    (x, y) = (x * js::cos(az) - y * js::sin(az), x * js::sin(az) + y * js::cos(az));
    x += m.offset[0];
    y += m.offset[1];
    z += m.offset[2];
    if part.back {
        y = -y;
        z = -z;
    }
    let a = rad(part.rot);
    [
        part.at[0] + x * js::cos(a) - y * js::sin(a),
        -part.at[1] + x * js::sin(a) + y * js::cos(a),
        (if part.back { -thickness } else { 0.0 }) + z,
    ]
}

/// The arc through three points: (centre, radius, start angle, signed sweep), None for collinear points.
pub fn three_point(a: [f64; 2], m: [f64; 2], b: [f64; 2]) -> Option<([f64; 2], f64, f64, f64)> {
    let d = 2.0 * (a[0] * (m[1] - b[1]) + m[0] * (b[1] - a[1]) + b[0] * (a[1] - m[1]));
    if js::abs(d) < 1e-12 {
        return None;
    }
    let f = |p: [f64; 2]| p[0] * p[0] + p[1] * p[1];
    let cx = (f(a) * (m[1] - b[1]) + f(m) * (b[1] - a[1]) + f(b) * (a[1] - m[1])) / d;
    let cy = (f(a) * (b[0] - m[0]) + f(m) * (a[0] - b[0]) + f(b) * (m[0] - a[0])) / d;
    let r = js::hypot2(a[0] - cx, a[1] - cy);
    let ang = |p: [f64; 2]| js::atan2(p[1] - cy, p[0] - cx);
    let (a0, am, a1) = (ang(a), ang(m), ang(b));
    let tau = 2.0 * std::f64::consts::PI;
    let wrap = |v: f64| ((v % tau) + tau) % tau;
    let (ccw, mid) = (wrap(a1 - a0), wrap(am - a0));
    Some(([cx, cy], r, a0, if mid <= ccw { ccw } else { ccw - tau }))
}
