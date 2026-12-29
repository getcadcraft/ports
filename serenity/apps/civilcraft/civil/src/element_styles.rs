//! element-styles.js (0.17.0): element styles (s-3037), how each civil element looks in each view, as Design or as Existing.
//! The ready standard is built here from the catalog and the look rules; a drawing keeps only what differs from it
//! (`state.elementStyles`), and objects name a style by its NAME. A record is typed ([`Record`]); the JSON of one comes out
//! in the JS key order ([`Record::json_text`]) so two records compare exactly as `JSON.stringify` compares them.
//! The drawing's state is a `serde_json::Value`; the functions that store (`set_style`, `delete_style`, `import_rows`, ...)
//! take it by `&mut`. The identity checks the JS does with WeakSets (a shipped style, a retired one) are flags on [`Style`].

use crate::element_styles_data::{IFC_CLASSES, LAYERS, POINT_SYMBOLS};
use crate::js::{self, JsMath};
use crate::re;
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

pub const VIEWS: [&str; 4] = ["plan", "profile", "section", "view3d"];
pub const VIEW_HEAD: [(&str, &str); 4] = [("plan", "Plan"), ("profile", "Profile"), ("section", "Cross section"), ("view3d", "3d")];
pub const COLUMNS: [&str; 31] = [
    "layer",
    "color",
    "line type",
    "line weight",
    "point layer",
    "point node symbol",
    "point block symbol",
    "point scale",
    "point rotation",
    "point rotation relative to element",
    "fill on",
    "fill color",
    "fill transparency",
    "shape pattern",
    "text layer",
    "text font",
    "text font height",
    "text font width",
    "text line spacing",
    "text justification",
    "text style",
    "leader layer",
    "leader arrowhead height",
    "leader arrowhead width",
    "leader arrowhead type (closed,open,hollow,dot,none)",
    "leader arrowhead block symbol",
    "leader arrowhead block scale",
    "leader arrowhead block rotation relative to leader",
    "leader margin",
    "leader tail length",
    "leader under first line (on,off)",
];
/// Dash patterns in mm on paper (empty = solid).
pub const LINETYPES: [(&str, &[f64]); 7] = [
    ("continuous", &[]),
    ("dashed", &[3.0, 1.5]),
    ("hidden", &[1.5, 0.8]),
    ("center", &[8.0, 1.5, 1.5, 1.5]),
    ("phantom", &[8.0, 1.5, 1.5, 1.5, 1.5, 1.5]),
    ("dotted", &[0.3, 1.0]),
    ("dashdot", &[4.0, 1.0, 0.3, 1.0]),
];
pub const SYMBOLS: [&str; 8] = ["cross", "x", "circle", "circle-cross", "dot", "square", "triangle", "diamond"];
pub const MAX_RECORDS: usize = 1500;
pub const MAX_WEIGHT: f64 = 2.0;
pub const MAX_TEXT: f64 = 20.0;
pub const MAX_NAME: usize = 80;
const D: &str = "Default";

const COLOR_NAMES: [(&str, &str); 11] = [
    ("red", "#ff0000"),
    ("yellow", "#ffff00"),
    ("green", "#00ff00"),
    ("cyan", "#00ffff"),
    ("blue", "#0000ff"),
    ("magenta", "#ff00ff"),
    ("black", "#000000"),
    ("white", "#000000"),
    ("gray", "#808080"),
    ("grey", "#808080"),
    ("orange", "#ff7f00"),
];
const ACI: [(f64, &str); 9] = [
    (1.0, "#ff0000"),
    (2.0, "#ffff00"),
    (3.0, "#00ff00"),
    (4.0, "#00ffff"),
    (5.0, "#0000ff"),
    (6.0, "#ff00ff"),
    (7.0, "#000000"),
    (8.0, "#808080"),
    (30.0, "#ff7f00"),
];
const LINE_WORDS: [(&str, &str); 13] = [
    ("continuous", "continuous"),
    ("solid", "continuous"),
    ("dashed", "dashed"),
    ("dash", "dashed"),
    ("hidden", "hidden"),
    ("center", "center"),
    ("centre", "center"),
    ("phantom", "phantom"),
    ("dotted", "dotted"),
    ("dot", "dotted"),
    ("dashdot", "dashdot"),
    ("dash-dot", "dashdot"),
    ("", ""),
];

/// `cleanName`: text with controls and runs of white space turned into single spaces, trimmed, at most 80 UTF-16 units.
pub fn clean_name_s(s: &str) -> String {
    let c: String = s.chars().map(|c| if (c as u32) < 0x20 || ((0x7f..=0x9f).contains(&(c as u32))) { ' ' } else { c }).collect();
    let c = js::replace(re!("\\s+"), &c, " ", true);
    js::slice16(js::trim(&c), MAX_NAME)
}
pub fn clean_name(v: Option<&Value>) -> String {
    clean_name_s(&js::string_or_empty(v))
}
/// `layerName`: upper case, `[A-Z0-9$_~-]` only, at most 31 characters, no trailing `~`.
pub fn layer_name(v: Option<&Value>) -> String {
    let s = js::trim(&js::string_or_empty(v)).to_string();
    let s = js::replace(re!("~+$"), &s, "", false);
    let s = js::replace(re!("[^A-Z0-9$_~-]+"), &js::upper(&s), "-", true);
    js::slice16(&s, 31)
}

fn hex3(a: f64, b: f64, c: f64) -> String {
    let h = |x: f64| {
        let r = js::round(x);
        let s = format!("{:x}", r as i64);
        js::pad_start(&s, 2, '0')
    };
    format!("#{}{}{}", h(a), h(b), h(c))
}
/// A color number (1 to 255, as CAD files count them) as `#rrggbb`; empty when it is none.
pub fn color_number(n: f64) -> String {
    if let Some((_, c)) = ACI.iter().find(|(k, _)| *k == n) {
        return (*c).to_string();
    }
    if n == 9.0 {
        return "#c0c0c0".into();
    }
    if (250.0..=255.0).contains(&n) {
        let g = [51.0, 80.0, 105.0, 130.0, 190.0, 255.0];
        // a fractional number indexes nothing: the JS then writes "NaN" for each channel
        return match g.get((n - 250.0) as usize).filter(|_| n.fract() == 0.0) {
            Some(x) => hex3(*x, *x, *x),
            None => "#NaNNaNNaN".to_string(),
        };
    }
    if !(n >= 10.0 && n <= 249.0) {
        return String::new();
    }
    let hue = ((n - 10.0) / 10.0).floor() * 15.0;
    let vs = [255.0, 189.0, 129.0, 104.0, 79.0];
    let v = vs.get(((n % 10.0) / 2.0).floor() as usize).copied().unwrap_or(0.0);
    let low = if n % 2.0 != 0.0 { v / 2.0 } else { 0.0 };
    let at = |shift: f64| {
        let k = (shift + hue / 60.0) % 6.0;
        v - (v - low) * js::max(0.0, js::min(js::min(1.0, k), 4.0 - k))
    };
    hex3(at(5.0), at(3.0), at(1.0))
}
/// `colorOf`: `#rrggbb`, a color name or a color number as `#rrggbb`; empty when it is none.
pub fn color_of(v: Option<&Value>) -> String {
    let s = js::lower(js::trim(&js::string_or_empty(v)));
    // .replace(/^(\d+)\.0+$/, '$1')
    let s = match js::exec(re!("^(\\d+)\\.0+$"), &s) {
        Some(g) => g.get(1).cloned().flatten().unwrap_or_default(),
        None => s,
    };
    if js::test(re!("^#[0-9a-f]{6}$"), &s) {
        return s;
    }
    if let Some((_, c)) = COLOR_NAMES.iter().find(|(k, _)| *k == s) {
        return (*c).to_string();
    }
    if js::test(re!("^\\d{1,3}$"), &s) {
        return color_number(js::str_to_number(&s));
    }
    String::new()
}
fn num_in(v: Option<&Value>, lo: f64, hi: f64) -> Option<f64> {
    match v {
        None | Some(Value::Null) | Some(Value::Bool(_)) => return None,
        Some(Value::String(s)) if s.is_empty() => return None,
        _ => {}
    }
    let s = js::to_js_string(v?);
    let s = js::trim(&s).replacen(',', ".", 1);
    let n = if s.starts_with('$') { f64::NAN } else { js::str_to_number(&s) };
    if n.is_finite() { Some(js::min(hi, js::max(lo, n))) } else { None }
}
fn on_off(v: Option<&Value>) -> bool {
    matches!(v, Some(Value::Bool(true))) || js::test(re!("^(on|yes|true|1)$", i), js::trim(&js::string_or_empty(v)))
}

