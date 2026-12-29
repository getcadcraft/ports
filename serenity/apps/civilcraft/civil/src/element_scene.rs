//! element-scene.js — element styles (element-styles.js) on the plan scene, and the looks the profile, cross-section and 3D views take
//! from them. No DOM. Scenes, items, lines and states are JSON (`serde_json::Value`) so that every key survives as in the JS; the
//! styles are [`crate::element_styles`]'s.
//!
//! An item says which style draws it with `it.st = { type, name, existing }`. [`apply_element_styles`] gives each tagged item its
//! plan view's color, weight (mm), dashes, layer and text height; a filled closed line gets a fill; styled points become markers. A
//! blank view leaves the item exactly as it was. What the DXF and DWG writers need is left on the item as `it.dxf`.

use crate::element_styles::{LINETYPES, Style, View, ownership_type, view_of};
use crate::js::{arr, jnum, string_of, to_js_string, truthy};
use fancy_regex::Regex;
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::sync::LazyLock;

const DEF_MARK: &str = "#808080";
/// `PX_MM`.
pub const PX_MM: f64 = 96.0 / 25.4;

/// `LINETYPE_NAMES[key]`.
pub fn linetype_name(key: &str) -> Option<&'static str> {
    Some(match key {
        "continuous" => "CONTINUOUS",
        "dashed" => "DASHED",
        "hidden" => "HIDDEN",
        "center" => "CENTER",
        "phantom" => "PHANTOM",
        "dotted" => "DOT",
        "dashdot" => "DASHDOT",
        _ => return None,
    })
}
fn linetype(key: &str) -> Option<&'static [f64]> {
    LINETYPES.iter().find(|(k, _)| *k == key).map(|(_, p)| *p)
}
/// The ACI palette of dwg/model.js: 1–9 fixed; 10–249 are 24 hues × 5 brightness levels × (full, half saturation); 250–255 greys.
fn aci_palette() -> &'static [u32; 256] {
    static T: LazyLock<[u32; 256]> = LazyLock::new(|| {
        let mut t = [0u32; 256];
        let fixed = [0x000000u32, 0xFF0000, 0xFFFF00, 0x00FF00, 0x00FFFF, 0x0000FF, 0xFF00FF, 0xFFFFFF, 0x808080, 0xC0C0C0];
        t[..10].copy_from_slice(&fixed);
        let bright = [1.0, 0.65, 0.5, 0.3, 0.15];
        for (i, slot) in t.iter_mut().enumerate().take(250).skip(10) {
            let hue = (i / 10) as f64 - 1.0;
            let k = i % 10;
            let (v, s) = (bright[k >> 1], if k & 1 == 1 { 0.5 } else { 1.0 });
            let h = (hue * 15.0) / 60.0;
            let f = h - h.floor();
            let sector = (h.floor() as i64 % 6) as usize;
            let (p, q, u) = (v * (1.0 - s), v * (1.0 - s * f), v * (1.0 - s * (1.0 - f)));
            let rgb = [[v, u, p], [q, v, p], [p, v, u], [p, q, v], [u, p, v], [v, p, q]][sector];
            *slot =
                (((rgb[0] * 255.0).floor() as u32) << 16) | (((rgb[1] * 255.0).floor() as u32) << 8) | ((rgb[2] * 255.0).floor() as u32);
        }
        let greys = [0x33u32, 0x50, 0x69, 0x82, 0xBE, 0xFF];
        for (i, g) in greys.iter().enumerate() {
            t[250 + i] = g * 0x010101;
        }
        t
    });
    &T
}
/// `nearestAci(rgb)` of dwg/model.js: the closest ACI 1..255 to a true colour (0xRRGGBB).
pub fn nearest_aci(rgb: u32) -> i64 {
    let (r, g, b) = (i64::from((rgb >> 16) & 255), i64::from((rgb >> 8) & 255), i64::from(rgb & 255));
    let (mut best, mut bd) = (7i64, i64::MAX);
    for (i, c) in aci_palette().iter().enumerate().skip(1) {
        let (dr, dg, db) = (i64::from((c >> 16) & 255) - r, i64::from((c >> 8) & 255) - g, i64::from(c & 255) - b);
        let d = dr * dr + dg * dg + db * db;
        if d < bd {
            bd = d;
            best = i as i64;
        }
    }
    best
}
/// `aciOf(color)`: `nearestAci(parseInt(c.slice(1), 16))`.
fn aci_of(c: &str) -> i64 {
    let digits: String = c.chars().skip(1).take_while(char::is_ascii_hexdigit).collect();
    nearest_aci(u32::from_str_radix(&digits, 16).unwrap_or(0))
}

