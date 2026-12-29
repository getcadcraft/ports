//! drawing.js — the Drawing tab's linework (0.14 FX.958): line, polyline, arc, circle and rectangle as construction feature lines
//! carrying `shape`, and move, rotate and offset for what is drawn. A shape is a feature line as JSON (`{ pts: [{ x, y, z, b? }], closed,
//! shape, .. }`), so the feature-line code works on it; arcs are the feature line's own bulge (b = tan(sweep / 4), + = counter-clockwise).
//! A problem comes back as its catalog key (`dw.bad.line`, ...) or its text (`fl.offset.zero`), as the JavaScript does.

use crate::featureline::{FlatPt, feature_defaults, flatten_bulged, flatten_feature, offset_feature, read_feature};
use crate::geo::{P2, P3};
use crate::js::{self, JsMath, hypot};
use crate::massing::signed_area;
use serde_json::{Map, Value, json};

/// `SHAPES`.
pub const SHAPES: [&str; 5] = ["line", "polyline", "arc", "circle", "rect"];
/// `NEED`: the clicks that finish a shape without Enter.
pub fn need(kind: &str) -> Option<usize> {
    match kind {
        "line" | "circle" | "rect" => Some(2),
        "arc" => Some(3),
        _ => None,
    }
}
const MIN: f64 = 1e-9;

fn fin(v: Option<&Value>) -> Option<f64> {
    js::fin(v)
}
fn xy(p: &Value) -> (f64, f64) {
    (js::numf(p.get("x")), js::numf(p.get("y")))
}
fn d2(a: (f64, f64), b: (f64, f64)) -> f64 {
    hypot(b.0 - a.0, b.1 - a.1)
}
/// `zOfPt(...ps)`: the first place with a finite z gives `{ z }` (a typed elevation rides on the clicked place).
fn z_of_pt(ps: &[&Value]) -> Option<f64> {
    ps.iter().find_map(|p| fin(p.get("z")))
}
fn vtx(x: f64, y: f64, b: Option<f64>, z: Option<f64>) -> Value {
    let mut m = Map::new();
    m.insert("x".into(), js::jnum(x));
    m.insert("y".into(), js::jnum(y));
    if let Some(b) = b {
        m.insert("b".into(), js::jnum(b));
    }
    if let Some(z) = z {
        m.insert("z".into(), js::jnum(z));
    }
    Value::Object(m)
}

/// `isDrawn(f)`.
pub fn is_drawn(f: &Value) -> bool {
    f.get("shape").and_then(Value::as_str).is_some_and(|s| SHAPES.contains(&s))
}
/// `drawnShapes(state)`.
pub fn drawn_shapes(state: &Value) -> Vec<Value> {
    js::arr(state.get("features")).iter().filter(|f| is_drawn(f)).cloned().collect()
}

/// `bulgeThrough(a, m, b)` (featureline.js): the bulge of the arc through three places, 0 when they are in a line.
pub fn bulge_through(a: (f64, f64), m: (f64, f64), b: (f64, f64)) -> f64 {
    let (ax, ay, bx, by) = (m.0 - a.0, m.1 - a.1, b.0 - m.0, b.1 - m.1);
    let cr = ax * by - ay * bx;
    if cr.abs() < 1e-12 * js::max(1.0, hypot(ax, ay) * hypot(bx, by)) {
        return 0.0;
    }
    let ang = (-(ax * bx + ay * by) / (hypot(ax, ay) * hypot(bx, by))).clamp(-1.0, 1.0).jacos();
    let sweep = 2.0 * (std::f64::consts::PI - ang);
    let sign = if cr > 0.0 {
        1.0
    } else if cr < 0.0 {
        -1.0
    } else {
        cr
    };
    sign * (sweep / 4.0).jtan()
}

