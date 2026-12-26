//! anim/rig.js — armatures and skinning (0.7 AN.2). The sums, with no DOM: a bone's rest frame, the pose matrices,
//! the packed weights (the strongest bones per vertex), linear and dual-quaternion skinning, the bone points.
//!
//! Bones are in the mesh's own coordinates: its Y axis runs head → tail, its Z axis is the mesh's +Z made square to Y
//! (+Y when the bone is upright), turned by `roll` about Y; X completes it. The weights live on the mesh as one vertex
//! layer per bone, `weight.<bone id>`. Spec gap: the JS caches `packWeights` per mesh (a WeakMap keyed on the mesh's
//! version counters); the cache changes no result and is not kept here.

use std::collections::HashMap;

use crate::anim_math::{IDENT, M16, V3, compose, cross3, decompose, dot3, euler_to_quat, len3, sub3, unit3};
use crate::mesh_ws::Mesh;

#[derive(Clone, Debug, PartialEq)]
pub struct Bone {
    pub id: String,
    pub name: String,
    /// "" = none
    pub parent: String,
    pub head: V3,
    pub tail: V3,
    /// degrees
    pub roll: f64,
    /// `deform: false` in the JS turns the bone's weights off; everything else deforms
    pub deform: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Rig {
    pub id: String,
    pub name: String,
    pub def: String,
    /// "lbs" | "dqs"
    pub mode: String,
    pub bones: Vec<Bone>,
}

/// One bone's pose: location, rotation (XYZ degrees), scale; `None` fields read as rest.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pose {
    pub location: Option<V3>,
    pub rotation: Option<V3>,
    pub scale: Option<V3>,
}

/// Column-major 4×4 product a × b.
pub fn mul(a: &M16, b: &M16) -> M16 {
    let mut o = [0.0; 16];
    for c in 0..4 {
        for r in 0..4 {
            o[c * 4 + r] = a[r] * b[c * 4] + a[4 + r] * b[c * 4 + 1] + a[8 + r] * b[c * 4 + 2] + a[12 + r] * b[c * 4 + 3];
        }
    }
    o
}

/// Inverse of a rotation-scale-translation matrix, the general way (identity for a singular one).
pub fn inv(m: &M16) -> M16 {
    let [a00, a01, a02, a03, a10, a11, a12, a13, a20, a21, a22, a23, a30, a31, a32, a33] = *m;
    let b00 = a00 * a11 - a01 * a10;
    let b01 = a00 * a12 - a02 * a10;
    let b02 = a00 * a13 - a03 * a10;
    let b03 = a01 * a12 - a02 * a11;
    let b04 = a01 * a13 - a03 * a11;
    let b05 = a02 * a13 - a03 * a12;
    let b06 = a20 * a31 - a21 * a30;
    let b07 = a20 * a32 - a22 * a30;
    let b08 = a20 * a33 - a23 * a30;
    let b09 = a21 * a32 - a22 * a31;
    let b10 = a21 * a33 - a23 * a31;
    let b11 = a22 * a33 - a23 * a32;
    let mut d = b00 * b11 - b01 * b10 + b02 * b09 + b03 * b08 - b04 * b07 + b05 * b06;
    if d == 0.0 || d.is_nan() {
        return IDENT;
    }
    d = 1.0 / d;
    [
        (a11 * b11 - a12 * b10 + a13 * b09) * d,
        (a02 * b10 - a01 * b11 - a03 * b09) * d,
        (a31 * b05 - a32 * b04 + a33 * b03) * d,
        (a22 * b04 - a21 * b05 - a23 * b03) * d,
        (a12 * b08 - a10 * b11 - a13 * b07) * d,
        (a00 * b11 - a02 * b08 + a03 * b07) * d,
        (a32 * b02 - a30 * b05 - a33 * b01) * d,
        (a20 * b05 - a22 * b02 + a23 * b01) * d,
        (a10 * b10 - a11 * b08 + a13 * b06) * d,
        (a01 * b08 - a00 * b10 - a03 * b06) * d,
        (a30 * b04 - a31 * b02 + a33 * b00) * d,
        (a21 * b02 - a20 * b04 - a23 * b00) * d,
        (a11 * b07 - a10 * b09 - a12 * b06) * d,
        (a00 * b09 - a01 * b07 + a02 * b06) * d,
        (a31 * b01 - a30 * b03 - a32 * b00) * d,
        (a20 * b03 - a21 * b01 + a22 * b00) * d,
    ]
}