/// `dxfLinetypes(mmPerUnit)` → `[{ name, description, pattern }]`, the pattern in drawing units (+ dash, − gap).
pub fn dxf_linetypes(mm_per_unit: f64) -> Vec<Value> {
    LINETYPES
        .iter()
        .filter(|(_, p)| !p.is_empty())
        .map(|(k, p)| {
            let pat: Vec<Value> = p.iter().enumerate().map(|(i, v)| jnum((if i % 2 == 1 { -v } else { *v }) / mm_per_unit)).collect();
            json!({ "name": linetype_name(k), "description": k, "pattern": pat })
        })
        .collect()
}

/// `viewIsBlank(v)`: a view that sets nothing (`more` does not count).
pub fn view_is_blank(v: &View) -> bool {
    v.layer.is_none()
        && v.color.is_none()
        && v.linetype.is_none()
        && v.weight.is_none()
        && v.point_symbol.is_none()
        && v.point_scale.is_none()
        && !v.fill
        && v.fill_color.is_none()
        && v.transparency.is_none()
        && v.text_font.is_none()
        && v.text_height.is_none()
}

/// What the shown surface's display panel styles, by plan layer: (type after "Surface ", which dropdown).
fn surface_layer(layer: &str) -> Option<(&'static str, &'static str)> {
    Some(match layer {
        "C-TOPO-MAJR" => ("Surface contour major", "contours"),
        "C-TOPO-MINR" => ("Surface contour minor", "contours"),
        "C-TOPO-TEXT" => ("Surface contour major", "labels"),
        "C-TOPO-TINN" => ("Surface triangles", "triangles"),
        "C-TOPO-BNDY" => ("Surface boundary", "edge"),
        "C-TOPO-SLOP" => ("Surface slope arrows", "slopes"),
        "C-TOPO-BRKL" => ("Surface breaklines", "breaklines"),
        "V-NODE" => ("Surface points", "points"),
        "V-NODE-TEXT" => ("Point name", "pointLabels"),
        _ => return None,
    })
}
/// `tagSurface(items, es, existing)`: the shown surface's items (by their layer) take `st = { type, name, existing }`.
pub fn tag_surface(items: &mut [Value], es: &Value, existing: bool) {
    for it in items.iter_mut() {
        if truthy(it.get("st")) {
            continue;
        }
        let Some((ty, key)) = surface_layer(&string_of(it.get("layer"))) else { continue };
        let pick = |k: &str| es.get(k).filter(|v| truthy(Some(v))).map(|v| to_js_string(v));
        let name = pick(key).or_else(|| pick("surface")).unwrap_or_default();
        let points = key == "points" || key == "pointLabels";
        let ex = existing && (!points || !name.is_empty());
        if let Some(o) = it.as_object_mut() {
            o.insert("st".into(), json!({ "type": ty, "name": name, "existing": ex }));
        }
    }
}

struct Group {
    layer: String,
    marker: Value,
    unit: f64,
    x: Vec<Value>,
    y: Vec<Value>,
    z: Vec<Value>,
}
fn name_of(v: Option<&Value>) -> Option<String> {
    v.filter(|x| truthy(Some(x))).map(to_js_string)
}
fn z_or0(v: Option<&Value>) -> Value {
    if truthy(v) { v.cloned().unwrap_or(Value::Null) } else { json!(0) }
}

