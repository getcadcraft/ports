//! `rotate.js` — turn a markup by any angle (WB.2). Positive degrees turn counter-clockwise as the sheet is seen (a sheet's own
//! `/Rotate` never changes that).
//!
//! `rotate_patch(m, deg, center)` → a patch for `store.update()`, or none when this kind cannot be turned.
//! `turnable(m)` → `pts` | `box` | `orbit` | none:
//!   `pts`   every point turns about the centre (lines, arrows, polygons, areas with their cut-outs, clouds, counts, …);
//!   `box`   a box shape (rectangle, ellipse, cloud box): a quarter turn swaps its sides and stays what it is; any other angle
//!           makes it its outline (rectangle → polygon, ellipse → 48-sided polygon, cloud box → cloud), same style;
//!   `orbit` text, stamps, pictures, legends, callouts: they read upright, so they only move round the centre.
//! `rotate_center(list)` → the middle of the box round everything in the list.

use crate::js::{JsMath, round};
use crate::model::{Markup, P, rough_box};
use serde_json::{Map, Value, json};

const PTS_TYPES: [&str; 14] =
    ["pen", "highlight", "line", "arrow", "arc", "angle", "measure", "polyline", "polygon", "cloud", "area", "count", "space", "note"];
const BOX_TYPES: [&str; 3] = ["rect", "ellipse", "cloudrect"];
const ORBIT_TYPES: [&str; 5] = ["text", "stamp", "image", "legend", "callout"];

fn r4(v: f64) -> f64 {
    round(v * 1e4) / 1e4
}

/// `turnable(m)`: how this markup turns, or none (locked, or it has nothing to turn).
pub fn turnable(m: &Markup) -> Option<&'static str> {
    if m.locked {
        return None;
    }
    let k = m.kind.as_str();
    if PTS_TYPES.contains(&k) && !m.pts().is_empty() {
        return Some("pts");
    }
    if BOX_TYPES.contains(&k) && m.rect.is_some() {
        return Some("box");
    }
    if ORBIT_TYPES.contains(&k) && m.rect.is_some() {
        return Some("orbit");
    }
    None
}

/// `rotateCenter(list)`: the middle of the box round everything in the list; `[0, 0]` when nothing has one.
pub fn rotate_center(list: &[&Markup]) -> [f64; 2] {
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for m in list {
        let Some(b) = rough_box(m) else { continue };
        x0 = x0.min(b[0]);
        y0 = y0.min(b[1]);
        x1 = x1.max(b[2]);
        y1 = y1.max(b[3]);
    }
    if x0.is_finite() { [(x0 + x1) / 2.0, (y0 + y1) / 2.0] } else { [0.0, 0.0] }
}

/// `turnPt(p, c, cos, sin)`: a point turned about `c`, to four decimals.
pub fn turn_pt(p: P, c: P, cos: f64, sin: f64) -> P {
    [r4(c[0] + (p[0] - c[0]) * cos - (p[1] - c[1]) * sin), r4(c[1] + (p[0] - c[0]) * sin + (p[1] - c[1]) * cos)]
}

fn pts_json(l: &[P]) -> Value {
    Value::Array(l.iter().map(|p| json!([p[0], p[1]])).collect())
}
fn rect_json(mid: P, w: f64, h: f64) -> Value {
    json!([r4(mid[0] - w / 2.0), r4(mid[1] - h / 2.0), r4(mid[0] + w / 2.0), r4(mid[1] + h / 2.0)])
}

/// `rotatePatch(m, deg, center)`: a patch for `store.update()` (an object with `pts`, `holes`, `rect` and/or `type`), or none
/// when this kind cannot be turned or `deg` is not a finite number.
pub fn rotate_patch(m: &Markup, deg: f64, center: Option<P>) -> Option<Value> {
    let kind = turnable(m)?;
    if !deg.is_finite() {
        return None;
    }
    let a = (deg * std::f64::consts::PI) / 180.0;
    let rem = ((deg % 90.0) + 90.0) % 90.0;
    let quarter = rem.abs() < 1e-9 || (rem - 90.0).abs() < 1e-9;
    // exact for quarter turns (no 1e-16 left over in the points)
    let q = ((round(deg / 90.0) % 4.0) + 4.0) % 4.0;
    let qi = q as usize;
    let (cos, sin) = if quarter {
        ([1.0, 0.0, -1.0, 0.0].get(qi).copied().unwrap_or(1.0), [0.0, 1.0, 0.0, -1.0].get(qi).copied().unwrap_or(0.0))
    } else {
        (JsMath::jcos(a), JsMath::jsin(a))
    };
    let c = center.unwrap_or_else(|| rotate_center(&[m]));
    let turn = |p: P| turn_pt(p, c, cos, sin);
    let mut patch = Map::new();
    if kind == "pts" {
        let pts: Vec<P> = m.pts().iter().map(|p| turn(*p)).collect();
        patch.insert("pts".into(), pts_json(&pts));
        if m.kind == "area"
            && let Some(h) = m.holes.as_ref().filter(|h| !h.is_empty())
        {
            patch.insert(
                "holes".into(),
                Value::Array(h.iter().map(|r| pts_json(&r.iter().map(|p| turn(*p)).collect::<Vec<_>>())).collect()),
            );
        }
        return Some(Value::Object(patch));
    }
    let [x0, y0, x1, y1] = m.rect?;
    if kind == "orbit" {
        let mid = turn([(x0 + x1) / 2.0, (y0 + y1) / 2.0]);
        patch.insert("rect".into(), rect_json(mid, x1 - x0, y1 - y0));
        if !m.pts().is_empty() {
            // a callout's tip and knee go round too
            patch.insert("pts".into(), pts_json(&m.pts().iter().map(|p| turn(*p)).collect::<Vec<_>>()));
        }
        return Some(Value::Object(patch));
    }
    if quarter {
        // a box turned by a quarter: the same shape, its middle moved, its sides swapped for an odd count
        let mid = turn([(x0 + x1) / 2.0, (y0 + y1) / 2.0]);
        let (w, h) = if qi % 2 == 1 { (y1 - y0, x1 - x0) } else { (x1 - x0, y1 - y0) };
        patch.insert("rect".into(), rect_json(mid, w, h));
        return Some(Value::Object(patch));
    }
    if m.kind == "ellipse" {
        let (cx, cy, rx, ry, n) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0, (x1 - x0) / 2.0, (y1 - y0) / 2.0, 48usize);
        let ring: Vec<P> = (0..n)
            .map(|i| {
                let t = (2.0 * std::f64::consts::PI * i as f64) / n as f64;
                turn([cx + rx * JsMath::jcos(t), cy + ry * JsMath::jsin(t)])
            })
            .collect();
        patch.insert("type".into(), json!("polygon"));
        patch.insert("rect".into(), Value::Null);
        patch.insert("pts".into(), pts_json(&ring));
        return Some(Value::Object(patch));
    }
    let corners: Vec<P> = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]].iter().map(|p| turn(*p)).collect();
    patch.insert("type".into(), json!(if m.kind == "rect" { "polygon" } else { "cloud" }));
    patch.insert("rect".into(), Value::Null);
    patch.insert("pts".into(), pts_json(&corners));
    Some(Value::Object(patch))
}
