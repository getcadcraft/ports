//! explode.js (BimCraft 0.17.0): the parts that are not about the spec text: which elements are the roof (`roofElements`, over the
//! relations it reads, as plain data), the box of one element's run in a batch (`runBox`), and the cutting of batches into the parts an
//! exploded view moves (`splitForExplode`: the roof, and the thin outer walls and the doors and windows in them, by the side of the
//! footprint). The batches are the plain mesh batches of the 3D view (typed arrays as vectors); a batch of copies (`inst`) is not read here.

#![allow(clippy::arithmetic_side_effects, clippy::indexing_slicing)]

use std::collections::{BTreeSet, HashMap, HashSet};

use serde_json::{Map, Value as J};

const FLAT: f64 = 0.6;
const EDGE: f64 = 0.3;
const WALLS: [&str; 3] = ["IfcWall", "IfcWallStandardCase", "IfcCurtainWall"];
const OUTER: [&str; 5] = ["IfcWall", "IfcWallStandardCase", "IfcCurtainWall", "IfcDoor", "IfcWindow"];

/// The runs of the elements of a batch: `ids[i]` is an element's key; its triangles `t0[i]..t0[i]+tn[i]`, its vertices `v0[i]..v0[i]+vn[i]`.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Elems {
    pub ids: Vec<u32>,
    pub t0: Vec<u32>,
    pub tn: Vec<u32>,
    pub v0: Vec<u32>,
    pub vn: Vec<u32>,
}
/// A plain mesh batch. `extra` carries the other properties (storey, color, ...) unchanged.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Batch {
    pub positions: Vec<f32>,
    pub normals: Vec<f32>,
    pub indices: Vec<u32>,
    pub tri_ids: Vec<u32>,
    pub elems: Option<Elems>,
    pub space: bool,
    pub part: Option<String>,
    pub extra: Map<String, J>,
    /// a batch of copies: `splitForExplode` reads a placement list this port does not have.
    pub inst: bool,
}

/// `roofElements(api, WebIFC, modelID)` over the relations as data: `roofs` = ids of the IfcRoof, `slabs` = (id, PredefinedType text) of every slab
/// class, `aggregates` = (whole, parts), `voids` = (building element, opening), `fills` = (opening, filling element).
pub fn roof_elements(
    roofs: &[i64],
    slabs: &[(i64, String)],
    aggregates: &[(i64, Vec<i64>)],
    voids: &[(i64, i64)],
    fills: &[(i64, i64)],
) -> BTreeSet<i64> {
    let mut out: BTreeSet<i64> = roofs.iter().copied().collect();
    for (id, p) in slabs {
        if p.replace('.', "") == "ROOF" {
            out.insert(*id);
        }
    }
    let mut parts: HashMap<i64, Vec<i64>> = HashMap::new();
    for (whole, kids) in aggregates {
        parts.entry(*whole).or_default().extend(kids.iter().copied());
    }
    let mut todo: Vec<i64> = out.iter().copied().collect();
    while let Some(t) = todo.pop() {
        for &p in parts.get(&t).map_or(&[][..], Vec::as_slice) {
            if out.insert(p) {
                todo.push(p);
            }
        }
    }
    if !out.is_empty() {
        let holes: HashSet<i64> = voids.iter().filter(|(e, _)| out.contains(e)).map(|(_, o)| *o).collect();
        if !holes.is_empty() {
            for (o, e) in fills {
                if holes.contains(o) {
                    out.insert(*e);
                }
            }
        }
    }
    out
}

/// `runBox(b, i)`: the box `(lo, hi)` of element run `i` of a batch (Infinity / -Infinity when it has no vertices).
pub fn run_box(b: &Batch, i: usize) -> ([f64; 3], [f64; 3]) {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    let Some(e) = &b.elems else { return (lo, hi) };
    let (v0, vn) = (e.v0.get(i).copied().unwrap_or(0) as usize, e.vn.get(i).copied().unwrap_or(0) as usize);
    for v in v0..v0 + vn {
        for k in 0..3 {
            // an index past the array reads undefined: NaN, which no comparison passes
            let x = b.positions.get(v * 3 + k).map_or(f64::NAN, |x| f64::from(*x));
            if x < lo[k] {
                lo[k] = x;
            }
            if x > hi[k] {
                hi[k] = x;
            }
        }
    }
    (lo, hi)
}

fn side_of(lo: [f64; 3], hi: [f64; 3], min: [f64; 3], max: [f64; 3]) -> &'static str {
    let (tx, tz) = (hi[0] - lo[0], hi[2] - lo[2]);
    if tx <= FLAT && lo[0] - min[0] < EDGE {
        "x-"
    } else if tx <= FLAT && max[0] - hi[0] < EDGE {
        "x+"
    } else if tz <= FLAT && lo[2] - min[2] < EDGE {
        "z-"
    } else if tz <= FLAT && max[2] - hi[2] < EDGE {
        "z+"
    } else {
        ""
    }
}

fn sub_f32(v: &[f32], a: usize, b: usize) -> Vec<f32> {
    let a = a.min(v.len());
    v[a..b.min(v.len()).max(a)].to_vec()
}
fn sub_u32(v: &[u32], a: usize, b: usize) -> Vec<u32> {
    let a = a.min(v.len());
    v[a..b.min(v.len()).max(a)].to_vec()
}
fn put<T: Copy>(dst: &mut [T], at: usize, src: &[T]) {
    for (i, s) in src.iter().enumerate() {
        if let Some(d) = dst.get_mut(at + i) {
            *d = *s;
        }
    }
}

