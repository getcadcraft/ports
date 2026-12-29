//! plate-read.js (0.17.0) against the JS: `node tests/plate_read_oracle.mjs <partcraft-0.17.0>/app > tests/data/plate_read_oracle.json`
//! (run from the folder that holds `plate_read_oracle.mjs` and `plate_read_mesh.mjs`; the meshes it builds are in the JSON).
//! Every case is replayed: `readPlate` on the saved mesh (plates, rotated, noisy, with exact faces, and refusals), `fitCircle`,
//! `segmentLoop` and `groupHoles`.

mod common;

use cc_part::i18n::F;
use cc_part::plate_read as pr;
use cc_part::plate_read_build as pb;
use cc_part::{jv, part};
use common::{close, plain};
use serde_json::{Value, json};

const DATA: &str = include_str!("data/plate_read_oracle.json");

fn f64s(v: &Value) -> Vec<f64> {
    v.as_array().map(|a| a.iter().filter_map(Value::as_f64).collect()).unwrap_or_default()
}
fn p2s(v: &Value) -> Vec<[f64; 2]> {
    v.as_array()
        .map(|a| {
            a.iter()
                .map(|p| {
                    let x = f64s(p);
                    [x.first().copied().unwrap_or(0.0), x.get(1).copied().unwrap_or(0.0)]
                })
                .collect()
        })
        .unwrap_or_default()
}
fn v3(v: &Value) -> [f64; 3] {
    let x = f64s(v);
    [x.first().copied().unwrap_or(0.0), x.get(1).copied().unwrap_or(0.0), x.get(2).copied().unwrap_or(0.0)]
}

fn surfs(v: &Value) -> Option<Vec<pr::Surf>> {
    let a = v.as_array()?;
    Some(
        a.iter()
            .map(|q| {
                let kind = match q["type"].as_str() {
                    Some("plane") => pr::SurfKind::Plane,
                    Some("cylinder") => pr::SurfKind::Cylinder,
                    _ => pr::SurfKind::Other,
                };
                pr::Surf { kind, n: v3(&q["n"]), o: v3(&q["o"]), d: v3(&q["d"]), r: q["r"].as_f64().unwrap_or(0.0) }
            })
            .collect(),
    )
}

#[test]
fn plate_read_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let mut bad = Vec::new();
    let cases = root["cases"].as_array().expect("cases");
    assert!(cases.len() > 60);
    for (n, c) in cases.iter().enumerate() {
        let op = c["op"].as_str().unwrap_or("");
        let tag = format!("#{n} {op} {}", c["name"].as_str().unwrap_or(""));
        let got: Value = match op {
            "read" => {
                let pos = f64s(&c["positions"]);
                let idx: Vec<u32> = f64s(&c["indices"]).iter().map(|x| *x as u32).collect();
                let ss = surfs(&c["surfs"]);
                match pr::read_plate(&pos, &idx, ss.as_deref()) {
                    Ok(r) => r.to_json(),
                    Err(e) => e.to_json(),
                }
            }
            "fitCircle" => match pr::fit_circle(&p2s(&c["pts"])) {
                Some(f) => f.to_json(false, true),
                None => Value::Null,
            },
            "segmentLoop" => match pr::segment_loop(&p2s(&c["loop"]), c["tol"].as_f64().unwrap_or(0.0)) {
                Ok(ps) => Value::Array(
                    ps.iter()
                        .map(|p| json!({ "type": if p.arc { "arc" } else { "line" }, "i": p.i, "j": p.j, "f": p.f.to_json(p.arc, false), "from": p.from, "to": p.to, "n": p.pts.len() }))
                        .collect(),
                ),
                Err(e) => json!({ "why": e.why }),
            },
            "groupHoles" => {
                let mut holes: Vec<pr::Hole> = c["holes"].as_array().map(Vec::as_slice).unwrap_or(&[]).iter().map(hole_of).collect();
                let groups = pr::group_holes(&mut holes, 0.06, 0.051);
                json!({
                    "holes": holes.iter().map(pr::Hole::to_json).map(|mut h| { if let Some(m) = h.as_object_mut() { m.remove("dRaw"); } h }).collect::<Vec<_>>(),
                    "groups": groups.iter().map(|g| g.group.to_json(&g.holes)).collect::<Vec<_>>(),
                })
            }
            "build" | "facts" | "text" => {
                let base = c["name"].as_str().unwrap_or("");
                let base = if op == "build" { base } else { base.rsplit_once('_').map_or(base, |x| x.0) };
                let src = cases.iter().find(|q| q["op"] == "read" && q["name"] == base).expect("the read case");
                let pos = f64s(&src["positions"]);
                let idx: Vec<u32> = f64s(&src["indices"]).iter().map(|x| *x as u32).collect();
                let ss = surfs(&src["surfs"]);
                let read = pr::read_plate(&pos, &idx, ss.as_deref()).map_err(|e| (e.why, e.vars));
                let check = if c["hasCheck"].as_bool().unwrap_or(false) && op != "build" {
                    let k = &c["check"];
                    Some(pb::Check { max: k["max"].as_f64().unwrap_or(0.0), mean: k["mean"].as_f64().unwrap_or(0.0), volume_diff: k["volumeDiff"].as_f64(), points: 0, ok: true })
                } else {
                    None
                };
                let dof = c["dof"].as_u64().map(|d| d as usize);
                match op {
                    "build" => {
                        let r = read.expect("a plate");
                        let mut p = part::new_part("Plate");
                        jv::set(&mut p, "resolution", 256.into());
                        let m = pb::build_plate(&mut p, &r).expect("built");
                        json!({ "features": p["features"], "dof": m.dof, "conflicts": m.conflicts, "seq": p["seq"] })
                    }
                    "facts" => pb::plate_facts(&read, dof, check.as_ref()),
                    _ => {
                        let t = |k: &str, vs: &[(&str, F)]| format!("{k}|{}", vs.iter().map(|(a, b)| format!("{a}={}", b.text())).collect::<Vec<_>>().join(";"));
                        let num = |v: f64, d: usize| cc_part::js::fmt_fixed(v, d);
                        json!(pb::plate_text(&read, dof, check.as_ref(), &t, &num))
                    }
                }
            }
            other => panic!("unknown op {other}"),
        };
        close(&c["out"], &plain(&got), &tag, &mut bad);
    }
    assert!(bad.is_empty(), "{} differences, first: {:?}", bad.len(), &bad[..bad.len().min(12)]);
}

fn hole_of(h: &Value) -> pr::Hole {
    let kind = match h["kind"].as_str() {
        Some("cbore") => "cbore",
        Some("csink") => "csink",
        _ => "simple",
    };
    pr::Hole {
        kind,
        x: h["x"].as_f64().unwrap_or(0.0),
        y: h["y"].as_f64().unwrap_or(0.0),
        d: h["d"].as_f64().unwrap_or(0.0),
        spread: h["spread"].as_f64().unwrap_or(0.0),
        depth: h["depth"].as_f64().unwrap_or(0.0),
        through: h["through"].as_bool().unwrap_or(false),
        side: h["side"].as_i64().unwrap_or(1) as i32,
        cbore_d: h["cboreD"].as_f64(),
        cbore_depth: h["cboreDepth"].as_f64(),
        csink_d: h["csinkD"].as_f64(),
        csink_angle: h["csinkAngle"].as_f64(),
        one_face: false,
        d_raw: None,
    }
}
