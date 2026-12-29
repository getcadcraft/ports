//! trim-section.js (MW.624): swept trims (IfcCovering from sweeps-model.js), drawn-profile beams and columns, and free Solids with a material,
//! cut by a section view. No DOM, millimetres, read-only. [`cut_loops`] (the closed loops where a level plane cuts a closed mesh), [`trim_hatch`]
//! (the pattern of a material word), [`section_trims`] (the elements that get a hatched cut), [`hatch_loops`] and [`trim_section`] (the cut rows of
//! those elements given a hatched layer, on the view record as JSON).
//!
//! `addTrimSource(fn)` of the JavaScript is a list other modules push into; here the only source other than sweeps, beams and columns is the free
//! Solid's ([`crate::draw::solids_model::trim_source`]), which [`section_trims`] calls itself.

use std::collections::{HashMap, HashSet};

use serde_json::{Value as J, json};

use crate::api::R;
use crate::arch_profiles::in_ring;
use crate::draw::m;
use crate::draw::model_beam_ops::read_beams;
use crate::draw::model_columns::read_columns;
use crate::draw::solids_model::{TrimItem, trim_source};
use crate::draw::sweeps_model::read_sweeps;
use crate::draw::writer::W;

pub type V3 = [f64; 3];

/// `cutLoops(tris, z)`: the closed loops `[[x, y, z]…]` where the level plane at z cuts a closed triangle mesh.
pub fn cut_loops(tris: &[[V3; 3]], z: f64) -> Vec<Vec<V3>> {
    let key = |p: &V3| format!("{},{}", crate::js::num_str(m::round(p[0] * 10.0) + 0.0), crate::js::num_str(m::round(p[1] * 10.0) + 0.0));
    let mut segs: Vec<[V3; 2]> = Vec::new();
    for t in tris {
        let mut out: Vec<V3> = Vec::new();
        for i in 0..3 {
            let (a, b) = (t[i], t[(i + 1) % 3]);
            if (a[2] >= z) != (b[2] >= z) {
                let f = (z - a[2]) / (b[2] - a[2]);
                out.push([a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f, z]);
            }
        }
        if out.len() == 2 && key(&out[0]) != key(&out[1]) {
            segs.push([out[0], out[1]]);
        }
    }
    let mut at: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, s) in segs.iter().enumerate() {
        for p in s {
            at.entry(key(p)).or_default().push(i);
        }
    }
    let mut used: HashSet<usize> = HashSet::new();
    let mut loops: Vec<Vec<V3>> = Vec::new();
    for i in 0..segs.len() {
        if !used.insert(i) {
            continue;
        }
        let mut lp = vec![segs[i][0]];
        let mut end = segs[i][1];
        while key(&end) != key(&lp[0]) {
            let Some(j) = at.get(&key(&end)).and_then(|v| v.iter().copied().find(|n| !used.contains(n))) else { break };
            used.insert(j);
            lp.push(end);
            end = if key(&segs[j][0]) == key(&end) { segs[j][1] } else { segs[j][0] };
        }
        if lp.len() >= 3 {
            loops.push(lp);
        }
    }
    loops
}

/// A hatch: the pattern and the spacing a cut of the kind takes (mm of paper-scale span).
#[derive(Clone, Debug, PartialEq)]
pub struct TrimHatch {
    pub pattern: &'static str,
    pub per: f64,
}
/// `trimHatch(material, kind)`: wood, metal, paint and the unnamed: diagonal; plaster and the like: cross; concrete: dots.
pub fn trim_hatch(material: &str, kind: &str) -> TrimHatch {
    let m = material.to_ascii_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| m.contains(w));
    let trim = kind == "trim";
    if has(&["concrete", "cement", "screed"]) {
        return TrimHatch { pattern: "concrete", per: if trim { 1200.0 } else { 450.0 } };
    }
    if has(&["plaster", "gypsum", "render", "stucco", "mortar", "putty", "lime", "stone", "brick", "masonry", "tile"]) {
        return TrimHatch { pattern: "cross", per: if trim { 500.0 } else { 75.0 } };
    }
    TrimHatch { pattern: "diagonal", per: if trim { 500.0 } else { 75.0 } }
}

