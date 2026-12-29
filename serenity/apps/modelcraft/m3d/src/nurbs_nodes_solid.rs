//! nurbs/nodes-solid.js — cc-nurbs (0.9 SU.747c): solids as values for the node editor. Ported from
//! `modelcraft-v0.17.0/app/nurbs/nodes-solid.js`: `is_solid`, `solid_value` (one solid of a patch set as a value) and `merge` (two solid
//! values in one patch set, b's ids renamed where they clash).
//!
//! NOT ported: `setEngine` / `engine` (the host hands in the mesh-Boolean engine `M.Manifold`; `cc-m3d` has no engine to hold), the node
//! definitions `SOLID_NODES` (cc-nodes port tables with `run` closures; the Boolean, fillet and mesh ones call `B.boolean(M, …)`,
//! `BL.fillet(M, …)` and `B.mesh`, which need that engine) and `vc` (a port-table helper).

use std::collections::HashSet;

use crate::nurbs_doc::{Doc, SolidRec, new_doc};
use crate::nurbs_solid::solid;
use crate::nurbs_trim::{Fail, FailVar};

fn no_solid(id: &str) -> Fail {
    Fail::with("nurbs.err.no_solid", vec![("id", FailVar::Text(id.to_string()))])
}

/// `isSolid(v)`: a patch set holding exactly ONE solid.
pub fn is_solid(v: &Doc) -> bool {
    v.solids.as_ref().is_some_and(|s| s.len() == 1)
}

/// `solidValue(doc, id)`: one solid of a patch set as a value: only its faces, the solid's id kept.
pub fn solid_value(doc: &Doc, id: &str) -> Result<Doc, Fail> {
    let b = solid(doc, id).ok_or_else(|| no_solid(id))?;
    let keep: HashSet<&str> = b.faces.iter().map(|s| s.as_str()).collect();
    let mut out = new_doc();
    out.items = doc.items.iter().filter(|i| keep.contains(i.id.as_str())).cloned().collect();
    out.solids = Some(vec![b.clone()]);
    Ok(out)
}

/// The two solids of a merge in one patch set.
#[derive(Clone, Debug)]
pub struct Merged {
    pub doc: Doc,
    pub a: String,
    pub b: String,
}

fn fresh(used: &mut HashSet<String>, pre: &str) -> String {
    let mut n = 1;
    while used.contains(&format!("{pre}{n}")) {
        n += 1;
    }
    let id = format!("{pre}{n}");
    used.insert(id.clone());
    id
}

/// `merge(va, vb)`: two solid values in one patch set (b's ids renamed where they clash).
pub fn merge(va: &Doc, vb: &Doc) -> Result<Merged, Fail> {
    if !is_solid(va) || !is_solid(vb) {
        return Err(no_solid(""));
    }
    let sa = va.solids.as_deref().unwrap_or(&[]);
    let sbs = vb.solids.as_deref().unwrap_or(&[]);
    let (Some(first_a), Some(sb)) = (sa.first(), sbs.first()) else { return Err(no_solid("")) };
    let mut used: HashSet<String> = va.items.iter().map(|i| i.id.clone()).chain(sa.iter().map(|s| s.id.clone())).collect();
    let mut map: Vec<(String, String)> = Vec::new();
    let mut items = Vec::new();
    for it in &vb.items {
        let id = if used.contains(&it.id) {
            fresh(&mut used, "s")
        } else {
            used.insert(it.id.clone());
            it.id.clone()
        };
        map.push((it.id.clone(), id.clone()));
        let mut c = it.clone();
        c.id = id;
        items.push(c);
    }
    let bid = if used.contains(&sb.id) { fresh(&mut used, "b") } else { sb.id.clone() };
    // `map.get(f)` of a face the map does not know is `undefined` in the JS; it is kept as the empty id here
    let faces: Vec<String> = sb.faces.iter().map(|f| map.iter().find(|m| &m.0 == f).map(|m| m.1.clone()).unwrap_or_default()).collect();
    let mut doc = new_doc();
    doc.items = va.items.iter().cloned().chain(items).collect();
    let second = SolidRec { id: bid.clone(), faces, ..sb.clone() };
    doc.solids = Some(vec![first_a.clone(), second]);
    Ok(Merged { doc, a: first_a.id.clone(), b: bid })
}
