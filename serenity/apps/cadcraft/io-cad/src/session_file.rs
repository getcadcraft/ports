//! session-file.js (CadCraft 0.17.0, FX.840): what is "current" when a drawing is saved comes back when it is opened.
//!
//! The current layer travels in the file's own header; what no header variable holds goes in an unused block CADCRAFT_SESSION
//! whose POINTs carry one JSON text as CADCRAFT xdata ("CCSESSION:<n>:<230 characters>"). [`clean_session`] (untrusted data),
//! [`session_payload`], [`session_from_payload`], [`is_session_block`], [`apply_session`].
//!
//! The Rust document's `current` has no text style, no REVCLOUD choice and no current dimension style name (doc.js keeps them as
//! `doc.current.textStyle`, `.revcloud`, `.dimstyle`): [`SessionExtra`] carries them in to `session_payload`, and `apply_session`
//! gives the two it cannot put anywhere back in [`SessionRest`].
#![allow(clippy::arithmetic_side_effects)]

use cc_cad::doc::Doc;
use cc_cad::entity::{Color, Obj, num};
use cc_cad::js;
use cc_cad_geom::geom::js_keys;
use serde_json::Value;

use crate::jsv::{from_json_map, to_json};
use crate::props::{cc_dim_from, cc_dim_items};

fn dyn_obj(o: &Obj) -> cc_io_dwg::Obj {
    match from_json_map(o) {
        cc_io_dwg::V::Obj(d) => d,
        _ => cc_io_dwg::Obj::new(),
    }
}
fn json_obj(d: cc_io_dwg::Obj) -> Obj {
    match to_json(&cc_io_dwg::V::Obj(d)) {
        Value::Object(m) => m,
        _ => Obj::new(),
    }
}
/// `ccDimItems(st)`.
fn dim_items(st: &Obj) -> Vec<String> {
    cc_dim_items(Some(&dyn_obj(st)), false)
}
/// `ccDimFrom(strs, st)` on a JSON settings object.
fn dim_from(strs: &[String], st: &mut Obj) {
    let mut d = dyn_obj(st);
    cc_dim_from(strs, &mut d);
    *st = json_obj(d);
}

pub const SESSION_BLOCK: &str = "CADCRAFT_SESSION";
const PAYLOAD: &str = "cadcraft-session";
const CHUNK: usize = 230;
const MAX_TEXT: usize = 400_000;

/// `isSessionBlock(name)`.
pub fn is_session_block(name: &str) -> bool {
    name.to_uppercase() == SESSION_BLOCK
}

fn bad(s: &str) -> bool {
    s.chars().any(|c| matches!(c, '<' | '>' | '/' | '\\' | '"' | ':' | ';' | '?' | '*' | '|' | '=' | '`') || (c as u32) < 0x20)
}
/// `nameOf(s)`: a trimmed non-empty string of at most 255 UTF-16 units without the characters a name may not have.
fn name_of(v: Option<&Value>) -> Option<String> {
    let s = v?.as_str()?;
    let t = js::trim(s);
    if !t.is_empty() && t.encode_utf16().count() <= 255 && !bad(t) { Some(t.to_string()) } else { None }
}
fn is_int(v: Option<&Value>) -> Option<f64> {
    v.and_then(Value::as_f64).filter(|x| x.fract() == 0.0 && x.is_finite())
}
fn is_hex6(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 7 && b.first() == Some(&b'#') && b.iter().skip(1).all(u8::is_ascii_hexdigit)
}

/// `cleanSession(o)`: the object worth keeping (the file is untrusted): known keys, values of the right kind; None when empty.
pub fn clean_session(o: &Value) -> Option<Obj> {
    let o = o.as_object()?;
    let mut out = Obj::new();
    match o.get("color") {
        Some(c) if is_int(Some(c)).is_some_and(|x| (0.0..=257.0).contains(&x)) => {
            out.insert("color".into(), c.clone());
        }
        Some(Value::String(s)) if is_hex6(s) => {
            out.insert("color".into(), Value::String(s.to_lowercase()));
        }
        _ => {}
    }
    if let Some(lt) = name_of(o.get("lt")) {
        out.insert("lt".into(), Value::String(lt));
    }
    if let Some(l) = is_int(o.get("luprec")).filter(|x| (0.0..=8.0).contains(x)) {
        out.insert("luprec".into(), num(l));
    }
    if let Some(l) = js::finite(o.get("lw")).filter(|x| *x >= -3.0 && *x <= 2.11) {
        out.insert("lw".into(), num(l));
    }
    if let Some(ts) = name_of(o.get("textStyle")) {
        out.insert("textStyle".into(), Value::String(ts));
    }
    if let Some(h) = js::finite(o.get("textHeight")).filter(|x| *x > 0.0 && *x < 1e7) {
        out.insert("textHeight".into(), num(h));
    }
    if let Some(ly) = name_of(o.get("layer")) {
        out.insert("layer".into(), Value::String(ly));
    }
    if let Some(rc_in) = o.get("rc").and_then(Value::as_object) {
        let mut rc = Obj::new();
        if let Some(s @ ("a" | "f")) = rc_in.get("scale").and_then(Value::as_str) {
            rc.insert("scale".into(), Value::String(s.into()));
        }
        for k in ["arc", "paper"] {
            if let Some(v) = js::finite(rc_in.get(k)).filter(|v| *v > 0.0 && *v < 1e12) {
                rc.insert(k.into(), num(v));
            }
        }
        if !rc.is_empty() {
            out.insert("rc".into(), Value::Object(rc));
        }
    }
    if let Some(dim_in) = o.get("dim").and_then(Value::as_object) {
        let mut d = Obj::new();
        for n in js_keys(dim_in).into_iter().take(1000) {
            let Some(nm) = name_of(Some(&Value::String(n.clone()))) else { continue };
            let Some(strs) = dim_in.get(n).and_then(Value::as_array) else { continue };
            let ok = |s: &Value| {
                s.as_str().is_some_and(|s| s.encode_utf16().count() <= 400 && (s.starts_with("CCDIMST:") || !s.starts_with("CC")))
            };
            if strs.len() <= 64 && strs.iter().all(ok) {
                d.insert(nm, Value::Array(strs.clone()));
            }
        }
        if !d.is_empty() {
            out.insert("dim".into(), Value::Object(d));
        }
    }
    if out.is_empty() { None } else { Some(out) }
}

