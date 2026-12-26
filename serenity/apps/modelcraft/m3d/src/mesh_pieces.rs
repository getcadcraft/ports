//! `mesh/pieces.js` (0.16.0, 0.15) — one mesh into several, several into one: `piece_faces` (the connected pieces),
//! `split_mesh`, `take_faces` and `join_meshes` (each part moved by a column-major 4×4; a mirrored part's faces are wound
//! the other way round; paint, UVs, colours and every other layer go with the faces; custom normals turned by the inverse
//! transpose). Works on `Mesh::to_arrays()` / `Mesh::from_arrays` as the JavaScript works on `toArrays` / `fromArrays`.

use crate::js;
use crate::mesh_ws::{ArrayAttr, AttrType, Domain, Mesh, MeshArrays};
use std::collections::HashMap;

/// `roots(a)`: union-find over the points of `to_arrays()`: the root of every point.
fn roots(a: &MeshArrays) -> Vec<usize> {
    let mut up: Vec<usize> = (0..a.nv).collect();
    fn find(up: &mut [usize], mut v: usize) -> usize {
        while up[v] != v {
            up[v] = up[up[v]];
            v = up[v];
        }
        v
    }
    let mut c = 0usize;
    for f in 0..a.nf {
        let n = a.fc[f] as usize;
        for q in 1..n {
            let x = find(&mut up, a.fi[c] as usize);
            let y = find(&mut up, a.fi[c + q] as usize);
            if x != y {
                up[y] = x;
            }
        }
        c += n;
    }
    for v in 0..a.nv {
        up[v] = find(&mut up, v);
    }
    up
}
/// `groups(a)`: face numbers of `to_arrays()` grouped by piece (in order of the first face of each).
fn groups(a: &MeshArrays) -> Vec<Vec<usize>> {
    let root = roots(a);
    let mut at: HashMap<usize, usize> = HashMap::new();
    let mut out: Vec<Vec<usize>> = vec![];
    let mut c = 0usize;
    for f in 0..a.nf {
        let r = root[a.fi[c] as usize];
        let g = *at.entry(r).or_insert_with(|| {
            out.push(vec![]);
            out.len() - 1
        });
        out[g].push(f);
        c += a.fc[f] as usize;
    }
    out
}
fn live_faces(mesh: &Mesh) -> Vec<i32> {
    (0..mesh.nf as i32).filter(|&f| !mesh.face_dead(f)).collect()
}
/// `pieceFaces(mesh)`: the connected pieces (faces joined by shared points), in face order.
pub fn piece_faces(mesh: &Mesh) -> Vec<Vec<i32>> {
    let ids = live_faces(mesh);
    groups(&mesh.to_arrays()).into_iter().map(|g| g.into_iter().map(|i| ids[i]).collect()).collect()
}

fn starts(a: &MeshArrays) -> Vec<usize> {
    let mut out = Vec::with_capacity(a.nf);
    let mut c = 0usize;
    for f in 0..a.nf {
        out.push(c);
        c += a.fc[f] as usize;
    }
    out
}

