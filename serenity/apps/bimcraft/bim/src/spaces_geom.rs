//! spaces-geom.js (BimCraft 0.17.0): the plain geometry behind the room, area, opening and group tools. This file carries the functions of the
//! module that the crate did not have yet (`room_size`, `poly_problem`, `line_on_face`, `face_from_outline` and the rest are in the
//! modules that were written first: see the ledger): `abs_area`, `poly_perimeter`, `in_poly`, `poly_inside`, `x_at`, `z_overlap`,
//! `clean_tag_lines`, `tag_lines`, `tag_size`, `group_content`, `same_content`, `shift_member`. Plan millimetres in, the same out. No DOM.
//!
//! `validRoomFormula` (tag-style.js, which stands on the formula engine's room table) is not in the crate: `clean_tag_lines` and `tag_lines`
//! take it as a function, so a caller that has it passes it and one that has not passes `|_| false`.

#![allow(clippy::arithmetic_side_effects)]

use serde_json::{Map, Value as J};

use crate::js;
use crate::jsv::{self, jnum};

type V2 = [f64; 2];

/// `polyArea(p)`: signed.
pub fn poly_area(p: &[V2]) -> f64 {
    let mut s = 0.0;
    for i in 0..p.len() {
        let (a, b) = (p[i], p[(i + 1) % p.len()]);
        s += a[0] * b[1] - a[1] * b[0];
    }
    s / 2.0
}
/// `absArea(p)`.
pub fn abs_area(p: &[V2]) -> f64 {
    poly_area(p).abs()
}
/// `polyPerimeter(p)`.
pub fn poly_perimeter(p: &[V2]) -> f64 {
    let mut s = 0.0;
    for i in 0..p.len() {
        let (a, b) = (p[i], p[(i + 1) % p.len()]);
        s += js::hypot3(b[0] - a[0], b[1] - a[1], 0.0);
    }
    s
}
/// `inPoly(q, p)`: the even-odd test.
pub fn in_poly(q: V2, p: &[V2]) -> bool {
    let mut c = false;
    let n = p.len();
    let mut j = n.wrapping_sub(1);
    for i in 0..n {
        let (a, b) = (p[i], p[j]);
        if (a[1] > q[1]) != (b[1] > q[1]) && q[0] < (b[0] - a[0]) * (q[1] - a[1]) / (b[1] - a[1]) + a[0] {
            c = !c;
        }
        j = i;
    }
    c
}
fn sign(x: f64) -> f64 {
    if x.is_nan() || x == 0.0 {
        x
    } else if x > 0.0 {
        1.0
    } else {
        -1.0
    }
}
/// `crosses(a, b, c, d)`: the two segments cross (not at an end).
pub fn crosses(a: V2, b: V2, c: V2, d: V2) -> bool {
    let o = |p: V2, q: V2, r: V2| sign((q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0]));
    o(a, b, c) * o(a, b, d) < 0.0 && o(c, d, a) * o(c, d, b) < 0.0
}
/// `polyInside(outer, inner)`: every corner of `inner` inside `outer` and no edges crossing.
pub fn poly_inside(outer: &[V2], inner: &[V2]) -> bool {
    if !inner.iter().all(|q| in_poly(*q, outer)) {
        return false;
    }
    for i in 0..inner.len() {
        for j in 0..outer.len() {
            if crosses(inner[i], inner[(i + 1) % inner.len()], outer[j], outer[(j + 1) % outer.len()]) {
                return false;
            }
        }
    }
    true
}
/// `xAt(e, y)`: the x of an edge `[[x, y], [x, y]]` at height y.
pub fn x_at(e: &[V2; 2], y: f64) -> f64 {
    e[0][0] + (e[1][0] - e[0][0]) * (y - e[0][1]) / (e[1][1] - e[0][1])
}
/// `zOverlap(a0, a1, b0, b1)`: do two height ranges share more than a touch (1 mm).
pub fn z_overlap(a0: f64, a1: f64, b0: f64, b1: f64) -> bool {
    js::min(a1, b1) - js::max(a0, b0) > 1.0
}

/// `TAG_LINES`: what a room tag says after the number and the name.
pub const TAG_LINES: [&str; 4] = ["area", "size", "both", "none"];

/// `cleanTagLines(v)`: a tag's Lines value, cleaned (`area` when it is none of the four or a formula `valid_formula` accepts).
pub fn clean_tag_lines(v: Option<&J>, valid_formula: &dyn Fn(&str) -> bool) -> String {
    match v {
        Some(J::String(s)) if TAG_LINES.contains(&s.as_str()) || valid_formula(s) => s.clone(),
        _ => "area".to_string(),
    }
}

