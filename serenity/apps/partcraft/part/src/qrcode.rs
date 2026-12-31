//! qrcode.js (0.17.0, 0.15 MW.648): the QR code feature's data. The solid is built by qrcode-mesh.js (not here).
//!
//!   qrcode { plane: PlaneRef (a flat face or a plane), at: [u, v] (the code's centre), angle (degrees, counter-clockwise seen
//!            from outside), text (may name a parameter or a property of the part in braces, {Serial}; filled in when the part
//!            is built), ecc 'L'|'M'|'Q'|'H', size (mm, side of the whole square, the quiet border included when on), depth
//!            (mm), op 'add' (the dark squares stand up) | 'cut' (they are sunk), quiet (keep 4 blank squares all round,
//!            inside size), nozzle (line width, mm), lines (least lines the printer lays in one square) }
//!
//! A square narrower than nozzle × lines is refused: the printer could not make it.
//!
//! The encoder (qr-encode.js) lives in `cc_cad_geom::qrencode`; `cc-part` may not depend on it (both are layer 2: `cargo xtask
//! layers` refuses the edge), so the facts, the problem check and the rectangles take it as a [`QrEncoder`] the caller gives
//! (the layer above that holds both crates passes `qrencode::encode_qr`, `max_bytes` and `runs_of`).
//! `registerParamField` (the table of parameter fields of params-part.js, not ported) is the constant [`PARAM_FIELDS`].

use crate::i18n::{F, t};
use crate::js;
use crate::jv;
use crate::part_props::fields_of;
use crate::prop_codes::{param_values, value_text_of};
use serde_json::{Value, json};

pub const QR_ECC: [&str; 4] = ["L", "M", "Q", "H"];
pub const QR_OPS: [&str; 2] = ["add", "cut"];
/// Blank squares of a quiet border (the QR standard's quiet zone).
pub const QR_QUIET: usize = 4;
pub const QR_TEXT_MAX: usize = 1000;
/// The qr-encode.js `MAX_VERSION`.
pub const MAX_VERSION: usize = 10;
/// `registerParamField('qrcode', field, { kind, min, max })`: the fields of a QR code a parameter may drive.
pub const PARAM_FIELDS: [(&str, &str, f64, f64); 3] =
    [("size", "length", 0.1, 1e4), ("depth", "length", 1e-3, 1e3), ("angle", "angle", -3600.0, 3600.0)];

/// What `encodeQr(text, { ecc })` answers: `ok` with the code, or `max` bytes that fit at this level.
#[derive(Clone, Debug, Default)]
pub struct Qr {
    pub ok: bool,
    pub max: usize,
    pub version: usize,
    /// Squares a side.
    pub size: usize,
    /// Bytes of the text.
    pub bytes: usize,
    /// Row-major, 1 = dark.
    pub modules: Vec<u8>,
}

/// One run of dark squares in a row (`runsOf`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Run {
    pub x: usize,
    pub y: usize,
    pub w: usize,
}

/// The encoder the caller gives.
pub trait QrEncoder {
    /// `encodeQr(text, { ecc })`.
    fn encode(&self, text: &str, ecc: &str) -> Qr;
    /// `maxBytes(MAX_VERSION, ecc)`.
    fn max_bytes(&self, ecc: &str) -> usize;
    /// `runsOf(modules, size)`.
    fn runs(&self, modules: &[u8], size: usize) -> Vec<Run>;
}

fn is_name_start(c: char) -> bool {
    c == '_' || (c.is_alphabetic() && !c.is_numeric())
}

/// The spans of `/\{([\p{L}_][^{}]{0,39})\}/gu`: (start, end) byte positions, braces included.
fn named_spans(s: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(open) = s.get(i..).and_then(|r| r.find('{')).map(|p| p + i) {
        let rest = s.get(open + 1..).unwrap_or("");
        let mut it = rest.char_indices();
        let first_ok = it.next().is_some_and(|(_, c)| is_name_start(c));
        if first_ok {
            let mut count = 0usize;
            let mut end = None;
            for (p, c) in it {
                if c == '}' {
                    end = Some(p);
                    break;
                }
                if c == '{' {
                    break;
                }
                count += 1;
            }
            if let Some(p) = end.filter(|_| count <= 39) {
                out.push((open, open + 1 + p + 1));
                i = open + 1 + p + 1;
                continue;
            }
        }
        i = open + 1;
    }
    out
}

