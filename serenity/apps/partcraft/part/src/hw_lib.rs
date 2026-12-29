//! The helpers `installHardwareMesh` hands the hardware builders (hardware-mesh.js `FEATURES.hardware`): facets per turn, circles, cross-sections made
//! positive, extrusions, boxes and cylinders along each axis. One place so that every builder (`cable_parts_mesh`, `fanplate_mesh`, `slotpeg_mesh` ...)
//! cuts the same facets.

use crate::js;
use cc_manifold::{CrossSection, FillRule, Manifold, Retain};
use std::rc::Rc;

pub type P2 = [f64; 2];

/// The overshoot of a cutter past a face (`E`).
pub const E: f64 = 1e-3;

/// The helpers of one build: `res` facets per full turn.
#[derive(Clone)]
pub struct Lib {
    pub res: usize,
    pub e: f64,
    /// The JS keeps every solid it makes until the feature is built; so does this (see `cc_manifold::Retain`).
    _keep: Rc<Retain>,
}

impl Lib {
    /// `res = max(8, min(720, round(ctx.part.resolution || 64)))`.
    pub fn new(resolution: f64) -> Lib {
        let r = if resolution.is_nan() || resolution == 0.0 { 64.0 } else { resolution };
        Lib { res: js::max(8.0, js::min(720.0, js::round(r))) as usize, e: E, _keep: Rc::new(Retain::new()) }
    }
    /// `circle(r)`: a facet circle with its vertices on the true circle.
    pub fn circle(&self, r: f64) -> Vec<P2> {
        let n = self.res as f64;
        (0..self.res)
            .map(|i| [r * js::cos(2.0 * std::f64::consts::PI * i as f64 / n), r * js::sin(2.0 * std::f64::consts::PI * i as f64 / n)])
            .collect()
    }
    /// `poly(loops)`: a cross-section of closed loops (positive fill).
    pub fn poly(&self, loops: &[Vec<P2>]) -> CrossSection {
        CrossSection::new(loops, FillRule::Positive)
    }
    /// `up(cs, h, z)`: the cross-section pushed `h` up from `z`.
    pub fn up(&self, cs: &CrossSection, h: f64, z: f64) -> Manifold {
        extrude(cs, h).translate([0.0, 0.0, z])
    }
    /// `union(list)`: one solid of all (the one itself when there is one).
    pub fn union(&self, list: Vec<Manifold>) -> Manifold {
        if list.len() == 1 { list.into_iter().next().unwrap_or_default() } else { Manifold::union(&list) }
    }
    /// `cylZ(r, h, z)`.
    pub fn cyl_z(&self, r: f64, h: f64, z: f64) -> Manifold {
        self.up(&self.poly(&[self.circle(r)]), h, z)
    }
    /// `cylX(r, x0, x1, y, z)`: a cylinder along x from x0 to x1, axis at (y, z).
    pub fn cyl_x(&self, r: f64, x0: f64, x1: f64, y: f64, z: f64) -> Manifold {
        extrude(&self.poly(&[self.circle(r)]), x1 - x0).rotate(0.0, 90.0, 0.0).translate([x0, y, z])
    }
    /// `cylY(r, y0, y1, x, z)`: a cylinder along y from y0 to y1, axis at (x, z).
    pub fn cyl_y(&self, r: f64, y0: f64, y1: f64, x: f64, z: f64) -> Manifold {
        extrude(&self.poly(&[self.circle(r)]), y1 - y0).rotate(-90.0, 0.0, 0.0).translate([x, y0, z])
    }
    /// `along(cs, len)`: a section drawn in (y, z), pushed along x, centred.
    pub fn along(&self, cs: &CrossSection, len: f64) -> Manifold {
        extrude(cs, len).rotate(90.0, 0.0, 90.0).translate([-len / 2.0, 0.0, 0.0])
    }
    /// `box(x0, y0, z0, x1, y1, z1)`: a box from its lower corner.
    pub fn bx(&self, x0: f64, y0: f64, z0: f64, x1: f64, y1: f64, z1: f64) -> Manifold {
        Manifold::cube([x1 - x0, y1 - y0, z1 - z0], false).translate([x0, y0, z0])
    }
}

/// `cs.extrude(h)`.
pub fn extrude(cs: &CrossSection, h: f64) -> Manifold {
    Manifold::extrude(&cs.to_polygons(), h, 0, 0.0, [1.0, 1.0])
}

/// The signed area (shoelace) of a loop.
pub fn shoelace(p: &[P2]) -> f64 {
    let mut s = 0.0;
    for i in 0..p.len() {
        let (a, b) = (p[i], p[(i + 1) % p.len()]);
        s += a[0] * b[1] - b[0] * a[1];
    }
    s / 2.0
}

/// A message of the catalog with the values of a JSON object (`t(key, vars)`), for a refusal that carries its values as JSON.
pub fn say_json(say: crate::seatpad_mesh::Say, key: &str, vars: &serde_json::Value) -> String {
    use crate::i18n::F;
    let owned: Vec<(String, F)> = vars
        .as_object()
        .map(|o| {
            o.iter()
                .map(|(k, x)| {
                    let f = match x.as_f64() {
                        Some(n) if x.is_number() => F::N(n),
                        _ => F::S(crate::js::string_of(Some(x))),
                    };
                    (k.clone(), f)
                })
                .collect()
        })
        .unwrap_or_default();
    let refs: Vec<(&str, F)> = owned.iter().map(|(k, f)| (k.as_str(), f.clone())).collect();
    say(key, &refs)
}
