//! sheet-views.js — what a view on a sheet shows, without changing the model (the parts that need no renderer): the scene's
//! walk (`sceneModel`) and the parallel camera framed on a picture (`frameCamera`).
//!
//! Not here: `findScene` and `resolveSource` (a scene has no lasting id, `pid`, in this model and its camera is kept as eye,
//! target and fov), `scenePlanes` (this model has no section box) and `vectorView` (the hidden-line drawing of io/view-svg.js,
//! with no counterpart in this tree).

use std::collections::HashSet;

use cc_m3d::def::Def;
use cc_m3d::js::num_str;
use cc_m3d::model::{Model, SceneVis};
use cc_m3d::vec::{IDENT, M4};
use serde_json::{Value, json};

use crate::camera::Camera;

fn mul4(a: &M4, b: &M4) -> M4 {
    let mut o = [0.0; 16];
    for c in 0..4 {
        for r in 0..4 {
            o[c * 4 + r] = a[r] * b[c * 4] + a[4 + r] * b[c * 4 + 1] + a[8 + r] * b[c * 4 + 2] + a[12 + r] * b[c * 4 + 3];
        }
    }
    o
}

/// What `walk_scene` calls for each definition: (def, matrix, path, colour) → false: do not go inside.
pub type Visit<'a> = dyn FnMut(&Def, &M4, &[f64], Option<&str>) -> bool + 'a;

/// `sceneModel(model, vis).walkShown(cb)`: every definition placed under the root as the scene would show it: its hidden
/// placements and tags left out (`vis` None: what shows now). `cb(def, matrix, path, colour)` → false: do not go inside.
pub fn walk_scene(model: &Model, vis: Option<&SceneVis>, cb: &mut Visit<'_>) {
    let Some(vis) = vis else {
        model.walk_shown("root", &IDENT, &mut |d, m, p, c| cb(d, m, p, c));
        return;
    };
    let hidden: HashSet<String> = vis.insts.iter().map(|p| p.iter().map(|x| num_str(*x)).collect::<Vec<_>>().join(".")).collect();
    let off: HashSet<String> = vis.tags.iter().map(|t| t.to_lowercase()).collect();
    struct Walk<'a> {
        model: &'a Model,
        hidden: HashSet<String>,
        off: HashSet<String>,
    }
    impl Walk<'_> {
        fn go(&self, cb: &mut Visit<'_>, def: &Def, m: &M4, path: &[f64], depth: u32, color: Option<&str>) {
            if depth > 32 || !cb(def, m, path, color) {
                return;
            }
            for (iid, inst) in def.insts.iter() {
                let mut p = path.to_vec();
                p.push(iid);
                let key = p.iter().map(|x| num_str(*x)).collect::<Vec<_>>().join(".");
                if self.hidden.contains(&key) || inst.tag.as_deref().is_some_and(|t| !t.is_empty() && self.off.contains(&t.to_lowercase()))
                {
                    continue;
                }
                if let Some(d) = self.model.def(&inst.def) {
                    let col = inst.color.as_deref().filter(|c| !c.is_empty()).or(color);
                    self.go(cb, d, &mul4(m, &inst.m), &p, depth + 1, col);
                }
            }
        }
    }
    if let Some(root) = model.def("root") {
        Walk { model, hidden, off }.go(cb, root, &IDENT, &[], 0, None);
    }
}

/// `frameCamera(camJson, ext, worldH)`: a parallel camera whose view height is `world_h` meters, centered on the picture
/// (`cx`, `cy` = the picture's centre on the view plane). → {eye, target, fov, persp: false}.
pub fn frame_camera(eye: [f64; 3], target: [f64; 3], fov: Option<f64>, persp: Option<bool>, cx: f64, cy: f64, world_h: f64) -> Value {
    let mut c = Camera::new();
    c.set(eye, target, fov, persp);
    let ax = c.axes();
    let d = world_h / (2.0 * libm::tan((c.fov * core::f64::consts::PI) / 360.0));
    let t: Vec<f64> = (0..3).map(|i| c.target[i] + ax.x[i] * cx + ax.y[i] * cy).collect();
    let e: Vec<f64> = (0..3).map(|i| t[i] + ax.z[i] * d).collect();
    json!({"eye": e, "target": t, "fov": c.fov, "persp": false})
}