/// `usesNames(text)`.
pub fn uses_names(text: &str) -> bool {
    !named_spans(text).is_empty()
}

/// `codeNamesUsed(part)`: true when a code of the part takes words from a parameter or a property.
pub fn code_names_used(part: &Value) -> bool {
    jv::arr(part.get("features"))
        .iter()
        .any(|f| f.get("type").and_then(Value::as_str) == Some("qrcode") && uses_names(&js::string_of(f.get("text"))))
}

/// `qrcodeText(text, part)`: the text with each {name} replaced: a parameter's value first, else the part property of that
/// name (any case). → (text, the first name with no value).
pub fn qrcode_text(text: &str, part: &Value) -> (String, Option<String>) {
    let spans = named_spans(text);
    if spans.is_empty() {
        return (text.to_string(), None);
    }
    let vars = if jv::truthy(part.get("params")) { param_values(part) } else { crate::omap::OMap::new() };
    let mut missing: Option<String> = None;
    let mut out = String::new();
    let mut at = 0;
    for (a, b) in spans {
        out.push_str(text.get(at..a).unwrap_or(""));
        let name = text.get(a + 1..b - 1).unwrap_or("");
        let m = text.get(a..b).unwrap_or("");
        if let Some(v) = vars.get(name) {
            out.push_str(&js::num_str(js::prec_num(*v, 12)));
        } else {
            let lname = js::lower(name);
            let p = fields_of(part).iter().position(|x| js::lower(&js::str_of(x.get("name"))) == lname);
            let v = match p.and_then(|i| fields_of(part).get(i).map(|f| (i, f))) {
                None => String::new(),
                Some((i, f)) => match f.get("value") {
                    Some(Value::Bool(b)) => t(if *b { "qrcode.text.yes" } else { "qrcode.text.no" }, &[]),
                    _ if f.get("kind").and_then(Value::as_str) == Some("formula") => value_text_of(part, i),
                    other => js::string_of(other),
                },
            };
            if v.is_empty() {
                if missing.is_none() {
                    missing = Some(name.to_string());
                }
                out.push_str(m);
            } else {
                out.push_str(&v);
            }
        }
        at = b;
    }
    out.push_str(text.get(at..).unwrap_or(""));
    (out, missing)
}

fn r3(v: f64) -> String {
    js::num_str(js::fixed_num(v, 3))
}
fn utf8_len(s: &str) -> usize {
    s.len()
}
fn num_of(f: &Value, k: &str) -> f64 {
    jv::as_num(f.get(k)).unwrap_or(f64::NAN)
}

/// `qrcodeFacts(f)`: what the numbers make: `{ version, modules (squares a side), across, square (mm), least (mm), minSize
/// (mm), bytes }` or `{ tooLong: max bytes, bytes }`.
pub fn qrcode_facts(f: &Value, enc: &dyn QrEncoder) -> Value {
    let text = js::str_of(f.get("text"));
    let q = enc.encode(&text, &js::str_of(f.get("ecc")));
    facts_of(f, &q)
}
fn facts_of(f: &Value, q: &Qr) -> Value {
    let text = js::str_of(f.get("text"));
    if !q.ok {
        return json!({ "tooLong": q.max, "bytes": utf8_len(&text) });
    }
    let across = js::f(q.size) + if jv::truthy(f.get("quiet")) { js::f(2 * QR_QUIET) } else { 0.0 };
    let least = num_of(f, "nozzle") * num_of(f, "lines");
    json!({
        "version": q.version, "modules": q.size, "across": across, "square": jv::num(num_of(f, "size") / across),
        "least": jv::num(least), "minSize": jv::num(across * least), "bytes": q.bytes
    })
}

