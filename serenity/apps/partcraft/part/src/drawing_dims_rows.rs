//! drawing-dims.js (0.17.0): the figures and 2D rules of a drawing dimension that need no model: how a figure is written and boxed,
//! where its words sit, where a line breaks for them, an angle's corner and its flip, and the units of a figure. The parts that
//! measure the model through a view (anchors, `measureDim`, `drawDim`, `sheetDims`...) are listed in the ledger.

use crate::font;
use crate::js;
use crate::jv;
use crate::vec::{self as v, V3};
use serde_json::{Map, Value, json};

type P2 = [f64; 2];
const TXT: f64 = 3.5;
const SMALL: f64 = 2.5;
const BOX_GAP: f64 = 0.25;
const CAP: f64 = 0.72;

fn sub2(a: P2, b: P2) -> P2 {
    [a[0] - b[0], a[1] - b[1]]
}
fn add2(a: P2, b: P2) -> P2 {
    [a[0] + b[0], a[1] + b[1]]
}
fn mul2(a: P2, k: f64) -> P2 {
    [a[0] * k, a[1] * k]
}
fn dot2(a: P2, b: P2) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}
fn len2(a: P2) -> f64 {
    js::hypot2(a[0], a[1])
}
fn unit2(a: P2) -> P2 {
    let l = {
        let l = len2(a);
        if l == 0.0 || l.is_nan() { 1.0 } else { l }
    };
    [a[0] / l, a[1] / l]
}
fn mid2(a: P2, b: P2) -> P2 {
    [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]
}

/// `textWidth(s, size)`: the width of a text in sheet mm.
pub fn text_width(s: &str, size: f64) -> f64 {
    s.chars().fold(0.0, |a, ch| a + font::char_advance(ch)) * size / 1000.0
}
/// `fmtNum(v, dec)` (dim-figures.js): `dec` decimals, or up to two with no trailing zeros.
pub fn fmt_num(x: f64, dec: Option<usize>) -> String {
    match dec {
        Some(d) => js::to_fixed(x, d),
        None => js::fmt_fixed(x, 2),
    }
}
/// `signed(v, dec)`: a tolerance figure with its sign.
pub fn signed(x: f64, dec: Option<i64>) -> String {
    let body = if x.abs() < 5e-7 { "0".to_string() } else { fmt_num(x, dec.map(|d| d.max(0) as usize)) };
    format!("{}{}", if x > 0.0 { "+" } else { "" }, body)
}
/// `tolNum(v)`: a tolerance to four decimals.
pub fn tol_num(x: f64) -> String {
    js::fmt_fixed(x, 4)
}
/// `isBasic(m, g)`: is this dimension drawn boxed?
pub fn is_basic(m: &Value, g: Option<&Value>) -> bool {
    let has = |o: Option<&Value>, k: &str| o.is_some_and(|x| jv::truthy(x.get(k)));
    jv::truthy(m.get("basic"))
        && !jv::truthy(m.get("paren"))
        && !has(g, "driven")
        && g.and_then(|x| x.get("mode")).and_then(Value::as_str) != Some("callout")
}
/// `tolOfDim(m, g)`: the tolerance a figure is drawn with.
pub fn tol_of_dim(m: &Value, g: Option<&Value>) -> Option<Value> {
    if jv::truthy(m.get("tol")) {
        return m.get("tol").cloned();
    }
    if m.get("type").and_then(Value::as_str) == Some("model") && !jv::truthy(m.get("noTol")) {
        return g.and_then(|x| x.get("tol")).cloned().filter(|t| !t.is_null());
    }
    None
}

/// A figure's words: `{ main, upper?, lower?, box? }`.
#[derive(Clone, Debug, Default)]
pub struct Words {
    pub main: String,
    pub upper: Option<String>,
    pub lower: Option<String>,
    pub boxed: Option<BoxWords>,
}
/// The words of a boxed figure.
#[derive(Clone, Debug, Default)]
pub struct BoxWords {
    pub before: String,
    pub figure: String,
    pub after: String,
}
impl Words {
    /// From the object the JS holds.
    pub fn from_json(x: &Value) -> Words {
        let text = |k: &str| x.get(k).and_then(Value::as_str).map(str::to_string);
        Words {
            main: text("main").unwrap_or_default(),
            upper: text("upper"),
            lower: text("lower"),
            boxed: x.get("box").filter(|b| b.is_object()).map(|b| BoxWords {
                before: b.get("before").and_then(Value::as_str).unwrap_or("").to_string(),
                figure: b.get("figure").and_then(Value::as_str).unwrap_or("").to_string(),
                after: b.get("after").and_then(Value::as_str).unwrap_or("").to_string(),
            }),
        }
    }
}
/// `textLine(x)`: the figure in one line.
pub fn text_line(x: &Words) -> String {
    match &x.upper {
        Some(u) => format!(
            "{}{u} / {}",
            if x.main.is_empty() { String::new() } else { format!("{} ", x.main) },
            x.lower.clone().unwrap_or_default()
        ),
        None => x.main.replace('\n', ", "),
    }
}

