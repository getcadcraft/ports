//! opening-styles.js: named door and window styles (0.14 MW.563). A style is a name for a set of door or window settings: the kind's
//! type key and what `cleanDetail` keeps, and optionally a start width, height and sill. Kept in the project (IfcProject, property
//! set CadCraft_OpeningStyles, one JSON text). Millimetres everywhere (file too).

use serde_json::{Map, Value as J};

use crate::api::R;
use crate::draw::opening_kinds::{Detail, clean_detail, js_number};
use crate::draw::writer::{W, key_err, row};
use crate::family_starters::starter_opening;
use crate::js;
use crate::jsv::{jnum, stringify};
use crate::wapi::P;

pub const STYLES_PSET: &str = "CadCraft_OpeningStyles";
pub const STYLE_FORMAT: &str = "cadcraft-opening-styles";
pub const STYLE_VERSION: f64 = 1.0;
pub const NAME_MAX: usize = 60;
pub const STYLES_MAX: usize = 200;
pub const FILE_MAX: usize = 1_000_000;

/// /^ostyle-[A-Za-z0-9_$-]{1,60}$/
fn id_ok(s: &str) -> bool {
    match s.strip_prefix("ostyle-") {
        Some(r) => {
            (1..=60).contains(&r.chars().count()) && r.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$' || c == '-')
        }
        None => false,
    }
}

/// `num(v, lo, hi)`: a figure in its range (rounded to 6 digits) or None.
fn num(v: Option<&J>, lo: f64, hi: f64) -> Option<f64> {
    let v = v?;
    if v.is_null() || v.as_str() == Some("") {
        return None;
    }
    let n = js_number(v);
    if n.is_finite() && n >= lo && n <= hi { Some(js::round(n * 1e6) / 1e6) } else { None }
}

/// `cleanName(v)`: text for a name: no control characters, one line, held to NAME_MAX.
pub fn clean_name(v: Option<&J>) -> String {
    let Some(s) = v.and_then(J::as_str) else { return String::new() };
    let a: String = s.chars().map(|c| if (c as u32) <= 0x1f || ((0x7f..=0x9f).contains(&(c as u32))) { ' ' } else { c }).collect();
    let one = a.split(cc_cad::js::is_ws).filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" ");
    // the control-character runs became one space each, and `\s+` then became one space; trim last
    let t = js::trim(&one).to_string();
    js::slice16(&t, NAME_MAX)
}

/// A style as `cleanStyle` leaves it.
#[derive(Clone, Debug, PartialEq)]
pub struct Style {
    pub id: String,
    pub name: String,
    pub kind: &'static str,
    pub type_key: String,
    pub detail: Option<Detail>,
    pub width: Option<f64>,
    pub height: Option<f64>,
    pub sill: Option<f64>,
}
impl Style {
    /// The record as `JSON.stringify` writes it into the project.
    pub fn to_json(&self) -> J {
        let o = |v: Option<f64>| v.map_or(J::Null, jnum);
        let mut m = Map::new();
        m.insert("id".into(), J::String(self.id.clone()));
        m.insert("name".into(), J::String(self.name.clone()));
        m.insert("kind".into(), J::String(self.kind.into()));
        m.insert("typeKey".into(), J::String(self.type_key.clone()));
        m.insert("detail".into(), self.detail.as_ref().map_or(J::Null, Detail::to_json));
        m.insert("width".into(), o(self.width));
        m.insert("height".into(), o(self.height));
        m.insert("sill".into(), o(self.sill));
        J::Object(m)
    }
}

/// `cleanStyle(raw)`: a style held to its ranges, or None when the kind or type is not one a wall can hold.
pub fn clean_style(raw: &J) -> Option<Style> {
    let obj = raw.as_object()?;
    let name = clean_name(obj.get("name"));
    // `raw.typeKey ?? raw.type`
    let tk = match obj.get("typeKey") {
        Some(v) if !v.is_null() => Some(v),
        _ => obj.get("type").filter(|v| !v.is_null()),
    };
    let type_key = tk.and_then(J::as_str).unwrap_or("").to_string();
    let ty = starter_opening(&type_key);
    let ty = ty?;
    if name.is_empty() || ty.roof {
        return None;
    }
    let kind: &'static str = if ty.door { "door" } else { "window" };
    if let Some(k) = obj.get("kind")
        && k.as_str() != Some(kind)
    {
        return None;
    }
    let id = obj.get("id").and_then(J::as_str).filter(|s| id_ok(s)).unwrap_or("").to_string();
    let detail_raw = obj.get("detail").filter(|d| d.is_object());
    let empty = J::Object(Map::new());
    Some(Style {
        id,
        name,
        kind,
        type_key: ty.key.to_string(),
        detail: clean_detail(Some(&ty), Some(detail_raw.unwrap_or(&empty)), true),
        width: num(obj.get("width"), 100.0, 20000.0),
        height: num(obj.get("height"), 100.0, 20000.0),
        sill: if kind == "window" { num(obj.get("sill"), 0.0, 10000.0) } else { None },
    })
}

/// `freeName(name, styles)`: name made unused: "W3", "W3 (2)", ...
pub fn free_name(name: &str, styles: &[Style]) -> String {
    let used: Vec<String> = styles.iter().map(|s| js::lower(&s.name)).collect();
    if !used.contains(&js::lower(name)) {
        return name.to_string();
    }
    let mut n = 2;
    loop {
        let c = clean_name(Some(&J::String(format!("{} ({n})", js::slice16(name, NAME_MAX - 6)))));
        if !used.contains(&js::lower(&c)) {
            return c;
        }
        n += 1;
    }
}

