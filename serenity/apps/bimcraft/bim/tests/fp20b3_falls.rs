// Oracle test for the heights way of floor-falls.js: expected values come from the JavaScript
// (node tests/fp20b3_falls_oracle.mjs tests/data/fp20b3_falls_oracle.json <bimcraft-0.17.0 folder>), never from the Rust.
mod fp19f_common;
use cc_bim::floor_falls_heights as h;
use serde_json::{Map, Value as J, json};

const DOC: &str = include_str!("data/fp20b3_falls_oracle.json");

fn pts(v: Option<&J>) -> Option<Vec<[f64; 2]>> {
    v?.as_array()?.iter().map(|p| Some([p.get(0)?.as_f64()?, p.get(1)?.as_f64()?])).collect()
}
fn rings(v: Option<&J>) -> Vec<Vec<[f64; 2]>> {
    v.and_then(J::as_array).map(|a| a.iter().filter_map(|r| pts(Some(r))).collect()).unwrap_or_default()
}
fn pt(v: Option<&J>) -> [f64; 2] {
    [v.and_then(|p| p.get(0)).and_then(J::as_f64).unwrap_or(f64::NAN), v.and_then(|p| p.get(1)).and_then(J::as_f64).unwrap_or(f64::NAN)]
}
fn clean_json(c: &h::HeightsClean) -> J {
    let mut m = Map::new();
    m.insert("mode".into(), json!("heights"));
    for (k, v) in [("fall", c.fall), ("least", c.least), ("limit", c.limit), ("grid", c.grid), ("edge", c.edge)] {
        m.insert(k.into(), json!(v));
    }
    m.insert("points".into(), J::Array(c.points.iter().map(|q| json!({"p": q.p, "h": q.h})).collect()));
    m.insert("corners".into(), J::Array(c.corners.iter().map(|x| x.map_or(J::Null, |v| json!(v))).collect()));
    m.insert("lines".into(), J::Array(c.lines.iter().map(|l| json!({"a": l.a, "b": l.b})).collect()));
    if let Some(s) = &c.slope {
        m.insert("slope".into(), json!({"edge": s.edge, "fall": s.fall}));
    }
    J::Object(m)
}
/// Rebuilds the clean record from the oracle's JSON (what checkHeights answered), through the Rust's own checker.
fn clean_of(v: &J, outline: &[[f64; 2]], holes: &[Vec<[f64; 2]>]) -> Option<h::HeightsClean> {
    h::check_heights(v, Some(outline), holes, None).ok()
}
fn summ_pts(a: &[Vec<f64>]) -> J {
    let sum: f64 = a.iter().flatten().sum();
    json!({"n": a.len(), "sum": sum, "first": a.first(), "last": a.last()})
}
fn summ3(a: &[[usize; 3]]) -> J {
    let v: Vec<Vec<f64>> = a.iter().map(|t| t.iter().map(|x| *x as f64).collect()).collect();
    summ_pts(&v)
}
fn run(name: &str, a: &[J]) -> Option<J> {
    let a0 = a.first();
    Some(match name {
        "checkHeights" => {
            let outline = pts(a.get(1));
            let holes = rings(a.get(2));
            let range =
                a.get(3).filter(|r| r.is_object()).map(|r| (r["lo"].as_f64().unwrap_or(f64::NAN), r["hi"].as_f64().unwrap_or(f64::NAN)));
            match h::check_heights(a0?, outline.as_deref(), &holes, range) {
                Ok(c) => json!({"clean": clean_json(&c)}),
                Err(e) => json!({"err": {"key": e.key, "what": e.what, "n": e.n}}),
            }
        }
        "edgeSlopeCorners" => {
            let o = pts(a0).unwrap_or_default();
            let opt = a.get(4);
            let least = opt.and_then(|x| x.get("least")).and_then(J::as_f64).unwrap_or(20.0);
            let limit = opt.and_then(|x| x.get("limit")).and_then(J::as_f64).unwrap_or(100.0);
            let e = a.get(1)?.as_f64()?;
            let ei = if e >= 0.0 && e < 1e9 { e as usize } else { usize::MAX };
            let high = a.get(2).and_then(J::as_f64).unwrap_or(f64::NAN);
            let fall = a.get(3).and_then(J::as_f64).unwrap_or(f64::NAN);
            match h::edge_slope_corners(&o, ei, high, fall, least, limit) {
                h::SlopeCorners::Corners(c) => json!({"corners": c}),
                h::SlopeCorners::Err { err, n } => json!({"err": err, "n": n}),
            }
        }
        "edgeSlopeArrow" => {
            let o = pts(a.first())?;
            let e = a.get(2)?.as_f64()?;
            let ei = if e >= 0.0 && e < 1e9 { e as usize } else { usize::MAX };
            match h::edge_slope_arrow(&o, &rings(a.get(1)), ei, a.get(3)?.as_f64()?) {
                Some(r) => json!({"at": r.at, "dir": r.dir, "fall": r.fall, "reach": r.reach, "drain": r.drain}),
                None => J::Null,
            }
        }
        "cleanSlope" => match h::clean_slope(a0, a.get(1)?.as_u64()? as usize) {
            Some(s) => json!({"edge": s.edge, "fall": s.fall}),
            None => J::Null,
        },
        "refIndex" => match a0?.as_str().and_then(h::ref_index) {
            Some((c, n)) => json!([c.to_string(), n]),
            None => J::Null,
        },
        "heightsBuild" | "heightsMesh" | "heightsAt" | "surfaceZ" => {
            let (oi, hi) = if name == "heightsBuild" || name == "heightsMesh" { (1, 2) } else { (2, 3) };
            let outline = pts(a.get(oi))?;
            let holes = rings(a.get(hi));
            let c = clean_of(a0?, &outline, &holes)?;
            match name {
                "heightsAt" => h::heights_at(&c, pt(a.get(1)), &outline, &holes).map_or(J::Null, |v| json!(v)),
                "surfaceZ" => h::surface_z(&h::heights_build(&outline, &holes, &c)?, pt(a.get(1))).map_or(J::Null, |v| json!(v)),
                "heightsBuild" => {
                    let b = h::heights_build(&outline, &holes, &c)?;
                    let p: Vec<Vec<f64>> = b.p.iter().map(|q| q.to_vec()).collect();
                    let ids: Map<String, J> = b.ids.iter().map(|(k, v)| (k.clone(), json!(v))).collect();
                    json!({"P": summ_pts(&p), "z": b.z, "ref": b.refs, "tris": summ3(&b.m.tris), "ox": b.ox, "oy": b.oy,
                           "ridges": b.ridges, "ids": ids, "nTris": b.m.tris.len(), "rim": b.m.rim().len()})
                }
                _ => {
                    let m = h::heights_mesh(&outline, &holes, &c)?;
                    let tp: Vec<Vec<f64>> = m.top_points.iter().map(|q| q.to_vec()).collect();
                    let cp: Vec<Vec<f64>> = m.closed_points.iter().map(|q| q.to_vec()).collect();
                    let s = &m.stats;
                    json!({"top": {"points": summ_pts(&tp), "tris": summ3(&m.top_tris)}, "closed": {"points": summ_pts(&cp), "tris": summ3(&m.closed_tris)},
                           "stats": {"atDrain": s.at_drain, "thinnest": s.thinnest, "thinnestAt": s.thinnest_at, "thinnestRef": s.thinnest_ref, "thickest": s.thickest,
                                     "thickestAt": s.thickest_at, "thickestRef": s.thickest_ref, "highestAt": s.highest_at, "volume": s.volume, "area": s.area},
                           "ridges": m.ridges, "arrows": m.arrows.iter().map(|x| json!({"at": x.at, "dir": x.dir, "fall": x.fall, "reach": x.reach, "drain": x.drain})).collect::<Vec<_>>()})
                }
            }
        }
        _ => return None,
    })
}
#[test]
fn fp20b3_floor_falls_heights() {
    let bad = fp19f_common::check(DOC, &run);
    assert!(bad.is_empty(), "{} differ:\n{}", bad.len(), bad.iter().take(20).cloned().collect::<Vec<_>>().join("\n"));
}
