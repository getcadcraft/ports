//! io/meshfmt-import.js: a scene from the shared mesh / scene readers (`io/meshfmt/*`, CVT.3 lane B) put into the model:
//! one group, one mesh definition per object, each face painted its nearest colour (as the PLY import does). A scene
//! that holds points shows them as small tetrahedra, at most `maxPoints`, coloured, in one mesh.
//!
//! Ported: `sceneExts` ([`scene_exts`]), `toPly` ([`to_ply`]) and `importScene` ([`import_scene`], which the missing-function
//! list did not name: the name search found the USD importer's). NOT ported: `readScene` — it loads `meshfmt/index.js`'s
//! `readMeshFormat` (the 19 readers of 3ds, off, amf, wrl, x3d, vtk, splat, blend, scad, u3d, pdf, spz, prisma, rlf, b3d,
//! ksplat files, 3 000 lines that are in no Rust crate) and, for `.scad`, the app's manifold. [`ext_of`] (the extension
//! test `readMeshFormat` starts with) and [`scene_options`] (the options `readScene` hands the reader) are here.

use cc_m3d::Model;
use cc_m3d::js;
use cc_m3d::mesh_paint::paint_from_linear;
use cc_m3d::mesh_ws::Mesh;
use cc_m3d::vec::IDENT;
use serde_json::{Map, Value};

use crate::meshimp::srgb_to_lin;
use crate::obj::Imported;
use crate::ply::{Ply, import_ply};
use crate::util::slice16;

/// `MESH_EXTS`: the extensions the scene readers read, in the order `READERS` lists them.
pub const MESH_EXTS: [&str; 20] = [
    "3ds", "off", "amf", "wrl", "wrz", "x3d", "vtk", "vtu", "vtp", "splat", "blend", "scad", "csg", "u3d", "pdf", "spz", "prisma", "rlf",
    "b3d", "ksplat",
];

/// `sceneExts()`.
pub fn scene_exts() -> &'static [&'static str] {
    &MESH_EXTS
}

/// `extOf(name)`: the lower-case extension (`.gz` after it is ignored), or "".
pub fn ext_of(name: &str) -> String {
    // the regexp `\.([a-z0-9_]+)(?:\.gz)?$` (case-insensitive) finds the first dot-word that ends the name or is followed
    // only by `.gz`: strip one `.gz` and take the last dot-word; a name that is nothing but `x.gz` has `gz`
    let n = match name.len().checked_sub(3).and_then(|i| name.get(i..)) {
        Some(tail) if tail.eq_ignore_ascii_case(".gz") => name.get(..name.len() - 3).unwrap_or(name),
        _ => name,
    };
    let last_word = |s: &str| -> Option<String> {
        let i = s.rfind('.')?;
        let w = s.get(i + 1..)?;
        if !w.is_empty() && w.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') { Some(w.to_ascii_lowercase()) } else { None }
    };
    last_word(n).or_else(|| last_word(name)).unwrap_or_default()
}

/// What `readScene(name, bytes, opts)` hands the reader: `{limit: 15000, ...opts}` (a cloud is shown as at most 15,000 small
/// marks, each 4 faces) and whether the reader needs the manifold library (`.scad`).
pub fn scene_options(name: &str, opts: Option<&Map<String, Value>>) -> (Map<String, Value>, bool) {
    let mut o = Map::new();
    o.insert("limit".into(), Value::from(15000));
    if let Some(x) = opts {
        for (k, v) in x {
            o.insert(k.clone(), v.clone());
        }
    }
    (o, ext_of(name) == "scad")
}

/// One mesh of a scene.
#[derive(Clone, Debug, Default)]
pub struct SceneMesh {
    pub name: String,
    /// x y z per vertex
    pub p: Vec<f64>,
    /// corners per face
    pub counts: Vec<i32>,
    /// vertex index per corner
    pub idx: Vec<i32>,
    /// r g b a per vertex, sRGB 0–1
    pub colors: Option<Vec<f32>>,
    /// r g b a per face, sRGB 0–1
    pub face_colors: Option<Vec<f32>>,
}

