//! shapes/items.js: steel sections and standard parts as "CadCraft library item" format 1 documents (CadCraft 0.17.0).
//!
//! `section_item` (a section's view or an elevation `length` mm long), `part_item` (a standard part made by
//! `cc_part::shapes_parts::make_part`), `local_item` (the item made ready to place from the page: CC0, credited to CadCraft)
//! and `member_loops` (the loops the 3D member sweeps). The drawings are in millimetres on the layers PART / STEEL (object
//! lines) with the suffixes -THIN, -CENTER, -HIDDEN and -FILL.
//!
//! The words in an item (names, descriptions, attribute values) are data and stay English, as in every library item.
//! Spec gap: none known; the section table is cc-detail's, whose UK rows (the Blue Book) are another slice's, so a UK
//! section is only available once those rows are in `cc_detail::section_rows`.

#![allow(clippy::arithmetic_side_effects, clippy::indexing_slicing)]

use cc_cad::js::{num_to_string, round, to_fixed};
use cc_detail::sections::{Loop, STEEL_DENSITY, Shape, bbox, exact_area, outline};
use serde_json::{Map, Value, json};

/// `PART_TAGS`: the attributes every item carries in `source_attrs`.
pub const TAG_TYPE: &str = "CC-PART-TYPE";
pub const TAG_STD: &str = "CC-PART-STD";
pub const TAG_SIZE: &str = "CC-PART-SIZE";
pub const TAG_LENGTH: &str = "CC-PART-LENGTH";
pub const TAG_MATERIAL: &str = "CC-PART-MATERIAL";

/// `SECTION_SOURCES[id].title`.
pub fn source_title(id: &str) -> &'static str {
    match id {
        "aisc" => "AISC Shapes Database v16.0",
        "en" => "EN 10365:2017",
        "uk" => "Steel for Life Blue Book (UK)",
        _ => "",
    }
}