/// What the document does not keep itself (see the module note).
#[derive(Clone, Debug, Default)]
pub struct SessionExtra {
    /// `doc.current.textStyle`
    pub text_style: Option<String>,
    /// `doc.current.revcloud`
    pub revcloud: Option<Value>,
    /// `doc.current.dimstyle` (None: Standard)
    pub dimstyle: Option<String>,
}

/// `(doc.meta.lunits ?? 2) === 2`
fn lunits_is_2(doc: &Doc) -> bool {
    match doc.meta.get("lunits") {
        None | Some(Value::Null) => true,
        Some(v) => v.as_f64() == Some(2.0),
    }
}

fn is_standard(n: &str) -> bool {
    n.eq_ignore_ascii_case("standard")
}

/// dimstyles.js `standardSt(doc)`: Standard's settings, wherever they are right now (the live ones while Standard is current).
pub fn standard_st(doc: &Doc, current_dimstyle: Option<&str>) -> Obj {
    if is_standard(current_dimstyle.filter(|s| !s.is_empty()).unwrap_or("Standard")) {
        doc.current.dim.clone()
    } else {
        doc.dim_styles.get(&"Standard".to_string()).cloned().unwrap_or_else(cc_cad::doc::dim_defaults)
    }
}

/// JSON.stringify's text with everything outside 0x20…0x7e written as \uXXXX (UTF-16 units).
fn ascii_json(v: &Value) -> String {
    let text = js::json_stringify(v);
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if (' '..='~').contains(&c) {
            out.push(c);
        } else {
            let mut b = [0u16; 2];
            for u in c.encode_utf16(&mut b) {
                out.push_str(&format!("\\u{u:04x}"));
            }
        }
    }
    out
}

/// `sessionPayload(doc)`: the POINT texts (one string each, as `[string]`) that carry the session, or None when there is nothing.
pub fn session_payload(doc: &Doc, extra: &SessionExtra) -> Option<Vec<Vec<String>>> {
    let cur = &doc.current;
    let mut o = Obj::new();
    match &cur.color {
        Color::Null => {}
        c => {
            o.insert("color".into(), c.to_value());
        }
    }
    if let Some(lt) = cur.linetype.as_ref().filter(|s| !s.is_empty()) {
        o.insert("lt".into(), Value::String(lt.clone()));
    }
    if let Some(lp) = is_int(doc.meta.get("luprec")).filter(|x| (0.0..=8.0).contains(x))
        && lunits_is_2(doc)
    {
        o.insert("luprec".into(), num(lp));
    }
    if let Some(lw) = cur.lineweight.filter(|x| x.is_finite()) {
        o.insert("lw".into(), num(lw));
    }
    if let Some(ts) = extra.text_style.as_ref().filter(|s| !s.is_empty() && !is_standard(s)) {
        o.insert("textStyle".into(), Value::String(ts.clone()));
    }
    if cur.text_height.is_finite() && cur.text_height != 2.5 {
        o.insert("textHeight".into(), num(cur.text_height));
    }
    if let Some(rc) = extra.revcloud.as_ref().filter(|v| js::truthy(Some(v))) {
        o.insert("rc".into(), rc.clone());
    }
    let mut dim = Obj::new();
    let std = dim_items(&standard_st(doc, extra.dimstyle.as_deref()));
    if !std.is_empty() {
        dim.insert("Standard".into(), Value::Array(std.into_iter().map(Value::String).collect()));
    }
    for (n, st) in doc.dim_styles.iter() {
        if is_standard(n) {
            continue;
        }
        let s = dim_items(st);
        if !s.is_empty() {
            dim.insert(n.clone(), Value::Array(s.into_iter().map(Value::String).collect()));
        }
    }
    if !dim.is_empty() {
        o.insert("dim".into(), Value::Object(dim));
    }
    let clean = clean_session(&Value::Object(o))?;
    let mut top = Obj::new();
    top.insert("format".into(), PAYLOAD.into());
    top.insert("version".into(), 1.into());
    top.insert("state".into(), Value::Object(clean));
    let text: Vec<u16> = ascii_json(&Value::Object(top)).encode_utf16().collect();
    let mut points = Vec::new();
    for chunk in text.chunks(CHUNK) {
        points.push(vec![format!("CCSESSION:{}:{}", points.len() + 1, String::from_utf16_lossy(chunk))]);
    }
    Some(points)
}