/// `subset(a, start, list, extra)`: the arrays of faces `list` (`to_arrays` numbering) of `a`; `start` = first corner of every
/// face; `extra` = loose points to keep.
fn subset(a: &MeshArrays, start: &[usize], list: &[usize], extra: &[usize]) -> MeshArrays {
    let mut vmap: HashMap<i32, usize> = HashMap::new();
    let mut verts: Vec<usize> = vec![];
    let mut vert = |v: i32| -> usize {
        *vmap.entry(v).or_insert_with(|| {
            verts.push(v as usize);
            verts.len() - 1
        })
    };
    let nc: usize = list.iter().map(|&f| a.fc[f] as usize).sum();
    let nf = list.len();
    let (mut fc, mut fi, mut fm, mut ff, mut hf) = (vec![0i32; nf], vec![0i32; nc], vec![0i32; nf], vec![0u8; nf], vec![0u8; nc]);
    let mut corners = vec![0usize; nc];
    let mut paints: Vec<String> = vec![];
    let mut pmap: HashMap<i32, i32> = HashMap::new();
    let mut k = 0usize;
    for (i, &f) in list.iter().enumerate() {
        fc[i] = a.fc[f];
        ff[i] = a.ff.get(f).copied().unwrap_or(0);
        let m = a.fm.get(f).copied().unwrap_or(-1);
        if m >= 0 && (m as usize) < a.paints.len() {
            let id = *pmap.entry(m).or_insert_with(|| {
                paints.push(a.paints[m as usize].clone());
                paints.len() as i32 - 1
            });
            fm[i] = id;
        } else {
            fm[i] = -1;
        }
        for q in 0..a.fc[f] as usize {
            let c = start[f] + q;
            corners[k] = c;
            fi[k] = vert(a.fi[c]) as i32;
            hf[k] = a.hf.get(c).copied().unwrap_or(0);
            k += 1;
        }
    }
    for &v in extra {
        vert(v as i32);
    }
    let nv = verts.len();
    let mut p = vec![0.0; nv * 3];
    let mut vf = vec![0u8; nv];
    for (i, &v) in verts.iter().enumerate() {
        for q in 0..3 {
            p[i * 3 + q] = a.p[v * 3 + q];
        }
        vf[i] = a.vf.get(v).copied().unwrap_or(0);
    }
    let attrs = a
        .attrs
        .iter()
        .map(|l| {
            let from: Vec<usize> = match l.domain {
                Domain::Vertex => verts.clone(),
                Domain::Face => list.to_vec(),
                _ => corners.clone(),
            };
            let s = l.size;
            let mut data = vec![0.0; from.len() * s];
            for (i, &x) in from.iter().enumerate() {
                for j in 0..s {
                    data[i * s + j] = l.data.get(x * s + j).copied().unwrap_or(0.0);
                }
            }
            ArrayAttr { name: l.name.clone(), domain: l.domain, size: s, ty: l.ty, data }
        })
        .collect();
    MeshArrays { nv, nf, p, fc, fi, fm, ff, vf, hf, paints, attrs }
}

/// What `splitMesh` returns: the number of pieces, and a mesh per piece (None when there are more than `max`).
pub struct Split {
    pub count: usize,
    pub meshes: Option<Vec<Mesh>>,
}
/// `splitMesh(mesh, max)`: a new `Mesh` per piece; loose points stay with the first piece. A mesh of one piece gives one mesh.
pub fn split_mesh(mesh: &Mesh, max: Option<usize>) -> Result<Split, &'static str> {
    let a = mesh.to_arrays();
    let g = groups(&a);
    if max.is_some_and(|m| g.len() > m) {
        return Ok(Split { count: g.len(), meshes: None });
    }
    let mut used = vec![false; a.nv];
    for &c in &a.fi {
        if let Some(u) = used.get_mut(c as usize) {
            *u = true;
        }
    }
    let loose: Vec<usize> = (0..a.nv).filter(|&v| !used[v]).collect();
    let start = starts(&a);
    let mut meshes = Vec::with_capacity(g.len());
    for (i, list) in g.iter().enumerate() {
        meshes.push(Mesh::from_arrays(&subset(&a, &start, list, if i == 0 { &loose } else { &[] }))?);
    }
    Ok(Split { count: g.len(), meshes: Some(meshes) })
}

/// `takeFaces(mesh, faces)`: a new `Mesh` of just those faces (the source is left as it is).
pub fn take_faces(mesh: &Mesh, faces: &[i32]) -> Result<Mesh, &'static str> {
    let a = mesh.to_arrays();
    let at: HashMap<i32, usize> = live_faces(mesh).into_iter().enumerate().map(|(i, f)| (f, i)).collect();
    let list: Vec<usize> = faces.iter().filter_map(|f| at.get(f).copied()).collect();
    Mesh::from_arrays(&subset(&a, &starts(&a), &list, &[]))
}

