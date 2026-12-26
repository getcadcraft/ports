//! io/ifc-graft.js: `buildMeshes` (the slow part of an IFC import, outside `model.change`): each shape web-ifc made (positions
//! and triangle indices) becomes one welded mesh. Points closer than 0.01 mm are one vertex, triangles that fall in on
//! themselves are dropped, and the edge between two triangles of one flat face stays soft while a real corner (more than 30
//! degrees) is a sharp edge. `meshOf` of the JavaScript is [`mesh_of`].
//!
//! The rest of ifc-graft.js (`graftIfc`, `tagNamed`, `wantedTag`) is in the ledger as blocked: it needs the model's tags to carry
//! `ifcMade`. Where it differs: a triangle that names a vertex past the positions is dropped (the JavaScript compares
//! `undefined`s); progress is reported and an abort asked after every shape, not after 40 ms of work.

use std::collections::HashMap;

use cc_m3d::js;
use cc_m3d::mesh_ws::{FL_SHARP, Mesh};

/// Points closer than 0.01 mm are one vertex.
const WELD: f64 = 1e5;

/// One shape of the IFC package: x y z per vertex, three vertex numbers per triangle.
#[derive(Clone, Debug, Default)]
pub struct IfcShape {
    pub pos: Vec<f64>,
    pub idx: Vec<usize>,
}

/// `meshOf(shape)`.
pub fn mesh_of(shape: &IfcShape) -> Mesh {
    let pos = &shape.pos;
    let nv = pos.len() / 3;
    let mut map: HashMap<String, usize> = HashMap::new();
    let mut remap: Vec<usize> = Vec::with_capacity(nv);
    let mut pts: Vec<f64> = Vec::new();
    for i in 0..nv {
        let k = format!(
            "{},{},{}",
            js::num_str(js::round(pos[i * 3] * WELD)),
            js::num_str(js::round(pos[i * 3 + 1] * WELD)),
            js::num_str(js::round(pos[i * 3 + 2] * WELD))
        );
        let v = *map.entry(k).or_insert_with(|| {
            pts.extend_from_slice(&[pos[i * 3], pos[i * 3 + 1], pos[i * 3 + 2]]);
            pts.len() / 3 - 1
        });
        remap.push(v);
    }
    let mut fi: Vec<i32> = Vec::new();
    for t in shape.idx.as_chunks::<3>().0 {
        let (Some(a), Some(b), Some(c)) = (remap.get(t[0]), remap.get(t[1]), remap.get(t[2])) else { continue };
        if a != b && b != c && a != c {
            fi.extend_from_slice(&[*a as i32, *b as i32, *c as i32]);
        }
    }
    let mut mesh = Mesh::new();
    if fi.is_empty() {
        return mesh;
    }
    let fc = vec![3i32; fi.len() / 3];
    if mesh.bulk(&pts, pts.len() / 3, &fc, &fi).is_err() {
        return Mesh::new();
    }
    // the diagonals of a flat face stay soft (not drawn); a real corner is a sharp edge
    let sharp = (30.0 * std::f64::consts::PI / 180.0).cos();
    let nh = i32::try_from(mesh.nh).unwrap_or(0);
    for h in 0..nh {
        let tw = mesh.half_edge_twin(h);
        if tw < h {
            continue;
        }
        let a = mesh.face_normal(mesh.half_edge_face(h));
        let b = mesh.face_normal(mesh.half_edge_face(tw));
        if a[0] * b[0] + a[1] * b[1] + a[2] * b[2] < sharp {
            mesh.set_edge_flag(h, FL_SHARP, true);
        }
    }
    mesh
}

/// `buildMeshes(shapes, { onProgress, signal })` → one mesh a shape, or None when `aborted` says so.
pub fn build_meshes(
    shapes: &[IfcShape],
    mut on_progress: Option<&mut dyn FnMut(usize, usize)>,
    aborted: Option<&dyn Fn() -> bool>,
) -> Option<Vec<Mesh>> {
    let mut out = Vec::with_capacity(shapes.len());
    for (i, s) in shapes.iter().enumerate() {
        out.push(mesh_of(s));
        if let Some(p) = on_progress.as_deref_mut() {
            p(i + 1, shapes.len());
        }
        if aborted.is_some_and(|a| a()) {
            return None;
        }
    }
    Some(out)
}