fn r3(v: f64) -> f64 {
    round(v * 1000.0) / 1000.0
}
fn r1(v: f64) -> f64 {
    round(v * 10.0) / 10.0
}
fn kgm(v: f64) -> f64 {
    round(v * 100.0) / 100.0
}
/// `String(x)` of a number.
fn s(x: f64) -> String {
    num_to_string(x)
}
/// `num(v)`: `String(Number(Number(v).toFixed(2)))` with a comma between thousands.
fn num(v: f64) -> String {
    let t = s(to_fixed(v, 2).parse::<f64>().unwrap_or(f64::NAN));
    // `\B(?=(\d{3})+(?!\d))`: commas into the digits before any decimal point (a number with an exponent is left as it is)
    if t.contains('e') || t.contains("Infinity") || t.contains("NaN") {
        return t;
    }
    let (sign, rest) = t.strip_prefix('-').map_or(("", t.as_str()), |r| ("-", r));
    let (int, frac) = rest.split_once('.').map_or((rest, ""), |(a, b)| (a, b));
    let mut out = String::new();
    let n = int.len();
    for (i, c) in int.chars().enumerate() {
        if i > 0 && (n - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    // the JavaScript pattern also puts commas into a long fraction's digits, counted from the point: `\B` is true between
    // two digits, and the lookahead needs 3k digits to the end of the run, so "1.23456" becomes "1.23,456"
    let mut f = String::new();
    let m = frac.len();
    for (i, c) in frac.chars().enumerate() {
        if i > 0 && (m - i) % 3 == 0 {
            f.push(',');
        }
        f.push(c);
    }
    if frac.is_empty() { format!("{sign}{out}") } else { format!("{sign}{out}.{f}") }
}

fn p3(pts: &[[f64; 3]]) -> Value {
    // `P(pts)`: [x, y] or [x, y, bulge], each rounded to 1 µm
    Value::Array(pts.iter().map(|&[x, y, b]| if b != 0.0 { json!([r3(x), r3(y), r3(b)]) } else { json!([r3(x), r3(y)]) }).collect())
}

fn layers(prefix: &str) -> Value {
    json!([
        { "name": prefix, "color": 7 },
        { "name": format!("{prefix}-THIN"), "color": 8 },
        { "name": format!("{prefix}-CENTER"), "color": 1 },
        { "name": format!("{prefix}-HIDDEN"), "color": 4 },
        { "name": format!("{prefix}-FILL"), "color": 254 },
    ])
}

/// `drawer(prefix)`: the entities of one drawing, as the JavaScript pushes them.
struct Drawer {
    prefix: &'static str,
    ents: Vec<Value>,
}
impl Drawer {
    fn new(prefix: &'static str) -> Self {
        Self { prefix, ents: Vec::new() }
    }
    fn layer(&self, k: &str) -> String {
        if k.is_empty() { self.prefix.to_string() } else { format!("{}-{k}", self.prefix) }
    }
    fn line(&mut self, x1: f64, y1: f64, x2: f64, y2: f64, k: &str) {
        let layer = self.layer(k);
        self.ents.push(json!({ "type": "line", "layer": layer, "color": null, "x1": r3(x1), "y1": r3(y1), "x2": r3(x2), "y2": r3(y2) }));
    }
    fn poly(&mut self, pts: &[[f64; 3]], closed: bool, k: &str) {
        let layer = self.layer(k);
        self.ents.push(json!({ "type": "poly", "layer": layer, "color": null, "pts": p3(pts), "closed": closed }));
    }
    fn poly2(&mut self, pts: &[[f64; 2]], closed: bool, k: &str) {
        let v: Vec<[f64; 3]> = pts.iter().map(|&[x, y]| [x, y, 0.0]).collect();
        self.poly(&v, closed, k);
    }
    fn circle(&mut self, x: f64, y: f64, r: f64, k: &str) {
        let layer = self.layer(k);
        self.ents.push(json!({ "type": "circle", "layer": layer, "color": null, "x": r3(x), "y": r3(y), "r": r3(r) }));
    }
    fn arc(&mut self, x: f64, y: f64, r: f64, a0: f64, a1: f64, k: &str) {
        let layer = self.layer(k);
        self.ents.push(json!({ "type": "arc", "layer": layer, "color": null, "x": r3(x), "y": r3(y), "r": r3(r), "a0": a0, "a1": a1 }));
    }
    fn fill(&mut self, loops: &[Loop]) {
        let layer = self.layer("FILL");
        let ls: Vec<Value> =
            loops.iter().map(|l| Value::Array(l.iter().flat_map(|&[x, y]| [json!(r3(x)), json!(r3(y))]).collect())).collect();
        self.ents.push(json!({ "type": "hatch", "layer": layer, "color": null, "solid": true, "loops": ls }));
    }
    fn cross(&mut self, x: f64, y: f64, a: f64, b: f64) {
        self.line(x - a, y, x + a, y, "CENTER");
        self.line(x, y - b, x, y + b, "CENTER");
    }
}

/// BK.96: the IFC class of a part type (`partIfc`).
pub fn part_ifc(ty: &str) -> (&'static str, &'static str) {
    match ty {
        "hex-bolt" => ("IfcMechanicalFastener", "BOLT"),
        "hex-screw" => ("IfcMechanicalFastener", "SCREW"),
        "hex-nut" | "washer" | "pin" | "key" => ("IfcMechanicalFastener", "NOTDEFINED"),
        _ => ("IfcDiscreteAccessory", "NOTDEFINED"),
    }
}
fn category_ifc(c: &str) -> &'static str {
    match c {
        "structural/steel" => "IfcMember",
        "mechanical/parts" => "IfcDiscreteAccessory",
        "details/generic" => "IfcAnnotation",
        _ => "IfcBuildingElementProxy",
    }
}

struct Item {
    category: &'static str,
    ifc: Option<(&'static str, &'static str)>,
    name: String,
    description: String,
    plan: Value,
    params: Value,
    attrs: Map<String, Value>,
}
fn item(i: Item) -> Value {
    let (class, predefined) = i.ifc.unwrap_or((category_ifc(i.category), "NOTDEFINED"));
    json!({
        "format": "cadcraft-library-item", "format_version": 1, "name": i.name, "kind": "detail", "category": i.category,
        "description": i.description, "maker": "", "model": "",
        "ifc": { "class": class, "predefined": predefined },
        "plan": i.plan, "body": null, "params": i.params, "source_attrs": i.attrs,
    })
}

/// `memberLoops(sec)`: the section's outline loops (mm), centred on its bounding box: what a 3D member sweeps.
pub fn member_loops(sec: &Shape) -> Vec<Loop> {
    outline(sec, 8)
}

fn family_type(f: &str) -> String {
    let t = match f {
        "W" => "W shape",
        "S" => "S shape",
        "C" => "Channel",
        "L" => "Angle",
        "HSS" => "Hollow structural section",
        "Pipe" => "Pipe",
        "IPE" => "IPE beam",
        "HEA" => "HEA beam",
        "HEB" => "HEB beam",
        "UPN" => "UPN channel",
        "UB" => "Universal beam",
        "UC" => "Universal column",
        "PFC" => "Parallel flange channel",
        "EA" => "Equal angle",
        "UEA" => "Unequal angle",
        "SHS" => "Square hollow section",
        "RHS" => "Rectangular hollow section",
        "CHS" => "Circular hollow section",
        "CFSHS" => "Cold formed square hollow section",
        "CFRHS" => "Cold formed rectangular hollow section",
        "CFCHS" => "Cold formed circular hollow section",
        other => other,
    };
    t.to_string()
}

/// `sec.massPub ?? exactArea(sec) * 1e-6 * STEEL_DENSITY` (kg/m).
pub fn section_mass(sec: &Shape) -> f64 {
    sec.mass_pub.unwrap_or_else(|| exact_area(sec) * 1e-6 * STEEL_DENSITY)
}

fn sec_dims(sec: &Shape) -> String {
    let mm = |v: f64| s(r1(v));
    let h_or_b = sec.h.unwrap_or_else(|| sec.b());
    match sec.kind.as_str() {
        "I" | "C" => {
            let r = if sec.r_or0() != 0.0 { format!(", r {}", mm(sec.r())) } else { String::new() };
            format!("d {}, bf {}, tw {}, tf {}{r} mm", mm(sec.d()), mm(sec.bf()), mm(sec.tw()), mm(sec.tf()))
        }
        "L" => format!("legs {} × {}, t {} mm", mm(h_or_b), mm(sec.b()), mm(sec.t())),
        "RHS" => format!("{} × {} mm, wall {} mm (design)", mm(sec.h.unwrap_or(f64::NAN)), mm(sec.b()), mm(sec.t())),
        "CHS" => format!("OD {} mm, wall {} mm (design)", mm(sec.big_d()), mm(sec.t())),
        _ => String::new(),
    }
}

/// `sectionItem(sec, { view, length })`: a steel section as a library item, its section view or an elevation `length` mm
/// long. `Err` for a length out of range (the JavaScript throws).
pub fn section_item(sec: &Shape, elevation: bool, length: f64) -> Result<Value, String> {
    let title = source_title(&sec.source);
    let loops = outline(sec, 8);
    let bb = bbox(loops.first().map_or(&[][..], Vec::as_slice));
    let mut d = Drawer::new("STEEL");
    let mass_m = section_mass(sec);
    let ty = family_type(&sec.family);
    let mut attrs = Map::new();
    attrs.insert(TAG_TYPE.into(), json!(ty));
    attrs.insert(TAG_STD.into(), json!(title));
    attrs.insert(TAG_SIZE.into(), json!(sec.name));
    attrs.insert(TAG_MATERIAL.into(), json!(""));
    let how = if sec.kind == "I" && sec.r_or0() != 0.0 {
        ""
    } else if sec.kind == "I" || sec.kind == "C" {
        " Drawn with parallel flanges and square corners."
    } else if sec.kind == "L" {
        " Drawn with square corners."
    } else {
        ""
    };
    if elevation {
        let lm = length;
        if !(lm > 0.0 && lm <= 1e6) {
            return Err("length out of range".into());
        }
        let h = bb.h / 2.0;
        let e = cc_cad::js::min(lm * 0.04, cc_cad::js::max(10.0, h * 0.5));
        d.poly2(&[[0.0, -h], [lm, -h], [lm, h], [0.0, h]], true, "");
        if sec.kind == "I" || sec.kind == "C" {
            for sg in [1.0, -1.0] {
                d.line(0.0, sg * (h - sec.tf()), lm, sg * (h - sec.tf()), "");
            }
        }
        if sec.kind == "L" {
            d.line(0.0, -h + sec.t(), lm, -h + sec.t(), "");
        }
        if sec.kind == "RHS" || sec.kind == "CHS" {
            for sg in [1.0, -1.0] {
                d.line(0.0, sg * (h - sec.t()), lm, sg * (h - sec.t()), "HIDDEN");
            }
        }
        d.line(-e, 0.0, lm + e, 0.0, "CENTER");
        attrs.insert(TAG_LENGTH.into(), json!(s(r1(lm))));
        return Ok(item(Item {
            category: "structural/steel",
            ifc: None,
            name: format!("{} elevation, {} mm", sec.name, num(lm)),
            description: format!(
                "{} ({ty}) from the {title}: {}; {} kg/m. Side elevation, {} mm long, from the middle of the left end.{how}",
                sec.name,
                sec_dims(sec),
                s(kgm(mass_m)),
                num(lm)
            ),
            plan: json!({ "layers": layers("STEEL"), "entities": d.ents }),
            params: json!({ "width": r1(lm), "depth": r1(bb.h), "weight_kg": round(mass_m * lm / 1000.0 * 100.0) / 100.0, "remarks": format!("{} kg/m", s(kgm(mass_m))) }),
            attrs,
        }));
    }
    d.fill(&loops);
    for l in &loops {
        d.poly2(l, true, "");
    }
    d.cross(0.0, 0.0, bb.w / 2.0 + cc_cad::js::max(5.0, bb.w * 0.12), bb.h / 2.0 + cc_cad::js::max(5.0, bb.h * 0.12));
    Ok(item(Item {
        category: "structural/steel",
        ifc: None,
        name: format!("{} section", sec.name),
        description: format!(
            "{} ({ty}) from the {title}: {}; {} kg/m. Cross-section at its center.{how}",
            sec.name,
            sec_dims(sec),
            s(kgm(mass_m))
        ),
        plan: json!({ "layers": layers("STEEL"), "entities": d.ents }),
        params: json!({ "width": r1(bb.w), "depth": r1(bb.h), "remarks": format!("{} kg/m", s(kgm(mass_m))) }),
        attrs,
    }))
}

fn g(v: &Value, k: &str) -> f64 {
    cc_part::jv::as_num(v.get(k)).unwrap_or(f64::NAN)
}

fn draw_part(d: &mut Drawer, how: &str, dims: &Value) {
    let pi = std::f64::consts::PI;
    match how {
        "bolt" => {
            let (dd, e, k, l, b, pitch) = (g(dims, "d"), g(dims, "e"), g(dims, "k"), g(dims, "l"), g(dims, "b"), g(dims, "P"));
            // head across corners, its three visible faces
            d.poly2(&[[-e / 2.0, 0.0], [e / 2.0, 0.0], [e / 2.0, k], [-e / 2.0, k]], true, "");
            for x in [-e / 4.0, e / 4.0] {
                d.line(x, 0.0, x, k, "");
            }
            // shank with a 45° end chamfer of one pitch
            let c = cc_cad::js::min(pitch, dd / 4.0);
            d.poly2(
                &[[-dd / 2.0, 0.0], [-dd / 2.0, -l + c], [-dd / 2.0 + c, -l], [dd / 2.0 - c, -l], [dd / 2.0, -l + c], [dd / 2.0, 0.0]],
                false,
                "",
            );
            // ISO 6410: thread root thin, thread limit thick
            let d3 = dd - 1.22687 * pitch;
            let y_top = if b >= l { -cc_cad::js::min(2.0 * pitch, l / 4.0) } else { -(l - b) };
            for x in [-d3 / 2.0, d3 / 2.0] {
                d.line(x, -l + c, x, y_top, "THIN");
            }
            if b < l {
                d.line(-dd / 2.0, y_top, dd / 2.0, y_top, "");
            }
            d.line(0.0, k + 3.0, 0.0, -l - 3.0, "CENTER");
        }
        "nut" => {
            let (dd, sw, e, pitch) = (g(dims, "d"), g(dims, "s"), g(dims, "e"), g(dims, "P"));
            let hex: Vec<[f64; 2]> = (0..6)
                .map(|i| {
                    let a = pi / 3.0 * f64::from(i);
                    [e / 2.0 * cc_detail::js::cos(a), e / 2.0 * cc_detail::js::sin(a)]
                })
                .collect();
            d.poly2(&hex, true, "");
            d.circle(0.0, 0.0, 0.95 * sw / 2.0, "THIN");
            d.circle(0.0, 0.0, (dd - 1.0825 * pitch) / 2.0, "");
            d.arc(0.0, 0.0, dd / 2.0, 100.0, 10.0, "THIN");
            d.cross(0.0, 0.0, e / 2.0 + 3.0, e / 2.0 + 3.0);
        }
        "washer" => {
            let (d1, d2) = (g(dims, "d1"), g(dims, "d2"));
            d.circle(0.0, 0.0, d2 / 2.0, "");
            d.circle(0.0, 0.0, d1 / 2.0, "");
            d.cross(0.0, 0.0, d2 / 2.0 + 3.0, d2 / 2.0 + 3.0);
        }
        "pin" => {
            let (dd, c, l) = (g(dims, "d"), g(dims, "c"), g(dims, "l"));
            let (a, h) = (l / 2.0, dd / 2.0);
            d.poly2(&[[-a + c, -h], [a - c, -h], [a, -h + c], [a, h - c], [a - c, h], [-a + c, h], [-a, h - c], [-a, -h + c]], true, "");
            for x in [-a + c, a - c] {
                d.line(x, -h, x, h, "THIN");
            }
            d.line(-a - 3.0, 0.0, a + 3.0, 0.0, "CENTER");
        }
        "bearing" => {
            let (di, big) = (g(dims, "d"), g(dims, "D"));
            let w = (big - di) / 2.0;
            d.circle(0.0, 0.0, big / 2.0, "");
            d.circle(0.0, 0.0, di / 2.0, "");
            d.circle(0.0, 0.0, big / 2.0 - 0.3 * w, "THIN");
            d.circle(0.0, 0.0, di / 2.0 + 0.3 * w, "THIN");
            d.circle(0.0, 0.0, (big + di) / 4.0, "CENTER");
            d.cross(0.0, 0.0, big / 2.0 + 3.0, big / 2.0 + 3.0);
        }
        "key" => {
            let (b, l) = (g(dims, "b"), g(dims, "l"));
            let (x, y) = (l / 2.0 - b / 2.0, b / 2.0);
            d.poly(&[[-x, -y, 0.0], [x, -y, 1.0], [x, y, 0.0], [-x, y, 1.0]], true, "");
            d.line(-l / 2.0 - 3.0, 0.0, l / 2.0 + 3.0, 0.0, "CENTER");
        }
        _ => {
            // gear
            let (da, dp, df, bore) = (g(dims, "da"), g(dims, "d"), g(dims, "df"), g(dims, "bore"));
            d.circle(0.0, 0.0, da / 2.0, "");
            d.circle(0.0, 0.0, dp / 2.0, "CENTER");
            d.circle(0.0, 0.0, df / 2.0, "THIN");
            if bore > 0.0 {
                d.circle(0.0, 0.0, bore / 2.0, "");
            }
            d.cross(0.0, 0.0, da / 2.0 + 3.0, da / 2.0 + 3.0);
        }
    }
}

fn draw_of(ty: &str) -> &'static str {
    match ty {
        "hex-screw" | "hex-bolt" => "bolt",
        "hex-nut" => "nut",
        "washer" => "washer",
        "pin" => "pin",
        "bearing" => "bearing",
        "key" => "key",
        _ => "gear",
    }
}

