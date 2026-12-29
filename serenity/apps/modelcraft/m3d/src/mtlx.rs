//! shading/mtlx.js (0.17.0) — MaterialX in and out. A strict, small XML reader ([`parse_xml_lite`]; the five entities and
//! numeric ones), [`read_material_x`] (every surfacematerial, or the shader nodes when there is none, becomes a node graph
//! that went through `clean_graph`) and [`write_material_x`] (constants as values, texture layers as PNG files beside the
//! document, read by `tiledimage` nodes).
//!
//! Deviations from the JS, all on hostile input only: a MaterialX input named like an `Object.prototype` member
//! (`constructor`, …) on a standard_surface / UsdPreviewSurface / gltf_pbr shader makes the JS throw a TypeError; here it is
//! an unknown input. `Number("0b11")` / `Number("0o7")` are not read as numbers. A numeric entity naming a lone surrogate
//! gives U+FFFD (a Rust string cannot hold one).

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use serde_json::{Map, Value, json};

use crate::js;
use crate::pt_output::png_bytes;
use crate::pt_spec::{AP1_TO_REC709, LIGHT_SCALE, mul3};
use crate::shading_graph::{clean_graph, new_graph};
use crate::shading_nodes::{default_params, default_values};

// ---------------------------------------------------------------- XML

/// The reader's error: `message` is what the JS error says ("MaterialX: …"); its `code` is always `bad_xml`.
#[derive(Debug, Clone, PartialEq)]
pub struct XmlError {
    pub message: String,
}
impl XmlError {
    pub const CODE: &'static str = "bad_xml";
}
fn bad<T>(why: &str) -> Result<T, XmlError> {
    Err(XmlError { message: format!("MaterialX: {why}") })
}

/// One element: the name without a namespace prefix, its attributes (prefix stripped, entities decoded) and children.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct XmlEl {
    pub name: String,
    pub attrs: HashMap<String, String>,
    pub children: Vec<XmlEl>,
}
impl XmlEl {
    fn attr(&self, k: &str) -> Option<&str> {
        self.attrs.get(k).map(String::as_str)
    }
}

/// `dec(s)`: the five named entities and `&#N;` / `&#xN;` (0 < N ≤ 0x10FFFF, else the empty string).
fn dec(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let cs: Vec<char> = s.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < cs.len() {
        let c = cs[i];
        if c != '&' {
            out.push(c);
            i += 1;
            continue;
        }
        // find the entity body up to ';'
        let mut j = i + 1;
        while j < cs.len() && cs[j] != ';' && j - i <= 40 {
            j += 1;
        }
        if j >= cs.len() || cs[j] != ';' {
            out.push(c);
            i += 1;
            continue;
        }
        let body: String = cs[i + 1..j].iter().collect();
        let rep: Option<String> = match body.as_str() {
            "lt" => Some("<".into()),
            "gt" => Some(">".into()),
            "amp" => Some("&".into()),
            "quot" => Some("\"".into()),
            "apos" => Some("'".into()),
            b => {
                let hex = b.strip_prefix("#x").filter(|h| !h.is_empty() && h.chars().all(|c| c.is_ascii_hexdigit()));
                let dig = b.strip_prefix('#').filter(|d| !d.is_empty() && d.chars().all(|c| c.is_ascii_digit()));
                let n = if let Some(h) = hex { Some(u64::from_str_radix(h, 16).ok()) } else { dig.map(|d| d.parse::<u64>().ok()) };
                n.map(|n| match n {
                    Some(n) if n > 0 && n <= 0x10ffff => char::from_u32(n as u32).unwrap_or('\u{fffd}').to_string(),
                    _ => String::new(),
                })
            }
        };
        match rep {
            Some(r) => {
                out.push_str(&r);
                i = j + 1;
            }
            None => {
                out.push(c);
                i += 1;
            }
        }
    }
    out
}

/// `esc(s)`: & < > " escaped.
fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn is_name_start(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_'
}
fn is_name_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | ':' | '-')
}
fn is_line_term(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}')
}
/// `s.replace(/^.*:/, '')`: drop the first line's text up to its last colon.
fn strip_prefix_colon(s: &str) -> &str {
    let line_end = s.find(is_line_term).unwrap_or(s.len());
    match s.get(..line_end).and_then(|l| l.rfind(':')) {
        Some(p) => s.get(p + 1..).unwrap_or(""),
        None => s,
    }
}

/// The attributes of a tag body (the JS global regex `name\s*=\s*("…"|'…')` scanned from every position).
fn scan_attrs(rest: &str) -> Vec<(String, String)> {
    let cs: Vec<char> = rest.chars().collect();
    let mut out = Vec::new();
    let mut p = 0;
    while p < cs.len() {
        let mut m = None;
        if is_name_start(cs[p]) {
            let mut q = p + 1;
            while q < cs.len() && is_name_char(cs[q]) {
                q += 1;
            }
            let name_end = q;
            while q < cs.len() && js::is_ws(cs[q]) {
                q += 1;
            }
            if q < cs.len() && cs[q] == '=' {
                q += 1;
                while q < cs.len() && js::is_ws(cs[q]) {
                    q += 1;
                }
                if q < cs.len() && (cs[q] == '"' || cs[q] == '\'') {
                    let quote = cs[q];
                    let mut e = q + 1;
                    while e < cs.len() && cs[e] != quote {
                        e += 1;
                    }
                    if e < cs.len() {
                        m = Some((cs[p..name_end].iter().collect::<String>(), cs[q + 1..e].iter().collect::<String>(), e + 1));
                    }
                }
            }
        }
        match m {
            Some((k, v, end)) => {
                out.push((k, v));
                p = end;
            }
            None => p += 1,
        }
    }
    out
}

