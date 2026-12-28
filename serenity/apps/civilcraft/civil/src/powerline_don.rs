//! powerline/don.js (0.17.0): a study file another line program reads (`.DON`, XML text). UNTESTED WITH THE PROGRAM THAT
//! READS IT: the layout is built from a list of one file's field names, not from a real file (the JS says so too).
//!
//! - [`write_don`]: the study (project state, one line, the line's analysis, the library, units) as XML text, CRLF line
//!   ends, two-space indent; [`don_bytes`]: that text as ISO-8859-1 bytes (a character above U+00FF becomes `?`).
//! - [`read_don`]: untrusted text -> `{ ok, meta, supports, cantons, notes }`; a tolerant XML reader (no DTD, no entity
//!   beyond the five XML ones and numeric references, at most 200 000 elements, nesting over 100 ignored).
//! - [`don_to_state`]: a read file as a model.js overhead line.
//!
//! Studies, lines, the analysis and the library are JSON values shaped as in the JS (the analysis comes from checks.js).
//! Lengths and limits count UTF-16 code units, as the JS does. A named entity that is also an `Object` property name in
//! JS (`&constructor;`) is dropped here like any other unknown entity.

use std::collections::HashMap;

use serde_json::{Map, Value};

use crate::js::{self, fin, hypot, number, truthy};
use crate::powerline_sag::{N_PER_DAN, unit_m};

const LIM_BYTES: usize = 20 * 1024 * 1024;
const LIM_ELEMENTS: usize = 200_000;
const LIM_DEPTH: usize = 100;
const LIM_TAG: usize = 65536;
const LIM_TEXT: usize = 4096;
const LIM_SUPPORTS: usize = 2000;
const LIM_CANTONS: usize = 500;
const LIM_LIST: usize = 5000;
const NL: &str = "\r\n";

fn nature(m: &str) -> Option<&'static str> {
    Some(match m {
        "concrete" => "BA",
        "wood" => "BOIS",
        "steel" => "ACIER",
        "composite" => "COMPOSITE",
        "lattice" => "TREILLIS",
        _ => return None,
    })
}
fn nature_back(m: &str) -> &'static str {
    match m {
        "BA" | "BETON" => "concrete",
        "BOIS" | "WOOD" => "wood",
        "ACIER" | "METAL" => "steel",
        "COMPOSITE" => "composite",
        "TREILLIS" => "lattice",
        _ => "",
    }
}

// ---------------------------------------------------------------------------------------------------- writing

/// `esc(s)`: control characters and line breaks as spaces, the five XML characters as entities.
pub fn esc(s: &str) -> String {
    let mut t = String::with_capacity(s.len());
    for c in s.chars() {
        let u = c as u32;
        if (u <= 8) || u == 0x0b || u == 0x0c || (0x0e..=0x1f).contains(&u) || u == 0x7f {
            t.push(' ');
        } else {
            t.push(c);
        }
    }
    // [\r\n\t]+ -> one space
    let mut u = String::with_capacity(t.len());
    let mut in_run = false;
    for c in t.chars() {
        if matches!(c, '\r' | '\n' | '\t') {
            if !in_run {
                u.push(' ');
            }
            in_run = true;
        } else {
            in_run = false;
            u.push(c);
        }
    }
    u.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&apos;")
}
/// `fx(v, d)`: a finite number with `d` decimals (`-0.00` written `0.00`), None otherwise.
pub fn fx(v: f64, d: usize) -> Option<String> {
    if !v.is_finite() {
        return None;
    }
    let s = js::to_fixed(v, d);
    let neg_zero = (s.starts_with("-0.") && s[3..].bytes().all(|b| b == b'0')) || s == "-0";
    Some(if neg_zero { s[1..].to_string() } else { s })
}
/// `daN(N)`: newtons as daN with two decimals.
pub fn dan(n: f64) -> Option<String> {
    fx(if n.is_finite() { n / N_PER_DAN } else { f64::NAN }, 2)
}
/// `boolv(b)`: `-1` or `0`.
pub fn boolv(b: bool) -> &'static str {
    if b { "-1" } else { "0" }
}
/// `listName(s)`: commas as spaces, trimmed.
pub fn list_name(v: Option<&Value>) -> String {
    js::trim(&js::string_or_empty(v).replace(',', " ")).to_string()
}

/// `signedTurns(line)`: the signed turn at each support in degrees, counter-clockwise positive (0 at the ends).
pub fn signed_turns(line: &Value) -> Vec<f64> {
    let p: Vec<(f64, f64)> = js::arr(line.get("supports")).iter().map(|s| (js::numf(s.get("x")), js::numf(s.get("y")))).collect();
    let n = p.len();
    (0..n)
        .map(|i| {
            if i == 0 || i == n - 1 {
                return 0.0;
            }
            let mut d = (p[i + 1].1 - p[i].1).atan2(p[i + 1].0 - p[i].0) - (p[i].1 - p[i - 1].1).atan2(p[i].0 - p[i - 1].0);
            let mut g = 0;
            while d > std::f64::consts::PI && g < 100 {
                d -= 2.0 * std::f64::consts::PI;
                g += 1;
            }
            while d < -std::f64::consts::PI && g < 200 {
                d += 2.0 * std::f64::consts::PI;
                g += 1;
            }
            d * 180.0 / std::f64::consts::PI
        })
        .collect()
}

fn idx(v: Option<&Value>, i: usize) -> Option<&Value> {
    v.and_then(|a| a.as_array()).and_then(|a| a.get(i))
}
/// `a ?? b` over optional JSON values (null counts as missing).
fn nn<'a>(a: Option<&'a Value>, b: Option<&'a Value>) -> Option<&'a Value> {
    match a {
        Some(Value::Null) | None => b,
        x => x,
    }
}
fn present(a: Option<&Value>) -> Option<&Value> {
    match a {
        Some(Value::Null) | None => None,
        x => x,
    }
}
/// `a || b`.
fn or<'a>(a: Option<&'a Value>, b: Option<&'a Value>) -> Option<&'a Value> {
    if truthy(a) { a } else { b }
}
fn text_of(v: Option<&Value>) -> Option<String> {
    present(v).map(js::to_js_string)
}
fn only_num(v: Option<&Value>) -> f64 {
    fin(v).unwrap_or(f64::NAN)
}