/// One view of a style; only what it sets.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct View {
    pub layer: Option<String>,
    pub color: Option<String>,
    pub linetype: Option<String>,
    pub weight: Option<f64>,
    pub point_symbol: Option<String>,
    pub point_scale: Option<f64>,
    pub fill: bool,
    pub fill_color: Option<String>,
    pub transparency: Option<f64>,
    pub text_font: Option<String>,
    pub text_height: Option<f64>,
    pub more: Vec<(String, String)>,
}
impl View {
    fn json_text(&self) -> String {
        let mut p: Vec<String> = Vec::new();
        let q = |s: &str| Value::String(s.to_string()).to_string();
        let mut s = |k: &str, v: &Option<String>| {
            if let Some(v) = v {
                p.push(format!("\"{k}\":{}", q(v)));
            }
        };
        s("layer", &self.layer);
        s("color", &self.color);
        s("linetype", &self.linetype);
        let (w, ps, tr, th) = (self.weight, self.point_scale, self.transparency, self.text_height);
        let mut out: Vec<String> = std::mem::take(&mut p);
        if let Some(w) = w {
            out.push(format!("\"weight\":{}", js::num_to_string(w)));
        }
        if let Some(v) = &self.point_symbol {
            out.push(format!("\"pointSymbol\":{}", q(v)));
        }
        if let Some(x) = ps {
            out.push(format!("\"pointScale\":{}", js::num_to_string(x)));
        }
        if self.fill {
            out.push("\"fill\":true".into());
        }
        if let Some(v) = &self.fill_color {
            out.push(format!("\"fillColor\":{}", q(v)));
        }
        if let Some(x) = tr {
            out.push(format!("\"transparency\":{}", js::num_to_string(x)));
        }
        if let Some(v) = &self.text_font {
            out.push(format!("\"textFont\":{}", q(v)));
        }
        if let Some(x) = th {
            out.push(format!("\"textHeight\":{}", js::num_to_string(x)));
        }
        if !self.more.is_empty() {
            let m: Vec<String> = self.more.iter().map(|(k, v)| format!("{}:{}", q(k), q(v))).collect();
            out.push(format!("\"more\":{{{}}}", m.join(",")));
        }
        format!("{{{}}}", out.join(","))
    }
    pub fn to_value(&self) -> Value {
        let mut m = Map::new();
        let mut put = |k: &str, v: Value| {
            m.insert(k.into(), v);
        };
        if let Some(v) = &self.layer {
            put("layer", json!(v));
        }
        if let Some(v) = &self.color {
            put("color", json!(v));
        }
        if let Some(v) = &self.linetype {
            put("linetype", json!(v));
        }
        if let Some(v) = self.weight {
            put("weight", json!(v));
        }
        if let Some(v) = &self.point_symbol {
            put("pointSymbol", json!(v));
        }
        if let Some(v) = self.point_scale {
            put("pointScale", json!(v));
        }
        if self.fill {
            put("fill", json!(true));
        }
        if let Some(v) = &self.fill_color {
            put("fillColor", json!(v));
        }
        if let Some(v) = self.transparency {
            put("transparency", json!(v));
        }
        if let Some(v) = &self.text_font {
            put("textFont", json!(v));
        }
        if let Some(v) = self.text_height {
            put("textHeight", json!(v));
        }
        if !self.more.is_empty() {
            let mm: Map<String, Value> = self.more.iter().map(|(k, v)| (k.clone(), json!(v))).collect();
            put("more", Value::Object(mm));
        }
        Value::Object(m)
    }
    /// The value of the field a CSV column maps to, as text (`fill` is "on").
    fn field_text(&self, k: &str) -> Option<String> {
        let n = |x: Option<f64>| x.map(js::num_to_string);
        match k {
            "layer" => self.layer.clone(),
            "color" => self.color.clone(),
            "linetype" => self.linetype.clone(),
            "weight" => n(self.weight),
            "pointSymbol" => self.point_symbol.clone(),
            "pointScale" => n(self.point_scale),
            "fill" => self.fill.then(|| "on".to_string()),
            "fillColor" => self.fill_color.clone(),
            "transparency" => n(self.transparency),
            "textFont" => self.text_font.clone(),
            "textHeight" => n(self.text_height),
            _ => None,
        }
    }
}

/// `cleanView`: one view from untrusted input; only the keys that set something.
pub fn clean_view(o: Option<&Value>) -> View {
    let mut out = View::default();
    let Some(Value::Object(o)) = o else { return out };
    let g = |k: &str| o.get(k);
    let layer = layer_name(g("layer"));
    if !layer.is_empty() {
        out.layer = Some(layer);
    }
    let color = color_of(g("color"));
    if !color.is_empty() {
        out.color = Some(color);
    }
    let lt = js::lower(js::trim(&js::string_or_empty(g("linetype"))));
    if let Some((_, w)) = LINE_WORDS.iter().find(|(k, _)| *k == lt) {
        if !w.is_empty() {
            out.linetype = Some((*w).to_string());
        }
    }
    if let Some(w) = num_in(g("weight"), 0.0, MAX_WEIGHT).filter(|w| *w != 0.0) {
        out.weight = Some(w);
    }
    let sym = js::lower(js::trim(&js::string_or_empty(g("pointSymbol"))));
    if SYMBOLS.contains(&sym.as_str()) {
        out.point_symbol = Some(sym);
    }
    if let Some(s) = num_in(g("pointScale"), 0.0, 20.0).filter(|s| *s != 0.0) {
        out.point_scale = Some(js::max(0.1, s));
    }
    if on_off(g("fill")) {
        out.fill = true;
    }
    let fc = color_of(g("fillColor"));
    if !fc.is_empty() {
        out.fill_color = Some(fc);
    }
    if let Some(t) = num_in(g("transparency"), 0.0, 100.0) {
        out.transparency = Some(t);
    }
    let font = js::replace(re!("[\"'\\\\;<>{}]"), &clean_name(g("textFont")), "", true);
    let font = js::slice16(&font, 40);
    if !font.is_empty() {
        out.text_font = Some(font);
    }
    if let Some(t) = num_in(g("textHeight"), 0.0, MAX_TEXT).filter(|t| *t != 0.0) {
        out.text_height = Some(t);
    }
    if let Some(Value::Object(m)) = g("more") {
        for c in COLUMNS {
            if let Some(v) = m.get(c) {
                let v = clean_name(Some(v));
                if !v.is_empty() {
                    out.more.push((c.to_string(), v));
                }
            }
        }
    }
    out
}

pub type Side = [View; 4];
fn clean_side(o: Option<&Value>) -> Side {
    let g = |k: &str| o.and_then(|x| x.get(k));
    [clean_view(g("plan")), clean_view(g("profile")), clean_view(g("section")), clean_view(g("view3d"))]
}
fn side_text(s: &Side) -> String {
    let p: Vec<String> = VIEWS.iter().zip(s.iter()).map(|(k, v)| format!("\"{k}\":{}", v.json_text())).collect();
    format!("{{{}}}", p.join(","))
}
fn side_value(s: &Side) -> Value {
    Value::Object(VIEWS.iter().zip(s.iter()).map(|(k, v)| ((*k).to_string(), v.to_value())).collect())
}

/// A style record.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Record {
    pub type_: String,
    pub name: String,
    pub gone: bool,
    pub cls: Option<String>,
    pub ifc: Option<String>,
    pub design: Side,
    pub existing: Side,
}
impl Record {
    /// `JSON.stringify(record)`.
    pub fn json_text(&self) -> String {
        let q = |s: &str| Value::String(s.to_string()).to_string();
        if self.gone {
            return format!("{{\"type\":{},\"name\":{},\"gone\":true}}", q(&self.type_), q(&self.name));
        }
        let mut s = format!("{{\"type\":{},\"name\":{}", q(&self.type_), q(&self.name));
        if let Some(c) = &self.cls {
            s.push_str(&format!(",\"cls\":{}", q(c)));
        }
        if let Some(c) = &self.ifc {
            s.push_str(&format!(",\"ifc\":{}", q(c)));
        }
        s.push_str(&format!(",\"design\":{},\"existing\":{}}}", side_text(&self.design), side_text(&self.existing)));
        s
    }
    pub fn to_value(&self) -> Value {
        let mut m = Map::new();
        m.insert("type".into(), json!(self.type_));
        m.insert("name".into(), json!(self.name));
        if self.gone {
            m.insert("gone".into(), json!(true));
            return Value::Object(m);
        }
        if let Some(c) = &self.cls {
            m.insert("cls".into(), json!(c));
        }
        if let Some(c) = &self.ifc {
            m.insert("ifc".into(), json!(c));
        }
        m.insert("design".into(), side_value(&self.design));
        m.insert("existing".into(), side_value(&self.existing));
        Value::Object(m)
    }
    fn key(&self) -> String {
        key_of(&self.type_, &self.name)
    }
}
fn key_of(t: &str, n: &str) -> String {
    format!("{}\n{}", js::lower(t), js::lower(n))
}

const TYPE_ALIASES: [(&str, &str); 5] = [
    ("alignment pi tangent line", "Alignment tangent line"),
    ("profile vpi tangent line", "Profile tangent line"),
    ("surface cross section display", "Surface profile and section display"),
    ("surface profile display", "Surface profile and section display"),
    ("terrain cross section display", "Terrain profile and cross section display"),
];
const TYPE_ALIASES_2: [(&str, &str); 1] = [("terrain profile display", "Terrain profile and cross section display")];
fn type_alias(lower: &str) -> Option<&'static str> {
    TYPE_ALIASES.iter().chain(TYPE_ALIASES_2.iter()).find(|(k, _)| *k == lower).map(|(_, v)| *v)
}
/// Types the revised standard renamed or joined: read under their new name.
pub fn type_now(t: &str) -> String {
    type_alias(&js::lower(t)).map_or_else(|| t.to_string(), str::to_string)
}
const NAME_ALIASES: [(&str, &[(&str, &str)]); 2] = [
    (
        "pad top",
        &[("pad top", "Top"), ("pad top gravel", "Top gravel"), ("pad top pavement", "Top pavement"), ("pad top concrete", "Top concrete")],
    ),
    ("pad daylight", &[("pad daylight", "Daylight"), ("pad daylight dashed", "Daylight dashed")]),
];
/// A stored style name as it is called now.
pub fn name_now(t: &str, name: &str) -> String {
    let t = js::lower(&type_now(t));
    let n = js::lower(name);
    NAME_ALIASES
        .iter()
        .find(|(k, _)| *k == t)
        .and_then(|(_, m)| m.iter().find(|(was, _)| *was == n))
        .map_or_else(|| name.to_string(), |(_, now)| (*now).to_string())
}

/// `cleanIfc`: the pick-list entry, else empty.
pub fn clean_ifc(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) if IFC_CLASSES.contains(&s.as_str()) => s.clone(),
        _ => String::new(),
    }
}