/// One part of `join_meshes`: the mesh, the column-major 4×4 that puts it in the result's frame, and the paint its
/// unpainted faces take (None: they stay unpainted).
pub struct JoinPart<'a> {
    pub mesh: &'a Mesh,
    pub m: [f64; 16],
    pub paint: Option<String>,
}

fn fit(ty: AttrType, x: f64) -> f64 {
    match ty {
        AttrType::F32 => f64::from(x as f32),
        AttrType::I32 => f64::from(x as i32),
    }
}

/// `turnNormals(data, c0, n, m, det)`: custom normals by the inverse transpose of the matrix's 3×3 part (its cofactors,
/// signed by the determinant).
pub fn turn_normals(data: &mut [f64], c0: usize, n: usize, m: &[f64; 16], det: f64) {
    let s = if det < 0.0 { -1.0 } else { 1.0 };
    let c = [
        m[5] * m[10] - m[9] * m[6],
        m[9] * m[2] - m[1] * m[10],
        m[1] * m[6] - m[5] * m[2],
        m[8] * m[6] - m[4] * m[10],
        m[0] * m[10] - m[8] * m[2],
        m[4] * m[2] - m[0] * m[6],
        m[4] * m[9] - m[8] * m[5],
        m[8] * m[1] - m[0] * m[9],
        m[0] * m[5] - m[4] * m[1],
    ];
    for i in c0..c0 + n {
        let (x, y, z) = (data[i * 3], data[i * 3 + 1], data[i * 3 + 2]);
        let u = s * (c[0] * x + c[3] * y + c[6] * z);
        let v = s * (c[1] * x + c[4] * y + c[7] * z);
        let w = s * (c[2] * x + c[5] * y + c[8] * z);
        let l = js::or(js::hypot3(u, v, w), 1.0);
        data[i * 3] = fit(AttrType::F32, u / l);
        data[i * 3 + 1] = fit(AttrType::F32, v / l);
        data[i * 3 + 2] = fit(AttrType::F32, w / l);
    }
}