/// `applyElementStyles(scene, styles, { mmPerUnit })` → the scene: `{ layers: [{ name, token, aci, label }], items }`.
pub fn apply_element_styles(scene: &mut Value, styles: &[Style], mm_per_unit: f64) {
    let src: Vec<(String, Value)> = arr(scene.get("layers")).iter().map(|l| (string_of(l.get("name")), l.clone())).collect();
    let mut added: Vec<(String, Value)> = Vec::new();
    let unit = 1.0 / mm_per_unit;
    let mut to_layer = |it_layer: &mut String, view: &View| {
        let Some(vl) = view.layer.as_ref().filter(|l| !l.is_empty()) else { return };
        if vl == it_layer {
            return;
        }
        if !src.iter().any(|(n, _)| n == vl) && !added.iter().any(|(n, _)| n == vl) {
            let from = src.iter().find(|(n, _)| n == it_layer).map(|(_, l)| l);
            let token = from.and_then(|f| f.get("token")).filter(|t| truthy(Some(t))).map_or("ink2".to_string(), to_js_string);
            let aci = match view.color.as_ref().filter(|c| !c.is_empty()) {
                Some(c) => json!(aci_of(c)),
                None => from.and_then(|f| f.get("aci")).filter(|a| !a.is_null()).cloned().unwrap_or(json!(7)),
            };
            added.push((vl.clone(), json!({ "name": vl, "token": token, "aci": aci, "label": vl })));
        }
        *it_layer = vl.clone();
    };
    let mut out: Vec<Value> = Vec::new();
    let mut fills: Vec<Value> = Vec::new();
    let mut groups: Vec<(String, Group)> = Vec::new();
    for it0 in arr(scene.get("items")) {
        let mut it = it0.clone();
        let Some(st) = it.get("st").filter(|s| truthy(Some(s))).cloned() else {
            out.push(it);
            continue;
        };
        let st_type = string_of(st.get("type"));
        let name = name_of(st.get("name"));
        let ty = if st_type == "Ownership" { ownership_type(styles, name.as_deref()) } else { st_type.clone() };
        let nm = name.clone().unwrap_or_else(|| if st_type == "Ownership" { "Parcel line".to_string() } else { String::new() });
        let view = view_of(styles, &ty, Some(&nm), truthy(st.get("existing")), "plan");
        if view_is_blank(&view) {
            out.push(it);
            continue;
        }
        let kind = string_of(it.get("kind"));
        let mut layer = string_of(it.get("layer"));
        if kind == "point" || kind == "points" {
            let symbol = view.point_symbol.clone().unwrap_or_default();
            let color = view.color.clone().unwrap_or_default();
            let scale = view.point_scale.unwrap_or(0.0);
            if symbol.is_empty() && color.is_empty() && scale == 0.0 && view.layer.as_ref().is_none_or(String::is_empty) {
                out.push(it);
                continue;
            }
            let mk = if symbol.is_empty() { "cross".to_string() } else { symbol };
            let size = (if scale != 0.0 { scale } else { 1.0 }) * 2.0;
            let mc = if color.is_empty() { DEF_MARK.to_string() } else { color };
            let mut holder = layer.clone();
            to_layer(&mut holder, &view);
            let key = format!("{}|{}|{}|{}", holder, mk, crate::js::num_to_string(size), mc);
            let gi = match groups.iter().position(|(k, _)| *k == key) {
                Some(i) => i,
                None => {
                    groups.push((
                        key,
                        Group {
                            layer: holder,
                            marker: json!({ "kind": mk, "size": jnum(size), "color": mc }),
                            unit,
                            x: vec![],
                            y: vec![],
                            z: vec![],
                        },
                    ));
                    groups.len() - 1
                }
            };
            let g = &mut groups[gi].1;
            if kind == "point" {
                g.x.push(it.get("x").cloned().unwrap_or(Value::Null));
                g.y.push(it.get("y").cloned().unwrap_or(Value::Null));
                g.z.push(z_or0(it.get("z")));
            } else {
                let skip = it.get("skip").cloned();
                for (i, p) in arr(it.get("table")).iter().enumerate() {
                    if truthy(skip.as_ref()) && truthy(skip.as_ref().and_then(|s| s.get(i))) {
                        continue;
                    }
                    g.x.push(p.get("x").cloned().unwrap_or(Value::Null));
                    g.y.push(p.get("y").cloned().unwrap_or(Value::Null));
                    let z = p.get("z").and_then(Value::as_f64).filter(|z| z.is_finite()).map_or(json!(0), |_| z_or0(p.get("z")));
                    g.z.push(z);
                }
            }
            continue;
        }
        to_layer(&mut layer, &view);
        let Some(o) = it.as_object_mut() else {
            out.push(it);
            continue;
        };
        if o.contains_key("layer") || layer != string_of(it0.get("layer")) {
            o.insert("layer".into(), json!(layer));
        }
        let vcolor = view.color.clone().filter(|c| !c.is_empty());
        if kind == "markers" {
            let m = o.get("marker").cloned().unwrap_or(Value::Null);
            let color = vcolor.clone().map_or_else(|| o.get("color").cloned().unwrap_or(Value::Null), Value::String);
            let mk = view
                .point_symbol
                .clone()
                .filter(|s| !s.is_empty())
                .map_or_else(|| m.get("kind").cloned().unwrap_or(Value::Null), Value::String);
            let size = match view.point_scale.filter(|s| *s != 0.0) {
                Some(s) => jnum(s * 2.0),
                None => m.get("size").cloned().unwrap_or(Value::Null),
            };
            o.insert("marker".into(), json!({ "kind": mk, "size": size, "color": color }));
            o.insert("color".into(), color);
            out.push(it);
            continue;
        }
        if let Some(c) = &vcolor {
            o.insert("color".into(), json!(c));
        }
        if kind == "text" {
            if let Some(h) = view.text_height.filter(|h| *h != 0.0) {
                o.insert("mm".into(), jnum(h));
            }
            if let Some(f) = view.text_font.clone().filter(|f| !f.is_empty()) {
                o.insert("font".into(), json!(f));
            }
            if let Some(c) = &vcolor {
                o.insert("dxf".into(), json!({ "color": aci_of(c) }));
            }
            out.push(it);
            continue;
        }
        if kind != "poly" && kind != "arc" && kind != "segs" {
            out.push(it);
            continue;
        }
        let weight = view.weight.filter(|w| *w != 0.0);
        if let Some(w) = weight {
            o.insert("width".into(), jnum(w));
        }
        if kind == "segs" {
            out.push(it);
            continue;
        }
        let lt = view.linetype.clone().filter(|l| !l.is_empty());
        if let Some(l) = &lt {
            o.insert("dash".into(), json!(linetype(l).unwrap_or(&[])));
            o.remove("dashed");
        } else if truthy(o.get("dashed")) && (vcolor.is_some() || weight.is_some()) {
            o.insert("dash".into(), json!(linetype("dashed").unwrap_or(&[])));
        }
        let mut dxf = Map::new();
        if let Some(c) = &vcolor {
            dxf.insert("color".into(), json!(aci_of(c)));
        }
        if let Some(l) = &lt {
            dxf.insert("ltype".into(), json!(linetype_name(l)));
        }
        if let Some(w) = weight {
            dxf.insert("lw".into(), jnum(crate::js::round(w * 100.0)));
        }
        if !dxf.is_empty() {
            o.insert("dxf".into(), Value::Object(dxf));
        }
        let pts = o.get("pts").cloned().unwrap_or(Value::Null);
        if view.fill && kind == "poly" && truthy(o.get("closed")) && arr(Some(&pts)).len() > 2 {
            let color = view.fill_color.clone().filter(|c| !c.is_empty()).or(vcolor.clone()).unwrap_or_else(|| DEF_MARK.to_string());
            fills.push(json!({ "layer": layer, "kind": "fill", "pts": pts, "color": color, "strength": jnum(100.0 - view.transparency.unwrap_or(60.0)) }));
        }
        out.push(it);
    }
    let marks: Vec<Value> = groups
        .into_iter()
        .map(|(_, g)| json!({ "layer": g.layer, "kind": "markers", "marker": g.marker, "color": g.marker["color"], "unit": jnum(g.unit), "x": g.x, "y": g.y, "z": g.z }))
        .collect();
    let items: Vec<Value> = if !fills.is_empty() || !marks.is_empty() { fills.into_iter().chain(out).chain(marks).collect() } else { out };
    if let Some(o) = scene.as_object_mut() {
        o.insert("items".into(), Value::Array(items));
        if !added.is_empty() {
            let mut layers: Vec<Value> = arr(o.get("layers")).to_vec();
            layers.extend(added.into_iter().map(|(_, l)| l));
            o.insert("layers".into(), Value::Array(layers));
        }
    }
}