/// `cleanRecord`: one record from untrusted input (None when it has no type or name).
pub fn clean_record(o: &Value) -> Option<Record> {
    let Value::Object(m) = o else { return None };
    let type_ = type_now(&clean_name(m.get("type")));
    let name = name_now(&type_, &clean_name(m.get("name")));
    if type_.is_empty() || name.is_empty() {
        return None;
    }
    if m.get("gone") == Some(&Value::Bool(true)) {
        return Some(Record { type_, name, gone: true, ..Record::default() });
    }
    let cls = clean_name(m.get("cls"));
    let ifc = clean_ifc(m.get("ifc"));
    let cls = (!cls.is_empty() && cls != default_class(&type_, &name)).then_some(cls);
    let ifc = (!ifc.is_empty() && ifc != default_ifc(&type_)).then_some(ifc);
    Some(Record { type_, name, gone: false, cls, ifc, design: clean_side(m.get("design")), existing: clean_side(m.get("existing")) })
}

/// A drawing's (or a stored standard's) changes, from untrusted input: one record per type and name.
pub fn clean_element_styles(list: Option<&Value>) -> Vec<Record> {
    let mut order: Vec<String> = Vec::new();
    let mut seen: HashMap<String, Record> = HashMap::new();
    for o in js::arr(list) {
        let Some(mut r) = clean_record(o) else { continue };
        let key = r.key();
        let old = js::lower(&js::string_of(o.get("type")));
        if seen.contains_key(&key) && type_alias(&old).is_some() {
            if r.gone {
                continue;
            }
            if let Some(was) = seen.get_mut(&key) {
                if !was.gone && old.ends_with("profile display") {
                    was.design[1] = std::mem::take(&mut r.design[1]);
                    was.existing[1] = std::mem::take(&mut r.existing[1]);
                    continue;
                }
            }
        }
        if seen.contains_key(&key) || seen.len() < MAX_RECORDS {
            if !seen.contains_key(&key) {
                order.push(key.clone());
            }
            seen.insert(key, r);
        }
    }
    order.into_iter().filter_map(|k| seen.remove(&k)).collect()
}

// ---------- the ready standard ----------

fn list(s: &str) -> Vec<String> {
    s.split(';').map(str::to_string).collect()
}
const HUES: [(&str, f64); 8] =
    [("Blue", 5.0), ("Cyan", 4.0), ("Green", 3.0), ("Magenta", 6.0), ("Ochre", 15.0), ("Orange", 30.0), ("Red", 1.0), ("Violet", 171.0)];
/// `hues(w)`: the named colors of a style family.
pub fn hues(w: &str) -> Vec<String> {
    HUES.iter().map(|(c, _)| format!("{w} {c}")).collect()
}
/// `ABC(w)`: the lettered styles of 0.16.
#[allow(non_snake_case)]
pub fn ABC(w: &str) -> Vec<String> {
    "ABCDE".chars().map(|c| format!("{w} {c}")).collect()
}
type Types = Vec<(String, Vec<String>)>;
fn only(types: &[&str]) -> Types {
    types.iter().map(|t| ((*t).to_string(), vec![D.to_string()])).collect()
}
/// `annot(...points)`: the profile annotation types that take a style per profile color.
pub fn annot(points: &[&str]) -> Types {
    let mut v = vec![D.to_string()];
    v.extend(hues("Profile"));
    points.iter().flat_map(|p| [(format!("Profile {p} data"), v.clone()), (format!("Profile {p} point"), v.clone())]).collect()
}
fn surf() -> Vec<String> {
    vec![D.into(), "Surface A".into(), "Surface B".into(), "Surface C".into()]
}
/// `surfaceTypes(p, display)`.
pub fn surface_types(p: &str, display: &str) -> Types {
    let one = |s: String| (s, vec![D.to_string()]);
    vec![
        one(format!("{p} boundary")),
        one(format!("{p} breaklines")),
        one(format!("{p} contour depression")),
        one(format!("{p} contour major")),
        one(format!("{p} contour minor")),
        one(format!("{p} contour supplementary")),
        (format!("{p}{display}"), surf()),
        one(format!("{p} points")),
        one(format!("{p} slope arrows")),
        (format!("{p} triangles"), surf()),
    ]
}
const OLD_LINEAR_TEXT: &str = "Barrier bottom face;Barrier mid face;Barrier top face;Base top;Binder top;Concrete top;Curb bottom back;Curb bottom face;Gravel top;Guardrail post face;Parcel line;Property line;Right-of-way line;Right-of-way line type A;Right-of-way line type B;Right-of-way line type C;Section line;Section quarter line;Section sixteenth line;Wall back bottom;Wall back top;Wall coping bottom;Wall coping top;Wall face bottom;Wall face grade line;Wall face top;Wall footing bottom;Wall footing top";

/// The categories and order of the requester's workbook: `[(category, [(type, names)])]`.
pub fn catalog() -> &'static Vec<(&'static str, Types)> {
    static C: OnceLock<Vec<(&'static str, Types)>> = OnceLock::new();
    C.get_or_init(build_catalog)
}
fn build_catalog() -> Vec<(&'static str, Types)> {
    let dflt = || vec![D.to_string()];
    let cat = |a: &str, mut v: Vec<String>| -> (String, Vec<String>) {
        let mut x = dflt();
        x.append(&mut v);
        (a.to_string(), x)
    };
    let mut alignment: Types = only(&["Alignment curve data"]);
    alignment.push(("Alignment line".into(), [dflt(), hues("Alignment"), ABC("Alignment")].concat()));
    alignment.extend(only(&[
        "Alignment PC data",
        "Alignment PC point",
        "Alignment PI data",
        "Alignment PI point",
        "Alignment tangent line",
        "Alignment POB data",
        "Alignment POB point",
        "Alignment POE data",
        "Alignment POE point",
        "Alignment PT data",
        "Alignment PT point",
        "Alignment station major tick",
        "Alignment station minor tick",
        "Alignment tangent data",
    ]));
    let pave = || vec!["Pavement crown".to_string(), "Pavement edge".to_string(), "Pavement seam".to_string()];
    alignment.push(cat("Offset alignment", [pave(), hues("Offset Alignment"), ABC("Offset Alignment")].concat()));
    alignment.push(cat("Curve returns", [pave(), hues("Curve Return")].concat()));
    let section = only(&[
        "Cross section",
        "Cross section grid elevation",
        "Cross section grid extra data",
        "Cross section grid major",
        "Cross section grid minor",
        "Cross section grid offset",
        "Cross section grid tick",
        "Cross section grid title",
        "Cross section label cross slope",
        "Cross section label point",
    ]);
    let erosion: Types = vec![
        ("Erosion Line".into(), list("Silt fence;Fiber roll;Diversion berm;Limit of disturbance")),
        ("Erosion Point".into(), list("Inlet protection;Stabilized entrance;Check dam;Sediment trap;Concrete washout")),
        ("Erosion Area".into(), list("Erosion matting;Seeding;Mulch;Stockpile")),
    ];
    let linear: Types = vec![("Linear feature".into(), [list("Approach edge;Approach field;Approach rural;Approach urban;Barrier;Berm toe;Berm top;Boundary exterior;Boundary interior;Breakline;Breakline hidden;Canal;Canal bottom;Canal top;Channel;Channel bottom;Channel top;Concrete crown;Concrete edge;Concrete breakline;Curb flowline;Curb lip of gutter;Curb top back;Curb top face;Default;Ditch bottom;Ditch top;DNC;Driveway edge;Gravel crown;Gravel edge;Gravel breakline;Guardrail;Guardrail rail face;Guardrail terminal face;Gutter flowline;Gutter lip;Null;Pad breakline;Pad daylight;Pad edge;Path edge;Pavement breakline;Pavement crown;Pavement edge;Pavement lane;Pond;Pond bottom;Pond top;Ramp edge;Road edge;Sidewalk back;Sidewalk face;Sidewalk ramp;Sidewalk stairs;Slope cut;Slope fill;Slope hinge;Slope toe;Slope top;Subbase top;Subgrade;Trail edge;Transverse line;Wall;Wall face"), list(OLD_LINEAR_TEXT)].concat())];
    let template: Types = vec![(
        "Template feature".into(),
        list(
            "Default;Approach edge;Barrier bottom face;Barrier mid face;Barrier top face;Base top;Base intercept;Berm toe;Berm top;Canal bottom;Canal top;Channel bottom;Channel top;Concrete bottom;Concrete crown;Concrete edge;Concrete top;Curb bottom back;Curb bottom face;Curb flowline;Curb lip of gutter;Curb top back;Curb top face;Ditch bottom;Ditch top;DNC;Gravel crown;Gravel edge;Gravel top;Guardrail post face;Guardrail rail face;Guardrail terminal face;Gutter flowline;Gutter lip;Null;Path edge;Pavement breakline;Pavement crown;Pavement edge;Pavement lane;Ramp edge;Road edge;Sidewalk back;Sidewalk face;Slope cut;Slope fill;Slope hinge;Slope toe;Slope top;Subgrade;Trail edge;Wall back bottom;Wall back top;Wall coping bottom;Wall coping top;Wall face bottom;Wall face grade line;Wall face top;Wall footing bottom;Wall footing top",
        ),
    )];
    let ownership: Types = vec![
        ("Ownership parcel".into(), vec!["Parcel line".into()]),
        ("Ownership property".into(), vec!["Property line".into()]),
        (
            "Ownership right-of-way".into(),
            list("Right-of-way line;Right-of-way line type A;Right-of-way line type B;Right-of-way line type C"),
        ),
        ("Ownership sections".into(), list("Section line;Section quarter line;Section sixteenth line")),
        (
            "Ownership easement".into(),
            list("Easement permanent line;Easement temporary line;Easement construction line;Easement utility line"),
        ),
    ];
    let component: Types = vec![(
        "Template Component".into(),
        list(
            "Barrier block;Barrier concrete;Barrier noisewall;Base;Base type A;Base type B;Base type C;Binder course;Cement stabilized soil;Concrete;Curb;Curb asphalt;Curb concrete;Cut;Default;DNC component;Embankment borrow;Embankment fill;Excavation;Fill;Gutter concrete;Null component;Pavement filling;Pavement milling;Piles sheet;Removal base;Removal pavement;Removal structure;Removal subbase;Removal topsoil;RipRap;Rock cut;Sidewalk concrete;Sidewalk hma;Slope armor;Slope paving;Structural backfill;Structural base;Structural concrete;Structural excavation;Structural steel;Subbase;Subbase type A;Subbase type B;Subbase type C;Surface course;Surface course concrete;Surface course hma;Topsoil;Unsuitable;Wall;Wall base;Wall block;Wall concrete;Wall coping;Wall footing",
        ),
    )];
    let pad: Types = vec![
        ("Pad top".into(), list("Default;Top;Top gravel;Top pavement;Top concrete;Pad")),
        ("Pad daylight".into(), list("Default;Daylight;Daylight dashed;Pad")),
        ("Pad wall".into(), list("Default;Wall")),
    ];
    let mut points = only(&["Point description", "Point elevation", "Point leader", "Point name"]);
    points.push(("Point node".into(), list("As-built point;Boundary point;Control point;Default;DNC point;Survey point")));
    points.push(("Point symbol".into(), POINT_SYMBOLS.iter().map(|s| (*s).to_string()).collect()));
    let mut profile = only(&[
        "Profile curve data",
        "Profile grid elevation",
        "Profile grid extra data",
        "Profile grid major",
        "Profile grid minor",
        "Profile grid station",
        "Profile grid tick",
    ]);
    profile.push((
        "Profile line".into(),
        [dflt(), hues("Profile"), list("Wall top;Wall bottom;Wall grade;Ditch right;Ditch left"), ABC("Alignment")].concat(),
    ));
    profile.extend(only(&["Profile tangent data"]));
    profile.extend(annot(&["VPC", "VPI"]));
    profile.extend(only(&["Profile tangent line", "Profile VPOB data", "Profile VPOB point", "Profile VPOE data", "Profile VPOE point"]));
    profile.extend(annot(&["VPT"]));
    vec![
        ("alignment", alignment),
        ("section", section),
        ("erosion", erosion),
        ("linear", linear),
        ("template", template),
        ("ownership", ownership),
        ("component", component),
        ("pad", pad),
        ("points", points),
        ("profile", profile),
        ("surface", surface_types("Surface", " profile and section display")),
        ("terrain", surface_types("Terrain", " profile and cross section display")),
        ("labels", only(&["Label point", "Label slope", "Label station offset", "Label element"])),
    ]
}
pub fn categories() -> Vec<&'static str> {
    catalog().iter().map(|c| c.0).collect()
}
pub fn types() -> Vec<String> {
    catalog().iter().flat_map(|c| c.1.iter().map(|t| t.0.clone())).collect()
}
pub fn category_of(t: &str) -> &'static str {
    let t = type_now(t);
    catalog().iter().find(|c| c.1.iter().any(|x| x.0 == t)).map_or("other", |c| c.0)
}