/// `sectionTrims(w, keyBase)`: the elements that get a hatched cut. A source that fails gives none, as the JavaScript's `try`.
pub fn section_trims(w: &mut W<'_>, key_base: f64) -> R<Vec<TrimItem>> {
    let mut out: Vec<TrimItem> = Vec::new();
    if let Ok(v) = trim_source(w, key_base) {
        out.extend(v);
    }
    if let Ok(list) = read_sweeps(w, None) {
        for s in list {
            let material =
                if s.material.is_empty() { s.profile.as_ref().map(|p| p.name.clone()).unwrap_or_default() } else { s.material.clone() };
            out.push(TrimItem { key: key_base + s.id, guid: s.guid.clone(), kind: "trim", material });
        }
    }
    if let Ok(list) = read_beams(w, None) {
        for b in list.into_iter().filter(|b| b.shape == "profile") {
            if let Some(id) = b.id {
                out.push(TrimItem {
                    key: key_base + id,
                    guid: b.guid.clone().unwrap_or_default(),
                    kind: "beam",
                    material: b.material.clone(),
                });
            }
        }
    }
    if let Ok(list) = read_columns(w, None) {
        for c in list.into_iter().filter(|c| c.shape == "profile") {
            if let Some(id) = c.id {
                out.push(TrimItem {
                    key: key_base + id,
                    guid: c.guid.clone().unwrap_or_default(),
                    kind: "column",
                    material: c.material.clone(),
                });
            }
        }
    }
    Ok(out)
}

fn flat(l: &[V3]) -> Vec<[f64; 2]> {
    l.iter().map(|p| [p[0], p[1]]).collect()
}
/// `hatchLoops(loops, pattern, k)`: a loop inside one other loop is a hole of it (a hollow-core plank's cores stay open), so it is not hatched. MW.1081.
/// The flattened strokes `[x1, y1, x2, y2, …]` of every hatched loop.
pub fn hatch_loops(loops: &[Vec<V3>], pattern: &str, k: f64) -> Vec<f64> {
    let flats: Vec<Vec<[f64; 2]>> = loops.iter().map(|l| flat(l)).collect();
    let inside = |a: usize, b: usize| a != b && flats[a].first().is_some_and(|p| in_ring(*p, &flats[b]));
    let depth: Vec<usize> = (0..loops.len()).map(|i| (0..loops.len()).filter(|&o| inside(i, o)).count()).collect();
    let mut out = Vec::new();
    for i in 0..loops.len() {
        if depth[i] % 2 == 1 {
            continue;
        }
        let holes: Vec<Vec<[f64; 2]>> =
            (0..loops.len()).filter(|&j| depth[j] == depth[i] + 1 && inside(j, i)).map(|j| flats[j].clone()).collect();
        out.extend(crate::drafting::hatch_segments(&flats[i], &holes, pattern, k));
    }
    out
}

/// `trimSection(view, trims, { scale })`: the cut rows of those elements given a hatched layer. The view is the JSON record (`cuts` a list of
/// `{ key, loops, layers?, boundaries? }`); `scale` is 50 when not given (0 = 50 too).
pub fn trim_section(view: &J, trims: &[TrimItem], scale: Option<f64>) -> J {
    let Some(cuts) = view.get("cuts").and_then(J::as_array).filter(|c| !c.is_empty()) else { return view.clone() };
    if trims.is_empty() {
        return view.clone();
    }
    let scale = scale.filter(|s| *s != 0.0 && !s.is_nan()).unwrap_or(50.0);
    let by: HashMap<String, &TrimItem> = trims.iter().map(|t| (crate::js::num_str(t.key), t)).collect();
    let mut changed = false;
    let out: Vec<J> = cuts
        .iter()
        .map(|c| {
            let key = c.get("key").map(|k| k.as_f64().map_or_else(|| k.to_string(), crate::js::num_str)).unwrap_or_default();
            let Some(t) = by.get(&key) else { return c.clone() };
            let loops_j = c.get("loops").and_then(J::as_array).filter(|l| !l.is_empty());
            let Some(loops_j) = loops_j else { return c.clone() };
            if c.get("layers").is_some_and(|l| !l.is_null()) {
                return c.clone();
            }
            let loops: Vec<Vec<V3>> = loops_j
                .iter()
                .map(|l| {
                    l.as_array()
                        .map(|a| a.iter().map(|p| [0, 1, 2].map(|i| p.get(i).and_then(J::as_f64).unwrap_or(f64::NAN))).collect())
                        .unwrap_or_default()
                })
                .collect();
            let h = trim_hatch(&t.material, t.kind);
            let k = if t.kind == "trim" { 0.1 } else { scale / h.per };
            changed = true;
            let mut o = c.as_object().cloned().unwrap_or_default();
            o.insert("trim".into(), json!(t.kind));
            if !o.get("boundaries").is_some_and(|b| !b.is_null()) {
                o.insert("boundaries".into(), json!([]));
            }
            let hatch: Vec<J> = hatch_loops(&loops, h.pattern, k).into_iter().map(crate::jsv::jnum).collect();
            o.insert(
                "layers".into(),
                json!([{ "index": 0, "fill": "none", "polys": loops_j, "color": "#ffffff", "fillColor": "#333333",
                    "hatchSpec": { "pattern": h.pattern, "k": crate::jsv::jnum(k) }, "hatch": hatch }]),
            );
            J::Object(o)
        })
        .collect();
    if !changed {
        return view.clone();
    }
    let mut v = view.as_object().cloned().unwrap_or_default();
    v.insert("cuts".into(), J::Array(out));
    J::Object(v)
}
