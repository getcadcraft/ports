//! vstyle-view.js (0.17.0): the 3D tab drawn from a visual style record. The parts that are not the three.js scene: the
//! linetype as screen pixels ([`screen_dash`]), a definition's edges with the faces at each ([`edge_info`]) and which of them a
//! record shows ([`edge_points`]), the test of whether the eye sees a face ([`eye_test`]), the camera's key ([`cam_key`]), the
//! buffers of the screen-width line quads ([`line_buffers`]) and the settings of the line and face materials
//! ([`line_material`], [`face_material`]). `styleScene` and `styleFrame` build and move three.js objects (the window).
#![allow(clippy::arithmetic_side_effects, clippy::indexing_slicing, clippy::cast_possible_truncation)]

use cc_cad::js;
use cc_m3d::def::{Def, face_normal};
use std::collections::HashMap;

type P3 = [f64; 3];

/// `screenDash(doc, name)` given the linetype's pattern (`patternOf(doc, name)`, None for a continuous line): [on, off, on,
/// off …] in screen pixels (at most 8), or [] for a continuous line.
pub fn screen_dash(pattern: Option<&[f64]>) -> Vec<f64> {
    let Some(p) = pattern else { return Vec::new() };
    let longest = {
        let m = js::max_of(p.iter().map(|v| v.abs()));
        if m == 0.0 || m.is_nan() { 1.0 } else { m }
    };
    let f = 8.0 / longest;
    let mut out: Vec<f64> = Vec::new();
    for &v in p {
        let on = v >= 0.0;
        let len = js::max(if on { 1.5 } else { 3.0 }, v.abs() * f);
        if out.len() % 2 == usize::from(!on) {
            out.push(len);
        } else if let Some(last) = out.last_mut() {
            *last += len;
        } else {
            out.push(0.0001);
            out.push(len);
        }
    }
    if out.len() % 2 == 1 {
        out.push(3.0);
    }
    out.truncate(8);
    out
}

/// One visible edge of a definition: its ends, whether it is soft, and the normal of each face it bounds.
#[derive(Clone, Debug, PartialEq)]
pub struct EdgeInfo {
    pub a: P3,
    pub b: P3,
    pub soft: bool,
    pub faces: Vec<P3>,
}

fn key(a: f64, b: f64) -> String {
    if a < b {
        format!("{}|{}", js::num_to_string(a), js::num_to_string(b))
    } else {
        format!("{}|{}", js::num_to_string(b), js::num_to_string(a))
    }
}

/// `edgeInfo(def)`: a definition's edges with their faces, for the three kinds of edge.
pub fn edge_info(def: &Def) -> Vec<EdgeInfo> {
    let mut faces: HashMap<String, Vec<f64>> = HashMap::new();
    let mut normals: HashMap<u64, P3> = HashMap::new();
    for (fid, f) in def.faces.iter() {
        normals.insert(fid.to_bits(), face_normal(def, f));
        for l in &f.loops {
            for i in 0..l.len() {
                let (a, b) = (l[i], l[(i + 1) % l.len()]);
                faces.entry(key(a, b)).or_default().push(fid);
            }
        }
    }
    let mut out = Vec::new();
    for e in def.edges.values() {
        if e.hidden {
            continue;
        }
        out.push(EdgeInfo {
            a: def.verts.get(e.a).copied().unwrap_or([f64::NAN; 3]),
            b: def.verts.get(e.b).copied().unwrap_or([f64::NAN; 3]),
            soft: e.soft,
            faces: faces
                .get(&key(e.a, e.b))
                .map(|l| l.iter().map(|f| normals.get(&f.to_bits()).copied().unwrap_or([f64::NAN; 3])).collect())
                .unwrap_or_default(),
        });
    }
    out
}

/// Which kinds of edge a record shows.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Want {
    pub outline: bool,
    pub creases: bool,
    pub facets: bool,
}

/// `edgePoints(info, want, eye)`: flat [ax, ay, az, bx, by, bz …] of the edges a record shows; `eye(p, n)` says whether a
/// face turned by n at p is seen.
pub fn edge_points(info: &[EdgeInfo], want: Want, eye: Option<&dyn Fn(P3, P3) -> bool>) -> Vec<f64> {
    let mut out = Vec::new();
    for e in info {
        let mut show = if e.soft { want.facets } else { want.creases };
        if !show && want.outline {
            if e.faces.len() < 2 {
                show = !e.soft;
            } else if let Some(eye) = eye {
                let s: Vec<bool> = e.faces.iter().map(|n| eye(e.a, *n)).collect();
                show = s[0] != s[1];
            }
        }
        if show {
            out.extend(e.a);
            out.extend(e.b);
        }
    }
    out
}

/// The camera as the view keeps it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cam {
    pub persp: Option<bool>,
    pub eye: P3,
    pub target: P3,
}

