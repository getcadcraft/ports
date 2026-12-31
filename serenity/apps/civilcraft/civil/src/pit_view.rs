//! pit-surface.js and pit-view.js (0.8 EG.27): an open pit cut into the ground surface ([`pit_ground`]) and what the 3D view needs of the
//! saved pits ([`pit_scene`]: the ground with every pit set to "cut into the ground" dug out of it, and for each pit shown in 3D its haul ramp
//! and bench rims in project units). Also `Project::contours_of` (project.js `contoursOf`): a surface's contours at the display interval.
//! Known difference: the JS remembers `pitScene` per pit and ground (`project.memo`); here it is worked out each time. A pit whose haul ramp has
//! no lane to follow (a TypeError in the JS) is left out of the scene.

use serde_json::{Value, json};

use crate::geo::P3;
use crate::geo_run::to_m;
use crate::geo_run_pit_link::{pit_loops, run_pit};
use crate::js::{arr, number, truthy};
use crate::mining::Model;
use crate::pit_geom::cut_nodes;
use crate::project::Project;
use crate::tin::{Surface, ZPt, build_surface, surface_from_faces};

/// What `pitGround` gives: the ground with the pit cut into it.
pub struct PitGround {
    pub surface: Surface,
    /// the volume dug, in the project unit cubed
    pub dug: f64,
    pub below_top: bool,
    pub nodes: usize,
}

/// The block model and the mined flags of a [`run_pit`] result.
pub fn model_of(r: &Value) -> (Model, Vec<u8>) {
    let m = r.get("model").cloned().unwrap_or(Value::Null);
    let nums = |v: Option<&Value>| -> Vec<f64> { arr(v).iter().map(|x| number(Some(x))).collect() };
    let cnt = |k: &str| crate::js::usize_of(number(m.get(k))).unwrap_or(0);
    let tri = |k: &str| -> [f64; 3] {
        let v = nums(m.get(k));
        [v.first().copied().unwrap_or(f64::NAN), v.get(1).copied().unwrap_or(f64::NAN), v.get(2).copied().unwrap_or(f64::NAN)]
    };
    let mut model = Model::new(cnt("nx"), cnt("ny"), cnt("nz"), tri("size"), tri("origin"), 1.0);
    model.density = nums(m.get("density"));
    let mined: Vec<u8> = nums(r.get("result").and_then(|x| x.get("mined"))).iter().map(|v| u8::from(*v != 0.0)).collect();
    (model, mined)
}

/// `pitGround(ground, pit, units, run)`: the ground's own points outside the pit's box, the grid of cut nodes inside it, one new triangulated
/// surface; `None` when it cannot be built.
pub fn pit_ground(ground: &Surface, pit: &Value, units: &str, run: Option<&Value>) -> Option<PitGround> {
    let k = to_m(units);
    let r = match run {
        Some(r) => r.clone(),
        None => run_pit(pit, units).ok()?,
    };
    let (model, mined) = model_of(&r);
    let at = |x: f64, y: f64| ground.elevation_at(x / k, y / k, 1e-6).filter(|z| z.is_finite()).map(|z| z * k);
    let cut = cut_nodes(&model, &mined, at, 2);
    let b = cut.bbox;
    let in_box = |x: f64, y: f64| x >= b[0] / k - 1e-9 && x <= b[2] / k + 1e-9 && y >= b[1] / k - 1e-9 && y <= b[3] / k + 1e-9;
    let used = ground.used_vertices();
    let mut pts: Vec<ZPt> = Vec::new();
    for (i, u) in used.as_vec().iter().enumerate() {
        if *u == 0 {
            continue;
        }
        let x = ground.x.as_vec().get(i).copied().unwrap_or(f64::NAN) + ground.ox;
        let y = ground.y.as_vec().get(i).copied().unwrap_or(f64::NAN) + ground.oy;
        if !in_box(x, y) {
            pts.push(ZPt { x, y, z: ground.z.as_vec().get(i).copied() });
        }
    }
    for n in &cut.nodes {
        pts.push(ZPt { x: n.x / k, y: n.y / k, z: Some(n.z / k) });
    }
    let built = build_surface(&pts, &[], None, 0.0);
    let s = built.surface?;
    // the triangulation fills the hull: keep only triangles over the old ground (or over the pit's box, where the ground is known)
    let p: Vec<P3> = (0..s.x.as_vec().len())
        .map(|i| P3 {
            x: s.x.as_vec().get(i).copied().unwrap_or(f64::NAN) + s.ox,
            y: s.y.as_vec().get(i).copied().unwrap_or(f64::NAN) + s.oy,
            z: s.z.as_vec().get(i).copied().unwrap_or(f64::NAN),
        })
        .collect();
    let mut faces: Vec<Vec<f64>> = Vec::new();
    for t in s.tris.as_vec().as_chunks::<3>().0 {
        let at3 = |j: usize| t.get(j).and_then(|v| p.get(*v as usize)).copied();
        let (a, c, d) = (at3(0)?, at3(1)?, at3(2)?);
        let (cx, cy) = ((a.x + c.x + d.x) / 3.0, (a.y + c.y + d.y) / 3.0);
        if ground.elevation_at(cx, cy, 1e-6).is_some() {
            faces.push(t.iter().map(|v| f64::from(*v)).collect());
        }
    }
    let pts_opt: Vec<Option<P3>> = p.into_iter().map(Some).collect();
    let out = surface_from_faces(&pts_opt, &faces).surface?;
    Some(PitGround { surface: out, dug: cut.dug / (k * k * k), below_top: cut.below_top, nodes: cut.nodes.len() })
}