/// `readStyles(w)`: the project's styles; throws `ostyle.err.corrupt` on a record it cannot read.
pub fn read_styles(w: &mut W<'_>) -> R<Vec<Style>> {
    let pid = w.ids("IFCPROJECT").first().copied();
    let raw = match pid {
        Some(p) => w.read_pset(p, STYLES_PSET)?.and_then(|ps| ps.get("Styles").cloned()),
        None => None,
    };
    let text = match raw {
        None | Some(P::Undef) | Some(P::Null) => return Ok(Vec::new()),
        Some(p) => p.string(),
    };
    if text.is_empty() {
        return Ok(Vec::new());
    }
    let doc: J = serde_json::from_str(&text).map_err(|_| key_err("ostyle.err.corrupt"))?;
    let list = doc.get("styles").and_then(J::as_array);
    if doc.get("version").and_then(J::as_f64) != Some(STYLE_VERSION) || list.is_none() {
        return Err(key_err("ostyle.err.corrupt"));
    }
    let mut out: Vec<Style> = Vec::new();
    for r in list.into_iter().flatten() {
        if let Some(s) = clean_style(r)
            && !s.id.is_empty()
            && !out.iter().any(|x| x.id == s.id)
        {
            out.push(s);
        }
    }
    Ok(out)
}

/// `writeStyles(w, styles)`
pub fn write_styles(w: &mut W<'_>, styles: &[Style]) -> R<()> {
    let Some(pid) = w.ids("IFCPROJECT").first().copied() else { return Err(key_err("ostyle.err.noproject")) };
    if styles.len() > STYLES_MAX {
        return Err(key_err("ostyle.err.many"));
    }
    let doc = serde_json::json!({"version": 1, "styles": styles.iter().map(Style::to_json).collect::<Vec<_>>()});
    w.upsert_pset(pid, STYLES_PSET, &[row("Styles", "IFCTEXT", P::s(&stringify(&doc)))])?;
    Ok(())
}

/// `styleFileText(styles)`: the JSON text of a style file (2-space indent).
pub fn style_file_text(styles: &[Style]) -> String {
    let list: Vec<J> = styles
        .iter()
        .map(|s| {
            let o = |v: Option<f64>| v.map_or(J::Null, jnum);
            serde_json::json!({"name": s.name, "kind": s.kind, "type": s.type_key, "detail": s.detail.as_ref().map_or(J::Object(Map::new()), Detail::to_json), "width": o(s.width), "height": o(s.height), "sill": o(s.sill)})
        })
        .collect();
    let doc = serde_json::json!({"format": STYLE_FORMAT, "version": 1, "unit": "mm", "styles": list});
    serde_json::to_string_pretty(&doc).unwrap_or_default()
}

/// What `parseStyleFile` says.
#[derive(Clone, Debug, PartialEq)]
pub struct StyleFile {
    pub ok: bool,
    pub styles: Vec<Style>,
    pub refused: Vec<(String, &'static str)>,
    pub reason: &'static str,
}

/// `parseStyleFile(text)`: never throws.
pub fn parse_style_file(text: &str) -> StyleFile {
    let no = |reason: &'static str| StyleFile { ok: false, styles: Vec::new(), refused: Vec::new(), reason };
    if js::len16(text) > FILE_MAX {
        return no("ostyle.err.file.big");
    }
    let body = text.strip_prefix('\u{feff}').unwrap_or(text);
    let Ok(doc) = serde_json::from_str::<J>(body) else { return no("ostyle.err.file.json") };
    let Some(o) = doc.as_object() else { return no("ostyle.err.file.format") };
    if o.get("format").and_then(J::as_str) != Some(STYLE_FORMAT) {
        return no("ostyle.err.file.format");
    }
    let ver = o.get("version").and_then(J::as_f64);
    match ver {
        Some(v) if v.fract() == 0.0 && v >= 1.0 => {
            if v > STYLE_VERSION {
                return no("ostyle.err.file.newer");
            }
        }
        _ => return no("ostyle.err.file.format"),
    }
    if o.get("unit").and_then(J::as_str) != Some("mm") {
        return no("ostyle.err.file.unit");
    }
    let Some(list) = o.get("styles").and_then(J::as_array).filter(|l| l.len() <= STYLES_MAX) else { return no("ostyle.err.file.list") };
    let mut styles: Vec<Style> = Vec::new();
    let mut refused: Vec<(String, &'static str)> = Vec::new();
    for r in list {
        let mut base = match r.as_object() {
            Some(m) => m.clone(),
            None => Map::new(),
        };
        base.insert("id".into(), J::String(String::new()));
        match clean_style(&J::Object(base)) {
            Some(s) => styles.push(s),
            None => {
                let n = clean_name(r.get("name"));
                refused.push((if n.is_empty() { "?".into() } else { n }, "ostyle.err.file.style"));
            }
        }
    }
    let mut seen: Vec<String> = Vec::new();
    let mut uniq: Vec<Style> = Vec::new();
    for s in styles {
        let k = js::lower(&s.name);
        if seen.contains(&k) {
            refused.push((s.name.clone(), "ostyle.err.file.dup"));
        } else {
            seen.push(k);
            uniq.push(s);
        }
    }
    let ok = !uniq.is_empty();
    StyleFile { ok, styles: uniq, refused, reason: if ok { "" } else { "ostyle.err.file.none" } }
}
