//! scanstart/place.js (0.17.0): where a scanned sheet sits in a project ("Start from a scan"). Pixels are the scan's own: x
//! right, y DOWN, (0, 0) the top-left corner of the top-left pixel. Project coordinates: x east, y north. A placement is a GDAL
//! geotransform `gt = [x0, a, b, y0, d, e]`: `X = x0 + a px + b py`, `Y = y0 + d px + e py`. Plain arithmetic: no trained model,
//! no network.

use cc_cad::js::{hypot, max};
use serde_json::{Map, Value};

use crate::js::{self, JsMath, fin, jnum, number};

/// A geotransform.
pub type Gt = [f64; 6];

/// `UNIT_M`: metres per unit.
pub fn unit_m(u: &str) -> Option<f64> {
    Some(match u {
        "m" => 1.0,
        "ft" => 0.3048,
        "ftUS" => 1200.0 / 3937.0,
        "mm" => 0.001,
        "cm" => 0.01,
        "in" => 0.0254,
        "km" => 1000.0,
        "mi" => 1609.344,
        "yd" => 0.9144,
        _ => return None,
    })
}

/// `scaleFromTwo(p1, p2, dist)`: units per pixel from two points on the scan `(x, y)` and their true distance, or None.
pub fn scale_from_two(p1: (f64, f64), p2: (f64, f64), dist: f64) -> Option<f64> {
    let d = hypot(p2.0 - p1.0, p2.1 - p1.1);
    if !(d > 0.0) || !dist.is_finite() || !(dist > 0.0) {
        return None;
    }
    Some(dist / d)
}

/// `scaleFromStated({ dpi, per, ratio, unit })`: at `dpi`, either 1 inch on paper = `per` project units (an engineer's scale,
/// 1" = 50'), or 1 : `ratio` (paper to real) with the project in `unit` (the JS default is `ft`).
pub fn scale_from_stated(dpi: f64, per: Option<f64>, ratio: Option<f64>, unit: &str) -> Option<f64> {
    if !dpi.is_finite() || !(dpi > 0.0) {
        return None;
    }
    if let Some(p) = per.filter(|p| p.is_finite() && *p > 0.0) {
        return Some(p / dpi);
    }
    match (ratio.filter(|r| r.is_finite() && *r > 0.0), unit_m(unit)) {
        (Some(r), Some(u)) => Some((r * 0.0254 / u) / dpi),
        _ => None,
    }
}

/// `gtFromScale({ upp, h, origin, rotationDeg })`: the sheet (`h` pixels tall) with its lower-left corner at `origin`, turned
/// anticlockwise by `rotation_deg`, `upp` units per pixel.
pub fn gt_from_scale(upp: f64, h: f64, origin: (f64, f64), rotation_deg: f64) -> Gt {
    let th = rotation_deg * std::f64::consts::PI / 180.0;
    let (c, d) = (upp * th.jcos(), upp * th.jsin());
    [origin.0 - d * h, c, d, origin.1 + c * h, d, -c]
}

/// `apply(gt, px, py)`: pixel to project.
pub fn apply(gt: &Gt, px: f64, py: f64) -> (f64, f64) {
    (gt[0] + gt[1] * px + gt[2] * py, gt[3] + gt[4] * px + gt[5] * py)
}
/// `invert(gt)`: project to pixel, None when the transform has no inverse.
pub fn invert(gt: &Gt) -> Option<Gt> {
    let det = gt[1] * gt[5] - gt[2] * gt[4];
    if det == 0.0 || det.is_nan() {
        return None;
    }
    let (a, b, d, e) = (gt[5] / det, -gt[2] / det, -gt[4] / det, gt[1] / det);
    Some([-(a * gt[0] + b * gt[3]), a, b, -(d * gt[0] + e * gt[3]), d, e])
}
/// `unitsPerPixel(gt)`.
pub fn units_per_pixel(gt: &Gt) -> f64 {
    (gt[1] * gt[5] - gt[2] * gt[4]).abs().sqrt()
}
/// `rotationOf(gt)`: degrees.
pub fn rotation_of(gt: &Gt) -> f64 {
    gt[4].atan2(gt[1]) * 180.0 / std::f64::consts::PI
}

/// Gaussian elimination with pivoting; A is 3x3.
fn solve3(a: [[f64; 3]; 3], b: [f64; 3]) -> Option<[f64; 3]> {
    let mut m: [[f64; 4]; 3] = [[a[0][0], a[0][1], a[0][2], b[0]], [a[1][0], a[1][1], a[1][2], b[1]], [a[2][0], a[2][1], a[2][2], b[2]]];
    for c in 0..3 {
        let mut p = c;
        for r in (c + 1)..3 {
            if m[r][c].abs() > m[p][c].abs() {
                p = r;
            }
        }
        if m[p][c].abs() < 1e-12 || m[p][c].is_nan() {
            return None;
        }
        m.swap(c, p);
        for r in 0..3 {
            if r != c {
                let f = m[r][c] / m[c][c];
                for k in c..4 {
                    m[r][k] -= f * m[c][k];
                }
            }
        }
    }
    Some([m[0][3] / m[0][0], m[1][3] / m[1][1], m[2][3] / m[2][2]])
}

