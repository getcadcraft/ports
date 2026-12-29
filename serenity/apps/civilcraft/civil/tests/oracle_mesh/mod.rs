//! Summaries of mesh arrays, as the v3 oracle scripts compute them on the JavaScript side: count, sum, an order-sensitive weighted sum and
//! the first and last twelve values.
#![allow(dead_code)]
use cc_civil::site3d_landscape::{LandscapeMesh, Owner};
use serde_json::{Value, json};

pub fn sum_of(a: &[f64]) -> Value {
    let (mut s, mut w) = (0.0, 0.0);
    for (i, v) in a.iter().enumerate() {
        s += v;
        w += v * ((i % 13) as f64 + 1.0);
    }
    let first: Vec<f64> = a.iter().take(12).copied().collect();
    let last: Vec<f64> = a.iter().skip(a.len().saturating_sub(12)).copied().collect();
    json!({ "n": a.len(), "sum": s, "wsum": w, "first": first, "last": last })
}
pub fn owner_json(o: &Owner) -> Value {
    let mut x = json!({ "kind": o.kind });
    if let Some(i) = &o.id {
        x["id"] = i.clone();
    }
    if let Some(n) = &o.name {
        x["name"] = n.clone();
    }
    x
}
pub fn mesh_summary(m: &LandscapeMesh) -> Value {
    let f = |v: &[f32]| -> Vec<f64> { v.iter().map(|x| f64::from(*x)).collect() };
    let u = |v: &[u32]| -> Vec<f64> { v.iter().map(|x| f64::from(*x)).collect() };
    json!({
        "positions": sum_of(&f(&m.positions)), "normals": sum_of(&f(&m.normals)), "colors": sum_of(&f(&m.colors)),
        "indices": sum_of(&u(&m.indices)), "owners": m.owners.iter().map(owner_json).collect::<Vec<_>>(), "triOwner": sum_of(&u(&m.tri_owner)),
    })
}

/// The whole mesh as the oracle scripts dump it when it is small.
pub fn mesh_full(m: &LandscapeMesh) -> Value {
    let f = |v: &[f32]| -> Vec<f64> { v.iter().map(|x| f64::from(*x)).collect() };
    json!({
        "positions": f(&m.positions), "normals": f(&m.normals), "colors": f(&m.colors), "indices": m.indices,
        "owners": m.owners.iter().map(owner_json).collect::<Vec<_>>(), "triOwner": m.tri_owner,
    })
}
