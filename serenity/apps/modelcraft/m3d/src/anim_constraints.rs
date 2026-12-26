//! anim/constraints.js — IK and constraints (0.7 AN.3): after the keys, each constraint (in list order) moves its owner
//! — a bone of a rig, or a placement — towards what it asks, by its influence (0…1). Bones: `ik` (two bones by the law
//! of cosines, more by FABRIK), `lookat`, `copy`, `limit`, `childof`; placements: the same and `path`.
//! The page hands in what lives in the model through [`RigCtx`] / [`ObjCtx`]. Pure maths.

use std::collections::HashMap;

use crate::anim_math::{
    M16, Q4, V3, add3, compose, cross3, decompose, dot3, euler_to_quat, len3, qmul, quat_to_euler, scale3, slerp, sub3,
};
use crate::anim_rig::{Bone, Pose, Posed, Rig, bone_rest, inv, mul, order, point, pose_local, pose_matrices};

/// What a constraint points at.
#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    /// a bone of rig `rig`
    Bone { rig: String, bone: String },
    /// a point in the mesh's own coordinates (bones) or the world (placements)
    Point(V3),
    /// a placement by path
    Obj(Vec<f64>),
}

/// Per-axis `[min, max]` limits (`None` = free), for place, turn (XYZ °) and size.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Limits {
    pub location: Option<[Option<[f64; 2]>; 3]>,
    pub rotation: Option<[Option<[f64; 2]>; 3]>,
    pub scale: Option<[Option<[f64; 2]>; 3]>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Constraint {
    pub id: String,
    /// `bone:<rig>/<bone>` or `obj:<path>`
    pub owner: String,
    pub on: bool,
    /// "ik" | "lookat" | "copy" | "limit" | "childof" | "path"
    pub kind: String,
    pub influence: f64,
    pub target: Option<Target>,
    pub pole: Option<Target>,
    pub chain: usize,
    pub iterations: Option<usize>,
    pub axis: Option<String>,
    pub up: Option<String>,
    /// copy: place / turn / size
    pub mix: [bool; 3],
    pub limits: Limits,
    pub inverse: Option<M16>,
    pub offset: f64,
    pub follow: bool,
}

fn norm(a: V3) -> V3 {
    let l = len3(a);
    if l > 1e-12 { scale3(a, 1.0 / l) } else { [0.0; 3] }
}
fn axis_vec(a: &str) -> V3 {
    match a {
        "+x" => [1.0, 0.0, 0.0],
        "-x" => [-1.0, 0.0, 0.0],
        "+y" => [0.0, 1.0, 0.0],
        "-y" => [0.0, -1.0, 0.0],
        "+z" => [0.0, 0.0, 1.0],
        "-z" => [0.0, 0.0, -1.0],
        // an unknown axis is `undefined` in the JS and throws there; the least surprising answer here is no turn
        _ => [0.0; 3],
    }
}
fn col(m: &M16, c: usize) -> V3 {
    [m[c * 4], m[c * 4 + 1], m[c * 4 + 2]]
}
fn trs(t: V3, q: Q4, s: V3) -> M16 {
    compose(t, q, s)
}

/// The shortest turn taking unit vector u onto unit vector v (a quaternion).
pub fn swing(u: V3, v: V3) -> Q4 {
    let d = dot3(u, v);
    if d > 1.0 - 1e-12 {
        return [0.0, 0.0, 0.0, 1.0];
    }
    if d < -1.0 + 1e-12 {
        let ax = norm(if u[0].abs() < 0.9 { cross3(u, [1.0, 0.0, 0.0]) } else { cross3(u, [0.0, 1.0, 0.0]) });
        return [ax[0], ax[1], ax[2], 0.0];
    }
    let c = cross3(u, v);
    let w = 1.0 + d;
    let l = crate::js::hypot(&[c[0], c[1], c[2], w]);
    [c[0] / l, c[1] / l, c[2] / l, w / l]
}

/// A matrix turned by quaternion q about point o (its scale and the rest kept).
pub fn turn_about(m: &M16, q: Q4, o: V3) -> M16 {
    let one = [1.0; 3];
    let id: Q4 = [0.0, 0.0, 0.0, 1.0];
    let r = trs([0.0; 3], q, one);
    let t1 = trs(o, id, one);
    let t0 = trs(scale3(o, -1.0), id, one);
    mul(&t1, &mul(&r, &mul(&t0, m)))
}

