//! io/sc-import.js: a SolidCraft design as shapes. The design is read, and each stored body tessellated, by cc-sc
//! (`io/sc/*.js`, not in this tree), so this module takes what those give: [`ScDesign`] and one [`ScResult`] a body.
//! Ported: `importSc` (each result welded into one mesh definition, named and coloured as in the design, inside a group
//! named after the design) and `buildBodies` (largest body first, results by body; the default runner `buildBody` is
//! cc-sc's and so is the caller's closure here, and the lanes of the JS run one after the other).
//! NOT here: `readScFile` (cc-sc's `openDesign` and the zip index) and `scWorkerRun` (browser workers).
//!
//! Where it differs: a result whose `indices` name a corner past its positions is skipped as unreadable (the JS keeps
//! the triangle with corner 0).

use std::collections::HashMap;

use cc_m3d::Model;
use cc_m3d::js;
use cc_m3d::mesh_ws::Mesh;
use cc_m3d::vec::IDENT;
use serde_json::{Map, Value};

use crate::i18n::{lookup, t};
use crate::meshimp::mark_sharp;
use crate::obj::Imported;
use crate::util::skip;

/// `MAX_BODIES`: most bodies one design brings in.
pub const MAX_BODIES: usize = 2000;
const MM: f64 = 0.001;

/// A note of the design reader: a catalog key and its fills.
#[derive(Clone, Debug, Default)]
pub struct ScNote {
    pub key: String,
    pub vars: Vec<(String, String)>,
}

/// One stored body of a design.
#[derive(Clone, Debug, Default)]
pub struct ScBody {
    pub name: String,
    pub hidden: bool,
    /// the design's colour for it (0–255 numbers), when it has one
    pub color: Option<Vec<f64>>,
    /// how many faces carry a colour of their own
    pub face_colors: usize,
    pub bytes: Vec<u8>,
    pub matrix: Option<Vec<f64>>,
}

/// What cc-sc's reader gives: the notes, the name and the bodies.
#[derive(Clone, Debug, Default)]
pub struct ScDesign {
    pub name: String,
    pub notes: Vec<ScNote>,
    pub bodies: Vec<ScBody>,
}

/// What cc-sc's `buildBody` gives for one body (millimetres, Z up).
#[derive(Clone, Debug, Default)]
pub struct ScResult {
    pub positions: Vec<f64>,
    pub indices: Vec<usize>,
    pub tri_face: Option<Vec<f64>>,
    pub closed: bool,
    /// 0–1 colour numbers
    pub color: Option<Vec<f64>>,
    /// `r.error`: Some(code) (the code may be absent)
    pub error: Option<Option<String>>,
}

/// What runs one body's bytes (with the positions it may use).
pub type ScRun<'a> = dyn FnMut(&[u8], Option<&[f64]>) -> ScResult + 'a;
/// What is told after each body: its index, its result and how many are done.
pub type ScOnBody<'a> = dyn FnMut(usize, &ScResult, usize) + 'a;

/// `buildBodies(design, {run, onBody})`: every body, the largest first; `on_body(index, result, done)` after each.
pub fn build_bodies(design: &ScDesign, run: &mut ScRun<'_>, mut on_body: Option<&mut ScOnBody<'_>>) -> Vec<ScResult> {
    let mut order: Vec<usize> = (0..design.bodies.len()).collect();
    order.sort_by(|a, b| design.bodies[*b].bytes.len().cmp(&design.bodies[*a].bytes.len()));
    let mut results: Vec<Option<ScResult>> = vec![None; design.bodies.len()];
    for (done, i) in order.into_iter().enumerate() {
        let b = &design.bodies[i];
        let r = run(&b.bytes, b.matrix.as_deref());
        if let Some(f) = on_body.as_deref_mut() {
            f(i, &r, done + 1);
        }
        results[i] = Some(r);
    }
    results.into_iter().map(Option::unwrap_or_default).collect()
}

/// `rgb(c)`: an array of at least 3 numbers → '#rrggbb' (each rounded and held to 0–255).
fn rgb(c: Option<&[f64]>) -> Option<String> {
    let c = c.filter(|c| c.len() >= 3)?;
    let mut s = String::from("#");
    for x in &c[..3] {
        let v = js::max(0.0, js::min(255.0, js::round(*x)));
        if v.is_nan() {
            s.push_str("NaN");
        } else {
            let h = format!("{:x}", v as u32);
            if h.len() < 2 {
                s.push('0');
            }
            s.push_str(&h);
        }
    }
    Some(s)
}

/// `cleanName(s, d)`: control characters → spaces, trimmed, at most 120 UTF-16 units; empty → `d`.
fn clean_name(s: &str, d: &str) -> String {
    let c = js::clean_text(s, 120);
    if c.is_empty() { d.to_string() } else { c }
}

/// `has(key)`: the catalog knows the key.
fn has(key: &str) -> bool {
    lookup(key).is_some()
}