/// One part of a boxed row: its text, its place along the base line and its box.
#[derive(Clone, Debug)]
pub struct RowPart {
    pub text: String,
    pub u: f64,
    pub frame: Option<[f64; 4]>,
}
/// `boxedRow(box, size)`: a figure in its box with words before and after it left outside → (whole width, parts).
pub fn boxed_row(b: &BoxWords, size: f64) -> (f64, Vec<RowPart>) {
    let g = BOX_GAP * size;
    let space = text_width(" ", size);
    let fig = text_width(&b.figure, size);
    let mut parts = Vec::new();
    let mut u = 0.0;
    if !b.before.is_empty() {
        parts.push(RowPart { text: b.before.clone(), u, frame: None });
        u += text_width(&b.before, size) + space;
    }
    parts.push(RowPart { text: b.figure.clone(), u: u + g, frame: Some([-g, -g, fig + 2.0 * g, CAP * size + 2.0 * g]) });
    u += fig + 2.0 * g;
    if !b.after.is_empty() {
        parts.push(RowPart { text: b.after.clone(), u: u + space, frame: None });
        u += space + text_width(&b.after, size);
    }
    (u, parts)
}
/// `frameCorners(q)`: the box of one composed text → its four corners on the sheet, going round.
pub fn frame_corners(x: f64, y: f64, rot: f64, frame: [f64; 4]) -> [P2; 4] {
    let [fx, fy, w, h] = frame;
    let a = if rot == 0.0 || rot.is_nan() { 0.0 } else { rot } * std::f64::consts::PI / 180.0;
    let (c, s) = (js::cos(a), js::sin(a));
    [[fx, fy], [fx + w, fy], [fx + w, fy + h], [fx, fy + h]].map(|[u, vv]| [x + c * u - s * vv, y + s * u + c * vv])
}
/// `frameSegs(texts)`: the boxes of these texts as segments, four to a box, each box closed.
pub fn frame_segs(texts: &[Value]) -> Vec<[f64; 4]> {
    let mut out = Vec::new();
    for q in texts {
        let Some(fr) = q.get("frame").filter(|f| jv::truthy(Some(f))) else { continue };
        let n = |k: &str| jv::as_num(fr.get(k)).unwrap_or(f64::NAN);
        let g = |k: &str| jv::as_num(q.get(k)).unwrap_or(f64::NAN);
        let rot = if jv::truthy(q.get("rot")) { g("rot") } else { 0.0 };
        let p = frame_corners(g("x"), g("y"), rot, [n("x"), n("y"), n("w"), n("h")]);
        for i in 0..4 {
            out.push([p[i][0], p[i][1], p[(i + 1) % 4][0], p[(i + 1) % 4][1]]);
        }
    }
    out
}

