//! anim/cns-model.js, anim/bake.js, and anim/deform.js's `modelReadVar` and `rigWorld` glue: what the animation needs from
//! ModelCraft's model (placements' own matrices and their parents', targets, curve objects' lines), the poses the view and the
//! videos use (the keys, then the placements' constraints), and rigid bodies baked to keys.
//!
//! The JS reaches the page's hook `MESH_HOOKS.lines` for a curve object's line; here the caller passes it in as a [`LinesFn`]
//! (`None`: no curve object has a line). Animations are the same JSON values as in `anim_doc`.

use crate::anim_constraints::{Constraint, Curve, Limits, ObjCtx, Poses, RigCtx, Target, Vals, solve_objects};
use crate::anim_doc::{self, OMap, PoseAt};
use crate::anim_doc_data::set_rest;
use crate::anim_math::{IDENT, M16, V3, path_key};
use crate::anim_physics::{BodyOpts, SimOpts, body_from_placement, placement_at, simulate};
use crate::anim_rig::{Rig, inv, mul};
use crate::def::Def;
use crate::js;
use crate::model::Model;
use serde_json::{Value, json};

/// `MESH_HOOKS.lines(def)`: a curve object's line segments, `a b a b …` (6 numbers a segment); `None` when the
/// definition has none.
pub type LinesFn<'a> = &'a dyn Fn(&Def) -> Option<Vec<f64>>;

fn nums(v: Option<&Value>) -> Vec<f64> {
    v.and_then(Value::as_array).map(|a| a.iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect()).unwrap_or_default()
}
fn v3(v: Option<&Value>) -> V3 {
    let n = nums(v);
    [n.first().copied().unwrap_or(f64::NAN), n.get(1).copied().unwrap_or(f64::NAN), n.get(2).copied().unwrap_or(f64::NAN)]
}
fn m16(v: &[f64]) -> M16 {
    let mut m = [0.0; 16];
    for (i, x) in v.iter().take(16).enumerate() {
        m[i] = *x;
    }
    m
}

fn target_of(v: Option<&Value>) -> Option<Target> {
    let v = v.filter(|v| v.is_object())?;
    Some(match v.get("kind").and_then(Value::as_str)? {
        "point" => Target::Point(v3(v.get("p"))),
        "bone" => Target::Bone {
            rig: v.get("rig").and_then(Value::as_str).unwrap_or("").into(),
            bone: v.get("bone").and_then(Value::as_str).unwrap_or("").into(),
        },
        "obj" => Target::Obj(nums(v.get("path"))),
        _ => return None,
    })
}
fn ranges(v: Option<&Value>) -> Option<[Option<[f64; 2]>; 3]> {
    let a = v?.as_array()?;
    let g = |i: usize| {
        let r = nums(a.get(i));
        if r.len() == 2 { Some([r[0], r[1]]) } else { None }
    };
    Some([g(0), g(1), g(2)])
}

/// A constraint of an animation (a cleaned one, `anim.constraints[i]`) as the solver takes it.
pub fn constraint_of(v: &Value) -> Constraint {
    let mix = v.get("mix");
    let b = |k: &str| mix.and_then(|m| m.get(k)).and_then(Value::as_bool).unwrap_or(false);
    let lim = v.get("limits");
    Constraint {
        id: v.get("id").and_then(Value::as_str).unwrap_or("").into(),
        owner: v.get("owner").and_then(Value::as_str).unwrap_or("").into(),
        on: v.get("on").and_then(Value::as_bool).unwrap_or(false),
        kind: v.get("type").and_then(Value::as_str).unwrap_or("").into(),
        influence: v.get("influence").and_then(Value::as_f64).unwrap_or(f64::NAN),
        target: target_of(v.get("target")),
        pole: target_of(v.get("pole")),
        chain: v.get("chain").and_then(Value::as_u64).unwrap_or(0) as usize,
        iterations: v.get("iterations").and_then(Value::as_u64).map(|x| x as usize),
        axis: v.get("axis").and_then(Value::as_str).map(String::from),
        up: v.get("up").and_then(Value::as_str).map(String::from),
        mix: [b("location"), b("rotation"), b("scale")],
        limits: Limits {
            location: ranges(lim.and_then(|l| l.get("location"))),
            rotation: ranges(lim.and_then(|l| l.get("rotation"))),
            scale: ranges(lim.and_then(|l| l.get("scale"))),
        },
        inverse: v.get("inverse").filter(|i| i.is_array()).map(|i| m16(&nums(Some(i)))),
        offset: v.get("offset").and_then(Value::as_f64).unwrap_or(f64::NAN),
        follow: v.get("follow").and_then(Value::as_bool).unwrap_or(false),
    }
}

