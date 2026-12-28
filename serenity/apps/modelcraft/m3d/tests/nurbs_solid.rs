//! JS-oracle tests for `cc_m3d::nurbs_solid` (nurbs/solid.js of the 0.17.0 tree, run under Node): `sew` on the 22 solids of
//! the `nurbs_brep` oracle (joined by the exact topology, by nearness, and at a coarser tolerance), on nested shells (a void
//! faces into itself), on boxes that touch, with a gap of 0.01 and with an explicit weld/gap, on a box with a face missing,
//! on faces whose shared edge is held open (`openAt`), and on no faces; `sewReport`, `volumeInBounds`, `cleanOpen`. Expected
//! values are the Node output (`data/nurbs_solid_oracle.json`), made with
//!   node oracle_solid.mjs tests/data/nurbs_brep_oracle.json > tests/data/nurbs_solid_oracle.json
//! (the script imports `app/nurbs/solid.js`, `brep.js`, `doc.js` of the 0.17.0 tree; the solids are those of the brep oracle,
//! the extra boxes are made by `solid.js` `box`). Floats are compared to 1e-9 (relative to the value, at least 1).

use cc_m3d::nurbs_brep::{Item, clean_brep};
use cc_m3d::nurbs_solid::*;
use cc_m3d::nurbs_surface::Surface;
use cc_m3d::nurbs_trim::Trim;
use serde_json::Value;

const ORACLE: &str = include_str!("data/nurbs_solid_oracle.json");
const BREP: &str = include_str!("data/nurbs_brep_oracle.json");
const TOL: f64 = 1e-9;

