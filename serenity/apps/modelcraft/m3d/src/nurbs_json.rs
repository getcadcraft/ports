//! The patch set's JSON (`doc.js`, `curve.js`, `surface.js`, `trim.js`): untrusted values read as the JS `cleanCurve`,
//! `cleanSurface` and `cleanTrim` read them (same checks, same `nurbs.err.*` codes), and the same records written back as
//! the JSON `JSON.stringify` makes of them.

use serde_json::{Value, json};

use crate::nurbs_basis::knot_problem;
use crate::nurbs_curve::{Curve, MAX_DEG};
use crate::nurbs_surface::Surface;
use crate::nurbs_trim::{self as t, Fail, FailVar, Loop, Trim};

fn num_var(k: &'static str, x: f64) -> Vec<(&'static str, FailVar)> {
    vec![(k, FailVar::Num(x))]
}

/// `Number.isInteger(x)` on a JSON value.
pub fn int(x: &Value) -> Option<i64> {
    if let Some(i) = x.as_i64() {
        return Some(i);
    }
    let f = x.as_f64()?;
    if f.is_finite() && f == f.trunc() && f.abs() < 9.0e15 { Some(f as i64) } else { None }
}

/// A finite JSON number.
pub fn fin(x: &Value) -> Option<f64> {
    x.as_f64().filter(|v| v.is_finite())
}

fn finite3(p: &Value) -> Option<[f64; 3]> {
    let a = p.as_array()?;
    if a.len() < 2 || a.len() > 3 {
        return None;
    }
    let mut out = [0.0; 3];
    for (i, x) in a.iter().enumerate() {
        out[i] = fin(x)?;
    }
    Some(out)
}

fn knots_of(x: &Value) -> Vec<f64> {
    match x.as_array() {
        Some(a) => a.iter().map(|v| v.as_f64().unwrap_or(f64::NAN)).collect(),
        None => Vec::new(),
    }
}

/// A knot problem as the JS `knotProblem` finds it for an untrusted value (not an array = a wrong count).
fn knot_check(x: &Value, p: usize, count: usize) -> Option<&'static str> {
    if !x.is_array() {
        return Some("nurbs.err.knots_count");
    }
    knot_problem(&knots_of(x), p, count)
}

/// `cleanCurve(x, { maxCvs })` on an untrusted JSON value.
pub fn clean_curve(x: &Value, max_cvs: usize) -> Result<Curve, Fail> {
    if !x.is_object() {
        return Err(Fail::new("nurbs.err.not_curve"));
    }
    let max_deg = MAX_DEG as i64;
    let deg = match int(&x["deg"]) {
        Some(d) if (1..=max_deg).contains(&d) => d as usize,
        _ => return Err(Fail::with("nurbs.err.degree", num_var("max", MAX_DEG as f64))),
    };
    let cv = match x["cvs"].as_array() {
        Some(a) if a.len() > deg => a,
        _ => return Err(Fail::with("nurbs.err.cv_count", num_var("min", (deg + 1) as f64))),
    };
    if cv.len() > max_cvs {
        return Err(Fail::with("nurbs.err.too_many", num_var("max", max_cvs as f64)));
    }
    let mut cvs = Vec::with_capacity(cv.len());
    for p in cv {
        cvs.push(finite3(p).ok_or_else(|| Fail::new("nurbs.err.cv_value"))?);
    }
    if let Some(kp) = knot_check(&x["knots"], deg, cvs.len()) {
        return Err(Fail::new(kp));
    }
    let mut w = None;
    if !x["w"].is_null() {
        let a = match x["w"].as_array() {
            Some(a) if a.len() == cvs.len() => a,
            _ => return Err(Fail::new("nurbs.err.weights")),
        };
        let mut ws = Vec::with_capacity(a.len());
        for v in a {
            match v.as_f64() {
                Some(f) if f.is_finite() && f > 0.0 => ws.push(f),
                _ => return Err(Fail::new("nurbs.err.weights")),
            }
        }
        w = if ws.iter().all(|v| *v == 1.0) { None } else { Some(ws) };
    }
    Ok(Curve { deg, knots: knots_of(&x["knots"]), cvs, w })
}

