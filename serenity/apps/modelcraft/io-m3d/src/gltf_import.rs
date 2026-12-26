//! io/gltf-import.js: a scene from `gltf_read` into ModelCraft (0.7 XF.1).
//!
//! - **Axes:** glTF is Y up, ModelCraft Z up: points go through C (x, y, z) → (x, −z, y) and node matrices become
//!   C·M·C⁻¹, so every definition is in Z-up coordinates and placements stay as the file has them.
//! - **Meshes** become mesh definitions: one per glTF mesh, every primitive's triangles in one Mesh, vertices welded
//!   where they sit at the same point, the file's per-corner data kept as layers (`normal`, `uv`, `uv.n`, `color`,
//!   `joints` / `weights`). A mesh several nodes use is one definition placed several times; EXT_mesh_gpu_instancing
//!   places it once per instance. Points and lines are counted, not imported.
//! - **Materials:** each primitive's material becomes the faces' paint (its base colour texture as an imported image,
//!   else its base colour); the rest is listed in the report's `materials` with its OpenPBR parameters.
//! - **Skins:** the mesh comes in posed as the file rests; morph targets: the default weights are applied.
//! - **Lights** (KHR_lights_punctual): point and spot lamps become ModelCraft lamps; **cameras** become scenes.
//!
//! Not kept here: the JavaScript sets `def.maps` (a mesh definition's normal / occlusion pictures, 0.14 MW.596) on the
//! definition; `cc_m3d::def::Def` has no such field, so the maps come back in [`GltfImported::maps`] for the caller.

use std::collections::HashMap;

use cc_m3d::Model;
use cc_m3d::js;
use cc_m3d::jsmath::JsMath;
use cc_m3d::mesh_ws::{AttrType, Domain, Mesh};
use cc_m3d::paint::{image_paint, to_base64};
use cc_m3d::pt_spec::linear_to_srgb;
use cc_m3d::vec::{IDENT, M4, P3, apply, apply_dir, cross, len, mmul, norm, sub};
use serde_json::{Map, Value, json};

use crate::Res;
use crate::gltf_read::{Camera, Material, Primitive, Scene, TexTransform, trs};
use crate::i18n::t;
use crate::meshimp::mark_sharp;
use crate::pbr::gltf_to_open_pbr;
use crate::util::skip as skip_into;

/// A skin as `build_mesh` takes it: joint node indices, weights and the inverse bind matrices.
type SkinArg<'a> = Option<(&'a [usize], Option<&'a [f32]>, &'a [Option<M4>])>;

/// Y up → Z up.
const C: M4 = [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0];
/// Z up → Y up.
const CI: M4 = [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, -1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0];
const MAX_DEPTH: usize = 64;

/// `conj(m)` = C·M·C⁻¹.
pub fn conj(m: &M4) -> M4 {
    mmul(&C, &mmul(m, &CI))
}

/// `linearToHex(rgb)`: linear RGB (the first three channels) as '#rrggbb'.
pub fn linear_to_hex(rgb: &[f64]) -> String {
    let mut s = String::from("#");
    for k in 0..3 {
        let c = rgb.get(k).copied().unwrap_or(f64::NAN);
        let v = js::round(js::min(1.0, js::max(0.0, linear_to_srgb(c))) * 255.0);
        // toString(16).padStart(2, '0') of 0..255 (NaN: "NaN")
        if v.is_nan() {
            s.push_str("NaN");
        } else {
            s.push_str(&format!("{:02x}", v as i64));
        }
    }
    s
}

/// `cleanName(s, d)`: control characters → spaces, trimmed, at most 120 units; empty → the default → "Import".
pub fn clean_name(s: &str, d: Option<&str>) -> String {
    let pick = if !s.is_empty() { s } else { d.filter(|x| !x.is_empty()).unwrap_or("Import") };
    let cleaned: String = pick.chars().map(|c| if (c as u32) < 0x20 || c as u32 == 0x7f { ' ' } else { c }).collect();
    let cut = js::slice16(js::trim(&cleaned), 120);
    if !cut.is_empty() { cut } else { d.filter(|x| !x.is_empty()).unwrap_or("Import").to_string() }
}

/// What `importGltfScene` returns: the group (not placed), its report, and the pictures each mesh definition asked to keep.
#[derive(Clone, Debug)]
pub struct GltfImported {
    pub def: String,
    pub report: Map<String, Value>,
    /// (mesh definition id, `{normal?: image id, occlusion?: image id, set?: "uv.1"}`): `def.maps` of 0.14 MW.596
    pub maps: Vec<(String, Map<String, Value>)>,
}