/// `anim.constraints` as the solver takes them.
pub fn constraints_of(anim: &Value) -> Vec<Constraint> {
    anim.get("constraints").and_then(Value::as_array).map(|a| a.iter().map(constraint_of).collect()).unwrap_or_default()
}

/// `model.placementAt(path)`: the placement at a path of instance ids from the top: its matrix and definition id.
pub fn placement_of<'a>(model: &'a Model, path: &[f64]) -> Option<&'a crate::def::Inst> {
    let mut def = model.root();
    let mut inst = None;
    for iid in path {
        let i = def?.insts.get(*iid)?;
        def = model.defs.get(&i.def);
        inst = Some(i);
    }
    inst
}

/// `objectCtx(model, anim, {rests})` — the model side of `solveObjects`.
pub struct ObjectCtx<'a> {
    model: &'a Model,
    rests: Vec<(String, M16)>,
    lines: Option<LinesFn<'a>>,
}

/// `objectCtx(model, anim, {rests: useRests})`: `use_rests: false` = the placements as the model has them now.
pub fn object_ctx<'a>(model: &'a Model, anim: &Value, use_rests: bool, lines: Option<LinesFn<'a>>) -> ObjectCtx<'a> {
    let rests = if use_rests {
        anim.get("rests")
            .and_then(Value::as_array)
            .map(|a| a.iter().map(|r| (path_key(&nums(r.get("path"))), m16(&nums(r.get("m"))))).collect())
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    ObjectCtx { model, rests, lines }
}

impl ObjectCtx<'_> {
    fn own(&self, path: &[f64], cur: Option<&Poses>) -> Option<M16> {
        let k = path_key(path);
        if let Some(m) = cur.and_then(|c| c.get(&k)) {
            return Some(*m);
        }
        // a Map keeps the last set for a key
        if let Some((_, m)) = self.rests.iter().rev().find(|(a, _)| *a == k) {
            return Some(*m);
        }
        placement_of(self.model, path).map(|i| i.m)
    }
    /// `parentWorld(path, cur)`
    pub fn parent_world_in(&self, path: &[f64], cur: Option<&Poses>) -> M16 {
        let mut w = IDENT;
        for i in 1..path.len() {
            if let Some(m) = self.own(&path[..i], cur) {
                w = mul(&w, &m);
            }
        }
        w
    }
    /// `worldOf(path, cur)`
    pub fn world_of(&self, path: &[f64], cur: Option<&Poses>) -> Option<M16> {
        let m = self.own(path, cur)?;
        Some(mul(&self.parent_world_in(path, cur), &m))
    }
    fn point_in(&self, t: &Target, cur: Option<&Poses>) -> Option<V3> {
        match t {
            Target::Point(p) => Some(*p),
            Target::Obj(path) => self.world_of(path, cur).map(|w| [w[12], w[13], w[14]]),
            Target::Bone { .. } => None,
        }
    }
    fn matrix_in(&self, t: &Target, cur: Option<&Poses>) -> Option<M16> {
        match t {
            Target::Obj(path) => self.world_of(path, cur),
            Target::Point(p) => Some([1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, p[0], p[1], p[2], 1.0]),
            Target::Bone { .. } => None,
        }
    }
}