/// `parseXmlLite(text, {maxElements})`: the `<materialx>` element. Comments, processing instructions, CDATA and
/// declarations are skipped (CDATA text is dropped too); namespace prefixes are removed from names.
pub fn parse_xml_lite(text: &str, max_elements: usize) -> Result<XmlEl, XmlError> {
    let mut stack: Vec<XmlEl> = vec![XmlEl { name: "#doc".into(), ..Default::default() }];
    let mut i = 0usize;
    let mut n = 0usize;
    let starts = |at: usize, pat: &str| text.get(at..).is_some_and(|t| t.starts_with(pat));
    let find_from = |pat: &str, from: usize| text.get(from..).and_then(|t| t.find(pat)).map(|p| p + from);
    while i < text.len() {
        let Some(lt) = find_from("<", i) else { break };
        if starts(lt, "<!--") {
            let Some(e) = find_from("-->", lt + 4) else { return bad("comment") };
            i = e + 3;
            continue;
        }
        if starts(lt, "<?") {
            let Some(e) = find_from("?>", lt + 2) else { return bad("instruction") };
            i = e + 2;
            continue;
        }
        if starts(lt, "<![CDATA[") {
            let Some(e) = find_from("]]>", lt) else { return bad("cdata") };
            i = e + 3;
            continue;
        }
        if starts(lt, "<!") {
            let Some(e) = find_from(">", lt) else { return bad("declaration") };
            i = e + 1;
            continue;
        }
        let Some(gt) = find_from(">", lt) else { return bad("tag") };
        let body = text.get(lt + 1..gt).unwrap_or("");
        if let Some(close) = body.strip_prefix('/') {
            let name = strip_prefix_colon(js::trim(close)).to_string();
            if stack.len() < 2 {
                return bad(&format!("mismatched </{name}>"));
            }
            let top = stack.pop();
            match top {
                Some(t) if t.name == name => {
                    if let Some(parent) = stack.last_mut() {
                        parent.children.push(t);
                    }
                }
                _ => return bad(&format!("mismatched </{name}>")),
            }
            i = gt + 1;
            continue;
        }
        let is_self = body.ends_with('/');
        let name_len = {
            let mut it = body.char_indices();
            match it.next() {
                Some((_, c)) if is_name_start(c) => it.find(|&(_, c)| !is_name_char(c)).map_or(body.len(), |(p, _)| p),
                _ => return bad("tag name"),
            }
        };
        n += 1;
        if n > max_elements {
            return bad("too many elements");
        }
        let full = body.get(..name_len).unwrap_or("");
        let mut el = XmlEl { name: strip_prefix_colon(full).to_string(), ..Default::default() };
        let rest = body.get(name_len..if is_self { body.len() - 1 } else { body.len() }).unwrap_or("");
        for (k, v) in scan_attrs(rest) {
            el.attrs.insert(strip_prefix_colon(&k).to_string(), dec(&v));
        }
        if is_self {
            if let Some(parent) = stack.last_mut() {
                parent.children.push(el);
            }
        } else {
            stack.push(el);
        }
        if stack.len() > 256 {
            return bad("too deep");
        }
        i = gt + 1;
    }
    if stack.len() != 1 {
        let nm = stack.last().map(|e| e.name.clone()).unwrap_or_default();
        return bad(&format!("unclosed <{nm}>"));
    }
    let doc = stack.pop().unwrap_or_default();
    match doc.children.into_iter().find(|c| c.name == "materialx") {
        Some(m) => Ok(m),
        None => bad("no <materialx> element"),
    }
}

/// `ident(s)`: a MaterialX name (anything outside A-Za-z0-9_ becomes one `_`; a leading digit or other gets a `_` before it).
pub fn ident(s: &str) -> String {
    let mut x = String::new();
    let mut in_bad = false;
    for c in s.chars() {
        if c.is_ascii_alphanumeric() || c == '_' {
            x.push(c);
            in_bad = false;
        } else if !in_bad {
            x.push('_');
            in_bad = true;
        }
    }
    if let Some(c) = x.chars().next() {
        if !(c.is_ascii_alphabetic() || c == '_') {
            x.insert(0, '_');
        }
    }
    if x.is_empty() { "M".into() } else { x }
}

// ---------------------------------------------------------------- the shaders' parameter names → OpenPBR (ours)

const OPENPBR: &[&str] = &[
    "base_weight",
    "base_color",
    "base_diffuse_roughness",
    "base_metalness",
    "specular_weight",
    "specular_color",
    "specular_roughness",
    "specular_ior",
    "specular_roughness_anisotropy",
    "transmission_weight",
    "transmission_color",
    "transmission_depth",
    "subsurface_weight",
    "subsurface_color",
    "subsurface_radius",
    "coat_weight",
    "coat_color",
    "coat_roughness",
    "coat_ior",
    "fuzz_weight",
    "fuzz_color",
    "fuzz_roughness",
    "thin_film_weight",
    "thin_film_thickness",
    "thin_film_ior",
    "emission_color",
    "emission_luminance",
    "geometry_opacity",
];

/// The value transform of a shader parameter.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Conv {
    None,
    /// `typeof v === 'number' ? v / 1000 : v`
    Div1000,
    /// `typeof v === 'number' ? v / LIGHT_SCALE : v`
    DivLight,
    /// an array becomes the mean of its first three
    OpacityMean,
}

const STANDARD: &[(&str, &str, Conv)] = &[
    ("base", "base_weight", Conv::None),
    ("base_color", "base_color", Conv::None),
    ("diffuse_roughness", "base_diffuse_roughness", Conv::None),
    ("metalness", "base_metalness", Conv::None),
    ("specular", "specular_weight", Conv::None),
    ("specular_color", "specular_color", Conv::None),
    ("specular_roughness", "specular_roughness", Conv::None),
    ("specular_IOR", "specular_ior", Conv::None),
    ("specular_anisotropy", "specular_roughness_anisotropy", Conv::None),
    ("transmission", "transmission_weight", Conv::None),
    ("transmission_color", "transmission_color", Conv::None),
    ("transmission_depth", "transmission_depth", Conv::None),
    ("subsurface", "subsurface_weight", Conv::None),
    ("subsurface_color", "subsurface_color", Conv::None),
    ("subsurface_scale", "subsurface_radius", Conv::None),
    ("sheen", "fuzz_weight", Conv::None),
    ("sheen_color", "fuzz_color", Conv::None),
    ("sheen_roughness", "fuzz_roughness", Conv::None),
    ("coat", "coat_weight", Conv::None),
    ("coat_color", "coat_color", Conv::None),
    ("coat_roughness", "coat_roughness", Conv::None),
    ("coat_IOR", "coat_ior", Conv::None),
    ("thin_film_thickness", "thin_film_thickness", Conv::Div1000),
    ("thin_film_IOR", "thin_film_ior", Conv::None),
    ("emission", "emission_luminance", Conv::DivLight),
    ("emission_color", "emission_color", Conv::None),
    ("opacity", "geometry_opacity", Conv::OpacityMean),
    ("normal", "normal", Conv::None),
];
const USDPS: &[(&str, &str, Conv)] = &[
    ("diffuseColor", "base_color", Conv::None),
    ("metallic", "base_metalness", Conv::None),
    ("roughness", "specular_roughness", Conv::None),
    ("ior", "specular_ior", Conv::None),
    ("opacity", "geometry_opacity", Conv::None),
    ("emissiveColor", "emission_color", Conv::None),
    ("clearcoat", "coat_weight", Conv::None),
    ("clearcoatRoughness", "coat_roughness", Conv::None),
    ("normal", "normal", Conv::None),
];
const GLTF: &[(&str, &str, Conv)] = &[
    ("base_color", "base_color", Conv::None),
    ("metallic", "base_metalness", Conv::None),
    ("roughness", "specular_roughness", Conv::None),
    ("normal", "normal", Conv::None),
    ("transmission", "transmission_weight", Conv::None),
    ("emissive", "emission_color", Conv::None),
    ("emissive_strength", "emission_luminance", Conv::DivLight),
    ("alpha", "geometry_opacity", Conv::None),
    ("ior", "specular_ior", Conv::None),
];

/// `shaderMap(cat)(name)`: [our input, value transform] for a shader parameter name; `None` when the shader category is
/// not one we read (outer `None`) or the name is unknown (inner `None`).
pub fn shader_map(cat: &str, name: &str) -> Option<Option<(String, Conv)>> {
    let table: &[(&str, &str, Conv)] = match cat {
        "open_pbr_surface" => {
            return Some(if OPENPBR.contains(&name) {
                Some((name.to_string(), Conv::None))
            } else if name == "geometry_normal" {
                Some(("normal".to_string(), Conv::None))
            } else {
                None
            });
        }
        "standard_surface" => STANDARD,
        "UsdPreviewSurface" => USDPS,
        "gltf_pbr" => GLTF,
        _ => return None,
    };
    Some(table.iter().find(|(k, _, _)| *k == name).map(|(_, o, c)| (o.to_string(), *c)))
}
const SHADERS: [&str; 4] = ["open_pbr_surface", "standard_surface", "UsdPreviewSurface", "gltf_pbr"];

