//! sketch3d-mesh.js (0.17.0): Sweep and Pipe along a 3D sketch on the mesh engine. The pure parts: which Sweeps and Pipes the
//! engine builds (`meshPathFeature`), the sketch a path item names (`sketch3dOf`), and the stations (a point and a unit
//! tangent each) along a chain of segments (`stationsOf`). `carrySolid` and `installSketch3dMesh` run on manifold-3d and
//! `linkedSegment` needs `arcOnCircle` and `curveThrough`, which are not ported in this tree.

use crate::i18n::{F, t};
use crate::js;
use crate::vec::{V3, cross, dot, len, norm, sub};
use cc_m3d::nurbs_curve::{self as crv, Curve};
use serde_json::Value;

/// Radians: two pieces that turn more than this at their joint make a corner.
pub const SMOOTH: f64 = 1e-5;
/// Pieces to a span of a spline: the chord is within 1/10000 of the span of the curve.
pub const PER_SPAN: usize = 64;

fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) | Some(Value::Bool(false)) => false,
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Number(n)) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        Some(_) => true,
    }
}

fn js_string(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => "null".to_string(),
        Value::Number(n) => js::num_str(n.as_f64().unwrap_or(f64::NAN)),
        other => other.to_string(),
    }
}

/// `meshPathFeature(f, part)`: is this a Sweep or a Pipe this engine builds: its whole path is 3D sketches (or linked curves
/// of a reference body), and it asks for nothing only the exact engine does?
pub fn mesh_path_feature(f: &Value, part: &Value) -> bool {
    let ty = f.get("type").and_then(Value::as_str).unwrap_or("");
    if ty != "sweep" && ty != "pipe" {
        return false;
    }
    let features: &[Value] = part.get("features").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]);
    let path: &[Value] = f.get("path").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]);
    let id_of = |g: &Value| g.get("id").cloned();
    let all_in = !path.is_empty()
        && path.iter().all(|it| {
            if truthy(it.get("edge")) {
                let faces: &[Value] =
                    it.get("edge").and_then(|e| e.get("faces")).and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]);
                features.iter().any(|g| {
                    truthy(g.get("lref"))
                        && faces.iter().all(|n| {
                            js_string(n).starts_with(&format!("{}.", g.get("id").map(js_string).unwrap_or_else(|| "undefined".to_string())))
                        })
                })
            } else {
                features.iter().any(|g| id_of(g) == it.get("sketch").cloned() && g.get("type").and_then(Value::as_str) == Some("sketch3d"))
            }
        });
    if !all_in {
        return false;
    }
    if ty == "pipe" {
        return !truthy(f.get("bend"));
    }
    let scale_one = match f.get("scale") {
        None | Some(Value::Null) => true,
        Some(v) => v.as_f64() == Some(1.0),
    };
    let orient = f.get("orient").and_then(Value::as_str);
    !truthy(f.get("helix"))
        && !truthy(f.get("twist"))
        && scale_one
        && !truthy(f.get("taper"))
        && orient != Some("guide")
        && orient != Some("fixed")
        && orient != Some("binormal")
}

/// `sketch3dOf(ctx, it)`: the 3D sketch a path item names: the one built this run (`results[id].sketch3d`), else the
/// feature's own; `None` when the item names no 3D sketch.
pub fn sketch3d_of<'a>(features: &'a [Value], results: &'a serde_json::Map<String, Value>, it: &Value) -> Option<&'a Value> {
    let name = it.get("sketch").and_then(Value::as_str)?;
    let g = features.iter().find(|x| x.get("id").and_then(Value::as_str) == Some(name))?;
    if g.get("type").and_then(Value::as_str) != Some("sketch3d") {
        return None;
    }
    let built = results.get(name).and_then(|r| r.get("sketch3d")).filter(|v| truthy(Some(v)));
    built.or_else(|| g.get("sketch3d")).filter(|v| truthy(Some(v)))
}

/// A segment of a chain: its ends and, for a spline or an arc, the curve (turned the way the chain runs).
#[derive(Debug, Clone)]
pub struct Seg {
    pub a: V3,
    pub b: V3,
    pub curve: Option<Curve>,
}

/// A station along the chain: a point and a unit tangent.
#[derive(Debug, Clone, PartialEq)]
pub struct Station {
    pub p: V3,
    pub t: V3,
}

/// `stationsOf(order, fail)`: stations along the chain; a sharp joint is refused with its words (`Err`).
pub fn stations_of(order: &[Seg]) -> Result<Vec<Station>, String> {
    let mut out: Vec<Station> = Vec::new();
    for (i, s) in order.iter().enumerate() {
        let mut list: Vec<Station> = Vec::new();
        match &s.curve {
            None => {
                let u = norm(sub(s.b, s.a));
                list.push(Station { p: s.a, t: u });
                list.push(Station { p: s.b, t: u });
            }
            Some(c) => {
                if c.cvs.len() <= c.deg || c.knots.len() != c.cvs.len() + c.deg + 1 {
                    return Err("a curve without its poles".to_string());
                }
                let (lo, hi) = crv::domain(c);
                let mut ks: Vec<f64> = Vec::new();
                for k in c.knots.iter().filter(|k| **k >= lo && **k <= hi) {
                    if !ks.iter().any(|x| x == k) {
                        ks.push(*k);
                    }
                }
                for q in 0..ks.len().saturating_sub(1) {
                    for j in usize::from(q > 0)..=PER_SPAN {
                        let u = ks[q] + (ks[q + 1] - ks[q]) * (j as f64) / (PER_SPAN as f64);
                        let d = crv::derivs(c, u, 1);
                        let (Some(p), Some(dd)) = (d.first(), d.get(1)) else { return Err("a curve without a derivative".to_string()) };
                        list.push(Station { p: *p, t: norm(*dd) });
                    }
                }
            }
        }
        if i > 0 {
            let a = out.last().map(|x| x.t).ok_or_else(|| "no station".to_string())?;
            let b = list.first().map(|x| x.t).ok_or_else(|| "a curve without stations".to_string())?;
            if js::atan2(len(cross(a, b)), dot(a, b)) > SMOOTH {
                return Err(t("model.pipe.arc_corner", &[("n", F::N(i as f64)), ("m", F::N((i + 1) as f64))]));
            }
            list.remove(0);
        }
        out.extend(list);
    }
    Ok(out)
}