impl ObjCtx for ObjectCtx<'_> {
    fn local(&self, path: &[f64]) -> Option<M16> {
        self.own(path, None)
    }
    fn parent_world(&self, path: &[f64], cur: &Poses) -> M16 {
        self.parent_world_in(path, Some(cur))
    }
    fn point(&self, t: &Target, cur: &Poses) -> Option<V3> {
        self.point_in(t, Some(cur))
    }
    fn matrix(&self, t: &Target, cur: &Poses) -> Option<M16> {
        self.matrix_in(t, Some(cur))
    }
    fn curve(&self, path: &[f64], cur: &Poses) -> Option<Curve> {
        let def = self.model.defs.get(&placement_of(self.model, path)?.def)?;
        let l = (self.lines?)(def)?;
        if l.len() < 6 {
            return None;
        }
        let w = self.world_of(path, Some(cur))?;
        let tr = |i: usize| {
            [
                w[0] * l[i] + w[4] * l[i + 1] + w[8] * l[i + 2] + w[12],
                w[1] * l[i] + w[5] * l[i + 1] + w[9] * l[i + 2] + w[13],
                w[2] * l[i] + w[6] * l[i + 1] + w[10] * l[i + 2] + w[14],
            ]
        };
        // segments a-b, a-b …: chain them (the next segment starts where one ends)
        let mut pts: Vec<f64> = tr(0).to_vec();
        let mut i = 0;
        while i < l.len() {
            if i + 5 < l.len() {
                pts.extend(tr(i + 3));
            } else {
                pts.extend([f64::NAN; 3]);
            }
            i += 6;
        }
        let n = pts.len() / 3;
        let closed = n > 2 && js::hypot(&[pts[0] - pts[(n - 1) * 3], pts[1] - pts[(n - 1) * 3 + 1], pts[2] - pts[(n - 1) * 3 + 2]]) < 1e-9;
        if closed {
            pts.truncate(pts.len() - 3);
        }
        Some(Curve { pts, closed })
    }
}

/// `objectPoses(model, anim, t, vals)`: `posesAt` + `solveObjects`: every placement that moves, at time t.
pub fn object_poses(model: &Model, anim: &Value, t: f64, vals: Option<&Vals>, lines: Option<LinesFn<'_>>) -> Vec<PoseAt> {
    let base = anim_doc::poses_at(anim, t);
    let cons = constraints_of(anim);
    if !cons.iter().any(|c| c.on && c.owner.starts_with("obj:")) {
        return base;
    }
    let mut map = Poses::default();
    for p in &base {
        map.set(&p.key, p.m);
    }
    let solved = solve_objects(&cons, &map, vals, &object_ctx(model, anim, true, lines));
    for (k, m) in &solved.0 {
        map.set(k, *m);
    }
    map.0
        .into_iter()
        .map(|(key, m)| PoseAt { path: key.split('/').map(|s| s.parse::<f64>().unwrap_or(f64::NAN)).collect(), key, m })
        .collect()
}

/// `rigCtx(model, anim, rig, vals)`: bone constraints' targets in the rig's mesh coordinates (through the mesh's first
/// placement).
pub struct RigModelCtx<'a> {
    oc: ObjectCtx<'a>,
    to_mesh: M16,
    vals: Option<&'a Vals>,
}

pub fn rig_ctx<'a>(model: &'a Model, anim: &Value, rig: &Rig, vals: Option<&'a Vals>, lines: Option<LinesFn<'a>>) -> RigModelCtx<'a> {
    // targets where they are now (the frame's poses are already set)
    let oc = object_ctx(model, anim, false, lines);
    let mut mesh_w: Option<M16> = None;
    model.walk_shown("root", &IDENT, &mut |d, m, _, _| {
        if mesh_w.is_none() && d.id == rig.def {
            mesh_w = Some(*m);
        }
        true
    });
    RigModelCtx { oc, to_mesh: inv(&mesh_w.unwrap_or(IDENT)), vals }
}

impl RigCtx for RigModelCtx<'_> {
    fn influence(&self, c: &Constraint) -> Option<f64> {
        match self.vals.and_then(|v| v.get(&format!("cns:{}|influence", c.id))) {
            Some(v) => v.first().copied(),
            None => Some(c.influence),
        }
    }
    fn point(&self, t: &Target) -> Option<V3> {
        // a bone's point target is in the mesh's own coordinates
        if let Target::Point(p) = t {
            return Some(*p);
        }
        let p = self.oc.point_in(t, None)?;
        let m = &self.to_mesh;
        Some([
            m[0] * p[0] + m[4] * p[1] + m[8] * p[2] + m[12],
            m[1] * p[0] + m[5] * p[1] + m[9] * p[2] + m[13],
            m[2] * p[0] + m[6] * p[1] + m[10] * p[2] + m[14],
        ])
    }
    fn matrix(&self, t: &Target) -> Option<M16> {
        self.oc.matrix_in(t, None).map(|w| mul(&self.to_mesh, &w))
    }
}

