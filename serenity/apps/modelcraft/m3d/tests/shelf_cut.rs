//! shapes-shelf-cut.js (0.17.0) against node: `isCutter` for every shelf shape id, `markCutter` and `cutSplit` on a scene of a
//! stud-holes piece, a brick-underside piece, a plain box and a studded brick.
//! Oracle: `MC_APP=<modelcraft-0.17.0>/app node tests/oracle_js/o_shelf_cut.mjs tests/data/shelf_cut_oracle.json`
use cc_m3d::Model;
use cc_m3d::beginner::{build_shape, is_hole};
use cc_m3d::model::place;
use cc_m3d::shelf_cut::{cut_split, is_cutter, mark_cutter};
use cc_m3d::vec::translation;
use serde_json::Value;

const ORACLE: &str = include_str!("data/shelf_cut_oracle.json");

#[test]
fn shelf_cutters_as_node_flags_them() {
    let o: Value = serde_json::from_str(ORACLE).expect("oracle");
    let ids = o["ids"].as_array().expect("ids");
    assert!(ids.len() > 70);
    for e in ids {
        let (id, want) = (e[0].as_str().unwrap_or(""), e[1].as_bool().unwrap_or(false));
        assert_eq!(is_cutter(id), want, "{id}");
    }
    assert!(!is_cutter("nothing"));

    let mut m = Model::new();
    let mut at = Vec::new();
    let shapes = [("c", Some("studHoles")), ("u", Some("studUnder")), ("s", Some("box")), ("b", Some("studBrick"))];
    m.change("s", |m| {
        for (k, (name, _)) in shapes.iter().enumerate() {
            let d = build_shape(m, "box", name)?;
            at.push(place(m.defs.get_mut("root").ok_or(cc_m3d::Error::Type)?, &d, &translation([k as f64, 0.0, 0.0])));
        }
        Ok(())
    })
    .expect("scene");
    let shape_of = |m: &Model, iid: f64| -> Option<String> {
        let i = m.defs.get("root")?.insts.get(iid)?;
        let k = at.iter().position(|&a| a == iid)?;
        let _ = i;
        shapes.get(k)?.1.map(String::from)
    };
    let holes = |m: &Model| -> Vec<bool> { at.iter().map(|&i| is_hole(m, "root", i)).collect() };
    let want = |k: &str| -> Vec<bool> { o[k].as_array().expect(k).iter().map(|v| v.as_bool().unwrap_or(false)).collect() };
    assert_eq!(holes(&m), want("before"));
    m.change("s", |m| {
        mark_cutter(m, "root", at[2], "box")?;
        mark_cutter(m, "root", at[3], "studBrick")
    })
    .expect("plain");
    assert_eq!(holes(&m), want("afterPlain"));
    m.change("s", |m| {
        mark_cutter(m, "root", at[0], "studHoles")?;
        mark_cutter(m, "root", at[1], "studUnder")
    })
    .expect("cutters");
    assert_eq!(holes(&m), want("afterCutters"));
    // the def's shape id by the placement (the kernel keeps no `def.shape`)
    let by_def: std::collections::HashMap<String, String> = at
        .iter()
        .filter_map(|&a| {
            let d = m.defs.get("root")?.insts.get(a)?.def.clone();
            Some((d, shape_of(&m, a)?))
        })
        .collect();
    for e in o["split"].as_array().expect("split") {
        let sel: Vec<f64> = e[0].as_array().expect("sel").iter().map(|k| at[k.as_u64().unwrap_or(0) as usize]).collect();
        let got = cut_split(&m, "root", &sel, |d| by_def.get(&d.id).cloned());
        match (&e[1], got) {
            (Value::Null, None) => {}
            (w, Some((s, h))) => {
                assert_eq!(w["solids"].as_u64(), Some(s.len() as u64), "{e}");
                assert_eq!(w["holes"].as_u64(), Some(h.len() as u64), "{e}");
            }
            (w, None) => panic!("{e}: node gives {w}, none here"),
        }
    }
}
