//! What the 0.16 mesh readers and writers share: `markSharp` (io/obj.js), `worldFaces` and `faceNormalOf` (io/ply.js),
//! and the sRGB helpers of ply.js. A reader fills a [`cc_m3d::mesh_ws::Mesh`], a writer walks the model's faces in
//! world coordinates.

use cc_m3d::Model;
use cc_m3d::def::{Def, face_normal, face_tris};
use cc_m3d::js;
use cc_m3d::mesh_ws::{FL_DEAD, FL_SHARP, Mesh};
use cc_m3d::pt_spec::{linear_to_srgb, srgb_to_linear};
use cc_m3d::vec::{IDENT, M4, P3, det3};

use crate::util::paint_hex;

/// `srgbToLin(c)`.
pub fn srgb_to_lin(c: f64) -> f64 {
    srgb_to_linear(c)
}
/// `linToSrgb(c)`.
pub fn lin_to_srgb(c: f64) -> f64 {
    linear_to_srgb(c)
}

/// A corner of a face in world coordinates (what `worldFaces` hands out): position, normal, colour (0–255 sRGB, or none:
/// no paint and no colour layer) and UV.
#[derive(Clone, Debug, PartialEq)]
pub struct Corner {
    pub pos: P3,
    pub nor: P3,
    pub col: Option<[f64; 3]>,
    pub uv: Option<[f64; 2]>,
}

/// `markSharp(mesh, N, smoothOf)`: sharp where the corner normals break across an edge; with no normals, between smoothing
/// groups (0 = off: all sharp); with neither, where the faces bend more than the 0.99996 cosine allows.
/// `n` is the corner `normal` layer (3 numbers a corner), `smooth_of` the smoothing group of each face.
pub fn mark_sharp(mesh: &mut Mesh, n: Option<&[f64]>, smooth_of: Option<&[f64]>) {
    let has = |a: i32| {
        n.is_some_and(|n| {
            let o = (a as usize) * 3;
            [0, 1, 2].iter().any(|k| n.get(o + k).copied().unwrap_or(0.0) != 0.0)
        })
    };
    let same = |a: i32, b: i32| -> bool {
        let g = |h: i32, k: usize| n.and_then(|n| n.get((h as usize) * 3 + k)).copied().unwrap_or(0.0);
        g(a, 0) * g(b, 0) + g(a, 1) * g(b, 1) + g(a, 2) * g(b, 2) > 0.9995
    };
    let nh = i32::try_from(mesh.nh).unwrap_or(0);
    for h in 0..nh {
        let g = mesh.half_edge_twin(h);
        if g < 0 || g < h {
            continue;
        }
        let hn = mesh.half_edge_next(h);
        let gn = mesh.half_edge_next(g);
        let sharp = if has(h) && has(g) && has(hn) && has(gn) {
            !same(h, gn) || !same(hn, g)
        } else if let Some(so) = smooth_of {
            let a = so.get(mesh.half_edge_face(h) as usize).copied().unwrap_or(0.0);
            let b = so.get(mesh.half_edge_face(g) as usize).copied().unwrap_or(0.0);
            !js::truthy(a) || !js::truthy(b) || a != b
        } else {
            let na = mesh.face_normal(mesh.half_edge_face(h));
            let nb = mesh.face_normal(mesh.half_edge_face(g));
            na[0] * nb[0] + na[1] * nb[1] + na[2] * nb[2] < 0.99996
        };
        if sharp {
            mesh.or_half_edge_flag(h, FL_SHARP);
            mesh.or_half_edge_flag(g, FL_SHARP);
        }
    }
}

/// `faceNormalOf(d, f)`: the face's normal, or none when it has no length.
pub fn face_normal_of(d: &Def, f: &cc_m3d::def::Face) -> Option<P3> {
    let n = face_normal(d, f);
    if js::hypot3(n[0], n[1], n[2]) > 0.0 { Some(n) } else { None }
}

fn rgb_of(paint: Option<&str>) -> Option<[f64; 3]> {
    let p = paint.filter(|p| !p.is_empty())?;
    let h = paint_hex(p);
    let c = |k: usize| h.get(k..k + 2).and_then(|s| i64::from_str_radix(s, 16).ok()).map_or(f64::NAN, |v| v as f64);
    Some([c(1), c(3), c(5)])
}

fn xf(wm: &M4, p: P3) -> P3 {
    [
        wm[0] * p[0] + wm[4] * p[1] + wm[8] * p[2] + wm[12],
        wm[1] * p[0] + wm[5] * p[1] + wm[9] * p[2] + wm[13],
        wm[2] * p[0] + wm[6] * p[1] + wm[10] * p[2] + wm[14],
    ]
}
fn xd(wm: &M4, n: P3) -> P3 {
    let x = wm[0] * n[0] + wm[4] * n[1] + wm[8] * n[2];
    let y = wm[1] * n[0] + wm[5] * n[1] + wm[9] * n[2];
    let z = wm[2] * n[0] + wm[6] * n[1] + wm[10] * n[2];
    let l = js::or(js::hypot3(x, y, z), 1.0);
    [x / l, y / l, z / l]
}