/// `parseValue(s, type)`: booleans, strings and file names as they are; else one number or an array of numbers (a value
/// that is not all finite numbers is undefined = `None`).
pub fn parse_value(s: Option<&str>, ty: Option<&str>) -> Option<Value> {
    let s = s?;
    match ty {
        Some("boolean") => return Some(Value::Bool(s == "true")),
        Some("string") | Some("filename") => return Some(Value::String(s.to_string())),
        _ => {}
    }
    let v: Vec<f64> = s.split(',').map(|x| js::str_num(x.trim())).collect();
    if !v.iter().all(|x| x.is_finite()) {
        return None;
    }
    if v.len() == 1 { Some(json!(v[0])) } else { Some(Value::Array(v.into_iter().map(|x| json!(x)).collect())) }
}

// JS coercions of a parsed value
fn to_number(v: &Option<Value>) -> f64 {
    match v {
        None => f64::NAN,
        Some(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
        Some(Value::String(s)) => js::str_num(s),
        Some(Value::Bool(b)) => f64::from(u8::from(*b)),
        Some(Value::Null) => 0.0,
        Some(Value::Array(a)) => match a.len() {
            0 => 0.0,
            1 => to_number(&Some(a[0].clone())),
            _ => f64::NAN,
        },
        Some(Value::Object(_)) => f64::NAN,
    }
}
/// `v | 0`.
fn to_int32(v: &Option<Value>) -> f64 {
    let x = to_number(v);
    if !x.is_finite() {
        return 0.0;
    }
    let m = x.trunc().rem_euclid(4294967296.0);
    if m >= 2147483648.0 { m - 4294967296.0 } else { m }
}
fn truthy_value(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}
/// `Number(attr)`: undefined is NaN.
fn num_attr(s: Option<&str>) -> f64 {
    s.map_or(f64::NAN, js::str_num)
}
fn num_json(x: f64) -> Value {
    json!(x)
}
fn is_number(v: &Option<Value>) -> bool {
    matches!(v, Some(Value::Number(_)))
}
fn elem(v: &Option<Value>, i: usize) -> Option<Value> {
    match v {
        Some(Value::Array(a)) => a.get(i).cloned(),
        Some(Value::String(s)) => s.chars().nth(i).map(|c| Value::String(c.to_string())),
        _ => None,
    }
}
fn color3(v: Value) -> Value {
    match &v {
        Value::Array(a) => Value::Array(a.iter().take(3).cloned().collect()),
        Value::Number(_) => Value::Array(vec![v.clone(), v.clone(), v.clone()]),
        _ => v,
    }
}
fn apply_conv(c: Conv, v: Value) -> Value {
    match c {
        Conv::None => v,
        Conv::Div1000 => match v.as_f64() {
            Some(x) if v.is_number() => num_json(x / 1000.0),
            _ => v,
        },
        Conv::DivLight => match v.as_f64() {
            Some(x) if v.is_number() => num_json(x / LIGHT_SCALE),
            _ => v,
        },
        Conv::OpacityMean => match &v {
            Value::Array(a) => {
                let g = |i: usize| a.get(i).and_then(Value::as_f64).unwrap_or(f64::NAN);
                num_json((g(0) + g(1) + g(2)) / 3.0)
            }
            _ => v,
        },
    }
}

// `Object.prototype` members: `MATHS[cat]` is truthy for them in the JS (a function), so the node is made with a bad op.
const PROTO: [&str; 12] = [
    "constructor",
    "hasOwnProperty",
    "isPrototypeOf",
    "propertyIsEnumerable",
    "toLocaleString",
    "toString",
    "valueOf",
    "__proto__",
    "__defineGetter__",
    "__defineSetter__",
    "__lookupGetter__",
    "__lookupSetter__",
];
fn maths(cat: &str) -> Option<Value> {
    let s = match cat {
        "add" => "add",
        "subtract" => "subtract",
        "multiply" => "multiply",
        "divide" => "divide",
        "power" => "power",
        "min" => "minimum",
        "max" => "maximum",
        "modulo" => "modulo",
        "absval" => "absolute",
        "floor" => "floor",
        "sqrt" => "sqrt",
        "sin" => "sine",
        "cos" => "cosine",
        "clamp" => "clamp",
        "smoothstep" => "smoothstep",
        _ if PROTO.contains(&cat) => return Some(Value::Null),
        _ => return None,
    };
    Some(json!(s))
}
fn color_blend(cat: &str) -> Option<Value> {
    let s = match cat {
        "add" => "add",
        "subtract" => "subtract",
        "multiply" => "multiply",
        "min" => "darken",
        "max" => "lighten",
        _ if PROTO.contains(&cat) => return Some(Value::Null),
        _ => return None,
    };
    Some(json!(s))
}

// ---------------------------------------------------------------- reading

/// What a MaterialX input resolves to: a value, or an output of one of our nodes.
#[derive(Debug, Clone)]
enum Src {
    Node(i64, String),
    Value(Option<Value>),
}

struct Scope<'a> {
    graph: &'a XmlEl,
    outer: Option<Rc<Scope<'a>>>,
    prefix: String,
}
type ScopeRef<'a> = Option<Rc<Scope<'a>>>;

/// What `resolve` is told about a file input.
pub struct FileInfo<'a> {
    pub ty: Option<&'a str>,
    pub colorspace: &'a str,
}

struct Reader<'a, 'r> {
    by_name: HashMap<String, &'a XmlEl>,
    doc_prefix: String,
    resolve: &'r mut dyn FnMut(&str, &FileInfo) -> Option<String>,
    g: Value,
    notes: Vec<String>,
    next_id: i64,
    col: i64,
    memo: HashMap<String, Src>,
    tiling: Vec<(i64, [f64; 2], [f64; 2])>,
}

fn input_el<'a>(node: &'a XmlEl, nm: &str) -> Option<&'a XmlEl> {
    node.children.iter().find(|c| c.name == "input" && c.attr("name") == Some(nm))
}

