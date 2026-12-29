//! part-free.js (0.17.0) — the exact record of a free-form face of a linked body (0.16 MW.1508). Records are surfaces.js's
//! (bspline, revolution, extrusion). The exact builder writes them on a face itself (`face.surf`); the default builder keeps the
//! corners of the curve a side was turned or swept from (`face.free`), and the record is made from those.

use crate::surfaces::{Projector, read_surface};
use crate::vec::{self as v, V3};
use crate::{js, jv};
use serde_json::{Value, json};

pub const FREE_TYPES: [&str; 3] = ["bspline", "revolution", "extrusion"];

fn p3(v: &Value) -> V3 {
    let a = jv::arr(Some(v));
    let g = |i: usize| jv::as_num(a.get(i)).unwrap_or(f64::NAN);
    [g(0), g(1), g(2)]
}
fn unit(a: V3) -> V3 {
    let l = v::len(a);
    v::mul(a, 1.0 / if l == 0.0 || l.is_nan() { 1.0 } else { l })
}

/// `curveThrough(pts)`: a smooth curve through points, as cubic pieces (one knot interval per pair of points).
pub fn curve_through(pts: &[V3]) -> Option<Value> {
    if pts.len() < 2 {
        return None;
    }
    let n = pts.len() - 1;
    if n == 1 {
        let mut p = pts[0].to_vec();
        p.extend_from_slice(&pts[1]);
        return Some(json!({"kind": "nurbs", "deg": 1, "k": [0, 0, 1, 1], "P": jv::nums(&p), "W": null}));
    }
    let closed = v::len(v::sub(pts[0], pts[n])) < 1e-9;
    let tan = |i: usize| -> V3 {
        if closed && (i == 0 || i == n) {
            return v::mul(v::sub(pts[1], pts[n - 1]), 0.5);
        }
        if i == 0 {
            return v::mul(v::add(v::add(v::mul(pts[0], -3.0), v::mul(pts[1], 4.0)), v::mul(pts[2], -1.0)), 0.5);
        }
        if i == n {
            return v::mul(v::add(v::add(v::mul(pts[n], 3.0), v::mul(pts[n - 1], -4.0)), pts[n - 2]), 0.5);
        }
        v::mul(v::sub(pts[i + 1], pts[i - 1]), 0.5)
    };
    let mut p: Vec<f64> = pts[0].to_vec();
    let mut k: Vec<f64> = vec![0.0; 4];
    for i in 0..n {
        p.extend_from_slice(&v::add(pts[i], v::mul(tan(i), 1.0 / 3.0)));
        p.extend_from_slice(&v::sub(pts[i + 1], v::mul(tan(i + 1), 1.0 / 3.0)));
        p.extend_from_slice(&pts[i + 1]);
        let kk = (i + 1) as f64;
        k.extend_from_slice(&[kk, kk, kk]);
    }
    k.push(n as f64);
    Some(json!({"kind": "nurbs", "deg": 3, "k": jv::nums(&k), "P": jv::nums(&p), "W": null}))
}

/// `thin(pts, max)`: every `step`th point, so that a finely sampled curve stays a small record.
fn thin(pts: &[Value], max: usize) -> Vec<Value> {
    if pts.len() <= max {
        return pts.to_vec();
    }
    (0..max)
        .map(|i| pts.get(js::round(i as f64 * (pts.len() - 1) as f64 / (max - 1) as f64) as usize).cloned().unwrap_or(Value::Null))
        .collect()
}

fn is_free(t: Option<&str>) -> bool {
    t.is_some_and(|t| FREE_TYPES.contains(&t))
}