/// `summary(m)`: what a material was (report.materials: for tests and the log, never shown as is).
pub fn summary(m: &Material) -> Value {
    let mut parts: Vec<String> = Vec::new();
    if m.metallic > 0.01 {
        parts.push(format!("metal {}", js::to_fixed(m.metallic, 2)));
    }
    parts.push(format!("rough {}", js::to_fixed(m.roughness, 2)));
    if js::truthy(m.transmission) {
        parts.push("transmission".into());
    }
    if m.volume.is_some() {
        parts.push("volume".into());
    }
    if m.clearcoat.is_some() {
        parts.push("clearcoat".into());
    }
    if m.sheen.is_some() {
        parts.push("sheen".into());
    }
    if m.specular.is_some() {
        parts.push("specular".into());
    }
    if m.iridescence.is_some() {
        parts.push("iridescence".into());
    }
    if m.anisotropy.is_some() {
        parts.push("anisotropy".into());
    }
    if m.emissive.iter().any(|v| *v > 0.0) {
        parts.push("emissive".into());
    }
    if m.normal_tex.is_some() {
        parts.push("normal map".into());
    }
    if m.alpha_mode != "OPAQUE" {
        parts.push(m.alpha_mode.to_lowercase());
    }
    if m.unlit {
        parts.push("unlit".into());
    }
    // more than a base colour: kept for the renderer's material model (RN.2)
    let extra = parts.len() > 1 || m.roughness < 0.99;
    json!({"name": m.name, "kept": if m.base_color_tex.is_some() { "texture" } else { "colour" }, "also": parts, "extra": extra})
}

/// `tableSize(n)`: the weld's hash table: a power of two at least twice the corners.
pub fn table_size(n: usize) -> usize {
    let mut s = 16usize;
    while s < n.saturating_mul(2) {
        s = s.saturating_mul(2);
    }
    s
}

/// `sameKey(a, b)`: equal as the old string key saw them: `===` (so 0 and −0 too), and NaN with NaN.
pub fn same_key(a: f64, b: f64) -> bool {
    a == b || (a.is_nan() && b.is_nan())
}

/// `uvTransform({offset, rotation, scale}, u, v)`: KHR_texture_transform: offset · rotation · scale, applied to [u, v].
pub fn uv_transform(tr: &TexTransform, u: f64, v: f64) -> [f64; 2] {
    let su = u * tr.scale[0];
    let sv = v * tr.scale[1];
    let c = tr.rotation.jcos();
    let s = tr.rotation.jsin();
    [c * su + s * sv + tr.offset[0], -s * su + c * sv + tr.offset[1]]
}

fn bits_key(x: f64) -> u64 {
    if x == 0.0 {
        0
    } else if x.is_nan() {
        f64::NAN.to_bits()
    } else {
        x.to_bits()
    }
}

fn f32v(x: f64) -> f64 {
    f64::from(x as f32)
}

struct SkinCtx<'a> {
    joints: &'a [usize],
    ibm: Option<&'a [f32]>,
    world: &'a [Option<M4>],
}

/// `posed(p, weights, skin)`: a primitive's positions (and normals, turned to Z up) as the scene shows them: morph weights,
/// then the skin; in glTF space.
pub fn posed(p: &Primitive, weights: Option<&[f64]>, skin: SkinArg<'_>) -> (Vec<f32>, Option<Vec<f32>>) {
    let mut pos: Vec<f32> = p.positions.clone();
    let mut nm: Option<Vec<f32>> = p.normals.clone();
    if let Some(w) = weights.filter(|_| !p.targets.is_empty()) {
        for (k, tg) in p.targets.iter().enumerate() {
            let wk = w.get(k).copied().unwrap_or(0.0);
            if !js::truthy(wk) {
                continue;
            }
            if let Some(tp) = &tg.positions {
                for i in 0..pos.len() {
                    let d = tp.get(i).map_or(f64::NAN, |x| f64::from(*x));
                    pos[i] = (f64::from(pos[i]) + wk * d) as f32;
                }
            }
            if let (Some(tn), Some(n)) = (&tg.normals, nm.as_mut()) {
                for i in 0..n.len() {
                    let d = tn.get(i).map_or(f64::NAN, |x| f64::from(*x));
                    n[i] = (f64::from(n[i]) + wk * d) as f32;
                }
            }
        }
    }
    if let (Some((joints, ibm, world)), false) = (skin, p.joints.is_empty()) {
        let ctx = SkinCtx { joints, ibm, world };
        let mats: Vec<M4> = ctx
            .joints
            .iter()
            .enumerate()
            .map(|(k, j)| {
                let ib: M4 = match ctx.ibm {
                    Some(b) => {
                        let mut m = [f64::NAN; 16];
                        for q in 0..16 {
                            if let Some(x) = b.get(k * 16 + q) {
                                m[q] = f64::from(*x);
                            }
                        }
                        m
                    }
                    None => IDENT,
                };
                mmul(&ctx.world.get(*j).copied().flatten().unwrap_or(IDENT), &ib)
            })
            .collect();
        let (jj, ww) = (&p.joints[0], p.weights.first());
        let npts = pos.len() / 3;
        let mut out = vec![0.0f32; pos.len()];
        let mut out_n = nm.as_ref().map(|n| vec![0.0f32; n.len()]);
        for i in 0..npts {
            let (mut x, mut y, mut z, mut nx, mut ny, mut nz, mut wsum) = (0.0f64, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
            for k in 0..4 {
                let w = ww.and_then(|w| w.get(i * 4 + k)).map_or(f64::NAN, |x| f64::from(*x));
                let m = jj.get(i * 4 + k).and_then(|j| mats.get(usize::from(*j)));
                let Some(m) = m else { continue };
                if !js::truthy(w) {
                    continue;
                }
                let pp = [f64::from(pos[i * 3]), f64::from(pos[i * 3 + 1]), f64::from(pos[i * 3 + 2])];
                let q = apply(m, pp);
                x += w * q[0];
                y += w * q[1];
                z += w * q[2];
                wsum += w;
                if let Some(n) = &nm {
                    let d = apply_dir(m, [f64::from(n[i * 3]), f64::from(n[i * 3 + 1]), f64::from(n[i * 3 + 2])]);
                    nx += w * d[0];
                    ny += w * d[1];
                    nz += w * d[2];
                }
            }
            if wsum > 1e-9 {
                out[i * 3] = (x / wsum) as f32;
                out[i * 3 + 1] = (y / wsum) as f32;
                out[i * 3 + 2] = (z / wsum) as f32;
            } else {
                out[i * 3] = pos[i * 3];
                out[i * 3 + 1] = pos[i * 3 + 1];
                out[i * 3 + 2] = pos[i * 3 + 2];
            }
            if let Some(on) = out_n.as_mut() {
                let l = js::or(js::hypot3(nx, ny, nz), 1.0);
                on[i * 3] = (nx / l) as f32;
                on[i * 3 + 1] = (ny / l) as f32;
                on[i * 3 + 2] = (nz / l) as f32;
            }
        }
        pos = out;
        if out_n.is_some() {
            nm = out_n;
        }
    }
    // normals into Z up, unit length (the mesh layer is the source of shading)
    let n = nm.map(|nm| {
        let mut n = vec![0.0f32; nm.len()];
        for i in 0..nm.len() / 3 {
            let (x, y, z) = (f64::from(nm[i * 3]), f64::from(nm[i * 3 + 1]), f64::from(nm[i * 3 + 2]));
            let l = js::or(js::hypot3(x, y, z), 1.0);
            n[i * 3] = (x / l) as f32;
            n[i * 3 + 1] = (-z / l) as f32;
            n[i * 3 + 2] = (y / l) as f32;
        }
        n
    });
    (pos, n)
}

struct Prim<'a> {
    p: &'a Primitive,
    tri: Vec<u32>,
    pos: Vec<f32>,
    nrm: Option<Vec<f32>>,
    tex_ref: Option<&'a crate::gltf_read::TexRef>,
}

