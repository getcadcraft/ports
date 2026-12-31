//! mep/pipes-3d.js (BimCraft 0.17.0) against the JavaScript (oracle file data/fp22_b4_pipes_oracle.json):
//!   node tests/oracle_js/fp22_b4_pipes.mjs tests/data <bimcraft-0.17.0 release folder>
mod fp22_b2_common;
use cc_bim::jsv::jnum;
use cc_bim::mep_pipes_3d as mp;
use mp::{Ray, V3};
use serde_json::{Value as J, json};

const DOC: &str = include_str!("data/fp22_b4_pipes_oracle.json");

fn v3(v: &J) -> V3 {
    let g = |i: usize| v.get(i).and_then(J::as_f64).unwrap_or(f64::NAN);
    [g(0), g(1), g(2)]
}
fn run_of(doc: &J, name: &str) -> Vec<V3> {
    doc["runs"][name].as_array().map(|a| a.iter().map(v3).collect()).unwrap_or_default()
}
fn ray_of(doc: &J, i: &J) -> Option<Ray> {
    let r = doc["rays"].get(i.as_u64()? as usize)?;
    Some(Ray { o: v3(&r["o"]), d: v3(&r["d"]) })
}
fn pts_json(p: &[V3]) -> J {
    J::Array(p.iter().map(|q| json!([jnum(q[0]), jnum(q[1]), jnum(q[2])])).collect())
}
fn opt(v: Option<f64>) -> J {
    v.map_or(J::Null, jnum)
}
fn proj(p: V3) -> Option<[f64; 2]> {
    if p[2] < -100.0 { None } else { Some([p[0] * 0.1 + p[2] * 0.03 + 5.0, 400.0 - p[1] * 0.1 - p[2] * 0.02]) }
}

fn run(f: &str, a: &[J], doc: &J) -> Option<Result<J, String>> {
    let a0 = a.first().cloned().unwrap_or(J::Null);
    let a1 = a.get(1).cloned().unwrap_or(J::Null);
    let a2 = a.get(2).cloned().unwrap_or(J::Null);
    let a3 = a.get(3).cloned().unwrap_or(J::Null);
    let num = |v: &J| v.as_f64().unwrap_or(f64::NAN);
    Some(Ok(match f {
        "rayZ" => match mp::ray_z(&ray_of(doc, &a0)?, num(&a1)) {
            Some(p) => json!([jnum(p[0]), jnum(p[1])]),
            None => J::Null,
        },
        "rayLineParam" => {
            let l = &doc["lines"][a1.as_u64()? as usize];
            opt(mp::ray_line_param(&ray_of(doc, &a0)?, v3(&l[0]), v3(&l[1])))
        }
        "rayHeight" => opt(mp::ray_height(&ray_of(doc, &a0)?, num(&a1), num(&a2))),
        "landPoints" => pts_json(&mp::land_points(&run_of(doc, a0.as_str()?), v3(&a1))),
        "riserPoints" => pts_json(&mp::riser_points(&run_of(doc, a0.as_str()?), num(&a1))),
        "preview" => {
            let target = match (a1.as_str()?, &a2) {
                (_, J::Null) => None,
                ("corner", t) => Some(mp::Target::Corner([num(&t[0]), num(&t[1])])),
                ("riser", t) => Some(mp::Target::Riser(num(t))),
                ("land", t) => Some(mp::Target::Land(v3(t))),
                _ => None,
            };
            // JavaScript: a target of 0 is falsy, so no legs
            let target = if a2 == 0 { None } else { target };
            J::Array(
                mp::preview(&run_of(doc, a0.as_str()?), target)
                    .iter()
                    .map(|l| json!([pts_json(&l[..1])[0], pts_json(&l[1..])[0]]))
                    .collect(),
            )
        }
        "moveVertex" => pts_json(&mp::move_vertex(&run_of(doc, a0.as_str()?), a1.as_u64()? as usize, v3(&a2))),
        "legKind" => json!(mp::leg_kind(&run_of(doc, a0.as_str()?), a1.as_u64()? as usize)),
        "slideDir" if a1.as_u64()? as usize + 1 >= run_of(doc, a0.as_str()?).len() => {
            return Some(Err("the JavaScript reads a missing point".into()));
        }
        "slideDir" => match mp::slide_dir(&run_of(doc, a0.as_str()?), a1.as_u64()? as usize) {
            Some(d) => json!([jnum(d[0]), jnum(d[1]), jnum(d[2])]),
            None => J::Null,
        },
        "slideLeg" => pts_json(&mp::slide_leg(&run_of(doc, a0.as_str()?), a1.as_u64()? as usize, v3(&a2), num(&a3))),
        "releaseEnds" => {
            let flat = run_of(doc, "flat");
            let pts: Vec<V3> = match a1.as_str()? {
                "same" => flat.clone(),
                "moved" => flat.iter().enumerate().map(|(i, p)| if i == 0 { [5.0, 0.0, 0.0] } else { *p }).collect(),
                "movedEnd" => flat.iter().enumerate().map(|(i, p)| if i == flat.len() - 1 { [1000.0, 1010.0, 0.0] } else { *p }).collect(),
                _ => flat.iter().enumerate().map(|(i, p)| if i == flat.len() - 1 { [1000.0, 1000.5, 0.0] } else { *p }).collect(),
            };
            let e = &doc["ends"][a0.as_str()?];
            let ends: Option<[Option<J>; 2]> =
                e.as_array().map(|x| [x.first().filter(|v| !v.is_null()).cloned(), x.get(1).filter(|v| !v.is_null()).cloned()]);
            let (out, rel) = mp::release_ends(ends.as_ref(), &pts, &flat, a2.as_f64().unwrap_or(1.0));
            json!({ "ends": [out[0].clone(), out[1].clone()], "released": rel })
        }
        "pickNearest" => {
            if a0 == "empty" {
                return Some(Ok(J::Null));
            }
            let cands: Vec<V3> = doc["cands"].as_array()?.iter().map(|c| v3(&c["p"])).collect();
            match mp::pick_nearest(&cands, &proj, [num(&a0[0]), num(&a0[1])], num(&a1)) {
                Some((i, d)) => json!({ "id": doc["cands"][i]["id"], "d": jnum(d) }),
                None => J::Null,
            }
        }
        "nearestOnPolyline" => {
            let mut pl = run_of(doc, a0.as_str()?);
            if a0 == "hidden" {
                pl = vec![[0.0, 0.0, 0.0], [100.0, 0.0, -500.0], [200.0, 0.0, 0.0]];
            }
            match mp::nearest_on_polyline(&pl, &proj, [num(&a1[0]), num(&a1[1])], num(&a2)) {
                Some(r) => json!({ "d": jnum(r.d), "i": r.i, "a": jnum(r.a), "p": [jnum(r.p[0]), jnum(r.p[1]), jnum(r.p[2])] }),
                None => J::Null,
            }
        }
        _ => return None,
    }))
}

#[test]
fn mep_pipes_3d_matches_the_javascript() {
    let bad = fp22_b2_common::check_doc(DOC, 1200, &run);
    assert!(bad.is_empty(), "{} differ, first: {:#?}", bad.len(), bad.iter().take(6).collect::<Vec<_>>());
}