/// `joinMeshes(list)`: one `Mesh` of several, each part moved by its matrix.
pub fn join_meshes(list: &[JoinPart]) -> Result<Mesh, &'static str> {
    let parts: Vec<(&JoinPart, MeshArrays)> = list.iter().map(|x| (x, x.mesh.to_arrays())).collect();
    let (mut nv, mut nf, mut nc) = (0usize, 0usize, 0usize);
    for (_, a) in &parts {
        nv += a.nv;
        nf += a.nf;
        nc += a.fi.len();
    }
    let mut p = vec![0.0; nv * 3];
    let mut vf = vec![0u8; nv];
    let (mut fc, mut fi, mut fm, mut ff, mut hf) = (vec![0i32; nf], vec![0i32; nc], vec![0i32; nf], vec![0u8; nf], vec![0u8; nc]);
    let mut paints: Vec<String> = vec![];
    let mut pmap: HashMap<String, i32> = HashMap::new();
    let mut paint = |s: Option<&str>| -> i32 {
        match s {
            None => -1,
            Some("") => -1,
            Some(s) => *pmap.entry(s.to_string()).or_insert_with(|| {
                paints.push(s.to_string());
                paints.len() as i32 - 1
            }),
        }
    };
    // the layers of any part; custom normals only when every part has them (a zero normal would shade black)
    let mut layers: Vec<&ArrayAttr> = vec![];
    for (_, a) in &parts {
        for l in &a.attrs {
            if !layers.iter().any(|x| x.name == l.name) {
                layers.push(l);
            }
        }
    }
    if !parts.iter().all(|(_, a)| a.attrs.iter().any(|l| l.name == "normal")) {
        layers.retain(|l| l.name != "normal");
    }
    let mut attrs: Vec<ArrayAttr> = layers
        .iter()
        .map(|l| {
            let n = match l.domain {
                Domain::Vertex => nv,
                Domain::Face => nf,
                _ => nc,
            };
            let mut data = vec![0.0; n * l.size];
            if l.name == "color" {
                data.iter_mut().for_each(|x| *x = 1.0);
            }
            ArrayAttr { name: l.name.clone(), domain: l.domain, size: l.size, ty: l.ty, data }
        })
        .collect();
    let (mut v0, mut f0, mut c0) = (0usize, 0usize, 0usize);
    for (part, a) in &parts {
        let m = &part.m;
        let det = m[0] * (m[5] * m[10] - m[9] * m[6]) - m[4] * (m[1] * m[10] - m[9] * m[2]) + m[8] * (m[1] * m[6] - m[5] * m[2]);
        for v in 0..a.nv {
            let (x, y, z) = (a.p[v * 3], a.p[v * 3 + 1], a.p[v * 3 + 2]);
            let o = (v0 + v) * 3;
            p[o] = m[0] * x + m[4] * y + m[8] * z + m[12];
            p[o + 1] = m[1] * x + m[5] * y + m[9] * z + m[13];
            p[o + 2] = m[2] * x + m[6] * y + m[10] * z + m[14];
            vf[v0 + v] = a.vf.get(v).copied().unwrap_or(0);
        }
        // a mirrored part's faces are wound the other way round so they still face out: corner k is the old corner
        // (n − k) mod n, and the edge leaving it is the old edge n − 1 − k
        let mut from = vec![0usize; a.fi.len()];
        let mut edge_from = vec![0usize; a.fi.len()];
        let mut c = 0usize;
        for f in 0..a.nf {
            let n = a.fc[f] as usize;
            for k in 0..n {
                from[c + k] = if det < 0.0 { c + ((n - k) % n) } else { c + k };
                edge_from[c + k] = if det < 0.0 { c + n - 1 - k } else { c + k };
            }
            fc[f0 + f] = n as i32;
            ff[f0 + f] = a.ff.get(f).copied().unwrap_or(0);
            let fmv = a.fm.get(f).copied().unwrap_or(-1);
            let own = part.paint.as_deref();
            let chosen: Option<&str> = if fmv >= 0 {
                match a.paints.get(fmv as usize).map(String::as_str) {
                    Some(s) if !s.is_empty() => Some(s),
                    _ => own,
                }
            } else {
                own
            };
            fm[f0 + f] = paint(chosen);
            c += n;
        }
        for c in 0..a.fi.len() {
            fi[c0 + c] = a.fi[from[c]] + v0 as i32;
            hf[c0 + c] = a.hf.get(edge_from[c]).copied().unwrap_or(0);
        }
        for l in &a.attrs {
            let Some(out) = attrs.iter_mut().find(|x| x.name == l.name) else { continue };
            if out.domain != l.domain || out.size != l.size || out.ty != l.ty {
                continue;
            }
            let s = l.size;
            match l.domain {
                Domain::Vertex => {
                    for i in 0..a.nv * s {
                        out.data[v0 * s + i] = l.data.get(i).copied().unwrap_or(0.0);
                    }
                }
                Domain::Face => {
                    for i in 0..a.nf * s {
                        out.data[f0 * s + i] = l.data.get(i).copied().unwrap_or(0.0);
                    }
                }
                _ => {
                    let map = if l.domain == Domain::Edge { &edge_from } else { &from };
                    for c in 0..a.fi.len() {
                        for j in 0..s {
                            out.data[(c0 + c) * s + j] = l.data.get(map[c] * s + j).copied().unwrap_or(0.0);
                        }
                    }
                    if l.name == "normal" {
                        turn_normals(&mut out.data, c0, a.fi.len(), m, det);
                    }
                }
            }
        }
        v0 += a.nv;
        f0 += a.nf;
        c0 += a.fi.len();
    }
    Mesh::from_arrays(&MeshArrays { nv, nf, p, fc, fi, fm, ff, vf, hf, paints, attrs })
}