/// `cleanSurface(x, { maxCvs })` on an untrusted JSON value.
pub fn clean_surface(x: &Value, max_cvs: usize) -> Result<Surface, Fail> {
    if !x.is_object() {
        return Err(Fail::new("nurbs.err.not_surface"));
    }
    let mut degs = [0usize; 2];
    for (k, name) in ["degU", "degV"].iter().enumerate() {
        match int(&x[*name]) {
            Some(d) if (1..=MAX_DEG as i64).contains(&d) => degs[k] = d as usize,
            _ => return Err(Fail::with("nurbs.err.degree", num_var("max", MAX_DEG as f64))),
        }
    }
    let (deg_u, deg_v) = (degs[0], degs[1]);
    let rows = match x["cvs"].as_array() {
        Some(a) if a.len() > deg_u => a,
        _ => return Err(Fail::with("nurbs.err.cv_count", num_var("min", (deg_u + 1) as f64))),
    };
    let nv = rows[0].as_array().map(|r| r.len()).unwrap_or(0);
    if nv < deg_v + 1 {
        return Err(Fail::with("nurbs.err.cv_count", num_var("min", (deg_v + 1) as f64)));
    }
    if rows.len() * nv > max_cvs {
        return Err(Fail::with("nurbs.err.too_many", num_var("max", max_cvs as f64)));
    }
    let mut cvs = Vec::with_capacity(rows.len());
    for row in rows {
        let r = match row.as_array() {
            Some(r) if r.len() == nv => r,
            _ => return Err(Fail::new("nurbs.err.cv_grid")),
        };
        let mut out = Vec::with_capacity(nv);
        for p in r {
            out.push(finite3(p).ok_or_else(|| Fail::new("nurbs.err.cv_value"))?);
        }
        cvs.push(out);
    }
    let dir = |d: &str| vec![("dir", FailVar::Text(d.to_string()))];
    if let Some(k) = knot_check(&x["knotsU"], deg_u, cvs.len()) {
        return Err(Fail::with(k, dir("u")));
    }
    if let Some(k) = knot_check(&x["knotsV"], deg_v, nv) {
        return Err(Fail::with(k, dir("v")));
    }
    let mut w = None;
    if !x["w"].is_null() {
        let a = match x["w"].as_array() {
            Some(a) if a.len() == cvs.len() => a,
            _ => return Err(Fail::new("nurbs.err.weights")),
        };
        let mut all1 = true;
        let mut ws = Vec::with_capacity(a.len());
        for row in a {
            let r = match row.as_array() {
                Some(r) if r.len() == nv => r,
                _ => return Err(Fail::new("nurbs.err.weights")),
            };
            let mut o = Vec::with_capacity(nv);
            for v in r {
                match v.as_f64() {
                    Some(f) if f.is_finite() && f > 0.0 => {
                        if f != 1.0 {
                            all1 = false;
                        }
                        o.push(f);
                    }
                    _ => return Err(Fail::new("nurbs.err.weights")),
                }
            }
            ws.push(o);
        }
        if !all1 {
            w = Some(ws);
        }
    }
    Ok(Surface { deg_u, deg_v, knots_u: knots_of(&x["knotsU"]), knots_v: knots_of(&x["knotsV"]), cvs, w })
}

fn loop_in(x: &Value) -> Result<Option<Vec<[f64; 2]>>, Fail> {
    let Some(a) = x.as_array() else { return Ok(None) };
    let mut out = Vec::with_capacity(a.len());
    for p in a {
        let q = p.as_array().filter(|q| q.len() >= 2);
        match q.and_then(|q| Some([fin(&q[0])?, fin(&q[1])?])) {
            Some(uv) => out.push(uv),
            None => return Err(Fail::new("nurbs.err.trim_loop")),
        }
    }
    Ok(Some(out))
}

/// `cleanTrim(x, s)` on an untrusted JSON value (`null` = untrimmed).
pub fn clean_trim(x: &Value, sf: &Surface) -> Result<Option<Trim>, Fail> {
    if x.is_null() {
        return Ok(None);
    }
    if !x.is_object() {
        return Err(Fail::new("nurbs.err.trim_loop"));
    }
    let outer = if x["outer"].is_null() { None } else { loop_in(&x["outer"])? };
    let mut holes: Vec<Vec<[f64; 2]>> = Vec::new();
    if let Some(hs) = x["holes"].as_array() {
        for h in hs.iter().take(t::MAX_LOOPS) {
            if let Some(l) = loop_in(h)? {
                holes.push(l);
            }
        }
    }
    t::clean_trim(outer.as_deref(), Some(&holes), sf)
}

fn p3(p: &[f64; 3]) -> Value {
    json!([p[0], p[1], p[2]])
}

/// A curve as JSON, in the key order the JS records have.
pub fn curve_json(cv: &Curve) -> Value {
    json!({ "deg": cv.deg, "knots": cv.knots, "cvs": cv.cvs.iter().map(p3).collect::<Vec<_>>(), "w": cv.w })
}

/// A surface as JSON.
pub fn surface_json(sf: &Surface) -> Value {
    json!({ "degU": sf.deg_u, "degV": sf.deg_v, "knotsU": sf.knots_u, "knotsV": sf.knots_v,
            "cvs": sf.cvs.iter().map(|r| Value::Array(r.iter().map(p3).collect())).collect::<Vec<_>>(), "w": sf.w })
}

fn loop_json(l: &Loop) -> Value {
    Value::Array(l.iter().map(|p| json!([p[0], p[1]])).collect())
}

/// A trim as JSON: `{ outer, holes }`.
pub fn trim_json(tr: &Trim) -> Value {
    json!({ "outer": tr.outer.as_ref().map(loop_json), "holes": tr.holes.iter().map(loop_json).collect::<Vec<_>>() })
}