// ---------- classification ----------

fn class_types() -> &'static HashMap<String, String> {
    static M: OnceLock<HashMap<String, String>> = OnceLock::new();
    M.get_or_init(|| {
        let mut out: HashMap<String, String> = HashMap::new();
        let mut put = |prefix: &str, types: &[String]| {
            for t in types {
                out.insert(t.clone(), format!("{prefix}-"));
            }
        };
        let s = |x: &str| vec![x.to_string()];
        for p in ["PC", "PI", "POB", "POE", "PT"] {
            put(&format!("Alignment-Data-{p}"), &s(&format!("Alignment {p} data")));
            put(&format!("Alignment-Point-{p}"), &s(&format!("Alignment {p} point")));
        }
        for p in ["VPC", "VPI", "VPOB", "VPOE", "VPT"] {
            put(&format!("Profile-Data-{p}"), &s(&format!("Profile {p} data")));
            put(&format!("Profile-Point-{p}"), &s(&format!("Profile {p} point")));
        }
        put("Alignment-Data-Curve", &s("Alignment curve data"));
        put("Alignment-Line", &s("Alignment line"));
        put("Alignment-TangentLine", &s("Alignment tangent line"));
        put("Alignment-Data-Tangent", &s("Alignment tangent data"));
        put("Alignment-Data-StationMajor", &s("Alignment station major tick"));
        put("Alignment-Data-StationMinor", &s("Alignment station minor tick"));
        put("OffsetAlignment-Line", &s("Offset alignment"));
        put("CurveReturn-Line", &s("Curve returns"));
        put("ErosionControl-Line", &s("Erosion Line"));
        put("ErosionControl-Point", &s("Erosion Point"));
        put("ErosionControl-Area", &s("Erosion Area"));
        put("LinearFeature", &s("Linear feature"));
        put("TemplateFeature", &s("Template feature"));
        put("TemplateComponent", &s("Template Component"));
        put("Ownership", &list("Ownership parcel;Ownership property;Ownership right-of-way;Ownership sections;Ownership easement"));
        put("Pad", &list("Pad top;Pad daylight;Pad wall"));
        put("Point-NodeDescription", &s("Point description"));
        put("Point-NodeElevation", &s("Point elevation"));
        put("Point-NodeLeader", &s("Point leader"));
        put("Point-NodeName", &s("Point name"));
        put("PointType", &s("Point node"));
        put("Point", &s("Point symbol"));
        put("Profile-Data-Curve", &s("Profile curve data"));
        put("Profile-Data-Tangent", &s("Profile tangent data"));
        put("Profile-Line", &s("Profile line"));
        put("Profile-Tangentline", &s("Profile tangent line"));
        put("Profile-Grid-Elevation", &s("Profile grid elevation"));
        put("Profile-Grid-Misc", &s("Profile grid extra data"));
        put("Profile-Grid-Line-Major", &s("Profile grid major"));
        put("Profile-Grid-Line-Minor", &s("Profile grid minor"));
        put("Profile-Grid-Data-Station", &s("Profile grid station"));
        put("Profile-Grid-Line-Tick", &s("Profile grid tick"));
        for sname in ["Surface", "Terrain"] {
            put(&format!("{sname}-Boundary"), &s(&format!("{sname} boundary")));
            put(&format!("{sname}-Breakline"), &s(&format!("{sname} breaklines")));
            let c: Vec<String> = ["depression", "major", "minor", "supplementary"].iter().map(|x| format!("{sname} contour {x}")).collect();
            put(&format!("{sname}-Contour"), &c);
            put(
                &format!("{sname}-Display"),
                &s(if sname == "Surface" { "Surface profile and section display" } else { "Terrain profile and cross section display" }),
            );
            put(&format!("{sname}-Points"), &s(&format!("{sname} points")));
            put(&format!("{sname}-SlopeArrows"), &s(&format!("{sname} slope arrows")));
            put(&format!("{sname}-Triangles"), &s(&format!("{sname} triangles")));
        }
        put("Label-Point", &s("Label point"));
        put("Label-Slope", &s("Label slope"));
        put("Label-StationOffset", &s("Label station offset"));
        put("Label-Element", &s("Label element"));
        out
    })
}
const CLASS_ONE: [(&str, &str); 10] = [
    ("Cross section", "CrossSection"),
    ("Cross section grid elevation", "CrossSection-Grid-Data-Elevation"),
    ("Cross section grid extra data", "CrossSection-Grid-Data-Misc"),
    ("Cross section grid major", "CrossSection-Grid-Line-Major"),
    ("Cross section grid minor", "CrossSection-Grid-Line-Minor"),
    ("Cross section grid offset", "CrossSection-Grid-Data-Offset"),
    ("Cross section grid tick", "CrossSection-Grid-Line-Tick"),
    ("Cross section grid title", "CrossSection-Grid-Data-Title"),
    ("Cross section label cross slope", "CrossSection-Label-Slope"),
    ("Cross section label point", "CrossSection-Label-Point"),
];
fn class_named() -> &'static HashMap<String, String> {
    static M: OnceLock<HashMap<String, String>> = OnceLock::new();
    M.get_or_init(|| {
        let mut m: HashMap<String, String> = HashMap::new();
        let mut put = |k: String, v: String| {
            m.insert(k, v);
        };
        put("Erosion Line\nLimit of disturbance".into(), "ErosionControl-Line-DisturbanceLimit".into());
        put("Point node\nAs-built point".into(), "PointType-As-BuiltPoint".into());
        put("Pad wall\nWall".into(), "Wall".into());
        for x in ["", " type A", " type B", " type C"] {
            put(
                format!("Ownership right-of-way\nRight-of-way line{x}"),
                format!("Ownership-Right-Of-WayLine{}", x.replacen(" type ", "Type", 1)),
            );
        }
        for (n, c) in [
            ("Pad", "TopPad"),
            ("Top", "Top"),
            ("Top gravel", "TopGravel"),
            ("Top pavement", "TopPavement"),
            ("Top concrete", "TopConcrete"),
        ] {
            put(format!("Pad top\n{n}"), format!("Pad-{c}"));
        }
        for (n, c) in
            [("Default", "DaylightDefault"), ("Pad", "DaylightPad"), ("Daylight", "Daylight"), ("Daylight dashed", "DaylightDashed")]
        {
            put(format!("Pad daylight\n{n}"), format!("Pad-{c}"));
        }
        m
    })
}
/// The ready classification of a type and name, e.g. `Civil-Site-TemplateFeature-CurbTopBack`.
pub fn default_class(t: &str, name: &str) -> String {
    if let Some((_, c)) = CLASS_ONE.iter().find(|(k, _)| *k == t) {
        return format!("Civil-Site-{c}");
    }
    if let Some(c) = class_named().get(&format!("{t}\n{name}")) {
        return format!("Civil-Site-{c}");
    }
    let n =
        js::replace(re!("^(Offset Alignment|Alignment|Profile) (?=(Blue|Cyan|Green|Magenta|Ochre|Orange|Red|Violet)$)"), name, "", false);
    let n = js::replace(re!("[^A-Za-z0-9 -]+"), &n, "", true);
    let words: Vec<String> = n
        .split(' ')
        .map(|w| {
            let mut c = w.chars();
            match c.next() {
                Some(f) => format!("{}{}", f.to_uppercase(), js::lower(c.as_str())),
                None => String::new(),
            }
        })
        .collect();
    format!("Civil-Site-{}{}", class_types().get(t).map_or("", String::as_str), words.join(""))
}