/// `recordOfFace(face, corners)`: the free-form record of a face or None; `corners`: the face's triangle corners.
pub fn record_of_face(face: &Value, corners: &[V3]) -> Option<Value> {
    if let Some(s) = face.get("surf").filter(|s| s.is_object()) {
        if is_free(s.get("type").and_then(Value::as_str)) {
            return read_record(s);
        }
    }
    let f = face.get("free").filter(|f| jv::truthy(Some(f)))?;
    let fpts = jv::arr(f.get("pts"));
    if fpts.len() < 2 || corners.is_empty() {
        return None;
    }
    let tp = |p: &Value| -> (f64, f64) {
        let a = jv::arr(Some(p));
        (jv::as_num(a.first()).unwrap_or(f64::NAN), jv::as_num(a.get(1)).unwrap_or(f64::NAN))
    };
    if jv::is_str(f.get("kind"), "revolved") {
        let o = p3(&f["axis"]["o"]);
        let d = unit(p3(&f["axis"]["d"]));
        let x = unit(v::cross(d, if d[0].abs() < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] }));
        let sampled: Vec<V3> = thin(fpts, 400)
            .iter()
            .map(|p| {
                let (rho, h) = tp(p);
                v::add(o, v::add(v::mul(d, h), v::mul(x, rho)))
            })
            .collect();
        let curve = curve_through(&sampled)?;
        let k = jv::arr(curve.get("k"));
        let (k0, k1) = (k.first().cloned().unwrap_or(Value::Null), k.last().cloned().unwrap_or(Value::Null));
        return read_record(
            &json!({"type": "revolution", "o": jv::pt3(o), "d": jv::pt3(d), "curve": curve, "range": [0, jv::num(2.0 * std::f64::consts::PI), k0, k1]}),
        );
    }
    let o = p3(&f["o"]);
    let ex = unit(p3(&f["x"]));
    let ey = unit(p3(&f["y"]));
    let d = unit(v::cross(ex, ey));
    let sampled: Vec<V3> = thin(fpts, 400)
        .iter()
        .map(|p| {
            let (u, w) = tp(p);
            v::add(o, v::add(v::mul(ex, u), v::mul(ey, w)))
        })
        .collect();
    let curve = curve_through(&sampled)?;
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for p in corners {
        let vv = v::dot(v::sub(*p, o), d);
        lo = js::min(lo, vv);
        hi = js::max(hi, vv);
    }
    let k = jv::arr(curve.get("k"));
    let (k0, k1) = (k.first().cloned().unwrap_or(Value::Null), k.last().cloned().unwrap_or(Value::Null));
    read_record(&json!({"type": "extrusion", "d": jv::pt3(d), "curve": curve, "range": [k0, k1, jv::num(lo), jv::num(hi)]}))
}

/// `fits(rec, corners, size, resolution)`: the corners lie on the record's surface, to within the sag of the part's own facets.
pub fn fits(rec: &Value, corners: &[V3], size: f64, resolution: f64) -> bool {
    let res = if resolution.is_nan() { 64.0 } else { resolution };
    let tol = 0.01 + size * (1.0 - js::cos(std::f64::consts::PI / js::max(8.0, res))) * 2.0;
    let step = js::max(1.0, (corners.len() as f64 / 60.0).floor()) as usize;
    let Some(surf) = read_surface(rec) else {
        return corners.is_empty();
    };
    let proj = Projector::new(&surf);
    let mut i = 0;
    while i < corners.len() {
        if !(proj.project(corners[i]).d <= tol) {
            return false;
        }
        i += step;
    }
    true
}

fn small(a: Option<&Value>) -> bool {
    match a {
        Some(Value::Array(xs)) => xs.iter().all(|x| x.as_f64().is_some_and(|f| f.abs() < 1e12)),
        _ => true,
    }
}
fn plain(a: Option<&Value>) -> Value {
    match a {
        Some(Value::Array(xs)) => Value::Array(xs.iter().map(|x| jv::num(x.as_f64().unwrap_or(f64::NAN))).collect()),
        _ => Value::Null,
    }
}