/// Two bones from `a` with lengths l1, l2 reaching for `target`: the elbow (bent towards `pole_dir`) and the end.
pub fn two_bone_ik(a: V3, l1: f64, l2: f64, target: V3, pole_dir: Option<V3>) -> (V3, V3) {
    let to_t = sub3(target, a);
    let d_raw = len3(to_t);
    let dir = if d_raw > 1e-12 { scale3(to_t, 1.0 / d_raw) } else { [0.0, 0.0, 1.0] };
    let lo = (l1 - l2).abs() + 1e-9;
    let d = d_raw.max(lo).min(l1 + l2 - 1e-9);
    let pd = pole_dir.unwrap_or([0.0; 3]);
    let mut n = sub3(pd, scale3(dir, dot3(pd, dir)));
    if len3(n) < 1e-9 {
        n = if dir[2].abs() < 0.9 { cross3(dir, [0.0, 0.0, 1.0]) } else { cross3(dir, [1.0, 0.0, 0.0]) };
    }
    n = norm(n);
    let cos_a = ((l1 * l1 + d * d - l2 * l2) / (2.0 * l1 * d)).clamp(-1.0, 1.0);
    let sin_a = (1.0 - cos_a * cos_a).sqrt();
    let elbow = add3(a, add3(scale3(dir, l1 * cos_a), scale3(n, l1 * sin_a)));
    (elbow, add3(a, scale3(dir, d)))
}

/// FABRIK: joints p0…pn (p0 stays), segment lengths, a target for pn → new joints.
pub fn fabrik(joints: &[V3], lengths: &[f64], target: V3, iterations: usize) -> Vec<V3> {
    let mut p: Vec<V3> = joints.to_vec();
    let n = p.len().saturating_sub(1);
    if p.is_empty() {
        return p;
    }
    let root = p[0];
    let mut total = 0.0;
    for x in lengths {
        total += *x;
    }
    if len3(sub3(target, root)) >= total {
        let d = norm(sub3(target, root));
        for i in 1..=n {
            p[i] = add3(p[i - 1], scale3(d, lengths[i - 1]));
        }
        return p;
    }
    for _ in 0..iterations {
        p[n] = target;
        for i in (0..n).rev() {
            p[i] = add3(p[i + 1], scale3(norm(sub3(p[i], p[i + 1])), lengths[i]));
        }
        p[0] = root;
        for i in 1..=n {
            p[i] = add3(p[i - 1], scale3(norm(sub3(p[i], p[i - 1])), lengths[i - 1]));
        }
        if len3(sub3(p[n], target)) < 1e-7 {
            break;
        }
    }
    p
}

/// A point k (0…1) of the way along a polyline (`pts`: x, y, z …) by length, and the direction there.
pub fn along_path(pts: &[f64], closed: bool, k: f64) -> Option<(V3, V3)> {
    let n = pts.len() / 3;
    if n < 2 {
        return None;
    }
    let pp = |i: usize| -> V3 {
        let j = i % n;
        [pts[j * 3], pts[j * 3 + 1], pts[j * 3 + 2]]
    };
    let segs = if closed { n } else { n - 1 };
    let mut l = Vec::with_capacity(segs);
    let mut total = 0.0;
    for i in 0..segs {
        let x = len3(sub3(pp(i + 1), pp(i)));
        l.push(x);
        total += x;
    }
    if total <= 0.0 {
        return Some((pp(0), [0.0, 1.0, 0.0]));
    }
    let mut s = k.min(1.0).max(0.0) * total;
    for i in 0..segs {
        if s <= l[i] || i == segs - 1 {
            let f = if l[i] > 0.0 { (s / l[i]).min(1.0) } else { 0.0 };
            let (a, b) = (pp(i), pp(i + 1));
            return Some((add3(a, scale3(sub3(b, a), f)), norm(sub3(b, a))));
        }
        s -= l[i];
    }
    None
}