// ---------- the IFC class ----------

fn ifc_by_type() -> &'static Vec<(Option<fancy_regex::Regex>, &'static str)> {
    static V: OnceLock<Vec<(Option<fancy_regex::Regex>, &'static str)>> = OnceLock::new();
    V.get_or_init(|| {
        [
            ("^(Alignment line|Offset alignment|Curve returns|Alignment tangent line)$", "IfcAlignment"),
            ("station (major|minor) tick$", "IfcReferent.STATION"),
            ("^Alignment ", "IfcAnnotation"),
            ("^Ownership ", "IfcVirtualElement.BOUNDARY"),
            ("^(Surface|Terrain) contour ", "IfcAnnotation.CONTOURLINE"),
            ("^(Surface|Terrain) (triangles|profile and|profile and cross)", "IfcGeographicElement.TERRAIN"),
            ("^Pad top$", "IfcGeographicElement.TERRAIN"),
            ("^Pad wall$", "IfcWall.RETAININGWALL"),
            ("^Template Component$", "IfcCourse"),
            ("^Point symbol$", "IfcAnnotation.SYMBOL"),
            ("^(Point |Label |Cross section |Profile )", "IfcAnnotation"),
            ("^(Surface|Terrain) points$", "IfcAnnotation.SURVEY"),
        ]
        .into_iter()
        .map(|(p, c)| (js::js_regex(p, false), c))
        .collect()
    })
}
/// The ready IFC class of a type (empty = none chosen).
pub fn default_ifc(t: &str) -> String {
    let t = type_now(t);
    ifc_by_type().iter().find(|(re, _)| js::test(re.as_ref(), &t)).map_or(String::new(), |(_, c)| (*c).to_string())
}
pub fn ifc_of(r: Option<&Record>) -> String {
    r.map_or(String::new(), |r| r.ifc.clone().unwrap_or_else(|| default_ifc(&r.type_)))
}
pub fn class_of(r: Option<&Record>) -> String {
    r.map_or(String::new(), |r| r.cls.clone().unwrap_or_else(|| default_class(&r.type_, &r.name)))
}
fn fix_name(s: &str) -> String {
    let l = js::lower(s);
    [
        ("point elevaton", "Point elevation"),
        ("lable element", "Label element"),
        ("tranverse line", "Transverse line"),
        ("fibre roll", "Fiber roll"),
        ("stabilised entrance", "Stabilized entrance"),
    ]
    .iter()
    .find(|(k, _)| *k == l)
    .map_or_else(|| s.to_string(), |(_, v)| (*v).to_string())
}

// ---------- our own values ----------

const RED: &str = "#c0392b";
const ORANGE: &str = "#d35400";
const GREEN: &str = "#2e7d32";
const BLUE: &str = "#1565c0";
const VIOLET: &str = "#6a1b9a";
const TEAL: &str = "#00838f";
const BROWN: &str = "#8d6e63";
const SLATE: &str = "#455a64";
const GRAY: &str = "#808080";

struct Rule {
    re: Option<fancy_regex::Regex>,
    color: &'static str,
    weight: f64,
    lt: &'static str,
    layer: &'static str,
}
fn rules() -> &'static Vec<Rule> {
    static R: OnceLock<Vec<Rule>> = OnceLock::new();
    R.get_or_init(|| {
        let t: &[(&str, &str, f64, &str, &str)] = &[
            ("hidden", SLATE, 0.18, "hidden", "C-TOPO-BRKL"),
            ("^breakline$", SLATE, 0.18, "", "C-TOPO-BRKL"),
            ("curb|gutter", ORANGE, 0.35, "", "C-ROAD-CURB"),
            ("sidewalk|path|trail|ramp edge", BROWN, 0.25, "", "C-ROAD-SDWK"),
            ("pavement seam", SLATE, 0.18, "dashed", "C-ROAD-EDGE"),
            ("pavement crown|concrete crown|gravel crown", RED, 0.18, "center", "C-ROAD-CNTR"),
            ("pavement|road|approach|driveway", SLATE, 0.35, "", "C-ROAD-EDGE"),
            ("gravel", BROWN, 0.25, "dashed", "C-ROAD-EDGE"),
            ("concrete", TEAL, 0.25, "", "C-ROAD-CONC"),
            ("base|binder|subgrade", BROWN, 0.18, "", "C-ROAD-SUBG"),
            ("guardrail|barrier", VIOLET, 0.5, "", "C-ROAD-BARR"),
            ("canal|channel|pond", BLUE, 0.35, "", "C-TOPO-DTCH"),
            ("wall footing", SLATE, 0.25, "hidden", "C-SITE-WALL"),
            ("wall", SLATE, 0.5, "", "C-SITE-WALL"),
            ("ditch|berm|diversion", BLUE, 0.25, "dashdot", "C-TOPO-DTCH"),
            ("slope|daylight", GREEN, 0.18, "", "C-GRAD-SLOP"),
            ("right-of-way line type a", VIOLET, 0.5, "center", "V-ROAD-RWAY"),
            ("right-of-way line type b", VIOLET, 0.35, "dashed", "V-ROAD-RWAY"),
            ("right-of-way line type c", VIOLET, 0.25, "dotted", "V-ROAD-RWAY"),
            ("right-of-way", VIOLET, 0.5, "phantom", "V-ROAD-RWAY"),
            ("easement permanent", TEAL, 0.25, "dashed", "V-PROP-ESMT"),
            ("easement temporary", TEAL, 0.18, "dotted", "V-PROP-ESMT"),
            ("easement construction", ORANGE, 0.18, "hidden", "V-PROP-ESMT"),
            ("easement utility", BLUE, 0.25, "dashdot", "V-PROP-ESMT"),
            ("section line", RED, 0.35, "dashdot", "V-PROP-SECT"),
            ("section quarter", RED, 0.25, "dashed", "V-PROP-SECT"),
            ("section sixteenth", RED, 0.18, "dotted", "V-PROP-SECT"),
            ("property", BLUE, 0.5, "phantom", "V-PROP"),
            ("parcel", BLUE, 0.35, "", "V-PROP"),
            ("boundary exterior", RED, 0.5, "", "C-TOPO-BNDY"),
            ("boundary interior", RED, 0.35, "dashed", "C-TOPO-BNDY"),
            ("pad top|^pad$|pad edge", ORANGE, 0.35, "", "C-GRAD-PADS"),
            ("pad breakline", ORANGE, 0.18, "", "C-GRAD-PADS"),
            ("silt fence", ORANGE, 0.35, "dashed", "C-EROS"),
            ("fiber roll", BROWN, 0.5, "dashdot", "C-EROS"),
            ("limit of disturbance", RED, 0.5, "phantom", "C-EROS"),
            ("^(transverse line|dnc.*|null.*)$", SLATE, 0.13, "dotted", ""),
        ];
        t.iter().map(|(p, color, weight, lt, layer)| Rule { re: js::js_regex(p, false), color, weight: *weight, lt, layer }).collect()
    })
}