/// `codeStyles(templates)`: a template corridor's (or feature template's) point codes that have an element style: `{ code: st }`, or `None`.
pub fn code_styles(templates: Option<&Value>) -> Option<Map<String, Value>> {
    let mut out = Map::new();
    let mut any = false;
    for tpl in arr(templates) {
        for p in arr(tpl.get("points")) {
            if truthy(p.get("es")) || truthy(p.get("existing")) {
                let es = p.get("es").filter(|e| truthy(Some(e))).map_or(String::new(), to_js_string);
                out.insert(
                    string_of(p.get("code")),
                    json!({ "type": "Template feature", "name": es, "existing": truthy(p.get("existing")) }),
                );
                any = true;
            }
        }
    }
    any.then_some(out)
}
static LR_SUFFIX: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"_[LR](\.\d+)?$").ok());
static DIGITS_END: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"\d+$").ok());
fn replace_end(re: &LazyLock<Option<Regex>>, s: &str) -> String {
    match re.as_ref().and_then(|r| r.find(s).ok().flatten()) {
        Some(m) => s[..m.start()].to_string(),
        None => s.to_string(),
    }
}
/// `lineStyle(codes, key)`: a corridor line's key ('FL2_L.3') → its point's style (a repeated point 'FL2' takes 'FL' when it has none).
pub fn line_style(codes: Option<&Map<String, Value>>, key: &str) -> Option<Value> {
    let codes = codes?;
    let code = replace_end(&LR_SUFFIX, key);
    if let Some(s) = codes.get(&code).filter(|s| truthy(Some(s))) {
        return Some(s.clone());
    }
    codes.get(&replace_end(&DIGITS_END, &code)).filter(|s| truthy(Some(s))).cloned()
}

