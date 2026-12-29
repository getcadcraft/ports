//! res-roofshape.js, the parts that stand on numbers alone: the shape settings as stored (`readShape`, `shapeText`), the smallest
//! rectangle round an outline (`enclosingRect`), an outline cut to a band (`clipBand`) and its area (`polyArea`). The geometry of a
//! barrel, mansard or drawn-profile roof stands on res-roofcurved.js, which this crate does not hold (see the ledger).

use serde_json::{Value as J, json};

use crate::draw::m;
use crate::jsv::{get, jnum, num, sstr, stringify, truthy};

fn n_or(v: Option<&J>, d: f64) -> f64 {
    let x = num(v);
    let blank = matches!(v, None | Some(J::Null)) || matches!(v, Some(J::String(s)) if s.is_empty());
    if x.is_finite() && !blank { x } else { d }
}
/// `/^(\.?T\.?|true)$/i` on `String(v ?? '')`
fn flip_text(v: Option<&J>) -> bool {
    let s = match v {
        None | Some(J::Null) => String::new(),
        other => sstr(other),
    };
    matches!(s.to_ascii_lowercase().as_str(), "t" | ".t" | "t." | ".t." | "true")
}
/// `readShape(raw)`: the settings as stored (numbers in mm / degrees) as an object, or None for an ordinary pitched roof.
pub fn read_shape(raw: Option<&J>) -> Option<J> {
    let raw = raw.filter(|r| truthy(Some(r)))?;
    let kind = match get(raw, "kind").and_then(J::as_str) {
        Some(k @ ("barrel" | "mansard" | "profile")) => k,
        _ => return None,
    };
    let g = |k: &str| get(raw, k);
    let mut out = json!({
        "kind": kind, "rise": jnum(n_or(g("rise"), 1500.0)),
        "springs": if g("springs").and_then(J::as_str) == Some("short") { "short" } else { "long" },
        "lower": jnum(n_or(g("lower"), 70.0)), "upper": jnum(n_or(g("upper"), 20.0)), "brk": jnum(n_or(g("brk"), 2400.0)),
        "barsAlong": jnum(n_or(g("barsAlong"), 0.0)), "barsAcross": jnum(n_or(g("barsAcross"), 0.0)),
        "barW": jnum(n_or(g("barW"), 50.0)), "barD": jnum(n_or(g("barD"), 80.0)),
    });
    if kind == "profile" {
        let o = out.as_object_mut()?;
        o.insert("profile".into(), J::String(if truthy(g("profile")) { sstr(g("profile")) } else { String::new() }));
        o.insert("flip".into(), J::Bool(g("flip") == Some(&J::Bool(true)) || flip_text(g("flip"))));
        let sec: Option<J> = match g("section") {
            Some(J::String(s)) => serde_json::from_str(s).ok(),
            other => other.cloned(),
        };
        let pts: Option<&Vec<J>> = match &sec {
            Some(J::Array(a)) => Some(a),
            Some(s) => get(s, "p").and_then(J::as_array),
            None => None,
        };
        let section: Option<Vec<[f64; 2]>> = pts.filter(|p| p.len() >= 2).and_then(|p| {
            p.iter()
                .map(|q| {
                    let a = q.as_array()?;
                    let (x, y) = (num(a.first()), num(a.get(1)));
                    (x.is_finite() && y.is_finite()).then_some([x, y])
                })
                .collect()
        });
        let width_src = match g("width") {
            None | Some(J::Null) => sec.as_ref().and_then(|s| get(s, "w")),
            other => other,
        };
        o.insert("width".into(), jnum(n_or(width_src, 0.0)));
        if truthy(g("gone")) {
            o.insert("gone".into(), J::Bool(true));
        }
        if let Some(s) = &section {
            o.insert("section".into(), J::Array(s.iter().map(|q| json!([jnum(q[0]), jnum(q[1])])).collect()));
            o.insert("rise".into(), jnum(s.iter().map(|q| q[1]).fold(f64::NEG_INFINITY, m::max)));
        } else {
            o.insert("section".into(), J::Null);
        }
    }
    Some(out)
}
/// `shapeText(s)`: the settings as one line, to tell whether they changed (empty for no shape)
pub fn shape_text(s: Option<&J>) -> String {
    let Some(s) = s else { return String::new() };
    let mut a: Vec<J> = ["kind", "rise", "springs", "lower", "upper", "brk", "barsAlong", "barsAcross", "barW", "barD"]
        .iter()
        .map(|k| get(s, k).cloned().unwrap_or(J::Null))
        .collect();
    if get(s, "kind").and_then(J::as_str) == Some("profile") {
        for k in ["profile", "flip", "section"] {
            a.push(get(s, k).cloned().unwrap_or(J::Null));
        }
    }
    stringify(&J::Array(a))
}
/// `areaOf(P)`
fn area_of(p: &[[f64; 2]]) -> f64 {
    let mut a = 0.0;
    for (i, q) in p.iter().enumerate() {
        let r = p[(i + 1) % p.len()];
        a += q[0] * r[1] - q[1] * r[0];
    }
    (a / 2.0).abs()
}
/// `polyArea(P)`
pub fn poly_area(p: &[[f64; 2]]) -> f64 {
    if p.len() < 3 { 0.0 } else { area_of(p) }
}
/// `enclosingRect(P)`: the smallest rectangle (any edge's direction) round an outline, as four anticlockwise points, edge 0 along u.
pub fn enclosing_rect(p: &[[f64; 2]]) -> Option<[[f64; 2]; 4]> {
    struct Best {
        area: f64,
        a: [f64; 2],
        u: [f64; 2],
        v: [f64; 2],
        x0: f64,
        x1: f64,
        y0: f64,
        y1: f64,
    }
    let mut best: Option<Best> = None;
    for (i, a) in p.iter().enumerate() {
        let b = p[(i + 1) % p.len()];
        let l = m::hypot(b[0] - a[0], b[1] - a[1]);
        if l < 1e-6 {
            continue;
        }
        let u = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
        let v = [-u[1], u[0]];
        let (mut x0, mut x1, mut y0, mut y1) = (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
        for q in p {
            let x = (q[0] - a[0]) * u[0] + (q[1] - a[1]) * u[1];
            let y = (q[0] - a[0]) * v[0] + (q[1] - a[1]) * v[1];
            x0 = m::min(x0, x);
            x1 = m::max(x1, x);
            y0 = m::min(y0, y);
            y1 = m::max(y1, y);
        }
        let area = (x1 - x0) * (y1 - y0);
        if best.as_ref().is_none_or(|b| area < b.area - 1e-6) {
            best = Some(Best { area, a: *a, u, v, x0, x1, y0, y1 });
        }
    }
    let b = best.filter(|b| b.area > 1.0)?;
    let pt = |x: f64, y: f64| [b.a[0] + b.u[0] * x + b.v[0] * y, b.a[1] + b.u[1] * x + b.v[1] * y];
    Some([pt(b.x0, b.y0), pt(b.x1, b.y0), pt(b.x1, b.y1), pt(b.x0, b.y1)])
}
/// `clipBand(P, f, lo, hi)`: an outline cut to the band lo <= f(p) <= hi (Sutherland-Hodgman against two lines)
pub fn clip_band(p: &[[f64; 2]], f: &dyn Fn([f64; 2]) -> f64, lo: f64, hi: f64) -> Vec<[f64; 2]> {
    fn half(poly: &[[f64; 2]], keep: &dyn Fn([f64; 2]) -> f64) -> Vec<[f64; 2]> {
        let mut out = Vec::new();
        for (i, a) in poly.iter().enumerate() {
            let b = poly[(i + 1) % poly.len()];
            let (fa, fb) = (keep(*a), keep(b));
            if fa >= 0.0 {
                out.push(*a);
            }
            if (fa >= 0.0) != (fb >= 0.0) {
                let k = fa / (fa - fb);
                out.push([a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k]);
            }
        }
        out
    }
    let first = half(p, &|q| f(q) - lo);
    half(&first, &|q| hi - f(q))
}