/// A pair of a pixel on the scan and the project point it stands for.
#[derive(Clone, Copy, Debug)]
pub struct Pair {
    pub px: f64,
    pub py: f64,
    pub x: f64,
    pub y: f64,
}
/// The result of [`fit_points`].
#[derive(Clone, Debug)]
pub struct Fit {
    pub gt: Gt,
    pub mode: String,
    pub scale: f64,
    pub rotation_deg: f64,
    pub residuals: Vec<f64>,
    pub rms: f64,
    pub worst: Option<usize>,
    pub checked: bool,
}
impl Fit {
    pub fn to_json(&self) -> Value {
        crate::jo! { "gt" => self.gt.to_vec(), "mode" => self.mode, "scale" => self.scale, "rotationDeg" => self.rotation_deg, "residuals" => self.residuals.clone(), "rms" => self.rms, "worst" => self.worst, "checked" => self.checked }
    }
}

/// `fitPoints(pairs, { mode })`: 2+ pairs for 'similarity' (shift, turn, one scale: a sheet keeps its shape), 3+ for 'affine' (a
/// scale per direction and shear: paper that stretched in the scanner). Least squares; the residuals say how well the points
/// agree, in project units. None when there are too few pairs or they lie on one line or in one place.
pub fn fit_points(pairs: &[Pair], mode: &str) -> Option<Fit> {
    let p: Vec<&Pair> = pairs.iter().filter(|q| [q.px, q.py, q.x, q.y].iter().all(|v| v.is_finite())).collect();
    let gt: Gt;
    if mode == "affine" {
        if p.len() < 3 {
            return None;
        }
        let n = p.len() as f64;
        let mx = p.iter().fold(0.0, |s, q| s + q.px) / n;
        let my = p.iter().fold(0.0, |s, q| s + q.py) / n;
        let mut a = [[0.0; 3]; 3];
        let (mut bx, mut by) = ([0.0; 3], [0.0; 3]);
        for q in &p {
            let r = [1.0, q.px - mx, q.py - my];
            for i in 0..3 {
                for j in 0..3 {
                    a[i][j] += r[i] * r[j];
                }
                bx[i] += r[i] * q.x;
                by[i] += r[i] * q.y;
            }
        }
        let (sx, sy) = (solve3(a, bx)?, solve3(a, by)?);
        gt = [sx[0] - sx[1] * mx - sx[2] * my, sx[1], sx[2], sy[0] - sy[1] * mx - sy[2] * my, sy[1], sy[2]];
    } else {
        if p.len() < 2 {
            return None;
        }
        let n = p.len() as f64;
        let mu = p.iter().fold(0.0, |s, q| s + q.px) / n;
        let mv = p.iter().fold(0.0, |s, q| s - q.py) / n;
        let mxx = p.iter().fold(0.0, |s, q| s + q.x) / n;
        let myy = p.iter().fold(0.0, |s, q| s + q.y) / n;
        let (mut sxx, mut sc, mut sd) = (0.0, 0.0, 0.0);
        for q in &p {
            let (u, v, x, y) = (q.px - mu, -q.py - mv, q.x - mxx, q.y - myy);
            sxx += u * u + v * v;
            sc += u * x + v * y;
            sd += u * y - v * x;
        }
        if !(sxx > 0.0) {
            return None;
        }
        let (c, d) = (sc / sxx, sd / sxx);
        let tx = mxx - (c * mu - d * mv);
        let ty = myy - (d * mu + c * mv);
        gt = [tx, c, d, ty, d, -c];
    }
    let residuals: Vec<f64> = p
        .iter()
        .map(|q| {
            let (x, y) = apply(&gt, q.px, q.py);
            hypot(x - q.x, y - q.y)
        })
        .collect();
    let rms = (residuals.iter().fold(0.0, |s, r| s + r * r) / residuals.len() as f64).sqrt();
    let min = if mode == "affine" { 3 } else { 2 };
    let checked = p.len() > min;
    let worst = if p.len() >= min + 2 {
        let mut w = 0usize;
        for (i, r) in residuals.iter().enumerate() {
            if *r > residuals[w] {
                w = i;
            }
        }
        Some(w)
    } else {
        None
    };
    Some(Fit { gt, mode: mode.to_string(), scale: units_per_pixel(&gt), rotation_deg: rotation_of(&gt), residuals, rms, worst, checked })
}