/// `point(m, p)`: p through the matrix.
pub fn point(m: &M16, p: V3) -> V3 {
    [
        m[0] * p[0] + m[4] * p[1] + m[8] * p[2] + m[12],
        m[1] * p[0] + m[5] * p[1] + m[9] * p[2] + m[13],
        m[2] * p[0] + m[6] * p[1] + m[10] * p[2] + m[14],
    ]
}

/// A bone's rest frame → mesh.
pub fn bone_rest(b: &Bone) -> M16 {
    let y = unit3(sub3(b.tail, b.head));
    let up: V3 = if y[2].abs() < 0.999 { [0.0, 0.0, 1.0] } else { [0.0, 1.0, 0.0] };
    let d = dot3(up, y);
    let mut z = unit3(sub3(up, [y[0] * d, y[1] * d, y[2] * d]));
    let mut x = cross3(y, z);
    if b.roll != 0.0 && !b.roll.is_nan() {
        use crate::jsmath::JsMath;
        let r = (b.roll * std::f64::consts::PI) / 180.0;
        let (c, s) = (r.jcos(), r.jsin());
        let x2 = [x[0] * c - z[0] * s, x[1] * c - z[1] * s, x[2] * c - z[2] * s];
        let z2 = [x[0] * s + z[0] * c, x[1] * s + z[1] * c, x[2] * s + z[2] * c];
        x = x2;
        z = z2;
    }
    [x[0], x[1], x[2], 0.0, y[0], y[1], y[2], 0.0, z[0], z[1], z[2], 0.0, b.head[0], b.head[1], b.head[2], 1.0]
}

/// Bones with every parent before its children (a parent chain deeper than 256 stops there, as the JS does).
pub fn order(rig: &Rig) -> Vec<&Bone> {
    let mut by: HashMap<&str, &Bone> = HashMap::new();
    for b in &rig.bones {
        by.insert(b.id.as_str(), b);
    }
    let mut out: Vec<&Bone> = Vec::new();
    let mut seen: std::collections::HashSet<&str> = std::collections::HashSet::new();
    fn visit<'a>(
        b: &'a Bone,
        depth: usize,
        by: &HashMap<&'a str, &'a Bone>,
        seen: &mut std::collections::HashSet<&'a str>,
        out: &mut Vec<&'a Bone>,
    ) {
        if seen.contains(b.id.as_str()) || depth > 256 {
            return;
        }
        if !b.parent.is_empty() {
            if let Some(p) = by.get(b.parent.as_str()) {
                visit(p, depth + 1, by, seen, out);
            }
        }
        seen.insert(b.id.as_str());
        out.push(b);
    }
    for b in &rig.bones {
        visit(b, 0, &by, &mut seen, &mut out);
    }
    out
}

/// `restMatrices(rig)` → (id, matrix) in bone order (the JS Map's order).
pub fn rest_matrices(rig: &Rig) -> Vec<(String, M16)> {
    rig.bones.iter().map(|b| (b.id.clone(), bone_rest(b))).collect()
}

/// A bone's local pose matrix.
pub fn pose_local(p: &Pose) -> M16 {
    compose(p.location.unwrap_or([0.0; 3]), euler_to_quat(p.rotation.unwrap_or([0.0; 3])), p.scale.unwrap_or([1.0; 3]))
}

pub struct Posed {
    pub world: HashMap<String, M16>,
    pub skin: HashMap<String, M16>,
    pub rest: HashMap<String, M16>,
}

/// World: the posed bone frame → mesh; skin: rest mesh → posed mesh (world × rest⁻¹).
pub fn pose_matrices(rig: &Rig, pose_of: &dyn Fn(&str) -> Option<Pose>) -> Posed {
    let rest: HashMap<String, M16> = rest_matrices(rig).into_iter().collect();
    let mut world: HashMap<String, M16> = HashMap::new();
    let mut skin: HashMap<String, M16> = HashMap::new();
    for b in order(rig) {
        let p = pose_of(&b.id).unwrap_or_default();
        let local = pose_local(&p);
        let r = rest[&b.id];
        let w = match (!b.parent.is_empty()).then(|| world.get(&b.parent)).flatten() {
            Some(pw) => mul(&mul(pw, &mul(&inv(&rest[&b.parent]), &r)), &local),
            None => mul(&r, &local),
        };
        skin.insert(b.id.clone(), mul(&w, &inv(&r)));
        world.insert(b.id.clone(), w);
    }
    Posed { world, skin, rest }
}

