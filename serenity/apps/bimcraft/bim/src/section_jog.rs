//! section-jog.js (0.17.0): the file form of a jogged section line. `normalize_points` cleans a point list (pieces along the first piece's
//! direction, steps square to it), `points_from_text` / `points_to_text` read and write the "x,y;x,y;…" text of the line's property set.

use crate::wapi::P;

const EPS: f64 = 1e-6;
pub type Pt = [f64; 2];

/// JS `Math.round(v * 1e6) / 1e6`
fn round6(v: f64) -> f64 {
    (v * 1e6 + 0.5).floor() / 1e6
}
fn ok(p: &Pt) -> bool {
    p[0].is_finite() && p[1].is_finite()
}

/// `normalizePoints(points)`: the cleaned list, or None when it is not a valid jogged line.
pub fn normalize_points(points: &[Pt]) -> Option<Vec<Pt>> {
    if points.len() < 2 || !points.iter().all(ok) {
        return None;
    }
    let (p0, p1) = (points.first()?, points.get(1)?);
    let d = [p1[0] - p0[0], p1[1] - p0[1]];
    let l = d[0].hypot(d[1]);
    if l < EPS || l.is_nan() {
        return None;
    }
    let u = [d[0] / l, d[1] / l];
    let n = [-u[1], u[0]];
    let tol = |a: &Pt, b: &Pt| (b[0] - a[0]).hypot(b[1] - a[1]) * 1e-6 + 1e-6;
    // (is_piece, signed length)
    let mut segs: Vec<(bool, f64)> = Vec::new();
    for w in points.windows(2) {
        let (a, b) = (&w[0], &w[1]);
        let d = [b[0] - a[0], b[1] - a[1]];
        let t = d[0] * u[0] + d[1] * u[1];
        let s = d[0] * n[0] + d[1] * n[1];
        if d[0].hypot(d[1]) <= tol(a, b) {
            continue;
        }
        if s.abs() <= tol(a, b) {
            segs.push((true, t));
        } else if t.abs() <= tol(a, b) {
            segs.push((false, s));
        } else {
            return None;
        }
    }
    let mut merged: Vec<(bool, f64)> = Vec::new();
    for g in segs {
        match merged.last_mut() {
            Some(last) if last.0 == g.0 => last.1 += g.1,
            _ => merged.push(g),
        }
    }
    let first = merged.first()?;
    if !first.0 || first.1 <= 0.0 {
        return None;
    }
    if merged.iter().any(|g| g.0 && g.1 <= EPS) {
        return None;
    }
    let mut out = vec![[round6(p0[0]), round6(p0[1])]];
    let (mut t, mut s) = (0.0, 0.0);
    for g in merged {
        if g.0 {
            t += g.1;
        } else {
            s += g.1;
        }
        out.push([round6(p0[0] + u[0] * t + n[0] * s), round6(p0[1] + u[1] * t + n[1] * s)]);
    }
    Some(out)
}

/// `pointsToText(points)`
pub fn points_to_text(points: &[Pt]) -> String {
    points
        .iter()
        .map(|p| format!("{},{}", crate::js::num_str(round6(p[0])), crate::js::num_str(round6(p[1]))))
        .collect::<Vec<_>>()
        .join(";")
}

/// `pointsFromText(text)`: the normalized points, or None for a bad or out-of-step text.
pub fn points_from_text(text: &str) -> Option<Vec<Pt>> {
    if text.is_empty() || text.encode_utf16().count() > 20000 {
        return None;
    }
    let mut pts: Vec<Pt> = Vec::new();
    for piece in text.split(';') {
        let nums: Vec<f64> = piece.split(',').map(|x| P::s(x).number()).collect();
        let [x, y] = nums.as_slice() else { return None };
        let p = [*x, *y];
        if !ok(&p) {
            return None;
        }
        pts.push(p);
    }
    if pts.len() < 2 || pts.len() > 200 {
        return None;
    }
    normalize_points(&pts)
}
