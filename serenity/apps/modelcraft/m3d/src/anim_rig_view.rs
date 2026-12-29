//! anim/rig-view.js — the pose tool's picking (0.7 AN.2): the bone nearest a point on screen, a direction taken back through
//! a matrix, and where a definition is placed on screen, the bones of every rig on screen (`bonesOnScreen`) and a bone's new
//! pose keyed or set (`keyOrPose`). The rest of that file draws bones on the page canvas and drives the page's tools, and is
//! not ported (see the ledger).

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

/// A bone on screen with the path of the placement it is drawn through.
#[derive(Clone, Debug, PartialEq)]
pub struct BoneOnScreen {
    pub bone: ScreenBone,
    pub path: Vec<f64>,
}

/// `bonesOnScreen(model, tl, project)`: the bones of every rig, posed with their constraints at the timeline's values (`vals`,
/// `anim` = the animation shown), on screen. `project` takes a world point to pixels (None: behind the eye).
pub fn bones_on_screen(
    model: &Model,
    anim: &serde_json::Value,
    vals: &crate::anim_doc::OMap<Vec<f64>>,
    project: &dyn Fn(P3) -> Option<[f64; 2]>,
    lines: Option<crate::anim_model::LinesFn<'_>>,
) -> Vec<BoneOnScreen> {
    use crate::anim_doc_data::bone_pose;
    let cons = crate::anim_model::constraints_of(anim);
    let jvals: crate::anim_constraints::Vals = vals.items.iter().cloned().collect();
    let mut out = Vec::new();
    for rv in crate::anim_doc_data::rigs_of(anim, None) {
        let rg = crate::anim_model::rig_of(&rv);
        if rg.bones.is_empty() {
            continue;
        }
        let ctx = crate::anim_model::rig_ctx(model, anim, &rg, Some(&jvals), lines);
        let pose_of = |bone: &str| {
            let (location, rotation, scale) = bone_pose(vals, &rg.id, bone);
            Some(crate::anim_rig::Pose { location: Some(location), rotation: Some(rotation), scale: Some(scale) })
        };
        let posed = crate::anim_constraints::rig_world(&rg, &cons, &pose_of, Some(&ctx));
        let pts = crate::anim_rig::bone_points(&rg, &posed.world);
        // every placement of the definition with its world matrix (open groups included)
        let mut places: Vec<(Vec<f64>, M4)> = Vec::new();
        model.walk_shown("root", &crate::vec::IDENT, &mut |d, m, path, _| {
            if d.id == rg.def {
                places.push((path.to_vec(), *m));
            }
            true
        });
        for (path, m) in &places {
            for p in &pts {
                let (a, b) = (project(crate::vec::apply(m, p.head)), project(crate::vec::apply(m, p.tail)));
                if let (Some(a), Some(b)) = (a, b) {
                    out.push(BoneOnScreen { bone: ScreenBone { a, b, rig: rg.id.clone(), bone: p.id.clone() }, path: path.clone() });
                }
            }
        }
    }
    out
}

/// `keyOrPose(tl, anim, rig, bone, p)`: a bone's new pose `p` ({location, rotation, scale}): keyed at the playhead `time`
/// when the bone has a track or `auto_key` is on, else the rig's pose.
pub fn key_or_pose(anim: &serde_json::Value, time: f64, auto_key: bool, rig: &str, bone: &str, p: &serde_json::Value) -> serde_json::Value {
    use serde_json::Value;
    let target = format!("bone:{rig}/{bone}");
    let props = ["location", "rotation", "scale"];
    let tracked = props.iter().any(|k| crate::anim_doc::find_prop(anim, &target, k) >= 0);
    if tracked || auto_key {
        let mut a = anim.clone();
        for k in props {
            a = crate::anim_doc::set_prop_key(
                &a,
                &Value::String(target.clone()),
                &Value::String(k.into()),
                time,
                p.get(k).unwrap_or(&Value::Null),
                &Value::Null,
                &Value::Null,
                &Value::Null,
            );
        }
        return a;
    }
    crate::anim_doc_data::set_pose(anim, &Value::String(rig.into()), &Value::String(bone.into()), p)
}
