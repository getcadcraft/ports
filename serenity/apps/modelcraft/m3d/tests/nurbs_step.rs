//! JS-oracle test for `cc_m3d::nurbs_step` (nurbs/step.js of the 0.17.0 tree, run under Node): `shell_of` on the 23 solids
//! of the `nurbs_brep` oracle (plus a coarse tolerance and an open box) and `derive_topology` of a box. Expected values are
//! the Node output (`data/nurbs_step_oracle.json`), made with
//!   node oracle_step.mjs tests/data/nurbs_brep_oracle.json > tests/data/nurbs_step_oracle.json
//! Floats to 1e-9 (relative to the value, at least 1).

mod nurbs_g3_util;

use cc_m3d::nurbs_brep::Item;
use cc_m3d::nurbs_step as st;
use cc_m3d::nurbs_trim::Trim;
use nurbs_g3_util::*;
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/nurbs_step_oracle.json");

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
fn sum_p(a: &[[f64; 3]]) -> f64 {
    a.iter().map(|p| p[0] + 2.0 * p[1] + 3.0 * p[2]).sum()
}

fn summary(r: &Result<st::ShellOut, String>) -> Value {
    match r {
        Err(why) => json!({ "ok": { "fail": why } }),
        Ok(o) => {
            let sh = &o.shell;
            json!({ "ok": {
                "stats": { "faces": o.stats.faces, "edges": o.stats.edges, "vertices": o.stats.vertices, "loops": o.stats.loops, "euler": o.stats.euler },
                "verts": sh.verts,
                "edges": sh.edges.iter().map(|e| json!({ "v0": e.v0, "v1": e.v1, "n": e.pts.len(), "first": e.pts[0], "last": e.pts[e.pts.len() - 1], "sum": sum_p(&e.pts) })).collect::<Vec<_>>(),
                "faces": sh.faces.iter().map(|f| json!({ "sense": f.sense, "loops": f.loops.iter().map(|l| l.iter().map(|o| json!([o.e, o.fwd])).collect::<Vec<_>>()).collect::<Vec<_>>() })).collect::<Vec<_>>(),
            } })
        }
    }
}

#[test]
fn shell_of_matches_js() {
    let want = parse(ORACLE);
    let mut n = 0;
    for c in list(&want["cases"]) {
        let its = items(&c["items"]);
        let tol = c["tol"].as_f64().unwrap_or(0.05);
        let got = summary(&st::shell_of(&its, tol));
        same(&format!("shell_of {}", c["name"]), &got, &c["r"]);
        n += 1;
    }
    assert!(n >= 25, "cases: {n}");
}

#[test]
fn derive_topology_matches_js() {
    use cc_m3d::nurbs_solid as sol;
    let want = parse(ORACLE);
    let cases = list(&want["derive"]);
    assert!(!cases.is_empty());
    for c in cases {
        let (d, id, _, _) = sol::box_(&cc_m3d::nurbs_doc::new_doc(), [1.0, 2.0, 3.0], [10.0, 20.0, 30.0], "").unwrap_or_else(|e| panic!("{}", e.code));
        let bare: Vec<_> = sol::solids(&d).iter().map(|x| cc_m3d::nurbs_doc::SolidRec { brep: None, brep_json: None, ..x.clone() }).collect();
        let d2 = sol::with_solids(&d, bare);
        let (d3, rep) = sol::derive_topology(&d2, &id, 0.05).unwrap_or_else(|e| panic!("{}", e.code));
        let w = &c["report"];
        assert_eq!(rep.ok, w["ok"].as_bool().unwrap_or(false));
        assert_eq!(rep.edges.map(|x| x as u64), w["edges"].as_u64());
        assert_eq!(rep.exact.map(|x| x as u64), w["exact"].as_u64());
        assert_eq!(rep.fitted.map(|x| x as u64), w["fitted"].as_u64());
        let sd = sol::solid(&d3, &id).and_then(|x| x.brep.as_ref());
        assert_eq!(sd.is_some(), c["hasBrep"].as_bool().unwrap_or(false));
        assert_eq!(sd.map(|b| b.edges.len() as u64), c["edges"].as_u64());
    }
}