/// `lookOf(styles, type, name, existing, view)`: a style's look in one view for the views that paint their own lines: `{ color,
/// weight (mm), dash (mm), fill, alpha }`, only what the style sets; `None` when it sets nothing.
pub fn look_of(styles: &[Style], ty: &str, name: Option<&str>, existing: bool, view: &str) -> Option<Value> {
    let t = if ty == "Ownership" { ownership_type(styles, name) } else { ty.to_string() };
    let v = view_of(styles, &t, name, existing, view);
    if view_is_blank(&v) {
        return None;
    }
    let mut out = Map::new();
    if let Some(c) = v.color.as_ref().filter(|c| !c.is_empty()) {
        out.insert("color".into(), json!(c));
    }
    if let Some(w) = v.weight.filter(|w| *w != 0.0) {
        out.insert("weight".into(), jnum(w));
    }
    if let Some(l) = v.linetype.as_ref().filter(|l| !l.is_empty()) {
        out.insert("dash".into(), json!(linetype(l).unwrap_or(&[])));
    }
    if v.fill {
        let c = v
            .fill_color
            .clone()
            .filter(|c| !c.is_empty())
            .or(v.color.clone().filter(|c| !c.is_empty()))
            .unwrap_or_else(|| DEF_MARK.to_string());
        out.insert("fill".into(), json!(c));
        out.insert("alpha".into(), jnum(1.0 - v.transparency.unwrap_or(60.0) / 100.0));
    }
    (!out.is_empty()).then_some(Value::Object(out))
}
fn look_v(styles: &[Style], ty: &str, name: Option<&Value>, existing: bool, view: &str) -> Value {
    look_of(styles, ty, name_of(name).as_deref(), existing, view).unwrap_or(Value::Null)
}
/// `strokeOf(look, color, width, dash)`: a canvas look: (color, width px, dash px) from a look (mm) and what the view would use without one.
pub fn stroke_of(look: Option<&Value>, color: &str, width: f64, dash: Option<Vec<f64>>) -> (String, f64, Option<Vec<f64>>) {
    let l = look.filter(|l| !l.is_null());
    let c = l.and_then(|l| l.get("color")).filter(|c| truthy(Some(c))).map_or_else(|| color.to_string(), to_js_string);
    let w = match l.and_then(|l| l.get("weight")).filter(|w| truthy(Some(w))).and_then(Value::as_f64) {
        Some(w) => crate::js::max(0.8, w * PX_MM),
        None => width,
    };
    let d = match l.and_then(|l| l.get("dash")).filter(|d| truthy(Some(d))) {
        Some(d) => Some(arr(Some(d)).iter().map(|v| crate::js::numf(Some(v)) * PX_MM).collect()),
        None => dash,
    };
    (c, w, d)
}

fn get_path<'a>(v: &'a Value, path: &[&str]) -> Option<&'a Value> {
    let mut cur = v;
    for k in path {
        cur = cur.get(*k)?;
    }
    Some(cur)
}
/// A JS property key from a value (`String(v)`).
fn prop_key(v: Option<&Value>) -> String {
    string_of(v)
}
fn id_key(v: Option<&Value>) -> String {
    v.map_or_else(|| "undefined".to_string(), Value::to_string)
}
fn by_id(list: Option<&Value>) -> HashMap<String, Value> {
    arr(list).iter().map(|x| (id_key(x.get("id")), x.clone())).collect()
}

