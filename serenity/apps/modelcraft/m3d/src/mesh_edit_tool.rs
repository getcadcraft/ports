//! The pure helpers of `mesh/edit-tool.js` (0.16.0): `rotate_about` and `select_faces`. The tool itself (pointer, camera,
//! panel) needs the page and is not here.

use crate::mesh_select::MeshSelection;
use crate::mesh_ws::Mesh;
use crate::vec::{P3, add, cross, dot, mul, norm, sub};

/// `rotateAbout(p, c, k, a)`: the point `p` turned by `a` radians about the axis through `c` along `k` (Rodrigues).
pub fn rotate_about(p: P3, c: P3, k: P3, a: f64) -> P3 {
    use crate::jsmath::JsMath;
    let q = sub(p, c);
    let n = norm(k);
    let (co, si) = (a.jcos(), a.jsin());
    add(c, add(add(mul(q, co), mul(cross(n, q), si)), mul(n, dot(n, q) * (1.0 - co))))
}

/// `selectFaces(S, faces, verts)`: select the faces made (and their corners), or the vertices made.
pub fn select_faces(s: &mut MeshSelection, mesh: &Mesh, faces: Option<&[i32]>, verts: Option<&[i32]>) {
    s.clear();
    if let Some(fs) = faces.filter(|f| !f.is_empty()) {
        for &f in fs {
            if f >= 0 {
                if let Some(x) = s.f.get_mut(f as usize) {
                    *x = 1;
                }
            }
        }
        s.flush_from(mesh, "face");
        if s.mode != "face" {
            s.flush_from(mesh, "face");
        }
        return;
    }
    for &v in verts.unwrap_or(&[]) {
        if v >= 0 {
            if let Some(x) = s.v.get_mut(v as usize) {
                *x = 1;
            }
        }
    }
    s.flush_from(mesh, "vert");
}