impl<'a> Reader<'a, '_> {
    fn node_mut(&mut self, id: i64) -> Option<&mut Value> {
        self.g.get_mut("nodes")?.as_array_mut()?.iter_mut().find(|n| n.get("id").and_then(Value::as_i64) == Some(id))
    }
    fn set_value(&mut self, id: i64, key: &str, v: Value) {
        if let Some(Value::Object(o)) = self.node_mut(id).and_then(|n| n.get_mut("values")) {
            o.insert(key.to_string(), v);
        }
    }
    fn set_param(&mut self, id: i64, key: &str, v: Value) {
        if let Some(Value::Object(o)) = self.node_mut(id).and_then(|n| n.get_mut("params")) {
            o.insert(key.to_string(), v);
        }
    }
    fn add(&mut self, ty: &str, params: &[(&str, Value)], values: &[(&str, Value)], depth: i64) -> i64 {
        let id = self.next_id;
        self.next_id += 1;
        let mut vals = match default_values(ty) {
            Value::Object(o) => o,
            _ => Map::new(),
        };
        for (k, v) in values {
            vals.insert((*k).to_string(), v.clone());
        }
        let mut pars = match default_params(ty) {
            Value::Object(o) => o,
            _ => Map::new(),
        };
        for (k, v) in params {
            pars.insert((*k).to_string(), v.clone());
        }
        let x = (900 - depth * 230).max(20);
        let y = 20 + (self.col % 12) * 170;
        self.col += 1;
        let node = json!({"id": id, "type": ty, "x": x, "y": y, "values": vals, "params": pars});
        if let Some(a) = self.g.get_mut("nodes").and_then(Value::as_array_mut) {
            a.push(node);
        }
        id
    }
    fn link(&mut self, a: i64, o: &str, b: i64, i: &str) {
        if let Some(a2) = self.g.get_mut("links").and_then(Value::as_array_mut) {
            a2.push(json!({"from": [a, o], "to": [b, i]}));
        }
    }

    /// where an input's value comes from, following nodegraph outputs and interface names
    fn source(&mut self, inp: &'a XmlEl, scope: &ScopeRef<'a>, depth: i64) -> Src {
        if let (Some(iname), Some(sc)) = (inp.attr("interfacename").filter(|s| !s.is_empty()), scope) {
            let gi = sc.graph.children.iter().find(|c| c.name == "input" && c.attr("name") == Some(iname));
            if let Some(gi) = gi {
                let outer = sc.outer.clone();
                return self.source(gi, &outer, depth);
            }
        }
        if let Some(ngn) = inp.attr("nodegraph").filter(|s| !s.is_empty()) {
            let ng = self.by_name.get(ngn).copied();
            let o = ng.and_then(|ng| {
                ng.children
                    .iter()
                    .find(|c| c.name == "output" && (inp.attr("output").is_none_or(str::is_empty) || c.attr("name") == inp.attr("output")))
            });
            let (Some(ng), Some(o)) = (ng, o) else {
                return Src::Value(parse_value(inp.attr("value"), inp.attr("type")));
            };
            let Some(nodename) = o.attr("nodename").filter(|s| !s.is_empty()) else {
                return Src::Value(parse_value(inp.attr("value"), inp.attr("type")));
            };
            return match ng.children.iter().find(|c| c.attr("name") == Some(nodename)) {
                Some(node) => {
                    let sc2 =
                        Some(Rc::new(Scope { graph: ng, outer: scope.clone(), prefix: ng.attr("fileprefix").unwrap_or("").to_string() }));
                    self.translate(node, &sc2, depth, o.attr("output"))
                }
                None => Src::Value(None),
            };
        }
        if let Some(nn) = inp.attr("nodename").filter(|s| !s.is_empty()) {
            let local = scope.as_ref().and_then(|s| s.graph.children.iter().find(|c| c.attr("name") == Some(nn)));
            let node = local.or_else(|| self.by_name.get(nn).copied());
            return match node {
                Some(node) => self.translate(node, scope, depth, inp.attr("output")),
                None => Src::Value(None),
            };
        }
        Src::Value(parse_value(inp.attr("value"), inp.attr("type")))
    }

    /// put an input of a MaterialX node into our node's input
    fn feed(&mut self, node: &'a XmlEl, nm: &str, scope: &ScopeRef<'a>, depth: i64, our: i64, our_in: &str, conv: fn(Value) -> Value) {
        let Some(e) = input_el(node, nm) else { return };
        match self.source(e, scope, depth + 1) {
            Src::Node(n, o) => self.link(n, &o, our, our_in),
            Src::Value(Some(v)) => self.set_value(our, our_in, conv(v)),
            Src::Value(None) => {}
        }
    }

    fn translate(&mut self, node: &'a XmlEl, scope: &ScopeRef<'a>, depth: i64, out_name: Option<&str>) -> Src {
        let gname = scope.as_ref().map_or("", |s| s.graph.attr("name").unwrap_or("undefined"));
        let key = format!("{}@{}#{}", node.attr("name").unwrap_or("undefined"), gname, out_name.unwrap_or(""));
        if let Some(r) = self.memo.get(&key) {
            return r.clone();
        }
        let r = self.translate1(node, scope, depth);
        self.memo.insert(key, r.clone());
        r
    }

    fn translate1(&mut self, node: &'a XmlEl, scope: &ScopeRef<'a>, depth: i64) -> Src {
        let cat = node.name.as_str();
        let ty = node.attr("type");
        let val = |nm: &str| -> Option<Value> { input_el(node, nm).and_then(|e| parse_value(e.attr("value"), e.attr("type"))) };
        let id_fn: fn(Value) -> Value = |v| v;
        if cat == "constant" {
            return Src::Value(val("value"));
        }
        if cat == "image" || cat == "tiledimage" {
            let fe = input_el(node, "file");
            let file = format!(
                "{}{}{}",
                scope.as_ref().map_or("", |s| s.prefix.as_str()),
                self.doc_prefix,
                fe.and_then(|f| f.attr("value")).unwrap_or("")
            );
            let cs = fe.and_then(|f| f.attr("colorspace")).unwrap_or("");
            let is_color = matches!(ty, Some("color3") | Some("color4")) && cs != "raw" && !cs.contains("lin");
            let key = if file.is_empty() { None } else { (self.resolve)(&file, &FileInfo { ty, colorspace: cs }) };
            let Some(key) = key.filter(|k| !k.is_empty()) else {
                self.notes.push(format!("file:{file}"));
                return Src::Value(val("default"));
            };
            let id = self.add("image", &[("image", json!(key)), ("space", json!(if is_color { "color" } else { "data" }))], &[], depth);
            if cat == "tiledimage" {
                let t = val("uvtiling");
                let o = val("uvoffset");
                if matches!(t, Some(Value::Array(_))) || matches!(o, Some(Value::Array(_))) {
                    let pair = |v: &Option<Value>, d: [f64; 2]| -> [f64; 2] {
                        match v {
                            Some(Value::Array(a)) => [
                                a.first().and_then(Value::as_f64).unwrap_or(f64::NAN),
                                a.get(1).and_then(Value::as_f64).unwrap_or(f64::NAN),
                            ],
                            _ => d,
                        }
                    };
                    self.tiling.push((id, pair(&t, [1.0, 1.0]), pair(&o, [0.0, 0.0])));
                }
            }
            if let Some(tc) = input_el(node, "texcoord") {
                if let Src::Node(n, o) = self.source(tc, scope, depth + 1) {
                    self.link(n, &o, id, "uv");
                }
            }
            if ty == Some("float") {
                let sep = self.add("separate", &[], &[], depth - 1);
                self.link(id, "color", sep, "color");
                return Src::Node(sep, "r".into());
            }
            return Src::Node(id, "color".into());
        }
        if cat == "texcoord" {
            return Src::Node(self.add("texcoord", &[], &[], depth), "uv".into());
        }
        if cat == "normalmap" {
            let id = self.add("normalmap", &[("convention", json!("opengl"))], &[], depth);
            self.feed(node, "in", scope, depth, id, "color", id_fn);
            let sc = val("scale");
            if is_number(&sc) {
                self.set_value(id, "strength", sc.unwrap_or(Value::Null));
            }
            return Src::Node(id, "normal".into());
        }
        if cat == "heighttonormal" {
            let id = self.add("bump", &[("distance", json!(0.01))], &[], depth);
            self.feed(node, "in", scope, depth, id, "height", id_fn);
            return Src::Node(id, "normal".into());
        }
        if cat == "extract" {
            let id = self.add("separate", &[], &[], depth);
            self.feed(node, "in", scope, depth, id, "color", id_fn);
            let i = to_int32(&val("index")).clamp(0.0, 2.0) as usize;
            return Src::Node(id, ["r", "g", "b"].get(i).copied().unwrap_or("r").to_string());
        }
        let c3: fn(Value) -> Value = color3;
        if matches!(ty, Some("color3") | Some("color4") | Some("vector3")) {
            if let Some(mode) = color_blend(cat) {
                let id = self.add("mix", &[("mode", mode)], &[("fac", json!(1))], depth);
                self.feed(node, "in1", scope, depth, id, "a", c3);
                self.feed(node, "in2", scope, depth, id, "b", c3);
                return Src::Node(id, "color".into());
            }
        }
        if ty == Some("float") {
            if let Some(op) = maths(cat) {
                let id = self.add("math", &[("op", op)], &[], depth);
                if cat == "clamp" {
                    self.feed(node, "in", scope, depth, id, "a", id_fn);
                    self.feed(node, "low", scope, depth, id, "b", id_fn);
                    self.feed(node, "high", scope, depth, id, "c", id_fn);
                    if val("high").is_none() && input_el(node, "high").is_none() {
                        self.set_value(id, "c", json!(1));
                    }
                } else if cat == "smoothstep" {
                    self.feed(node, "in", scope, depth, id, "a", id_fn);
                    self.feed(node, "low", scope, depth, id, "b", id_fn);
                    self.feed(node, "high", scope, depth, id, "c", id_fn);
                    if input_el(node, "high").is_none() {
                        self.set_value(id, "c", json!(1));
                    }
                } else {
                    let first = if input_el(node, "in").is_some() { "in" } else { "in1" };
                    self.feed(node, first, scope, depth, id, "a", id_fn);
                    self.feed(node, "in2", scope, depth, id, "b", id_fn);
                }
                return Src::Node(id, "value".into());
            }
        }
        if cat == "mix" {
            if ty == Some("float") {
                let id = self.add("math", &[("op", json!("mix"))], &[], depth);
                self.feed(node, "bg", scope, depth, id, "a", id_fn);
                self.feed(node, "fg", scope, depth, id, "b", id_fn);
                self.feed(node, "mix", scope, depth, id, "c", id_fn);
                return Src::Node(id, "value".into());
            }
            let id = self.add("mix", &[("mode", json!("mix"))], &[], depth);
            self.feed(node, "bg", scope, depth, id, "a", c3);
            self.feed(node, "fg", scope, depth, id, "b", c3);
            self.feed(node, "mix", scope, depth, id, "fac", id_fn);
            return Src::Node(id, "color".into());
        }
        if cat == "invert" {
            if ty == Some("float") {
                let id = self.add("math", &[("op", json!("oneminus"))], &[], depth);
                self.feed(node, "in", scope, depth, id, "a", id_fn);
                return Src::Node(id, "value".into());
            }
            let id = self.add("invert", &[], &[("fac", json!(1))], depth);
            self.feed(node, "in", scope, depth, id, "color", c3);
            return Src::Node(id, "color".into());
        }
        if cat == "hsvadjust" {
            let id = self.add("hsv", &[], &[], depth);
            self.feed(node, "in", scope, depth, id, "color", c3);
            if let Some(Value::Array(a)) = val("amount") {
                // a missing element leaves the default (the JS stores undefined, which cleanGraph turns into the default)
                if let Some(h) = a.first().and_then(Value::as_f64) {
                    self.set_value(id, "hue", num_json(0.5 + h));
                }
                if let Some(s) = a.get(1).cloned() {
                    self.set_value(id, "saturation", s);
                }
                if let Some(v) = a.get(2).cloned() {
                    self.set_value(id, "value", v);
                }
            }
            return Src::Node(id, "color".into());
        }
        if cat == "checkerboard" {
            let t0 = elem(&val("uvtiling").or_else(|| Some(json!([8]))), 0);
            let x = if t0.as_ref().is_some_and(truthy_value) { to_number(&t0) } else { 8.0 };
            let x = if js::truthy(x) { x } else { 8.0 };
            let id = self.add("checker", &[("scale", num_json(js::max(1.0, js::round(x))))], &[], depth);
            self.feed(node, "color1", scope, depth, id, "color1", c3);
            self.feed(node, "color2", scope, depth, id, "color2", c3);
            return Src::Node(id, if ty == Some("float") { "fac" } else { "color" }.into());
        }
        if matches!(cat, "noise2d" | "fractal3d" | "noise3d" | "fractal2d") {
            self.notes.push(format!("approx:{cat}"));
            let detail = if cat.starts_with("fractal") {
                let o = to_int32(&val("octaves"));
                let o = if o != 0.0 { o } else { 3.0 };
                js::max(1.0, js::min(10.0, o))
            } else {
                1.0
            };
            let id = self.add("noise", &[("scale", json!(8)), ("detail", num_json(detail))], &[], depth);
            return Src::Node(id, if ty == Some("float") { "fac" } else { "color" }.into());
        }
        if matches!(cat, "worleynoise2d" | "cellnoise2d" | "worleynoise3d" | "cellnoise3d") {
            self.notes.push(format!("approx:{cat}"));
            let j = val("jitter");
            let randomness = if is_number(&j) { js::max(0.0, js::min(1.0, to_number(&j))) } else { 1.0 };
            let id = self.add("voronoi", &[("scale", json!(8)), ("randomness", num_json(randomness))], &[], depth);
            return Src::Node(id, if cat.starts_with("cell") { "color" } else { "distance" }.into());
        }
        if matches!(cat, "convert" | "dot" | "swizzle") {
            return match input_el(node, "in") {
                Some(e) => self.source(e, scope, depth),
                None => Src::Value(None),
            };
        }
        self.notes.push(format!("node:{cat}"));
        Src::Value(None)
    }
}