/// The skin matrices flat, 16 per bone in `rig.bones` order (identity for a bone with no matrix).
pub fn skin_matrix_array(rig: &Rig, skin: &HashMap<String, M16>) -> Vec<f64> {
    let mut out = Vec::with_capacity(16 * rig.bones.len());
    for b in &rig.bones {
        out.extend_from_slice(skin.get(&b.id).unwrap_or(&IDENT));
    }
    out
}

#[derive(Clone, Debug, PartialEq)]
pub struct BonePoints {
    pub id: String,
    pub head: V3,
    pub tail: V3,
}
/// The bones' head and tail, posed, in mesh coordinates.
pub fn bone_points(rig: &Rig, world: &HashMap<String, M16>) -> Vec<BonePoints> {
    rig.bones
        .iter()
        .map(|b| {
            let w = world.get(&b.id).unwrap_or(&IDENT);
            let l = len3(sub3(b.tail, b.head));
            BonePoints { id: b.id.clone(), head: point(w, [0.0; 3]), tail: point(w, [0.0, l, 0.0]) }
        })
        .collect()
}

/// The strongest `max` bones per vertex, normalised (joint −1 = none).
#[derive(Clone, Debug, PartialEq)]
pub struct Packed {
    pub joints: Vec<i32>,
    pub weights: Vec<f32>,
    pub n: usize,
    pub max: usize,
}

pub fn pack_weights(mesh: &Mesh, rig: &Rig, max: usize) -> Packed {
    let n = mesh.nv;
    let mut joints = vec![-1i32; n * max];
    let mut weights = vec![0f32; n * max];
    let layers: Vec<(usize, &[f64])> = rig
        .bones
        .iter()
        .enumerate()
        .filter(|(_, b)| b.deform)
        .filter_map(|(i, b)| mesh.attr_array(&format!("weight.{}", b.id)).map(|a| (i, a)))
        .collect();
    let mut bi = vec![-1i32; max];
    let mut bw = vec![0f32; max];
    for v in 0..n {
        let mut k = 0usize;
        bi.fill(-1);
        bw.fill(0.0);
        for &(i, a) in &layers {
            // a Float32Array holds the weight as a float
            let w = a.get(v).copied().unwrap_or(0.0) as f32;
            if !(w > 0.0) {
                continue;
            }
            if k < max {
                bi[k] = i as i32;
                bw[k] = w;
                k += 1;
            } else if max > 0 && w > bw[max - 1] {
                bi[max - 1] = i as i32;
                bw[max - 1] = w;
            } else {
                continue;
            }
            let mut q = k.min(max);
            while q > 1 && bw[q - 1] > bw[q - 2] {
                bw.swap(q - 1, q - 2);
                bi.swap(q - 1, q - 2);
                q -= 1;
            }
        }
        let mut s = 0f64;
        for q in 0..max {
            s += f64::from(bw[q]);
        }
        if s > 0.0 {
            for q in 0..max {
                joints[v * max + q] = bi[q];
                weights[v * max + q] = (f64::from(bw[q]) / s) as f32;
            }
        }
    }
    Packed { joints, weights, n, max }
}

/// The skin: every vertex with weights moves by its bones' matrices, linear (`lbs`) or dual quaternion (`dqs`).
/// `p` holds the points at rest (3 per vertex) and is posed in place.
pub fn skin_points(nv: usize, packed: &Packed, m: &[f64], mode: &str, p: &mut [f64]) {
    let (max, n) = (packed.max, packed.n.min(nv));
    if mode == "dqs" {
        skin_dqs(n, &packed.joints, &packed.weights, max, m, p);
        return;
    }
    for v in 0..n {
        if packed.joints.get(v * max).copied().unwrap_or(-1) < 0 {
            continue;
        }
        let (x, y, z) = (p[v * 3], p[v * 3 + 1], p[v * 3 + 2]);
        let (mut ox, mut oy, mut oz) = (0.0, 0.0, 0.0);
        for q in 0..max {
            let j = packed.joints[v * max + q];
            if j < 0 {
                break;
            }
            let w = f64::from(packed.weights[v * max + q]);
            let o = j as usize * 16;
            ox += w * (m[o] * x + m[o + 4] * y + m[o + 8] * z + m[o + 12]);
            oy += w * (m[o + 1] * x + m[o + 5] * y + m[o + 9] * z + m[o + 13]);
            oz += w * (m[o + 2] * x + m[o + 6] * y + m[o + 10] * z + m[o + 14]);
        }
        p[v * 3] = ox;
        p[v * 3 + 1] = oy;
        p[v * 3 + 2] = oz;
    }
}