/// `tagLines(target, { area, size, second, formula })`: what a tag says: number, name, then area / size / both / nothing as `second` says
/// (lines with nothing to say are left out). `second` None = the default, `area`.
pub fn tag_lines(
    target: &J,
    area: &str,
    size: &str,
    second: Option<&J>,
    formula: &str,
    valid_formula: &dyn Fn(&str) -> bool,
) -> Vec<String> {
    let k = clean_tag_lines(Some(second.unwrap_or(&J::String("area".into()))), valid_formula);
    let extra: Vec<&str> = match k.as_str() {
        "area" => vec![area],
        "size" => vec![size],
        "both" => vec![area, size],
        s if s.starts_with("f:") => vec![formula],
        _ => vec![],
    };
    let mut all: Vec<String> = vec![jsv::sval(jsv::get(target, "number")), jsv::sval(jsv::get(target, "name"))];
    all.extend(extra.iter().map(|x| (*x).to_string()));
    all.into_iter().map(|x| js::trim(&x).to_string()).filter(|x| !x.is_empty()).collect()
}

/// `{ hgt, gap, w, h }`: a tag's box in model millimetres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TagSize {
    pub hgt: f64,
    pub gap: f64,
    pub w: f64,
    pub h: f64,
}

/// `modelOf(paperMm, ratio)` (annoscale.js): a paper size times the ratio, NaN where the ratio is not 0.01 to 100000.
fn model_of(paper: f64, ratio: f64) -> f64 {
    if !paper.is_finite() || !ratio.is_finite() || !(0.01..=100_000.0).contains(&ratio) {
        return f64::NAN;
    }
    paper * ratio
}

/// `tagSize(lines, paperHeight, scale)`: text paperHeight mm tall ON PAPER at 1 : scale is paperHeight × scale mm in the model. Lines sit 1.5
/// heights apart; a letter is taken as 0.6 of the height wide. `paper_height` and `scale` are the values as `Number(..)` reads them (NaN for a
/// missing one: the defaults 2.5 and 100 apply).
pub fn tag_size(lines: &[String], paper_height: f64, scale: f64) -> TagSize {
    let ph = if paper_height.is_nan() || paper_height == 0.0 { 2.5 } else { paper_height };
    let sc = if scale.is_nan() || scale == 0.0 { 100.0 } else { scale };
    let hgt = model_of(js::max(0.1, ph), js::max(1.0, sc));
    let gap = hgt * 1.5;
    let longest = lines.iter().map(|l| js::len16(l) as f64).fold(1.0, js::max);
    TagSize { hgt, gap, w: longest * hgt * 0.6 + hgt, h: js::max(1.0, lines.len() as f64) * gap + hgt * 0.5 }
}

// ---------------------------------------------------------------------------------------------------------------- groups

const SKIP: [&str; 4] = ["guid", "id", "storey", "opening"];

/// `r4(v)`: rounded to 4 decimals, no minus zero.
fn r4(v: f64) -> f64 {
    let r = js::round(v * 1e4) / 1e4;
    if r == 0.0 { 0.0 } else { r }
}
fn pt(q: &J, origin: V2) -> J {
    let g = |i: usize| match q {
        J::Array(a) => jsv::num(a.get(i)),
        _ => f64::NAN,
    };
    J::Array(vec![jnum(r4(g(0) - origin[0])), jnum(r4(g(1) - origin[1]))])
}
fn num_or(v: &J) -> J {
    match v {
        J::Number(n) => jnum(r4(n.as_f64().unwrap_or(f64::NAN))),
        other => other.clone(),
    }
}
/// `Object.entries(o)` of a value: the entries as the JavaScript lists them (a string lists its characters).
fn entries(o: &J) -> Result<Vec<(String, J)>, String> {
    match o {
        J::Object(m) => Ok(jsv::js_keys(m).into_iter().filter_map(|k| m.get(k).map(|v| (k.clone(), v.clone()))).collect()),
        J::Array(a) => Ok(a.iter().enumerate().map(|(i, v)| (i.to_string(), v.clone())).collect()),
        J::String(s) => Ok(s.encode_utf16().enumerate().map(|(i, u)| (i.to_string(), J::String(String::from_utf16_lossy(&[u])))).collect()),
        J::Null => Err("Cannot convert undefined or null to object".into()),
        _ => Ok(Vec::new()),
    }
}
/// `plain(o)` of `groupContent`: an opening without its identities, its numbers rounded.
fn plain(o: &J) -> Result<J, String> {
    let mut m = Map::new();
    for (k, v) in entries(o)? {
        if SKIP.contains(&k.as_str()) || v.is_null() {
            continue;
        }
        m.insert(k, num_or(&v));
    }
    Ok(J::Object(m))
}

/// `groupContent(members, origin)`: what a group instance is made of, measured from its own origin (so two instances of one group that are alike
/// have the same content wherever they stand). Plan points in `a`, `b`, `at`, `points`; identities (guid, id, storey, opening) are left out.
/// `Err` where the JavaScript throws.
pub fn group_content(members: &[J], origin: V2) -> Result<Vec<J>, String> {
    let mut out = Vec::new();
    for m in members {
        let mut o = Map::new();
        for (k, v) in entries(m)? {
            if SKIP.contains(&k.as_str()) || v.is_null() {
                continue;
            }
            let val = match k.as_str() {
                "a" | "b" | "at" => pt(&v, origin),
                "points" => match &v {
                    J::Array(a) => J::Array(a.iter().map(|q| pt(q, origin)).collect()),
                    _ => return Err("v.map is not a function".into()),
                },
                "openings" => match &v {
                    J::Array(a) => J::Array(a.iter().map(plain).collect::<Result<Vec<_>, _>>()?),
                    _ => return Err("v.map is not a function".into()),
                },
                _ => num_or(&v),
            };
            o.insert(k, val);
        }
        out.push(J::Object(o));
    }
    Ok(out)
}

