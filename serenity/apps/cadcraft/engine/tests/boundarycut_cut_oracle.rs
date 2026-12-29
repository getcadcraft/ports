//! boundarycut_3d.rs `cut_solid` (cutSolid of boundarycut-cmd.js; CadCraft 0.17.0) against the JavaScript.
//! `tests/data/boundarycut_cut_oracle.json` was made by `node boundarycut_cut_oracle.mjs <0.17.0 app dir> <manifold-3d dir>`
//! (its output is `data/boundarycut_cut_oracle.json`): a boundary's prism through a cylinder (circles tagged) and boxes, keeping the inside or
//! the outside, with the solid cut, gone or untouched; the count's volume and the model after are compared.

use cc_engine::boundarycut_3d::{Cutted, cut_solid};
use cc_m3d::Model;
use cc_m3d::model::SnapRef;
use cc_m3d::solids::solid_info;
use serde_json::Value;
use std::rc::Rc;

fn close(x: f64, y: f64, what: &str) {
    assert!(x == y || (x - y).abs() <= 1e-9 * (1.0 + x.abs().max(y.abs())), "{what}: {x} vs {y}");
}
fn p3(v: &Value) -> [f64; 3] {
    [v[0].as_f64().unwrap(), v[1].as_f64().unwrap(), v[2].as_f64().unwrap()]
}

#[test]
fn cut_solid_matches() {
    let o: Value = serde_json::from_str(include_str!("data/boundarycut_cut_oracle.json")).unwrap();
    let tv = |k: &str, _: &[(&str, String)]| k.to_string();
    for c in o["cases"].as_array().unwrap() {
        let name = c["name"].as_str().unwrap();
        let mut m = Model::new();
        m.restore(&SnapRef::Str(Rc::from(c["snap"].as_str().unwrap()))).unwrap();
        let ring: Vec<[f64; 3]> = c["ring"].as_array().unwrap().iter().map(p3).collect();
        let mut vol = 0.0;
        let r = cut_solid(&mut m, &ring, p3(&c["d"]), c["keep"].as_str().unwrap(), c["iid"].as_f64().unwrap(), &mut vol, &mut None, &tv);
        let want = c["r"].as_str().unwrap();
        let got = match r {
            Cutted::Cut => "cut",
            Cutted::Gone => "gone",
            Cutted::Failed => "failed",
        };
        assert_eq!(got, want, "{name}");
        close(vol, c["count"].as_f64().unwrap(), &format!("{name} volume"));
        let root = m.root().unwrap();
        let wi = c["insts"].as_array().unwrap();
        assert_eq!(root.insts.len(), wi.len(), "{name} instances");
        for ((iid, inst), w) in root.insts.iter().zip(wi) {
            assert_eq!(iid, w["iid"].as_f64().unwrap(), "{name} iid");
            assert_eq!(inst.name.as_deref(), w["name"].as_str(), "{name} name of {iid}");
            let def = m.def(&inst.def).unwrap();
            assert_eq!(def.verts.len() as u64, w["verts"].as_u64().unwrap(), "{name} verts");
            assert_eq!(def.faces.len() as u64, w["faces"].as_u64().unwrap(), "{name} faces");
            let info = cc_m3d::def::with_plain_face_tris(|| solid_info(def));
            close(info.volume.unwrap_or(f64::NAN), w["volume"].as_f64().unwrap(), &format!("{name} facet volume"));
        }
    }
}
