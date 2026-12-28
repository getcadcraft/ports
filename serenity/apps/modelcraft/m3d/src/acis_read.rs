//! acis/index.js — cc-acis: the 3D solids (ACIS SAT / SAB) other programs put in DWG and DXF, as triangles for display (0.7
//! D7.25, docs/ACIS-READER.md). Ported from `modelcraft-0.17.0/app/acis/index.js` (shipped unchanged by CadCraft,
//! ModelCraft and PartCraft), on [`crate::acis_tokens`], [`crate::acis_model`], [`crate::acis_tess`],
//! [`crate::acis_dxf`] and [`crate::acis_messages`]. Nothing is edited or written.
//!
//! `read_acis(acis, opts)` reads SAT text or SAB bytes and gives the bodies as triangles; `estimate_acis` the triangles a
//! body would come to without meshing; `add_not_drawn` / `not_drawn_text` the one report for many solids.
//!
//! Where the JS `catch` would answer with `unknown_data` (the mesher throws a TypeError, here [`AcisError::Type`]), so
//! does this port.

use crate::acis_dxf::b64_to_bytes;
use crate::acis_messages::{message, msg};
use crate::acis_model::decode;
use crate::acis_tess::{AcisError, Mesh, Opts, QualityIn, QualityInfo, estimate_in, tessellate};
use crate::acis_tokens::{Format, Tokens, tokenize_bytes, tokenize_text};
use crate::js;

/// What `readAcis` is given. An entity as lib/dwg gives it is `{ format: 'sat' | 'sab', data }`; `data` is SAT text, SAB
/// base64 text or bytes.
#[derive(Clone, Copy, Debug)]
pub enum AcisIn<'a> {
    Text(&'a str),
    Bytes(&'a [u8]),
    Entity { format: &'a str, text: Option<&'a str>, bytes: Option<&'a [u8]> },
}

/// the input a `readAcis` argument comes to (None: nothing usable)
enum Input {
    Text(String),
    Bytes(Vec<u8>),
}

fn input_of(acis: &AcisIn<'_>) -> Option<Input> {
    match acis {
        AcisIn::Text(s) => Some(Input::Text((*s).to_string())),
        AcisIn::Bytes(b) => Some(Input::Bytes(b.to_vec())),
        AcisIn::Entity { format, text, bytes } => {
            if *format == "sab" {
                match (text, bytes) {
                    (Some(t), _) => Some(Input::Bytes(b64_to_bytes(t))),
                    (None, Some(b)) => Some(Input::Bytes(b.to_vec())),
                    _ => None,
                }
            } else {
                match (text, bytes) {
                    (Some(t), _) => Some(Input::Text((*t).to_string())),
                    (None, Some(b)) => Some(Input::Bytes(b.to_vec())),
                    _ => None,
                }
            }
        }
    }
}

fn is_empty(i: &Input) -> bool {
    match i {
        Input::Text(s) => js::trim(s).is_empty(),
        Input::Bytes(b) => b.is_empty(),
    }
}

fn tokens_of(i: &Input) -> Tokens {
    match i {
        Input::Text(s) => tokenize_text(s),
        Input::Bytes(b) => tokenize_bytes(b),
    }
}

/// One line of the "not drawn yet" report: `reason` (surface curve off_surface off_curve layout loop_open cut_off too_many
/// wire_body, or `solid`), `what` (an ACIS record name, or a `ccacis.why.*` key for a solid) and how many.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotDrawn {
    pub reason: String,
    pub what: String,
    pub n: usize,
}

/// What `readAcis` returns.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AcisResult {
    pub ok: bool,
    /// a message key (`ccacis.why.*`)
    pub why: Option<String>,
    pub format: Option<Format>,
    pub version: Option<i64>,
    pub product: Option<String>,
    pub bodies: Vec<Mesh>,
    pub faces: usize,
    pub drawn: usize,
    pub triangles: i64,
    pub history: bool,
    pub not_drawn: Vec<NotDrawn>,
    /// only when a quality was asked for: the triangle limit made it step down
    pub limited: Option<bool>,
    pub used: Option<QualityInfo>,
    pub asked: Option<QualityInfo>,
}

fn solid_nd(why: &str) -> NotDrawn {
    NotDrawn { reason: "solid".to_string(), what: why.to_string(), n: 1 }
}

/// `splitKey(k)`: `reason|what` at the first `|`.
fn split_key(k: &str) -> (String, String) {
    match k.split_once('|') {
        Some((a, b)) => (a.to_string(), b.to_string()),
        None => (k.to_string(), String::new()),
    }
}