/// One material read from a MaterialX document.
#[derive(Debug, Clone)]
pub struct MtlxMaterial {
    pub name: Option<String>,
    pub graph: Value,
    pub notes: Vec<String>,
}
/// What `readMaterialX` returns.
#[derive(Debug, Clone, Default)]
pub struct MtlxRead {
    pub materials: Vec<MtlxMaterial>,
    pub notes: Vec<String>,
}

/// `readMaterialX(text, {resolve})`: every surfacematerial (or the shader nodes when there is none) as a node graph.
/// `resolve(file, info)` turns a file input into a picture key (the fileprefix is applied first). Errors: the XML's.
pub fn read_material_x(text: &str, resolve: &mut dyn FnMut(&str, &FileInfo) -> Option<String>) -> Result<MtlxRead, XmlError> {
    let doc = parse_xml_lite(text, 200000)?;
    let top = &doc.children;
    let mut by_name: HashMap<String, &XmlEl> = HashMap::new();
    for e in top {
        if let Some(n) = e.attr("name").filter(|s| !s.is_empty()) {
            by_name.insert(n.to_string(), e);
        }
    }
    let doc_prefix = doc.attr("fileprefix").unwrap_or("").to_string();
    let mats: Vec<&XmlEl> = top.iter().filter(|e| e.name == "surfacematerial" || e.attr("type") == Some("material")).collect();
    type Entry<'x> = (Option<String>, Option<&'x XmlEl>, Option<&'x XmlEl>);
    let list: Vec<Entry> = if !mats.is_empty() {
        mats.iter()
            .map(|m| {
                let shader = input_el(m, "surfaceshader")
                    .and_then(|i| i.attr("nodename").filter(|s| !s.is_empty()))
                    .and_then(|n| by_name.get(n).copied());
                let disp = input_el(m, "displacementshader").and_then(|d| d.attr("nodename")).and_then(|n| by_name.get(n).copied());
                (m.attr("name").map(str::to_string), shader, disp)
            })
            .collect()
    } else {
        top.iter().filter(|e| SHADERS.contains(&e.name.as_str())).map(|s| (s.attr("name").map(str::to_string), Some(s), None)).collect()
    };
    let mut out = MtlxRead::default();
    for (name, shader, disp) in list {
        let Some(shader) = shader.filter(|s| shader_map(&s.name, "").is_some()) else {
            out.notes.push(format!("shader:{}", shader.map_or("?", |s| s.name.as_str())));
            continue;
        };
        out.materials.push(one_material(name, shader, disp, &by_name, &doc_prefix, resolve));
    }
    Ok(out)
}