type Skip<'a> = &'a mut dyn FnMut(&str, f64);

/// `buildMesh(gm, ...)`: one mesh from every primitive's triangles (None when there is nothing to hold).
#[allow(clippy::too_many_lines)]
fn build_mesh(
    gm: &crate::gltf_read::Mesh,
    paint_of: &[String],
    materials: &[Material],
    weights: Option<&[f64]>,
    skin: SkinArg<'_>,
    morphs: &mut f64,
    skip: Skip,
) -> Option<Mesh> {
    let mut prims: Vec<Prim> = Vec::new();
    let mut corners = 0usize;
    for p in &gm.primitives {
        if p.mode < 4 {
            skip(&if p.mode == 0 { t("gltf.note.points", &[]) } else { t("gltf.note.lines", &[]) }, 1.0);
            continue;
        }
        let ix: Vec<u32> = match &p.indices {
            Some(i) => i.clone(),
            None => (0..u32::try_from(p.count).unwrap_or(u32::MAX)).collect(),
        };
        let tri: Vec<u32> = if p.mode == 4 {
            ix[..ix.len() - ix.len() % 3].to_vec()
        } else if p.mode == 5 {
            let mut out = Vec::new();
            let mut i = 0usize;
            while i + 2 < ix.len() {
                if i % 2 == 1 {
                    out.extend_from_slice(&[ix[i + 1], ix[i], ix[i + 2]]);
                } else {
                    out.extend_from_slice(&[ix[i], ix[i + 1], ix[i + 2]]);
                }
                i += 1;
            }
            out
        } else {
            let mut out = Vec::new();
            let mut i = 1usize;
            while i + 1 < ix.len() {
                out.extend_from_slice(&[ix[0], ix[i], ix[i + 1]]);
                i += 1;
            }
            out
        };
        if !p.targets.is_empty() {
            *morphs += p.targets.len() as f64;
        }
        let (pos, nrm) = posed(p, weights, skin);
        let mat = p.material.and_then(|m| materials.get(m));
        prims.push(Prim { p, tri, pos, nrm, tex_ref: mat.and_then(|m| m.base_color_tex.as_ref()) });
        corners += prims.last().map_or(0, |pr| pr.tri.len());
    }
    if corners == 0 {
        return None;
    }
    // weld: one mesh vertex per distinct point (and skin data, when there is any); equal coordinates weld, 0 and −0 count as
    // one, as does every NaN.
    let skinned = prims.iter().any(|pr| !pr.p.joints.is_empty());
    let mut key_of: HashMap<Vec<u64>, i32> = HashMap::new();
    let mut vp: Vec<f64> = Vec::new();
    let mut v_src: Vec<(usize, usize)> = Vec::new();
    let mut corner_v: Vec<i32> = Vec::with_capacity(corners);
    let mut corner_src: Vec<(usize, usize)> = Vec::with_capacity(corners);
    for (pi, pr) in prims.iter().enumerate() {
        let jj = pr.p.joints.first();
        let ww = pr.p.weights.first();
        let mut ids = vec![-1i32; pr.p.count];
        for &iu in &pr.tri {
            let i = iu as usize;
            let slot = ids.get(i).copied();
            let v = match slot {
                Some(v) if v >= 0 => v,
                _ => {
                    let g = |k: usize| pr.pos.get(i * 3 + k).map_or(f64::NAN, |x| f64::from(*x));
                    let (x, y, z) = (g(0), g(1), g(2));
                    let mut k = vec![bits_key(x), bits_key(y), bits_key(z)];
                    if skinned {
                        if let Some(j) = jj {
                            for q in 0..4 {
                                k.push(j.get(i * 4 + q).map_or(u64::MAX, |x| u64::from(*x)));
                            }
                        }
                        if let Some(w) = ww {
                            for q in 0..4 {
                                k.push(bits_key(w.get(i * 4 + q).map_or(f64::NAN, |x| f64::from(*x))));
                            }
                        }
                    }
                    let id = match key_of.get(&k) {
                        Some(id) => *id,
                        None => {
                            let id = i32::try_from(vp.len() / 3).unwrap_or(i32::MAX);
                            key_of.insert(k, id);
                            vp.extend_from_slice(&[x, -z, y]);
                            v_src.push((pi, i));
                            id
                        }
                    };
                    if let Some(s) = ids.get_mut(i) {
                        *s = id;
                    }
                    id
                }
            };
            corner_v.push(v);
            corner_src.push((pi, i));
        }
    }
    // drop triangles with a repeated vertex or no area
    let nv = vp.len() / 3;
    let ntri = corners / 3;
    let mut keep_tri = vec![false; ntri];
    let mut nf = 0usize;
    for f in 0..ntri {
        let (a, b, d) = (corner_v[f * 3] as usize, corner_v[f * 3 + 1] as usize, corner_v[f * 3 + 2] as usize);
        if a == b || b == d || a == d {
            continue;
        }
        let pt = |v: usize| -> P3 { [vp[v * 3], vp[v * 3 + 1], vp[v * 3 + 2]] };
        let a0 = pt(a);
        let n = cross(sub(pt(b), a0), sub(pt(d), a0));
        if !(len(n) > 1e-18) {
            continue;
        }
        keep_tri[f] = true;
        nf += 1;
    }
    let lost = ntri - nf;
    if lost > 0 {
        skip(&t("gltf.note.degenerate", &[]), lost as f64);
    }
    if nf == 0 {
        return None;
    }
    let fc = vec![3i32; nf];
    let mut fi: Vec<i32> = Vec::with_capacity(nf * 3);
    let mut kept_corner: Vec<usize> = Vec::with_capacity(nf * 3);
    for f in 0..ntri {
        if !keep_tri[f] {
            continue;
        }
        for k in 0..3 {
            fi.push(corner_v[f * 3 + k]);
            kept_corner.push(f * 3 + k);
        }
    }
    let mut mesh = Mesh::new();
    let bk = mesh.bulk(&vp, nv, &fc, &fi).ok()?;
    if bk.dropped > 0 {
        skip(&t("gltf.note.degenerate", &[]), bk.dropped as f64);
    }
    let v_orig = |v: usize| -> usize { if v < nv { v } else { bk.vert_from.get(v - nv).map_or(0, |x| *x as usize) } };

    // paints, per face from its primitive's material
    for f in 0..nf {
        let mf = bk.face_of.get(f).copied().unwrap_or(-1);
        if mf < 0 {
            continue;
        }
        let pr = prims[corner_src[kept_corner[f * 3]].0].p;
        if let Some(paint) = pr.material.and_then(|m| paint_of.get(m)) {
            if let Ok(pi) = mesh.paint_index(paint) {
                mesh.set_face_mat(mf, pi);
            }
        }
    }
    // corner layers, written directly as the JavaScript writes its typed arrays
    let any = |f: &dyn Fn(&Primitive) -> bool| prims.iter().any(|pr| f(pr.p));
    let has_n = any(&|p| p.normals.is_some());
    let uv_count = prims.iter().map(|pr| pr.p.uvs.len()).max().unwrap_or(0);
    let has_col = any(&|p| !p.colors.is_empty());
    let has_joints = any(&|p| !p.joints.is_empty());
    let mut n_arr: Vec<f64> = Vec::new();
    let mut uv_arr: Vec<f64> = Vec::new();
    let mut uvn: Vec<Vec<f64>> = Vec::new();
    let mut col_arr: Vec<f64> = Vec::new();
    let nh = mesh.nh;
    if has_n {
        n_arr = vec![0.0; nh * 3];
    }
    if uv_count > 0 {
        uv_arr = vec![0.0; nh * 2];
    }
    for _ in 1..uv_count {
        uvn.push(vec![0.0; nh * 2]);
    }
    if has_col {
        col_arr = vec![0.0; nh * 4];
    }
    for o in 0..nf * 3 {
        let h = bk.corner_of.get(o).copied().unwrap_or(-1);
        if h < 0 {
            continue;
        }
        let h = h as usize;
        let (pi, i) = corner_src[kept_corner[o]];
        let pr = &prims[pi];
        let p = pr.p;
        if has_n {
            if let Some(nr) = &pr.nrm {
                for k in 0..3 {
                    n_arr[h * 3 + k] = nr.get(i * 3 + k).map_or(f64::NAN, |x| f64::from(*x));
                }
            }
        }
        if uv_count > 0 {
            // 'uv' = the coordinates the material's base colour texture reads (its texCoord, its transform), else TEXCOORD_0
            let rf = if p.material.is_some() { pr.tex_ref } else { None };
            let set = p.uvs.get(rf.map_or(0, |r| usize::from(r.tex_coord))).and_then(|s| s.as_ref());
            if let Some(set) = set {
                let g = |k: usize| set.get(i * 2 + k).map_or(f64::NAN, |x| f64::from(*x));
                let (mut u, mut v) = (g(0), g(1));
                if let Some(tr) = rf.and_then(|r| r.transform.as_ref()) {
                    [u, v] = uv_transform(tr, u, v);
                }
                uv_arr[h * 2] = f32v(u);
                uv_arr[h * 2 + 1] = f32v(1.0 - v);
            }
        }
        for k in 1..uv_count {
            if let Some(Some(set)) = p.uvs.get(k) {
                let g = |q: usize| set.get(i * 2 + q).map_or(f64::NAN, |x| f64::from(*x));
                uvn[k - 1][h * 2] = f32v(g(0));
                uvn[k - 1][h * 2 + 1] = f32v(1.0 - g(1));
            }
        }
        if has_col {
            match p.colors.first() {
                Some(s) => {
                    for k in 0..4 {
                        col_arr[h * 4 + k] = s.get(i * 4 + k).map_or(f64::NAN, |x| f64::from(*x));
                    }
                }
                None => {
                    for k in 0..4 {
                        col_arr[h * 4 + k] = 1.0;
                    }
                }
            }
        }
    }
    let mut put = |mesh: &mut Mesh, name: &str, domain: Domain, size: usize, ty: AttrType, data: Vec<f64>| {
        if mesh.add_attr(name, domain, size, ty, 0.0).is_ok() {
            if let Some(l) = mesh.layers.iter_mut().find(|l| l.name == name) {
                for (d, s) in l.data.iter_mut().zip(data) {
                    *d = s;
                }
            }
        }
    };
    if has_n {
        put(&mut mesh, "normal", Domain::Corner, 3, AttrType::F32, n_arr.clone());
    }
    if uv_count > 0 {
        put(&mut mesh, "uv", Domain::Corner, 2, AttrType::F32, uv_arr);
    }
    for (k, a) in uvn.into_iter().enumerate() {
        put(&mut mesh, &format!("uv.{}", k + 1), Domain::Corner, 2, AttrType::F32, a);
    }
    if has_col {
        put(&mut mesh, "color", Domain::Corner, 4, AttrType::F32, col_arr);
    }
    if has_joints {
        let mut ja = vec![0.0f64; mesh.nv * 4];
        let mut wa = vec![0.0f64; mesh.nv * 4];
        for v in 0..mesh.nv {
            let o = v_orig(v);
            let Some(&(pi, i)) = v_src.get(o) else { continue };
            let pr = prims[pi].p;
            let Some(j0) = pr.joints.first() else { continue };
            for k in 0..4 {
                ja[v * 4 + k] = j0.get(i * 4 + k).map_or(f64::NAN, |x| f64::from(*x));
                wa[v * 4 + k] = pr.weights.first().and_then(|w| w.get(i * 4 + k)).map_or(f64::NAN, |x| f64::from(*x));
            }
        }
        // an Int32Array holds NaN as 0
        for x in ja.iter_mut() {
            if x.is_nan() {
                *x = 0.0;
            }
        }
        put(&mut mesh, "joints", Domain::Vertex, 4, AttrType::I32, ja);
        put(&mut mesh, "weights", Domain::Vertex, 4, AttrType::F32, wa);
    }
    // sharp edges: where the file's normals break across an edge (or, with no normals, where faces bend)
    let normals: Option<Vec<f64>> = if has_n { mesh.attr_array("normal").map(<[f64]>::to_vec) } else { None };
    mark_sharp(&mut mesh, normals.as_deref(), None);
    Some(mesh)
}

