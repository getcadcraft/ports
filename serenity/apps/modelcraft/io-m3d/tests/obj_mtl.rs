//! io/obj.js: readMtl, mapOption and anyPainted against the JavaScript's own results.
//!
//! The oracle: `tests/data/obj_mtl_oracle.json`, written by `node gen-mtl.mjs`: a script that imports `io/obj.js` from
//! `modelcraft-0.16.0/app` (a copy with `export { mapOption, anyPainted }` added, as the file keeps those two private) and
//! runs 11 material libraries (every key, clamps, defaults, CRLF and lone CR lines, repeated names, a 130-letter name, upper
//! case keys, malformed numbers, lines before any newmtl), 16 map option lines, and 5 models (plain, vertex colours, a
//! coloured placement, a brushed set, empty).

use cc_io_m3d::obj_mtl::{any_painted, map_option, read_mtl};
use cc_io_m3d::ply::{import_ply, read_ply};
use cc_m3d::Model;
use serde_json::{Value, json};

mod common;
use common::same;

const ORACLE: &str = include_str!("data/obj_mtl_oracle.json");

#[test]
fn read_mtl_oracle() {
    let o: Value = serde_json::from_str(ORACLE).expect("oracle");
    for c in o["cases"].as_array().expect("cases") {
        let mut notes = Vec::new();
        let mats = read_mtl(c["text"].as_str().expect("text"), &mut notes);
        let mut mo = serde_json::Map::new();
        for m in &mats {
            mo.insert(
                m.name.clone(),
                json!({"name": m.name, "Kd": m.kd, "d": m.d, "Ks": m.ks, "Ns": m.ns, "Ke": m.ke,
                    "map": m.map.as_ref().map(|x| json!({"file": x.file, "scale": x.scale, "offset": x.offset}))}),
            );
        }
        let mut no = serde_json::Map::new();
        for (k, v) in &notes {
            no.insert(k.clone(), json!(v));
        }
        let got = json!({"mats": mo, "notes": no});
        if let Err(e) = same(&c["res"]["ok"], &got, &format!("{:?}", c["text"])) {
            panic!("{e}");
        }
    }
}

#[test]
fn map_option_oracle() {
    let o: Value = serde_json::from_str(ORACLE).expect("oracle");
    for c in o["mp"].as_array().expect("mp") {
        let m = map_option(c["r"].as_str().expect("r"));
        let got = json!({"file": m.file, "scale": m.scale, "offset": m.offset});
        if let Err(e) = same(&c["res"]["ok"], &got, &format!("{:?}", c["r"])) {
            panic!("{e}");
        }
    }
}

#[test]
fn any_painted_oracle() {
    let o: Value = serde_json::from_str(ORACLE).expect("oracle");
    for c in o["ap"].as_array().expect("ap") {
        let mut model = Model::new();
        if let Some(text) = c["ply"].as_str() {
            let p = read_ply(text.as_bytes()).expect("ply");
            let r = import_ply(&mut model, &p, "T");
            if let Some(root) = model.def_mut("root") {
                let iid = cc_m3d::model::place(root, &r.def, &cc_m3d::vec::IDENT);
                if let (Some(col), Some(i)) = (c["color"].as_str(), root.insts.get_mut(iid)) {
                    i.color = Some(col.to_string());
                }
            }
        }
        assert_eq!(any_painted(&model, c["brushed"].as_bool().expect("b")), c["res"].as_bool().expect("r"), "{}", c["name"]);
    }
}