/// A 4×4 matrix in three.js's column-major order.
pub type Mat4 = [f64; 16];

/// three.js's `Matrix4.invert()` (all zeros when the determinant is 0).
pub fn invert(te: &Mat4) -> Mat4 {
    let [n11, n21, n31, n41, n12, n22, n32, n42, n13, n23, n33, n43, n14, n24, n34, n44] = *te;
    let t11 = n23 * n34 * n42 - n24 * n33 * n42 + n24 * n32 * n43 - n22 * n34 * n43 - n23 * n32 * n44 + n22 * n33 * n44;
    let t12 = n14 * n33 * n42 - n13 * n34 * n42 - n14 * n32 * n43 + n12 * n34 * n43 + n13 * n32 * n44 - n12 * n33 * n44;
    let t13 = n13 * n24 * n42 - n14 * n23 * n42 + n14 * n22 * n43 - n12 * n24 * n43 - n13 * n22 * n44 + n12 * n23 * n44;
    let t14 = n14 * n23 * n32 - n13 * n24 * n32 - n14 * n22 * n33 + n12 * n24 * n33 + n13 * n22 * n34 - n12 * n23 * n34;
    let det = n11 * t11 + n21 * t12 + n31 * t13 + n41 * t14;
    if det == 0.0 {
        return [0.0; 16];
    }
    let d = 1.0 / det;
    [
        t11 * d,
        (n24 * n33 * n41 - n23 * n34 * n41 - n24 * n31 * n43 + n21 * n34 * n43 + n23 * n31 * n44 - n21 * n33 * n44) * d,
        (n22 * n34 * n41 - n24 * n32 * n41 + n24 * n31 * n42 - n21 * n34 * n42 - n22 * n31 * n44 + n21 * n32 * n44) * d,
        (n23 * n32 * n41 - n22 * n33 * n41 - n23 * n31 * n42 + n21 * n33 * n42 + n22 * n31 * n43 - n21 * n32 * n43) * d,
        t12 * d,
        (n13 * n34 * n41 - n14 * n33 * n41 + n14 * n31 * n43 - n11 * n34 * n43 - n13 * n31 * n44 + n11 * n33 * n44) * d,
        (n14 * n32 * n41 - n12 * n34 * n41 - n14 * n31 * n42 + n11 * n34 * n42 + n12 * n31 * n44 - n11 * n32 * n44) * d,
        (n12 * n33 * n41 - n13 * n32 * n41 + n13 * n31 * n42 - n11 * n33 * n42 - n12 * n31 * n43 + n11 * n32 * n43) * d,
        t13 * d,
        (n14 * n23 * n41 - n13 * n24 * n41 - n14 * n21 * n43 + n11 * n24 * n43 + n13 * n21 * n44 - n11 * n23 * n44) * d,
        (n12 * n24 * n41 - n14 * n22 * n41 + n14 * n21 * n42 - n11 * n24 * n42 - n12 * n21 * n44 + n11 * n22 * n44) * d,
        (n13 * n22 * n41 - n12 * n23 * n41 - n13 * n21 * n42 + n11 * n23 * n42 + n12 * n21 * n43 - n11 * n22 * n43) * d,
        t14 * d,
        (n13 * n24 * n31 - n14 * n23 * n31 + n14 * n21 * n33 - n11 * n24 * n33 - n13 * n21 * n34 + n11 * n23 * n34) * d,
        (n14 * n22 * n31 - n12 * n24 * n31 - n14 * n21 * n32 + n11 * n24 * n32 + n12 * n21 * n34 - n11 * n22 * n34) * d,
        (n12 * n23 * n31 - n13 * n22 * n31 + n13 * n21 * n32 - n11 * n23 * n32 - n12 * n21 * n33 + n11 * n22 * n33) * d,
    ]
}

/// `eyeTest(view, group)`: the test of whether a face turned by `n` at `at` (in the group's own space) is seen, from the camera
/// and the group's world matrix. A perspective camera tests against the eye point, an orthographic one against the view
/// direction.
pub fn eye_test(world: &Mat4, cam: &Cam) -> Box<dyn Fn(P3, P3) -> bool> {
    let inv = invert(world);
    let e = inv;
    if cam.persp == Some(true) {
        let (x, y, z) = (cam.eye[0], cam.eye[1], cam.eye[2]);
        let w = 1.0 / (e[3] * x + e[7] * y + e[11] * z + e[15]);
        let p = [
            (e[0] * x + e[4] * y + e[8] * z + e[12]) * w,
            (e[1] * x + e[5] * y + e[9] * z + e[13]) * w,
            (e[2] * x + e[6] * y + e[10] * z + e[14]) * w,
        ];
        return Box::new(move |at, n| n[0] * (p[0] - at[0]) + n[1] * (p[1] - at[1]) + n[2] * (p[2] - at[2]) > 0.0);
    }
    let (x, y, z) = (cam.eye[0] - cam.target[0], cam.eye[1] - cam.target[1], cam.eye[2] - cam.target[2]);
    let mut d = [e[0] * x + e[4] * y + e[8] * z, e[1] * x + e[5] * y + e[9] * z, e[2] * x + e[6] * y + e[10] * z];
    let l = {
        let l = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        if l == 0.0 { 1.0 } else { l }
    };
    d = [d[0] / l, d[1] / l, d[2] / l];
    Box::new(move |_, n| n[0] * d[0] + n[1] * d[1] + n[2] * d[2] > 1e-9)
}

