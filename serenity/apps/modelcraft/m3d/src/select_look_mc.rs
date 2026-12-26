//! select-look-mc.js (0.13 ORS4.34): two selections ModelCraft lacked. `same_look_faces` selects every visible face with
//! the colour of any given face (no colour counts as one look); `sharp_edges` lists every visible hard edge between
//! exactly two faces that turn away from each other by more than a number of degrees.

use std::collections::HashSet;

use crate::def::{Def, edge_faces, ef_get, face_normal};
use crate::js::{max, min};
use crate::jsmath::JsMath;

fn look_of(f: &crate::def::Face) -> &str {
    f.color.as_deref().unwrap_or("")
}

/// `sameLookFaces(def, faceIds)`: the ids of every visible face whose look is the look of any face in `face_ids`.
pub fn same_look_faces(def: &Def, face_ids: &[f64]) -> Vec<f64> {
    let mut looks: HashSet<&str> = HashSet::new();
    for id in face_ids {
        if let Some(f) = def.faces.get(*id) {
            looks.insert(look_of(f));
        }
    }
    if looks.is_empty() {
        return vec![];
    }
    def.faces.iter().filter(|(_, f)| !f.hidden && looks.contains(look_of(f))).map(|(id, _)| id).collect()
}

/// `sharpEdges(def, deg)` → `(edge id, turn in degrees)`.
pub fn sharp_edges(def: &Def, deg: f64) -> Vec<(f64, f64)> {
    let ef = edge_faces(def);
    let mut nrm: std::collections::HashMap<u64, [f64; 3]> = std::collections::HashMap::new();
    let lim = max(0.0, min(180.0, deg));
    let mut out = Vec::new();
    for (id, e) in def.edges.iter() {
        if e.soft || e.hidden {
            continue;
        }
        let fs = ef_get(&ef, e.a, e.b);
        if fs.len() != 2 {
            continue;
        }
        if def.faces.get(fs[0]).is_some_and(|f| f.hidden) || def.faces.get(fs[1]).is_some_and(|f| f.hidden) {
            continue;
        }
        let mut normal = |fid: f64| -> Option<[f64; 3]> {
            if let Some(n) = nrm.get(&fid.to_bits()) {
                return Some(*n);
            }
            let n = face_normal(def, def.faces.get(fid)?);
            nrm.insert(fid.to_bits(), n);
            Some(n)
        };
        let (Some(a), Some(b)) = (normal(fs[0]), normal(fs[1])) else { continue };
        let c = max(-1.0, min(1.0, a[0] * b[0] + a[1] * b[1] + a[2] * b[2]));
        let turn = (c.jacos() * 180.0) / std::f64::consts::PI;
        if turn > lim + 1e-9 {
            out.push((id, turn));
        }
    }
    out
}
