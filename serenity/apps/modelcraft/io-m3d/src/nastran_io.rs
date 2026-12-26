//! io/nastran-io.js: NASTRAN bulk data meshes (.nas, .bdf) in ModelCraft, over [`crate::nastran`] (nastran/index.js).
//!
//! `importBdf(model, bytes, name)`: millimeters, Z up (the format states neither). Up to 50 solid elements: one closed object each;
//! more: the outer faces per property id. Shell elements: their own faces per property id. `exportBdf(model)`: every face as
//! shell elements (triangles and quads), millimeters.

use cc_m3d::Model;
use cc_m3d::earcut::earcut;
use cc_m3d::js;
use cc_m3d::mesh_ws::Mesh;
use cc_m3d::vec::IDENT;
use serde_json::{Map, Value};

use crate::Res;
use crate::i18n::t;
use crate::meshimp::{Corner, mark_sharp, world_faces};
use crate::nastran::{BdfOut, Format, OutElement, Prop, SEPARATE, read_bdf, surface_groups, write_bdf};
use crate::obj::Imported;

fn obj_of(v: &[(String, f64)]) -> Value {
    let mut m = Map::new();
    for (k, n) in v {
        m.insert(k.clone(), Value::from(*n));
    }
    Value::Object(m)
}

/// `importBdf(model, bytes, name)` → the group and the report `{ faces, nodes, elements, counts, skipped, coordSystems }`.
pub fn import_bdf(model: &mut Model, bytes: &[u8], name: &str) -> Res<Imported> {
    let m = read_bdf(bytes)?;
    let top = model.new_def("group", Some(&js::slice16(if name.is_empty() { "NASTRAN" } else { name }, 120)));
    let mut faces = 0.0;
    for g in surface_groups(&m, SEPARATE) {
        let mut local: std::collections::HashMap<usize, i32> = std::collections::HashMap::new();
        let (mut pts, mut fc, mut fi): (Vec<f64>, Vec<i32>, Vec<i32>) = (Vec::new(), Vec::new(), Vec::new());
        for face in &g.faces {
            fc.push(i32::try_from(face.len()).unwrap_or(0));
            for n in face {
                let v = match local.get(n) {
                    Some(v) => *v,
                    None => {
                        let v = i32::try_from(local.len()).unwrap_or(0);
                        local.insert(*n, v);
                        for k in 0..3 {
                            pts.push(m.xyz.get(3 * n + k).copied().unwrap_or(f64::NAN) * 0.001);
                        }
                        v
                    }
                };
                fi.push(v);
            }
        }
        if fc.is_empty() {
            continue;
        }
        let mut mesh = Mesh::new();
        mesh.bulk(&pts, local.len(), &fc, &fi).map_err(|e| cc_m3d::Error::Msg(e.to_string()))?;
        mark_sharp(&mut mesh, None, None);
        // the element's own card and number (data names, as the file writes them)
        let label = match g.eid {
            Some(e) => format!("{} {}", g.typ, js::num_str(e)),
            None => format!("{} {}", if g.solid { "PSOLID" } else { "PSHELL" }, js::num_str(g.pid)),
        };
        faces += mesh.face_count() as f64;
        let id = model.new_mesh_def(mesh, Some(&label));
        if let Some(d) = model.def_mut(&top) {
            cc_m3d::model::place(d, &id, &IDENT);
        }
    }
    let mut skipped: Vec<(String, f64)> = m.skipped.clone();
    if m.bad > 0 {
        // skipped[t('nas.skip.bad')] = m.bad: a name made of digits would sort first, as in the JavaScript object
        let k = t("nas.skip.bad", &[]);
        match skipped.iter_mut().find(|(n, _)| *n == k) {
            Some((_, c)) => *c = m.bad as f64,
            None => skipped.push((k, m.bad as f64)),
        }
        skipped = crate::nastran::js_key_order(skipped);
    }
    let mut report = Map::new();
    report.insert("faces".into(), Value::from(faces));
    report.insert("nodes".into(), Value::from(m.ids.len() as f64));
    report.insert("elements".into(), Value::from(m.elements.len() as f64));
    report.insert("counts".into(), obj_of(&m.counts));
    report.insert("skipped".into(), obj_of(&skipped));
    report.insert("coordSystems".into(), Value::from(m.coord_systems as f64));
    Ok(Imported { def: top, report, units: None })
}