fn component_fill() -> &'static Vec<(Option<fancy_regex::Regex>, &'static str)> {
    static V: OnceLock<Vec<(Option<fancy_regex::Regex>, &'static str)>> = OnceLock::new();
    V.get_or_init(|| {
        [
            ("pavement|surface course", "#616161"),
            ("binder", "#757575"),
            ("subbase", "#bcaaa4"),
            ("base", "#a1887f"),
            ("concrete|curb|gutter|sidewalk|coping|footing", "#b0bec5"),
            ("steel|sheet|barrier", "#7986cb"),
            ("removal|milling|excavation|cut|unsuitable", "#ef9a9a"),
            ("fill|embankment|backfill", "#a5d6a7"),
            ("rip|rock|armor|block", "#90a4ae"),
        ]
        .into_iter()
        .map(|(p, c)| (js::js_regex(p, false), c))
        .collect()
    })
}
fn numbered(t: &str, name: &str) -> Option<f64> {
    match (t, name) {
        ("Surface triangles" | "Terrain triangles", "Surface A") => Some(211.0),
        ("Surface triangles" | "Terrain triangles", "Surface B") => Some(141.0),
        ("Surface triangles" | "Terrain triangles", "Surface C") => Some(121.0),
        ("Profile line", "Wall top") => Some(6.0),
        ("Profile line", "Wall bottom") => Some(4.0),
        ("Profile line", "Wall grade") => Some(1.0),
        ("Profile line", "Ditch right" | "Ditch left") => Some(5.0),
        _ => None,
    }
}
fn named(name: &str) -> Option<String> {
    match name {
        "Surface A" => return Some(BLUE.into()),
        "Surface B" => return Some(GREEN.into()),
        "Surface C" => return Some(VIOLET.into()),
        _ => {}
    }
    for w in ["Alignment", "Offset Alignment", "Curve Return", "Profile"] {
        for (c, n) in HUES {
            if name == format!("{w} {c}") {
                return Some(color_number(n));
            }
        }
    }
    for w in ["Alignment", "Offset Alignment"] {
        for (l, c) in [("A", RED), ("B", BLUE), ("C", GREEN), ("D", VIOLET), ("E", ORANGE)] {
            if name == format!("{w} {l}") {
                return Some(c.to_string());
            }
        }
    }
    None
}
fn node(name: &str) -> (&'static str, &'static str) {
    match name {
        "As-built point" => ("square", GREEN),
        "Boundary point" => ("circle", BLUE),
        "Control point" => ("triangle", RED),
        "DNC point" => ("x", GRAY),
        "Survey point" => ("circle-cross", SLATE),
        _ => ("cross", SLATE),
    }
}
fn erosion_point(name: &str) -> &'static str {
    match name {
        "Inlet protection" => "square",
        "Stabilized entrance" => "diamond",
        "Check dam" => "x",
        "Sediment trap" => "triangle",
        "Concrete washout" => "circle",
        _ => "circle",
    }
}
fn area(name: &str) -> &'static str {
    match name {
        "Erosion matting" => BROWN,
        "Seeding" => GREEN,
        "Mulch" => ORANGE,
        "Stockpile" => SLATE,
        _ => BROWN,
    }
}
fn symbol_looks() -> &'static Vec<(Option<fancy_regex::Regex>, &'static str, &'static str)> {
    static V: OnceLock<Vec<(Option<fancy_regex::Regex>, &'static str, &'static str)>> = OnceLock::new();
    V.get_or_init(|| {
        [
            ("^Communication", "square", ORANGE),
            ("^Electrical", "diamond", RED),
            ("^(Natural Gas|Petro)", "diamond", "#b8860b"),
            ("^Water", "circle", BLUE),
            ("^Irrigation", "circle", VIOLET),
            ("^Sanitary", "circle-cross", GREEN),
            ("^Storm", "square", TEAL),
            ("^(Monument|Reference)", "triangle", RED),
            ("^(Traffic|Lighting)", "x", SLATE),
            ("^(Landscape|Wetland)", "circle", GREEN),
            ("^(Geotech|Structure)", "circle-cross", BROWN),
        ]
        .into_iter()
        .map(|(p, a, b)| (js::js_regex(p, false), a, b))
        .collect()
    })
}
fn line_type(t: &str) -> bool {
    !js::test(re!("(data|point|points|node|title|label|description|elevation|name|extra|offset$|station$|triangles|Component|Area)", i), t)
        || js::test(re!("^(Alignment line|Offset alignment)$"), t)
}

/// A look as the JS builds it before cleaning: the keys it sets.
type Look = Map<String, Value>;
fn look(parts: &[(&str, Value)]) -> Look {
    parts.iter().map(|(k, v)| ((*k).to_string(), v.clone())).collect()
}
fn was_called(t: &str, shown: &str) -> Option<String> {
    NAME_ALIASES.iter().find(|(k, _)| *k == js::lower(t)).and_then(|(_, m)| m.iter().find(|(_, now)| *now == shown)).map(|(was, _)| {
        let mut c = was.chars();
        c.next().map_or(String::new(), |f| format!("{}{}", f.to_uppercase(), c.as_str()))
    })
}
fn design_look(t: &str, shown: &str) -> Look {
    let name = was_called(t, shown).unwrap_or_else(|| shown.to_string());
    let name = name.as_str();
    if name == D {
        return Look::new();
    }
    if let Some(n) = numbered(t, name) {
        let mut l = look(&[("color", json!(color_number(n))), ("weight", json!(0.35))]);
        if name == "Wall grade" {
            l.insert("linetype".into(), json!("dashed"));
        }
        return l;
    }
    if let Some(c) = named(name) {
        return look(&[("color", json!(c)), ("weight", json!(0.35))]);
    }
    if t == "Point node" {
        let (sym, color) = node(name);
        return look(&[("pointSymbol", json!(sym)), ("color", json!(color)), ("pointScale", json!(1))]);
    }
    if t == "Erosion Point" {
        return look(&[
            ("pointSymbol", json!(erosion_point(name))),
            ("color", json!(ORANGE)),
            ("pointScale", json!(1.5)),
            ("layer", json!("C-EROS")),
        ]);
    }
    if t == "Erosion Area" {
        let c = area(name);
        return look(&[
            ("color", json!(c)),
            ("fill", json!(true)),
            ("fillColor", json!(c)),
            ("transparency", json!(75)),
            ("layer", json!("C-EROS")),
        ]);
    }
    let n = js::lower(name);
    if t == "Point symbol" {
        let (sym, color) =
            symbol_looks().iter().find(|(re, _, _)| js::test(re.as_ref(), name)).map_or(("cross", SLATE), |(_, a, b)| (*a, *b));
        return look(&[("pointSymbol", json!(sym)), ("color", json!(color)), ("pointScale", json!(1))]);
    }
    if t == "Template Component" {
        return match component_fill().iter().find(|(re, _)| js::test(re.as_ref(), &n)) {
            Some((_, f)) => look(&[("color", json!(SLATE)), ("weight", json!(0.18)), ("fillColor", json!(f)), ("transparency", json!(55))]),
            None => Look::new(),
        };
    }
    if t == "Profile line" {
        if n == "wall grade" {
            return look(&[("color", json!(GREEN)), ("weight", json!(0.35)), ("linetype", json!("dashed"))]);
        }
        return look(&[("color", json!(if n.starts_with("wall") { SLATE } else { BLUE })), ("weight", json!(0.35))]);
    }
    if name == "Pad daylight dashed" {
        return look(&[("color", json!(GREEN)), ("weight", json!(0.18)), ("linetype", json!("dashed")), ("layer", json!("C-GRAD-DAYL"))]);
    }
    if t == "Pad daylight" {
        return look(&[("color", json!(GREEN)), ("weight", json!(0.25)), ("layer", json!("C-GRAD-DAYL"))]);
    }
    for (k, c) in [("pad top gravel", BROWN), ("pad top pavement", SLATE), ("pad top concrete", TEAL)] {
        if n == k {
            return look(&[("color", json!(c)), ("weight", json!(0.35)), ("layer", json!("C-GRAD-PADS"))]);
        }
    }
    match rules().iter().find(|r| js::test(r.re.as_ref(), &n)) {
        Some(r) => look(&[("color", json!(r.color)), ("weight", json!(r.weight)), ("linetype", json!(r.lt)), ("layer", json!(r.layer))]),
        None => Look::new(),
    }
}
fn layer_of(t: &str, name: &str) -> &'static str {
    LAYERS
        .iter()
        .find(|(k, _)| *k == t)
        .and_then(|(_, s)| s.split(';').filter_map(|p| p.split_once('=')).find(|(n, _)| *n == name).map(|(_, l)| l))
        .unwrap_or("")
}
fn existing_look(t: &str, name: &str, design: &Look) -> Look {
    if t.starts_with("Surface ") && name == D {
        return Look::new();
    }
    let mut out = look(&[("color", json!(GRAY)), ("weight", json!(0.18))]);
    let own = layer_of(t, name);
    if !own.is_empty() {
        let o = if t.starts_with("Alignment ") && t != "Alignment line" { own.replacen("-LINE-", "-", 1) } else { own.to_string() };
        out.insert("layer".into(), json!(format!("X{}", &o[1..])));
    } else if let Some(Value::String(l)) = design.get("layer").filter(|v| truthy_v(v)) {
        out.insert("layer".into(), json!(format!("{l}-E")));
    }
    if let Some(v) = design.get("pointSymbol").filter(|v| truthy_v(v)) {
        out.insert("pointSymbol".into(), v.clone());
        if let Some(s) = design.get("pointScale") {
            out.insert("pointScale".into(), s.clone());
        }
    }
    if design.get("fillColor").is_some_and(truthy_v) {
        out.insert("fillColor".into(), json!(GRAY));
        out.insert("transparency".into(), json!(80));
    }
    if design.get("fill").is_some_and(truthy_v) {
        out.insert("fill".into(), json!(true));
    }
    if line_type(t) {
        out.insert("linetype".into(), json!("dashed"));
    }
    out
}
fn truthy_v(v: &Value) -> bool {
    js::truthy(Some(v))
}

/// A style in use: the record, and whether it is the ready one as shipped / one the revised standard no longer lists.
#[derive(Clone, Debug)]
pub struct Style {
    pub rec: Record,
    pub shipped: bool,
    pub retired: bool,
}
fn retired_names(t: &str) -> Vec<String> {
    match t {
        "Pad top" | "Pad daylight" => vec!["Pad".into()],
        "Alignment line" => ABC("Alignment"),
        "Offset alignment" => ABC("Offset Alignment"),
        "Profile line" => ABC("Alignment"),
        "Linear feature" => list(OLD_LINEAR_TEXT),
        _ => vec![],
    }
}
fn make_ready() -> &'static Vec<Style> {
    static R: OnceLock<Vec<Style>> = OnceLock::new();
    R.get_or_init(|| {
        let mut ready = Vec::new();
        for (_, types) in catalog() {
            for (t, names) in types {
                for name in names {
                    let mut d = design_look(t, name);
                    let own = if name == D { "" } else { layer_of(t, name) };
                    if !own.is_empty() {
                        d.insert("layer".into(), json!(own));
                    }
                    let e = existing_look(t, name, &d);
                    let side = |v: &Look| Value::Object(VIEWS.iter().map(|k| ((*k).to_string(), Value::Object(v.clone()))).collect());
                    let o = json!({ "type": t, "name": name, "design": side(&d), "existing": side(&e) });
                    if let Some(rec) = clean_record(&o) {
                        let retired = retired_names(t).contains(name);
                        ready.push(Style { rec, shipped: true, retired });
                    }
                }
            }
        }
        ready
    })
}
/// `readyStyles()`: a copy of the ready standard.
pub fn ready_styles() -> Vec<Record> {
    make_ready().iter().map(|s| s.rec.clone()).collect()
}