struct Ctx<'a> {
    scene: &'a Scene,
    world: Vec<Option<M4>>,
    paint_of: Vec<String>,
    mesh_defs: HashMap<String, Option<String>>,
    uses: Vec<(String, usize)>,
    top: String,
    nodes_seen: usize,
    morphs: f64,
    meshes: f64,
    faces: f64,
    vertices: f64,
    groups: f64,
    lights: f64,
    cameras: f64,
    instances: f64,
    skipped: Map<String, Value>,
    maps: Vec<(String, Map<String, Value>)>,
    images: HashMap<usize, Option<String>>,
    textures: f64,
}

impl Ctx<'_> {
    fn skip(&mut self, k: &str, n: f64) {
        if js::truthy(n) {
            skip_into(&mut self.skipped, k, n);
        }
    }
    fn image_id(&mut self, model: &mut Model, ii: usize, avg: Option<&str>) -> Option<String> {
        if let Some(v) = self.images.get(&ii) {
            return v.clone();
        }
        let id = match self.scene.images.get(ii).and_then(|i| i.as_ref()) {
            Some(im) => match model.add_image(&im.name, im.mime, &to_base64(&im.bytes), avg) {
                Ok(id) => {
                    self.textures += 1.0;
                    Some(id)
                }
                Err(_) => None,
            },
            None => None,
        };
        self.images.insert(ii, id.clone());
        id
    }
    fn place(&mut self, model: &mut Model, parent: &str, def: &str, m: &M4, nm: Option<&str>) {
        if let Some(d) = model.def_mut(parent) {
            let iid = cc_m3d::model::place(d, def, m);
            if let Some(n) = nm.filter(|n| !n.is_empty()) {
                if let Some(i) = d.insts.get_mut(iid) {
                    i.name = Some(clean_name(n, None));
                }
            }
        }
        match self.uses.iter_mut().find(|(k, _)| k == def) {
            Some((_, n)) => *n += 1,
            None => self.uses.push((def.to_string(), 1)),
        }
    }
    fn walk_world(&mut self, ni: usize, pm: &M4, depth: usize) {
        if depth > MAX_DEPTH {
            return;
        }
        let Some(n) = self.scene.nodes.get(ni) else { return };
        let w = mmul(pm, &n.matrix);
        if let Some(s) = self.world.get_mut(ni) {
            *s = Some(w);
        }
        for c in &n.children {
            self.walk_world(*c, &w, depth + 1);
        }
    }

    fn mesh_def_for(&mut self, model: &mut Model, ni: usize) -> Option<String> {
        let scene = self.scene;
        let n = scene.nodes.get(ni)?;
        let gi = n.mesh?;
        let gm = scene.meshes.get(gi)?;
        let weights: &[f64] = n.weights.as_deref().unwrap_or(&gm.weights);
        let morphed = weights.iter().any(|w| js::truthy(*w)) && gm.primitives.iter().any(|p| !p.targets.is_empty());
        let skin = match n.skin {
            Some(s) if gm.primitives.iter().any(|p| !p.joints.is_empty()) => scene.skins.get(s).map(|sk| (s, sk)),
            _ => None,
        };
        let mut key = js::num_str(gi as f64);
        if let Some((s, _)) = skin {
            key.push_str("|s");
            key.push_str(&js::num_str(s as f64));
        }
        if morphed {
            key.push_str("|w");
            key.push_str(&weights.iter().map(|w| js::num_str(*w)).collect::<Vec<_>>().join(","));
        }
        if let Some(d) = self.mesh_defs.get(&key) {
            return d.clone();
        }
        let sk = skin.map(|(_, s)| (s.joints.as_slice(), s.ibm.as_deref(), self.world.as_slice()));
        let mut morphs = 0.0;
        let mut skipped: Vec<(String, f64)> = Vec::new();
        let mesh =
            build_mesh(gm, &self.paint_of, &scene.materials, if morphed { Some(weights) } else { None }, sk, &mut morphs, &mut |k, n| {
                skipped.push((k.to_string(), n));
            });
        self.morphs += morphs;
        for (k, n) in skipped {
            self.skip(&k, n);
        }
        let mut def_id = None;
        if let Some(mesh) = mesh {
            let (faces, verts) = (mesh.face_count() as f64, mesh.vertex_count() as f64);
            let id = model.new_mesh_def(mesh, Some(&clean_name(&gm.name, Some(&t("gltf.mesh", &[])))));
            self.meshes += 1.0;
            self.faces += faces;
            self.vertices += verts;
            // 0.14 MW.596: the first material with a normal or occlusion picture gives the mesh its maps
            let mm = gm
                .primitives
                .iter()
                .filter_map(|p| p.material.and_then(|m| scene.materials.get(m)))
                .find(|m| m.normal_tex.is_some() || m.occlusion_tex.is_some());
            if let Some(mm) = mm {
                let mut maps = Map::new();
                for (k, r) in [("normal", &mm.normal_tex), ("occlusion", &mm.occlusion_tex)] {
                    let tx = r.as_ref().and_then(|r| scene.textures.get(r.texture));
                    let img = tx.and_then(|tx| tx.image).and_then(|ii| self.image_id(model, ii, None));
                    if let Some(img) = img {
                        maps.insert(k.to_string(), Value::String(img));
                    }
                }
                if !maps.is_empty() {
                    let r = mm.normal_tex.as_ref().or(mm.occlusion_tex.as_ref());
                    if r.is_some_and(|r| r.tex_coord == 1) {
                        maps.insert("set".into(), Value::String("uv.1".into()));
                    }
                    self.maps.push((id.clone(), maps));
                }
            }
            def_id = Some(id);
        }
        self.mesh_defs.insert(key, def_id.clone());
        def_id
    }

    fn world_of(&self, ni: usize) -> M4 {
        conj(&self.world.get(ni).copied().flatten().unwrap_or(IDENT))
    }

    fn add_light(&mut self, model: &mut Model, ni: usize) -> Res<()> {
        let Some(l) = self.scene.nodes.get(ni).and_then(|n| n.light).and_then(|i| self.scene.lights.get(i)) else { return Ok(()) };
        if l.kind == "directional" {
            self.skip(&t("gltf.note.directional", &[]), 1.0);
            return Ok(());
        }
        let m = self.world_of(ni);
        let p = apply(&m, [0.0, 0.0, 0.0]);
        let d = norm(apply_dir(&m, apply_dir(&C, [0.0, 0.0, -1.0])));
        let dir = if js::truthy(len(d)) { d } else { [0.0, 0.0, -1.0] };
        let spot = l.kind == "spot";
        model.add_light(&json!({
            "kind": if spot { "spot" } else { "point" }, "p": p, "dir": dir, "color": linear_to_hex(&l.color),
            "lumens": l.intensity * 4.0 * std::f64::consts::PI,
            "angle": if spot { (2.0 * l.outer * 180.0) / std::f64::consts::PI } else { 60.0 }, "name": l.name,
        }))?;
        self.lights += 1.0;
        Ok(())
    }

    fn add_camera(&mut self, model: &mut Model, ni: usize) {
        let Some(cam) = self.scene.nodes.get(ni).and_then(|n| n.camera).and_then(|i| self.scene.cameras.get(i)) else { return };
        let m = self.world_of(ni);
        let eye = apply(&m, [0.0, 0.0, 0.0]);
        let fwd = norm(apply_dir(&m, apply_dir(&C, [0.0, 0.0, -1.0])));
        if !js::truthy(len(fwd)) {
            return;
        }
        let dist = 10.0;
        let target = [eye[0] + fwd[0] * dist, eye[1] + fwd[1] * dist, eye[2] + fwd[2] * dist];
        let s = match cam {
            Camera::Orthographic { name, ymag, .. } => {
                json!({"name": name, "cam": {"eye": eye, "target": target, "fov": 35, "persp": false, "height": js::or(2.0 * ymag.abs(), 10.0)}})
            }
            Camera::Perspective { name, yfov, .. } => {
                json!({"name": name, "cam": {"eye": eye, "target": target, "fov": (yfov * 180.0) / std::f64::consts::PI, "persp": true}})
            }
        };
        if let Some(sc) = cc_m3d::file::clean_scene(&s) {
            model.scenes.push(sc);
            self.cameras += 1.0;
        }
    }

    fn build(&mut self, model: &mut Model, ni: usize, parent: &str, depth: usize) -> Res<()> {
        self.nodes_seen += 1;
        if depth > MAX_DEPTH || self.nodes_seen > 200_000 {
            return Ok(());
        }
        let scene = self.scene;
        let Some(n) = scene.nodes.get(ni) else { return Ok(()) };
        let local = conj(&n.matrix);
        let md = if n.mesh.is_some() { self.mesh_def_for(model, ni) } else { None };
        let skinned = md.is_some()
            && n.skin.is_some()
            && n.mesh.and_then(|m| scene.meshes.get(m)).is_some_and(|m| m.primitives.iter().any(|p| !p.joints.is_empty()));
        if n.camera.is_some() {
            self.add_camera(model, ni);
        }
        if n.light.is_some() {
            self.add_light(model, ni)?;
        }
        let top = self.top.clone();
        if skinned {
            // glTF: a skinned mesh's own node transform is not used
            if let Some(md) = &md {
                self.place(model, &top, md, &IDENT, Some(&n.name));
            }
        }
        let plain = md.is_some() && !skinned;
        let kids = &n.children;
        if plain && kids.is_empty() && n.instances.is_none() {
            if let Some(md) = &md {
                self.place(model, parent, md, &local, Some(&n.name));
            }
            return Ok(());
        }
        if kids.is_empty() && n.instances.is_none() && !plain {
            // an empty node (a joint, a camera, a light): nothing to hold
            return Ok(());
        }
        let g = model.new_def("group", Some(&clean_name(&n.name, Some(&t("gltf.node", &[("n", &js::num_str(ni as f64))])))));
        self.groups += 1.0;
        if let Some(d) = model.def_mut(parent) {
            cc_m3d::model::place(d, &g, &local);
        }
        if let (Some(md), Some(inst), true) = (&md, &n.instances, plain) {
            for k in 0..inst.count {
                let at = |a: &Option<Vec<f32>>, n: usize, d: &[f64]| -> Vec<f64> {
                    match a {
                        Some(v) => (0..n).map(|q| v.get(k * n + q).map_or(f64::NAN, |x| f64::from(*x))).collect(),
                        None => d.to_vec(),
                    }
                };
                let tv = at(&inst.t, 3, &[0.0, 0.0, 0.0]);
                let rv = at(&inst.r, 4, &[0.0, 0.0, 0.0, 1.0]);
                let sv = at(&inst.s, 3, &[1.0, 1.0, 1.0]);
                let m = conj(&trs([tv[0], tv[1], tv[2]], [rv[0], rv[1], rv[2], rv[3]], [sv[0], sv[1], sv[2]]));
                self.place(model, &g, md, &m, None);
                self.instances += 1.0;
            }
        } else if plain {
            if let Some(md) = &md {
                self.place(model, &g, md, &IDENT, None);
            }
        }
        for c in kids {
            self.build(model, *c, &g, depth + 1)?;
        }
        Ok(())
    }
}

