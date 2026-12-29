//! services-row.js — the row a saved 3D view keeps for the Services view: "<storey GlobalId or all>|<hidden system names>".

use crate::jsv::{jobj, jstr};
use serde_json::Value as J;

/// `encodeURIComponent`
pub fn enc(s: &str) -> String {
    let mut out = String::new();
    for u in s.chars() {
        if u.is_ascii_alphanumeric() || "-_.!~*'()".contains(u) {
            out.push(u);
        } else {
            let mut b = [0u8; 4];
            for byte in u.encode_utf8(&mut b).bytes() {
                out.push_str(&format!("%{byte:02X}"));
            }
        }
    }
    out
}

/// `decodeURIComponent` (None where the JS throws a URIError).
pub fn dec(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let mut out: Vec<u8> = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let c = *b.get(i)?;
        if c == b'%' {
            let h = s.get(i + 1..i + 3)?;
            if !h.bytes().all(|x| x.is_ascii_hexdigit()) {
                return None;
            }
            out.push(u8::from_str_radix(h, 16).ok()?);
            i += 3;
        } else {
            out.push(c);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// A decoded row: storey GlobalId (None = all) and the hidden system names.
#[derive(Clone, Debug, PartialEq)]
pub struct Services {
    pub storey: Option<String>,
    pub hidden: Vec<String>,
}

impl Services {
    pub fn json(&self) -> J {
        jobj(vec![
            ("storey", self.storey.as_deref().map_or(J::Null, jstr)),
            ("hidden", J::Array(self.hidden.iter().map(|s| jstr(s)).collect())),
        ])
    }
}

/// `encodeServices(spec)`; None = no spec.
pub fn encode_services(spec: Option<&Services>) -> String {
    let Some(s) = spec else { return String::new() };
    let head = match &s.storey {
        Some(g) if !g.is_empty() => enc(g),
        _ => "all".to_string(),
    };
    let rest: Vec<String> = s
        .hidden
        .iter()
        .map(|n| {
            if n.is_empty() {
                "-".to_string()
            } else {
                let e = enc(n);
                e.strip_prefix('-').map_or(e.clone(), |r| format!("%2D{r}"))
            }
        })
        .collect();
    format!("{head}|{}", rest.join(";"))
}

/// `decodeServices(text)`
pub fn decode_services(text: &str) -> Option<Services> {
    let at = text.find('|')?;
    if at < 1 {
        return None;
    }
    let storey = dec(text.get(..at)?)?;
    let mut hidden = Vec::new();
    for n in text.get(at + 1..)?.split(';').filter(|x| !x.is_empty()) {
        hidden.push(if n == "-" { String::new() } else { dec(n)? });
    }
    Some(Services { storey: if storey == "all" { None } else { Some(storey) }, hidden })
}