/// `stylesOf(state)`: the styles in use in a drawing: the ready ones and the drawing's changes.
pub fn styles_of(state: Option<&Value>) -> Vec<Style> {
    let changes = js::arr(state.and_then(|s| s.get("elementStyles")));
    if changes.is_empty() {
        return make_ready().clone();
    }
    let mut v: Vec<Option<Style>> = make_ready().iter().cloned().map(Some).collect();
    let mut at: HashMap<String, usize> = v.iter().enumerate().filter_map(|(i, s)| s.as_ref().map(|s| (s.rec.key(), i))).collect();
    for c in changes {
        let Some(r) = clean_record(c) else { continue };
        let k = r.key();
        if r.gone {
            if let Some(i) = at.remove(&k) {
                v[i] = None;
            }
        } else if let Some(&i) = at.get(&k) {
            v[i] = Some(Style { rec: r, shipped: false, retired: false });
        } else {
            at.insert(k, v.len());
            v.push(Some(Style { rec: r, shipped: false, retired: false }));
        }
    }
    v.into_iter().flatten().collect()
}

fn index_of(styles: &[Style]) -> HashMap<String, &Style> {
    styles.iter().map(|s| (s.rec.key(), s)).collect()
}
fn fallback(t: &str) -> Option<&'static str> {
    match t {
        "template feature" | "pad wall" => Some("linear feature"),
        "point node" => Some("point symbol"),
        "curve returns" => Some("offset alignment"),
        _ => None,
    }
}
/// `findStyle`: the record of a type and name; a name the type does not have falls back to its Default; else None.
pub fn find_style<'a>(styles: &'a [Style], t: &str, name: Option<&str>) -> Option<&'a Style> {
    let m = index_of(styles);
    let tl = js::lower(&type_now(t));
    let nm = name.filter(|n| !n.is_empty()).unwrap_or(D);
    let n = js::lower(&name_now(t, nm));
    let own = m.get(&format!("{tl}\n{n}")).copied();
    let other = fallback(&tl).and_then(|f| m.get(&format!("{f}\n{n}")).copied());
    if let Some(o) = own {
        if !(other.is_some() && o.shipped && !other.is_some_and(|x| x.shipped)) {
            return Some(o);
        }
    }
    other.or(own).or_else(|| m.get(&format!("{tl}\n{}", js::lower(D))).copied())
}
/// `viewOf`: a view of a style, Design or Existing (empty = draw the element as without a style).
pub fn view_of(styles: &[Style], t: &str, name: Option<&str>, existing: bool, view: &str) -> View {
    let Some(s) = find_style(styles, t, name) else { return View::default() };
    let side = if existing { &s.rec.existing } else { &s.rec.design };
    VIEWS.iter().position(|v| *v == view).and_then(|i| side.get(i)).cloned().unwrap_or_default()
}
/// `namesOf`: the names a dropdown offers for one or more types.
pub fn names_of(styles: &[Style], types: &[&str]) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for t in types {
        for r in styles {
            if r.rec.type_ == *t && !r.retired && seen.insert(js::lower(&r.rec.name)) {
                out.push(r.rec.name.clone());
            }
        }
    }
    out
}
/// `ownershipType`: the ownership type that has a name (a parcel may take any ownership line).
pub fn ownership_type(styles: &[Style], name: Option<&str>) -> String {
    let m = index_of(styles);
    let n = js::lower(name.unwrap_or(""));
    catalog()
        .iter()
        .find(|c| c.0 == "ownership")
        .and_then(|c| c.1.iter().map(|t| t.0.as_str()).find(|t| m.contains_key(&format!("{}\n{n}", js::lower(t)))))
        .unwrap_or("Ownership parcel")
        .to_string()
}
/// `diffStyles`: what a drawing keeps for a whole list: the records that differ from the ready ones, and the ready ones taken out.
pub fn diff_styles(styles: &[Value]) -> Vec<Record> {
    let mut ready: Vec<Option<&Record>> = make_ready().iter().map(|s| Some(&s.rec)).collect();
    let at: HashMap<String, usize> = ready.iter().enumerate().filter_map(|(i, r)| r.map(|r| (r.key(), i))).collect();
    let mut out: Vec<Record> = Vec::new();
    for o in styles {
        let Some(r) = clean_record(o) else { continue };
        if r.gone {
            continue;
        }
        let was = at.get(&r.key()).and_then(|&i| ready.get_mut(i).and_then(Option::take));
        if was.is_none_or(|w| w.json_text() != r.json_text()) {
            out.push(r);
        }
    }
    for r in ready.into_iter().flatten() {
        out.push(Record { type_: r.type_.clone(), name: r.name.clone(), gone: true, ..Record::default() });
    }
    out.truncate(MAX_RECORDS);
    out
}
fn store(state: &mut Value, changes: Vec<Record>) {
    if let Some(o) = state.as_object_mut() {
        if changes.is_empty() {
            o.remove("elementStyles");
        } else {
            o.insert("elementStyles".into(), Value::Array(changes.iter().map(Record::to_value).collect()));
        }
    }
}
fn stored(state: &Value) -> Vec<Record> {
    js::arr(state.get("elementStyles")).iter().filter_map(clean_record).collect()
}
/// `setStyle`: add or replace one style.
pub fn set_style(state: &mut Value, rec: &Value) -> bool {
    let Some(r) = clean_record(rec) else { return false };
    if r.gone {
        return false;
    }
    let was = make_ready().iter().find(|x| x.rec.key() == r.key());
    let mut rest: Vec<Record> = stored(state).into_iter().filter(|x| x.key() != r.key()).collect();
    if was.is_some_and(|w| w.rec.json_text() == r.json_text()) {
        store(state, rest);
    } else {
        rest.push(r);
        let n = rest.len();
        let rest = rest.split_off(n.saturating_sub(MAX_RECORDS));
        store(state, rest);
    }
    true
}
/// `deleteStyle`: take a style out. A type's Default stays.
pub fn delete_style(state: &mut Value, t: &str, name: &str) -> bool {
    if js::lower(name) == js::lower(D) {
        return false;
    }
    let key = key_of(&clean_name_s(t), &clean_name_s(name));
    let mut rest: Vec<Record> = stored(state).into_iter().filter(|x| x.key() != key).collect();
    if let Some(w) = make_ready().iter().find(|x| x.rec.key() == key) {
        rest.push(Record { type_: w.rec.type_.clone(), name: w.rec.name.clone(), gone: true, ..Record::default() });
    }
    store(state, rest);
    true
}
pub fn reset_style(state: &mut Value, t: &str, name: &str) {
    let key = key_of(&clean_name_s(t), &clean_name_s(name));
    let rest: Vec<Record> = stored(state).into_iter().filter(|x| x.key() != key).collect();
    store(state, rest);
}
pub fn reset_all(state: &mut Value) {
    if let Some(o) = state.as_object_mut() {
        o.remove("elementStyles");
    }
}
pub fn is_ready_style(t: &str, name: &str) -> bool {
    let k = key_of(t, name);
    make_ready().iter().any(|x| x.rec.key() == k)
}
pub fn is_changed(state: &Value, t: &str, name: &str) -> bool {
    let k = key_of(t, name);
    js::arr(state.get("elementStyles")).iter().any(|x| key_of(&js::string_of(x.get("type")), &js::string_of(x.get("name"))) == k)
}

// ---------- CSV (the workbook's column headings) ----------