/// A matrix whose `axis` points along d (up kept as near `up_axis` → world +Z as it can), its place and scale from m.
pub fn aim(m: &M16, d: V3, axis: &str, up_axis: &str) -> M16 {
    let dd = decompose(m);
    let cur = norm(point(&trs([0.0; 3], dd.q, [1.0; 3]), axis_vec(axis)));
    let q1 = swing(cur, norm(d));
    let mut q = qmul(q1, dd.q);
    let r = trs([0.0; 3], q, [1.0; 3]);
    let up = point(&r, axis_vec(up_axis));
    let dn = norm(d);
    let want = sub3([0.0, 0.0, 1.0], scale3(dn, dot3([0.0, 0.0, 1.0], dn)));
    let have = sub3(up, scale3(dn, dot3(up, dn)));
    // the JS compares the second characters of the two axis names (`axis[1] !== upAxis[1]`)
    let c1 = axis.chars().nth(1);
    let c2 = up_axis.chars().nth(1);
    if len3(want) > 1e-6 && len3(have) > 1e-6 && c1 != c2 {
        q = qmul(swing(norm(have), norm(want)), q);
    }
    trs(dd.t, q, dd.s)
}

/// Blend two matrices (place, turn, size) by k.
pub fn blend(a: &M16, b: &M16, k: f64) -> M16 {
    if k >= 1.0 {
        return *b;
    }
    if k <= 0.0 {
        return *a;
    }
    let (aa, bb) = (decompose(a), decompose(b));
    let lerp = |x: V3, y: V3| [x[0] + (y[0] - x[0]) * k, x[1] + (y[1] - x[1]) * k, x[2] + (y[2] - x[2]) * k];
    trs(lerp(aa.t, bb.t), slerp(aa.q, bb.q, k), lerp(aa.s, bb.s))
}

/// The decomposed matrix with each of place, turn (XYZ °) and size clamped to its limits.
pub fn clamp_trs(m: &M16, lim: &Limits, near: Option<V3>) -> Pose {
    let d = decompose(m);
    let e = quat_to_euler(d.q, near);
    let c3 = |v: V3, r: &Option<[Option<[f64; 2]>; 3]>| -> V3 {
        let mut o = v;
        for i in 0..3 {
            if let Some(Some(rr)) = r.as_ref().map(|a| a[i]) {
                o[i] = v[i].max(rr[0]).min(rr[1]);
            }
        }
        o
    };
    Pose { location: Some(c3(d.t, &lim.location)), rotation: Some(c3(e, &lim.rotation)), scale: Some(c3(d.s, &lim.scale)) }
}

fn mix_copy(w: &M16, m: &M16, mix: [bool; 3]) -> M16 {
    let (a, b) = (decompose(w), decompose(m));
    trs(if mix[0] { b.t } else { a.t }, if mix[1] { b.q } else { a.q }, if mix[2] { b.s } else { a.s })
}

/// What `solveRig` needs from the model (targets in the rig's mesh coordinates).
pub trait RigCtx {
    fn influence(&self, _c: &Constraint) -> Option<f64> {
        None
    }
    fn point(&self, _t: &Target) -> Option<V3> {
        None
    }
    fn matrix(&self, _t: &Target) -> Option<M16> {
        None
    }
}
/// A context that knows nothing (the JS default `ctx = {}`).
pub struct NoCtx;
impl RigCtx for NoCtx {}

pub struct Solved {
    pub world: HashMap<String, M16>,
    pub skin: HashMap<String, M16>,
    pub rest: HashMap<String, M16>,
    pub locals: HashMap<String, M16>,
}

fn parent_rel(b: &Bone, world: &HashMap<String, M16>, rest: &HashMap<String, M16>) -> M16 {
    if !b.parent.is_empty() {
        if let Some(pw) = world.get(&b.parent) {
            return mul(pw, &mul(&inv(&rest[&b.parent]), &rest[&b.id]));
        }
    }
    rest[&b.id]
}
fn worlds(ord: &[&Bone], locals: &HashMap<String, M16>, rest: &HashMap<String, M16>) -> HashMap<String, M16> {
    let mut w: HashMap<String, M16> = HashMap::new();
    for b in ord {
        let p = parent_rel(b, &w, rest);
        w.insert(b.id.clone(), mul(&p, &locals[&b.id]));
    }
    w
}