/// `oneMaterial(name, shader, disp, ctx)`: one shader (and displacement shader) as a cleaned node graph.
fn one_material<'a>(
    name: Option<String>,
    shader: &'a XmlEl,
    disp: Option<&'a XmlEl>,
    by_name: &HashMap<String, &'a XmlEl>,
    doc_prefix: &str,
    resolve: &mut dyn FnMut(&str, &FileInfo) -> Option<String>,
) -> MtlxMaterial {
    let mut g = new_graph(name.as_deref().unwrap_or(""));
    if let Some(o) = g.get_mut("nodes").and_then(Value::as_array_mut).and_then(|a| a.first_mut()) {
        o["x"] = json!(900);
        o["y"] = json!(20);
    }
    let mut r = Reader {
        by_name: by_name.clone(),
        doc_prefix: doc_prefix.to_string(),
        resolve,
        g,
        notes: Vec::new(),
        next_id: 2,
        col: 0,
        memo: HashMap::new(),
        tiling: Vec::new(),
    };
    for inp in shader.children.iter().filter(|c| c.name == "input") {
        let nm = inp.attr("name").unwrap_or("");
        let Some(Some((ours, conv))) = shader_map(&shader.name, nm) else {
            if nm == "geometry_thin_walled" || nm == "thin_walled" {
                let b = parse_value(inp.attr("value"), Some("boolean")) == Some(Value::Bool(true)) || inp.attr("value") == Some("1");
                r.set_param(1, "thin_walled", Value::Bool(b));
            }
            continue;
        };
        match r.source(inp, &None, 1) {
            Src::Node(n, o) => r.link(n, &o, 1, &ours),
            Src::Value(Some(v)) => {
                let mut v = apply_conv(conv, v);
                if ours.ends_with("_color") {
                    v = color3(v);
                }
                if ours == "normal" {
                    continue;
                }
                r.set_value(1, &ours, v);
            }
            Src::Value(None) => {}
        }
    }
    if shader.name == "standard_surface" {
        if let Some(tf) = input_el(shader, "thin_film_thickness") {
            if num_attr(tf.attr("value")) > 0.0 {
                r.set_value(1, "thin_film_weight", json!(1));
            }
        }
    }
    if shader.name == "gltf_pbr" || shader.name == "UsdPreviewSurface" {
        let (em, lum) = {
            let v = r.node_mut(1).and_then(|n| n.get("values")).cloned().unwrap_or(Value::Null);
            (v.get("emission_color").cloned(), v.get("emission_luminance").cloned())
        };
        let lum_falsy = lum.as_ref().is_none_or(|l| !truthy_value(l));
        let any_pos = match &em {
            Some(Value::Array(a)) => a.iter().any(|x| x.as_f64().is_some_and(|x| x > 0.0)),
            _ => false,
        };
        if em.as_ref().is_some_and(truthy_value) && lum_falsy && any_pos {
            r.set_value(1, "emission_luminance", num_json(1.0 / LIGHT_SCALE));
        }
    }
    if let Some(disp) = disp {
        if let Some(d) = input_el(disp, "displacement") {
            if let Src::Node(n, o) = r.source(d, &None, 1) {
                r.link(n, &o, 1, "displacement");
            }
        }
        let sc = input_el(disp, "scale");
        let v = match sc {
            Some(s) => js::max(0.0, js::min(10.0, js::or(num_attr(s.attr("value")), 0.0))),
            None => 1.0,
        };
        r.set_param(1, "displacement_scale", num_json(v));
    }
    // tiledimage tiling: one shared uvtiling becomes the tile's size (UVs in metres); differing ones a Texture coordinates node each
    if !r.tiling.is_empty() {
        let tiling = r.tiling.clone();
        let t0 = tiling[0].1;
        let shared =
            tiling.iter().all(|x| x.1[0] == t0[0] && x.1[1] == t0[1] && x.2[0] == 0.0 && x.2[1] == 0.0) && t0[0] > 0.0 && t0[1] > 0.0;
        if shared {
            r.set_param(1, "width", num_json(1.0 / t0[0]));
            r.set_param(1, "height", num_json(1.0 / t0[1]));
        } else {
            for (id, t, o) in tiling {
                let has_uv =
                    r.g.get("links")
                        .and_then(Value::as_array)
                        .is_some_and(|ls| ls.iter().any(|l| l["to"][0].as_i64() == Some(id) && l["to"][1].as_str() == Some("uv")));
                if has_uv {
                    continue;
                }
                let tc = r.add(
                    "texcoord",
                    &[
                        ("repeat_u", num_json(js::max(1.0, js::round(t[0])))),
                        ("repeat_v", num_json(js::max(1.0, js::round(t[1])))),
                        ("offset_u", num_json(o[0])),
                        ("offset_v", num_json(o[1])),
                    ],
                    &[],
                    3,
                );
                r.link(tc, "uv", id, "uv");
                if js::round(t[0]) != t[0] || js::round(t[1]) != t[1] {
                    r.notes.push("tiling".into());
                }
            }
        }
    }
    let cleaned = clean_graph(Some(&r.g));
    let mut notes = r.notes;
    if cleaned.dropped != 0 {
        notes.push(format!("dropped:{}", cleaned.dropped));
    }
    MtlxMaterial { name, graph: cleaned.graph, notes }
}

// ---------------------------------------------------------------- writing

/// `lin709(ap1)`: an AP1 colour in linear Rec.709, negative parts cut to 0 (NaN stays NaN, as `Math.max` does).
pub fn lin709(ap1: [f64; 3]) -> [f64; 3] {
    mul3(AP1_TO_REC709, ap1).map(|x| js::max(0.0, x))
}
fn f3(x: f64) -> String {
    js::num_str(js::round(x * 1e6) / 1e6)
}
fn v3s(a: &[f64]) -> String {
    a.iter().map(|x| f3(*x)).collect::<Vec<_>>().join(", ")
}
/// the standard_surface names for our OpenPBR parameters (the inverse of STANDARD), in the JS object's key order
const TO_STANDARD: &[(&str, &str)] = &[
    ("base_weight", "base"),
    ("base_color", "base_color"),
    ("base_diffuse_roughness", "diffuse_roughness"),
    ("base_metalness", "metalness"),
    ("specular_weight", "specular"),
    ("specular_color", "specular_color"),
    ("specular_roughness", "specular_roughness"),
    ("specular_ior", "specular_IOR"),
    ("specular_roughness_anisotropy", "specular_anisotropy"),
    ("transmission_weight", "transmission"),
    ("transmission_color", "transmission_color"),
    ("transmission_depth", "transmission_depth"),
    ("subsurface_weight", "subsurface"),
    ("subsurface_color", "subsurface_color"),
    ("subsurface_radius", "subsurface_scale"),
    ("fuzz_weight", "sheen"),
    ("fuzz_color", "sheen_color"),
    ("fuzz_roughness", "sheen_roughness"),
    ("coat_weight", "coat"),
    ("coat_color", "coat_color"),
    ("coat_roughness", "coat_roughness"),
    ("coat_ior", "coat_IOR"),
    ("thin_film_thickness", "thin_film_thickness"),
    ("thin_film_ior", "thin_film_IOR"),
    ("emission_luminance", "emission"),
    ("emission_color", "emission_color"),
    ("geometry_opacity", "opacity"),
];