/// `camKey(view)`: `[...eye, ...target, persp].join()`.
pub fn cam_key(c: &Cam) -> String {
    let mut parts: Vec<String> = c.eye.iter().chain(c.target.iter()).map(|v| js::num_to_string(*v)).collect();
    parts.push(c.persp.map(|b| b.to_string()).unwrap_or_default());
    parts.join(",")
}

/// The three buffers of `lineMesh(view, pts, …)`: for every segment `[ax, ay, az, bx, by, bz]` two triangles (six corners):
/// `position` (the corner's own end), `other` (the far end) and `corner` (0 or 1 along, -1 or 1 across).
pub fn line_buffers(pts: &[f64]) -> (Vec<f32>, Vec<f32>, Vec<f32>) {
    let n = pts.len() / 6;
    let (mut pos, mut oth, mut cor) = (vec![0.0f32; n * 18], vec![0.0f32; n * 18], vec![0.0f32; n * 12]);
    const CORNERS: [[f32; 2]; 6] = [[0.0, -1.0], [1.0, -1.0], [1.0, 1.0], [0.0, -1.0], [1.0, 1.0], [0.0, 1.0]];
    for s in 0..n {
        for (v, [end, side]) in CORNERS.iter().enumerate() {
            let i = s * 18 + v * 3;
            let (a, b) = if *end > 0.5 { (s * 6 + 3, s * 6) } else { (s * 6, s * 6 + 3) };
            for k in 0..3 {
                pos[i + k] = pts[a + k] as f32;
                oth[i + k] = pts[b + k] as f32;
            }
            cor[s * 12 + v * 2] = *end;
            cor[s * 12 + v * 2 + 1] = *side;
        }
    }
    (pos, oth, cor)
}

/// The settings of `lineMaterial(view, color, width, pattern, hidden)` that are not the shader's text.
#[derive(Clone, Debug, PartialEq)]
pub struct LineMaterial {
    pub dash: [f64; 8],
    pub count: usize,
    pub period: f64,
    pub bias: f64,
    pub width: f64,
    /// the depth test is turned round (GreaterDepth) for the hidden lines
    pub depth_greater: bool,
}

/// `lineMaterial(view, color, width, pattern, hidden)`.
pub fn line_material(width: f64, pattern: &[f64], hidden: bool) -> LineMaterial {
    let mut dash = [0.0; 8];
    for (i, v) in pattern.iter().enumerate().take(8) {
        dash[i] = *v;
    }
    let sum = pattern.iter().fold(0.0, |s, v| s + v);
    LineMaterial {
        dash,
        count: pattern.len(),
        period: if sum == 0.0 || sum.is_nan() { 1.0 } else { sum },
        bias: if hidden { 0.0004 } else { 0.0002 },
        width,
        depth_greater: hidden,
    }
}

/// The part of a visual style record `faceMaterial` reads.
#[derive(Clone, Copy, Debug)]
pub struct FaceStyle<'a> {
    pub opacity: f64,
    pub light: bool,
    pub faces: &'a str,
}

/// The settings of `faceMaterial(view, r, color, vertex)`.
#[derive(Clone, Debug, PartialEq)]
pub struct FaceMaterial {
    /// MeshLambertMaterial (lit, or the cool-warm shading) rather than MeshBasicMaterial
    pub lambert: bool,
    pub vertex_colors: bool,
    pub transparent: bool,
    pub opacity: f64,
    pub depth_write: bool,
    /// the colour the material is given (none with vertex colours)
    pub color: Option<String>,
    /// the cool-warm shader patch and its program cache key
    pub program_key: Option<&'static str>,
}

/// `faceMaterial(view, r, color, vertex)`.
pub fn face_material(r: &FaceStyle, color: &str, vertex: bool) -> FaceMaterial {
    let see = r.opacity < 1.0;
    let lit = r.light && r.faces != "flat";
    let cw = r.faces == "coolwarm";
    FaceMaterial {
        lambert: lit || cw,
        vertex_colors: vertex,
        transparent: see,
        opacity: r.opacity,
        depth_write: !see,
        color: if vertex { None } else { Some(color.to_string()) },
        program_key: if cw { Some("cc-vs-coolwarm") } else { None },
    }
}