/// `cut(b, labels)`: a finished batch cut into one batch per part (runs of the same label together); one label = the batch itself, tagged.
pub fn cut(b: &Batch, labels: &[String]) -> Result<Vec<Batch>, String> {
    if b.inst {
        return Err("a batch of copies is not read".into());
    }
    let Some(e) = &b.elems else { return Err("TypeError: no elems".into()) };
    let mut order: Vec<&String> = vec![];
    let mut groups: HashMap<&String, Vec<usize>> = HashMap::new();
    for (i, l) in labels.iter().enumerate() {
        if !groups.contains_key(l) {
            order.push(l);
        }
        groups.entry(l).or_default().push(i);
    }
    if groups.len() == 1 {
        let l = &labels[0];
        let mut nb = b.clone();
        if !l.is_empty() {
            nb.part = Some(l.clone());
            return Ok(vec![nb]);
        }
        return Ok(vec![b.clone()]);
    }
    let mut out = vec![];
    for label in order {
        let runs = &groups[label];
        let g = |a: &[u32], i: usize| a.get(i).copied().unwrap_or(0) as usize;
        let (mut nv, mut nt) = (0usize, 0usize);
        for &i in runs {
            nv += g(&e.vn, i);
            nt += g(&e.tn, i);
        }
        let mut pos = vec![0f32; nv * 3];
        let mut nrm = vec![0f32; nv * 3];
        let mut idx = vec![0u32; nt * 3];
        let mut tri = vec![0u32; nt];
        let mut ne = Elems::default();
        let (mut v, mut t) = (0usize, 0usize);
        for &i in runs {
            let (v0, vn, t0, tn) = (g(&e.v0, i), g(&e.vn, i), g(&e.t0, i), g(&e.tn, i));
            put(&mut pos, v * 3, &sub_f32(&b.positions, v0 * 3, (v0 + vn) * 3));
            put(&mut nrm, v * 3, &sub_f32(&b.normals, v0 * 3, (v0 + vn) * 3));
            for k in 0..tn * 3 {
                // Uint32Array arithmetic: indices[...] - v0 + v, kept modulo 2^32 (a missing index reads undefined: NaN, stored as 0)
                let x = b.indices.get(t0 * 3 + k).map_or(0i64, |x| i64::from(*x) - v0 as i64 + v as i64);
                if let Some(d) = idx.get_mut(t * 3 + k) {
                    *d = x as u32;
                }
            }
            put(&mut tri, t, &sub_u32(&b.tri_ids, t0, t0 + tn));
            ne.ids.push(e.ids.get(i).copied().unwrap_or(0));
            ne.t0.push(t as u32);
            ne.tn.push(tn as u32);
            ne.v0.push(v as u32);
            ne.vn.push(vn as u32);
            v += vn;
            t += tn;
        }
        let mut nb = b.clone();
        nb.positions = pos;
        nb.normals = nrm;
        nb.indices = idx;
        nb.tri_ids = tri;
        nb.elems = Some(ne);
        nb.part = if label.is_empty() { None } else { Some(label.clone()) };
        out.push(nb);
    }
    Ok(out)
}

/// `splitForExplode(batches, classOf, keyBase, roofIds)`: the batches with the roof and the outer walls (and their doors and windows) cut
/// into parts. `class_of` maps an element key minus `key_base` to its IFC class. Err = a JS error (a batch of copies, or no elems to cut).
pub fn split_for_explode(
    batches: &[Batch],
    class_of: &HashMap<i64, String>,
    key_base: i64,
    roof_ids: Option<&HashSet<i64>>,
) -> Result<Vec<Batch>, String> {
    let cls = |key: u32| -> Option<String> {
        let k = i64::from(key) - key_base;
        if roof_ids.is_some_and(|r| r.contains(&k)) { Some("IfcRoof".to_string()) } else { class_of.get(&k).cloned() }
    };
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    let mut any = false;
    for b in batches {
        let Some(e) = b.elems.as_ref().filter(|_| !b.space) else { continue };
        if b.inst {
            return Err("a batch of copies is not read".into());
        }
        for (i, id) in e.ids.iter().enumerate() {
            let c = cls(*id);
            if !c.as_deref().is_some_and(|c| WALLS.contains(&c)) {
                continue;
            }
            let (lo, hi) = run_box(b, i);
            for k in 0..3 {
                if lo[k] < min[k] {
                    min[k] = lo[k];
                }
                if hi[k] > max[k] {
                    max[k] = hi[k];
                }
            }
            any = true;
        }
    }
    let mut out = vec![];
    for b in batches {
        let Some(e) = b.elems.as_ref().filter(|_| !b.space) else {
            out.push(b.clone());
            continue;
        };
        let mut labels: Vec<String> = vec![];
        let mut some = false;
        for (i, id) in e.ids.iter().enumerate() {
            let c = cls(*id);
            let mut l = "";
            if c.as_deref() == Some("IfcRoof") {
                l = "roof";
            } else if any && c.as_deref().is_some_and(|c| OUTER.contains(&c)) {
                if b.inst {
                    return Err("a batch of copies is not read".into());
                }
                let (lo, hi) = run_box(b, i);
                l = side_of(lo, hi, min, max);
            }
            if !l.is_empty() {
                some = true;
            }
            labels.push(l.to_string());
        }
        if !some {
            out.push(b.clone());
            continue;
        }
        out.extend(cut(b, &labels)?);
    }
    Ok(out)
}