/// The clicked places as the shape's vertices (before z). `Err` is a language key.
fn layout(kind: &str, pts: &[Value], closed: bool) -> Result<(Vec<Value>, bool), &'static str> {
    let p: Vec<&Value> = pts.iter().filter(|p| p.is_object() && fin(p.get("x")).is_some() && fin(p.get("y")).is_some()).collect();
    match kind {
        "line" => {
            if p.len() < 2 || !(d2(xy(p[0]), xy(p[1])) > MIN) {
                return Err("dw.bad.line");
            }
            let v = |q: &Value| vtx(xy(q).0, xy(q).1, None, z_of_pt(&[q]));
            Ok((vec![v(p[0]), v(p[1])], false))
        }
        "polyline" => {
            let mut out: Vec<Value> = Vec::new();
            for q in &p {
                let keep = match out.last() {
                    None => true,
                    Some(l) => d2(xy(l), xy(q)) > MIN,
                };
                if keep {
                    out.push(vtx(xy(q).0, xy(q).1, None, z_of_pt(&[q])));
                }
            }
            let shut = closed && out.len() >= 3;
            if shut && out.first().zip(out.last()).is_some_and(|(a, b)| d2(xy(a), xy(b)) <= MIN) {
                out.pop();
            }
            if out.len() < if shut { 3 } else { 2 } {
                return Err("dw.bad.polyline");
            }
            Ok((out, shut))
        }
        "arc" => {
            if p.len() < 3 {
                return Err("dw.bad.arc");
            }
            let (a, m, b) = (p[0], p[1], p[2]);
            let bulge = bulge_through(xy(a), xy(m), xy(b));
            if bulge == 0.0 || bulge.is_nan() || !(d2(xy(a), xy(b)) > MIN) {
                return Err("dw.bad.arc");
            }
            Ok((vec![vtx(xy(a).0, xy(a).1, Some(bulge), z_of_pt(&[a])), vtx(xy(b).0, xy(b).1, None, z_of_pt(&[b]))], false))
        }
        "circle" => {
            if p.len() < 2 {
                return Err("dw.bad.circle");
            }
            let (c, e) = (xy(p[0]), xy(p[1]));
            let r = d2(c, e);
            if !(r > MIN) {
                return Err("dw.bad.circle");
            }
            let z = z_of_pt(&[p[0], p[1]]);
            Ok((vec![vtx(e.0, e.1, Some(1.0), z), vtx(2.0 * c.0 - e.0, 2.0 * c.1 - e.1, Some(1.0), z)], true))
        }
        "rect" => {
            if p.len() < 2 {
                return Err("dw.bad.rect");
            }
            let (a, b) = (xy(p[0]), xy(p[1]));
            let (x0, x1, y0, y1) = (js::min(a.0, b.0), js::max(a.0, b.0), js::min(a.1, b.1), js::max(a.1, b.1));
            if !(x1 - x0 > MIN) || !(y1 - y0 > MIN) {
                return Err("dw.bad.rect");
            }
            let z = z_of_pt(&[p[0], p[1]]);
            Ok((vec![vtx(x0, y0, None, z), vtx(x1, y0, None, z), vtx(x1, y1, None, z), vtx(x0, y1, None, z)], true))
        }
        _ => Err("dw.bad.kind"),
    }
}

/// `buildShape(kind, pts, { closed, zAt })` → `{ pts, closed }` | `{ problem }`; z from `z_at(x, y)` else 0.
pub fn build_shape(kind: &str, pts: &[Value], closed: bool, z_at: Option<&dyn Fn(f64, f64) -> Option<f64>>) -> Value {
    let (vs, shut) = match layout(kind, pts, closed) {
        Ok(l) => l,
        Err(p) => return json!({ "problem": p }),
    };
    let out: Vec<Value> = vs
        .into_iter()
        .map(|mut p| {
            if fin(p.get("z")).is_none() {
                let (x, y) = xy(&p);
                let z = z_at.and_then(|f| f(x, y)).filter(|z| z.is_finite()).unwrap_or(0.0);
                p["z"] = js::jnum(z);
            }
            p
        })
        .collect();
    json!({ "pts": out, "closed": shut })
}

fn flat(pts: &[Value], closed: bool) -> Vec<FlatPt> {
    let p3: Vec<P3> =
        pts.iter().map(|p| P3 { x: js::numf(p.get("x")), y: js::numf(p.get("y")), z: fin(p.get("z")).unwrap_or(0.0) }).collect();
    let b: Vec<f64> = pts.iter().map(|p| crate::featureline::ok_bulge(fin(p.get("b")))).collect();
    flatten_bulged(&p3, &b, closed)
}

/// `previewPath(kind, pts, cursor)` → [{ x, y }]: the pieces to draw while the shape is being placed.
pub fn preview_path(kind: &str, pts: &[Value], cursor: Option<&Value>) -> Vec<Value> {
    let mut all: Vec<Value> = pts.to_vec();
    if let Some(c) = cursor.filter(|c| js::truthy(Some(c))) {
        all.push(c.clone());
    }
    let mut used = kind;
    if kind == "arc" && all.len() == 2 {
        used = "line";
    }
    if kind == "circle" && all.len() < 2 {
        return Vec::new();
    }
    let Ok((vs, closed)) = layout(used, &all, false) else { return Vec::new() };
    let zeroed: Vec<Value> = vs
        .into_iter()
        .map(|mut p| {
            p["z"] = json!(0);
            p
        })
        .collect();
    flat(&zeroed, closed).iter().map(|p| json!({ "x": js::jnum(p.x), "y": js::jnum(p.y) })).collect()
}

