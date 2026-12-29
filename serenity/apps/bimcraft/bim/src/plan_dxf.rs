//! plan-dxf.js — a cc-dwg model as ASCII DXF R2000 (AC1015). DOM-free. The model is the plain-data record the JavaScript
//! reads (blocks, tables, header), held as `serde_json::Value` and read the way the JavaScript reads it.
//!
//!   model_dxf(model) → Ok((text, counts)) | Err(why the JavaScript throws)
//!
//! (The JavaScript 0.17.0 `app/plan-dxf.js`: MW.1687 DIMBLK, the end block of arrows and dots.)
//! BimCraft's own copy of the part of CadCraft's dxf2000.js that writes a model, cut down to what plan-cad.js makes: LINE,
//! CIRCLE, ARC, SPLINE, LWPOLYLINE, TEXT, HATCH, DIMENSION (with its unnamed *D block), layers, linetypes, text styles,
//! dimension styles, one layout. Every object has a handle and its owner.

use std::collections::{HashMap, HashSet};

use serde_json::{Map, Value as J};

use crate::js::{self, num_str};
use crate::jsv::{get, get_o, js_keys, num, sstr, sval, to_int32, truthy};

type R<T> = Result<T, String>;

fn deg(r: f64) -> f64 {
    (r * 180.0) / std::f64::consts::PI
}
/// `f(n)`: a number as the DXF writes it; anything that is not a finite number is "0.0".
pub fn f(n: f64) -> String {
    if !n.is_finite() || n.abs() < 1e-12 {
        return "0.0".to_string();
    }
    num_str(js::str_num(&format!("{:.14e}", n)))
}
/// `f(v)` for a JSON value: only a number counts.
fn fv(v: Option<&J>) -> String {
    match v {
        Some(J::Number(n)) => f(n.as_f64().unwrap_or(f64::NAN)),
        _ => "0.0".to_string(),
    }
}
/// `f(v || d)`.
fn f_or(v: Option<&J>, d: f64) -> String {
    if truthy(v) { fv(v) } else { f(d) }
}
/// Text for an R2000 DXF (Windows-1252 file): ASCII as is, everything else as \U+XXXX (per UTF-16 code unit).
pub fn enc(s: &str) -> String {
    let mut out = String::new();
    let mut in_break = false;
    for u in s.encode_utf16() {
        if u == 10 || u == 13 {
            if !in_break {
                out.push(' ');
            }
            in_break = true;
            continue;
        }
        in_break = false;
        if (0x20..=0x7e).contains(&u) {
            out.push(u as u8 as char);
        } else {
            out.push_str(&format!("\\U+{:04X}", u));
        }
    }
    out
}
fn enc_v(v: Option<&J>) -> String {
    enc(&sval(v))
}
fn dim_code(name: &str) -> Option<i64> {
    Some(match name {
        "DIMSCALE" => 40,
        "DIMASZ" => 41,
        "DIMEXO" => 42,
        "DIMEXE" => 44,
        "DIMTXT" => 140,
        "DIMTSZ" => 142,
        "DIMGAP" => 147,
        "DIMTIH" => 73,
        "DIMTOH" => 74,
        "DIMTAD" => 77,
        "DIMZIN" => 78,
        "DIMDEC" => 271,
        "DIMLUNIT" => 277,
        _ => return None,
    })
}
fn is_int_code(c: i64) -> bool {
    matches!(c, 73 | 74 | 77 | 78 | 271 | 277)
}
fn i32_of(v: Option<&J>) -> i32 {
    to_int32(num(v))
}
fn arr<'a>(v: Option<&'a J>, what: &str) -> R<&'a Vec<J>> {
    match v {
        Some(J::Array(a)) => Ok(a),
        _ => Err(format!("{what} is not an array")),
    }
}
fn or_empty<'a>(v: Option<&'a J>) -> &'a [J] {
    match v {
        Some(J::Array(a)) if truthy(v) => a,
        _ => &[],
    }
}

struct Rec {
    br: String,
    block: String,
    endblk: String,
    layout: Option<String>,
}

struct Dxf {
    out: Vec<String>,
    seed: u64,
    counts: Map<String, J>,
    lt_names: HashSet<String>,
}