/// Each bone's skin matrix as a unit dual quaternion `[qx, qy, qz, qw, dx, dy, dz, dw]` (its size is left out).
pub fn dual_quats(m: &[f64], nb: usize) -> Vec<f64> {
    let mut out = vec![0.0; nb * 8];
    for b in 0..nb {
        let mut mm = [0.0; 16];
        mm.copy_from_slice(&m[b * 16..b * 16 + 16]);
        let d = decompose(&mm);
        let (q, t) = (d.q, d.t);
        let dx = 0.5 * (t[0] * q[3] + t[1] * q[2] - t[2] * q[1]);
        let dy = 0.5 * (-t[0] * q[2] + t[1] * q[3] + t[2] * q[0]);
        let dz = 0.5 * (t[0] * q[1] - t[1] * q[0] + t[2] * q[3]);
        let dw = -0.5 * (t[0] * q[0] + t[1] * q[1] + t[2] * q[2]);
        out[b * 8..b * 8 + 8].copy_from_slice(&[q[0], q[1], q[2], q[3], dx, dy, dz, dw]);
    }
    out
}

/// `skinDQS`: blends each vertex's bones as dual quaternions.
pub fn skin_dqs(n: usize, joints: &[i32], weights: &[f32], max: usize, m: &[f64], p: &mut [f64]) {
    let nb = m.len() / 16;
    let dq = dual_quats(m, nb);
    for v in 0..n {
        let j0 = joints.get(v * max).copied().unwrap_or(-1);
        if j0 < 0 {
            continue;
        }
        let (mut r0, mut r1, mut r2, mut r3, mut d0, mut d1, mut d2, mut d3) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
        let a = j0 as usize * 8;
        for q in 0..max {
            let j = joints[v * max + q];
            if j < 0 {
                break;
            }
            let mut w = f64::from(weights[v * max + q]);
            let o = j as usize * 8;
            if dq[o] * dq[a] + dq[o + 1] * dq[a + 1] + dq[o + 2] * dq[a + 2] + dq[o + 3] * dq[a + 3] < 0.0 {
                w = -w;
            }
            r0 += w * dq[o];
            r1 += w * dq[o + 1];
            r2 += w * dq[o + 2];
            r3 += w * dq[o + 3];
            d0 += w * dq[o + 4];
            d1 += w * dq[o + 5];
            d2 += w * dq[o + 6];
            d3 += w * dq[o + 7];
        }
        let l = crate::js::hypot(&[r0, r1, r2, r3]);
        let l = if l == 0.0 || l.is_nan() { 1.0 } else { l };
        r0 /= l;
        r1 /= l;
        r2 /= l;
        r3 /= l;
        d0 /= l;
        d1 /= l;
        d2 /= l;
        d3 /= l;
        let tx = 2.0 * (-d3 * r0 + d0 * r3 - d1 * r2 + d2 * r1);
        let ty = 2.0 * (-d3 * r1 + d1 * r3 - d2 * r0 + d0 * r2);
        let tz = 2.0 * (-d3 * r2 + d2 * r3 - d0 * r1 + d1 * r0);
        let (x, y, z) = (p[v * 3], p[v * 3 + 1], p[v * 3 + 2]);
        let cx = r1 * z - r2 * y + r3 * x;
        let cy = r2 * x - r0 * z + r3 * y;
        let cz = r0 * y - r1 * x + r3 * z;
        p[v * 3] = x + 2.0 * (r1 * cz - r2 * cy) + tx;
        p[v * 3 + 1] = y + 2.0 * (r2 * cx - r0 * cz) + ty;
        p[v * 3 + 2] = z + 2.0 * (r0 * cy - r1 * cx) + tz;
    }
}

/// skin-gpu.js `packBones(M, mode)`: the bone data the GPU kernel reads, as f32 — 16 floats a bone (lbs) or 8 (dqs).
pub fn pack_bones(m: &[f64], mode: &str) -> Vec<f32> {
    if mode == "dqs" {
        return dual_quats(m, m.len() / 16).into_iter().map(|x| x as f32).collect();
    }
    m.iter().map(|x| *x as f32).collect()
}
