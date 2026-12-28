//! vault-facts.js (CadCraft 0.17.0): what a drawing file holds, for the Documents "Save file list" (0.16 MW.1310): its sheets (the
//! LAYOUT objects without Model, in tab order), the time it was made, and the description CadCraft keeps in its own record. The
//! drawing is never built.
//!
//! The JS builds a local date with `new Date(y, m, d, h, mi, s)`: the machine's time zone. A caller here hands that conversion in as a
//! [`LocalClock`] (wall-clock milliseconds, counted as if UTC → the instant); [`utc_clock`] is the identity (a machine on UTC).
//! The DWG header reader (`readDwgHeader`) is not in this crate: [`vault_facts`] takes a function that gives a DWG's TDCREATE.
#![allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_possible_wrap)] // the JS `>>> 0`, `& 0xff` and `| 0` narrowings, on values already bounded
#![allow(clippy::arithmetic_side_effects)]

use cc_cad::js;
use serde_json::Value;

use crate::dxf_binary::{binary_dxf_to_text, is_binary_dxf};
use crate::dxf_decode::{decode_dxf_bytes, unescape_text};

/// Largest file read (`FACTS_CAP`, 20 MiB).
pub const FACTS_CAP: usize = 20 * 1024 * 1024;

/// Wall-clock milliseconds (as if UTC) → the instant they are on the machine's clock.
pub type LocalClock<'a> = &'a dyn Fn(i64) -> f64;
/// A machine whose clock is UTC.
pub fn utc_clock(wall: i64) -> f64 {
    wall as f64
}

/// What a file holds. `sheets` is None for a DWG (layout names need the whole object list read, so they stay empty).
#[derive(Clone, Debug, PartialEq)]
pub struct Facts {
    pub sheets: Option<usize>,
    pub sheet_names: Vec<String>,
    /// milliseconds since 1970; None = no date
    pub created: Option<f64>,
    /// DXF only
    pub description: Option<String>,
}

/// `julianToMs(v, local)`: a DXF / DWG date (the Julian day number, its fraction counted from midnight) → milliseconds; None when there is
/// none (`''` in the JS). `local` = the number is the writer's wall clock (TDCREATE).
pub fn julian_to_ms(v: f64, local: Option<LocalClock>) -> Option<f64> {
    let jd = v;
    if !(2_440_588.0..2_816_788.0).contains(&jd) {
        return None;
    }
    let ms = js::round((jd - 2_440_588.0) * 86_400_000.0);
    match local {
        None => Some(ms),
        // the wall clock as read back by its UTC parts (the JS keeps whole seconds)
        Some(f) => Some(f(((ms / 1000.0).floor() * 1000.0) as i64)),
    }
}
fn julian_str(s: &str, local: Option<LocalClock>) -> Option<f64> {
    julian_to_ms(js::to_number(&Value::String(s.to_string())), local)
}

/// `detailsText(chunks)`: the comments, else the subject, of the drawing details in CadCraft's own record → words, or "".
pub fn details_text(chunks: &[Option<String>]) -> String {
    if chunks.is_empty() {
        return String::new();
    }
    let joined: String = chunks.iter().flatten().map(String::as_str).collect();
    let Ok(v) = serde_json::from_str::<Value>(&joined) else { return String::new() };
    let Some(d) = v.get("docinfo").filter(|d| js::truthy(Some(d))) else { return String::new() };
    let comments = d.get("comments").filter(|x| js::truthy(Some(x)));
    let Some(Value::String(s)) = comments.or_else(|| d.get("subject")) else { return String::new() };
    let t = s.replace("\r\n", "\n").replace('\r', "\n");
    let t: String = t.chars().filter(|c| !(('\u{0}'..='\u{8}').contains(c) || ('\u{b}'..='\u{1f}').contains(c))).collect();
    js::slice16(js::trim(&t), 2000)
}

struct Layout {
    name: String,
    tab: f64,
}