impl Dxf {
    fn w(&mut self, code: i64, v: impl AsRef<str>) {
        self.out.push(format!("{code:>3}"));
        self.out.push(v.as_ref().to_string());
    }
    fn wi(&mut self, code: i64, v: i64) {
        self.w(code, v.to_string());
    }
    /// `w(code, raw JSON value)`: `String(v)`.
    fn wj(&mut self, code: i64, v: Option<&J>) {
        let s = sstr(v);
        self.w(code, s);
    }
    fn h(&mut self) -> String {
        let s = format!("{:X}", self.seed);
        self.seed += 1;
        s
    }
    fn p(&mut self, c: i64, p: Option<&J>) {
        let (x, y, z) = (get_o(p, "x"), get_o(p, "y"), get_o(p, "z"));
        self.w(c, fv(x));
        self.w(c + 10, fv(y));
        self.w(c + 20, fv(z));
    }
    fn lt_name(&self, n: Option<&J>) -> Option<String> {
        if !truthy(n) {
            return None;
        }
        let s = sval(n);
        let l = s.to_lowercase();
        if l == "bylayer" {
            None
        } else if l == "byblock" {
            Some("ByBlock".to_string())
        } else if l == "continuous" {
            Some("Continuous".to_string())
        } else if self.lt_names.contains(&s.to_uppercase()) {
            Some(s)
        } else {
            None
        }
    }
    fn entry(&mut self, ty: &str, eh: &str, th: &str, sub: &str, name: &str, flags: i64) {
        self.w(0, ty);
        self.w(if ty == "DIMSTYLE" { 105 } else { 5 }, eh);
        self.w(330, th);
        self.w(100, "AcDbSymbolTableRecord");
        self.w(100, sub);
        self.w(2, name);
        self.wi(70, flags);
    }
    fn table_head(&mut self, name: &str, th: &str, n: usize) {
        self.w(0, "TABLE");
        self.w(2, name);
        self.w(5, th);
        self.w(330, "0");
        self.w(100, "AcDbSymbolTable");
        self.wi(70, n as i64);
        if name == "DIMSTYLE" {
            self.w(100, "AcDbDimStyleTable");
        }
    }
    fn head(&mut self, ty: &str, e: &J, owner: &str) -> String {
        let own = self.h();
        self.w(0, ty);
        self.w(5, &own);
        self.w(330, owner);
        self.w(100, "AcDbEntity");
        let layer = if truthy(get(e, "layer")) { enc_v(get(e, "layer")) } else { "0".to_string() };
        self.w(8, layer);
        if let Some(lt) = self.lt_name(get(e, "linetype")) {
            self.w(6, lt);
        }
        let c = get(e, "color").filter(|_| truthy(get(e, "color")));
        if let Some(c) = c {
            let idx = get(c, "index");
            if idx.is_some() && idx != Some(&J::from(256)) && !matches!(idx, Some(J::Number(n)) if n.as_f64() == Some(256.0)) {
                self.wj(62, idx);
            }
            if let Some(rgb) = get(c, "rgb") {
                let v = (i32_of(Some(rgb)) & 0xff_ffff) as i64;
                self.wi(420, v);
            }
        }
        if let Some(J::Number(n)) = get(e, "lineweight") {
            let n = n.as_f64().unwrap_or(f64::NAN);
            if n.is_finite() && n != -1.0 {
                self.w(370, num_str(n));
            }
        }
        let lts = get(e, "ltscale");
        if num(lts) > 0.0 && !matches!(lts, Some(J::Number(n)) if n.as_f64() == Some(1.0)) {
            self.w(48, fv(lts));
        }
        let cnt = self.counts.get(ty).and_then(J::as_i64).unwrap_or(0);
        self.counts.insert(ty.to_string(), J::from(cnt + 1));
        own
    }

