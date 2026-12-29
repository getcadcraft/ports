//! sketch.js and sketch-curves.js (0.17.0): the parts a drawing needs to show a sketch dimension on a sheet: which kind of thing a
//! reference is (the 0.17 kinds, with ellipses and conics), which signature a dimension of the nine measuring types matches,
//! the dimensions that run to the edge of a circle (MW.719) and the two places such a dimension is measured between, and the
//! form of an ellipse. Block copies (`byId` finding a part of a derived block) are not read: only the stored entities.

use crate::js;
use crate::jv;
use crate::sketch::{self, Ent};
use serde_json::Value;

type P2 = [f64; 2];

/// `kindOf(e)` of 0.17: P point, L line, S spline or conic, E ellipse, R circle or arc and the rest.
pub fn kind_of(e: &Ent) -> char {
    match e.ty() {
        "point" => 'P',
        "line" => 'L',
        "spline" | "conic" => 'S',
        "ellipse" => 'E',
        _ => 'R',
    }
}

/// The signatures of the constraint types a drawing measures (`CONSTRAINTS[type].sigs`).
fn sigs_of(ty: &str) -> Option<&'static [&'static str]> {
    Some(match ty {
        "distance" => &["PP", "PL", "L", "LL", "PR", "LR", "RR"],
        "hdistance" | "vdistance" => &["PP", "L", "PR", "RR"],
        "radius" | "diameter" => &["R"],
        "angle" => &["LL"],
        "offset" => &["LL", "RR"],
        "major" | "minor" => &["E"],
        _ => return None,
    })
}

/// `matchSig(sk, type, refs)` for the measuring types (`distance`, `hdistance`, `vdistance`, `radius`, `diameter`, `angle`, `offset`,
/// `major`, `minor`): the signature and the refs ordered P < L < R < E < S. Any other type answers none.
pub fn match_sig(sk: &Value, ty: &str, refs: &[String]) -> Option<(String, Vec<String>)> {
    let sigs = sigs_of(ty)?;
    let mut pairs: Vec<(String, char)> = Vec::with_capacity(refs.len());
    for r in refs {
        let e = sketch::by_id(sk, r)?;
        pairs.push((r.clone(), kind_of(&e)));
    }
    let order = |k: char| match k {
        'P' => 0,
        'L' => 1,
        'R' => 2,
        'E' => 3,
        _ => 4,
    };
    pairs.sort_by_key(|p| order(p.1));
    let sig: String = pairs.iter().map(|p| p.1).collect();
    if !sigs.contains(&sig.as_str()) {
        return None;
    }
    let mut seen: Vec<&String> = Vec::new();
    for r in refs {
        if seen.contains(&r) {
            return None;
        }
        seen.push(r);
    }
    if ty == "distance" || ty == "hdistance" || ty == "vdistance" {
        let a = pairs.first().and_then(|p| sketch::by_id(sk, &p.0));
        let b = pairs.get(1).and_then(|p| sketch::by_id(sk, &p.0));
        if let (Some(a), Some(b)) = (a, b) {
            if sig == "PR" && b.str("c") == a.id() {
                return None;
            }
            if sig == "RR" && a.str("c") == b.str("c") {
                return None;
            }
        }
    }
    Some((sig, pairs.into_iter().map(|p| p.0).collect()))
}

/// `isEdgeDim(type, sig)`: does a dimension of this type and signature run to a circle or arc?
pub fn is_edge_dim(ty: &str, sig: &str) -> bool {
    (ty == "distance" && matches!(sig, "PR" | "LR" | "RR")) || ((ty == "hdistance" || ty == "vdistance") && matches!(sig, "PR" | "RR"))
}

/// `SIDE_SIGN[side]`: near takes the radius off, far adds it.
fn side_sign(s: Option<&Value>) -> f64 {
    match s.and_then(Value::as_str) {
        Some("near") => -1.0,
        Some("far") => 1.0,
        _ => 0.0,
    }
}

