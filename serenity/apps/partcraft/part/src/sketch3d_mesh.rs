//! sketch3d-mesh.js (0.17.0): Sweep and Pipe along a 3D sketch on the mesh engine. The pure parts: which Sweeps and Pipes the
//! engine builds (`meshPathFeature`), the sketch a path item names (`sketch3dOf`), and the stations (a point and a unit
//! tangent each) along a chain of segments (`stationsOf`). `carrySolid` and `installSketch3dMesh` run on manifold-3d and
//! `linkedSegment` needs `arcOnCircle` and `curveThrough`, which are not ported in this tree.

use crate::i18n::{F, t};
use crate::js;
use crate::vec::{V3, add, cross, dot, len, mul, norm, sub};
use cc_m3d::nurbs_curve::{self as crv, Curve};
use cc_manifold::{CrossSection, FillRule, Manifold, Mesh};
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

/// `carrySolid({ M, T, fail }, st, loops, N0, lift)`: the outline `loops` (even-odd, in the frame's own axes) carried along the stations with rotation-minimizing
/// frames, as one solid with face ids 0 the sides, 1 the start, 2 the end. `lift(a, b)` moves a point of the first layer along the tangent. → the solid and its
/// original id. A path that turns tighter than the outline is wide, or a mesh that does not close, is refused in words (`Err`).
pub fn carry_solid(st: &[Station], loops: &[Vec<[f64; 2]>], n0: V3, lift: &dyn Fn(f64, f64) -> f64) -> Result<(Manifold, i32), String> {
    let n = st.len();
    let mut frames: Vec<V3> = vec![n0];
    for i in 1..n {
        let (a, b) = (st[i - 1].t, st[i].t);
        let axis = cross(a, b);
        let (s, c) = (len(axis), dot(a, b));
        let v = frames[i - 1];
        let mut w = v;
        if s > 1e-12 {
            let u = mul(axis, 1.0 / s);
            let ang = js::atan2(s, c);
            w = add(add(mul(v, js::cos(ang)), mul(cross(u, v), js::sin(ang))), mul(u, dot(u, v) * (1.0 - js::cos(ang))));
        }
        frames.push(norm(sub(w, mul(b, dot(w, b)))));
    }
    let cs = CrossSection::new(loops, FillRule::EvenOdd);
    let prism = Manifold::extrude(&cs.to_polygons(), n as f64 - 1.0, n as i32 - 2, 0.0, [1.0, 1.0]);
    let mesh = prism.get_mesh();
    let np = (mesh.num_prop as usize).max(1);
    let p = &mesh.vert_properties;
    let i_ = &mesh.tri_verts;
    let count = p.len() / np;
    let mut pos: Vec<f32> = vec![0.0; count * 3];
    let mut layer: Vec<usize> = vec![0; count];
    let at = |k: usize| f64::from(p.get(k).copied().unwrap_or(0.0));
    for vtx in 0..count {
        let (a, b) = (at(vtx * np), at(vtx * np + 1));
        let li = js::round(at(vtx * np + 2));
        let i = if li >= 0.0 { (li as usize).min(n.saturating_sub(1)) } else { 0 };
        let (tt, nn) = (st[i].t, frames[i]);
        let bb = cross(tt, nn);
        let c = if i == 0 { lift(a, b) } else { 0.0 };
        layer[vtx] = i;
        let q = add(add(st[i].p, mul(nn, a)), add(mul(bb, b), mul(tt, c)));
        for k in 0..3 {
            pos[vtx * 3 + k] = q[k] as f32;
        }
    }
    let nt = i_.len() / 3;
    let mut face_id: Vec<u32> = vec![0; nt];
    let posv = |x: usize| -> V3 { [f64::from(pos[x * 3]), f64::from(pos[x * 3 + 1]), f64::from(pos[x * 3 + 2])] };
    for k in 0..nt {
        let v = [i_[k * 3] as usize, i_[k * 3 + 1] as usize, i_[k * 3 + 2] as usize];
        face_id[k] = if v.iter().all(|x| layer[*x] == 0) {
            1
        } else if v.iter().all(|x| layer[*x] == n - 1) {
            2
        } else {
            0
        };
        if face_id[k] == 0 {
            for &x in &v {
                let i = layer[x];
                for &y in &v {
                    if layer[y] == i + 1 && i + 1 < n {
                        let back = dot(sub(posv(y), posv(x)), st[i].t) < -1e-6 * len(sub(st[i + 1].p, st[i].p));
                        let same = js::abs(at(x * np) - at(y * np)) + js::abs(at(x * np + 1) - at(y * np + 1)) < 1e-9;
                        if back && same {
                            return Err(t("s3d.sweep.tight", &[]));
                        }
                    }
                }
            }
        }
    }
    let out = Mesh { num_prop: 3, vert_properties: pos, tri_verts: i_.clone(), face_id, ..Mesh::default() };
    let not_solid = || t("sweep.helix.err.not_solid", &[]);
    let m = Manifold::from_mesh(&out).map_err(|_| not_solid())?;
    if m.status() != cc_manifold::Status::NoError || m.is_empty() {
        return Err(not_solid());
    }
    let oid = m.get_mesh().run_original_id.first().map_or(-1, |&x| x.cast_signed());
    Ok((m, oid))
}
