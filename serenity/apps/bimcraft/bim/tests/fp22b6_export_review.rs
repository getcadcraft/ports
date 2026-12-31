//! export-review.js (export_review.rs) against the JavaScript's own run (BimCraft 0.17.0), recorded in
//! data/export_review_oracle.json by:
//!   node tests/oracle_js/export_review.mjs tests/data <bimcraft-0.17.0 release folder>
mod common_e;
use cc_bim::export_review::*;
use common_e::{close, load};
use serde_json::{Value as J, json};

fn b64(s: &str) -> Vec<u8> {
    let t = |c: u8| match c {
        b'A'..=b'Z' => c - b'A',
        b'a'..=b'z' => c - b'a' + 26,
        b'0'..=b'9' => c - b'0' + 52,
        b'+' => 62,
        _ => 63,
    };
    let mut out = Vec::new();
    let mut acc = 0u32;
    let mut n = 0;
    for c in s.bytes().filter(|c| *c != b'=') {
        acc = (acc << 6) | u32::from(t(c));
        n += 6;
        if n >= 8 {
            n -= 8;
            out.push((acc >> n) as u8);
            acc &= (1 << n) - 1;
        }
    }
    out
}
fn nums(v: &J) -> Vec<f64> {
    v.as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect()
}
fn f32s(v: &J) -> Vec<f32> {
    nums(v).iter().map(|x| *x as f32).collect()
}
fn pre_json(p: &Preview) -> J {
    json!({"triangles": p.triangles, "bounds": p.bounds.map(|(a, b)| json!({"min": a, "max": b})),
        "tris": p.tris.iter().map(|x| f64::from(*x)).collect::<Vec<_>>(), "colors": p.colors.iter().map(|x| f64::from(*x)).collect::<Vec<_>>()})
}

#[test]
fn small_helpers() {
    let d = load("export_review_oracle.json");
    for c in d["srgb"].as_array().unwrap() {
        let x = if c["c"] == json!("$NaN") { f64::NAN } else { c["c"].as_f64().unwrap() };
        close(&json!(to_srgb(x)), &c["out"], &format!("srgb {}", c["c"]));
    }
    for c in d["words"].as_array().unwrap() {
        let w = c["w"].as_str().unwrap_or("");
        let w = if w == "$undef" { "" } else { w };
        assert_eq!(json!(class_words(w)), c["out"], "words {}", c["w"]);
    }
    for c in d["top"].as_array().unwrap() {
        let m: Vec<(String, f64)> =
            c["m"].as_array().unwrap().iter().map(|r| (r[0].as_str().unwrap().to_string(), r[1].as_f64().unwrap())).collect();
        let (rows, more) = top_rows(&m, c["n"].as_u64().unwrap() as usize);
        close(&json!(rows.iter().map(|r| json!([r.0, r.1])).collect::<Vec<_>>()), &c["rows"], "top rows");
        close(&json!(more), &c["more"], "more");
    }
}

#[test]
fn glb_meshes() {
    let d = load("export_review_oracle.json");
    let mut read = 0;
    for c in d["glb"].as_array().unwrap() {
        let name = c["name"].as_str().unwrap();
        let got = read_glb_mesh(&b64(c["b64"].as_str().unwrap()));
        let want = &c["out"];
        if want.is_null() || want["threw"].is_string() {
            assert!(got.is_none(), "{name}: expected none");
            continue;
        }
        let g = got.unwrap_or_else(|| panic!("{name}: none"));
        read += 1;
        let mut j = pre_json(&g.preview);
        j["objects"] = json!(g.objects);
        j["meshes"] = json!(g.meshes);
        j["materials"] = json!(g.materials);
        j["pictures"] = json!(g.pictures);
        close(&j, want, name);
    }
    assert!(read >= 8);
}

#[test]
fn previews_and_counts() {
    let d = load("export_review_oracle.json");
    let models: Vec<ModelIn> = d["models"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| ModelIn {
            visible: m["visible"].as_bool().unwrap(),
            mi: m["mi"].as_f64().unwrap(),
            key_base: m["keyBase"].as_f64().unwrap_or(0.0),
            class_of: m["classOf"]
                .as_array()
                .unwrap()
                .iter()
                .map(|r| (r[0].as_f64().unwrap(), r[1].as_str().unwrap().to_string()))
                .collect(),
            batches: m["batches"]
                .as_array()
                .unwrap()
                .iter()
                .map(|b| BatchIn {
                    positions: f32s(&b["positions"]),
                    indices: nums(&b["indices"]).iter().map(|x| *x as u32).collect(),
                    color: if b["color"].is_null() { vec![] } else { nums(&b["color"]) },
                    ids: nums(&b["ids"]),
                    t0: nums(&b["t0"]).iter().map(|x| *x as u32).collect(),
                    tn: nums(&b["tn"]).iter().map(|x| *x as u32).collect(),
                })
                .collect(),
        })
        .collect();
    let mat =
        |mi: f64| -> Option<[f64; 16]> { d["mats"][format!("{mi}")].as_array().map(|a| std::array::from_fn(|i| a[i].as_f64().unwrap())) };
    for c in d["preview"].as_array().unwrap() {
        let name = c["name"].as_str().unwrap();
        let (spaces, use_mat, out_door, out101) =
            (matches!(name, "spaces" | "all"), matches!(name, "matrix" | "all"), name == "isOut", name == "all");
        let is_out = move |k: f64, cls: &str| (out_door && (cls == "IfcDoor" || k == 8.0)) || (out101 && k == 101.0);
        let ms: &[ModelIn] = if name == "none" { &[] } else { &models };
        let none = |_: f64| None;
        let p = if use_mat { batch_preview(ms, &mat, &is_out, spaces) } else { batch_preview(ms, &none, &is_out, spaces) };
        close(&pre_json(&p), &c["out"], name);
        let cats = category_counts(ms, &is_out, spaces);
        close(&json!(cats.iter().map(|r| json!([r.0, r.1])).collect::<Vec<_>>()), &c["cats"], "cats");
        let (rows, more) = top_rows(&cats, 2);
        close(&json!({"rows": rows.iter().map(|r| json!([r.0, r.1])).collect::<Vec<_>>(), "more": more}), &c["top"], "top");
    }
}