/// What `textSize` answers.
#[derive(Clone, Copy, Debug)]
pub struct TextSize {
    pub w: f64,
    pub h: f64,
    pub mw: f64,
    pub sw: f64,
}
/// `textSize(x, k)`: width and height in sheet mm of a figure.
pub fn text_size(x: &Words, k: f64) -> TextSize {
    let (txt, small) = (TXT * k, SMALL * k);
    let rows: Vec<&str> = if x.main.is_empty() { Vec::new() } else { x.main.split('\n').collect() };
    let mw = if let Some(b) = &x.boxed {
        boxed_row(b, txt).0
    } else if !rows.is_empty() {
        rows.iter().fold(f64::NEG_INFINITY, |a, s| js::max(a, text_width(s, txt)))
    } else {
        0.0
    };
    let sw = match (&x.upper, &x.lower) {
        (Some(u), l) => js::max(text_width(u, small), text_width(l.as_deref().unwrap_or("undefined"), small)),
        _ => 0.0,
    };
    let h = if x.upper.is_some() { 2.0 * small + 0.8 * k } else { txt + (txt + 0.8 * k) * js::max(0.0, rows.len() as f64 - 1.0) };
    TextSize { w: mw + sw + if mw != 0.0 && sw != 0.0 { k } else { 0.0 }, h, mw, sw }
}
/// What `placeText` answers: the texts, their box and the figure's size.
#[derive(Clone, Debug)]
pub struct Placed {
    pub texts: Vec<Value>,
    pub boxed: [f64; 4],
    pub w: f64,
    pub h: f64,
}
/// `placeText(x, p, rot, k)`: texts for a figure whose middle of the base line is at `p`, running along angle `rot` (degrees).
pub fn place_text(x: &Words, p: P2, rot: f64, k: f64) -> Placed {
    let (txt, small) = (TXT * k, SMALL * k);
    let sz = text_size(x, k);
    let a = rot * std::f64::consts::PI / 180.0;
    let (ex, ey) = ([js::cos(a), js::sin(a)], [-js::sin(a), js::cos(a)]);
    let at = |u: f64, vv: f64| [p[0] + ex[0] * u + ey[0] * vv, p[1] + ex[1] * u + ey[1] * vv];
    let mut texts: Vec<Value> = Vec::new();
    let mut put = |text: &str, u: f64, vv: f64, size: f64, frame: Option<[f64; 4]>| {
        let q = at(u, vv);
        let mut o = Map::new();
        o.insert("x".into(), jv::num(q[0]));
        o.insert("y".into(), jv::num(q[1]));
        o.insert("size".into(), jv::num(size));
        o.insert("text".into(), text.into());
        o.insert("anchor".into(), "start".into());
        if rot != 0.0 && !rot.is_nan() {
            o.insert("rot".into(), jv::num(rot));
        }
        if let Some(f) = frame {
            o.insert("frame".into(), json!({"x": f[0], "y": f[1], "w": f[2], "h": f[3]}));
        }
        texts.push(Value::Object(o));
    };
    let left = -sz.w / 2.0;
    if let Some(b) = &x.boxed {
        for part in boxed_row(b, txt).1 {
            put(&part.text, left + part.u, 0.0, txt, part.frame);
        }
    } else if !x.main.is_empty() {
        let all: Vec<&str> = x.main.split('\n').collect();
        for (i, s) in all.iter().enumerate() {
            put(s, left, (all.len() - 1 - i) as f64 * (txt + 0.8 * k), txt, None);
        }
    }
    if let (Some(up), lo) = (&x.upper, &x.lower) {
        let u = left + if sz.mw != 0.0 { sz.mw + k } else { 0.0 };
        put(up, u, small + 0.8 * k, small, None);
        put(lo.as_deref().unwrap_or("undefined"), u, 0.0, small, None);
    }
    let low = if x.boxed.is_some() { -js::max(0.8, BOX_GAP * txt + 0.2) } else { -0.8 };
    let corners = [at(left - 0.6, low), at(left + sz.w + 0.6, low), at(left + sz.w + 0.6, sz.h + 0.4), at(left - 0.6, sz.h + 0.4)];
    let xs = corners.iter().map(|c| c[0]);
    let ys = corners.iter().map(|c| c[1]);
    let boxed = [js::min_of(xs.clone()), js::min_of(ys.clone()), js::max_of(xs), js::max_of(ys)];
    Placed { texts, boxed, w: sz.w, h: sz.h }
}
/// `placeLevel(x, c, k)`: a figure set level with its middle on `c` → placeText's answer and the box the line is broken by.
pub fn place_level(x: &Words, c: P2, k: f64) -> (Placed, [f64; 4]) {
    let sz = text_size(x, k);
    let size = if x.upper.is_some() { SMALL } else { TXT } * k;
    let placed = place_text(x, [c[0], c[1] - (sz.h - 0.28 * size) / 2.0], 0.0, k);
    let gap = [c[0] - sz.w / 2.0 - k, c[1] - sz.h / 2.0 - 0.6 * k, c[0] + sz.w / 2.0 + k, c[1] + sz.h / 2.0 + 0.6 * k];
    (placed, gap)
}
/// `outsideBox(a, b, box)` (MW.385): the parts of a segment outside a box `[x0, y0, x1, y1]`.
pub fn outside_box(a: P2, b: P2, bx: [f64; 4]) -> Vec<[P2; 2]> {
    let [x0, y0, x1, y1] = bx;
    let d = sub2(b, a);
    let (mut t0, mut t1) = (0.0, 1.0);
    for (p, q) in [(-d[0], a[0] - x0), (d[0], x1 - a[0]), (-d[1], a[1] - y0), (d[1], y1 - a[1])] {
        if p.abs() < 1e-12 {
            if q < 0.0 {
                return vec![[a, b]];
            }
            continue;
        }
        let r = q / p;
        if p < 0.0 {
            t0 = js::max(t0, r);
        } else {
            t1 = js::min(t1, r);
        }
    }
    if t0 >= t1 {
        return vec![[a, b]];
    }
    let at = |t: f64| add2(a, mul2(d, t));
    let mut out = Vec::new();
    if t0 > 1e-9 {
        out.push([a, at(t0)]);
    }
    if t1 < 1.0 - 1e-9 {
        out.push([at(t1), b]);
    }
    out
}
/// `vertexOf([[a1, b1], [a2, b2]])`: where two lines cross, or none when they are parallel.
pub fn vertex_of(lines: [[P2; 2]; 2]) -> Option<P2> {
    let [[a1, b1], [a2, b2]] = lines;
    let (d1, d2) = (sub2(b1, a1), sub2(b2, a2));
    let den = d1[0] * d2[1] - d1[1] * d2[0];
    if den.abs() < 1e-9 * len2(d1) * len2(d2) {
        return None;
    }
    let k = ((a2[0] - a1[0]) * d2[1] - (a2[1] - a1[1]) * d2[0]) / den;
    Some(add2(a1, mul2(d1, k)))
}
/// What `angleOf` answers.
#[derive(Clone, Copy, Debug)]
pub struct AngleOf {
    pub x: P2,
    pub u1: P2,
    pub u2: P2,
    pub value: f64,
}
/// `angleOf(lines, at)`: the angle between two lines on the side where `at` is.
pub fn angle_of(lines: [[P2; 2]; 2], at: P2) -> Option<AngleOf> {
    let x = vertex_of(lines)?;
    let dirs = lines.map(|[a, b]| unit2(if len2(sub2(a, x)) > len2(sub2(b, x)) { sub2(a, x) } else { sub2(b, x) }));
    let rel = sub2(at, x);
    let den = dirs[0][0] * dirs[1][1] - dirs[0][1] * dirs[1][0];
    let k1 = (rel[0] * dirs[1][1] - rel[1] * dirs[1][0]) / den;
    let k2 = (dirs[0][0] * rel[1] - dirs[0][1] * rel[0]) / den;
    let u1 = mul2(dirs[0], if k1 < 0.0 { -1.0 } else { 1.0 });
    let u2 = mul2(dirs[1], if k2 < 0.0 { -1.0 } else { 1.0 });
    Some(AngleOf { x, u1, u2, value: js::acos(js::max(-1.0, js::min(1.0, dot2(u1, u2)))) * 180.0 / std::f64::consts::PI })
}
/// `flipAngle(dim, measured)` (MW.1011): the new `off` for the other angle, or none when there is no corner.
pub fn flip_angle(off: P2, lines: [[P2; 2]; 2]) -> Option<P2> {
    let x = vertex_of(lines)?;
    let a = angle_of(lines, add2(x, off))?;
    let mid = sub2(a.u1, a.u2);
    let (l, rad) = (len2(mid), len2(off));
    if !(l > 1e-9) || !(rad > 1e-9) {
        return None;
    }
    let r = mul2(mid, rad / l);
    Some([js::round(r[0] * 1e4) / 1e4, js::round(r[1] * 1e4) / 1e4])
}
/// `footOn(p, [a, b])`: the foot of a point on a line.
pub fn foot_on(p: P2, line: [P2; 2]) -> P2 {
    let d = unit2(sub2(line[1], line[0]));
    add2(line[0], mul2(d, dot2(sub2(p, line[0]), d)))
}
/// `inPlane(map, d)`: does a direction lie in the view's plane? `basis_dir` = the view's looking direction.
pub fn in_plane(basis_dir: Option<V3>, d: V3) -> bool {
    basis_dir.is_some_and(|b| v::dot(v::norm(d), b).abs() < 1e-6)
}
/// `facesPlane(map, n)`: does a normal face the view?
pub fn faces_plane(basis_dir: Option<V3>, n: V3) -> bool {
    basis_dir.is_some_and(|b| v::dot(v::norm(n), b).abs() > 1.0 - 1e-6)
}
/// `extrudeSpan(f)`: the extrude's span along its sketch normal, as the kernels place it.
pub fn extrude_span(f: &Value) -> Option<[f64; 2]> {
    if let Some(e) = f.get("end") {
        if e.as_str() != Some("blind") && e.as_str() != Some("mid") {
            return None;
        }
    }
    let depth = match f.get("depth") {
        Some(Value::Null) => 0.0,
        d => jv::as_num(d).unwrap_or(f64::NAN),
    };
    let sign = (if f.get("op").and_then(Value::as_str) == Some("cut") { -1.0 } else { 1.0 })
        * if jv::truthy(f.get("reverse")) { -1.0 } else { 1.0 };
    Some(if f.get("end").and_then(Value::as_str) == Some("mid") {
        [-depth / 2.0, depth / 2.0]
    } else if sign > 0.0 {
        [0.0, depth]
    } else {
        [0.0, -depth]
    })
}