/// `modelReadVar(model)`: `readVar(target, prop)` for drivers: a placement's place / turn / size, a lamp, as the model has
/// them. `None` = the JS's null.
pub fn model_read_var(model: &Model, target: &str, prop: &str) -> Option<Vec<f64>> {
    if let Some(p) = target.strip_prefix("obj:") {
        let path: Vec<f64> =
            p.split('/').map(|s| if s.trim().is_empty() { 0.0 } else { s.trim().parse::<f64>().unwrap_or(f64::NAN) }).collect();
        let inst = placement_of(model, &path)?;
        return crate::anim_doc::matrix_trs_part(&inst.m, prop);
    }
    if let Some(id) = target.strip_prefix("light:") {
        let id = if id.trim().is_empty() { 0.0 } else { id.trim().parse::<f64>().unwrap_or(f64::NAN) };
        let l = model.lights.get(id)?;
        return match prop {
            "lumens" => Some(vec![l.lumens]),
            "angle" => Some(vec![l.angle]),
            _ => None,
        };
    }
    None
}

/// What `bakePhysics` answers.
#[derive(Clone, Debug)]
pub struct Baked {
    pub anim: Value,
    pub frames: usize,
    pub bodies: usize,
    pub ms: f64,
    pub settled: bool,
    pub missing: usize,
}

const TRS: [&str; 3] = ["location", "rotation", "scale"];
fn r3(x: f64) -> f64 {
    js::round(x * 1000.0) / 1000.0
}
fn jn(x: f64) -> Value {
    crate::anim_doc::jn(x)
}

