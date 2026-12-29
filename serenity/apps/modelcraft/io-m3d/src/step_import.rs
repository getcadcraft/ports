//! io/step-import.js: STEP (AP203 / AP214 / AP242) into ModelCraft (0.7 D7.26): each placed solid one welded mesh
//! definition in a group named after the file, turned to metres; the edges inside one STEP face soft and the edges between
//! two faces sharp (`markSharp` by the face each triangle came from); the file's wire edges as curves.
//!
//! This is the importer on its own: it takes what cc-step's reader returns (`readStep`: schema, solids, wires, notes, tol)
//! as a [`StepRead`]. The reader (`io/step/*.js`) is `step_part21`, `step_geom`, `step_csg`, `step_tess`, `step_read`;
//! [`read_step_file`] runs it.

use std::collections::HashMap;

use serde_json::{Map, Value};

use cc_m3d::Model;
use cc_m3d::edges::{EdgeOpts, add_edge};
use cc_m3d::js;
use cc_m3d::mesh_ws::Mesh;
use cc_m3d::ops::tag_curve;
use cc_m3d::vec::IDENT;

use crate::i18n::{t, t_plural};
use crate::meshimp::mark_sharp;
use crate::util::skip as skip_into;

const MM: f64 = 0.001;
const MAX_WIRE_SEGMENTS: f64 = 20000.0;

/// One solid: its name, positions (millimetres) and triangle corners, and the STEP face each triangle came from.
#[derive(Clone, Debug, Default)]
pub struct StepSolid {
    pub name: String,
    pub positions: Vec<f64>,
    pub indices: Vec<f64>,
    pub tri_face: Option<Vec<f64>>,
}

/// A wire edge: points (millimetres), three numbers each.
#[derive(Clone, Debug, Default)]
pub struct StepWire {
    pub points: Vec<f64>,
}

/// A note of the reader: a catalog key and its fills (a number `n` picks the plural form).
#[derive(Clone, Debug)]
pub struct StepNote {
    pub key: String,
    pub vars: Vec<(String, String)>,
}

/// cc-step's `readStep` result.
#[derive(Clone, Debug, Default)]
pub struct StepRead {
    pub schema: String,
    pub solids: Vec<StepSolid>,
    pub wires: Vec<StepWire>,
    pub notes: Vec<StepNote>,
    pub tol: f64,
}

/// `readStepFile(bytes, opts)` (`readStep`, io/step/read.js: [`crate::step_read`]) as the importer takes it. A refusal comes back as
/// its catalog text (`step.err.*`).
pub fn read_step_file(bytes: &[u8]) -> Result<StepRead, String> {
    read_step_file_opts(bytes, false)
}

/// `readStepFile(bytes, { wires })`: with `wires`, the edges of edge-based wireframe models come back as `wires` (a curve-only part).
pub fn read_step_file_opts(bytes: &[u8], wires: bool) -> Result<StepRead, String> {
    use crate::step_read::{ReadOpts, read_step};
    match read_step(bytes, ReadOpts { wires, ..ReadOpts::default() }) {
        Ok(r) => Ok(StepRead {
            schema: r.schema,
            solids: r
                .solids
                .into_iter()
                .map(|s| StepSolid {
                    name: s.name,
                    positions: s.positions,
                    indices: s.indices.iter().map(|&i| f64::from(i)).collect(),
                    tri_face: Some(s.tri_face.iter().map(|&i| f64::from(i)).collect()),
                })
                .collect(),
            wires: r.wires.into_iter().map(|w| StepWire { points: w.points }).collect(),
            notes: r.notes.into_iter().map(|(key, vars)| StepNote { key, vars }).collect(),
            tol: r.tol,
        }),
        Err(e) => {
            let pairs: Vec<(&str, &str)> = e.vars.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
            Err(t(&e.code, &pairs))
        }
    }
}

fn clean_name(s: &str, d: &str) -> String {
    let cleaned: String = s.chars().map(|c| if (c as u32) < 0x20 || c as u32 == 0x7f { ' ' } else { c }).collect();
    let cut = js::slice16(js::trim(&cleaned), 120);
    if cut.is_empty() { d.to_string() } else { cut }
}

fn to_int32(x: f64) -> i32 {
    if !x.is_finite() {
        return 0;
    }
    (x.trunc().rem_euclid(4_294_967_296.0) as u64 as u32) as i32
}

/// `t(n.key, n.vars)`: the plural object's form for `n` when the fills have one.
fn note_text(n: &StepNote) -> String {
    let pairs: Vec<(&str, &str)> = n.vars.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    match n.vars.iter().find(|(k, _)| k == "n") {
        Some((_, v)) => t_plural(&n.key, js::str_num(v), &pairs),
        None => t(&n.key, &pairs),
    }
}

/// What `importStep` returns.
#[derive(Clone, Debug)]
pub struct StepImported {
    pub def: String,
    pub report: Map<String, Value>,
}

