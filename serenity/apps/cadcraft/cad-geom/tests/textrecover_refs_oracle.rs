//! textrecover-refs.js (CadCraft 0.17.0): contourPath, teachLetter, taughtRefs and the constants against the JavaScript.
//! `node trr_oracle.mjs > cad-geom/tests/data/textrecover_refs_oracle.json`; expected values come from the JavaScript only.
mod h3common;
use cc_cad_geom::textrecover::*;
use h3common::{fl, same};
use serde_json::{Value, json};

fn paths(v: &Value) -> Vec<Path> {
    v.as_array().unwrap().iter().map(|p| p.as_array().unwrap().iter().map(|q| [fl(&q[0]), fl(&q[1])]).collect()).collect()
}

#[test]
fn textrecover_refs_against_javascript() {
    let d: Value = serde_json::from_str(include_str!("data/textrecover_refs_oracle.json")).unwrap();
    assert_eq!(json!(CHARS), d["chars"]);
    assert_eq!(json!(MAX_SHX), d["maxShx"]);
    for (n, c) in d["contours"].as_array().unwrap().iter().enumerate() {
        let contour: Vec<[f64; 3]> = c["c"].as_array().unwrap().iter().map(|p| [fl(&p[0]), fl(&p[1]), fl(&p[2])]).collect();
        let got: Vec<Value> = contour_path(&contour, fl(&c["k"])).iter().map(|q| json!([q[0], q[1]])).collect();
        same(&Value::Array(got), &c["out"], &format!("contourPath {n}"));
    }
    for (n, c) in d["teach"].as_array().unwrap().iter().enumerate() {
        let std = (!c["std"].is_null()).then(|| {
            let s = &c["std"];
            Ref {
                ch: "x".into(),
                src: "font".into(),
                rank: 2.0,
                q: vec![],
                g: vec![],
                x0: fl(&s["x0"]),
                x1: fl(&s["x1"]),
                y0: fl(&s["y0"]),
                y1: fl(&s["y1"]),
                w: fl(&s["w"]),
                h: fl(&s["h"]),
                aspect: 0.0,
                adv: fl(&s["adv"]),
                plain: false,
            }
        });
        let got = teach_letter(c["ch"].as_str().unwrap(), &paths(&c["paths"]), std.as_ref());
        let got = got.map_or(Value::Null, |t| json!({"ch": t.ch, "paths": t.paths, "adv": t.adv}));
        same(&got, &c["out"], &format!("teachLetter {n}"));
    }
    let list: Vec<Taught> = d["taught"]["list"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| Taught { ch: t["ch"].as_str().unwrap().into(), paths: paths(&t["paths"]), adv: fl(&t["adv"]) })
        .collect();
    let got: Vec<Value> = taught_refs(&list)
        .iter()
        .map(|r| json!({"ch": r.ch, "src": r.src, "rank": r.rank, "adv": r.adv, "w": r.w, "h": r.h, "aspect": r.aspect, "plain": r.plain, "x0": r.x0, "y0": r.y0}))
        .collect();
    same(&Value::Array(got), &d["taught"]["refs"], "taughtRefs");
}