/// The points of a scene.
#[derive(Clone, Debug, Default)]
pub struct ScenePoints {
    pub p: Vec<f32>,
    /// r g b per point
    pub c: Option<Vec<u8>>,
    pub count: f64,
    /// how many the file held (0: the shown ones)
    pub of: f64,
}

/// The neutral scene every reader returns.
#[derive(Clone, Debug, Default)]
pub struct Scene {
    pub format: String,
    /// "y", "ydown" or anything else (z up)
    pub up: String,
    /// metres per file unit (None: null)
    pub unit: Option<f64>,
    pub meshes: Vec<SceneMesh>,
    pub points: Option<ScenePoints>,
    pub notes: Map<String, Value>,
}

/// `toPly(m, S, scale)`: a scene mesh as the PLY reader's result (Z up, colours linear).
pub fn to_ply(m: &SceneMesh, up: &str, scale: f64) -> Ply {
    let nv = m.p.len() / 3;
    let mut p = vec![0.0f64; nv * 3];
    for i in 0..nv {
        let (x, y, z) = (m.p[i * 3] * scale, m.p[i * 3 + 1] * scale, m.p[i * 3 + 2] * scale);
        let (a, b, c) = if up == "y" {
            (x, -z, y)
        } else if up == "ydown" {
            (x, z, -y)
        } else {
            (x, y, z)
        };
        p[i * 3] = a;
        p[i * 3 + 1] = b;
        p[i * 3 + 2] = c;
    }
    let nf = m.counts.len();
    let mut start = vec![0i32; nf + 1];
    for f in 0..nf {
        start[f + 1] = start[f].wrapping_add(m.counts[f]);
    }
    let lin = |src: &[f32], n: usize| -> Vec<f32> {
        let g = |k: usize| src.get(k).copied().map_or(f64::NAN, f64::from);
        let mut o = vec![0.0f32; n * 4];
        for i in 0..n {
            o[i * 4] = srgb_to_lin(g(i * 4)) as f32;
            o[i * 4 + 1] = srgb_to_lin(g(i * 4 + 1)) as f32;
            o[i * 4 + 2] = srgb_to_lin(g(i * 4 + 2)) as f32;
            o[i * 4 + 3] = g(i * 4 + 3) as f32;
        }
        o
    };
    Ply {
        vertices: nv,
        faces: nf,
        positions: Some(p),
        normals: None,
        colors: m.colors.as_ref().map(|c| lin(c, nv)),
        uvs: None,
        face_index: Some(m.idx.clone()),
        face_start: Some(start),
        face_colors: m.face_colors.as_ref().map(|c| lin(c, nf)),
        comments: Vec::new(),
        notes: Map::new(),
    }
}

