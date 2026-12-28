//! layer-xdata.js (CadCraft 0.17.0, MW.1344): what a picture from a layered picture file keeps in a DWG or DXF, beside IMAGE's own
//! fields: CadCraft's extra data, one or more strings "CCLYR:<piece>" which joined are the URL-encoded JSON of the layer's name, blend
//! mode, visibility, group names and place in the page. IMAGE's fade is a whole number, so the exact one rides too.
#![allow(clippy::arithmetic_side_effects)]

use cc_cad::entity::{Obj, num};
use cc_cad::js;
use serde_json::Value;

const PIECE: usize = 240;

/// `layerRows(layer, fade)`: the extended-data rows `[1000, "CCLYR:<piece>"]` that carry a layer (and a fade that is not whole).
pub fn layer_rows(layer: &Obj, fade: Option<f64>) -> Vec<(i64, String)> {
    let mut o = layer.clone();
    if let Some(f) = fade.filter(|f| *f != 0.0 && !f.is_nan() && *f != f.trunc()) {
        o.insert("fade".into(), num(f));
    }
    let s = js::encode_uri_component(&js::json_stringify(&Value::Object(o)));
    s.as_bytes().chunks(PIECE).map(|c| (1000, format!("CCLYR:{}", String::from_utf8_lossy(c)))).collect()
}

fn text(v: &Value) -> Option<&str> {
    v.as_str().filter(|s| s.encode_utf16().count() <= 300)
}

/// `readLayerRows(strings, fileFade)`: the strings of CadCraft's extra data → the picture fields to merge (empty when there are none or
/// they cannot be read).
pub fn read_layer_rows(strings: &[String], file_fade: f64) -> Obj {
    let s: String = strings.iter().filter_map(|v| v.strip_prefix("CCLYR:")).collect();
    let mut out = Obj::new();
    if s.is_empty() {
        return out;
    }
    let Some(j) = js::decode_uri_component(&s).and_then(|t| serde_json::from_str::<Value>(&t).ok()) else { return out };
    if !(j.is_object() || j.is_array()) {
        return out;
    }
    if let Some(t) = j.get("lname").and_then(text) {
        out.insert("lname".into(), t.into());
    }
    if let Some(t) = j.get("blend").and_then(text)
        && (3..=20).contains(&t.len())
        && t.bytes().all(|c| c.is_ascii_lowercase() || c == b'-')
    {
        out.insert("blend".into(), t.into());
    }
    if j.get("hidden") == Some(&Value::Bool(true)) {
        out.insert("hidden".into(), true.into());
    }
    if let Some(g) = j.get("lgroups").and_then(Value::as_array)
        && g.len() <= 32
        && g.iter().all(|x| text(x).is_some())
    {
        out.insert("lgroups".into(), Value::Array(g.clone()));
    }
    if let Some(c) = j.get("canvas").and_then(Value::as_array)
        && c.len() == 4
        && c.iter().all(|x| x.as_f64().is_some_and(f64::is_finite))
    {
        out.insert("canvas".into(), Value::Array(c.clone()));
    }
    if let Some(f) = j.get("fade").and_then(Value::as_f64).filter(|f| f.is_finite())
        && f.trunc() == js::int32(file_fade)
        && f > 0.0
        && f <= 100.0
    {
        out.insert("fade".into(), num(f));
    }
    out
}