/// `profileLooks(state, styles, a)`: the profile view's looks: the existing ground, the active and the other profiles, the feature
/// lines that cross. `a` is the active alignment (or `Null`).
pub fn profile_looks(state: &Value, styles: &[Style], a: &Value) -> Value {
    let of = |ty: &str, name: Option<&Value>, existing: bool| look_v(styles, ty, name, existing, "profile");
    static ANNOT: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"^Profile [A-Z]").ok());
    let a_existing = truthy(a.get("existing"));
    let annot = |es: Option<&Value>| -> Value {
        let s = es.filter(|e| truthy(Some(e))).map_or(String::new(), to_js_string);
        if !ANNOT.as_ref().is_some_and(|r| r.is_match(&s).unwrap_or(false)) {
            return Value::Null;
        }
        let mut m = Map::new();
        for p in ["VPI", "VPC", "VPT"] {
            let lc = p.to_lowercase();
            m.insert(format!("{lc}Data"), of(&format!("Profile {p} data"), es, a_existing));
            m.insert(format!("{lc}Point"), of(&format!("Profile {p} point"), es, a_existing));
        }
        Value::Object(m)
    };
    let profiles = arr(a.get("profiles"));
    let es_surface = get_path(state, &["display", "es", "surface"]);
    json!({
        "activeAnnot": annot(a.get("profEs")),
        "annot": profiles.iter().map(|p| (prop_key(p.get("id")), annot(p.get("es")))).collect::<Map<String, Value>>(),
        "eg": of("Surface profile and section display", es_surface, true),
        "active": of("Profile line", a.get("profEs"), a_existing),
        "profiles": profiles.iter().map(|p| (prop_key(p.get("id")), of("Profile line", p.get("es"), a_existing))).collect::<Map<String, Value>>(),
        "features": arr(state.get("features")).iter().map(|f| (prop_key(f.get("id")), of("Linear feature", f.get("es"), truthy(f.get("existing"))))).collect::<Map<String, Value>>(),
    })
}

/// What `sectionLooks(state, styles)` gives: the two surfaces, the pavement components by name, and the point marks by code.
pub struct SectionLooks<'a> {
    pub ground: Value,
    pub design: Value,
    pub comps: Map<String, Value>,
    codes: Option<Map<String, Value>>,
    styles: &'a [Style],
}
impl SectionLooks<'_> {
    /// `mark(code)`: the template point's dot by its point code.
    pub fn mark(&self, code: &str) -> Value {
        match line_style(self.codes.as_ref(), code) {
            Some(st) => look_v(self.styles, &string_of(st.get("type")), st.get("name"), truthy(st.get("existing")), "section"),
            None => Value::Null,
        }
    }
}
/// `sectionLooks(state, styles)`.
pub fn section_looks<'a>(state: &Value, styles: &'a [Style]) -> SectionLooks<'a> {
    let name = get_path(state, &["display", "es", "surface"]);
    let mut comps = Map::new();
    for tpl in arr(state.get("templates")) {
        for c in arr(tpl.get("components")) {
            if truthy(c.get("es")) || truthy(c.get("existing")) {
                let l = look_v(styles, "Template Component", c.get("es"), truthy(c.get("existing")), "section");
                if !l.is_null() {
                    comps.insert(string_of(c.get("name")), l);
                }
            }
        }
    }
    SectionLooks {
        ground: look_v(styles, "Surface profile and section display", name, true, "section"),
        design: look_v(styles, "Surface profile and section display", name, false, "section"),
        comps,
        codes: code_styles(state.get("templates")),
        styles,
    }
}

/// One line set of the 3D view: its key, color, the segments' end points (6 numbers a segment), and what ties segments to elements
/// (`segCode` for corridor lines, `owners` + `segOwner` for the others); `rest` keeps every other key.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Line3D {
    pub key: String,
    pub color: Option<String>,
    pub positions: Vec<f32>,
    pub seg_code: Option<Vec<String>>,
    pub owners: Option<Vec<Value>>,
    pub seg_owner: Option<Vec<u32>>,
    pub rest: Map<String, Value>,
}
static TERRAIN_KEY: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"^tn:(.+)-(major|minor|tin|edge)$").ok());
static SURFACE_KEY: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"^(eg|fg)-(major|minor|tin|edge)$").ok());
fn surface_part(p: &str) -> (&'static str, &'static str) {
    match p {
        "major" => ("Surface contour major", "contours"),
        "minor" => ("Surface contour minor", "contours"),
        "tin" => ("Surface triangles", "triangles"),
        _ => ("Surface boundary", "edge"),
    }
}
fn caps(re: &LazyLock<Option<Regex>>, s: &str) -> Option<Vec<String>> {
    let c = re.as_ref()?.captures(s).ok().flatten()?;
    Some((1..c.len()).map(|i| c.get(i).map_or(String::new(), |m| m.as_str().to_string())).collect())
}
fn pos_at(p: &[f32], i: usize) -> f64 {
    p.get(i).map_or(f64::NAN, |v| f64::from(*v))
}