/// What `writeMaterialX` reads of a bake (`bake.js`): see [`MtlxBake::from_bake`].
#[derive(Debug, Clone, Default)]
pub struct MtlxBake {
    pub pbr: Map<String, Value>,
    pub base: Option<Vec<u8>>,
    pub data: Option<Vec<u8>>,
    pub emit: Option<Vec<u8>>,
    pub height: Option<Vec<f64>>,
    pub flags_rough: bool,
    pub flags_normal: bool,
    pub flags_metal: bool,
    pub flags_opacity: bool,
    pub size: [f64; 2],
    pub mapping: f64,
    /// `bake.stretch` (`None` = absent: 1, 1, 1)
    pub stretch: Option<[f64; 3]>,
    pub normal_strength: Option<f64>,
    pub displacement_scale: f64,
    pub linked: Vec<String>,
    /// `bake.dispRange` [lo, span], set by [`write_material_x`] when a height file is written
    pub disp_range: [f64; 2],
}
impl MtlxBake {
    /// From a [`crate::shading_bake::Bake`] (which has no stretch: pass `bake.stretch`).
    pub fn from_bake(b: &crate::shading_bake::Bake, stretch: Option<[f64; 3]>) -> Self {
        MtlxBake {
            pbr: b.pbr.clone(),
            base: b.base.clone(),
            data: b.data.clone(),
            emit: b.emit.clone(),
            height: b.height.as_ref().map(|h| h.iter().map(|x| f64::from(*x)).collect()),
            flags_rough: b.flags_rough,
            flags_normal: b.flags_normal,
            flags_metal: b.flags_metal,
            flags_opacity: b.flags_opacity,
            size: b.size,
            mapping: b.mapping,
            stretch,
            normal_strength: Some(b.normal_strength),
            displacement_scale: b.displacement_scale,
            linked: b.linked.clone(),
            disp_range: [0.0, 0.0],
        }
    }
}

/// What `writeMaterialX` returns: the document, the PNG files beside it (name, bytes) and notes.
#[derive(Debug, Clone, Default)]
pub struct MtlxWritten {
    pub xml: String,
    pub files: Vec<(String, Vec<u8>)>,
    pub notes: Vec<String>,
}

/// `Uint8Array` assignment of a number (modulo 256; NaN and infinities 0).
fn to_u8(x: f64) -> u8 {
    if !x.is_finite() {
        return 0;
    }
    x.trunc().rem_euclid(256.0) as u8
}
fn num_of(v: &Value) -> f64 {
    to_number(&Some(v.clone()))
}

