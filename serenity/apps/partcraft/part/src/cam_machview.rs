//! cam-machview.js (0.17.0): the machine's table and travel box as a picture (DOM-free): [`machine_shapes`]. All in the work
//! frame; `place` is the machine point of the work origin per axis ([`crate::cam_machcheck::machine_place`]). A lathe, or no
//! machine: None.

use crate::js;
use crate::jv;
use serde_json::Value;

type V3 = [f64; 3];

fn vec3(v: Option<&Value>) -> Option<V3> {
    let a = v?.as_array()?;
    if a.len() != 3 {
        return None;
    }
    let mut o = [0.0; 3];
    for (k, x) in a.iter().enumerate() {
        let n = x.as_f64()?;
        if !n.is_finite() {
            return None;
        }
        o[k] = n;
    }
    Some(o)
}

/// A box of the picture: what it is, its corners.
#[derive(Clone, Debug)]
pub struct Over {
    pub what: String,
    pub side: &'static str,
    pub by: f64,
}

/// The answer of [`machine_shapes`].
#[derive(Clone, Debug)]
pub struct Shapes {
    /// Table corners (8 points, flat).
    pub positions: Vec<f64>,
    pub indices: Vec<u32>,
    /// The travel box as line pairs.
    pub outline: Vec<V3>,
    /// Where the stock or a fixture overhangs the table.
    pub over: Vec<Over>,
}

/// `machineShapes(def, place, {stock, fixtures})`: the table, the travel box outline and where a box overhangs the table.
/// `stock` is `{min, max}`, `fixtures` is `[{name, min, max}]`.
pub fn machine_shapes(def: Option<&Value>, place: Option<V3>, stock: Option<&Value>, fixtures: &[Value]) -> Option<Shapes> {
    let def = def.filter(|d| jv::truthy(Some(d)))?;
    let t = vec3(def.get("travel"))?;
    if jv::s(def, "kind") == "lathe" {
        return None;
    }
    let place = place?;
    let (x0, x1, y0, y1) = (-place[0], t[0] - place[0], -place[1], t[1] - place[1]);
    let mut boxes: Vec<(String, V3, V3)> = Vec::new();
    if let Some(s) = stock.filter(|s| jv::truthy(Some(s))) {
        if let (Some(a), Some(b)) = (vec3(s.get("min")), vec3(s.get("max"))) {
            boxes.push(("stock".to_string(), a, b));
        }
    }
    for f in fixtures {
        if !jv::truthy(Some(f)) {
            continue;
        }
        if let (Some(a), Some(b)) = (vec3(f.get("min")), vec3(f.get("max"))) {
            let nm = if jv::truthy(f.get("name")) { js::str_of(f.get("name")) } else { "fixture".to_string() };
            boxes.push((nm, a, b));
        }
    }
    let top = if boxes.is_empty() { 0.0 } else { boxes.iter().fold(f64::INFINITY, |m, b| js::min(m, b.1[2])) };
    let thick = js::max(20.0, 0.04 * js::max(t[0], t[1]));
    let z0 = top - thick;
    let positions = vec![x0, y0, z0, x1, y0, z0, x1, y1, z0, x0, y1, z0, x0, y0, top, x1, y0, top, x1, y1, top, x0, y1, top];
    let indices: Vec<u32> =
        vec![0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 1, 5, 0, 5, 4, 1, 2, 6, 1, 6, 5, 2, 3, 7, 2, 7, 6, 3, 0, 4, 3, 4, 7];
    let zt = top + t[2];
    let c = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
    let mut outline: Vec<V3> = Vec::new();
    for i in 0..4 {
        let (a, b) = (c[i], c[(i + 1) % 4]);
        outline.extend([[a[0], a[1], top], [b[0], b[1], top], [a[0], a[1], zt], [b[0], b[1], zt], [a[0], a[1], top], [a[0], a[1], zt]]);
    }
    let mut over = Vec::new();
    let e = 1e-6;
    for b in &boxes {
        for (side, by) in [("X-", x0 - b.1[0]), ("X+", b.2[0] - x1), ("Y-", y0 - b.1[1]), ("Y+", b.2[1] - y1)] {
            if by > e {
                over.push(Over { what: b.0.clone(), side, by });
            }
        }
    }
    Some(Shapes { positions, indices, outline, over })
}