/// `styleLines3D(lines, state, styles)`: the 3D view's line sets with each element's own color (3D draws no weights or dashes). Sets
/// whose segments belong to elements are split by color; the shown surfaces' lines take the surface styles.
pub fn style_lines_3d(lines: &[Line3D], state: &Value, styles: &[Style]) -> Vec<Line3D> {
    let color = |ty: &str, name: Option<&Value>, existing: bool| -> Option<String> {
        look_of(styles, ty, name_of(name).as_deref(), existing, "view3d")
            .and_then(|l| l.get("color").filter(|c| truthy(Some(c))).map(to_js_string))
    };
    let features = by_id(state.get("features"));
    let alignments = by_id(state.get("alignments"));
    let pads = by_id(state.get("pads"));
    let of_owner = |ow: &Value, key: &str| -> Option<String> {
        match ow.get("kind").and_then(Value::as_str) {
            Some("feature") => {
                features.get(&id_key(ow.get("id"))).and_then(|f| color("Linear feature", f.get("es"), truthy(f.get("existing"))))
            }
            Some("alignment") => {
                alignments.get(&id_key(ow.get("id"))).and_then(|a| color("Alignment line", a.get("es"), truthy(a.get("existing"))))
            }
            Some("pad") => pads.get(&id_key(ow.get("id"))).and_then(|p| {
                let day = key == "daylight";
                color(
                    if day { "Pad daylight" } else { "Pad top" },
                    if day { p.get("esDay") } else { p.get("es") },
                    truthy(p.get("existing")),
                )
            }),
            _ => None,
        }
    };
    let es = state.get("display").and_then(|d| d.get("es")).cloned().unwrap_or(Value::Null);
    let terrains = by_id(state.get("terrains"));
    let codes = code_styles(state.get("templates"));
    let mut out: Vec<Line3D> = Vec::new();
    let along = |p: &[f32], k: usize| (0..6).map(|i| num_text(crate::js::round(pos_at(p, k * 6 + i) * 1e3))).collect::<Vec<_>>().join(",");
    let mut styled_at: std::collections::HashSet<String> = std::collections::HashSet::new();
    if codes.is_some() {
        for l in lines {
            for k in 0..l.seg_code.as_ref().map_or(0, Vec::len) {
                let code = l.seg_code.as_ref().and_then(|c| c.get(k)).cloned().unwrap_or_default();
                if let Some(st) = line_style(codes.as_ref(), &code) {
                    if color(&string_of(st.get("type")), st.get("name"), truthy(st.get("existing"))).is_some() {
                        styled_at.insert(along(&l.positions, k));
                    }
                }
            }
        }
    }
    let with_color = |l: &Line3D, c: Option<String>| Line3D { color: c, ..l.clone() };
    for l in lines {
        if let Some(m) = caps(&TERRAIN_KEY, &l.key) {
            let (_, part) = surface_part(&m[1]);
            let ty = format!("Terrain{}", &surface_part(&m[1]).0["Surface".len()..]);
            let c = terrains.get(&Value::String(m[0].clone()).to_string()).and_then(|tn| {
                let es_t = tn.get("es");
                let pick = es_t.and_then(|e| e.get(part)).filter(|v| truthy(Some(v))).or_else(|| es_t.and_then(|e| e.get("surface")));
                color(&ty, pick, truthy(tn.get("existing")))
            });
            out.push(if c.is_some() { with_color(l, c) } else { l.clone() });
            continue;
        }
        if let Some(seg_code) = &l.seg_code {
            let line = Line3D { seg_code: None, ..l.clone() };
            let mut parts: Vec<(Option<String>, Vec<f32>)> = Vec::new();
            if codes.is_some() {
                for (k, code) in seg_code.iter().enumerate() {
                    let st = line_style(codes.as_ref(), code);
                    let own = st.and_then(|st| color(&string_of(st.get("type")), st.get("name"), truthy(st.get("existing"))));
                    let c = own.clone().or(line.color.clone());
                    if own.is_none() && styled_at.contains(&along(&line.positions, k)) {
                        continue;
                    }
                    let at = match parts.iter().position(|(pc, _)| *pc == c) {
                        Some(i) => i,
                        None => {
                            parts.push((c, Vec::new()));
                            parts.len() - 1
                        }
                    };
                    for i in 0..6 {
                        // positions[k*6+i] past the end is undefined in JS and becomes NaN in a Float32Array
                        parts[at].1.push(line.positions.get(k * 6 + i).copied().unwrap_or(f32::NAN));
                    }
                }
            }
            if codes.is_none() || (styled_at.is_empty() && parts.len() == 1 && parts.iter().any(|(c, _)| *c == line.color)) {
                out.push(line);
            } else {
                for (c, pos) in parts {
                    out.push(Line3D { color: c, positions: pos, ..line.clone() });
                }
            }
            continue;
        }
        if let Some(m) = caps(&SURFACE_KEY, &l.key) {
            let (ty, part) = surface_part(&m[1]);
            let pick = es.get(part).filter(|v| truthy(Some(v))).or_else(|| es.get("surface"));
            let c = color(ty, pick, m[0] == "eg");
            out.push(if c.is_some() { with_color(l, c) } else { l.clone() });
            continue;
        }
        let Some(owners) = &l.owners else {
            out.push(l.clone());
            continue;
        };
        let want: Vec<Option<String>> = owners.iter().map(|ow| of_owner(ow, &l.key)).collect();
        if !want.iter().any(Option::is_some) {
            out.push(l.clone());
            continue;
        }
        let mut parts: Vec<(Option<String>, Vec<f32>, Vec<u32>)> = Vec::new();
        let seg_owner = l.seg_owner.clone().unwrap_or_default();
        for (k, so) in seg_owner.iter().enumerate() {
            let c = want.get(*so as usize).cloned().flatten().or(l.color.clone());
            let at = match parts.iter().position(|(pc, _, _)| *pc == c) {
                Some(i) => i,
                None => {
                    parts.push((c, Vec::new(), Vec::new()));
                    parts.len() - 1
                }
            };
            for i in 0..6 {
                parts[at].1.push(l.positions.get(k * 6 + i).copied().unwrap_or(f32::NAN));
            }
            parts[at].2.push(*so);
        }
        for (c, pos, own) in parts {
            out.push(Line3D { color: c, positions: pos, seg_owner: Some(own), ..l.clone() });
        }
    }
    out
}
fn num_text(v: f64) -> String {
    crate::js::num_to_string(v)
}

