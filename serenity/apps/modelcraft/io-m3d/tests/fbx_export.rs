//! io/fbx-export.js (exportFbx) and game-set-names.js (setMembers, hasGameSet, leaveOutMember) against the JavaScript's
//! own results, byte for byte.
//!
//! The oracle: `tests/data/fbx_export_oracle.json`, written by `node gen-fbxe.mjs > fbx_export_oracle.json`: a script that
//! builds models with the 0.16 `model.js` (`i18n.js` initialised with `lang/en.json`), saves each as the native file
//! (`toJSON` plus the images) and exports it with `io/fbx-export.js` (a fixed date): push/pull faces with soft edges,
//! hidden faces, colour / image / library paints, a mirrored group, a component placed twice and once hidden, a placement on
//! a hidden tag, a sheared leaf and a sheared parent, units mm / ft-in (and `unitOf` of 15 keys), Y and Z up, an empty model; mesh
//! definitions with `uv`, `uv.1` and `color` layers, per-face paints, a placement colour and baked maps (normal, occlusion,
//! the second UV set) whose pictures go into the file; and a game set (X_LOD0, X_LOD1, UCX_X_01, UBX_X_123) on a hidden tag
//! exported as the model shows it, with `gameSet` true and with false. Then `setMembers` over 19 names (line breaks, three
//! and four digits, two LOD digits, a name that is its own base) and `leaveOutMember` over 18 combinations.

use std::collections::HashMap;

use cc_io_m3d::fbx_export::{export_fbx, has_game_set, leave_out_member, set_members};
use cc_io_m3d::fbx_write::{FbxDate, unit_of};
use cc_io_m3d::native::load_native;
use cc_m3d::def::Inst;
use serde_json::{Map, Value, json};

mod common;
use common::{same, unhex};

const ORACLE: &str = include_str!("data/fbx_export_oracle.json");

fn oracle() -> Value {
    serde_json::from_str(ORACLE).expect("oracle")
}

#[test]
fn export_fbx_bytes() {
    let o = oracle();
    let variants = o["variants"].as_array().expect("variants");
    assert!(variants.len() == 8);
    for v in variants {
        let name = v["name"].as_str().expect("name");
        let model = load_native(&v["model"]).expect("model");
        let mut maps: HashMap<String, Map<String, Value>> = HashMap::new();
        for (id, m) in v["maps"].as_object().expect("maps") {
            maps.insert(id.clone(), m.as_object().expect("m").clone());
        }
        let opts = &v["opts"];
        let up = opts["up"].as_str();
        let gs = opts["gameSet"].as_bool();
        let got = export_fbx(&model, opts["name"].as_str().expect("n"), Some(FbxDate::from_unix_ms(1_798_290_245_006)), gs, up, &maps);
        match (&v["res"]["ok"], &v["res"]["err"]) {
            (ok, _) if ok.is_object() => {
                let r = got.unwrap_or_else(|e| panic!("{name}: {e}"));
                let want = unhex(ok["hex"].as_str().expect("hex"));
                assert_eq!(r.bytes.len(), want.len(), "{name}: length");
                if let Some(i) = r.bytes.iter().zip(&want).position(|(a, b)| a != b) {
                    panic!("{name}: first difference at byte {i}");
                }
                if let Err(e) = same(&ok["report"], &Value::Object(r.report.clone()), &format!("{name} report")) {
                    panic!("{e}");
                }
                let pics: Vec<Value> = r
                    .pictures
                    .iter()
                    .map(|(n, b)| json!({"name": n, "hex": b.iter().map(|x| format!("{x:02x}")).collect::<String>()}))
                    .collect();
                assert_eq!(ok["pictures"], json!(pics), "{name}: pictures");
            }
            (_, err) => assert_eq!(err.as_str(), got.err().as_deref(), "{name}"),
        }
    }
}

#[test]
fn game_set_names() {
    let o = oracle();
    for (k, c) in o["setCases"].as_array().expect("sc").iter().enumerate() {
        // the game-set model is the 'game set on a hidden tag' variant's
        let v = if k == 0 { "game set on a hidden tag" } else { "empty model" };
        let var = o["variants"].as_array().expect("v").iter().find(|x| x["name"] == v).expect("variant");
        let model = load_native(&var["model"]).expect("model");
        let members: Vec<f64> = if let Some(r) = model.root() {
            let set = set_members(&model, r);
            r.insts.iter().filter(|(id, _)| set.contains(&cc_m3d::omap::kb(*id))).map(|(id, _)| id).collect()
        } else {
            Vec::new()
        };
        assert_eq!(c["members"], json!(members.iter().map(|x| *x as i64).collect::<Vec<_>>()), "set case {k}");
        assert_eq!(c["has"].as_bool(), Some(has_game_set(&model)), "has game set {k}");
    }
    // the names with line breaks, digits and bases
    let l = &o["lods"].as_array().expect("lods")[0];
    let names: Vec<String> = l["names"].as_array().expect("n").iter().map(|n| n.as_str().expect("s").to_string()).collect();
    let mut m = cc_m3d::Model::new();
    let comp = m.new_def("component", Some("A"));
    for n in &names {
        let iid = {
            let d = m.def_mut("root").expect("root");
            cc_m3d::model::place(d, &comp, &cc_m3d::vec::IDENT)
        };
        if let Some(i) = m.def_mut("root").and_then(|d| d.insts.get_mut(iid)) {
            i.name = Some(n.clone());
        }
    }
    let root = m.root().expect("root");
    let set = set_members(&m, root);
    let got: Vec<f64> = root.insts.iter().filter(|(id, _)| set.contains(&cc_m3d::omap::kb(*id))).map(|(id, _)| id).collect();
    assert_eq!(l["members"], json!(got.iter().map(|x| *x as i64).collect::<Vec<_>>()));
}

#[test]
fn leave_out_member_cases() {
    let o = oracle();
    for c in o["leave"].as_array().expect("leave") {
        let mut inst = Inst::new("d".into(), cc_m3d::vec::IDENT);
        inst.tag = c["tag"].as_str().map(str::to_string);
        let off: std::collections::HashSet<String> =
            c["off"].as_array().expect("off").iter().map(|x| x.as_str().expect("s").to_string()).collect();
        assert_eq!(c["res"].as_bool(), Some(leave_out_member(&inst, c["w"].as_bool(), &off)), "{c}");
    }
}

#[test]
fn unit_of_keys() {
    let o = oracle();
    for c in o["unitCases"].as_array().expect("units") {
        let (name, cm) = unit_of(c["k"].as_str().expect("k"));
        assert_eq!(c["res"]["name"].as_str(), Some(name.as_str()), "{}", c["k"]);
        assert_eq!(c["res"]["cm"].as_f64(), Some(cm), "{}", c["k"]);
    }
}