const FIELD: [(&str, &str); 11] = [
    ("layer", "layer"),
    ("color", "color"),
    ("line type", "linetype"),
    ("line weight", "weight"),
    ("point node symbol", "pointSymbol"),
    ("point scale", "pointScale"),
    ("fill on", "fill"),
    ("fill color", "fillColor"),
    ("fill transparency", "transparency"),
    ("text font", "textFont"),
    ("text font height", "textHeight"),
];
fn field_of(col: &str) -> Option<&'static str> {
    FIELD.iter().find(|(c, _)| *c == col).map(|(_, k)| *k)
}
fn view_head(v: &str) -> &'static str {
    VIEW_HEAD.iter().find(|(k, _)| *k == v).map_or("", |(_, h)| h)
}
struct Col {
    side: usize,
    view: usize,
    col: &'static str,
    head: String,
}
fn cols() -> &'static Vec<Col> {
    static C: OnceLock<Vec<Col>> = OnceLock::new();
    C.get_or_init(|| {
        let mut v = Vec::new();
        for side in 0..2 {
            for (vi, view) in VIEWS.iter().enumerate() {
                for col in COLUMNS {
                    let head = format!("{}{} {col}", if side == 1 { "Existing " } else { "" }, view_head(view));
                    v.push(Col { side, view: vi, col, head });
                }
            }
        }
        v
    })
}
pub const CLASS_HEAD: &str = "Classification for export";
pub const IFC_HEAD: &str = "IFC class";
pub fn csv_head() -> Vec<String> {
    let mut v = vec!["Element type".to_string(), "Name".to_string(), CLASS_HEAD.to_string()];
    v.extend(cols().iter().map(|c| c.head.clone()));
    v.push(IFC_HEAD.to_string());
    v
}
fn quote(v: &str) -> String {
    let s = if js::test(re!("^[=+@\\t]"), v) { format!("'{v}") } else { v.to_string() };
    if js::test(re!("[\",\\r\\n;]"), &s) || js::test(re!("^\\s|\\s$"), &s) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s }
}
fn cell(view: &View, col: &str) -> String {
    if let Some(k) = field_of(col) {
        if let Some(t) = view.field_text(k) {
            return t;
        }
    }
    view.more.iter().find(|(c, _)| c == col).map(|(_, v)| v.clone()).unwrap_or_default()
}
/// `toCsv`: the styles as the workbook's CSV (retired ones left out).
pub fn to_csv(styles: &[Style]) -> String {
    let mut rows = vec![csv_head().iter().map(|h| quote(h)).collect::<Vec<_>>().join(",")];
    for s in styles.iter().filter(|s| !s.retired) {
        let r = &s.rec;
        let mut row = vec![quote(&r.type_), quote(&r.name), quote(&class_of(Some(r)))];
        for c in cols() {
            let side = if c.side == 1 { &r.existing } else { &r.design };
            row.push(quote(&side.get(c.view).map(|v| cell(v, c.col)).unwrap_or_default()));
        }
        row.push(quote(&ifc_of(Some(r))));
        rows.push(row.join(","));
    }
    format!("{}\r\n", rows.join("\r\n"))
}
/// `parseCsv`: CSV text into rows of cells. The separator is the first of `,` `;` tab found in the heading line.
pub fn parse_csv(text: &str) -> Vec<Vec<String>> {
    let s = text.strip_prefix('\u{feff}').unwrap_or(text);
    let end = s.find(['\r', '\n']).unwrap_or(s.len());
    let head = &s[..end];
    let sep = [',', ';', '\t'].into_iter().find(|c| head.contains(*c)).unwrap_or(',');
    let mut rows: Vec<Vec<String>> = Vec::new();
    let (mut row, mut v, mut q): (Vec<String>, String, bool) = (Vec::new(), String::new(), false);
    let cs: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < cs.len() {
        let c = cs[i];
        if q {
            if c == '"' {
                if cs.get(i + 1) == Some(&'"') {
                    v.push('"');
                    i += 1;
                } else {
                    q = false;
                }
            } else {
                v.push(c);
            }
            i += 1;
            continue;
        }
        if c == '"' && v.is_empty() {
            q = true;
        } else if c == sep {
            row.push(std::mem::take(&mut v));
        } else if c == '\n' || c == '\r' {
            if c == '\r' && cs.get(i + 1) == Some(&'\n') {
                i += 1;
            }
            row.push(std::mem::take(&mut v));
            rows.push(std::mem::take(&mut row));
        } else {
            v.push(c);
        }
        i += 1;
    }
    if !v.is_empty() || !row.is_empty() {
        row.push(v);
        rows.push(row);
    }
    rows.into_iter().filter(|r| r.iter().any(|x| !js::trim(x).is_empty())).collect()
}
/// One CSV row read as a record; `valued` = it fills at least one column.
#[derive(Clone, Debug)]
pub struct CsvRow {
    pub record: Record,
    pub valued: bool,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    pub row: usize,
    pub column: String,
    pub value: String,
}
#[derive(Clone, Debug, Default)]
pub struct CsvRead {
    pub ok: bool,
    pub why: Option<&'static str>,
    pub rows: Vec<CsvRow>,
    pub notes: Vec<Note>,
}
fn view_has(v: &View, k: &str) -> bool {
    match k {
        "fill" => v.fill,
        _ => v.field_text(k).is_some(),
    }
}
/// `fromCsv`: a standard from a CSV.
pub fn from_csv(text: &str) -> CsvRead {
    let all = parse_csv(text);
    let mut out = CsvRead::default();
    let norm = |h: &String| js::replace(re!("\\s+"), &js::lower(js::trim(h)), " ", true);
    let head: Vec<String> = all.first().map(|r| r.iter().map(norm).collect()).unwrap_or_default();
    let idx = |s: &str| head.iter().position(|h| h == s);
    let i_type = idx("element type");
    let i_name = idx(if head.iter().any(|h| h == "name") { "name" } else { "style name" });
    let i_class = head.iter().position(|h| h.starts_with("classification"));
    let i_ifc = idx(&js::lower(IFC_HEAD));
    let (Some(i_type), Some(i_name)) = (i_type, i_name) else {
        out.why = Some("head");
        return out;
    };
    let at: Vec<Option<usize>> = cols().iter().map(|c| idx(&js::lower(&c.head))).collect();
    let all_types = types();
    for n in 1..all.len() {
        if out.rows.len() >= MAX_RECORDS {
            break;
        }
        let line = &all[n];
        let get = |i: Option<usize>| -> String {
            match i {
                None => String::new(),
                Some(i) => {
                    let s = js::trim(line.get(i).map_or("", String::as_str)).to_string();
                    js::replace(re!("^'(?=[=+@])"), &s, "", false)
                }
            }
        };
        let mut t = fix_name(&clean_name_s(&get(Some(i_type))));
        let name = js::replace(re!("^Santiary", i), &fix_name(&clean_name_s(&get(Some(i_name)))), "Sanitary", false);
        if let Some(x) = all_types.iter().find(|x| js::lower(x) == js::lower(&t)) {
            t = x.clone();
        }
        if t.is_empty() || name.is_empty() {
            continue;
        }
        let cls = js::replace(re!("-Defaule$"), &get(i_class), "-Default", false);
        let mut raw = Map::new();
        raw.insert("type".into(), json!(t));
        raw.insert("name".into(), json!(name));
        raw.insert("cls".into(), json!(cls));
        raw.insert("ifc".into(), json!(get(i_ifc)));
        let mut sides: [[Map<String, Value>; 4]; 2] = Default::default();
        let mut mores: [[Map<String, Value>; 4]; 2] = Default::default();
        let mut touched: [[bool; 4]; 2] = [[false; 4]; 2];
        let mut valued = false;
        for (ci, c) in cols().iter().enumerate() {
            let v = get(at.get(ci).copied().flatten());
            if v.is_empty() {
                continue;
            }
            valued = true;
            touched[c.side][c.view] = true;
            let k = field_of(c.col);
            let ok = k.is_some_and(|k| {
                let probe = clean_view(Some(&json!({ k: v })));
                view_has(&probe, k) || (k == "fill" && js::test(re!("^(off|no|false|0)$", i), &v))
            });
            if let (Some(k), true) = (k, ok) {
                sides[c.side][c.view].insert(k.into(), json!(v));
            } else {
                mores[c.side][c.view].insert(c.col.into(), json!(v));
                if k.is_some() {
                    out.notes.push(Note { row: n + 1, column: c.head.clone(), value: js::slice16(&v, 60) });
                }
            }
        }
        for (si, key) in ["design", "existing"].iter().enumerate() {
            let mut o = Map::new();
            for (vi, vk) in VIEWS.iter().enumerate() {
                if touched[si][vi] {
                    let mut m = sides[si][vi].clone();
                    if !mores[si][vi].is_empty() {
                        m.insert("more".into(), Value::Object(mores[si][vi].clone()));
                    }
                    o.insert((*vk).into(), Value::Object(m));
                }
            }
            raw.insert((*key).into(), Value::Object(o));
        }
        if let Some(record) = clean_record(&Value::Object(raw)) {
            out.rows.push(CsvRow { record, valued });
        }
    }
    if out.rows.is_empty() {
        out.why = Some("empty");
    } else {
        out.ok = true;
    }
    out
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub added: usize,
    pub changed: usize,
    pub same: usize,
}
/// `importRows`: a CSV's rows into the standard in use: add and replace; nothing is taken out.
pub fn import_rows(state: &mut Value, rows: &[CsvRow]) -> Counts {
    let mut count = Counts::default();
    let mut order: Vec<String> = Vec::new();
    let mut map: HashMap<String, Record> = HashMap::new();
    for s in styles_of(Some(state)) {
        let k = s.rec.key();
        order.push(k.clone());
        map.insert(k, s.rec);
    }
    for CsvRow { record, valued } in rows {
        let k = record.key();
        let was = map.get(&k).cloned();
        let next = match &was {
            None => Some(record.clone()),
            Some(w) => {
                let base = if *valued { record } else { w };
                let mut o = base.to_value();
                if let Some(m) = o.as_object_mut() {
                    m.insert("type".into(), json!(w.type_));
                    m.insert("name".into(), json!(w.name));
                    match record.cls.as_ref().or(w.cls.as_ref()) {
                        Some(c) => m.insert("cls".into(), json!(c)),
                        None => m.remove("cls"),
                    };
                    match record.ifc.as_ref().or(w.ifc.as_ref()) {
                        Some(c) => m.insert("ifc".into(), json!(c)),
                        None => m.remove("ifc"),
                    };
                }
                clean_record(&o)
            }
        };
        if let Some(w) = &was {
            let same_json = next.as_ref().is_some_and(|n| n.json_text() == w.json_text());
            if (!*valued && record.cls.is_none() && record.ifc.is_none()) || same_json {
                count.same += 1;
                continue;
            }
        }
        if was.is_some() {
            count.changed += 1;
        } else {
            count.added += 1;
            order.push(k.clone());
        }
        if let Some(n) = next {
            map.insert(k, n);
        }
    }
    let values: Vec<Value> = order.iter().filter_map(|k| map.get(k)).map(Record::to_value).collect();
    store(state, diff_styles(&values));
    count
}

// ---------- what an element of the drawing keeps ----------

/// `styleKeys`: the keys an element stores: `es` = its style's name, `existing` = it takes the Existing side.
pub fn style_keys(o: Option<&Value>) -> Value {
    let mut m = Map::new();
    let es = clean_name(o.and_then(|x| x.get("es")));
    if !es.is_empty() {
        m.insert("es".into(), json!(es));
    }
    if o.and_then(|x| x.get("existing")) == Some(&Value::Bool(true)) {
        m.insert("existing".into(), json!(true));
    }
    Value::Object(m)
}
pub const SURFACE_PARTS: [&str; 9] =
    ["surface", "contours", "labels", "triangles", "points", "pointLabels", "breaklines", "edge", "slopes"];
/// `cleanPartStyles`: the shown-surface panel's and a terrain's own dropdowns.
pub fn clean_part_styles(o: Option<&Value>) -> Option<Value> {
    let mut m = Map::new();
    if let Some(Value::Object(src)) = o {
        for k in SURFACE_PARTS {
            let v = clean_name(src.get(k));
            if !v.is_empty() {
                m.insert(k.into(), json!(v));
            }
        }
    }
    if m.is_empty() { None } else { Some(Value::Object(m)) }
}