/// `writeMaterialX(list, {flavor})` with `list` = (name, bake); `standard` selects the Standard Surface flavour
/// (otherwise OpenPBR). Layers are the 512 × 512 RGBA tile `bake.js` makes; missing bytes read as 0.
pub fn write_material_x(list: &mut [(String, MtlxBake)], standard: bool) -> MtlxWritten {
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    let mut notes: Vec<String> = Vec::new();
    let mut body: Vec<String> = Vec::new();
    let mut used: HashSet<String> = HashSet::new();
    let n = 512usize;
    for (name, bake) in list.iter_mut() {
        let m = {
            let base = ident(name);
            let mut m = base.clone();
            let mut k = 2;
            while used.contains(&m) {
                m = format!("{base}_{k}");
                k += 1;
            }
            used.insert(m.clone());
            m
        };
        let st = bake.stretch.unwrap_or([1.0, 1.0, 1.0]);
        let uvs = if bake.mapping == 0.0 { st } else { [1.0, 1.0, 1.0] };
        let tile = format!("{}, {}", f3(1.0 / (bake.size[0] * uvs[0])), f3(1.0 / (bake.size[1] * uvs[1])));
        if bake.mapping != 0.0 {
            let extra = if st.iter().any(|v| *v != 1.0) {
                format!(":stretch {}", st.iter().map(|v| js::num_str(*v)).collect::<Vec<_>>().join(" "))
            } else {
                String::new()
            };
            notes.push(format!("mapping:{m}{extra}"));
        }
        let at = |src: &[u8], i: usize| -> f64 { src.get(i).map_or(f64::NAN, |b| f64::from(*b)) };
        let grey = |src: &[u8], k: usize, flip: bool| -> Vec<u8> {
            let mut rgb = vec![0u8; n * n * 3];
            for y in 0..n {
                for x in 0..n {
                    let s = ((if flip { n - 1 - y } else { y }) * n + x) * 4 + k;
                    let v = src.get(s).copied().unwrap_or(0);
                    let o = (y * n + x) * 3;
                    rgb[o] = v;
                    rgb[o + 1] = v;
                    rgb[o + 2] = v;
                }
            }
            rgb
        };
        let rgb_of = |src: &[u8]| -> Vec<u8> {
            let mut rgb = vec![0u8; n * n * 3];
            for y in 0..n {
                for x in 0..n {
                    let s = ((n - 1 - y) * n + x) * 4;
                    let o = (y * n + x) * 3;
                    for c in 0..3 {
                        rgb[o + c] = src.get(s + c).copied().unwrap_or(0);
                    }
                }
            }
            rgb
        };
        let normal_rgb = |src: &[u8]| -> Vec<u8> {
            let mut rgb = vec![0u8; n * n * 3];
            for y in 0..n {
                for x in 0..n {
                    let s = ((n - 1 - y) * n + x) * 4;
                    let o = (y * n + x) * 3;
                    let nx = js::max(-1.0, js::min(1.0, (at(src, s) - 128.0) / 127.0));
                    let ny = js::max(-1.0, js::min(1.0, (at(src, s + 1) - 128.0) / 127.0));
                    let nz = js::max(0.0, 1.0 - nx * nx - ny * ny).sqrt();
                    rgb[o] = to_u8(js::round((nx * 0.5 + 0.5) * 255.0));
                    rgb[o + 1] = to_u8(js::round((ny * 0.5 + 0.5) * 255.0));
                    rgb[o + 2] = to_u8(js::round((nz * 0.5 + 0.5) * 255.0));
                }
            }
            rgb
        };
        // [our input, file, type, colorspace]
        let mut tex: Vec<(&str, String, &str, &str)> = Vec::new();
        let mut png = |suffix: &str, rgb: Vec<u8>| -> String {
            let f = format!("{m}_{suffix}.png");
            files.push((f.clone(), png_bytes(n, n, &rgb, 8)));
            f
        };
        let linked_in = |k: &str| bake.linked.iter().any(|x| x == k);
        if let Some(b) = &bake.base {
            if linked_in("base_color") {
                tex.push(("base_color", png("base_color", rgb_of(b)), "color3", "srgb_texture"));
            }
            if bake.flags_rough {
                tex.push(("specular_roughness", png("roughness", grey(b, 3, true)), "float", ""));
            }
        }
        if let Some(d) = &bake.data {
            if bake.flags_metal {
                tex.push(("base_metalness", png("metalness", grey(d, 2, true)), "float", ""));
            }
            if bake.flags_opacity {
                tex.push(("geometry_opacity", png("opacity", grey(d, 3, true)), "float", ""));
            }
            if bake.flags_normal {
                tex.push(("normal", png("normal", normal_rgb(d)), "vector3", ""));
            }
        }
        if let Some(e) = &bake.emit {
            tex.push(("emission_color", png("emission", rgb_of(e)), "color3", "srgb_texture"));
        }
        let mut disp_file: Option<String> = None;
        if let Some(h) = bake.height.as_ref().filter(|_| bake.displacement_scale > 0.0) {
            let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
            for v in h {
                lo = js::min(lo, *v);
                hi = js::max(hi, *v);
            }
            let span = if hi > lo { hi - lo } else { 1.0 };
            let side = {
                let s = js::round((h.len() as f64).sqrt());
                if js::truthy(s) { s as usize } else { n }
            };
            let mut rgb = vec![0u8; n * n * 3];
            for y in 0..n {
                for x in 0..n {
                    let row = (((n - 1 - y) * side) / n).min(side.saturating_sub(1));
                    let colm = ((x * side) / n).min(side.saturating_sub(1));
                    let v = h.get(row * side + colm).copied().unwrap_or(f64::NAN);
                    let b = to_u8(js::round(((v - lo) / span) * 255.0));
                    let o = (y * n + x) * 3;
                    rgb[o] = b;
                    rgb[o + 1] = b;
                    rgb[o + 2] = b;
                }
            }
            disp_file = Some(png("height", rgb));
            notes.push(format!("height:{m}"));
            bake.disp_range = [lo, span];
        }
        let ng = format!("NG_{m}");
        let mut nodes: Vec<String> = Vec::new();
        let mut outs: Vec<String> = Vec::new();
        for (ours, file, ty, cs) in &tex {
            let nm = if *ours == "normal" { "normal_map" } else { ours };
            let cs_attr = if cs.is_empty() { String::new() } else { format!(" colorspace=\"{cs}\"") };
            nodes.push(format!(
                "    <tiledimage name=\"{nm}\" type=\"{ty}\">\n      <input name=\"file\" type=\"filename\" value=\"{}\"{cs_attr} />\n      <input name=\"uvtiling\" type=\"vector2\" value=\"{tile}\" />\n    </tiledimage>",
                esc(file)
            ));
            if *ours == "normal" {
                nodes.push(format!(
                    "    <normalmap name=\"normal\" type=\"vector3\">\n      <input name=\"in\" type=\"vector3\" nodename=\"normal_map\" />\n      <input name=\"scale\" type=\"float\" value=\"{}\" />\n    </normalmap>",
                    f3(bake.normal_strength.unwrap_or(1.0))
                ));
                outs.push("    <output name=\"normal_out\" type=\"vector3\" nodename=\"normal\" />".to_string());
            } else {
                outs.push(format!("    <output name=\"{ours}_out\" type=\"{ty}\" nodename=\"{nm}\" />"));
            }
        }
        if let Some(df) = &disp_file {
            nodes.push(format!(
                "    <tiledimage name=\"height\" type=\"float\">\n      <input name=\"file\" type=\"filename\" value=\"{}\" />\n      <input name=\"uvtiling\" type=\"vector2\" value=\"{tile}\" />\n    </tiledimage>",
                esc(df)
            ));
            outs.push("    <output name=\"height_out\" type=\"float\" nodename=\"height\" />".to_string());
        }
        if !nodes.is_empty() {
            body.push(format!("  <nodegraph name=\"{ng}\">\n{}\n{}\n  </nodegraph>", nodes.join("\n"), outs.join("\n")));
        }
        let linked: HashSet<&str> = tex.iter().map(|x| x.0).collect();
        let sh = format!("SR_{m}");
        let cat = if standard { "standard_surface" } else { "open_pbr_surface" };
        let mut ins: Vec<String> = Vec::new();
        for (k, std_name) in TO_STANDARD.iter().copied() {
            let nm = if standard { std_name } else { k };
            if linked.contains(k) {
                ins.push(format!(
                    "    <input name=\"{nm}\" type=\"{}\" nodegraph=\"{ng}\" output=\"{k}_out\" />",
                    if k.ends_with("_color") { "color3" } else { "float" }
                ));
                continue;
            }
            let Some(pv) = bake.pbr.get(k) else { continue };
            let (is_arr, mut vals): (bool, Vec<f64>) = match pv {
                Value::Array(_) => {
                    let g = |i: usize| pv.get(i).map_or(f64::NAN, num_of);
                    (true, lin709([g(0), g(1), g(2)]).to_vec())
                }
                other => (false, vec![num_of(other)]),
            };
            if standard && !is_arr {
                if k == "emission_luminance" {
                    vals[0] *= LIGHT_SCALE;
                }
                if k == "thin_film_thickness" {
                    vals[0] *= 1000.0;
                }
            }
            let (ty, text) = if is_arr { ("color3", v3s(&vals)) } else { ("float", f3(vals[0])) };
            ins.push(format!("    <input name=\"{nm}\" type=\"{ty}\" value=\"{text}\" />"));
        }
        if linked.contains("normal") {
            ins.push(format!(
                "    <input name=\"{}\" type=\"vector3\" nodegraph=\"{ng}\" output=\"normal_out\" />",
                if standard { "normal" } else { "geometry_normal" }
            ));
        }
        if bake.pbr.get("geometry_thin_walled").is_some_and(truthy_value) {
            ins.push(if standard {
                "    <input name=\"thin_walled\" type=\"boolean\" value=\"true\" />".to_string()
            } else {
                "    <input name=\"geometry_thin_walled\" type=\"boolean\" value=\"true\" />".to_string()
            });
        }
        body.push(format!("  <{cat} name=\"{sh}\" type=\"surfaceshader\">\n{}\n  </{cat}>", ins.join("\n")));
        let mut disp_ref = String::new();
        if disp_file.is_some() {
            body.push(format!(
                "  <displacement name=\"DS_{m}\" type=\"displacementshader\">\n    <input name=\"displacement\" type=\"float\" nodegraph=\"{ng}\" output=\"height_out\" />\n    <input name=\"scale\" type=\"float\" value=\"{}\" />\n  </displacement>",
                f3(bake.displacement_scale * bake.disp_range[1])
            ));
            disp_ref = format!("\n    <input name=\"displacementshader\" type=\"displacementshader\" nodename=\"DS_{m}\" />");
        }
        body.push(format!(
            "  <surfacematerial name=\"{m}\" type=\"material\">\n    <input name=\"surfaceshader\" type=\"surfaceshader\" nodename=\"{sh}\" />{disp_ref}\n  </surfacematerial>"
        ));
    }
    let xml = format!(
        "<?xml version=\"1.0\"?>\n<!-- Written by CadCraft ModelCraft (MaterialX, {}); textures are PNG beside this file, UVs in meters. -->\n<materialx version=\"{}\" colorspace=\"lin_rec709\">\n{}\n</materialx>\n",
        if standard { "Standard Surface" } else { "OpenPBR Surface" },
        if standard { "1.38" } else { "1.39" },
        body.join("\n")
    );
    MtlxWritten { xml, files, notes }
}