/// What `bodyLooks3D(state, styles)` gives: a color for a template component's solid and for a pad's retaining wall, or `None`.
pub struct BodyLooks<'a> {
    templates: HashMap<String, Value>,
    pads: HashMap<String, Value>,
    styles: &'a [Style],
}
/// `bodyLooks3D(state, styles)`.
pub fn body_looks_3d<'a>(state: &Value, styles: &'a [Style]) -> BodyLooks<'a> {
    BodyLooks { templates: by_id(state.get("templates")), pads: by_id(state.get("pads")), styles }
}
impl BodyLooks<'_> {
    fn look(&self, ty: &str, name: Option<&Value>, existing: bool) -> Option<Value> {
        look_of(self.styles, ty, name_of(name).as_deref(), existing, "view3d")
    }
    /// `component(cp)`: `cp = { tpl, name }`.
    pub fn component(&self, cp: &Value) -> Option<String> {
        let tpl = self.templates.get(&id_key(cp.get("tpl")))?;
        let c = arr(tpl.get("components"))
            .iter()
            .find(|x| x.get("name") == cp.get("name") && x.get("name").is_some() == cp.get("name").is_some())?;
        if !truthy(c.get("es")) && !truthy(c.get("existing")) {
            return None;
        }
        let existing = truthy(c.get("existing"));
        let l = self.look("Template Component", c.get("es"), existing);
        let v = view_of(self.styles, "Template Component", name_of(c.get("es")).as_deref(), existing, "view3d");
        v.fill_color.filter(|f| !f.is_empty()).or_else(|| l.and_then(|l| l.get("color").map(to_js_string)))
    }
    /// `wall(owner)`.
    pub fn wall(&self, owner: &Value) -> Option<String> {
        if owner.get("kind").and_then(Value::as_str) != Some("pad") {
            return None;
        }
        let p = self.pads.get(&id_key(owner.get("id")))?;
        self.look("Pad wall", p.get("esWall"), truthy(p.get("existing"))).and_then(|l| l.get("color").map(to_js_string))
    }
}
