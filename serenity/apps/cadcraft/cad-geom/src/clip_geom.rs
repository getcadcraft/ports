//! clip-geom.js (CadCraft 0.17.0, VX.6): the outline of a clipping mask's shape. A shape is any closed object: circle, closed
//! polyline (arcs in short pieces), closed ellipse, closed spline, and a hatch (each of its loops). A mask can have several
//! shape objects: the clip is their union. (The JavaScript caches per object; here every call works it out again.)

use cc_cad::entity::{Entity, Geo};
use cc_geom::P2;

use crate::edit::path_of;
use crate::geom::{TAU, ellipse_points};
use crate::jsmath::JsMath;
use crate::spline;
use crate::vectorfx::normalize_loops;

fn ring(pts: &[P2]) -> Vec<f64> {
    pts.iter().flat_map(|p| [p.x, p.y]).collect()
}
/// `shapeLoops(e)`: one object's rings, drawing units; None when it is no shape.
pub fn shape_loops(e: &Entity) -> Option<Vec<Vec<f64>>> {
    match &e.geo {
        Geo::Circle(c) if c.r > 0.0 => {
            let mut l = Vec::with_capacity(384);
            for i in 0..192 {
                let a = (f64::from(i) / 192.0) * TAU;
                l.push(c.cx + c.r * a.jcos());
                l.push(c.cy + c.r * a.jsin());
            }
            Some(vec![l])
        }
        Geo::Poly(p) if p.is_closed() && p.pts.len() >= 2 => {
            let (pts, _) = path_of(e)?;
            (pts.len() >= 3).then(|| vec![ring(&pts)])
        }
        Geo::Ellipse(el) if el.t1 - el.t0 >= TAU - 1e-9 => {
            let mut p = ellipse_points(e, 192.0);
            p.pop();
            (p.len() >= 3).then(|| vec![ring(&p)])
        }
        Geo::Other if e.get("type").and_then(serde_json::Value::as_str) == Some("spline") || is_spline(e) => {
            let o = e.to_obj();
            if !cc_cad::js::truthy(o.get("closed")) || !spline::valid(&o) {
                return None;
            }
            let pts = spline::polyline(&o, 24.0);
            (pts.len() >= 3).then(|| vec![ring(&pts)])
        }
        Geo::Hatch(h) => {
            let ls: Vec<Vec<f64>> = h.loops.iter().filter(|l| l.len() >= 6).cloned().collect();
            (!ls.is_empty()).then_some(ls)
        }
        _ => None,
    }
}
fn is_spline(e: &Entity) -> bool {
    e.to_obj().get("type").and_then(serde_json::Value::as_str) == Some("spline")
}
/// `isShapeable(e)`.
pub fn is_shapeable(e: &Entity) -> bool {
    shape_loops(e).is_some()
}
/// `clipLoopsOf(shapes)`: the normalized rings of all the shapes.
pub fn clip_loops_of(shapes: &[&Entity]) -> Vec<Vec<f64>> {
    let per: Vec<Vec<Vec<f64>>> = shapes.iter().filter_map(|s| shape_loops(s)).collect();
    normalize_loops(&per)
}