    fn entity(&mut self, e: &J, owner: &str) -> R<()> {
        let ty = sval(get(e, "type"));
        match ty.as_str() {
            "LINE" => {
                self.head("LINE", e, owner);
                self.w(100, "AcDbLine");
                self.p(10, get(e, "start"));
                self.p(11, get(e, "end"));
            }
            "CIRCLE" => {
                self.head("CIRCLE", e, owner);
                self.w(100, "AcDbCircle");
                self.p(10, get(e, "center"));
                self.w(40, fv(get(e, "radius")));
            }
            "ARC" => {
                self.head("ARC", e, owner);
                self.w(100, "AcDbCircle");
                self.p(10, get(e, "center"));
                self.w(40, fv(get(e, "radius")));
                self.w(100, "AcDbArc");
                self.w(50, f(deg(num(get(e, "startAngle")))));
                self.w(51, f(deg(num(get(e, "endAngle")))));
            }
            "SPLINE" => {
                let knots = arr(get(e, "knots"), "knots")?;
                let control = arr(get(e, "control"), "control")?;
                let fit = arr(get(e, "fit"), "fit")?;
                self.head("SPLINE", e, owner);
                self.w(100, "AcDbSpline");
                self.w(210, "0.0");
                self.w(220, "0.0");
                self.w(230, "1.0");
                self.wi(70, i32_of(get(e, "flags")) as i64);
                self.wj(71, get(e, "degree"));
                self.wi(72, knots.len() as i64);
                self.wi(73, control.len() as i64);
                self.wi(74, fit.len() as i64);
                self.w(42, "0.0000000001");
                self.w(43, "0.0000000001");
                self.w(44, "0.0000000001");
                for k in knots {
                    self.wj(40, Some(k));
                }
                for q in control {
                    self.p(10, Some(q));
                }
                for q in fit {
                    self.p(11, Some(q));
                }
            }
            "LWPOLYLINE" => {
                let vs = arr(get(e, "vertices"), "vertices")?;
                self.head("LWPOLYLINE", e, owner);
                self.w(100, "AcDbPolyline");
                self.wi(90, vs.len() as i64);
                self.wi(70, i64::from(truthy(get(e, "closed"))));
                self.w(43, "0.0");
                for v in vs {
                    self.w(10, fv(get(v, "x")));
                    self.w(20, fv(get(v, "y")));
                    if truthy(get(v, "bulge")) {
                        self.w(42, fv(get(v, "bulge")));
                    }
                }
            }
            "TEXT" => {
                self.head("TEXT", e, owner);
                self.w(100, "AcDbText");
                self.p(10, get(e, "insert"));
                self.w(40, fv(get(e, "height")));
                self.w(1, enc_v(get(e, "value")));
                if truthy(get(e, "rotation")) {
                    self.w(50, f(deg(num(get(e, "rotation")))));
                }
                let st = if truthy(get(e, "style")) { enc_v(get(e, "style")) } else { "Standard".to_string() };
                self.w(7, st);
                if truthy(get(e, "hAlign")) {
                    self.wj(72, get(e, "hAlign"));
                }
                if truthy(get(e, "hAlign")) || truthy(get(e, "vAlign")) {
                    let a = if truthy(get(e, "align")) { get(e, "align") } else { get(e, "insert") };
                    self.p(11, a);
                }
                self.w(100, "AcDbText");
                if truthy(get(e, "vAlign")) {
                    self.wj(73, get(e, "vAlign"));
                }
            }
            "HATCH" => self.hatch(e, owner)?,
            "DIMENSION" => {
                self.head("DIMENSION", e, owner);
                self.w(100, "AcDbDimension");
                self.w(2, enc_v(get(e, "block")));
                self.p(10, get(e, "defPoint"));
                self.p(11, get(e, "textMid"));
                let fl =
                    if get(e, "flags").is_none() || matches!(get(e, "flags"), Some(J::Null)) { get(e, "dimType") } else { get(e, "flags") };
                self.wj(70, fl);
                if truthy(get(e, "attach")) {
                    self.wj(71, get(e, "attach"));
                } else {
                    self.w(71, "5");
                }
                if truthy(get(e, "text")) {
                    self.w(1, enc_v(get(e, "text")));
                }
                let st = if truthy(get(e, "style")) { enc_v(get(e, "style")) } else { "Standard".to_string() };
                self.w(3, st);
                self.w(100, "AcDbAlignedDimension");
                self.p(13, get(e, "xline1"));
                self.p(14, get(e, "xline2"));
                if (i32_of(get(e, "dimType")) & 7) == 0 {
                    self.w(50, f(deg(num(get(e, "angle")))));
                    self.w(100, "AcDbRotatedDimension");
                }
            }
            _ => {
                let c = self.counts.get("skipped").and_then(J::as_i64).unwrap_or(0);
                self.counts.insert("skipped".to_string(), J::from(c + 1));
            }
        }
        Ok(())
    }

