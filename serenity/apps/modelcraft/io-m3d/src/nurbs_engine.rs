//! The mesh-Boolean engine of `cc_m3d::nurbs_solid_mesh` on `cc-manifold`: what the JavaScript's host hands to
//! `nurbs/solid.js` `boolean(M, ...)` as `M` (manifold-3d). `cc-m3d` is layer 1 like `cc-manifold` and may not depend on it, so the
//! engine lives here, where both are visible.

use cc_m3d::nurbs_solid_mesh::{EngineMesh, EngineOut, EngineResult, MeshEngine};
use cc_manifold::{Manifold, Mesh, Status};

/// manifold-3d's Manifold, as the nurbs Boolean's engine.
#[derive(Clone, Copy, Debug, Default)]
pub struct ManifoldEngine;

fn mesh_of(m: &EngineMesh) -> Mesh {
    Mesh {
        num_prop: m.num_prop,
        vert_properties: m.vert_properties.clone(),
        tri_verts: m.tri_verts.clone(),
        merge_from_vert: m.merge_from.clone(),
        merge_to_vert: m.merge_to.clone(),
        face_id: m.face_id.clone(),
        ..Mesh::default()
    }
}

impl MeshEngine for ManifoldEngine {
    fn boolean(&self, a: &EngineMesh, b: &EngineMesh, op: &str) -> EngineOut {
        let Ok(ma) = Manifold::from_mesh(&mesh_of(a)) else { return EngineOut::BadA };
        let Ok(mb) = Manifold::from_mesh(&mesh_of(b)) else { return EngineOut::BadB };
        if ma.status() != Status::NoError {
            return EngineOut::BadA;
        }
        if mb.status() != Status::NoError {
            return EngineOut::BadB;
        }
        let r = match op {
            "union" => ma.add(&mb),
            "subtract" => ma.subtract(&mb),
            _ => ma.intersect(&mb),
        };
        if r.is_empty() {
            return EngineOut::Empty;
        }
        let out = r.get_mesh();
        EngineOut::Mesh(EngineResult {
            num_prop: out.num_prop,
            vert_properties: out.vert_properties,
            tri_verts: out.tri_verts,
            face_id: out.face_id,
            merge_from: out.merge_from_vert,
            merge_to: out.merge_to_vert,
        })
    }
}