struct Out {
    lines: Vec<String>,
    depth: usize,
}
impl Out {
    fn pad(&self) -> String {
        "  ".repeat(self.depth)
    }
    fn el(&mut self, name: &str, v: Option<String>, empty: bool) {
        let Some(v) = v else { return };
        if v.is_empty() && !empty {
            return;
        }
        let l = format!("{}<{name}>{}</{name}>", self.pad(), esc(&v));
        self.lines.push(l);
    }
    fn open(&mut self, name: &str) {
        let l = format!("{}<{name}>", self.pad());
        self.lines.push(l);
        self.depth += 1;
    }
    fn close(&mut self, name: &str) {
        self.depth = self.depth.saturating_sub(1);
        let l = format!("{}</{name}>", self.pad());
        self.lines.push(l);
    }
}

/// `writeDon(study)`: the study as XML text. `study` = `{ state, line, analysis, units, meta }`; `lib` maps a library
/// key to its item.
pub fn write_don(study: &Value, lib: &HashMap<String, Value>) -> String {
    let state = study.get("state");
    let line = study.get("line");
    let a = study.get("analysis");
    let um = unit_m(js::as_str(study.get("units")).unwrap_or(""));
    let meta = study.get("meta");
    let mg = |k: &str| meta.and_then(|m| m.get(k));
    let get = |k: Option<&Value>| -> Option<&Value> {
        let key = k.filter(|x| truthy(Some(x)))?;
        let s = js::to_js_string(key);
        lib.get(&s)
    };
    let rules = state.and_then(|s| s.get("rules"));
    let cases: &[Value] = js::arr(rules.and_then(|r| r.get("cases")));
    let rname = rules.and_then(|r| r.get("name"));
    let mut o = Out { lines: vec![], depth: 0 };
    o.lines.push("<?xml version=\"1.0\" encoding=\"ISO-8859-1\"?>".into());
    o.open("Etude");
    o.el("Version", Some(js::string_or_empty(mg("version"))), true);
    let desc = nn(mg("description"), line.and_then(|l| l.get("name")));
    o.el("Description", Some(js::string_or_empty(desc)), true);
    o.el("NumeroAffaire", Some(js::string_or_empty(mg("project"))), true);
    let step = match mg("step").and_then(Value::as_f64) {
        Some(s) if js::is_integer(s) => s,
        _ => 1.0,
    };
    o.el("EtapeCalcul", Some(js::num_to_string(step)), false);
    let groups: Vec<String> = cases.iter().map(|c| list_name(or(c.get("name"), c.get("id")))).collect();
    o.el("GroupeHypo", Some(groups.join(",")), true);
    o.el("UniteAngleGrade", Some("0".into()), false);
    o.el("SensAngleTrigo", Some("-1".into()), false);
    let temps: Vec<Option<&Value>> = js::arr(a.and_then(|x| x.get("sections")))
        .iter()
        .find(|s| !js::arr(s.get("stringing")).is_empty())
        .map(|s| js::arr(s.get("stringing")).iter().map(|r| r.get("temp")).collect())
        .unwrap_or_default();
    for t in temps {
        o.el("TemperatureReglage", fx(only_num(t), 1), false);
    }
    for c in cases {
        o.el("Hypothese", text_of(or(c.get("name"), c.get("id"))), false);
    }
    let p_list = js::arr(line.and_then(|l| l.get("supports")));
    let turns = signed_turns(line.unwrap_or(&Value::Null));
    let spans = a.and_then(|x| x.get("spans"));
    let sec_of = |i: usize| -> Option<f64> {
        let sp = nn(idx(spans, i), if i > 0 { idx(spans, i - 1) } else { None })?;
        let s = js::numf(sp.get("section"));
        if truthy(Some(sp)) && s >= 0.0 { Some(s + 1.0) } else { None }
    };
    let case_name = |id: Option<&Value>| -> Option<String> {
        let found = cases.iter().find(|c| c.get("id") == id && id.is_some());
        let nm = found.and_then(|c| c.get("name"));
        text_of(or(nm, id))
    };
    let empty_obj = Value::Object(Map::new());
    for (i, p) in p_list.iter().enumerate() {
        let r = {
            let x = idx(a.and_then(|x| x.get("supports")), i);
            if truthy(x) { x.unwrap_or(&empty_obj) } else { &empty_obj }
        };
        let item = get(p.get("support"));
        let role = nn(idx(a.and_then(|x| x.get("roles")), i), p.get("role"));
        let mut eq: Vec<&Value> = Vec::new();
        for k in js::arr(line.and_then(|l| l.get("equip"))).iter().chain(js::arr(p.get("equip")).iter()) {
            if let Some(e) = get(Some(k)) {
                eq.push(e);
            }
        }
        let arm = eq.iter().find(|e| e.get("type").and_then(Value::as_str) == Some("crossarm"));
        o.open("Support");
        let nm = or(p.get("name"), None);
        let name_txt = if truthy(nm) { js::string_or_empty(nm) } else { (i + 1).to_string() };
        o.el("Nom", Some(name_txt.clone()), false);
        let full: Vec<String> =
            [Some(name_txt.clone()), item.and_then(|it| it.get("name")).filter(|x| truthy(Some(x))).map(js::to_js_string)]
                .into_iter()
                .flatten()
                .filter(|s| !s.is_empty())
                .collect();
        o.el("NomComplet", Some(full.join(" ")), false);
        o.el("X", fx(number(p.get("x")) * um, 3), false);
        o.el("Y", fx(number(p.get("y")) * um, 3), false);
        let g = nn(r.get("groundZ"), p.get("ground"));
        if let Some(gv) = fin(g) {
            o.el("Altitude", fx(gv * um, 3), false);
        }
        let ph = present(p.get("h"));
        let total = if ph.is_some() {
            let emb = match item.and_then(|it| it.get("embed_m")) {
                None | Some(Value::Null) => 0.0,
                Some(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
                Some(_) => f64::NAN,
            };
            number(ph) * um + emb
        } else {
            only_num(item.and_then(|it| it.get("height_m")))
        };
        o.el("Hauteur", fx(total, 3), false);
        let above = match present(r.get("aboveGround_m")) {
            Some(v) => only_num(Some(v)),
            None => {
                if ph.is_some() {
                    number(ph) * um
                } else {
                    f64::NAN
                }
            }
        };
        o.el("HSol", fx(above, 3), false);
        o.el("AngleDeriv", fx(turns.get(i).copied().unwrap_or(f64::NAN), 4), false);
        o.el("Fonction", Some(if role.and_then(Value::as_str) == Some("deadend") { "DA" } else { "AS" }.into()), false);
        o.el("Existant", Some(boolv(truthy(p.get("existing"))).into()), false);
        if let Some(arm) = arm {
            o.el("Armement", text_of(arm.get("name")), false);
        }
        if i + 1 < p_list.len() {
            let l = match present(idx(spans, i).and_then(|s| s.get("L_m"))) {
                Some(v) => only_num(Some(v)),
                None => {
                    hypot(js::numf(p_list[i + 1].get("x")) - js::numf(p.get("x")), js::numf(p_list[i + 1].get("y")) - js::numf(p.get("y")))
                        * um
                }
            };
            o.el("Portee", fx(l, 3), false);
        }
        if let Some(nc) = sec_of(i) {
            o.el("NumCanton", Some(js::num_to_string(nc)), false);
        }
        if let Some(mat) = item.and_then(|it| it.get("material")).and_then(Value::as_str) {
            if let Some(n) = nature(mat) {
                o.el("Nature", Some(n.into()), false);
            }
        }
        if let Some(c) = item.and_then(|it| it.get("class")).and_then(Value::as_str) {
            o.el("Classe", Some(c.into()), false);
        }
        let chosen = if r.get("sizeOk") == Some(&Value::Bool(false)) { get(r.get("suggest")) } else { item };
        if let Some(ch) = chosen {
            o.el("SupportChoisi", text_of(ch.get("name")), false);
            o.el("FNomSupChoisi", dan(only_num(ch.get("nominal_N"))), false);
        }
        for c in cases {
            let ld = c.get("id").and_then(|id| id.as_str()).and_then(|id| r.get("loads").and_then(|l| l.get(id)));
            let Some(ld) = ld.filter(|x| truthy(Some(x))) else { continue };
            o.open("ResultatHypo");
            o.el("NomHypo", case_name(c.get("id")), false);
            o.el("VR", dan(only_num(ld.get("V"))), false);
            o.el("HR", dan(only_num(ld.get("T"))), false);
            o.el("LR", dan(only_num(ld.get("L"))), false);
            o.close("ResultatHypo");
        }
        if let Some(f) = r.get("foundation").filter(|x| truthy(Some(x))) {
            o.el("DimFouilleChoisi_a", fx(only_num(f.get("dia_m")), 3), false);
            o.el("DimFouilleChoisi_b", fx(only_num(f.get("dia_m")), 3), false);
            o.el("DimFouilleChoisi_h", fx(only_num(f.get("depth_m")), 3), false);
        }
        o.close("Support");
    }
    let cond = get(line.and_then(|l| l.get("conductor")));
    for (si, s) in js::arr(a.and_then(|x| x.get("sections"))).iter().enumerate() {
        let solve = s.get("solve");
        let sv = solve.filter(|v| v.get("ok") == Some(&Value::Bool(true)));
        o.open("Canton");
        o.el("Nom", Some(format!("Canton no {}", si + 1)), false);
        let phases = js::number_or0(line.and_then(|l| l.get("phases")));
        let circuits = js::number_or0(line.and_then(|l| l.get("circuits")));
        let fils = js::max(1.0, (if phases == 0.0 { 1.0 } else { phases }) * (if circuits == 0.0 { 1.0 } else { circuits }));
        o.el("NbFils", Some(js::num_to_string(fils)), false);
        o.el("TensionElec", fx(js::number_or0(line.and_then(|l| l.get("voltage_kV"))) * 1000.0, 3), false);
        let cn = or(cond.and_then(|c| c.get("name")), line.and_then(|l| l.get("conductor")));
        o.el("Conducteur", Some(if truthy(cn) { js::string_or_empty(cn) } else { String::new() }), true);
        o.el("Zone", Some(if truthy(rname) { js::string_or_empty(rname) } else { String::new() }), true);
        if let Some(sv) = sv {
            let rf = sv.get("ref");
            let rg = |k: &str| only_num(rf.and_then(|r| r.get(k)));
            o.el("TempInitiale", fx(rg("temp"), 1), false);
            o.el("TensionIni", dan(rg("H")), false);
            o.el("Parametre", fx(rg("H") / rg("w"), 3), false);
        }
        let (from, to) = (js::numf(s.get("from")), js::numf(s.get("to")));
        o.el("NbSupports", Some(js::num_to_string(to - from + 1.0)), false);
        o.el("IdPremierSupport", Some(js::num_to_string(from + 1.0)), false);
        o.el("IdDernierSupport", Some(js::num_to_string(to + 1.0)), false);
        o.el("Porteq", fx(only_num(s.get("Lr")), 3), false);
        o.open("Portees");
        for sp in js::arr(s.get("spans")) {
            o.el("Portee", fx(only_num(sp.get("L")), 3), false);
        }
        o.close("Portees");
        if let Some(sv) = sv {
            for c in cases {
                let rc = c.get("id").and_then(Value::as_str).and_then(|id| sv.get("cases").and_then(|cs| cs.get(id)));
                let Some(rc) = rc else { continue };
                o.open("Hypothese");
                o.el("NomHypo", case_name(c.get("id")), false);
                o.el("TenMax", dan(only_num(rc.get("Tmax"))), false);
                o.close("Hypothese");
            }
        }
        for row in js::arr(s.get("stringing")) {
            let sp = js::arr(row.get("spans"));
            o.open("TabPose");
            o.el("LongCable", fx(only_num(row.get("length")), 3), false);
            o.el("TenHor", dan(only_num(row.get("H"))), false);
            o.el("TenGauche", dan(only_num(sp.first().and_then(|x| x.get("Tleft")))), false);
            o.el("TenDroite", dan(only_num(sp.last().and_then(|x| x.get("Tright")))), false);
            o.open("Fleches");
            for x in sp {
                o.el("Fleche", fx(only_num(x.get("sag")), 3), false);
            }
            for x in sp {
                o.el("LongueurChainette", fx(only_num(x.get("length")), 3), false);
            }
            o.close("Fleches");
            o.close("TabPose");
        }
        o.close("Canton");
    }
    o.close("Etude");
    o.lines.join(NL) + NL
}

/// `donBytes(xml)`: ISO-8859-1 bytes; a character above U+00FF becomes `?`.
pub fn don_bytes(xml: &str) -> Vec<u8> {
    xml.chars().map(|c| u8::try_from(c as u32).unwrap_or(b'?')).collect()
}

// ---------------------------------------------------------------------------------------- a tolerant XML reader

#[derive(Clone, Debug, Default)]
struct Node {
    name: String,
    l: String,
    attrs: Vec<(String, String)>,
    kids: Vec<usize>,
    text: Vec<u16>,
}
struct Doc {
    nodes: Vec<Node>,
}
impl Doc {
    fn attr<'a>(&'a self, n: usize, k: &str) -> Option<&'a str> {
        self.nodes[n].attrs.iter().find(|(a, _)| a == k).map(|(_, v)| v.as_str())
    }
}

