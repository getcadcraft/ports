//! point-markers.js (0.17.0): the marker a point group's survey points are drawn with: a kind, a size in mm on paper and a
//! colour. `group.marker` (point groups): a group without one has no `marker` key, and its points keep the plain cross.
//!
//! Documented difference: `splitByMarker` keeps its last answer in a `WeakMap` keyed by the point table; here it is worked
//! out on every call.

use std::collections::HashMap;

use serde_json::Value;

use crate::js::{self, JsMath, fin, jnum, number};
use crate::point_groups::matcher;

pub const KINDS: [&str; 8] = ["cross", "x", "circle", "circle-cross", "dot", "square", "triangle", "diamond"];
pub const MIN_SIZE: f64 = 0.5;
pub const MAX_SIZE: f64 = 20.0;
pub const DEF_SIZE: f64 = 2.0;
pub const DEF_COLOR: &str = "#c00000";

/// `cleanMarker(o)`: `{ kind, size, color }` or None (untrusted: the project file, a form).
pub fn clean_marker(o: &Value) -> Option<Value> {
    let kind = o.get("kind").and_then(Value::as_str).filter(|k| KINDS.contains(k))?;
    let size = match o.get("size") {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
        Some(Value::String(s)) if !js::trim(s).is_empty() => js::str_to_number(&js::trim(s).replacen(',', ".", 1)),
        _ => f64::NAN,
    };
    let size = if size.is_finite() { js::min(MAX_SIZE, js::max(MIN_SIZE, size)) } else { DEF_SIZE };
    let color = match o.get("color").and_then(Value::as_str) {
        Some(c) if js::test(crate::re!(r"^#[0-9a-f]{6}$", i), c) => js::lower(c),
        _ => DEF_COLOR.to_string(),
    };
    Some(crate::jo! { "kind" => kind, "size" => size, "color" => color })
}

/// A marker's drawing: segments `[x0, y0, x1, y1]`, circle radii and a disc radius (0 = none), centred on the point, y up, in the
/// units of `size`.
#[derive(Clone, Debug, PartialEq)]
pub struct Shape {
    pub segs: Vec<[f64; 4]>,
    pub circles: Vec<f64>,
    pub disc: f64,
}
impl Shape {
    pub fn to_json(&self) -> Value {
        crate::jo! { "segs" => Value::Array(self.segs.iter().map(|s| Value::Array(s.iter().map(|x| jnum(*x)).collect())).collect()), "circles" => self.circles.clone(), "disc" => self.disc }
    }
}
/// `markerShape(kind, size)`: a disc is filled solid on the plan and in PDF, and written as rings to DXF and DWG.
pub fn marker_shape(kind: &str, size: f64) -> Shape {
    let r = size / 2.0;
    let (mut segs, mut circles, mut disc) = (Vec::new(), Vec::new(), 0.0);
    let ring = |pts: &[[f64; 2]], segs: &mut Vec<[f64; 4]>| {
        for (i, p) in pts.iter().enumerate() {
            let q = pts[(i + 1) % pts.len()];
            segs.push([p[0], p[1], q[0], q[1]]);
        }
    };
    let plus = |a: f64, segs: &mut Vec<[f64; 4]>| {
        segs.push([-a, 0.0, a, 0.0]);
        segs.push([0.0, -a, 0.0, a]);
    };
    match kind {
        "cross" => plus(r, &mut segs),
        "x" => {
            segs.push([-r, -r, r, r]);
            segs.push([-r, r, r, -r]);
        }
        "circle" => circles.push(r),
        "circle-cross" => {
            circles.push(r);
            plus(r, &mut segs);
        }
        "dot" => disc = r,
        "square" => ring(&[[-r, -r], [r, -r], [r, r], [-r, r]], &mut segs),
        "diamond" => ring(&[[0.0, -r], [r, 0.0], [0.0, r], [-r, 0.0]], &mut segs),
        "triangle" => {
            let h = size * 3f64.sqrt() / 2.0;
            ring(&[[-r, -h / 3.0], [r, -h / 3.0], [0.0, (2.0 * h) / 3.0]], &mut segs);
        }
        _ => {}
    }
    Shape { segs, circles, disc }
}

/// Groups that carry a valid marker, with the cleaned marker.
fn marked(groups: &[Value]) -> Vec<(&Value, Value)> {
    groups.iter().filter_map(|g| g.get("marker").and_then(clean_marker).map(|m| (g, m))).collect()
}

/// `markerOf(groups)`: `(point) -> marker | None`: the first group in list order that has a marker and holds the point.
pub fn marker_of(groups: &[Value]) -> impl Fn(&Value) -> Option<Value> {
    let list: Vec<(Box<dyn Fn(&Value) -> bool>, Value)> =
        marked(groups).into_iter().map(|(g, m)| (Box::new(matcher(g)) as Box<dyn Fn(&Value) -> bool>, m)).collect();
    move |p: &Value| list.iter().find(|(has, _)| has(p)).map(|(_, m)| m.clone())
}

/// One set of points drawn with the same marker.
#[derive(Clone, Debug)]
pub struct MarkerSet {
    pub marker: Value,
    pub x: Vec<f64>,
    pub y: Vec<f64>,
    pub z: Vec<f64>,
}
/// `splitByMarker(table, groups)`: None when no group has a marker, else `(sets, skip)`: one set for each different marker, so a
/// plan draws one path a style, never one a point; `skip` is 1 for a table row that is in a set.
pub fn split_by_marker(table: &[Value], groups: &[Value]) -> Option<(Vec<MarkerSet>, Vec<u8>)> {
    let list = marked(groups);
    if list.is_empty() {
        return None;
    }
    let gs: Vec<Value> = list.iter().map(|(g, _)| (*g).clone()).collect();
    let find = marker_of(&gs);
    let mut skip = vec![0u8; table.len()];
    let mut order: Vec<String> = Vec::new();
    let mut by_key: HashMap<String, MarkerSet> = HashMap::new();
    for (i, p) in table.iter().enumerate() {
        if let Some(m) = find(p) {
            let key = format!("{}|{}|{}", js::string_of(m.get("kind")), js::string_of(m.get("size")), js::string_of(m.get("color")));
            if !by_key.contains_key(&key) {
                order.push(key.clone());
                by_key.insert(key.clone(), MarkerSet { marker: m.clone(), x: vec![], y: vec![], z: vec![] });
            }
            if let Some(s) = by_key.get_mut(&key) {
                s.x.push(number(p.get("x")));
                s.y.push(number(p.get("y")));
                s.z.push(fin(p.get("z")).unwrap_or(0.0));
            }
            skip[i] = 1;
        }
    }
    let sets = order.iter().filter_map(|k| by_key.remove(k)).collect();
    Some((sets, skip))
}