    fn hatch(&mut self, e: &J, owner: &str) -> R<()> {
        let loops = arr(get(e, "loops"), "loops")?;
        let solid = get(e, "solid") != Some(&J::Bool(false));
        self.head("HATCH", e, owner);
        self.w(100, "AcDbHatch");
        for (c, v) in [(10, "0.0"), (20, "0.0"), (30, "0.0"), (210, "0.0"), (220, "0.0"), (230, "1.0")] {
            self.w(c, v);
        }
        let nm = if solid { "SOLID".to_string() } else { enc_v(get(e, "pattern")) };
        self.w(2, nm);
        self.wi(70, i64::from(solid));
        self.wi(71, 0);
        self.wi(91, loops.len() as i64);
        for l in loops {
            let pl = get(l, "polyline").ok_or("loop without polyline")?;
            let v = arr(get(pl, "vertices"), "vertices")?;
            self.wi(92, (i32_of(get(l, "flags")) | 2) as i64);
            self.wi(72, 0);
            self.wi(73, 1);
            self.wi(93, v.len() as i64);
            for q in v {
                self.w(10, fv(get(q, "x")));
                self.w(20, fv(get(q, "y")));
            }
            self.wi(97, 0);
        }
        if solid {
            self.wi(75, i32_of(get(e, "style")) as i64);
            self.wi(76, 1);
            self.wi(98, 0);
            return Ok(());
        }
        let lines = arr(get(e, "lines"), "lines")?;
        self.wi(75, i32_of(get(e, "style")) as i64);
        self.wi(76, i32_of(get(e, "patternType")) as i64);
        self.w(52, f(deg(num(get(e, "angle")))));
        self.w(41, f_or(get(e, "scale"), 1.0));
        self.wi(77, 0);
        self.wi(78, lines.len() as i64);
        for l in lines {
            let dashes = arr(get(l, "dashes"), "dashes")?;
            self.w(53, f(deg(num(get(l, "angle")))));
            let (b, o) = (get(l, "base"), get(l, "offset"));
            self.w(43, fv(get_o(b, "x")));
            self.w(44, fv(get_o(b, "y")));
            self.w(45, fv(get_o(o, "x")));
            self.w(46, fv(get_o(o, "y")));
            self.wi(79, dashes.len() as i64);
            for d in dashes {
                self.w(49, fv(Some(d)));
            }
        }
        self.wi(98, 0);
        if let Some(J::Object(x)) = get(e, "xdata").filter(|v| truthy(Some(v))) {
            for k in js_keys(x) {
                self.w(1001, k);
                if let Some(J::Array(items)) = x.get(k) {
                    for it in items {
                        let code = num(it.get(0));
                        self.w(code as i64, enc_v(it.get(1)));
                    }
                }
            }
        }
        Ok(())
    }
}

fn name_of(b: &J) -> String {
    sval(get(b, "name"))
}