fn find16(h: &[u16], needle: &str, from: usize) -> Option<usize> {
    let nd: Vec<u16> = needle.encode_utf16().collect();
    if from > h.len() || nd.is_empty() {
        return None;
    }
    h[from..].windows(nd.len()).position(|w| w == nd.as_slice()).map(|p| p + from)
}
fn starts16(h: &[u16], at: usize, needle: &str) -> bool {
    let nd: Vec<u16> = needle.encode_utf16().collect();
    h.get(at..at + nd.len()).is_some_and(|w| w == nd.as_slice())
}
fn s16(h: &[u16]) -> String {
    String::from_utf16_lossy(h)
}
fn is_name0(c: u16) -> bool {
    (u16::from(b'A')..=u16::from(b'Z')).contains(&c) || (u16::from(b'a')..=u16::from(b'z')).contains(&c) || c == u16::from(b'_')
}
fn is_ws16(c: u16) -> bool {
    char::from_u32(u32::from(c)).is_some_and(js::is_ws)
}

/// `decode(s, notes)`: numeric references and the five XML entities; others are dropped (and noted).
fn decode(s: &[u16], flags: &mut Vec<&'static str>) -> Vec<u16> {
    if !s.contains(&u16::from(b'&')) {
        return s.to_vec();
    }
    let amp = u16::from(b'&');
    let semi = u16::from(b';');
    let mut out: Vec<u16> = Vec::with_capacity(s.len());
    let mut i = 0;
    while i < s.len() {
        if s[i] != amp {
            out.push(s[i]);
            i += 1;
            continue;
        }
        // try the three entity forms at i + 1
        let rest = &s[i + 1..];
        let mut matched: Option<(usize, String)> = None;
        if rest.first() == Some(&u16::from(b'#')) {
            let hex = matches!(rest.get(1), Some(&c) if c == u16::from(b'x') || c == u16::from(b'X'));
            let (start, maxd) = if hex { (2usize, 6usize) } else { (1, 7) };
            let mut k = start;
            while k < rest.len()
                && k - start < maxd
                && char::from_u32(u32::from(rest[k])).is_some_and(|c| if hex { c.is_ascii_hexdigit() } else { c.is_ascii_digit() })
            {
                k += 1;
            }
            if k > start && rest.get(k) == Some(&semi) {
                matched = Some((k + 1, s16(&rest[..k])));
            }
        } else if rest.first().is_some_and(|c| is_name0(*c)) {
            let mut k = 1;
            while k < rest.len()
                && k < 32
                && char::from_u32(u32::from(rest[k])).is_some_and(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'))
            {
                k += 1;
            }
            if rest.get(k) == Some(&semi) {
                matched = Some((k + 1, s16(&rest[..k])));
            }
        }
        match matched {
            None => {
                out.push(amp);
                i += 1;
            }
            Some((len, e)) => {
                if let Some(num) = e.strip_prefix('#') {
                    let c = if let Some(h) = num.strip_prefix(['x', 'X']) {
                        i64::from_str_radix(h, 16).unwrap_or(0)
                    } else {
                        num.parse::<i64>().unwrap_or(0)
                    };
                    if c > 0 && c <= 0x10ffff && !(0xd800..=0xdfff).contains(&c) {
                        if let Some(ch) = u32::try_from(c).ok().and_then(char::from_u32) {
                            let mut b = [0u16; 2];
                            out.extend_from_slice(ch.encode_utf16(&mut b));
                        }
                    }
                } else {
                    match e.as_str() {
                        "amp" => out.push(u16::from(b'&')),
                        "lt" => out.push(u16::from(b'<')),
                        "gt" => out.push(u16::from(b'>')),
                        "quot" => out.push(u16::from(b'"')),
                        "apos" => out.push(u16::from(b'\'')),
                        _ => {
                            if !flags.contains(&"entity") {
                                flags.push("entity");
                            }
                        }
                    }
                }
                i += 1 + len;
            }
        }
    }
    out
}

fn flag(flags: &mut Vec<&'static str>, f: &'static str) {
    if !flags.contains(&f) {
        flags.push(f);
    }
}

fn parse_xml(text: &[u16], flags: &mut Vec<&'static str>) -> Doc {
    let n = text.len();
    let mut doc = Doc { nodes: vec![Node { name: "#doc".into(), l: "#doc".into(), ..Node::default() }] };
    let mut stack: Vec<usize> = vec![0];
    let (mut i, mut count, mut skip) = (0usize, 0usize, 0usize);
    let lt_c = u16::from(b'<');
    fn add_text(doc: &mut Doc, stack: &[usize], skip: usize, s: &[u16]) {
        if skip > 0 {
            return;
        }
        let Some(&top) = stack.last() else { return };
        let t = &mut doc.nodes[top].text;
        if t.len() < LIM_TEXT {
            let room = LIM_TEXT - t.len();
            t.extend_from_slice(&s[..s.len().min(room)]);
        }
    }
    while i < n {
        let lt = text[i..].iter().position(|c| *c == lt_c).map(|p| p + i);
        let Some(lt) = lt else {
            let d = decode(&text[i..n.min(i + LIM_TEXT)], flags);
            add_text(&mut doc, &stack, skip, &d);
            break;
        };
        if lt > i {
            let d = decode(&text[i..lt.min(i + LIM_TEXT)], flags);
            add_text(&mut doc, &stack, skip, &d);
        }
        if starts16(text, lt, "<!--") {
            i = find16(text, "-->", lt + 4).map_or(n, |e| e + 3);
            continue;
        }
        if starts16(text, lt, "<![CDATA[") {
            let e = find16(text, "]]>", lt + 9);
            add_text(&mut doc, &stack, skip, &text[lt + 9..e.unwrap_or(n).max(lt + 9).min(n)]);
            i = e.map_or(n, |e| e + 3);
            continue;
        }
        if starts16(text, lt, "<?") {
            i = find16(text, "?>", lt + 2).map_or(n, |e| e + 2);
            continue;
        }
        if starts16(text, lt, "<!") {
            flag(flags, "doctype");
            let mut g = text[lt..].iter().position(|c| *c == u16::from(b'>')).map(|p| p + lt);
            let b = text[lt..].iter().position(|c| *c == u16::from(b'[')).map(|p| p + lt);
            if let Some(b) = b {
                if g.is_none_or(|g| b < g) {
                    let c = text[b..].iter().position(|c| *c == u16::from(b']')).map(|p| p + b);
                    g = c.and_then(|c| text[c..].iter().position(|x| *x == u16::from(b'>')).map(|p| p + c));
                }
            }
            i = g.map_or(n, |g| g + 1);
            continue;
        }
        // a tag
        let mut j = lt + 1;
        let mut q: u16 = 0;
        let is_end = text.get(j) == Some(&u16::from(b'/'));
        if is_end {
            j += 1;
        }
        if !text.get(j).is_some_and(|c| is_name0(*c)) {
            add_text(&mut doc, &stack, skip, &[lt_c]);
            i = lt + 1;
            continue;
        }
        let stop = n.min(lt + LIM_TAG);
        while j < stop {
            let c = text[j];
            if c == lt_c {
                break;
            }
            if q != 0 {
                if c == q {
                    q = 0;
                }
            } else if c == u16::from(b'"') || c == u16::from(b'\'') {
                q = c;
            } else if c == u16::from(b'>') {
                break;
            }
            j += 1;
        }
        if text.get(j) != Some(&u16::from(b'>')) {
            flag(flags, "malformed");
            add_text(&mut doc, &stack, skip, &[lt_c]);
            i = lt + 1;
            continue;
        }
        let inner = &text[lt + if is_end { 2 } else { 1 }..j];
        i = j + 1;
        let nlen = inner.iter().position(|c| is_ws16(*c) || *c == u16::from(b'/') || *c == u16::from(b'>')).unwrap_or(inner.len());
        let name = s16(&inner[..nlen]);
        if is_end {
            if skip > 0 {
                skip -= 1;
                continue;
            }
            let l = js::lower(&name);
            let mut k = stack.len() - 1;
            while k > 0 && doc.nodes[stack[k]].l != l {
                k -= 1;
            }
            if k > 0 {
                if k < stack.len() - 1 {
                    flag(flags, "unclosed");
                }
                stack.truncate(k);
            } else {
                flag(flags, "stray");
            }
            continue;
        }
        let self_closing = inner.last() == Some(&u16::from(b'/'));
        if skip > 0 || stack.len() > LIM_DEPTH {
            flag(flags, "deep");
            if !self_closing {
                skip += 1;
            }
            continue;
        }
        count += 1;
        if count > LIM_ELEMENTS {
            flag(flags, "toolarge");
            break;
        }
        let mut el = Node { l: js::lower(&name), name, ..Node::default() };
        // attributes: /([^\s=/>"']+)\s*(?:=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'>/]+)))?/g from after the name
        let mut p = nlen;
        let key_ch = |c: u16| {
            !is_ws16(c)
                && c != u16::from(b'=')
                && c != u16::from(b'/')
                && c != u16::from(b'>')
                && c != u16::from(b'"')
                && c != u16::from(b'\'')
        };
        while p < inner.len() {
            if !key_ch(inner[p]) {
                p += 1;
                continue;
            }
            let ks = p;
            while p < inner.len() && key_ch(inner[p]) {
                p += 1;
            }
            let key = js::lower(&s16(&inner[ks..p]));
            while p < inner.len() && is_ws16(inner[p]) {
                p += 1;
            }
            let mut value: Option<Vec<u16>> = None;
            if inner.get(p) == Some(&u16::from(b'=')) {
                let mut r = p + 1;
                while r < inner.len() && is_ws16(inner[r]) {
                    r += 1;
                }
                match inner.get(r) {
                    Some(&qc) if qc == u16::from(b'"') || qc == u16::from(b'\'') => {
                        if let Some(e) = inner[r + 1..].iter().position(|c| *c == qc) {
                            value = Some(inner[r + 1..r + 1 + e].to_vec());
                            p = r + 1 + e + 1;
                        }
                    }
                    Some(_) => {
                        let vs = r;
                        let mut e = r;
                        while e < inner.len() && !(is_ws16(inner[e]) || matches!(inner[e], 0x22 | 0x27 | 0x3e | 0x2f)) {
                            e += 1;
                        }
                        if e > vs {
                            value = Some(inner[vs..e].to_vec());
                            p = e;
                        }
                    }
                    None => {}
                }
            }
            if let Some(v) = value {
                if !el.attrs.iter().any(|(k, _)| *k == key) {
                    let d = decode(&v, flags);
                    el.attrs.push((key, s16(&d)));
                }
            }
        }
        let id = doc.nodes.len();
        doc.nodes.push(el);
        let top = *stack.last().unwrap_or(&0);
        doc.nodes[top].kids.push(id);
        if !self_closing {
            stack.push(id);
        }
    }
    if stack.len() > 1 {
        flag(flags, "unclosed");
    }
    doc
}

// ------------------------------------------------------------------------------------------ reading the study

/// `clean(s)`: control characters as spaces, white space collapsed, trimmed, cut to 200 units.
fn clean(s: &str) -> String {
    let t = js::strip_controls(s, " ");
    let mut out = String::new();
    let mut ws = false;
    for c in t.chars() {
        if js::is_ws(c) {
            ws = true;
        } else {
            if ws && !out.is_empty() {
                out.push(' ');
            }
            ws = false;
            out.push(c);
        }
    }
    js::slice16_range(&out, 0, Some(200))
}
fn kid(d: &Doc, nd: usize, name: &str) -> Option<usize> {
    let l = js::lower(name);
    d.nodes[nd].kids.iter().copied().find(|k| d.nodes[*k].l == l)
}
fn kids_of(d: &Doc, nd: usize, name: &str) -> Vec<usize> {
    let l = js::lower(name);
    d.nodes[nd].kids.iter().copied().filter(|k| d.nodes[*k].l == l).collect()
}
/// A field: a child element's text, else an attribute; None when absent.
fn field(d: &Doc, nd: usize, name: &str) -> Option<String> {
    if let Some(k) = kid(d, nd, name) {
        return Some(clean(&s16(&d.nodes[k].text)));
    }
    d.attr(nd, &js::lower(name)).map(clean)
}
/// `numOf(s)`: a number written with a point or a decimal comma, else None.
pub fn num_of(s: &str) -> Option<f64> {
    let mut t: String = s.chars().filter(|c| !js::is_ws(*c)).collect();
    let comma = js::js_regex(r"^[+-]?\d*,\d+$", false);
    if js::test(comma.as_ref(), &t) {
        t = t.replacen(',', ".", 1);
    }
    let num = js::js_regex(r"^[+-]?(\d+\.?\d*|\.\d+)([eE][+-]?\d{1,3})?$", false);
    if !js::test(num.as_ref(), &t) {
        return None;
    }
    let v = js::str_to_number(&t);
    if v.is_finite() && v.abs() < 1e12 { Some(v) } else { None }
}
fn num_f(d: &Doc, nd: usize, name: &str) -> Option<f64> {
    field(d, nd, name).and_then(|s| num_of(&s))
}
fn int_f(d: &Doc, nd: usize, name: &str) -> Option<f64> {
    num_f(d, nd, name).map(|v| if js::is_integer(v) { v } else { js::round(v) })
}
fn bool_of(s: Option<&str>) -> Option<bool> {
    let t = js::lower(s?);
    match t.as_str() {
        "-1" | "1" | "true" | "vrai" | "yes" | "oui" => Some(true),
        "0" | "false" | "faux" | "no" | "non" => Some(false),
        _ => None,
    }
}
fn jn(v: Option<f64>) -> Value {
    v.map_or(Value::Null, js::jnum)
}

fn split_re(t: &str, re: &str) -> Vec<String> {
    let Some(r) = js::js_regex(re, false) else { return vec![t.to_string()] };
    let mut out = Vec::new();
    let mut last = 0;
    for m in r.find_iter(t).flatten() {
        out.push(t[last..m.start()].to_string());
        last = m.end();
    }
    out.push(t[last..].to_string());
    out
}
/// `listOf(nd, item, conv, alt)`: repeated elements `item`, else one value split (numbers on `;` or spaces, or `,` when
/// nothing else separates; names on `;` or `,`).
fn list_of(d: &Doc, nd: &Node, nd_id: Option<usize>, item: &str, numeric: bool, alt: Option<&str>) -> Vec<Value> {
    let kidx = |name: &str| -> Vec<usize> {
        let l = js::lower(name);
        nd.kids.iter().copied().filter(|k| d.nodes[*k].l == l).collect()
    };
    let _ = nd_id;
    let els = kidx(item);
    let sep_test = |t: &str| if numeric { t.chars().any(|c| c == ';' || js::is_ws(c)) } else { t.contains(';') };
    let raw: Vec<String> = if els.len() > 1 || (els.len() == 1 && !sep_test(&clean(&s16(&d.nodes[els[0]].text)))) {
        els.iter().map(|e| clean(&s16(&d.nodes[*e].text))).collect()
    } else {
        let s: String = if let Some(e) = els.first() {
            s16(&d.nodes[*e].text)
        } else if let Some(a) = nd.attrs.iter().find(|(k, _)| *k == js::lower(item)).map(|(_, v)| v.clone()) {
            a
        } else if let Some(a) = alt.and_then(|al| nd.attrs.iter().find(|(k, _)| *k == js::lower(al)).map(|(_, v)| v.clone())) {
            a
        } else if !nd.kids.is_empty() {
            String::new()
        } else {
            s16(&nd.text)
        };
        let t = clean(&s);
        if t.is_empty() {
            vec![]
        } else if sep_test(&t) {
            if numeric { split_re(&t, r"[;\s]+") } else { split_re(&t, r"\s*;\s*") }
        } else {
            split_re(&t, r"\s*,\s*")
        }
    };
    raw.into_iter()
        .take(LIM_LIST)
        .filter_map(|x| {
            if numeric {
                num_of(&x).map(js::jnum)
            } else if x.is_empty() {
                None
            } else {
                Some(Value::String(x))
            }
        })
        .collect()
}

fn read_support(d: &Doc, nd: usize, grades: bool) -> Value {
    let ang = num_f(d, nd, "AngleDeriv");
    let fon = js::upper(&field(d, nd, "Fonction").unwrap_or_default());
    let f = |k: &str| num_f(d, nd, k);
    let (fa, fb, fh) = (f("DimFouilleChoisi_a"), f("DimFouilleChoisi_b"), f("DimFouilleChoisi_h"));
    let foundation = if fa.is_some() || fh.is_some() {
        crate::jo! { "a_m" => jn(fa), "b_m" => jn(fb.or(fa)), "h_m" => jn(fh) }
    } else {
        Value::Null
    };
    let results: Vec<Value> = kids_of(d, nd, "ResultatHypo")
        .into_iter()
        .take(100)
        .map(|r| crate::jo! { "caseName" => field(d, r, "NomHypo").unwrap_or_default(), "V_daN" => jn(num_f(d, r, "VR")), "H_daN" => jn(num_f(d, r, "HR")), "L_daN" => jn(num_f(d, r, "LR")) })
        .collect();
    let s = |k: &str| field(d, nd, k).unwrap_or_default();
    crate::jo! {
        "name" => s("Nom"), "fullName" => s("NomComplet"),
        "x_m" => jn(f("X")), "y_m" => jn(f("Y")), "ground_m" => jn(f("Altitude")), "height_m" => jn(f("Hauteur")), "above_m" => jn(f("HSol")),
        "angle_deg" => jn(ang.map(|a| if grades { a * 0.9 } else { a })),
        "fonction" => fon, "role" => (if fon == "DA" { "deadend" } else { "suspension" }), "existing" => bool_of(field(d, nd, "Existant").as_deref()) == Some(true),
        "crossarm" => s("Armement"), "span_m" => jn(f("Portee")), "canton" => jn(int_f(d, nd, "NumCanton")),
        "classe" => s("Classe"), "nature" => s("Nature"),
        "chosen" => s("SupportChoisi"), "chosenNominal_daN" => jn(f("FNomSupChoisi")),
        "foundation" => foundation, "results" => Value::Array(results),
    }
}

fn read_canton(d: &Doc, nd: usize) -> Value {
    let pose: Vec<Value> = kids_of(d, nd, "TabPose")
        .into_iter()
        .take(200)
        .map(|t| {
            let fl = kid(d, t, "Fleches").unwrap_or(t);
            let node = d.nodes[fl].clone();
            crate::jo! { "temp" => jn(num_f(d, t, "Temperature")), "length_m" => jn(num_f(d, t, "LongCable")), "H_daN" => jn(num_f(d, t, "TenHor")),
                "left_daN" => jn(num_f(d, t, "TenGauche")), "right_daN" => jn(num_f(d, t, "TenDroite")),
                "sags_m" => Value::Array(list_of(d, &node, Some(fl), "Fleche", true, None)), "lengths_m" => Value::Array(list_of(d, &node, Some(fl), "LongueurChainette", true, None)) }
        })
        .collect();
    let spans = match kid(d, nd, "Portees") {
        Some(p) => list_of(d, &d.nodes[p].clone(), Some(p), "Portee", true, None),
        None => {
            let fake = Node { attrs: d.nodes[nd].attrs.clone(), ..Node::default() };
            list_of(d, &fake, None, "Portees", true, Some("Portee"))
        }
    };
    let cases: Vec<Value> = kids_of(d, nd, "Hypothese")
        .into_iter()
        .take(100)
        .map(|h| crate::jo! { "name" => field(d, h, "NomHypo").filter(|s| !s.is_empty()).unwrap_or_else(|| clean(&s16(&d.nodes[h].text))), "tenMax_daN" => jn(num_f(d, h, "TenMax")) })
        .collect();
    let s = |k: &str| field(d, nd, k).unwrap_or_default();
    crate::jo! {
        "name" => s("Nom"), "wires" => jn(int_f(d, nd, "NbFils")), "voltage_V" => jn(num_f(d, nd, "TensionElec")), "conductor" => s("Conducteur"),
        "zone" => s("Zone"), "temp" => jn(num_f(d, nd, "TempInitiale")), "tension_daN" => jn(num_f(d, nd, "TensionIni")), "parameter_m" => jn(num_f(d, nd, "Parametre")),
        "supportCount" => jn(int_f(d, nd, "NbSupports")), "first" => jn(int_f(d, nd, "IdPremierSupport")), "last" => jn(int_f(d, nd, "IdDernierSupport")), "rulingSpan_m" => jn(num_f(d, nd, "Porteq")),
        "spans_m" => Value::Array(spans), "cases" => Value::Array(cases), "stringing" => Value::Array(pose),
    }
}

/// `readDon(text)`: untrusted text -> `{ ok, meta, supports, cantons, notes }`; never fails.
pub fn read_don(text: &str) -> Value {
    let mut notes: Vec<Value> = Vec::new();
    let all: Vec<u16> = text.encode_utf16().collect();
    if all.len() > LIM_BYTES {
        notes.push(crate::jo! { "why" => "toolarge", "max" => LIM_BYTES });
        return crate::jo! { "ok" => false, "meta" => Value::Null, "supports" => Value::Array(vec![]), "cantons" => Value::Array(vec![]), "notes" => Value::Array(notes) };
    }
    let mut flags: Vec<&'static str> = Vec::new();
    let body: &[u16] = if all.first() == Some(&0xfeff) { &all[1..] } else { &all };
    let d = parse_xml(body, &mut flags);
    for k in &flags {
        notes.push(crate::jo! { "why" => *k });
    }
    // the first <Etude> breadth-first, at most four levels down
    let mut root: Option<usize> = None;
    let mut q: Vec<usize> = vec![0];
    let mut lv = 0;
    while lv < 4 && !q.is_empty() && root.is_none() {
        let all_kids: Vec<usize> = q.iter().flat_map(|x| d.nodes[*x].kids.iter().copied()).collect();
        root = all_kids.iter().copied().find(|k| d.nodes[*k].l == "etude");
        q = all_kids.into_iter().take(10000).collect();
        lv += 1;
    }
    let Some(root) = root else {
        notes.push(crate::jo! { "why" => "noroot" });
        return crate::jo! { "ok" => false, "meta" => Value::Null, "supports" => Value::Array(vec![]), "cantons" => Value::Array(vec![]), "notes" => Value::Array(notes) };
    };
    let grades = bool_of(field(&d, root, "UniteAngleGrade").as_deref()) == Some(true);
    let cases = kids_of(&d, root, "Hypothese");
    let rn = d.nodes[root].clone();
    let groups: Vec<Value> = split_re(&field(&d, root, "GroupeHypo").unwrap_or_default(), ",")
        .into_iter()
        .map(|s| js::trim(&s).to_string())
        .filter(|s| !s.is_empty())
        .take(100)
        .map(Value::String)
        .collect();
    let case_names: Vec<Value> = if !cases.is_empty() {
        cases.iter().take(100).map(|h| clean(&s16(&d.nodes[*h].text))).filter(|s| !s.is_empty()).map(Value::String).collect()
    } else {
        list_of(&d, &rn, Some(root), "Hypothese", false, None)
    };
    let meta = crate::jo! {
        "version" => field(&d, root, "Version").unwrap_or_default(), "description" => field(&d, root, "Description").unwrap_or_default(), "project" => field(&d, root, "NumeroAffaire").unwrap_or_default(),
        "step" => jn(int_f(&d, root, "EtapeCalcul")), "groups" => Value::Array(groups), "temps" => Value::Array(list_of(&d, &rn, Some(root), "TemperatureReglage", true, None)),
        "cases" => Value::Array(case_names), "grades" => grades, "ccw" => bool_of(field(&d, root, "SensAngleTrigo").as_deref()) != Some(false),
    };
    let s = kids_of(&d, root, "Support");
    let c = kids_of(&d, root, "Canton");
    if s.len() > LIM_SUPPORTS {
        notes.push(crate::jo! { "why" => "supports", "max" => LIM_SUPPORTS, "have" => s.len() });
    }
    if c.len() > LIM_CANTONS {
        notes.push(crate::jo! { "why" => "cantons", "max" => LIM_CANTONS, "have" => c.len() });
    }
    let supports: Vec<Value> = s.into_iter().take(LIM_SUPPORTS).map(|nd| read_support(&d, nd, grades)).collect();
    let cantons: Vec<Value> = c.into_iter().take(LIM_CANTONS).map(|nd| read_canton(&d, nd)).collect();
    crate::jo! { "ok" => true, "meta" => meta, "supports" => Value::Array(supports), "cantons" => Value::Array(cantons), "notes" => Value::Array(notes) }
}

// ---------------------------------------------------------------------------------------------- into the project

/// `donToState(read, units)`: `{ line, conductor, hints, notes }`; `line` is model.js's overhead line.
pub fn don_to_state(read: &Value, units: &str) -> Value {
    let um = unit_m(units);
    let mut notes: Vec<Value> = Vec::new();
    let sups = js::arr(read.get("supports"));
    let c0 = js::arr(read.get("cantons")).first();
    let ok_xy = |v: Option<&Value>| fin(v).is_some_and(|x| x.abs() < 1e9);
    let mut hints: Vec<Value> = Vec::new();
    let mut supports: Vec<Value> = Vec::new();
    for (i, s) in sups.iter().enumerate() {
        if !ok_xy(s.get("x_m")) || !ok_xy(s.get("y_m")) {
            notes.push(crate::jo! { "why" => "nocoords", "support" => i + 1, "name" => s.get("name").cloned() });
            continue;
        }
        let hm = match (fin(s.get("above_m")), fin(s.get("height_m"))) {
            (Some(a), _) if a > 0.0 => Some(a),
            (_, Some(h)) if h > 0.0 => Some(h),
            _ => None,
        };
        let nm = if truthy(s.get("name")) { s.get("name") } else { s.get("fullName") };
        let ground = fin(s.get("ground_m")).filter(|g| g.abs() < 1e6).map(|g| g / um);
        supports.push(crate::jo! {
            "id" => Value::Null, "x" => js::numf(s.get("x_m")) / um, "y" => js::numf(s.get("y_m")) / um,
            "name" => js::slice16_range(&clean(&js::string_or_empty(nm)), 0, Some(40)), "support" => Value::Null, "equip" => Value::Array(vec![]),
            "role" => (if s.get("role").and_then(Value::as_str) == Some("deadend") { "deadend" } else { "auto" }), "ground" => ground,
            "h" => hm.filter(|h| *h <= 1000.0).map(|h| h / um), "existing" => s.get("existing") == Some(&Value::Bool(true)),
        });
        let nat = js::upper(&js::string_or_empty(s.get("nature")));
        hints.push(crate::jo! { "crossarm" => js::string_or_empty(s.get("crossarm")), "chosen" => js::string_or_empty(s.get("chosen")), "nature" => nature_back(&nat) });
    }
    if supports.len() < 2 {
        notes.push(crate::jo! { "why" => "few", "have" => supports.len() });
    }
    let wires = fin(c0.and_then(|c| c.get("wires")));
    let volt = fin(c0.and_then(|c| c.get("voltage_V")));
    let desc = read.get("meta").and_then(|m| m.get("description"));
    let desc_txt = if truthy(desc) { js::string_or_empty(desc) } else { String::new() };
    let line = crate::jo! {
        "id" => Value::Null, "name" => js::slice16_range(&clean(&desc_txt), 0, Some(120)), "conductor" => Value::Null,
        "phases" => wires.filter(|w| *w >= 1.0 && *w <= 12.0).unwrap_or(3.0), "circuits" => 1,
        "voltage_kV" => volt.filter(|v| *v >= 0.0 && *v <= 1.2e6).map_or(0.4, |v| v / 1000.0),
        "equip" => Value::Array(vec![]), "clearance" => "ground", "supports" => Value::Array(supports),
    };
    if c0.is_none() {
        notes.push(crate::jo! { "why" => "nocanton" });
    }
    crate::jo! { "line" => line, "conductor" => js::string_or_empty(c0.and_then(|c| c.get("conductor"))), "hints" => Value::Array(hints), "notes" => Value::Array(notes) }
}

/// `readDon(x)` for a value that may not be text: anything but a string is refused with the note `input`.
pub fn read_don_value(v: &Value) -> Value {
    match v.as_str() {
        Some(s) => read_don(s),
        None => {
            crate::jo! { "ok" => false, "meta" => Value::Null, "supports" => Value::Array(vec![]), "cantons" => Value::Array(vec![]), "notes" => Value::Array(vec![crate::jo! { "why" => "input" }]) }
        }
    }
}