/// `arcPoints(a)`: an arc (cc-raster trace(): y-down pixel angles, a0 < a1) as points every 5 degrees or less.
fn arc_points(a: &Value) -> Vec<(f64, f64)> {
    let (a0, a1, cx, cy, r) = (number(a.get("a0")), number(a.get("a1")), number(a.get("cx")), number(a.get("cy")), number(a.get("r")));
    let span = a1 - a0;
    let n = max(2.0, (span.abs() / (std::f64::consts::PI / 36.0)).ceil());
    if !n.is_finite() {
        return vec![];
    }
    (0..=(n as usize))
        .map(|i| {
            let t = a0 + span * i as f64 / n;
            (cx + r * t.jcos(), cy + r * t.jsin())
        })
        .collect()
}

/// `traceLayers(result, gt, { name, source, minLen })`: cc-raster `trace()` lines and arcs as one line layer in project
/// coordinates (`{ name, geom: 'ln', fields, hasZ: false, features: [{ g: { t: 'ln', c: [[[x, y], ...]] }, p }], source }`), or
/// none when nothing is left. The JS defaults are the name `SCAN-TRACE`, no source and a minimum length of 0.
pub fn trace_layers(result: &Value, gt: &Gt, name: &str, source: &Value, min_len: f64) -> Vec<Value> {
    let mut features: Vec<Value> = Vec::new();
    let pt = |x: f64, y: f64| apply(gt, x, y);
    let pj = |p: (f64, f64)| Value::Array(vec![jnum(p.0), jnum(p.1)]);
    for l in js::arr(result.get("lines")) {
        let (a, b) = (pt(number(l.get("x1")), number(l.get("y1"))), pt(number(l.get("x2")), number(l.get("y2"))));
        if ![a.0, a.1, b.0, b.1].iter().all(|v| v.is_finite()) || hypot(b.0 - a.0, b.1 - a.1) <= min_len {
            continue;
        }
        features.push(crate::jo! { "g" => crate::jo! { "t" => "ln", "c" => Value::Array(vec![Value::Array(vec![pj(a), pj(b)])]) }, "p" => crate::jo! { "KIND" => "line" } });
    }
    for r in js::arr(result.get("arcs")) {
        let c: Vec<(f64, f64)> = arc_points(r).into_iter().map(|p| pt(p.0, p.1)).collect();
        if c.len() < 2 || !c.iter().all(|p| p.0.is_finite() && p.1.is_finite()) {
            continue;
        }
        features.push(crate::jo! { "g" => crate::jo! { "t" => "ln", "c" => Value::Array(vec![Value::Array(c.into_iter().map(pj).collect())]) }, "p" => crate::jo! { "KIND" => "arc" } });
    }
    if features.is_empty() {
        return vec![];
    }
    vec![
        crate::jo! { "name" => name, "geom" => "ln", "hasZ" => false, "fields" => Value::Array(vec![crate::jo! { "name" => "KIND", "type" => "text" }]), "features" => Value::Array(features), "source" => source.clone() },
    ]
}

/// `record({ file, page, pages, format, dpi, sha256, placed, rms, when, steps })`: flat fields (strings, numbers) a host keeps
/// with the placed picture, so the project says where the sheet came from. A missing field takes the JS default.
pub fn record(o: &Value) -> Value {
    let get = |k: &str, d: Value| o.get(k).cloned().unwrap_or(d);
    let s = |k: &str, n: i64| js::slice16_range(&js::to_js_string(&get(k, Value::String(String::new()))), 0, Some(n));
    let page = js::int32(number(Some(&get("page", json_num(0.0)))));
    let pages = js::int32(number(Some(&get("pages", json_num(1.0)))));
    let dpi = fin(Some(&get("dpi", Value::Null)));
    let sha = js::to_js_string(&get("sha256", Value::String(String::new())));
    let rms = fin(Some(&get("rms", Value::Null)));
    let steps: Vec<String> = js::arr(Some(&get("steps", Value::Array(vec![])))).iter().map(js::to_js_string).collect();
    let mut m = Map::new();
    m.insert("scanFile".into(), s("file", 200).into());
    m.insert("scanPage".into(), jnum(f64::from(page) + 1.0));
    m.insert("scanPages".into(), jnum(max(1.0, f64::from(pages))));
    m.insert("scanFormat".into(), s("format", 20).into());
    m.insert("scanDpi".into(), dpi.map_or(Value::Null, |d| jnum(js::round(d))));
    m.insert("scanSha256".into(), if js::test(crate::re!(r"^[0-9a-f]{64}$"), &sha) { sha.into() } else { "".into() });
    m.insert("scanPlaced".into(), s("placed", 20).into());
    m.insert("scanRms".into(), rms.map_or(Value::Null, jnum));
    m.insert("scanWhen".into(), s("when", 40).into());
    m.insert("scanSteps".into(), js::slice16_range(&steps.join(", "), 0, Some(200)).into());
    Value::Object(m)
}
fn json_num(x: f64) -> Value {
    jnum(x)
}