/// `solveRig(rig, poseOf, cons, ctx)`: the bones' constraints, in list order, on top of the pose.
pub fn solve_rig(rig: &Rig, pose_of: &dyn Fn(&str) -> Option<Pose>, cons: &[Constraint], ctx: &dyn RigCtx) -> Solved {
    let rest: HashMap<String, M16> = rig.bones.iter().map(|b| (b.id.clone(), bone_rest(b))).collect();
    let ord = order(rig);
    let by_id: HashMap<&str, &Bone> = rig.bones.iter().map(|b| (b.id.as_str(), b)).collect();
    let mut locals: HashMap<String, M16> = HashMap::new();
    for b in &rig.bones {
        let p = pose_of(&b.id).unwrap_or_default();
        locals.insert(b.id.clone(), pose_local(&p));
    }
    let mut world = worlds(&ord, &locals, &rest);
    let length_of = |b: &Bone| len3(sub3(b.tail, b.head));
    for c in cons {
        if !c.on {
            continue;
        }
        let id = match c.owner.find('/') {
            Some(i) => &c.owner[i + 1..],
            // `indexOf` = -1 → slice(0): the whole owner
            None => c.owner.as_str(),
        };
        let Some(&b) = by_id.get(id) else { continue };
        let k = ctx.influence(c).unwrap_or(c.influence);
        if !(k > 0.0) {
            continue;
        }
        let head = |world: &HashMap<String, M16>, id: &str| point(&world[id], [0.0; 3]);
        let tip = |world: &HashMap<String, M16>, id: &str| point(&world[id], [0.0, length_of(by_id[id]), 0.0]);
        let pt_of = |world: &HashMap<String, M16>, x: &Option<Target>| -> Option<V3> {
            match x.as_ref()? {
                Target::Bone { rig: r, bone } if *r == rig.id => by_id.get(bone.as_str()).map(|_| head(world, bone)),
                Target::Point(p) => Some(*p),
                other => ctx.point(other),
            }
        };
        let tgt_matrix = |world: &HashMap<String, M16>| -> Option<M16> {
            match c.target.as_ref()? {
                Target::Bone { rig: r, bone } if *r == rig.id => world.get(bone).copied(),
                Target::Point(p) => Some(trs(*p, [0.0, 0.0, 0.0, 1.0], [1.0; 3])),
                other => ctx.matrix(other),
            }
        };
        // give bone x a new world matrix (by influence k): its local is worked back from its parent's
        let set_world = |world: &mut HashMap<String, M16>, locals: &mut HashMap<String, M16>, x: &Bone, w: &M16| {
            let l = mul(&inv(&parent_rel(x, world, &rest)), w);
            let nl = blend(&locals[&x.id], &l, k);
            locals.insert(x.id.clone(), nl);
            *world = worlds(&ord, locals, &rest);
        };
        match c.kind.as_str() {
            "ik" => {
                let Some(t) = pt_of(&world, &c.target) else { continue };
                let mut chain: Vec<&Bone> = vec![b];
                while chain.len() < c.chain && !chain[0].parent.is_empty() && by_id.contains_key(chain[0].parent.as_str()) {
                    let p = by_id[chain[0].parent.as_str()];
                    chain.insert(0, p);
                }
                let mut joints: Vec<V3> = chain.iter().map(|x| head(&world, &x.id)).collect();
                joints.push(tip(&world, &b.id));
                let lengths: Vec<f64> = chain.iter().map(|x| length_of(x)).collect();
                let next: Vec<V3> = if chain.len() == 2 {
                    let pole = pt_of(&world, &c.pole);
                    let u = norm(sub3(joints[2], joints[0]));
                    let on = add3(joints[0], scale3(u, dot3(sub3(joints[1], joints[0]), u)));
                    let bend_now = sub3(joints[1], on);
                    let pd = match pole {
                        Some(p) => sub3(p, joints[0]),
                        None => bend_now,
                    };
                    let (elbow, end) = two_bone_ik(joints[0], lengths[0], lengths[1], t, Some(pd));
                    vec![joints[0], elbow, end]
                } else if chain.len() == 1 {
                    vec![joints[0], add3(joints[0], scale3(norm(sub3(t, joints[0])), lengths[0]))]
                } else {
                    fabrik(&joints, &lengths, t, c.iterations.unwrap_or(12))
                };
                for (i, x) in chain.iter().enumerate() {
                    let w = world[&x.id];
                    let from = norm(col(&w, 1));
                    let to = norm(sub3(next[i + 1], head(&world, &x.id)));
                    let h = head(&world, &x.id);
                    let nw = turn_about(&w, swing(from, to), h);
                    set_world(&mut world, &mut locals, x, &nw);
                }
            }
            "lookat" => {
                let Some(t) = pt_of(&world, &c.target) else { continue };
                let nw =
                    aim(&world[&b.id], sub3(t, head(&world, &b.id)), c.axis.as_deref().unwrap_or("+y"), c.up.as_deref().unwrap_or("+z"));
                set_world(&mut world, &mut locals, b, &nw);
            }
            "copy" => {
                let Some(m) = tgt_matrix(&world) else { continue };
                let nw = mix_copy(&world[&b.id], &m, c.mix);
                set_world(&mut world, &mut locals, b, &nw);
            }
            "limit" => {
                let p = pose_of(&b.id).unwrap_or_default();
                let x = clamp_trs(&locals[&b.id], &c.limits, Some(p.rotation.unwrap_or([0.0; 3])));
                let target =
                    trs(x.location.unwrap_or([0.0; 3]), euler_to_quat(x.rotation.unwrap_or([0.0; 3])), x.scale.unwrap_or([1.0; 3]));
                let nl = blend(&locals[&b.id], &target, k);
                locals.insert(b.id.clone(), nl);
                world = worlds(&ord, &locals, &rest);
            }
            "childof" => {
                let Some(m) = tgt_matrix(&world) else { continue };
                let inverse = c.inverse.unwrap_or_else(|| inv(&m));
                let nw = mul(&m, &mul(&inverse, &world[&b.id]));
                set_world(&mut world, &mut locals, b, &nw);
            }
            _ => {}
        }
    }
    let skin: HashMap<String, M16> = rig.bones.iter().map(|x| (x.id.clone(), mul(&world[&x.id], &inv(&rest[&x.id])))).collect();
    Solved { world, skin, rest, locals }
}

