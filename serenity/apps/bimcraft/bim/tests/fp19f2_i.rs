// Oracle test for explode_split (roofElements, runBox, splitForExplode of explode.js): the expected values come from the JavaScript
// (node tests/fp19f2_i_oracle.mjs tests/data/fp19f2_i_oracle.json <bimcraft-0.17.0 folder>), never from the Rust.
mod fp19f_common;
use std::collections::{HashMap, HashSet};

use cc_bim::explode_read as er;
use cc_bim::explode_split as ex;
use cc_bim::jsv::{jnum, jstr, num};
use serde_json::{Map, Value as J, json};

const DOC: &str = include_str!("data/fp19f2_i_oracle.json");

fn arr(v: Option<&J>) -> &[J] {
    v.and_then(J::as_array).map_or(&[], Vec::as_slice)
}
fn u32s(v: Option<&J>) -> Vec<u32> {
    arr(v).iter().map(|x| num(Some(x)) as u32).collect()
}
fn f32s(v: Option<&J>) -> Vec<f32> {
    arr(v).iter().map(|x| num(Some(x)) as f32).collect()
}
fn batch_of(j: &J) -> ex::Batch {
    let mut extra = Map::new();
    if let Some(o) = j.as_object() {
        for (k, v) in o {
            if !["positions", "normals", "indices", "triIds", "elems", "space", "part"].contains(&k.as_str()) {
                extra.insert(k.clone(), v.clone());
            }
        }
    }
    ex::Batch {
        positions: f32s(j.get("positions")),
        normals: f32s(j.get("normals")),
        indices: u32s(j.get("indices")),
        tri_ids: u32s(j.get("triIds")),
        elems: j.get("elems").filter(|e| !e.is_null()).map(|e| ex::Elems {
            ids: u32s(e.get("ids")),
            t0: u32s(e.get("t0")),
            tn: u32s(e.get("tn")),
            v0: u32s(e.get("v0")),
            vn: u32s(e.get("vn")),
        }),
        space: j.get("space").is_some_and(|s| s == &J::Bool(true)),
        part: j.get("part").and_then(J::as_str).map(str::to_string),
        extra,
        inst: false,
    }
}
fn batch_json(b: &ex::Batch) -> J {
    let mut o = b.extra.clone();
    let n32 = |v: &[u32]| J::Array(v.iter().map(|x| jnum(f64::from(*x))).collect());
    o.insert("positions".into(), J::Array(b.positions.iter().map(|x| jnum(f64::from(*x))).collect()));
    o.insert("normals".into(), J::Array(b.normals.iter().map(|x| jnum(f64::from(*x))).collect()));
    o.insert("indices".into(), n32(&b.indices));
    o.insert("triIds".into(), n32(&b.tri_ids));
    if let Some(e) = &b.elems {
        o.insert("elems".into(), json!({ "ids": n32(&e.ids), "t0": n32(&e.t0), "tn": n32(&e.tn), "v0": n32(&e.v0), "vn": n32(&e.vn) }));
    }
    if b.space {
        o.insert("space".into(), J::Bool(true));
    }
    if let Some(p) = &b.part {
        o.insert("part".into(), jstr(p));
    }
    J::Object(o)
}
fn ids(v: &J) -> Vec<i64> {
    arr(Some(v)).iter().map(|x| num(Some(x)) as i64).collect()
}
fn run(name: &str, a: &[J]) -> Option<J> {
    let a0 = a.first()?;
    Some(match name {
        "splitForExplode" | "splitCount" => {
            let batches: Vec<ex::Batch> = arr(Some(a0)).iter().map(batch_of).collect();
            let class_of: HashMap<i64, String> =
                arr(a.get(1)).iter().map(|p| (num(p.get(0)) as i64, p.get(1).and_then(J::as_str).unwrap_or("").to_string())).collect();
            let roof: Option<HashSet<i64>> = a.get(3).filter(|r| !r.is_null()).map(|r| ids(r).into_iter().collect());
            match ex::split_for_explode(&batches, &class_of, num(a.get(2)) as i64, roof.as_ref()) {
                Ok(v) if name == "splitCount" => json!(v.len()),
                Ok(v) => J::Array(v.iter().map(batch_json).collect()),
                Err(_) => json!({ "$throws": true }),
            }
        }
        "runBox" => {
            let (lo, hi) = ex::run_box(&batch_of(a0), num(a.get(1)) as usize);
            json!({ "lo": lo.map(jnum), "hi": hi.map(jnum) })
        }
        "roofElements" => {
            let m = a0;
            let roofs = ids(m.get("roofs")?);
            let text = |p: &J| -> String {
                match p.as_str() {
                    Some(s) => s.strip_prefix("v:").unwrap_or(s).to_string(),
                    None => String::new(),
                }
            };
            // `[id, predefined, type]`: the type (2, 3, 4) only says which slab class holds it
            let slabs: Vec<(i64, String)> =
                arr(m.get("slabs")).iter().map(|s| (num(s.get(0)) as i64, text(s.get(1).unwrap_or(&J::Null)))).collect();
            let aggs: Vec<(i64, Vec<i64>)> =
                arr(m.get("aggs")).iter().map(|s| (num(s.get(1)) as i64, ids(s.get(2).unwrap_or(&J::Null)))).collect();
            let voids: Vec<(i64, i64)> = arr(m.get("voids")).iter().map(|s| (num(s.get(1)) as i64, num(s.get(2)) as i64)).collect();
            let fills: Vec<(i64, i64)> = arr(m.get("fills")).iter().map(|s| (num(s.get(1)) as i64, num(s.get(2)) as i64)).collect();
            json!(ex::roof_elements(&roofs, &slabs, &aggs, &voids, &fills))
        }
        "readTrades" => {
            let mut m = er::TradeModel::default();
            if let Some(o) = a0.get("lines").and_then(J::as_object) {
                for (k, v) in o {
                    m.lines.insert(k.parse().ok()?, v.clone());
                }
            }
            if let Some(o) = a0.get("types").and_then(J::as_object) {
                for (k, v) in o {
                    m.type_names.insert(k.parse().ok()?, v.as_str()?.to_string());
                }
            }
            if let Some(o) = a0.get("byType").and_then(J::as_object) {
                for (k, v) in o {
                    m.by_type.insert(k.clone(), ids(v));
                }
            }
            m.no_class = arr(a0.get("noClass")).iter().filter_map(|x| x.as_str().map(str::to_string)).collect();
            let class_of: Vec<(i64, String)> =
                arr(a.get(1)).iter().map(|p| (num(p.get(0)) as i64, p.get(1).and_then(J::as_str).unwrap_or("").to_string())).collect();
            let roof: Option<HashSet<i64>> = a.get(3).filter(|r| !r.is_null()).map(|r| ids(r).into_iter().collect());
            let r = er::read_trades(&m, &class_of, num(a.get(2)) as i64, roof.as_ref());
            J::Array(r.into_iter().map(|(k, t)| json!([k, t])).collect())
        }
        _ => return None,
    })
}

#[test]
fn fp19f2_i_explode_split() {
    let bad = fp19f_common::check(DOC, &run);
    assert!(bad.is_empty(), "{} differ:\n{}", bad.len(), bad.iter().take(25).cloned().collect::<Vec<_>>().join("\n"));
}