fn part_dims(p: &Value) -> String {
    let x = &p.get("dims").cloned().unwrap_or(Value::Null);
    let mm = |v: f64| format!("{} mm", s(r1(v)));
    let ty = p.get("type").and_then(Value::as_str).unwrap_or("");
    let inch = p.get("units").and_then(Value::as_str) == Some("in");
    let size = cc_part::js::str_of(p.get("size"));
    let thread = || {
        if inch {
            format!("thread {size} in, {} threads per inch", s(g(x, "tpi")))
        } else {
            format!("thread M{} × {}", s(g(x, "d")), s(g(x, "P")))
        }
    };
    match ty {
        "hex-screw" | "hex-bolt" => {
            let (l, b) = (g(x, "l"), g(x, "b"));
            format!(
                "{}, across flats {}, head {}, length {}{}",
                thread(),
                mm(g(x, "s")),
                mm(g(x, "k")),
                mm(l),
                if b < l { format!(", thread {}", mm(b)) } else { ", threaded to the head".to_string() }
            )
        }
        "hex-nut" => format!("{}, across flats {}, height {}", thread(), mm(g(x, "s")), mm(g(x, "m"))),
        "washer" => format!("inside {}, outside {}, thickness {}", mm(g(x, "d1")), mm(g(x, "d2")), mm(g(x, "h"))),
        "pin" => format!("diameter {}, length {}", mm(g(x, "d")), mm(g(x, "l"))),
        "bearing" => format!("bore {}, outside {}, width {}", mm(g(x, "d")), mm(g(x, "D")), mm(g(x, "B"))),
        "key" => {
            let shaft = x.get("shaft").and_then(Value::as_array);
            let sh = |i: usize| shaft.and_then(|a| a.get(i)).and_then(Value::as_f64).map_or_else(|| "undefined".to_string(), s);
            format!(
                "{} × {} mm, length {}, for shafts {}–{} mm (keyseat depth {} mm in the shaft, {} mm in the hub)",
                s(g(x, "b")),
                s(g(x, "h")),
                mm(g(x, "l")),
                sh(0),
                sh(1),
                s(g(x, "t1")),
                s(g(x, "t2"))
            )
        }
        "gear" => {
            let bore = g(x, "bore");
            format!(
                "module {}, {} teeth, 20° pressure angle, pitch diameter {}, tip {}, root {}, face width {}{}",
                s(g(x, "m")),
                s(g(x, "z")),
                mm(g(x, "d")),
                mm(g(x, "da")),
                mm(g(x, "df")),
                mm(g(x, "width")),
                if bore != 0.0 && !bore.is_nan() { format!(", bore {}", mm(bore)) } else { String::new() }
            )
        }
        _ => String::new(),
    }
}

