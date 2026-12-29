//! pdf_emit.rs (pdf-emit.js; CadCraft 0.17.0) against the JavaScript. `node pe_oracle.mjs > cad-geom/tests/data/pdf_emit_oracle.json`
//! runs `emitPdf` on hand-made pages with a recording output; the file holds the pages, the settings and the recorded calls.
mod h3common;
use cc_cad::entity::{Entity, Geo};
use cc_cad_geom::geom::Prim;
use cc_cad_geom::pdf_emit::*;
use cc_cad_geom::pdf_vector::{PageVec, PathOp, Shape, Sub, Text};
use cc_cad_geom::walk::{Opts, WalkOut};
use h3common::{fl, same};
use serde_json::{Value, json};

#[derive(Default)]
struct Rec {
    calls: Vec<Value>,
}
fn o_json(o: Option<Opts>) -> Value {
    Opts::to_value(o)
}
impl WalkOut for Rec {
    fn stroke(&mut self, color: &str, prims: Vec<Prim>, lw: f64, o: Option<Opts>) {
        let ps: Vec<Value> = prims.iter().map(|q| json!([q.x1, q.y1, q.x2, q.y2])).collect();
        self.calls.push(json!({"k": "stroke", "c": color, "ps": ps, "lw": lw, "o": o_json(o)}));
    }
    fn fill(&mut self, color: &str, loops: Vec<Vec<f64>>, solid: bool, o: Option<Opts>) {
        self.calls.push(json!({"k": "fill", "c": color, "loops": loops, "solid": solid, "o": o_json(o)}));
    }
    fn text(&mut self, color: &str, e: &Entity, o: Option<Opts>) {
        let Geo::Text(t) = &e.geo else { panic!("text") };
        self.calls.push(json!({"k": "text", "c": color, "e": {"x": t.x, "y": t.y, "h": t.h, "rot": t.rot, "s": t.s, "ha": t.ha, "va": t.va, "layer": e.layer}, "o": o_json(o)}));
    }
    fn point(&mut self, _c: &str, _x: f64, _y: f64) {}
}

fn page(v: &Value) -> PageVec {
    let shapes = v["shapes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| Shape {
            stroke: s["stroke"].as_str().map(String::from),
            fill: s["fill"].as_str().map(String::from),
            eo: s["eo"].as_bool().unwrap_or(false),
            lw: if s["lw"].is_null() { f64::NAN } else { fl(&s["lw"]) },
            pattern: None,
            dash: None,
            shade: s["shade"].as_str().map(|_| "sh"),
            subs: s["subs"]
                .as_array()
                .unwrap()
                .iter()
                .map(|u| Sub {
                    closed: u["closed"].as_bool().unwrap(),
                    ops: u["ops"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|q| {
                            let n = |i: usize| fl(&q[i]);
                            match q[0].as_str().unwrap() {
                                "M" => PathOp::M(n(1), n(2)),
                                "L" => PathOp::L(n(1), n(2)),
                                _ => PathOp::C(n(1), n(2), n(3), n(4), n(5), n(6)),
                            }
                        })
                        .collect(),
                })
                .collect(),
        })
        .collect();
    let texts = v["texts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| Text {
            s: t["s"].as_str().unwrap().into(),
            font: None,
            x: fl(&t["x"]),
            y: fl(&t["y"]),
            h: fl(&t["h"]),
            rot: fl(&t["rot"]),
            w: fl(&t["w"]),
        })
        .collect();
    PageVec { w: 0.0, h: 0.0, shapes, texts, images: 0, pictures: vec![], pic_skipped: 0, truncated: false }
}

#[test]
fn pdf_emit_against_javascript() {
    let d: Value = serde_json::from_str(include_str!("data/pdf_emit_oracle.json")).unwrap();
    let pages: Vec<PageVec> = d["vecs"].as_array().unwrap().iter().map(page).collect();
    let cases = d["cases"].as_array().unwrap();
    assert!(cases.len() > 100);
    for (n, c) in cases.iter().enumerate() {
        let p = &c["p"];
        let m: Vec<f64> = p["m"].as_array().unwrap().iter().map(fl).collect();
        let pl = PdfPlot {
            m: [m[0], m[1], m[2], m[3], m[4], m[5]],
            clip: p["clip"].as_array().map(|a| a.iter().map(fl).collect()),
            clipped: p["clipped"].as_bool().unwrap_or(false),
            alpha: p.get("alpha").map(fl),
            mono: p["mono"].as_bool().unwrap_or(false),
            contrast: p.get("contrast").map(fl),
        };
        let mut rec = Rec::default();
        emit_pdf(&pages[c["vi"].as_u64().unwrap() as usize], &pl, &mut rec);
        same(&Value::Array(rec.calls), &c["calls"], &format!("case {n} {p}"));
    }
}