/// A problem: the language key and its values.
#[derive(Clone, Debug, PartialEq)]
pub struct Problem {
    pub key: &'static str,
    pub vars: Vec<(&'static str, Value)>,
}
impl Problem {
    fn key(key: &'static str) -> Option<Problem> {
        Some(Problem { key, vars: vec![] })
    }
    /// The words (`t(key, vars)`).
    pub fn text(&self) -> String {
        let vars: Vec<(&str, F)> = self
            .vars
            .iter()
            .map(|(k, v)| (*k, if let Some(s) = v.as_str() { F::S(s.to_string()) } else { F::N(v.as_f64().unwrap_or(f64::NAN)) }))
            .collect();
        t(self.key, &vars)
    }
}

fn fin(v: Option<&Value>, lo: f64, hi: f64) -> bool {
    matches!(v, Some(Value::Number(n)) if n.as_f64().is_some_and(|x| x.is_finite() && x >= lo && x <= hi))
}
fn is_integer(v: Option<&Value>) -> bool {
    matches!(v, Some(Value::Number(n)) if n.as_f64().is_some_and(|x| x.is_finite() && x.fract() == 0.0))
}

/// `qrcodeProblem(f)`: the one thing wrong with the numbers, or none (the face and the wall are tested at build time).
pub fn qrcode_problem(f: &Value, enc: &dyn QrEncoder) -> Option<Problem> {
    let Some(text) = f.get("text").and_then(Value::as_str).filter(|s| !s.is_empty()) else { return Problem::key("qrcode.err.no_text") };
    let ecc = js::str_of(f.get("ecc"));
    let q = if js::len16(text) > QR_TEXT_MAX { None } else { Some(enc.encode(text, &ecc)) };
    let Some(q) = q.filter(|q| q.ok) else {
        return Some(Problem {
            key: "qrcode.err.too_long",
            vars: vec![("bytes", json!(utf8_len(text))), ("max", json!(enc.max_bytes(&ecc))), ("ecc", json!(ecc))],
        });
    };
    if !QR_ECC.contains(&ecc.as_str()) || !QR_OPS.contains(&js::str_of(f.get("op")).as_str()) {
        return Problem::key("qrcode.err.choice");
    }
    if !fin(f.get("size"), 0.1, 1e4) || !fin(f.get("depth"), 1e-3, 1e3) {
        return Problem::key("qrcode.err.positive");
    }
    let lines = num_of(f, "lines");
    if !fin(f.get("nozzle"), 0.01, 10.0) || !is_integer(f.get("lines")) || lines < 1.0 || lines > 10.0 {
        return Problem::key("qrcode.err.printer");
    }
    if !fin(f.get("angle"), -3600.0, 3600.0) {
        return Problem::key("qrcode.err.positive");
    }
    let facts = facts_of(f, &q);
    let square = num_of(&facts, "square");
    let least = num_of(&facts, "least");
    if square < least - 1e-9 {
        let min = num_of(&facts, "minSize");
        return Some(Problem {
            key: "qrcode.err.small",
            vars: vec![
                ("square", json!(r3(square))),
                ("least", json!(r3(least))),
                ("nozzle", json!(r3(num_of(f, "nozzle")))),
                ("lines", json!(lines)),
                ("size", json!(r3(f64::ceil(min * 100.0 - 1e-7) / 100.0))),
            ],
        });
    }
    None
}

/// `qrcodeRects(f, grow)`: the dark squares as rectangles [a0, b0, a1, b1] in mm round the code's centre, a to the right and
/// b up as a person reads it: one rectangle per run of dark squares in a row, each grown by `grow` so that squares which meet
/// only at a corner overlap and the solid stays one clean shell. (Empty when the text does not encode.)
pub fn qrcode_rects(f: &Value, grow: f64, enc: &dyn QrEncoder) -> Vec<[f64; 4]> {
    let q = enc.encode(&js::str_of(f.get("text")), &js::str_of(f.get("ecc")));
    if !q.ok {
        return Vec::new();
    }
    let facts = facts_of(f, &q);
    let m = num_of(&facts, "square");
    let h = js::f(q.size) * m / 2.0;
    enc.runs(&q.modules, q.size)
        .iter()
        .map(|r| {
            let (x, y, w) = (js::f(r.x), js::f(r.y), js::f(r.w));
            [-h + x * m - grow, h - (y + 1.0) * m - grow, -h + (x + w) * m + grow, h - y * m + grow]
        })
        .collect()
}

/// `readQrcode(f, g, c)`: read one qrcode from a file (untrusted) into `g`; `read_plane` is part.js's `c.readPlane`.
pub fn read_qrcode(f: &Value, g: &mut Value, read_plane: &mut dyn FnMut(&Value) -> Result<Value, String>) -> Result<(), String> {
    let name = js::str_of(g.get("name"));
    let bad = || Err(t("qrcode.file.bad", &[("name", F::S(name.clone()))]));
    let num = |v: Option<&Value>, lo: f64, hi: f64| fin(v, lo, hi);
    let text_ok = matches!(f.get("text"), Some(Value::String(s)) if js::len16(s) <= QR_TEXT_MAX);
    if !text_ok {
        return bad();
    }
    let at_ok = matches!(f.get("at"), Some(Value::Array(a)) if a.len() == 2 && a.iter().all(|v| num(Some(v), -1e9, 1e9)));
    if !(at_ok && num(f.get("angle"), -3600.0, 3600.0)) {
        return bad();
    }
    let ecc_ok = matches!(f.get("ecc").and_then(Value::as_str), Some(e) if QR_ECC.contains(&e));
    let op_ok = matches!(f.get("op").and_then(Value::as_str), Some(o) if QR_OPS.contains(&o));
    if !(ecc_ok && op_ok && f.get("quiet").is_some_and(Value::is_boolean)) {
        return bad();
    }
    let lines = num_of(f, "lines");
    if !(num(f.get("size"), 0.1, 1e4)
        && num(f.get("depth"), 1e-3, 1e3)
        && num(f.get("nozzle"), 0.01, 10.0)
        && is_integer(f.get("lines"))
        && (1.0..=10.0).contains(&lines))
    {
        return bad();
    }
    let plane = match read_plane(f.get("plane").unwrap_or(&Value::Null)) {
        Ok(p) => p,
        Err(e) => {
            return Err(t("qrcode.file.bad_plane", &[("name", F::S(name.clone())), ("problem", F::S(js::drop_final_dot(&e)))]));
        }
    };
    jv::set(g, "plane", plane);
    for k in ["at", "angle", "text", "ecc", "size", "depth", "op", "quiet", "nozzle", "lines"] {
        jv::set(g, k, f.get(k).cloned().unwrap_or(Value::Null));
    }
    Ok(())
}

/// `qrcodeDeps(f, nameFeatures)`: feature ids a qrcode depends on: the face it stands on.
pub fn qrcode_deps(f: &Value, name_features: &dyn Fn(&str) -> Vec<Value>) -> Vec<Value> {
    let plane = f.get("plane");
    if f.get("type").and_then(Value::as_str) != Some("qrcode") || plane.and_then(|p| p.get("kind")).and_then(Value::as_str) != Some("face")
    {
        return Vec::new();
    }
    let mut d: Vec<Value> = vec![plane.and_then(|p| p.get("feature")).cloned().unwrap_or(Value::Null)];
    if let Some(n) = plane.and_then(|p| p.get("name")).filter(|n| jv::truthy(Some(n))) {
        for x in name_features(&js::str_of(Some(n))) {
            if !d.contains(&x) {
                d.push(x);
            }
        }
    }
    d
}

/// `usesQrcode(part)`.
pub fn uses_qrcode(part: &Value) -> bool {
    jv::arr(part.get("features")).iter().any(|f| f.get("type").and_then(Value::as_str) == Some("qrcode"))
}