/// `importStep(model, read, name)` → the group (not placed) and the report.
pub fn import_step(model: &mut Model, read: &StepRead, name: &str) -> StepImported {
    let mut skipped = Map::new();
    let (mut solids, mut faces, mut vertices, mut curves) = (0.0, 0.0, 0.0, 0.0);
    let notes: Vec<String> = read.notes.iter().map(note_text).collect();
    let top = model.new_def("group", Some(&clean_name(name, "STEP import")));
    let q = js::max(read.tol * 0.05, 1e-9);
    let degenerate = t("stl.note.degenerate", &[]);
    for (si, s) in read.solids.iter().enumerate() {
        let mut key_of: HashMap<String, usize> = HashMap::new();
        let mut pts: Vec<f64> = Vec::new();
        let nv = s.positions.len() / 3;
        let mut map: Vec<usize> = Vec::with_capacity(nv);
        for v in 0..nv {
            let p = |i: usize| s.positions.get(v * 3 + i).copied().unwrap_or(f64::NAN);
            let k =
                format!("{},{},{}", js::num_str(js::round(p(0) / q)), js::num_str(js::round(p(1) / q)), js::num_str(js::round(p(2) / q)));
            let w = *key_of.entry(k).or_insert_with(|| {
                pts.extend([p(0) * MM, p(1) * MM, p(2) * MM]);
                pts.len() / 3 - 1
            });
            map.push(w);
        }
        let mut keep: Vec<i32> = Vec::new();
        let mut keep_face: Vec<f64> = Vec::new();
        let at = |i: usize| -> Option<usize> {
            let ix = s.indices.get(i).copied()?;
            if ix >= 0.0 && ix.fract() == 0.0 { map.get(ix as usize).copied() } else { None }
        };
        let mut i = 0;
        while i < s.indices.len() {
            let (a, b, c) = (at(i), at(i + 1), at(i + 2));
            if a != b && b != c && a != c {
                keep.extend([a.unwrap_or(0) as i32, b.unwrap_or(0) as i32, c.unwrap_or(0) as i32]);
                keep_face.push(match &s.tri_face {
                    Some(tf) => tf.get(i / 3).map_or(f64::NAN, |x| x + 1.0),
                    None => 1.0,
                });
            }
            i += 3;
        }
        let dropped0 = s.indices.len() as f64 / 3.0 - keep.len() as f64 / 3.0;
        if js::truthy(dropped0) {
            skip_into(&mut skipped, &degenerate, dropped0);
        }
        if keep.is_empty() {
            continue;
        }
        let mut mesh = Mesh::new();
        let Ok(bk) = mesh.bulk(&pts, pts.len() / 3, &vec![3; keep.len() / 3], &keep) else { continue };
        if bk.dropped > 0 {
            skip_into(&mut skipped, &degenerate, bk.dropped as f64);
        }
        let mut smooth = vec![0.0; mesh.nf + 1];
        for (k, f) in keep_face.iter().enumerate() {
            if let Some(fo) = bk.face_of.get(k).copied().filter(|x| *x >= 0) {
                if let Some(sl) = smooth.get_mut(fo as usize) {
                    *sl = f64::from(to_int32(*f));
                }
            }
        }
        mark_sharp(&mut mesh, None, Some(&smooth));
        let (fc, vc) = (mesh.face_count() as f64, mesh.vertex_count() as f64);
        let dflt = format!("{} {}", clean_name(name, "STEP"), si + 1);
        let def = model.new_mesh_def(mesh, Some(&clean_name(&s.name, &dflt)));
        if let Some(d) = model.def_mut(&top) {
            cc_m3d::model::place(d, &def, &IDENT);
        }
        solids += 1.0;
        faces += fc;
        vertices += vc;
    }
    // the file's wire edges, one curve each; at most MAX_WIRE_SEGMENTS straight pieces in all
    let mut segs = 0.0;
    for w in &read.wires {
        let mut p: Vec<[f64; 3]> = Vec::new();
        let mut i = 0;
        while i + 2 < w.points.len() {
            p.push([w.points[i] * MM, w.points[i + 1] * MM, w.points[i + 2] * MM]);
            i += 3;
        }
        if p.len() < 2 || segs + p.len() as f64 - 1.0 > MAX_WIRE_SEGMENTS {
            skip_into(&mut skipped, &t("convert.skip.curves", &[]), 1.0);
            continue;
        }
        if let Some(d) = model.def_mut(&top) {
            for pair in p.windows(2) {
                add_edge(d, pair[0], pair[1], EdgeOpts { no_faces: true, hint: None });
            }
            tag_curve(d, &p, "curve", false);
        }
        segs += p.len() as f64 - 1.0;
        curves += 1.0;
    }
    let mut r = Map::new();
    r.insert("solids".into(), Value::from(solids));
    r.insert("faces".into(), Value::from(faces));
    r.insert("vertices".into(), Value::from(vertices));
    r.insert("curves".into(), Value::from(curves));
    r.insert("schema".into(), Value::from(if read.schema == "other" { "STEP" } else { read.schema.as_str() }));
    r.insert("notes".into(), Value::from(notes));
    r.insert("skipped".into(), Value::Object(skipped));
    StepImported { def: top, report: r }
}