/// What `pitScene` gives: `ground` is `None` when no pit is cut.
pub struct PitScene {
    pub ground: Option<Surface>,
    pub pits: Vec<Value>,
    pub notes: Vec<Value>,
}

/// `pitScene(project)`.
pub fn pit_scene(project: &mut Project) -> PitScene {
    let list: Vec<Value> = arr(project.state.get("geo").and_then(|g| g.get("pits")))
        .iter()
        .filter(|p| p.get("show3d").and_then(Value::as_str) != Some("no"))
        .cloned()
        .collect();
    if list.is_empty() {
        return PitScene { ground: None, pits: Vec::new(), notes: Vec::new() };
    }
    let units = if project.state.get("units").and_then(Value::as_str) == Some("m") { "m" } else { "ft" };
    let k = to_m(units);
    let mut ground: Option<Surface> = project.eg().surface.clone();
    let mut cut_any = false;
    let (mut pits, mut notes) = (Vec::new(), Vec::new());
    for p in &list {
        let Ok(r) = run_pit(p, units) else { continue };
        let (model, mined) = model_of(&r);
        let num = |v: Option<&Value>| number(v);
        let road = match r.get("road") {
            Some(rd) if truthy(Some(rd)) && !arr(rd.get("pts")).is_empty() => {
                let pts: Vec<Value> = arr(rd.get("pts"))
                    .iter()
                    .map(|q| {
                        json!([crate::js::jnum(num(q.get(0)) / k), crate::js::jnum(num(q.get(1)) / k), crate::js::jnum(num(q.get(2)) / k)])
                    })
                    .collect();
                json!({ "pts": pts, "width": p.get("rampWidth") })
            }
            _ => Value::Null,
        };
        let benches: Vec<Value> = pit_loops(&model, &mined)
            .iter()
            .map(|b| {
                let loops: Vec<Value> = arr(b.get("loops"))
                    .iter()
                    .filter(|l| num(l.get("area")) > 0.0)
                    .map(|l| {
                        Value::Array(
                            arr(l.get("pts"))
                                .iter()
                                .map(|q| json!([crate::js::jnum(num(q.get(0)) / k), crate::js::jnum(num(q.get(1)) / k)]))
                                .collect(),
                        )
                    })
                    .collect();
                json!({ "z": crate::js::jnum(num(b.get("z")) / k), "loops": loops })
            })
            .collect();
        pits.push(json!({ "id": p.get("id"), "name": p.get("name"), "road": road, "benches": benches }));
        for pr in arr(r.get("problems")) {
            notes.push(pr.clone());
        }
        if p.get("cut").and_then(Value::as_str) == Some("yes")
            && let Some(g) = ground.as_ref()
        {
            let item = if truthy(p.get("name")) { p.get("name") } else { p.get("id") };
            match pit_ground(g, p, units, Some(&r)) {
                Some(pg) => {
                    if pg.below_top {
                        notes.push(json!({ "code": "pit.top.belowground", "item": item }));
                    }
                    ground = Some(pg.surface);
                    cut_any = true;
                }
                None => notes.push(json!({ "code": "pit.cut.failed", "item": item })),
            }
        }
    }
    PitScene { ground: if cut_any { ground } else { None }, pits, notes }
}

impl Project {
    /// `contoursOf(surface)`: a surface's contours at the display interval, smoothed as the display says.
    pub fn contours_of(&self, s: &Surface) -> Vec<crate::tin::Contour> {
        let d = self.state.get("display");
        let iv = number(d.and_then(|x| x.get("interval")));
        let iv = if iv != 0.0 && !iv.is_nan() { iv } else { 1.0 };
        let smooth = d.and_then(|x| x.get("smooth")).and_then(Value::as_str).unwrap_or("none");
        crate::contour_smooth::smooth_contours(s, iv, smooth, 0.0, 2000.0).unwrap_or_default()
    }
}