/// `modelDxf(model)`: the DXF text and the report's counts (a JSON object), or the reason the JavaScript throws.
pub fn model_dxf(model: &J) -> R<(String, J)> {
    let mut d = Dxf { out: Vec::new(), seed: 1, counts: Map::new(), lt_names: HashSet::new() };
    let blocks = arr(get(model, "blocks"), "model.blocks")?;
    let mut hh = |d: &mut Dxf| d.h();
    let hs: Vec<String> = (0..22).map(|_| hh(&mut d)).collect();
    let [
        vport_t,
        ltype_t,
        layer_t,
        style_t,
        view_t,
        ucs_t,
        appid_t,
        dim_t,
        br_t,
        vport,
        by_block,
        by_layer,
        cont,
        app,
        dim,
        nod,
        groups,
        layouts_d,
        mls_d,
        mls,
        ps_d,
        ps_n,
    ]: [String; 22] = hs.try_into().map_err(|_| "handles".to_string())?;
    let default_ms = J::Object(Map::from_iter([("name".to_string(), J::from("*Model_Space")), ("entities".to_string(), J::Array(vec![]))]));
    let default_ps = J::Object(Map::from_iter([("name".to_string(), J::from("*Paper_Space")), ("entities".to_string(), J::Array(vec![]))]));
    let ms_i = blocks.iter().position(|b| get(b, "name") == Some(&J::from("*Model_Space")));
    let ps_i = blocks.iter().position(|b| get(b, "name") == Some(&J::from("*Paper_Space")));
    let ms = ms_i.map_or(&default_ms, |i| &blocks[i]);
    let ps = ps_i.map_or(&default_ps, |i| &blocks[i]);
    let mut list: Vec<&J> = vec![ms, ps];
    for (i, b) in blocks.iter().enumerate() {
        if Some(i) != ms_i && Some(i) != ps_i {
            list.push(b);
        }
    }
    let mut rec: HashMap<String, Rec> = HashMap::new();
    for b in &list {
        let r = Rec { br: d.h(), block: d.h(), endblk: d.h(), layout: None };
        rec.insert(name_of(b), r);
    }
    let layouts: Vec<(&str, i64, &J, String)> = vec![("Model", 0, ms, d.h()), ("Layout1", 1, ps, d.h())];
    for (_, _, sp, lh) in &layouts {
        if let Some(r) = rec.get_mut(&name_of(sp)) {
            r.layout = Some(lh.clone());
        }
    }
    let hd = get(model, "header").filter(|v| truthy(Some(v)));
    let hdv = |k: &str| hd.and_then(|h| get(h, k));

    // ---- HEADER
    d.w(0, "SECTION");
    d.w(2, "HEADER");
    d.w(9, "$ACADVER");
    d.w(1, "AC1015");
    d.w(9, "$DWGCODEPAGE");
    d.w(3, "ANSI_1252");
    let seed_at = d.out.len() + 3;
    d.w(9, "$HANDSEED");
    d.w(5, "FFFF");
    d.w(9, "$INSBASE");
    d.w(10, "0.0");
    d.w(20, "0.0");
    d.w(30, "0.0");
    if truthy(hdv("EXTMIN")) && truthy(hdv("EXTMAX")) {
        d.w(9, "$EXTMIN");
        d.w(10, fv(get_o(hdv("EXTMIN"), "x")));
        d.w(20, fv(get_o(hdv("EXTMIN"), "y")));
        d.w(30, "0.0");
        d.w(9, "$EXTMAX");
        d.w(10, fv(get_o(hdv("EXTMAX"), "x")));
        d.w(20, fv(get_o(hdv("EXTMAX"), "y")));
        d.w(30, "0.0");
    }
    d.w(9, "$INSUNITS");
    d.wi(70, i32_of(hdv("INSUNITS")) as i64);
    d.w(9, "$MEASUREMENT");
    if matches!(hdv("MEASUREMENT"), None | Some(J::Null)) {
        d.w(70, "1");
    } else {
        d.wj(70, hdv("MEASUREMENT"));
    }
    d.w(9, "$LUNITS");
    if truthy(hdv("LUNITS")) {
        d.wj(70, hdv("LUNITS"));
    } else {
        d.w(70, "2");
    }
    d.w(9, "$LUPREC");
    let lp = match hdv("LUPREC") {
        Some(J::Number(n)) => to_int32(n.as_f64().unwrap_or(0.0)) as i64,
        _ => 0,
    };
    d.wi(70, lp);
    d.w(9, "$LTSCALE");
    d.w(40, f_or(hdv("LTSCALE"), 1.0));
    d.w(9, "$PSLTSCALE");
    d.wi(70, 0);
    d.w(9, "$LWDISPLAY");
    d.wi(290, 1);
    d.w(9, "$CLAYER");
    d.w(8, "0");
    d.w(9, "$DIMSTYLE");
    d.w(2, "Standard");
    d.w(9, "$TEXTSTYLE");
    d.w(7, "Standard");
    d.w(9, "$TILEMODE");
    d.wi(70, 1);
    d.w(0, "ENDSEC");
    d.w(0, "SECTION");
    d.w(2, "CLASSES");
    for (dxf, cpp) in
        [("ACDBDICTIONARYWDFLT", "AcDbDictionaryWithDefault"), ("ACDBPLACEHOLDER", "AcDbPlaceHolder"), ("LAYOUT", "AcDbLayout")]
    {
        d.w(0, "CLASS");
        d.w(1, dxf);
        d.w(2, cpp);
        d.w(3, "ObjectDBX Classes");
        for c in [90, 91, 280, 281] {
            d.wi(c, 0);
        }
    }
    d.w(0, "ENDSEC");

    // ---- TABLES
    d.w(0, "SECTION");
    d.w(2, "TABLES");
    let tables = get(model, "tables").filter(|v| truthy(Some(v))).ok_or("model.tables is missing")?;
    let e0 = if truthy(hdv("EXTMIN")) { hdv("EXTMIN") } else { None };
    let e1 = if truthy(hdv("EXTMAX")) { hdv("EXTMAX") } else { None };
    let c0 = |k: &str, dflt: f64| if e0.is_some() { num(get_o(e0, k)) } else { dflt };
    let c1 = |k: &str, dflt: f64| if e1.is_some() { num(get_o(e1, k)) } else { dflt };
    let (e0x, e0y, e1x, e1y) = (c0("x", 0.0), c0("y", 0.0), c1("x", 12.0), c1("y", 9.0));
    d.table_head("VPORT", &vport_t, 1);
    d.entry("VPORT", &vport, &vport_t, "AcDbViewportTableRecord", "*Active", 0);
    for (c, v) in [(10, "0.0".to_string()), (20, "0.0".to_string()), (11, "1.0".to_string()), (21, "1.0".to_string())] {
        d.w(c, v);
    }
    d.w(12, f((e0x + e1x) / 2.0));
    d.w(22, f((e0y + e1y) / 2.0));
    for (c, v) in [
        (13, "0.0"),
        (23, "0.0"),
        (14, "1.0"),
        (24, "1.0"),
        (15, "1.0"),
        (25, "1.0"),
        (16, "0.0"),
        (26, "0.0"),
        (36, "1.0"),
        (17, "0.0"),
        (27, "0.0"),
        (37, "0.0"),
    ] {
        d.w(c, v);
    }
    d.w(40, f(js::max(js::max(e1y - e0y, (e1x - e0x) / 1.5), 1.0) * 1.05));
    for (c, v) in [(41, "1.5"), (42, "50.0"), (43, "0.0"), (44, "0.0"), (50, "0.0"), (51, "0.0")] {
        d.w(c, v);
    }
    for (c, v) in [(71, 0), (72, 1000), (73, 1), (74, 3), (75, 0), (76, 0), (77, 0), (78, 0)] {
        d.wi(c, v);
    }
    d.w(0, "ENDTAB");

    let lts: &[J] = or_empty(get(tables, "linetypes"));
    d.lt_names = ["BYLAYER", "BYBLOCK", "CONTINUOUS"].iter().map(|s| s.to_string()).collect();
    for l in lts {
        d.lt_names.insert(name_of(l).to_uppercase());
    }
    d.table_head("LTYPE", &ltype_t, 3 + lts.len());
    for (eh, n, ds) in [(&by_block, "ByBlock", ""), (&by_layer, "ByLayer", ""), (&cont, "Continuous", "Solid line")] {
        d.entry("LTYPE", eh, &ltype_t, "AcDbLinetypeTableRecord", n, 0);
        d.w(3, ds);
        d.wi(72, 65);
        d.wi(73, 0);
        d.w(40, "0.0");
    }
    for l in lts {
        let eh = d.h();
        let els = arr(get(l, "elements"), "elements")?;
        d.entry("LTYPE", &eh, &ltype_t, "AcDbLinetypeTableRecord", &enc(&name_of(l)), 0);
        let desc = if truthy(get(l, "description")) { enc_v(get(l, "description")) } else { enc(&name_of(l)) };
        d.w(3, desc);
        d.wi(72, 65);
        d.wi(73, els.len() as i64);
        d.w(40, fv(get(l, "patternLength")));
        for x in els {
            d.w(49, fv(get(x, "length")));
            d.wi(74, 0);
        }
    }
    d.w(0, "ENDTAB");

    let ls: &[J] = or_empty(get(tables, "layers"));
    let has_zero = ls.iter().any(|l| get(l, "name") == Some(&J::from("0")));
    d.table_head("LAYER", &layer_t, ls.len() + usize::from(!has_zero));
    if !has_zero {
        let eh = d.h();
        d.entry("LAYER", &eh, &layer_t, "AcDbLayerTableRecord", "0", 0);
        d.wi(62, 7);
        d.w(6, "Continuous");
        d.wi(370, -3);
        d.w(390, &ps_n);
    }
    for l in ls {
        let eh = d.h();
        let fl = (i64::from(truthy(get(l, "frozen")))) | (if truthy(get(l, "locked")) { 4 } else { 0 });
        d.entry("LAYER", &eh, &layer_t, "AcDbLayerTableRecord", &enc(&name_of(l)), fl);
        let col = get(l, "color").filter(|v| truthy(Some(v)));
        let ci = match get_o(col, "index") {
            None | Some(J::Null) => J::from(7),
            Some(v) => v.clone(),
        };
        let ci_or7 = if truthy(Some(&ci)) { ci.clone() } else { J::from(7) };
        if truthy(get(l, "off")) {
            let n = -num(Some(&ci_or7)).abs();
            d.w(62, num_str(n));
        } else {
            d.wj(62, Some(&ci_or7));
        }
        if let Some(rgb) = get_o(col, "rgb") {
            let v = (i32_of(Some(rgb)) & 0xff_ffff) as i64;
            d.wi(420, v);
        }
        let ltn = d.lt_name(get(l, "linetype")).unwrap_or_else(|| "Continuous".to_string());
        d.w(6, ltn);
        if get(l, "plot") == Some(&J::Bool(false)) {
            d.wi(290, 0);
        }
        match get(l, "lineweight") {
            Some(J::Number(n)) if n.as_f64().is_some_and(f64::is_finite) => d.w(370, num_str(n.as_f64().unwrap_or(0.0))),
            _ => d.wi(370, -3),
        }
        d.w(390, &ps_n);
    }
    d.w(0, "ENDTAB");

    let style_list: Vec<J> = match get(tables, "styles") {
        Some(J::Array(a)) if !a.is_empty() => a.clone(),
        _ => vec![J::Object(Map::from_iter([("name".to_string(), J::from("Standard")), ("font".to_string(), J::from("txt"))]))],
    };
    let mut style_h: HashMap<String, Option<String>> = HashMap::new();
    for (i, s) in style_list.iter().enumerate() {
        let v = if i > 0 { Some(d.h()) } else { None };
        style_h.insert(name_of(s).to_uppercase(), v);
    }
    let std_h = d.h();
    style_h.insert(name_of(&style_list[0]).to_uppercase(), Some(std_h.clone()));
    d.table_head("STYLE", &style_t, style_list.len());
    for s in &style_list {
        let eh = style_h.get(&name_of(s).to_uppercase()).cloned().flatten().unwrap_or_default();
        d.entry("STYLE", &eh, &style_t, "AcDbTextStyleTableRecord", &enc(&name_of(s)), 0);
        d.w(40, f_or(get(s, "height"), 0.0));
        d.w(41, f_or(get(s, "widthFactor"), 1.0));
        d.w(50, "0.0");
        d.wi(71, 0);
        d.w(42, "2.5");
        let font = if truthy(get(s, "font")) { enc_v(get(s, "font")) } else { "txt".to_string() };
        d.w(3, font);
        d.w(4, "");
    }
    d.w(0, "ENDTAB");
    for (n, th) in [("VIEW", &view_t), ("UCS", &ucs_t)] {
        d.table_head(n, th, 0);
        d.w(0, "ENDTAB");
    }
    let own = blocks.iter().any(|b| or_empty(get(b, "entities")).iter().any(|e| truthy(get_o(get(e, "xdata"), "CADCRAFT"))));
    d.table_head("APPID", &appid_t, if own { 2 } else { 1 });
    d.entry("APPID", &app, &appid_t, "AcDbRegAppTableRecord", "ACAD", 0);
    if own {
        let eh = d.h();
        d.entry("APPID", &eh, &appid_t, "AcDbRegAppTableRecord", "CADCRAFT", 0);
    }
    d.w(0, "ENDTAB");
    let dims: Vec<J> = match get(tables, "dimstyles") {
        Some(J::Array(a)) if !a.is_empty() => a.clone(),
        _ => vec![J::Object(Map::from_iter([("name".to_string(), J::from("Standard")), ("vars".to_string(), J::Object(Map::new()))]))],
    };
    d.table_head("DIMSTYLE", &dim_t, dims.len());
    for (k, ds) in dims.iter().enumerate() {
        let eh = if k > 0 { d.h() } else { dim.clone() };
        d.entry("DIMSTYLE", &eh, &dim_t, "AcDbDimStyleTableRecord", &enc(&name_of(ds)), 0);
        if let Some(J::Object(vars)) = get(ds, "vars").filter(|v| truthy(Some(v))) {
            for k in js_keys(vars) {
                if let Some(code) = dim_code(k) {
                    let v = vars.get(k);
                    if is_int_code(code) {
                        d.wi(code, i32_of(v) as i64);
                    } else {
                        d.w(code, fv(v));
                    }
                }
            }
        }
        let key = sstr(get_o(get(ds, "vars"), "DIMTXSTY")).to_uppercase();
        let h340 = style_h.get(&key).cloned().flatten().unwrap_or_else(|| std_h.clone());
        d.w(340, h340);
        let blk = get_o(get(ds, "vars"), "DIMBLK").filter(|v| truthy(Some(v))).and_then(|v| rec.get(&sval(Some(v))));
        if let Some(r) = blk {
            let br = r.br.clone();
            d.w(342, br);
        }
    }
    d.w(0, "ENDTAB");
    d.table_head("BLOCK_RECORD", &br_t, rec.len());
    for b in &list {
        let (br, layout) = {
            let r = rec.get(&name_of(b)).ok_or("record")?;
            (r.br.clone(), r.layout.clone())
        };
        d.entry("BLOCK_RECORD", &br, &br_t, "AcDbBlockTableRecord", &enc(&name_of(b)), 0);
        d.w(340, layout.unwrap_or_else(|| "0".to_string()));
    }
    d.w(0, "ENDTAB");
    d.w(0, "ENDSEC");

    // ---- BLOCKS
    d.w(0, "SECTION");
    d.w(2, "BLOCKS");
    for (i, b) in list.iter().enumerate() {
        let (br, block, endblk) = {
            let r = rec.get(&name_of(b)).ok_or("record")?;
            (r.br.clone(), r.block.clone(), r.endblk.clone())
        };
        let is_paper = i == 1;
        let special = i < 2;
        let name = enc(&name_of(b));
        d.w(0, "BLOCK");
        d.w(5, &block);
        d.w(330, &br);
        d.w(100, "AcDbEntity");
        if is_paper {
            d.wi(67, 1);
        }
        d.w(8, "0");
        d.w(100, "AcDbBlockBegin");
        d.w(2, &name);
        d.wi(70, i64::from(!special && name_of(b).starts_with('*')));
        d.p(10, get(b, "base"));
        d.w(3, &name);
        d.w(1, "");
        if !special {
            for e in or_empty(get(b, "entities")) {
                d.entity(e, &br)?;
            }
        }
        d.w(0, "ENDBLK");
        d.w(5, &endblk);
        d.w(330, &br);
        d.w(100, "AcDbEntity");
        if is_paper {
            d.wi(67, 1);
        }
        d.w(8, "0");
        d.w(100, "AcDbBlockEnd");
    }
    d.w(0, "ENDSEC");
    d.w(0, "SECTION");
    d.w(2, "ENTITIES");
    let ms_br = rec.get(&name_of(ms)).map(|r| r.br.clone()).ok_or("record")?;
    for e in or_empty(get(ms, "entities")) {
        d.entity(e, &ms_br)?;
    }
    d.w(0, "ENDSEC");

    // ---- OBJECTS
    d.w(0, "SECTION");
    d.w(2, "OBJECTS");
    fn dict(d: &mut Dxf, dh: &str, owner: &str, items: &[(&str, &str)]) {
        d.w(0, "DICTIONARY");
        d.w(5, dh);
        d.w(330, owner);
        d.w(100, "AcDbDictionary");
        d.wi(281, 1);
        for (k, v) in items {
            d.w(3, k);
            d.w(350, v);
        }
    }
    dict(
        &mut d,
        &nod,
        "0",
        &[("ACAD_GROUP", &groups), ("ACAD_LAYOUT", &layouts_d), ("ACAD_MLINESTYLE", &mls_d), ("ACAD_PLOTSTYLENAME", &ps_d)],
    );
    d.w(0, "ACDBDICTIONARYWDFLT");
    d.w(5, &ps_d);
    d.w(330, &nod);
    d.w(100, "AcDbDictionary");
    d.wi(281, 1);
    d.w(3, "Normal");
    d.w(350, &ps_n);
    d.w(100, "AcDbDictionaryWithDefault");
    d.w(340, &ps_n);
    d.w(0, "ACDBPLACEHOLDER");
    d.w(5, &ps_n);
    d.w(102, "{ACAD_REACTORS");
    d.w(330, &ps_d);
    d.w(102, "}");
    d.w(330, &ps_d);
    dict(&mut d, &groups, &nod, &[]);
    let lay_items: Vec<(&str, &str)> = layouts.iter().map(|l| (l.0, l.3.as_str())).collect();
    dict(&mut d, &layouts_d, &nod, &lay_items);
    dict(&mut d, &mls_d, &nod, &[("Standard", &mls)]);
    d.w(0, "MLINESTYLE");
    d.w(5, &mls);
    d.w(330, &mls_d);
    d.w(100, "AcDbMlineStyle");
    d.w(2, "Standard");
    d.wi(70, 0);
    d.w(3, "");
    d.wi(62, 256);
    d.w(51, "90.0");
    d.w(52, "90.0");
    d.wi(71, 2);
    for o in [0.5, -0.5] {
        d.w(49, f(o));
        d.wi(62, 256);
        d.w(6, "BYLAYER");
    }
    for (name, tab, space, lh) in &layouts {
        let paper = *tab > 0;
        d.w(0, "LAYOUT");
        d.w(5, lh);
        d.w(102, "{ACAD_REACTORS");
        d.w(330, &layouts_d);
        d.w(102, "}");
        d.w(330, &layouts_d);
        d.w(100, "AcDbPlotSettings");
        d.w(1, "");
        d.w(2, "none_device");
        d.w(4, "");
        d.w(6, "");
        for (c, v) in [
            (40, "0.0"),
            (41, "0.0"),
            (42, "0.0"),
            (43, "0.0"),
            (44, "420.0"),
            (45, "297.0"),
            (46, "0.0"),
            (47, "0.0"),
            (48, "0.0"),
            (49, "0.0"),
            (140, "0.0"),
            (141, "0.0"),
            (142, "1.0"),
            (143, "1.0"),
        ] {
            d.w(c, v);
        }
        d.wi(70, if paper { 688 } else { 1712 });
        d.wi(72, 1);
        d.wi(73, 0);
        d.wi(74, if paper { 5 } else { 0 });
        d.w(7, "");
        d.wi(75, if paper { 16 } else { 0 });
        d.w(147, "1.0");
        d.w(148, "0.0");
        d.w(149, "0.0");
        d.w(100, "AcDbLayout");
        d.w(1, *name);
        d.wi(70, 1);
        d.wi(71, *tab);
        for (c, v) in [
            (10, "0.0"),
            (20, "0.0"),
            (11, "420.0"),
            (21, "297.0"),
            (12, "0.0"),
            (22, "0.0"),
            (32, "0.0"),
            (14, "0.0"),
            (24, "0.0"),
            (34, "0.0"),
            (15, "0.0"),
            (25, "0.0"),
            (35, "0.0"),
            (146, "0.0"),
            (13, "0.0"),
            (23, "0.0"),
            (33, "0.0"),
            (16, "1.0"),
            (26, "0.0"),
            (36, "0.0"),
            (17, "0.0"),
            (27, "1.0"),
            (37, "0.0"),
        ] {
            d.w(c, v);
        }
        d.wi(76, 0);
        let br = rec.get(&name_of(space)).map(|r| r.br.clone()).ok_or("record")?;
        d.w(330, br);
    }
    d.w(0, "ENDSEC");
    d.w(0, "EOF");
    let seed_hex = format!("{:X}", d.seed);
    d.out[seed_at] = seed_hex;
    let text = d.out.join("\r\n") + "\r\n";
    Ok((text, J::Object(d.counts)))
}