/// `importGltfScene(model, scene, name)` → the group (not placed) and the report.
pub fn import_gltf_scene(model: &mut Model, scene: &Scene, name: &str) -> Res<GltfImported> {
    let mut cx = Ctx {
        scene,
        world: vec![None; scene.nodes.len()],
        paint_of: Vec::new(),
        mesh_defs: HashMap::new(),
        uses: Vec::new(),
        top: String::new(),
        nodes_seen: 0,
        morphs: 0.0,
        meshes: 0.0,
        faces: 0.0,
        vertices: 0.0,
        groups: 0.0,
        lights: 0.0,
        cameras: 0.0,
        instances: 0.0,
        skipped: Map::new(),
        maps: Vec::new(),
        images: HashMap::new(),
        textures: 0.0,
    };
    for n in &scene.notes {
        cx.skip(&n.text(), n.n as f64);
    }
    // ---- paints, one per material
    let mut materials: Vec<Value> = Vec::new();
    let mut paint_of: Vec<String> = Vec::new();
    for m in &scene.materials {
        let white = m.base_color[..3].iter().all(|v| (v - 1.0).abs() < 1e-6);
        let hex = linear_to_hex(&m.base_color);
        let tx = m.base_color_tex.as_ref().and_then(|r| scene.textures.get(r.texture));
        let avg = if white { None } else { Some(hex.as_str()) };
        let img = tx.and_then(|tx| tx.image).and_then(|ii| cx.image_id(model, ii, avg));
        let o = gltf_to_open_pbr(m);
        let tex: Map<String, Value> = o.textures.iter().map(|(k, r)| ((*k).to_string(), tex_json(r))).collect();
        let mut s = summary(m);
        if let Some(obj) = s.as_object_mut() {
            obj.insert("openpbr".into(), json!({"params": o.params, "textures": tex}));
        }
        materials.push(s);
        if m.base_color_tex.is_some() && img.is_none() {
            cx.skip(&t("gltf.note.texture_colour", &[]), 1.0);
        }
        paint_of.push(match img {
            Some(id) => image_paint(&id, &[1.0, 0.0, 0.0, 0.0], &[0.0, 1.0, 0.0, 0.0], avg),
            None => hex,
        });
    }
    cx.paint_of = paint_of;
    // ---- world matrices (glTF space) of every node in the scene, for skins, lights and cameras
    let roots: Vec<usize> = scene.scene.and_then(|s| scene.scenes.get(s)).map(|s| s.nodes.clone()).unwrap_or_default();
    for r in &roots {
        cx.walk_world(*r, &IDENT, 0);
    }
    let top = model.new_def("group", Some(&clean_name(name, Some("glTF import"))));
    cx.top = top.clone();
    for r in &roots {
        cx.build(model, *r, &top, 0)?;
    }
    let components = cx.uses.iter().filter(|(_, n)| *n > 1).count() as f64;
    let mut report = Map::new();
    let mut put = |k: &str, v: Value| {
        report.insert(k.to_string(), v);
    };
    put("meshes", json!(cx.meshes));
    put("faces", json!(cx.faces));
    put("vertices", json!(cx.vertices));
    put("triangles", json!(cx.faces));
    put("components", json!(components));
    put("groups", json!(cx.groups));
    put("lights", json!(cx.lights));
    put("cameras", json!(cx.cameras));
    put("textures", json!(cx.textures));
    put("skins", json!(scene.skins.len()));
    put("animations", json!(scene.animations.len()));
    put("morphs", json!(cx.morphs));
    put("instances", json!(cx.instances));
    put("materials", Value::Array(materials));
    put("skipped", Value::Object(cx.skipped));
    put("generator", json!(scene.asset.generator));
    Ok(GltfImported { def: top, report, maps: cx.maps })
}

fn tex_json(t: &crate::gltf_read::TexRef) -> Value {
    let mut m = Map::new();
    m.insert("texture".into(), json!(t.texture));
    m.insert("texCoord".into(), json!(t.tex_coord));
    m.insert(
        "transform".into(),
        t.transform.as_ref().map_or(Value::Null, |x| json!({"offset": x.offset, "rotation": x.rotation, "scale": x.scale})),
    );
    if let Some(s) = t.scale {
        m.insert("scale".into(), json!(s));
    }
    if let Some(s) = t.strength {
        m.insert("strength".into(), json!(s));
    }
    Value::Object(m)
}