fn view_text(how: &str) -> &'static str {
    match how {
        "bolt" => "Side view across corners; thread drawn by the ISO 6410 convention.",
        "nut" => "Face view; thread drawn by the ISO 6410 convention.",
        "washer" => "Face view.",
        "pin" => "Side view.",
        "bearing" => "Face view, simplified (rings and ball pitch circle).",
        "key" => "Top view (form A, round ends).",
        _ => {
            "Face view by the drawing convention: tip circle, pitch circle as a center line, root circle thin; teeth not drawn one by one."
        }
    }
}

/// `partItem(p)`: a standard part (`make_part(..)["part"]`) as a library item.
pub fn part_item(p: &Value) -> Value {
    let st = |k: &str| cc_part::js::str_of(p.get(k));
    let ty = st("type");
    let family = cc_part::shapes_parts::find_family(&st("family"));
    let fam_name = family.map_or("", |f| f.name);
    let how = draw_of(&ty);
    let mut d = Drawer::new("PART");
    let dims = p.get("dims").cloned().unwrap_or(Value::Null);
    draw_part(&mut d, how, &dims);
    let mut attrs = Map::new();
    attrs.insert(TAG_TYPE.into(), json!(st("name")));
    attrs.insert(TAG_STD.into(), json!(st("standard")));
    attrs.insert(TAG_SIZE.into(), json!(st("sizeText")));
    attrs.insert(TAG_MATERIAL.into(), json!(st("material")));
    let l = g(&dims, "l");
    if l != 0.0 && !l.is_nan() {
        attrs.insert(TAG_LENGTH.into(), json!(s(r1(l))));
    }
    let bx = p.get("box").cloned().unwrap_or(Value::Null);
    let mut params = Map::new();
    params.insert("width".into(), json!(r1(g(&bx, "w"))));
    params.insert("depth".into(), json!(r1(g(&bx, "d"))));
    params.insert("height".into(), json!(r1(g(&bx, "h"))));
    let mass = p.get("massKg").and_then(Value::as_f64).filter(|m| *m != 0.0);
    if let Some(m) = mass {
        params.insert("weight_kg".into(), json!(m));
    }
    let reference = if ty == "gear" {
        "Modules from ISO 54:1996, tooth form from the ISO 53:1998 basic rack.".to_string()
    } else {
        let title = st("standardTitle");
        let two: Vec<&str> = title.split(' ').take(2).collect();
        format!("Dimensions from {}.", two.join(" "))
    };
    let desc = format!(
        "{fam_name}, {}. {} {reference}{}",
        part_dims(p),
        view_text(how),
        if mass.is_some() { " Weight from the nominal shape in steel (7850 kg/m³), threads not taken off." } else { "" }
    );
    let desc: String = {
        // `.slice(0, 500)` counts UTF-16 units
        let mut units = 0usize;
        let mut out = String::new();
        for c in desc.chars() {
            units += c.len_utf16();
            if units > 500 {
                break;
            }
            out.push(c);
        }
        out
    };
    item(Item {
        category: "mechanical/parts",
        ifc: Some(part_ifc(&ty)),
        name: format!("{fam_name} {}", st("designation")),
        description: desc,
        plan: json!({ "layers": layers("PART"), "entities": d.ents }),
        params: Value::Object(params),
        attrs,
    })
}

/// `localItem(it)`: the item ready to place from the page: CC0, credited to CadCraft and to the table it comes from.
pub fn local_item(it: &Value) -> Value {
    let src = it.get("source_attrs").and_then(|a| a.get(TAG_STD)).and_then(Value::as_str).unwrap_or("");
    let name = cc_part::js::str_of(it.get("name"));
    let mut out = it.clone();
    if let Value::Object(m) = &mut out {
        let attribution =
            format!("“{name}” by CadCraft{}, CC0 1.0", if src.is_empty() { String::new() } else { format!(", dimensions from {src}") });
        m.insert(
            "license".into(),
            json!({ "id": "CC0-1.0", "holder": "CadCraft", "url": "https://creativecommons.org/publicdomain/zero/1.0/", "attribution": attribution }),
        );
        m.insert("provenance".into(), json!({ "library": "standard" }));
    }
    out
}
