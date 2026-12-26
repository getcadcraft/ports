//! anim/rig-view.js — the pose tool's picking (0.7 AN.2): the bone nearest a point on screen, a direction taken back through
//! a matrix, and where a definition is placed on screen. The rest of that file draws bones on the page canvas, reads the
//! timeline's state and edits keys through the page's tools, and is not ported (see the ledger).

use crate::model::Model;
use crate::vec::{M4, P3, apply_dir, invert};

/// A bone as drawn on screen: its two ends in pixels, the rig and bone it belongs to.
#[derive(Clone, Debug, PartialEq)]
pub struct ScreenBone {
    pub a: [f64; 2],
    pub b: [f64; 2],
    pub rig: String,
    pub bone: String,
}

/// `nearestBone(list, x, y, px)`: the bone whose segment passes within `px` pixels (10 by default) of the point, the nearest
/// of them (the first when two tie); None when none does.
pub fn nearest_bone<'a>(list: &'a [ScreenBone], x: f64, y: f64, px: f64) -> Option<&'a ScreenBone> {
    let mut best: Option<&ScreenBone> = None;
    let mut bd = px;
    for s in list {
        let (ax, ay) = (s.a[0], s.a[1]);
        let (dx, dy) = (s.b[0] - ax, s.b[1] - ay);
        let l = dx * dx + dy * dy;
        let k = if l > 0.0 { crate::js::max(0.0, crate::js::min(1.0, ((x - ax) * dx + (y - ay) * dy) / l)) } else { 0.0 };
        let d = crate::js::hypot(&[ax + dx * k - x, ay + dy * k - y]);
        if d < bd {
            bd = d;
            best = Some(s);
        }
    }
    best
}

/// `invDir(m, d)`: the direction `d` taken back through the matrix `m` (a direction: no translation).
pub fn inv_dir(m: &M4, d: P3) -> P3 {
    apply_dir(&invert(m), d)
}

/// One place a definition is shown: the path of placements and the world matrix.
#[derive(Clone, Debug, PartialEq)]
pub struct Placement {
    pub path: Vec<f64>,
    pub m: M4,
}

/// `placementsOf(model, defId)`: every place on screen the definition is shown.
pub fn placements_of(model: &Model, def_id: &str) -> Vec<Placement> {
    let mut out = Vec::new();
    if let Some(root) = model.root() {
        let id = root.id.clone();
        model.walk_shown(&id, &crate::vec::IDENT, &mut |def, m, path, _c| {
            if def.id == def_id {
                out.push(Placement { path: path.to_vec(), m: *m });
            }
            true
        });
    }
    out
}