/// `ellipseForm(c, m, b)` / `ellipseOf(sk, e)`: the centre, the two semi-axes and the turn of the major axis.
#[derive(Clone, Copy, Debug)]
pub struct Ellipse {
    pub c: P2,
    pub a: f64,
    pub b: f64,
    pub phi: f64,
}
/// `ellipseForm(c, m, b)`.
pub fn ellipse_form(c: P2, m: P2, b: f64) -> Ellipse {
    Ellipse { c, a: js::hypot2(m[0] - c[0], m[1] - c[1]), b, phi: js::atan2(m[1] - c[1], m[0] - c[0]) }
}
/// `ellipseOf(sk, e)`: the form of the ellipse at its points' positions.
pub fn ellipse_of(sk: &Value, e: &Ent) -> Ellipse {
    ellipse_form(sketch::pxy(sk, e.str("c")), sketch::pxy(sk, e.str("m")), e.num("r"))
}

fn unit(v: P2, other: P2) -> P2 {
    let l = js::hypot2(v[0], v[1]);
    if l > 1e-12 { [v[0] / l, v[1] / l] } else { other }
}

/// `edgeEnds(sk, c)`: the two places an edge dimension is measured between, [on refs[0], on refs[1]], or none for a dimension that
/// does not run to an edge.
pub fn edge_ends(sk: &Value, c: &Value) -> Option<[P2; 2]> {
    let ty = jv::s(c, "type");
    let refs: Vec<String> = jv::arr(c.get("refs")).iter().map(|r| js::string_of(Some(r))).collect();
    let (sig, refs) = match_sig(sk, ty, &refs)?;
    if !is_edge_dim(ty, &sig) {
        return None;
    }
    let e1 = sketch::by_id(sk, refs.get(1)?)?;
    let c1 = sketch::pxy(sk, e1.str("c"));
    let r1 = sketch::radius_of(sk, &e1);
    let e0 = sketch::by_id(sk, refs.first()?)?;
    let side = jv::arr(c.get("side"));
    let s0 = if sig == "RR" { side_sign(side.first()) } else { 0.0 };
    let s1 = side_sign(side.get(1));
    let r0 = if sig == "RR" { sketch::radius_of(sk, &e0) } else { 0.0 };
    let sign_of = |x: Option<&Value>| jv::as_num(x).filter(|n| *n != 0.0 && !n.is_nan());
    if sig == "LR" {
        let a = sketch::pxy(sk, e0.str("p1"));
        let b = sketch::pxy(sk, e0.str("p2"));
        let d = unit([b[0] - a[0], b[1] - a[1]], [1.0, 0.0]);
        let t = (c1[0] - a[0]) * d[0] + (c1[1] - a[1]) * d[1];
        let foot = [a[0] + t * d[0], a[1] + t * d[1]];
        let side = sign_of(c.get("sign")).unwrap_or(if sketch::signed_dist(c1, [a, b]) < 0.0 { -1.0 } else { 1.0 });
        let u = unit([foot[0] - c1[0], foot[1] - c1[1]], [side * d[1], -side * d[0]]);
        let on = [c1[0] - s1 * r1 * u[0], c1[1] - s1 * r1 * u[1]];
        let t2 = (on[0] - a[0]) * d[0] + (on[1] - a[1]) * d[1];
        return Some([[a[0] + t2 * d[0], a[1] + t2 * d[1]], on]);
    }
    let c0 = if sig == "RR" { sketch::pxy(sk, e0.str("c")) } else { sketch::pxy(sk, refs.first()?) };
    let u = if ty == "distance" {
        unit([c1[0] - c0[0], c1[1] - c0[1]], [1.0, 0.0])
    } else {
        let k = if ty == "hdistance" { 0 } else { 1 };
        let sign = sign_of(c.get("sign")).unwrap_or(if c1[k] < c0[k] { -1.0 } else { 1.0 });
        if k == 0 { [sign, 0.0] } else { [0.0, sign] }
    };
    Some([[c0[0] - s0 * r0 * u[0], c0[1] - s0 * r0 * u[1]], [c1[0] + s1 * r1 * u[0], c1[1] + s1 * r1 * u[1]]])
}