/// `readRecord(x)`: a checked copy of a free-form record, or None (untrusted input).
pub fn read_record(x: &Value) -> Option<Value> {
    if !x.is_object() || !is_free(x.get("type").and_then(Value::as_str)) || read_surface(x).is_none() {
        return None;
    }
    let c = x.get("curve").filter(|c| jv::truthy(Some(c)));
    if let Some(c) = c {
        if !["P", "k", "W", "o", "d", "c", "x", "y"].iter().all(|k| small(c.get(k))) {
            return None;
        }
    }
    if !["P", "W", "uk", "vk", "o", "d", "range"].iter().all(|k| small(x.get(k))) {
        return None;
    }
    let ty = x["type"].as_str().unwrap_or("");
    if ty == "bspline" {
        return Some(
            json!({"type": "bspline", "ud": x.get("ud"), "vd": x.get("vd"), "nu": x.get("nu"), "nv": x.get("nv"), "uk": plain(x.get("uk")), "vk": plain(x.get("vk")), "P": plain(x.get("P")),
            "W": if jv::truthy(x.get("W")) { plain(x.get("W")) } else { Value::Null }, "range": plain(x.get("range"))}),
        );
    }
    let c = c?;
    let kind = c.get("kind").and_then(Value::as_str).unwrap_or("");
    let curve = if kind == "nurbs" {
        json!({"kind": "nurbs", "deg": c.get("deg"), "k": plain(c.get("k")), "P": plain(c.get("P")), "W": if jv::truthy(c.get("W")) { plain(c.get("W")) } else { Value::Null }})
    } else if kind == "line" {
        json!({"kind": "line", "o": plain(c.get("o")), "d": plain(c.get("d"))})
    } else {
        let mut o = json!({"kind": kind, "c": plain(c.get("c")), "x": plain(c.get("x")), "y": plain(c.get("y"))});
        if kind == "circle" {
            jv::set(&mut o, "r", c.get("r").cloned().unwrap_or(Value::Null));
        } else {
            jv::set(&mut o, "a", c.get("a").cloned().unwrap_or(Value::Null));
            jv::set(&mut o, "b", c.get("b").cloned().unwrap_or(Value::Null));
        }
        o
    };
    Some(if ty == "revolution" {
        json!({"type": "revolution", "o": plain(x.get("o")), "d": plain(x.get("d")), "curve": curve, "range": plain(x.get("range"))})
    } else {
        json!({"type": "extrusion", "d": plain(x.get("d")), "curve": curve, "range": plain(x.get("range"))})
    })
}

/// `middle(record)` → `(c, size)`: where a record sits, for matching faces across an Update.
pub fn middle(r: &Value) -> (V3, f64) {
    let ty = r.get("type").and_then(Value::as_str).unwrap_or("");
    let pts: &[Value] = if ty == "bspline" {
        jv::arr(r.get("P"))
    } else {
        let c = r.get("curve").unwrap_or(&Value::Null);
        match c.get("kind").and_then(Value::as_str) {
            Some("nurbs") => jv::arr(c.get("P")),
            Some("line") => jv::arr(c.get("o")),
            _ => jv::arr(c.get("c")),
        }
    };
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for (i, x) in pts.iter().enumerate() {
        let f = jv::as_num(Some(x)).unwrap_or(f64::NAN);
        lo[i % 3] = js::min(lo[i % 3], f);
        hi[i % 3] = js::max(hi[i % 3], f);
    }
    let c = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0, (lo[2] + hi[2]) / 2.0];
    let size = v::len(v::sub(hi, lo));
    let ro = p3(r.get("o").unwrap_or(&Value::Null));
    let rd = p3(r.get("d").unwrap_or(&Value::Null));
    match ty {
        "revolution" => {
            let q = v::sub(c, ro);
            let h = v::dot(q, rd);
            (v::add(ro, v::mul(rd, h)), size + v::len(v::sub(q, v::mul(rd, h))))
        }
        "extrusion" => {
            let rg = jv::arr(r.get("range"));
            let (r2, r3) = (jv::as_num(rg.get(2)).unwrap_or(f64::NAN), jv::as_num(rg.get(3)).unwrap_or(f64::NAN));
            (v::add(c, v::mul(rd, (r2 + r3) / 2.0)), size + (r3 - r2).abs())
        }
        _ => (c, size),
    }
}