/// `readAcis(acis, opts)`: the bodies of a SAT / SAB as triangles (see [`AcisResult`]).
pub fn read_acis(acis: &AcisIn<'_>, opts: &Opts) -> AcisResult {
    let mut res = AcisResult::default();
    let input = input_of(acis);
    let input = match input {
        Some(i) if !is_empty(&i) => i,
        _ => {
            res.why = Some("ccacis.why.no_data".to_string());
            res.not_drawn = vec![solid_nd("ccacis.why.no_data")];
            return res;
        }
    };
    let tok = tokens_of(&input);
    res.format = tok.format;
    // (a result of `fail()` has no version)
    res.version = if tok.version != 0 { Some(tok.version) } else { None };
    res.product = tok.product.clone();
    res.history = tok.history;
    if tok.records.is_empty() {
        let why = tok.why.unwrap_or("ccacis.why.not_acis");
        res.why = Some(why.to_string());
        res.not_drawn = vec![solid_nd(why)];
        return res;
    }
    let dec = decode(&tok);
    let t = match tessellate(&dec, opts) {
        Ok(t) => t,
        Err(AcisError::Type) => {
            res.why = Some("ccacis.why.unknown_data".to_string());
            res.not_drawn = vec![solid_nd("ccacis.why.unknown_data")];
            return res;
        }
    };
    res.bodies = t.bodies;
    res.faces = t.faces;
    res.drawn = t.drawn;
    res.triangles = t.triangles;
    if let Some(used) = t.used {
        res.limited = Some(t.limited.unwrap_or(false));
        res.used = Some(used);
        res.asked = t.asked;
    }
    for (k, n) in &t.not_drawn {
        let (reason, what) = split_key(k);
        res.not_drawn.push(NotDrawn { reason, what, n: *n });
    }
    // a damaged / cut-off file with nothing drawn is said as such
    if !tok.ok || tok.cut {
        let why = tok.why.unwrap_or("ccacis.why.cut_off");
        res.why = Some(why.to_string());
        if res.bodies.is_empty() {
            res.not_drawn.push(solid_nd(why));
        }
    }
    if dec.bodies.is_empty() && res.not_drawn.is_empty() {
        res.not_drawn.push(NotDrawn { reason: "wire_body".to_string(), what: "empty".to_string(), n: 1 });
    }
    res.ok = !res.bodies.is_empty();
    res
}

/// `estimateAcis(acis, quality)`: the triangles `acis` would come to at `quality`, without meshing (a quick count for a
/// dialog); 0 when unreadable.
pub fn estimate_acis(acis: &AcisIn<'_>, quality: &QualityIn) -> i64 {
    let input = match input_of(acis) {
        Some(i) if !is_empty(&i) => i,
        _ => return 0,
    };
    let tok = tokens_of(&input);
    if tok.records.is_empty() {
        return 0;
    }
    let dec = decode(&tok);
    estimate_in(&dec, quality).unwrap_or(0)
}

/// `addNotDrawn(into, list)`: `into` (a map `reason|what` → n, in the order the keys were first met) with `list` added: one
/// report for many solids.
pub fn add_not_drawn(into: &mut Vec<(String, usize)>, list: &[NotDrawn]) {
    for x in list {
        let k = format!("{}|{}", x.reason, x.what);
        match into.iter_mut().find(|(key, _)| *key == k) {
            Some(e) => e.1 += x.n,
            None => into.push((k, x.n)),
        }
    }
}

/// `notDrawnText(list)` for a list: one sentence fragment per kind, joined with "; ".
pub fn not_drawn_text(list: &[NotDrawn]) -> String {
    list.iter()
        .map(|x| {
            if x.reason == "solid" {
                return msg("ccacis.nd.solid", &[("n", x.n.to_string()), ("why", msg(&x.what, &[]))]);
            }
            let key = format!("ccacis.nd.{}", x.reason);
            if message(&key).is_some() {
                msg(&key, &[("n", x.n.to_string()), ("what", x.what.clone())])
            } else {
                format!("{} {} ×{}", x.reason, x.what, x.n)
            }
        })
        .collect::<Vec<_>>()
        .join("; ")
}

/// `notDrawnText(map)` for a map from [`add_not_drawn`].
pub fn not_drawn_text_map(map: &[(String, usize)]) -> String {
    let list: Vec<NotDrawn> = map
        .iter()
        .map(|(k, n)| {
            let (reason, what) = split_key(k);
            NotDrawn { reason, what, n: *n }
        })
        .collect();
    not_drawn_text(&list)
}