/// `moveShape(f, dx, dy)` → a new feature line.
pub fn move_shape(f: &Value, dx: f64, dy: f64) -> Value {
    let mut g = f.clone();
    if let Some(ps) = g.get_mut("pts").and_then(Value::as_array_mut) {
        for p in ps {
            let (x, y) = xy(p);
            p["x"] = js::jnum(x + dx);
            p["y"] = js::jnum(y + dy);
        }
    }
    g
}
/// `rotateShape(f, cx, cy, angle)` → a new feature line (angle in radians, + = counter-clockwise).
pub fn rotate_shape(f: &Value, cx: f64, cy: f64, angle: f64) -> Value {
    let mut g = f.clone();
    let (c, s) = (angle.jcos(), angle.jsin());
    if let Some(ps) = g.get_mut("pts").and_then(Value::as_array_mut) {
        for p in ps {
            let (px, py) = xy(p);
            let (x, y) = (px - cx, py - cy);
            p["x"] = js::jnum(cx + x * c - y * s);
            p["y"] = js::jnum(cy + x * s + y * c);
        }
    }
    g
}

/// `centreOf(f)`: the middle of the shape's bounds (a circle: its centre).
pub fn centre_of(f: &Value) -> (f64, f64) {
    let (mut x0, mut x1, mut y0, mut y1) = (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
    for p in flatten_feature(&read_feature(f)) {
        x0 = js::min(x0, p.x);
        x1 = js::max(x1, p.x);
        y0 = js::min(y0, p.y);
        y1 = js::max(y1, p.y);
    }
    ((x0 + x1) / 2.0, (y0 + y1) / 2.0)
}

/// `offsetShape(f, dist, side)` → `{ f, problem }`; side 'left' | 'right' (of the direction of travel) or 'out' | 'in' (closed shapes).
pub fn offset_shape(f: &Value, dist: f64, side: &str) -> Value {
    if !dist.is_finite() || !(dist > 0.0) {
        return json!({ "f": null, "problem": crate::tr!("fl.offset.zero") });
    }
    let feat = read_feature(f);
    let mut sign = if side == "left" { -1.0 } else { 1.0 };
    if side == "out" || side == "in" {
        let ring: Vec<P2> = flatten_feature(&feat).iter().map(|p| P2 { x: p.x, y: p.y }).collect();
        let ccw = signed_area(&ring) > 0.0;
        sign = if (side == "out") == ccw { 1.0 } else { -1.0 };
    }
    match offset_feature(&feat, sign * dist, None, None) {
        (Some(r), _) => {
            let mut v = crate::js::J::j(&r);
            if let Some(s) = f.get("shape") {
                v["shape"] = s.clone();
            }
            json!({ "f": v, "problem": null })
        }
        (None, p) => json!({ "f": null, "problem": p }),
    }
}

fn closed_only(f: &Value) -> bool {
    js::truthy(f.get("closed"))
}

/// `toPadPoints(f)`: a closed shape's outline in straight pieces (arcs within 0.01), for a Pad.
pub fn to_pad_points(f: &Value) -> Option<Vec<Value>> {
    if !closed_only(f) {
        return None;
    }
    let mut p: Vec<(f64, f64)> = flatten_feature(&read_feature(f)).iter().map(|q| (q.x, q.y)).collect();
    if p.len() > 1 && p.first().zip(p.last()).is_some_and(|(a, b)| d2(*a, *b) <= MIN) {
        p.pop();
    }
    (p.len() >= 3).then(|| p.iter().map(|q| json!({ "x": js::jnum(q.0), "y": js::jnum(q.1) })).collect())
}
/// `toParcelPoints(f)`: a closed shape's corners with its arcs kept, for a Parcel.
pub fn to_parcel_points(f: &Value) -> Option<Vec<Value>> {
    if !closed_only(f) {
        return None;
    }
    Some(
        js::arr(f.get("pts"))
            .iter()
            .map(|p| match p.get("b").filter(|b| js::truthy(Some(b))) {
                Some(b) => json!({ "x": p.get("x"), "y": p.get("y"), "b": b }),
                None => json!({ "x": p.get("x"), "y": p.get("y") }),
            })
            .collect(),
    )
}
/// `toFeatureData(f, { zAt, units })`: ordinary feature-line data (new, graded as the Feature line tool's lines are) | `{ problem }`.
pub fn to_feature_data(f: &Value, z_at: Option<&dyn Fn(f64, f64) -> Option<f64>>, units: &str) -> Value {
    if js::arr(f.get("pts")).is_empty() {
        return json!({ "problem": "dw.bad.kind" });
    }
    let (use_, _, cut, fill, _) = feature_defaults(units);
    let pts: Vec<Value> = js::arr(f.get("pts"))
        .iter()
        .map(|p| {
            let (x, y) = xy(p);
            let z = z_at.and_then(|g| g(x, y)).filter(|z| z.is_finite()).or_else(|| fin(p.get("z"))).unwrap_or(0.0);
            let mut o = json!({ "x": p.get("x"), "y": p.get("y"), "z": js::jnum(z) });
            if let Some(b) = p.get("b").filter(|b| js::truthy(Some(b))) {
                o["b"] = b.clone();
            }
            o
        })
        .collect();
    json!({ "pts": pts, "closed": closed_only(f), "use": use_, "daylight": false, "cut": cut, "fill": fill })
}