/// `dxfFacts(text)`: the header date and the layout names of DXF text; None = not a DXF.
pub fn dxf_facts(text: &str, local: LocalClock) -> Option<Facts> {
    let mut at = 0usize;
    let mut line = || -> Option<String> {
        if at >= text.len() {
            return None;
        }
        let e = text.get(at..).and_then(|t| t.find('\n')).map_or(text.len(), |p| at + p);
        let s = js::trim(text.get(at..e).unwrap_or(""));
        at = e + 1;
        Some(s.to_string())
    };
    let mut section = String::new();
    let mut sections = 0;
    let mut eof = false;
    let (mut var_name, mut codepage, mut local_s, mut utc_s) = (String::new(), String::new(), String::new(), String::new());
    let mut layouts: Vec<Layout> = Vec::new();
    let (mut own, mut own_paper): (Vec<String>, Vec<String>) = (Vec::new(), Vec::new());
    let mut kept: Vec<Option<String>> = Vec::new();
    let (mut paper, mut in_layout, mut in_sub) = (false, false, false);
    let mut lay: Option<Layout> = None;
    let (mut app, mut tag) = (String::new(), 0);
    fn end_layout(lay: &mut Option<Layout>, layouts: &mut Vec<Layout>) {
        if let Some(l) = lay.take()
            && !l.name.is_empty()
            && !l.name.eq_ignore_ascii_case("model")
        {
            layouts.push(l);
        }
    }
    while let Some(c) = line() {
        let Some(v) = line() else { break };
        let code = js::to_number(&Value::String(c));
        if !(code.is_finite() && code == code.trunc()) {
            return None;
        }
        if let Some(rest) = v.strip_prefix("CCCLS:") {
            let d = rest.bytes().take_while(u8::is_ascii_digit).count();
            if (1..=6).contains(&d) && rest.as_bytes().get(d) == Some(&b':') {
                let n: usize = rest.get(..d).and_then(|x| x.parse().ok()).unwrap_or(0);
                if n >= 1 {
                    if kept.len() < n {
                        kept.resize(n, None);
                    }
                    if let Some(slot) = kept.get_mut(n - 1) {
                        *slot = Some(rest.get(d + 1..).unwrap_or("").to_string());
                    }
                }
            }
        }
        if code == 0.0 {
            end_layout(&mut lay, &mut layouts);
            in_layout = false;
            app.clear();
            tag = 0;
            if v == "SECTION" || v == "ENDSEC" {
                section.clear();
            } else if v == "EOF" {
                eof = true;
                break;
            } else if section == "OBJECTS" && v == "LAYOUT" {
                in_layout = true;
                in_sub = false;
                lay = Some(Layout { name: String::new(), tab: 0.0 });
            }
            continue;
        }
        if code == 2.0 && section.is_empty() {
            section = v;
            sections += 1;
            continue;
        }
        if section == "HEADER" {
            if code == 9.0 {
                var_name = v;
            } else if var_name == "$TDCREATE" && code == 40.0 {
                local_s = v;
            } else if var_name == "$TDUCREATE" && code == 40.0 {
                utc_s = v;
            } else if var_name == "$DWGCODEPAGE" && code == 3.0 {
                codepage = v;
            }
            continue;
        }
        if in_layout {
            if let Some(l) = lay.as_mut() {
                if code == 100.0 {
                    in_sub = v == "AcDbLayout";
                } else if in_sub && code == 1.0 {
                    l.name = unescape_text(&v, &codepage);
                } else if in_sub && code == 71.0 {
                    let t = js::to_number(&Value::String(v));
                    l.tab = if t.is_nan() { 0.0 } else { t };
                }
            }
            continue;
        }
        if section == "ENTITIES" || section == "BLOCKS" {
            if section == "ENTITIES" && code == 67.0 && v == "1" {
                paper = true;
            }
            if code == 1001.0 {
                app = v;
                tag = 0;
            } else if app == "CADCRAFT" && code == 1000.0 {
                if tag == 1 {
                    let u = unescape_text(&v, &codepage);
                    if section == "ENTITIES" {
                        own_paper.push(u);
                    } else {
                        own.push(u);
                    }
                    tag = 0;
                } else if v == "LAYOUT" {
                    tag = 1;
                }
            }
        }
    }
    end_layout(&mut lay, &mut layouts);
    if sections == 0 || !eof {
        return None;
    }
    layouts.sort_by(|a, b| a.tab.partial_cmp(&b.tab).unwrap_or(std::cmp::Ordering::Equal));
    let mut names: Vec<String> = layouts.into_iter().map(|l| l.name).collect();
    if names.is_empty() {
        names = own_paper.into_iter().chain(own).collect();
    }
    if names.is_empty() && paper {
        names = vec!["Layout1".into()];
    }
    // `a || b`: a date of exactly the epoch (0) counts as none
    let created = julian_str(&utc_s, None).filter(|t| *t != 0.0).or_else(|| julian_str(&local_s, Some(local)));
    Some(Facts { sheets: Some(names.len()), sheet_names: names, created, description: Some(details_text(&kept)) })
}

/// `vaultFacts(path, bytes)`: None for a file that cannot be read (or is over [`FACTS_CAP`]). `dwg_tdcreate` reads a DWG's header:
/// None = not a DWG it can read; Some(NaN) = a header without the date (an R12-family file).
pub fn vault_facts(path: &str, bytes: &[u8], local: LocalClock, dwg_tdcreate: &dyn Fn(&[u8]) -> Option<f64>) -> Option<Facts> {
    if bytes.len() > FACTS_CAP {
        return None;
    }
    let p = path.to_lowercase();
    if p.ends_with(".dxf") {
        let text = if is_binary_dxf(bytes) { binary_dxf_to_text(bytes, false).ok()?.text } else { decode_dxf_bytes(bytes).0 };
        return dxf_facts(&text, local);
    }
    if p.ends_with(".dwg") {
        let t = dwg_tdcreate(bytes)?;
        return Some(Facts { sheets: None, sheet_names: Vec::new(), created: julian_to_ms(t, Some(local)), description: None });
    }
    None
}