fn keys_of(v: &J) -> Vec<String> {
    match v {
        J::Object(m) => jsv::js_keys(m).into_iter().cloned().collect(),
        J::Array(a) => (0..a.len()).map(|i| i.to_string()).collect(),
        _ => Vec::new(),
    }
}
fn at_key<'a>(v: &'a J, k: &str) -> Option<&'a J> {
    match v {
        J::Object(m) => m.get(k),
        J::Array(a) => k.parse::<usize>().ok().and_then(|i| a.get(i)),
        _ => None,
    }
}
fn alike(x: &J, y: &J, tol: f64) -> bool {
    if let (J::Number(a), J::Number(b)) = (x, y) {
        return (a.as_f64().unwrap_or(f64::NAN) - b.as_f64().unwrap_or(f64::NAN)).abs() <= tol;
    }
    if let (J::Array(a), J::Array(b)) = (x, y) {
        if a.len() != b.len() {
            return false;
        }
        if matches!(a.first(), Some(J::Object(_) | J::Null)) {
            return same_content(x, y, tol); // a list of things: any order
        }
        return a.iter().zip(b).all(|(p, q)| alike(p, q, tol)); // numbers and points: in order
    }
    if matches!(x, J::Object(_) | J::Array(_)) && matches!(y, J::Object(_) | J::Array(_)) {
        let (kx, ky) = (keys_of(x), keys_of(y));
        return kx.len() == ky.len() && kx.iter().all(|k| at_key(y, k).is_some_and(|b| at_key(x, k).is_some_and(|a| alike(a, b, tol))));
    }
    x == y
}
/// `sameContent(a, b, tol)`: are two contents alike: the same members in any order, every number within `tol` mm (compared, never rounded).
pub fn same_content(a: &J, b: &J, tol: f64) -> bool {
    let (J::Array(a), J::Array(b)) = (a, b) else {
        return false;
    };
    if a.len() != b.len() {
        return false;
    }
    let mut left: Vec<&J> = b.iter().collect();
    for x in a {
        match left.iter().position(|y| alike(x, y, tol)) {
            Some(i) => {
                left.remove(i);
            }
            None => return false,
        }
    }
    true
}

/// `String(array)`: the elements joined by commas, null as nothing.
fn join_js(a: &[J]) -> String {
    a.iter()
        .map(|x| match x {
            J::Null => String::new(),
            J::Array(b) => join_js(b),
            J::Object(_) => "[object Object]".to_string(),
            other => jsv::sstr(Some(other)),
        })
        .collect::<Vec<_>>()
        .join(",")
}

/// `shiftMember(m, dx, dy)`: the same member moved. `Err` where the JavaScript throws.
pub fn shift_member(m: &J, dx: f64, dy: f64) -> Result<J, String> {
    // `q[i] + d` in JavaScript: a number adds, a string joins (so "3" + 5 is "35"), a missing element is NaN
    let plus = |q: &J, i: usize, d: f64| -> J {
        let e: Option<J> = match q {
            J::Array(a) => a.get(i).cloned(),
            J::String(s) => s.chars().nth(i).map(|c| J::String(c.to_string())),
            _ => None,
        };
        match e {
            None => jnum(f64::NAN),
            Some(J::Null) => jnum(d),
            Some(J::Bool(b)) => jnum(f64::from(u8::from(b)) + d),
            Some(J::Number(n)) => jnum(n.as_f64().unwrap_or(f64::NAN) + d),
            Some(J::String(s)) => J::String(format!("{s}{}", js::num_str(d))),
            Some(J::Array(a)) => J::String(format!("{}{}", join_js(&a), js::num_str(d))),
            Some(J::Object(_)) => J::String(format!("[object Object]{}", js::num_str(d))),
        }
    };
    let mv = |q: &J| -> J { J::Array(vec![plus(q, 0, dx), plus(q, 1, dy)]) };
    let mut o = match m {
        J::Object(x) => x.clone(),
        J::Null => return Err("Cannot read properties of null".into()),
        _ => Map::new(),
    };
    for k in ["a", "b", "at"] {
        if jsv::truthy(jsv::get(m, k)) {
            if let Some(v) = jsv::get(m, k) {
                o.insert(k.to_string(), mv(v));
            }
        }
    }
    if jsv::truthy(jsv::get(m, "points")) {
        match jsv::get(m, "points") {
            Some(J::Array(a)) => {
                o.insert("points".into(), J::Array(a.iter().map(&mv).collect()));
            }
            _ => return Err("m.points.map is not a function".into()),
        }
    }
    Ok(J::Object(o))
}