/// The corners of a face with more than four as triangles (ear clipping on the face's flattest side).
fn triangles(cs: &[Corner]) -> Vec<[usize; 3]> {
    let mut n = [0.0f64; 3];
    let l = cs.len();
    for i in 0..l {
        let a = cs.get(i).map_or([f64::NAN; 3], |c| c.pos);
        let b = cs.get((i + 1) % l).map_or([f64::NAN; 3], |c| c.pos);
        for (k, nk) in n.iter_mut().enumerate() {
            *nk += (a[(k + 1) % 3] - b[(k + 1) % 3]) * (a[(k + 2) % 3] + b[(k + 2) % 3]);
        }
    }
    let drop = if n[0].abs() > n[1].abs() && n[0].abs() > n[2].abs() {
        0
    } else if n[1].abs() > n[2].abs() {
        1
    } else {
        2
    };
    let (u, v) = ((drop + 1) % 3, (drop + 2) % 3);
    let data: Vec<f64> = cs.iter().flat_map(|c| [c.pos[u], c.pos[v]]).collect();
    let tri = earcut(&data, &[]);
    let mut out = Vec::new();
    for t3 in tri.as_chunks::<3>().0 {
        let (a, b, c) = (t3[0], t3[1], t3[2]);
        let pa = cs.get(a).map_or([f64::NAN; 3], |c| c.pos);
        let pb = cs.get(b).map_or([f64::NAN; 3], |c| c.pos);
        let pc = cs.get(c).map_or([f64::NAN; 3], |c| c.pos);
        let area = (pb[u] - pa[u]) * (pc[v] - pa[v]) - (pb[v] - pa[v]) * (pc[u] - pa[u]);
        out.push(if area * n[drop] >= 0.0 { [a, b, c] } else { [a, c, b] });
    }
    out
}

/// `exportBdf(model)` → the text and the report `(nodes, elements)`; None when there is no face to write.
pub fn export_bdf(model: &Model) -> Res<Option<(String, usize, usize)>> {
    let mut at: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    let mut xyz: Vec<f64> = Vec::new();
    let mut elements: Vec<OutElement> = Vec::new();
    world_faces(model, false, &mut |cs: Vec<Corner>, _path: &[f64]| {
        let faces: Vec<Vec<usize>> =
            if cs.len() > 4 { triangles(&cs).iter().map(|t| t.to_vec()).collect() } else { vec![(0..cs.len()).collect()] };
        for f in faces {
            let mut node = |p: [f64; 3]| -> usize {
                let mm = [p[0] * 1000.0, p[1] * 1000.0, p[2] * 1000.0];
                // points within a nanometer are one grid
                let key = mm.iter().map(|x| js::num_str(js::round(x * 1e6))).collect::<Vec<_>>().join(",");
                let n = at.len();
                *at.entry(key).or_insert_with(|| {
                    xyz.extend_from_slice(&mm);
                    n
                })
            };
            let all: Vec<usize> = f.iter().map(|i| node(cs.get(*i).map_or([f64::NAN; 3], |c| c.pos))).collect();
            let l = all.len();
            let g: Vec<usize> = all.iter().enumerate().filter(|(i, v)| all.get((i + l - 1) % l) != Some(v)).map(|(_, v)| *v).collect();
            let distinct = g.iter().collect::<std::collections::HashSet<_>>().len() == g.len();
            if g.len() >= 3 && distinct {
                elements.push(OutElement {
                    typ: Some(if g.len() == 4 { "CQUAD4" } else { "CTRIA3" }.into()),
                    eid: None,
                    pid: Some(1.0),
                    g,
                });
            }
        }
    });
    if elements.is_empty() {
        return Ok(None);
    }
    let n_el = elements.len();
    let out = BdfOut {
        xyz,
        ids: None,
        elements,
        props: vec![Prop { card: "PSHELL".into(), pid: 1.0, mid: Some(1.0), t: Some(1.0) }],
        materials: Vec::new(),
        comments: vec!["ModelCraft mesh export, millimeters, Z up".into(), "Add MAT1 1 and the shell thickness before solving".into()],
    };
    let text = write_bdf(&out, Format::Large)?;
    Ok(Some((text, at.len(), n_el)))
}