fn parse(s: &str) -> Value {
    serde_json::from_str(s).unwrap_or(Value::Null)
}
fn num(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
fn p3(v: &Value) -> [f64; 3] {
    [num(&v[0]), num(&v[1]), num(&v[2])]
}
fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn surf(v: &Value) -> Surface {
    Surface {
        deg_u: v["degU"].as_u64().unwrap_or(0) as usize,
        deg_v: v["degV"].as_u64().unwrap_or(0) as usize,
        knots_u: list(&v["knotsU"]).iter().map(num).collect(),
        knots_v: list(&v["knotsV"]).iter().map(num).collect(),
        cvs: list(&v["cvs"]).iter().map(|r| list(r).iter().map(p3).collect()).collect(),
        w: v["w"].as_array().map(|a| a.iter().map(|r| list(r).iter().map(num).collect()).collect()),
    }
}
fn lp(v: &Value) -> Vec<[f64; 2]> {
    list(v).iter().map(|p| [num(&p[0]), num(&p[1])]).collect()
}
fn items(v: &Value) -> Vec<Item> {
    list(v)
        .iter()
        .map(|i| Item {
            surface: surf(&i["surface"]),
            trim: if i["trim"].is_null() {
                None
            } else {
                Some(Trim {
                    outer: if i["trim"]["outer"].is_null() { None } else { Some(lp(&i["trim"]["outer"])) },
                    holes: list(&i["trim"]["holes"]).iter().map(lp).collect(),
                })
            },
        })
        .collect()
}

fn faces_of(its: &[Item], prefix: &str) -> Vec<SewFace> {
    its.iter().enumerate().map(|(k, i)| SewFace { item: i.clone(), id: format!("{prefix}{k}"), open_at: None }).collect()
}

fn near(got: f64, want: &Value) -> bool {
    match want {
        Value::Null => !got.is_finite(),
        w => {
            let w = num(w);
            (got - w).abs() <= TOL * w.abs().max(1.0)
        }
    }
}

fn weighted_u32(a: &[u32], m: usize) -> f64 {
    a.iter().enumerate().map(|(i, x)| f64::from(*x) * (1 + i % m) as f64).sum()
}

fn compare(case: &str, got: &Result<Sew, cc_m3d::nurbs_trim::Fail>, want: &Value, fails: &mut Vec<String>) {
    let mut bad = |m: String| fails.push(format!("{case}: {m}"));
    if let Some(e) = want["err"].as_str() {
        match got {
            Err(f) if f.code == e => {}
            _ => bad(format!("want error {e}")),
        }
        return;
    }
    let Ok(sw) = got else {
        bad("got an error".into());
        return;
    };
    let w = &want["ok"];
    let flags = [("closed", sw.closed), ("orientable", sw.orientable)];
    for (k, g) in flags {
        if w[k].as_bool() != Some(g) {
            bad(format!("{k}: got {g}, want {}", w[k]));
        }
    }
    let ints =
        [("openEdges", sw.open_edges), ("nonManifold", sw.non_manifold), ("triangles", sw.triangles), ("nv", sw.positions.len() / 3)];
    for (k, g) in ints {
        if w[k].as_u64() != Some(g as u64) {
            bad(format!("{k}: got {g}, want {}", w[k]));
        }
    }
    if w["joined"].as_str() != Some(sw.joined) {
        bad(format!("joined: got {}, want {}", sw.joined, w["joined"]));
    }
    let fl = [
        ("maxGap", sw.max_gap),
        ("volume", sw.volume),
        ("area", sw.area),
        ("tol", sw.tol),
        ("weld", sw.weld),
        ("gap", sw.gap),
        ("pos", sw.positions.iter().sum::<f64>()),
        ("tris", weighted_u32(&sw.tris, 7)),
        ("triFace", weighted_u32(&sw.tri_face, 5)),
        ("uv", sw.corner_uv.iter().sum::<f64>()),
    ];
    for (k, g) in fl {
        if !near(g, &w[k]) {
            bad(format!("{k}: got {g:e}, want {}", w[k]));
        }
    }
    let flipped: Vec<bool> = list(&w["flipped"]).iter().map(|x| x.as_bool().unwrap_or(false)).collect();
    if flipped != sw.flipped {
        bad(format!("flipped: got {:?}, want {flipped:?}", sw.flipped));
    }
    let r = sew_report(sw);
    let wr = &w["report"];
    if wr["joined"].as_str() != Some(r.joined)
        || wr["closed"].as_bool() != Some(r.closed)
        || wr["openEdges"].as_u64() != Some(r.open_edges as u64)
        || !near(r.volume, &wr["volume"])
        || !near(r.area, &wr["area"])
    {
        bad("sew_report".into());
    }
}

fn done(fails: Vec<String>) {
    assert!(fails.is_empty(), "{} failures:\n{}", fails.len(), fails.join("\n"));
}

#[test]
fn sew_of_the_brep_solids_matches_the_js() {
    let (oracle, brep) = (parse(ORACLE), parse(BREP));
    let sols: Vec<Value> = list(&brep["solids"]).into_iter().filter(|s| s.get("skipped").is_none()).collect();
    let cases = list(&oracle["cases"]);
    assert_eq!(sols.len(), cases.len());
    let mut fails = Vec::new();
    for (s, c) in sols.iter().zip(&cases) {
        let name = c["name"].as_str().unwrap_or("");
        assert_eq!(s["name"].as_str(), Some(name));
        let its = items(&s["items"]);
        let Some(b) = clean_brep(&s["brep"], &its) else {
            fails.push(format!("{name}: clean_brep refused"));
            continue;
        };
        let faces = faces_of(&its, "f");
        compare(&format!("{name} topology"), &sew(&faces, &SewOpts { brep: Some(&b), ..SewOpts::default() }), &c["topo"], &mut fails);
        compare(&format!("{name} nearness"), &sew(&faces, &SewOpts::default()), &c["near"], &mut fails);
        compare(&format!("{name} coarse"), &sew(&faces, &SewOpts { tol: 0.2, ..SewOpts::default() }), &c["fine"], &mut fails);
    }
    done(fails);
}

#[test]
fn sew_of_shells_gaps_and_open_edges_matches_the_js() {
    let oracle = parse(ORACLE);
    let extras = list(&oracle["extras"]);
    let boxes = |n: &str| items(&extras.iter().find(|e| e["name"].as_str() == Some(n)).map_or(Value::Null, |e| e["items"].clone()));
    let mut fails = Vec::new();
    for c in list(&oracle["ex"]) {
        let name = c["name"].as_str().unwrap_or("");
        let mut faces: Vec<SewFace> = Vec::new();
        for p in list(&c["parts"]) {
            let (n, pre) = (p[0].as_str().unwrap_or(""), p[1].as_str().unwrap_or(""));
            faces.extend(faces_of(&boxes(n), pre));
        }
        if c["drop"].as_u64().is_some() {
            faces.truncate(5);
        }
        let mut o = SewOpts::default();
        if !c["opts"].is_null() {
            o.weld = c["opts"]["weld"].as_f64();
            o.gap = c["opts"]["gap"].as_f64();
        }
        if !c["held"].is_null() {
            let pts: Vec<[f64; 3]> = list(&c["held"]["pts"]).iter().map(p3).collect();
            for k in [2usize, 3, 4, 5] {
                faces[0].open_at.get_or_insert_with(Vec::new).push((format!("a{k}"), pts.clone()));
            }
            faces[2].open_at = Some(vec![("a0".to_string(), pts.clone())]);
            faces[4].open_at = Some(vec![("a0".to_string(), pts)]);
        }
        compare(name, &sew(&faces, &o), &c["res"], &mut fails);
    }
    done(fails);
}

#[test]
fn small_helpers_match_the_js() {
    let oracle = parse(ORACLE);
    for c in list(&oracle["vib"]) {
        let v = if c["v"].is_null() { f64::NAN } else { num(&c["v"]) };
        let got = volume_in_bounds(c["op"].as_str().unwrap_or(""), num(&c["va"]), num(&c["vb"]), v, num(&c["slack"]));
        assert_eq!(Some(got), c["r"].as_bool(), "volumeInBounds {c}");
    }
    let faces: Vec<String> = list(&oracle["faces"]).iter().map(|x| x.as_str().unwrap_or("").to_string()).collect();
    for c in list(&oracle["opens"]) {
        let got = clean_open(&c["x"], &faces);
        let want: Vec<(String, String, Option<i64>)> = list(&c["r"])
            .iter()
            .map(|r| (r[0].as_str().unwrap_or("").to_string(), r[1].as_str().unwrap_or("").to_string(), r.get(2).and_then(|k| k.as_i64())))
            .collect();
        assert_eq!(got, want, "cleanOpen {}", c["x"]);
    }
    assert_eq!(clean_id(&Value::String("ok_1.x-y".into())), Some("ok_1.x-y".to_string()));
    assert_eq!(clean_id(&Value::String("a/b".into())), None);
    assert_eq!(clean_id(&Value::String(String::new())), None);
    assert_eq!(clean_id(&Value::from(5)), None);
    assert_eq!(clean_name(&Value::String("a\u{1}b\u{200e}c\u{85}d".into())), "abcd");
    assert_eq!(clean_name(&Value::from(3)), "");
    assert_eq!(clean_name(&Value::String("x".repeat(250))).len(), 200);
}
