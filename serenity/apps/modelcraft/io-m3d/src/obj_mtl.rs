//! io/obj.js (0.16), the parts that read a material library and decide whether anything is painted: `readMtl`, `mapOption`
//! and `anyPainted`. 64-bit.
//!
//! Where it differs: a material called `__proto__` is an ordinary name here (the JavaScript sets the object's prototype);
//! materials come back in the order of their first `newmtl`.

use crate::i18n::t;
use crate::meshimp::face_normal_of;
use crate::num::parse_float;
use cc_m3d::Model;
use cc_m3d::js;
use cc_m3d::mesh_ws::FL_DEAD;
use cc_m3d::vec::IDENT;

/// `mapOption(rest)`: "map_Kd -s 2 2 -o 0.5 0 bricks.png" → file, scale, offset.
#[derive(Clone, Debug, PartialEq)]
pub struct MapOpt {
    pub file: String,
    pub scale: [f64; 2],
    pub offset: [f64; 2],
}

/// A material of an .mtl file.
#[derive(Clone, Debug, PartialEq)]
pub struct Mtl {
    pub name: String,
    pub kd: Option<[f64; 3]>,
    pub d: f64,
    pub ks: Option<[f64; 3]>,
    pub ns: Option<f64>,
    pub ke: Option<[f64; 3]>,
    pub map: Option<MapOpt>,
}

/// `s.split(/\s+/)`: the words between runs of white space (an empty first or last word when the text starts or ends with
/// white space; an empty text is one empty word).
fn split_ws(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut in_ws = false;
    for (i, c) in s.char_indices() {
        let w = js::is_ws(c);
        if w && !in_ws {
            out.push(&s[start..i]);
            in_ws = true;
        } else if !w && in_ws {
            start = i;
            in_ws = false;
        }
    }
    if in_ws {
        out.push("")
    } else {
        out.push(&s[start..])
    }
    out
}

fn takes(k: &str) -> Option<usize> {
    match k {
        "-blendu" | "-blendv" | "-cc" | "-clamp" | "-texres" | "-bm" | "-boost" | "-imfchan" | "-type" => Some(1),
        "-mm" => Some(2),
        "-o" | "-s" | "-t" => Some(3),
        _ => None,
    }
}

/// `/^[-+]?(\d|\.\d)/`.
fn looks_numeric(s: &str) -> bool {
    let r = s.strip_prefix(['-', '+']).unwrap_or(s);
    let mut c = r.chars();
    match c.next() {
        Some(d) if d.is_ascii_digit() => true,
        Some('.') => c.next().is_some_and(|d| d.is_ascii_digit()),
        _ => false,
    }
}

/// `mapOption(rest)`.
pub fn map_option(rest: &str) -> MapOpt {
    let tok = split_ws(rest);
    let mut out = MapOpt { file: String::new(), scale: [1.0, 1.0], offset: [0.0, 0.0] };
    let mut i = 0;
    while i < tok.len() && tok[i].starts_with('-') {
        let k = tok[i].to_lowercase();
        let Some(mut n) = takes(&k) else { break };
        let mut vals: Vec<f64> = Vec::new();
        i += 1;
        while n > 0 && i < tok.len() && looks_numeric(tok[i]) {
            vals.push(parse_float(tok[i]));
            i += 1;
            n -= 1;
        }
        if k == "-s" && vals.len() >= 2 {
            out.scale = [vals[0], vals[1]];
        }
        if k == "-o" && vals.len() >= 2 {
            out.offset = [vals[0], vals[1]];
        }
    }
    out.file = tok[i.min(tok.len())..].join(" ");
    out
}

/// `readMtl(text, notes)`: the materials in file order; `notes` counts the map lines that are not the colour map, by the
/// words of `obj.note.maps`.
pub fn read_mtl(text: &str, notes: &mut Vec<(String, f64)>) -> Vec<Mtl> {
    let mut mats: Vec<Mtl> = Vec::new();
    let mut cur: Option<usize> = None;
    let num = |x: Option<&&str>, d: Option<f64>| -> Option<f64> {
        let v = x.map_or(f64::NAN, |s| parse_float(s));
        if v.is_finite() { Some(v) } else { d }
    };
    let clamp = |x: f64| js::min(1.0, js::max(0.0, x));
    let norm = text.replace("\r\n", "\n").replace('\r', "\n");
    for raw in norm.split('\n') {
        let line = js::trim(raw);
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let sp = line.char_indices().find(|(_, c)| js::is_ws(*c)).map(|(i, _)| i);
        let key = sp.map_or(line, |i| &line[..i]).to_lowercase();
        let rest = sp.map_or("", |i| js::trim(&line[i..]));
        if key == "newmtl" {
            let m = Mtl { name: js::slice16(rest, 120), kd: None, d: 1.0, ks: None, ns: None, ke: None, map: None };
            match mats.iter().position(|x| x.name == m.name) {
                Some(p) => {
                    mats[p] = m;
                    cur = Some(p);
                }
                None => {
                    mats.push(m);
                    cur = Some(mats.len() - 1);
                }
            }
            continue;
        }
        let Some(ci) = cur else { continue };
        let v = split_ws(rest);
        let n = |k: usize, d: Option<f64>| num(v.get(k), d);
        let m = &mut mats[ci];
        match key.as_str() {
            "kd" => {
                let a = n(0, Some(0.8));
                m.kd = Some([clamp(a.unwrap_or(f64::NAN)), clamp(n(1, a).unwrap_or(f64::NAN)), clamp(n(2, a).unwrap_or(f64::NAN))]);
            }
            "ks" => m.ks = Some([0, 1, 2].map(|k| n(k, Some(0.0)).unwrap_or(0.0))),
            "ke" => m.ke = Some([0, 1, 2].map(|k| n(k, Some(0.0)).unwrap_or(0.0))),
            "ns" => m.ns = n(0, None),
            "d" => m.d = clamp(n(0, Some(1.0)).unwrap_or(1.0)),
            "tr" => m.d = 1.0 - clamp(n(0, Some(0.0)).unwrap_or(0.0)),
            "map_kd" => m.map = Some(map_option(rest)),
            k if ["map_", "bump", "norm", "disp", "decal", "refl"].iter().any(|p| k.starts_with(p)) => {
                let name = t("obj.note.maps", &[]);
                match notes.iter_mut().find(|(k, _)| *k == name) {
                    Some(e) => e.1 += 1.0,
                    None => notes.push((name, 1.0)),
                }
            }
            _ => {}
        }
    }
    mats
}

/// `anyPainted(model, brushed)`: does any face an OBJ export writes carry a paint (its own or its placement's)? `brushed`
/// = the brushed triangle sets are not empty.
pub fn any_painted(model: &Model, brushed: bool) -> bool {
    if brushed {
        return true;
    }
    let mut found = false;
    model.walk("root", &IDENT, &mut |d, _wm, _path, pc| {
        if found {
            return true;
        }
        let pc = pc.filter(|s| !s.is_empty());
        if let Some(m) = &d.mesh {
            for f in 0..i32::try_from(m.nf).unwrap_or(0) {
                if found {
                    break;
                }
                if m.face_flag(f, FL_DEAD) || m.face_corners(f).len() < 3 {
                    continue;
                }
                if m.face_paint(f).filter(|s| !s.is_empty()).is_some() || pc.is_some() {
                    found = true;
                }
            }
        } else {
            for (_, f) in d.faces.iter() {
                if (f.color.as_deref().is_some_and(|c| !c.is_empty()) || pc.is_some()) && face_normal_of(d, f).is_some() {
                    found = true;
                    break;
                }
            }
        }
        true
    });
    found
}