/// `bakePhysics(model, anim, vals)`: each active body read from its placement as it is at the start time, simulated, and
/// given a place / turn / size key on every frame from the start to the end (its earlier transform keys in that span replaced;
/// its whole-placement keys turned into curves first). Passive bodies stay as they are. The animation is unchanged when
/// nothing can be baked.
pub fn bake_physics(model: &Model, anim: &Value, vals: Option<&Vals>, lines: Option<LinesFn<'_>>) -> Baked {
    let none = || Baked { anim: anim.clone(), frames: 0, bodies: 0, ms: 0.0, settled: true, missing: 0 };
    let Some(ph) = anim.get("physics").filter(|p| p.is_object()) else { return none() };
    let list: Vec<Value> = ph.get("bodies").and_then(Value::as_array).cloned().unwrap_or_default();
    if !list.iter().any(|b| b.get("kind").and_then(Value::as_str) == Some("active")) {
        return none();
    }
    let num = |k: &str| ph.get(k).and_then(Value::as_f64).unwrap_or(f64::NAN);
    let (from, to) = (num("from"), num("to"));
    let owned: Vals;
    let v0: Option<&Vals> = match vals {
        Some(v) => Some(v),
        None => {
            owned = anim_doc::props_at(anim, from, None, None).items.into_iter().collect();
            Some(&owned)
        }
    };
    // where everything is at the start: keys, curves and constraints at that time
    let mut start = Poses::default();
    for p in object_poses(model, anim, from, v0, lines) {
        start.set(&p.key, p.m);
    }
    let oc = object_ctx(model, anim, true, lines);
    let world_at = |path: &[f64]| -> Option<M16> {
        let m = match start.get(&path_key(path)) {
            Some(m) => Some(*m),
            None => ObjCtx::local(&oc, path),
        }?;
        Some(mul(&oc.parent_world_in(path, Some(&start)), &m))
    };
    struct Info {
        path: Vec<f64>,
        id: String,
        pw: M16,
        name: String,
    }
    let mut bodies = Vec::new();
    let mut info: Vec<Info> = Vec::new();
    let mut missing = 0usize;
    for b in &list {
        let path = nums(b.get("path"));
        let found = placement_of(model, &path).and_then(|pl| model.defs.get(&pl.def).map(|d| (pl, d)));
        let w = found.and_then(|_| world_at(&path));
        let bb = found.and_then(|(_, d)| model.bbox(&d.id, &IDENT));
        let (Some((pl, def)), Some(w), Some(bb)) = (found, w, bb) else {
            missing += 1;
            continue;
        };
        let g = |k: &str, d: f64| b.get(k).and_then(Value::as_f64).unwrap_or(d);
        let opts = BodyOpts {
            kind: b.get("kind").and_then(Value::as_str).unwrap_or("active").into(),
            shape: b.get("shape").and_then(Value::as_str).unwrap_or("box").into(),
            mass: g("mass", 1.0),
            friction: g("friction", 0.5),
            bounce: g("bounce", 0.1),
        };
        let key = path_key(&path);
        let body = body_from_placement(&key, &w, bb.min, bb.max, &opts);
        let name =
            pl.name.clone().filter(|n| !n.is_empty()).or_else(|| Some(def.name.clone()).filter(|n| !n.is_empty())).unwrap_or_default();
        info.push(Info { pw: oc.parent_world_in(&path, Some(&start)), path, id: key, name });
        bodies.push(body);
    }
    let fps = anim.get("fps").and_then(Value::as_f64).unwrap_or(f64::NAN);
    let gravity = v3(ph.get("gravity"));
    let ground = ph
        .get("ground")
        .filter(|g| g.is_object())
        .map(|g| (g.get("on").and_then(Value::as_bool).unwrap_or(false), g.get("z").and_then(Value::as_f64).unwrap_or(0.0)));
    let out = simulate(&bodies, &SimOpts { gravity, ground, fps, from, to, substeps: num("substeps"), ..SimOpts::default() });
    let mut a = anim.clone();
    for body in bodies.iter().filter(|b| b.kind == "active") {
        let Some(inf) = info.iter().find(|i| i.id == body.id) else { continue };
        let key = path_key(&inf.path);
        let target = format!("obj:{key}");
        let tv = Value::String(target.clone());
        let pathv = json!(inf.path.iter().map(|x| jn(*x)).collect::<Vec<_>>());
        // whole-placement keys join the curves first; the rest kept once (the body's own matrix before it fell)
        let ti = a.get("objects").and_then(Value::as_array).and_then(|o| o.iter().position(|o| path_key(&nums(o.get("path"))) == key));
        if let Some(ti) = ti {
            a = anim_doc::to_prop_tracks(&a, &json!(ti));
        }
        if let Some(inst) = placement_of(model, &inf.path) {
            a = set_rest(&a, &pathv, &json!(inst.m.iter().map(|x| jn(*x)).collect::<Vec<_>>()));
        }
        // the old keys between the start and the end go
        for p in TRS {
            let i = anim_doc::find_prop(&a, &target, p);
            if i >= 0 {
                let ks: Vec<f64> = a["props"][i as usize]["keys"]
                    .as_array()
                    .map(|k| {
                        k.iter()
                            .filter_map(|k| k.get("t").and_then(Value::as_f64))
                            .filter(|t| *t >= from - 1e-9 && *t <= to + 1e-9)
                            .collect()
                    })
                    .unwrap_or_default();
                for t in ks {
                    let at = anim_doc::find_prop(&a, &target, p);
                    a = anim_doc::remove_key(&a, &Value::String(format!("p{at}")), t);
                }
            }
        }
        let ipw = inv(&inf.pw);
        let mut keys: [Vec<Value>; 3] = [Vec::new(), Vec::new(), Vec::new()];
        let mut near: Option<V3> = None;
        for (f, fr) in out.frames.iter().enumerate() {
            let Some((_, x, q)) = fr.iter().find(|e| e.0 == body.id) else { continue };
            let local = mul(&ipw, &placement_at(body, *x, *q));
            let (l, r, s) = anim_doc::matrix_to_trs(&local, near);
            near = Some(r);
            let t = r3(from + f as f64 / fps);
            for (k, v) in keys.iter_mut().zip([l, r, s]) {
                k.push(json!({ "t": jn(t), "v": v.iter().map(|x| jn(*x)).collect::<Vec<_>>(), "ease": "linear" }));
            }
        }
        for (p, k) in TRS.iter().zip(keys) {
            a = anim_doc::put_keys(&a, &tv, &Value::String((*p).into()), &Value::Array(k), &json!(inf.name), &Value::Null);
        }
    }
    Baked {
        anim: a,
        frames: out.frames.len(),
        bodies: bodies.iter().filter(|b| b.kind == "active").count(),
        ms: out.ms,
        settled: out.settled,
        missing,
    }
}