/// `worldFaces(model, each, {triangles})`: every face of the model in world coordinates, as corner lists. A mesh's own
/// n-gons, push/pull faces as their outline (or triangles when they have holes); `triangles` hands out triangles only
/// (STL). `each(corners, path)`: `path` = the instance ids from the model down to the group or component the face is in
/// (empty = loose in the model; 0.16 MW.1087).
pub fn world_faces(model: &Model, triangles: bool, each: &mut dyn FnMut(Vec<Corner>, &[f64])) {
    world_faces_in(model, false, triangles, None, each);
}

/// `worldFaces` over what is shown (`walkShown`: no hidden placements or hidden tags), as view-svg.js reads the model.
pub fn world_faces_shown(model: &Model, triangles: bool, each: &mut dyn FnMut(Vec<Corner>, &[f64])) {
    world_faces_in(model, true, triangles, None, each);
}

/// What `worldFaces` hands a proxy `walk` in view-svg.js's `collect`: `on_def(def, path, inherited colour)` is called for each
/// definition the walk reaches, before the faces of that definition are handed to `each`.
/// A hook called with each definition a walk reaches: the definition, its path and the colour it inherits.
pub type DefHook<'a> = dyn FnMut(&Def, &[f64], Option<&str>) + 'a;

pub fn world_faces_shown_with(model: &Model, triangles: bool, on_def: &mut DefHook<'_>, each: &mut dyn FnMut(Vec<Corner>, &[f64])) {
    world_faces_in(model, true, triangles, Some(on_def), each);
}

fn world_faces_in(
    model: &Model,
    shown: bool,
    triangles: bool,
    mut on_def: Option<&mut DefHook<'_>>,
    each: &mut dyn FnMut(Vec<Corner>, &[f64]),
) {
    let mut cb = |d: &Def, wm: &M4, path: &[f64], pc: Option<&str>| -> bool {
        if let Some(h) = on_def.as_deref_mut() {
            h(d, path, pc);
        }
        let mirror = det3(wm) < 0.0;
        if let Some(m) = &d.mesh {
            let nc = m.corner_normals(false);
            let uv = m.attr_array("uv");
            let col = m.attr_array("color");
            let corner = |h: i32, base: Option<[f64; 3]>| -> Corner {
                let v = m.half_edge_vertex(h);
                let o = (h as usize) * 3;
                let g = |k: usize| f64::from(nc.get(o + k).copied().unwrap_or(0.0));
                let c = match col {
                    Some(a) => Some([0usize, 1, 2].map(|k| {
                        js::round(lin_to_srgb(js::min(1.0, js::max(0.0, a.get((h as usize) * 4 + k).copied().unwrap_or(f64::NAN)))) * 255.0)
                    })),
                    None => base,
                };
                Corner {
                    pos: xf(wm, m.pos(v)),
                    nor: xd(wm, [g(0), g(1), g(2)]),
                    col: c,
                    uv: uv.map(|u| {
                        [u.get((h as usize) * 2).copied().unwrap_or(f64::NAN), u.get((h as usize) * 2 + 1).copied().unwrap_or(f64::NAN)]
                    }),
                }
            };
            if triangles {
                let t = m.triangulate(false);
                for (k, f) in t.face.iter().enumerate() {
                    let g = |q: usize| t.tri.get(k * 3 + q).copied().unwrap_or(0);
                    let base = rgb_of(m.face_paint(*f).as_deref().filter(|p| !p.is_empty()).or(pc));
                    let seq = if mirror { [g(0), g(2), g(1)] } else { [g(0), g(1), g(2)] };
                    each(seq.iter().map(|h| corner(*h, base)).collect(), path);
                }
            } else {
                for f in 0..i32::try_from(m.nf).unwrap_or(0) {
                    if m.face_flag(f, FL_DEAD) {
                        continue;
                    }
                    let mut cs = m.face_corners(f);
                    if cs.len() < 3 {
                        continue;
                    }
                    let base = rgb_of(m.face_paint(f).as_deref().filter(|p| !p.is_empty()).or(pc));
                    if mirror {
                        cs.reverse();
                    }
                    each(cs.iter().map(|h| corner(*h, base)).collect(), path);
                }
            }
        } else {
            for (_, f) in d.faces.iter() {
                let single = f.loops.len() == 1 && !triangles;
                let base = rgb_of(f.color.as_deref().filter(|p| !p.is_empty()).or(pc));
                let Some(n) = face_normal_of(d, f) else { continue };
                let pieces: Vec<Vec<f64>> =
                    if single { f.loops.clone() } else { face_tris(d, f).into_iter().map(|t| t.to_vec()).collect() };
                for mut lp in pieces {
                    if mirror {
                        lp.reverse();
                    }
                    each(lp.iter().map(|v| Corner { pos: xf(wm, d.v(*v)), nor: xd(wm, n), col: base, uv: None }).collect(), path);
                }
            }
        }
        true
    };
    if shown {
        model.walk_shown("root", &IDENT, &mut cb);
    } else {
        model.walk("root", &IDENT, &mut cb);
    }
}