/// A curve object's line in world coordinates, as one polyline.
pub struct Curve {
    pub pts: Vec<f64>,
    pub closed: bool,
}

/// What `solveObjects` needs from the model.
pub trait ObjCtx {
    /// the placement's own matrix (keys or rest)
    fn local(&self, path: &[f64]) -> Option<M16>;
    fn parent_world(&self, path: &[f64], cur: &Poses) -> M16;
    fn point(&self, t: &Target, cur: &Poses) -> Option<V3>;
    fn matrix(&self, t: &Target, cur: &Poses) -> Option<M16>;
    fn curve(&self, path: &[f64], cur: &Poses) -> Option<Curve>;
}

/// Matrices by placement key, in the order they were first set (a JS `Map`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Poses(pub Vec<(String, M16)>);
impl Poses {
    pub fn get(&self, k: &str) -> Option<&M16> {
        self.0.iter().find(|(a, _)| a == k).map(|(_, m)| m)
    }
    pub fn set(&mut self, k: &str, m: M16) {
        match self.0.iter_mut().find(|(a, _)| a == k) {
            Some(e) => e.1 = m,
            None => self.0.push((k.to_string(), m)),
        }
    }
}

/// Animated values by `cns:<id>|influence` / `cns:<id>|offset` (the first number of each).
pub type Vals = HashMap<String, Vec<f64>>;

fn obj_key(t: &Target) -> Option<String> {
    match t {
        Target::Obj(p) => Some(crate::anim_math::path_key(p)),
        _ => None,
    }
}