/// `clearBaked(anim)`: the active bodies' transform keys between the start and the end removed.
pub fn clear_baked(anim: &Value) -> Value {
    let Some(ph) = anim.get("physics").filter(|p| p.is_object()) else { return anim.clone() };
    let (from, to) = (ph.get("from").and_then(Value::as_f64).unwrap_or(f64::NAN), ph.get("to").and_then(Value::as_f64).unwrap_or(f64::NAN));
    let mut a = anim.clone();
    for b in ph.get("bodies").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default() {
        if b.get("kind").and_then(Value::as_str) != Some("active") {
            continue;
        }
        let target = format!("obj:{}", path_key(&nums(b.get("path"))));
        for p in TRS {
            let mut i = anim_doc::find_prop(&a, &target, p);
            while i >= 0 {
                let t = a["props"][i as usize]["keys"].as_array().and_then(|k| {
                    k.iter().filter_map(|k| k.get("t").and_then(Value::as_f64)).find(|t| *t >= from - 1e-9 && *t <= to + 1e-9)
                });
                let Some(t) = t else { break };
                a = anim_doc::remove_key(&a, &Value::String(format!("p{i}")), t);
                i = anim_doc::find_prop(&a, &target, p);
            }
        }
    }
    a
}

/// The values of a `props_at` result as the solver reads them.
pub fn vals_of(o: &OMap<Vec<f64>>) -> Vals {
    o.items.iter().cloned().collect()
}

/// A rig of an animation (`anim.rigs[i]`, cleaned) as the solver takes it.
pub fn rig_of(v: &Value) -> Rig {
    let s = |x: &Value, k: &str| x.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    Rig {
        id: s(v, "id"),
        name: s(v, "name"),
        def: s(v, "def"),
        mode: s(v, "mode"),
        bones: v
            .get("bones")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .map(|b| crate::anim_rig::Bone {
                        id: s(b, "id"),
                        name: s(b, "name"),
                        parent: s(b, "parent"),
                        head: v3(b.get("head")),
                        tail: v3(b.get("tail")),
                        roll: b.get("roll").and_then(Value::as_f64).unwrap_or(0.0),
                        deform: b.get("deform").and_then(Value::as_bool) != Some(false),
                    })
                    .collect()
            })
            .unwrap_or_default(),
    }
}

/// What `animateDeformer` hands the deformer: every mesh's shape-key values, and each skinned mesh's rig with its skin matrices
/// (16 numbers a bone). Meshes in neither list are to be let go (`prune`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DeformPlan {
    /// mesh definition → (shape key id, value)
    pub shaped: Vec<(String, Vec<(String, f64)>)>,
    /// mesh definition → (rig id, skin matrices)
    pub skinned: Vec<(String, String, Vec<f64>)>,
}

/// `animateDeformer(d, anim, vals, ctxFor)` without the deformer: the shape-key values and skin matrices to set from
/// `propsAt`'s values. `ctx_for(rig)` gives a rig's constraint targets (see [`rig_ctx`]).
pub fn deform_plan(anim: &Value, vals: &OMap<Vec<f64>>, ctx_for: Option<&dyn Fn(&Rig) -> Box<dyn RigCtx + '_>>) -> DeformPlan {
    let mut plan = DeformPlan::default();
    for sh in anim.get("shapes").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default() {
        let def = sh.get("def").and_then(Value::as_str).unwrap_or("").to_string();
        let w = crate::anim_doc_data::shape_weights(vals, &def);
        plan.shaped.push((def, w));
    }
    let cons = constraints_of(anim);
    for rv in anim.get("rigs").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default() {
        let rg = rig_of(rv);
        // one rig a mesh: the first
        if rg.bones.is_empty() || plan.skinned.iter().any(|s| s.0 == rg.def) {
            continue;
        }
        let pose_of = |bone: &str| {
            let (location, rotation, scale) = crate::anim_doc_data::bone_pose(vals, &rg.id, bone);
            Some(crate::anim_rig::Pose { location: Some(location), rotation: Some(rotation), scale: Some(scale) })
        };
        let ctx = ctx_for.map(|f| f(&rg));
        let posed = crate::anim_constraints::rig_world(&rg, &cons, &pose_of, ctx.as_deref());
        plan.skinned.push((rg.def.clone(), rg.id.clone(), crate::anim_rig::skin_matrix_array(&rg, &posed.skin)));
    }
    plan
}