/// `sessionFromPayload(ents)`: the session an entity list (POINTs with `cc` xdata strings) carries, cleaned, or None.
pub fn session_from_payload(ents: &[Value]) -> Option<Obj> {
    let mut parts: Vec<(f64, String)> = Vec::new();
    for e in ents {
        let s = match e.get("cc").and_then(Value::as_array).and_then(|a| a.first()) {
            Some(v) => js::to_js_string(v),
            None => String::new(),
        };
        let Some(rest) = s.strip_prefix("CCSESSION:") else { continue };
        let digits: usize = rest.bytes().take_while(u8::is_ascii_digit).count();
        if !(1..=7).contains(&digits) || rest.as_bytes().get(digits) != Some(&b':') {
            continue;
        }
        let n: f64 = rest.get(..digits).and_then(|d| d.parse().ok()).unwrap_or(0.0);
        parts.push((n, rest.get(digits + 1..).unwrap_or("").to_string()));
    }
    if parts.is_empty() {
        return None;
    }
    parts.sort_by(|a, b| a.0.total_cmp(&b.0));
    let text: String = parts.into_iter().map(|p| p.1).collect();
    if text.encode_utf16().count() > MAX_TEXT {
        return None;
    }
    let o: Value = serde_json::from_str(&text).ok()?;
    if o.get("format") == Some(&Value::String(PAYLOAD.into())) && o.get("version").and_then(Value::as_f64) == Some(1.0) {
        clean_session(o.get("state")?)
    } else {
        None
    }
}

/// The parts of a session `apply_session` could not put on the document: the text style (the file's own spelling of an existing
/// style) and the REVCLOUD choice.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SessionRest {
    pub text_style: Option<String>,
    pub revcloud: Option<Value>,
}

/// `applySession(doc, s, headerLayer)`: put the saved "current" values on a document just loaded (after its layers, text styles and
/// dimension styles are in). `header_layer`: the file's own current layer when it names a layer the file has; `current_dimstyle`:
/// the current dimension style's name (None: Standard).
pub fn apply_session(doc: &mut Doc, s: Option<&Obj>, header_layer: Option<&str>, current_dimstyle: Option<&str>) -> SessionRest {
    let layer_name = |doc: &Doc, n: Option<&str>| -> Option<String> {
        let u = n?.to_uppercase();
        doc.layers.keys().find(|k| k.to_uppercase() == u).cloned()
    };
    let ly = layer_name(doc, header_layer).or_else(|| layer_name(doc, s.and_then(|s| s.get("layer")).and_then(Value::as_str)));
    if let Some(l) = ly {
        doc.current.layer = l;
    }
    doc.current.color = Color::Null;
    let mut rest = SessionRest::default();
    let Some(s) = s else { return rest };
    if let Some(c) = s.get("color").and_then(Color::from_value) {
        doc.current.color = c;
    }
    if let Some(lt) = s.get("lt").and_then(Value::as_str).filter(|x| !x.is_empty()) {
        doc.current.linetype = Some(lt.to_string());
    }
    if let Some(lw) = s.get("lw").and_then(Value::as_f64) {
        doc.current.lineweight = Some(lw);
    }
    if let Some(lp) = s.get("luprec")
        && lunits_is_2(doc)
    {
        doc.meta.insert("luprec".into(), lp.clone());
    }
    if let Some(ts) = s.get("textStyle").and_then(Value::as_str) {
        let u = ts.to_uppercase();
        rest.text_style = doc.text_styles.keys().filter(|k| k.to_uppercase() == u).last().cloned();
    }
    if let Some(h) = s.get("textHeight").and_then(Value::as_f64).filter(|h| *h != 0.0) {
        doc.current.text_height = h;
    }
    if let Some(rc) = s.get("rc") {
        rest.revcloud = Some(rc.clone());
    }
    if let Some(dim) = s.get("dim").and_then(Value::as_object) {
        let cur_name = current_dimstyle.filter(|x| !x.is_empty()).unwrap_or("Standard").to_uppercase();
        for n in js_keys(dim) {
            let key = n.to_uppercase();
            let strs: Vec<String> =
                dim.get(n).and_then(Value::as_array).map(|a| a.iter().map(js::to_js_string).collect()).unwrap_or_default();
            let own = doc.dim_styles.keys().find(|k| k.to_uppercase() == key).cloned();
            if let Some(own) = own
                && let Some(st) = doc.dim_styles.get_mut(&own)
            {
                dim_from(&strs, st);
            }
            if key == cur_name {
                dim_from(&strs, &mut doc.current.dim);
            }
        }
    }
    rest
}