/// `solveObjects(anim, poses, vals, ctx)`: every constrained placement's new local matrix (owners whose targets are
/// themselves constrained run after them).
pub fn solve_objects(constraints: &[Constraint], poses: &Poses, vals: Option<&Vals>, ctx: &dyn ObjCtx) -> Poses {
    let mut out = Poses::default();
    let all: Vec<&Constraint> = constraints.iter().filter(|c| c.on && c.owner.starts_with("obj:")).collect();
    if all.is_empty() {
        return out;
    }
    let mut owners: Vec<String> = Vec::new();
    for c in &all {
        let o = c.owner[4..].to_string();
        if !owners.contains(&o) {
            owners.push(o);
        }
    }
    let mut deps: HashMap<String, Vec<String>> = owners.iter().map(|o| (o.clone(), Vec::new())).collect();
    for c in &all {
        for x in [&c.target, &c.pole].into_iter().flatten() {
            if let Some(k) = obj_key(x) {
                let me = c.owner[4..].to_string();
                if deps.contains_key(&k) && k != me {
                    if let Some(l) = deps.get_mut(&me) {
                        if !l.contains(&k) {
                            l.push(k);
                        }
                    }
                }
            }
        }
    }
    let mut sorted: Vec<String> = Vec::new();
    let mut state: HashMap<String, u8> = HashMap::new();
    fn visit(o: &str, deps: &HashMap<String, Vec<String>>, state: &mut HashMap<String, u8>, sorted: &mut Vec<String>) {
        if matches!(state.get(o), Some(1) | Some(2)) {
            return;
        }
        state.insert(o.to_string(), 1);
        if let Some(d) = deps.get(o) {
            for x in d {
                visit(x, deps, state, sorted);
            }
        }
        state.insert(o.to_string(), 2);
        sorted.push(o.to_string());
    }
    for o in &owners {
        visit(o, &deps, &mut state, &mut sorted);
    }
    let cons: Vec<&Constraint> = sorted.iter().flat_map(|o| all.iter().filter(move |c| &c.owner[4..] == o.as_str()).copied()).collect();
    let mut cur = poses.clone();
    for c in cons {
        let key = c.owner[4..].to_string();
        let path: Vec<f64> = key.split('/').map(crate::js::str_num).collect();
        let k = match vals.and_then(|v| v.get(&format!("cns:{}|influence", c.id))) {
            Some(v) => v.first().copied().unwrap_or(f64::NAN),
            None => c.influence,
        };
        if !(k > 0.0) {
            continue;
        }
        let l = match cur.get(&key).copied().or_else(|| ctx.local(&path)) {
            Some(l) => l,
            None => continue,
        };
        let pw = ctx.parent_world(&path, &cur);
        let w = mul(&pw, &l);
        let mut n: Option<M16> = None;
        match c.kind.as_str() {
            "lookat" => {
                if let Some(t) = c.target.as_ref().and_then(|t| ctx.point(t, &cur)) {
                    n = Some(aim(&w, sub3(t, col(&w, 3)), c.axis.as_deref().unwrap_or("+y"), c.up.as_deref().unwrap_or("+z")));
                }
            }
            "copy" => {
                if let Some(m) = c.target.as_ref().and_then(|t| ctx.matrix(t, &cur)) {
                    n = Some(mix_copy(&w, &m, c.mix));
                }
            }
            "limit" => {
                let x = clamp_trs(&l, &c.limits, None);
                let nm = blend(
                    &l,
                    &trs(x.location.unwrap_or([0.0; 3]), euler_to_quat(x.rotation.unwrap_or([0.0; 3])), x.scale.unwrap_or([1.0; 3])),
                    k,
                );
                cur.set(&key, nm);
                out.set(&key, nm);
                continue;
            }
            "childof" => {
                if let Some(m) = c.target.as_ref().and_then(|t| ctx.matrix(t, &cur)) {
                    let inverse = c.inverse.unwrap_or_else(|| inv(&m));
                    n = Some(mul(&m, &mul(&inverse, &w)));
                }
            }
            "path" => {
                let cv = match &c.target {
                    Some(Target::Obj(p)) => ctx.curve(p, &cur),
                    _ => None,
                };
                let off = match vals.and_then(|v| v.get(&format!("cns:{}|offset", c.id))) {
                    Some(v) => v.first().copied().unwrap_or(f64::NAN),
                    None => c.offset,
                };
                if let Some((p, d)) = cv.and_then(|cv| along_path(&cv.pts, cv.closed, off)) {
                    let dd = decompose(&w);
                    let mut nm = trs(p, dd.q, dd.s);
                    if c.follow {
                        nm = aim(&nm, d, c.axis.as_deref().unwrap_or("+y"), c.up.as_deref().unwrap_or("+z"));
                    }
                    n = Some(nm);
                }
            }
            _ => {}
        }
        let Some(n) = n else { continue };
        let next = blend(&l, &mul(&inv(&pw), &n), k);
        cur.set(&key, next);
        out.set(&key, next);
    }
    out
}

/// deform.js `rigWorld(rg, anim, vals, ctx)`: a rig's bones at the values — its pose, then its bone constraints.
/// `constraints` is the animation's whole list; `pose_of` is `bonePose(vals, rig.id, bone)`.
pub fn rig_world(rig: &Rig, constraints: &[Constraint], pose_of: &dyn Fn(&str) -> Option<Pose>, ctx: Option<&dyn RigCtx>) -> Posed {
    let pre = format!("bone:{}/", rig.id);
    let cons: Vec<Constraint> = constraints.iter().filter(|c| c.on && c.owner.starts_with(&pre)).cloned().collect();
    if cons.is_empty() {
        return pose_matrices(rig, pose_of);
    }
    let s = match ctx {
        Some(c) => solve_rig(rig, pose_of, &cons, c),
        None => solve_rig(rig, pose_of, &cons, &NoCtx),
    };
    Posed { world: s.world, skin: s.skin, rest: s.rest }
}