/// `importScene(model, S, name)` → the group (not placed) and the report `{faces, vertices, meshes, colours, points, shownPoints, skipped}`.
pub fn import_scene(model: &mut Model, s: &Scene, name: &str) -> Imported {
    let scale = match s.unit {
        Some(u) if u > 0.0 => u,
        _ => 1.0,
    };
    let top = model.new_def("group", Some(&slice16(if name.is_empty() { "Import" } else { name }, 120)));
    let (mut faces, mut vertices, mut meshes, mut colours, mut points, mut shown) = (0.0, 0.0, 0.0, 0.0f64, 0.0, 0.0);
    let mut skipped: Map<String, Value> = s.notes.clone();
    for m in &s.meshes {
        let r = import_ply(model, &to_ply(m, &s.up, scale), &slice16(if m.name.is_empty() { "Object" } else { &m.name }, 120));
        if let Some(d) = model.def_mut(&top) {
            cc_m3d::model::place(d, &r.def, &IDENT);
        }
        let get = |k: &str| r.report.get(k).and_then(Value::as_f64).unwrap_or(0.0);
        faces += get("faces");
        vertices += get("vertices");
        colours = colours.max(get("colours"));
        meshes += 1.0;
        if let Some(Value::Object(sk)) = r.report.get("skipped") {
            for (k, v) in sk {
                let cur = skipped.get(k).and_then(Value::as_f64).unwrap_or(0.0);
                skipped.insert(k.clone(), Value::from(cur + v.as_f64().unwrap_or(0.0)));
            }
        }
    }
    if let Some(pts) = s.points.as_ref().filter(|p| p.count != 0.0 && !p.count.is_nan()) {
        let n = pts.p.len() / 3;
        points = if pts.of != 0.0 { pts.of } else { n as f64 };
        shown = n as f64;
        // a tetrahedron per point, sized from the cloud's own spacing
        let (mut mn, mut mx) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for i in 0..n {
            for k in 0..3 {
                let v = f64::from(pts.p[i * 3 + k]);
                if v < mn[k] {
                    mn[k] = v;
                }
                if v > mx[k] {
                    mx[k] = v;
                }
            }
        }
        let e = js::max(js::max(mx[0] - mn[0], mx[1] - mn[1]), mx[2] - mn[2]);
        let ext = if e == 0.0 || e.is_nan() { 1.0 } else { e };
        let r = ext * 0.35 / (n as f64).cbrt();
        let mut p = vec![0.0f64; n * 12];
        let fc = vec![3i32; n * 4];
        let mut fi = vec![0i32; n * 12];
        let o = [[0.0, 0.0, r * 1.2], [r, 0.0, -r * 0.6], [-r * 0.5, r * 0.87, -r * 0.6], [-r * 0.5, -r * 0.87, -r * 0.6]];
        let f = [[0, 2, 1], [0, 3, 2], [0, 1, 3], [1, 2, 3]];
        for i in 0..n {
            let (x, mut y, mut z) =
                (f64::from(pts.p[i * 3]) * scale, f64::from(pts.p[i * 3 + 1]) * scale, f64::from(pts.p[i * 3 + 2]) * scale);
            if s.up == "y" {
                let t = y;
                y = -z;
                z = t;
            } else if s.up == "ydown" {
                let t = y;
                y = z;
                z = -t;
            }
            for k in 0..4 {
                p[i * 12 + k * 3] = x + o[k][0] * scale;
                p[i * 12 + k * 3 + 1] = y + o[k][1] * scale;
                p[i * 12 + k * 3 + 2] = z + o[k][2] * scale;
            }
            let b = (i * 4) as i32;
            for (q, fq) in f.iter().enumerate() {
                for c in 0..3 {
                    fi[i * 12 + q * 3 + c] = b + fq[c];
                }
            }
        }
        let mut mesh = Mesh::new();
        if let Ok(bk) = mesh.bulk(&p, n * 4, &fc, &fi) {
            if let Some(cc) = &pts.c {
                let mut seen: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
                for i in 0..n {
                    let g = |k: usize| f64::from(cc.get(i * 3 + k).copied().unwrap_or(0)) / 255.0;
                    let pn = paint_from_linear(srgb_to_lin(g(0)), srgb_to_lin(g(1)), srgb_to_lin(g(2)));
                    if let Ok(pi) = mesh.paint_index(&pn) {
                        for q in 0..4 {
                            let mf = bk.face_of.get(i * 4 + q).copied().unwrap_or(-1);
                            if mf >= 0 {
                                mesh.set_face_mat(mf, pi);
                            }
                        }
                    }
                    seen.insert(pn);
                }
                colours = colours.max(seen.len() as f64);
            }
        }
        let fcount = mesh.face_count() as f64;
        let d = model.new_mesh_def(mesh, Some(&format!("{} points", slice16(if s.format.is_empty() { "points" } else { &s.format }, 40))));
        if let Some(t) = model.def_mut(&top) {
            cc_m3d::model::place(t, &d, &IDENT);
        }
        faces += fcount;
    }
    let mut report = Map::new();
    for (k, v) in
        [("faces", faces), ("vertices", vertices), ("meshes", meshes), ("colours", colours), ("points", points), ("shownPoints", shown)]
    {
        report.insert(k.into(), Value::from(v));
    }
    report.insert("skipped".into(), Value::Object(skipped));
    Imported { def: top, report, units: None }
}
