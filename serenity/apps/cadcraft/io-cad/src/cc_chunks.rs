//! The text pieces a drawing file keeps a JSON record in: POINT entities whose first `cc` xdata string is
//! `<PREFIX><n>:<up to 230 characters>`. Shared by the guides, add-ons and laser files (`*-file.js`, CadCraft 0.17.0).
#![allow(clippy::arithmetic_side_effects)]

use cc_cad::js;
use serde_json::Value;

/// Characters of text in one piece.
pub(crate) const CHUNK: usize = 230;

/// `JSON.stringify` text with everything outside 0x20…0x7e written as a `\uXXXX` escape (UTF-16 units).
pub(crate) fn ascii_escape(text: &str) -> String {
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

/// The text cut into pieces of [`CHUNK`] UTF-16 units, each as `<prefix><n>:<piece>` (n from 1).
pub(crate) fn pieces(prefix: &str, text: &str) -> Vec<String> {
    let units: Vec<u16> = text.encode_utf16().collect();
    units.chunks(CHUNK).enumerate().map(|(i, c)| format!("{prefix}{}:{}", i + 1, String::from_utf16_lossy(c))).collect()
}

/// The pieces of one record in an entity list, in piece-number order: `/^<prefix>(\d{1,7}):(.*)$/s` of `String(e?.cc?.[0] ?? '')`.
pub(crate) fn parts(ents: &[Value], prefix: &str) -> Vec<String> {
    let mut parts: Vec<(f64, String)> = Vec::new();
    for e in ents {
        let s = match e.get("cc").and_then(Value::as_array).and_then(|a| a.first()) {
            Some(v) if !v.is_null() => js::to_js_string(v),
            _ => String::new(),
        };
        let Some(rest) = s.strip_prefix(prefix) else { continue };
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        if !(1..=7).contains(&digits) || rest.as_bytes().get(digits) != Some(&b':') {
            continue;
        }
        let n: f64 = rest.get(..digits).and_then(|d| d.parse().ok()).unwrap_or(0.0);
        parts.push((n, rest.get(digits + 1..).unwrap_or("").to_string()));
    }
    parts.sort_by(|a, b| a.0.total_cmp(&b.0));
    parts.into_iter().map(|p| p.1).collect()
}

/// `JSON.parse(text)` when it is `{ format, version: 1, ... }` of this record.
pub(crate) fn record(text: &str, format: &str) -> Option<Value> {
    let o: Value = serde_json::from_str(text).ok()?;
    if o.get("format") == Some(&Value::String(format.into())) && o.get("version").and_then(Value::as_f64) == Some(1.0) {
        Some(o)
    } else {
        None
    }
}
