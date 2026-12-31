//! ifc-welds.js (BimCraft 0.17.0) against the JavaScript (oracle file data/fp22_b4_welds_oracle.json, which carries the small IFC file):
//!   node tests/oracle_js/fp22_b4_welds.mjs tests/data <bimcraft-0.17.0 release folder>
mod fp22_b2_common;
use std::collections::{HashMap, HashSet};

use cc_bim::ifc_welds as w;
use cc_bim::jsv::jnum;
use cc_io_ifc::geo::ctx::GeoCtx;
use cc_io_ifc::model::{IfcFile, id_key};
use serde_json::{Value as J, json};

const DOC: &str = include_str!("data/fp22_b4_welds_oracle.json");

fn n(v: &J) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
fn f32s(v: &[f32]) -> J {
    J::Array(v.iter().map(|x| jnum(f64::from(*x))).collect())
}
fn u32s(v: &[u32]) -> J {
    json!(v)
}
fn m4(v: &J) -> [f64; 16] {
    let mut o = [0.0; 16];
    for (i, x) in o.iter_mut().enumerate() {
        *x = n(&v[i]);
    }
    o
}
const IDENT: [f64; 16] = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];

fn run(f: &str, a: &[J], doc: &J) -> Option<Result<J, String>> {
    let a0 = a.first().cloned().unwrap_or(J::Null);
    let ifc = doc["ifc"].as_str()?;
    let file = IfcFile::open(ifc.as_bytes()).ok()?;
    let mut g = GeoCtx::new(&file).ok()?;
    let id_of = |name: &J| -> Option<f64> { doc["ids"].get(name.as_str()?).and_then(J::as_f64) };
    Some(Ok(match f {
        "markerRadius" => jnum(w::marker_radius(match a0.as_str() {
            Some("NaN") => f64::NAN,
            Some("Infinity") => f64::INFINITY,
            _ => n(&a0),
        })),
        "rod" => {
            let rods: [([f64; 3], [f64; 3], f64); 12] = [
                ([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], 0.01),
                ([0.0, 0.0, 0.0], [0.0, 1.0, 0.0], 0.01),
                ([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], 0.025),
                ([1.0, 2.0, 3.0], [4.0, 6.0, 8.0], 0.003),
                ([0.0, 0.0, 0.0], [0.000001, 0.0, 0.0], 0.01),
                ([0.0, 0.0, 0.0], [0.00002, 0.0, 0.0], 0.01),
                ([0.0, 0.0, 0.0], [0.3, 0.95, 0.1], 0.004),
                ([0.0, 0.0, 0.0], [0.1, -0.99, 0.2], 0.004),
                ([5.0, 5.0, 5.0], [5.0, 5.0, 5.0], 0.004),
                ([0.0, 0.0, 0.0], [0.0, -3.0, 0.0], 0.01),
                ([0.0, 0.0, 0.0], [-1.0, 0.0, -1.0], 0.01),
                ([0.0, 0.0, 0.0], [0.0, 0.9, 0.0001], 0.004),
            ];
            let mut b = w::Arrays::default();
            if a0 == "two" {
                w::rod(&mut b, &[0.0, 0.0, 0.0], &[1.0, 0.0, 0.0], 0.01);
                w::rod(&mut b, &[1.0, 0.0, 0.0], &[1.0, 1.0, 0.0], 0.01);
                let pos: Vec<f32> = b.pos.iter().map(|x| *x as f32).collect();
                json!({ "pos": f32s(&pos), "idx": b.idx })
            } else {
                let r = rods.get(a0.as_u64()? as usize)?;
                w::rod(&mut b, &r.0, &r.1, r.2);
                let pos: Vec<f32> = b.pos.iter().map(|x| *x as f32).collect();
                let nrm: Vec<f32> = b.nrm.iter().map(|x| *x as f32).collect();
                json!({ "pos": f32s(&pos), "nrm": f32s(&nrm), "idx": b.idx })
            }
        }
        "weldTest" => J::Bool(w::weld_test(&g, id_of(&a0)?).map_err(|e| e.0).ok()?),
        "isWeld" => J::Bool(w::is_weld(&g, id_of(&a0)?).map_err(|e| e.0).ok()?),
        "weldJoins" => json!(w::weld_joins(&g, id_of(&a0)?).map_err(|e| e.0).ok()?),
        "statedSize" => jnum(w::stated_size(&g, id_of(&a0)?, &mut HashMap::new()).map_err(|e| e.0).ok()?),
        "linesOf" => {
            let lines = w::lines_of(&mut g, id_of(&a0)?).map_err(|e| e.0).ok()?;
            J::Array(lines.iter().map(|l| json!({ "pts": l.pts.iter().map(|p| json!([jnum(p[0]), jnum(p[1]), jnum(p[2])])).collect::<Vec<_>>(), "m": l.m.iter().map(|x| jnum(*x)).collect::<Vec<_>>() })).collect())
        }
        "weldMarkers" => {
            let o = &doc["opts"][a0.as_u64()? as usize];
            let drawn: HashSet<u64> = o["o"]["drawn"].as_array().map(|d| d.iter().map(|x| id_key(n(x))).collect()).unwrap_or_default();
            let storey_of: HashMap<u64, f64> =
                o["o"]["storeyOf"].as_array().map(|d| d.iter().map(|p| (id_key(n(&p[0])), n(&p[1]))).collect()).unwrap_or_default();
            let initial: Option<[f64; 16]> = o["C"].as_array().map(|_| m4(&o["C"]));
            let opts = w::Opts {
                key_base: o["o"]["keyBase"].as_f64().unwrap_or(0.0),
                drawn: &drawn,
                storey_of: &storey_of,
                recentre: o["o"]["recentre"] == true,
                coordination: initial.unwrap_or(IDENT),
            };
            let (r, set) = w::weld_markers(&mut g, &opts);
            let batches: Vec<J> = r
                .batches
                .iter()
                .map(|b| {
                    json!({
                        "storey": jnum(b.storey), "space": false, "marker": "weld", "color": w::WELD_COLOR,
                        "positions": f32s(&b.positions), "normals": f32s(&b.normals), "indices": u32s(&b.indices), "triIds": u32s(&b.tri_ids),
                        "elems": { "ids": u32s(&b.ids), "t0": u32s(&b.t0), "tn": u32s(&b.tn), "v0": u32s(&b.v0), "vn": u32s(&b.vn) },
                        "lines": { "positions": f32s(&b.line_positions), "ids": u32s(&b.line_ids), "s0": u32s(&b.s0), "sn": u32s(&b.sn) },
                    })
                })
                .collect();
            let shown = set.or(initial);
            json!({ "ids": r.ids, "noLine": r.no_line, "batches": batches, "set": shown.map(|m| m.iter().map(|x| jnum(*x)).collect::<Vec<_>>()) })
        }
        _ => return None,
    }))
}

#[test]
fn ifc_welds_match_the_javascript() {
    let bad = fp22_b2_common::check_doc(DOC, 170, &run);
    assert!(
        bad.is_empty(),
        "{} differ, first: {:#?}",
        bad.len(),
        bad.iter().take(5).map(|s| s.chars().take(1200).collect::<String>()).collect::<Vec<_>>()
    );
}