/// `importSc(model, design, results, name)` → the group and the report `{bodies, closed, open, faces, vertices, colours, notes, skipped}`.
pub fn import_sc(model: &mut Model, design: &ScDesign, results: &[Option<ScResult>], name: Option<&str>) -> Imported {
    let (mut bodies, mut closed, mut open, mut faces, mut vertices) = (0.0, 0.0, 0.0, 0.0, 0.0);
    let mut notes: Vec<Value> = Vec::new();
    let mut skipped: Map<String, Value> = Map::new();
    for n in &design.notes {
        let known = matches!(
            n.key.as_str(),
            "ccsc.note.newer"
                | "ccsc.note.placements_cut"
                | "ccsc.note.bad_placement"
                | "ccsc.note.unplaced"
                | "ccsc.note.blob_bad"
                | "ccsc.note.materials"
        );
        if known {
            let vars: Vec<(&str, &str)> = n.vars.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
            notes.push(Value::String(t(&n.key, &vars)));
        }
    }
    let face_coloured: usize = design.bodies.iter().map(|b| b.face_colors).sum();
    if face_coloured > 0 {
        skip(&mut skipped, &t("io.import.sc.facecolours", &[]), face_coloured as f64);
    }
    let nm = name.filter(|s| !s.is_empty()).unwrap_or(&design.name);
    let top = model.new_def("group", Some(&clean_name(nm, "SolidCraft design")));
    let q = 1e-6;
    let mut colours: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for (bi, body) in design.bodies.iter().enumerate() {
        let r = results.get(bi).and_then(Option::as_ref);
        if body.hidden {
            skip(&mut skipped, &t("io.import.sc.hidden", &[]), 1.0);
            continue;
        }
        let r = match r {
            Some(r) if r.error.is_none() => r,
            other => {
                let code = other.and_then(|r| r.error.as_ref()).and_then(Option::as_deref).filter(|c| has(c));
                skip(&mut skipped, &t(code.unwrap_or("io.import.sc.unread"), &[]), 1.0);
                continue;
            }
        };
        if bodies as usize >= MAX_BODIES {
            skip(&mut skipped, &t("io.import.sc.toomany", &[("n", &MAX_BODIES.to_string())]), 1.0);
            continue;
        }
        let p = &r.positions;
        let n_v = p.len() / 3;
        let mut key_of: HashMap<String, usize> = HashMap::new();
        let mut pts: Vec<f64> = Vec::new();
        let mut map: Vec<usize> = Vec::with_capacity(n_v);
        for v in 0..n_v {
            let k = format!(
                "{},{},{}",
                js::num_str(js::round(p[v * 3] / q)),
                js::num_str(js::round(p[v * 3 + 1] / q)),
                js::num_str(js::round(p[v * 3 + 2] / q))
            );
            let w = *key_of.entry(k).or_insert_with(|| {
                pts.extend_from_slice(&[p[v * 3] * MM, p[v * 3 + 1] * MM, p[v * 3 + 2] * MM]);
                pts.len() / 3 - 1
            });
            map.push(w);
        }
        if r.indices.iter().any(|i| *i >= n_v) {
            skip(&mut skipped, &t("io.import.sc.unread", &[]), 1.0);
            continue;
        }
        let mut keep: Vec<i32> = Vec::new();
        let mut keep_face: Vec<i32> = Vec::new();
        for (ti, c) in r.indices.as_chunks::<3>().0.iter().enumerate() {
            let (a, b, cc) = (map[c[0]], map[c[1]], map[c[2]]);
            if a != b && b != cc && a != cc {
                keep.extend_from_slice(&[a as i32, b as i32, cc as i32]);
                keep_face.push(match &r.tri_face {
                    // `triFace[i / 3] + 1` stored in an Int32Array: a missing entry is NaN, stored as 0
                    Some(tf) => tf.get(ti).map_or(0, |f| crate::num::to_i32(f + 1.0)),
                    None => 1,
                });
            }
        }
        if keep.is_empty() {
            skip(&mut skipped, &t("io.import.sc.empty", &[]), 1.0);
            continue;
        }
        let mut mesh = Mesh::new();
        let fc = vec![3i32; keep.len() / 3];
        let Ok(bk) = mesh.bulk(&pts, pts.len() / 3, &fc, &keep) else {
            skip(&mut skipped, &t("io.import.sc.unread", &[]), 1.0);
            continue;
        };
        if bk.dropped > 0 {
            skip(&mut skipped, &t("stl.note.degenerate", &[]), bk.dropped as f64);
        }
        let mut smooth = vec![0.0f64; mesh.nf + 1];
        for (k, f) in keep_face.iter().enumerate() {
            if let Some(fo) = bk.face_of.get(k).copied().filter(|fo| *fo >= 0)
                && let Some(s) = smooth.get_mut(fo as usize)
            {
                *s = f64::from(*f);
            }
        }
        mark_sharp(&mut mesh, None, Some(&smooth));
        let scaled: Option<Vec<f64>> = r.color.as_ref().map(|c| c.iter().map(|x| x * 255.0).collect());
        let colour = rgb(body.color.as_deref()).or_else(|| rgb(scaled.as_deref()));
        if let Some(c) = colour
            && let Ok(mi) = mesh.paint_index(&c)
        {
            for fo in bk.face_of.iter().filter(|fo| **fo >= 0) {
                mesh.set_face_mat(*fo, mi);
            }
            colours.insert(c);
        }
        let is_closed = r.closed && mesh.info().closed;
        let (fcount, vcount) = (mesh.face_count() as f64, mesh.vertex_count() as f64);
        let dname = clean_name(&body.name, &format!("{} {}", clean_name(name.unwrap_or(""), "Body"), bi + 1));
        let def = model.new_mesh_def(mesh, Some(&dname));
        if let Some(d) = model.def_mut(&top) {
            cc_m3d::model::place(d, &def, &IDENT);
        }
        bodies += 1.0;
        if is_closed {
            closed += 1.0;
        } else {
            open += 1.0;
        }
        faces += fcount;
        vertices += vcount;
    }
    let mut report = Map::new();
    for (k, v) in [
        ("bodies", bodies),
        ("closed", closed),
        ("open", open),
        ("faces", faces),
        ("vertices", vertices),
        ("colours", colours.len() as f64),
    ] {
        report.insert(k.into(), Value::from(v));
    }
    report.insert("notes".into(), Value::Array(notes));
    report.insert("skipped".into(), Value::Object(skipped));
    Imported { def: top, report, units: None }
}
