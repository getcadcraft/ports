//! glyph_paths.rs (glyph-paths.js; CadCraft 0.17.0) against the JavaScript. `node gp_oracle.mjs > cad-geom/tests/data/glyph_paths_oracle.json`
//! builds a small TrueType `glyf` table (simple and composite glyphs), reads it with dwf.js `glyphOutline` and runs
//! `flattenContour` / `ttfTextPaths`; the file also holds the contours the glyphs were built from, which the test hands to
//! the Rust side through the `Face` trait (the composite glyph's placement is worked out here: the `glyf` reader is dwf.js).
mod h3common;
use cc_cad_geom::glyph_paths::*;
use h3common::{fl, same};
use serde_json::{Value, json};
use std::collections::HashMap;

struct Mock {
    cmap: HashMap<u32, u32>,
    adv: HashMap<u32, f64>,
    outlines: HashMap<u32, Vec<Vec<Pt3>>>,
}
impl Face for Mock {
    fn units_per_em(&self) -> f64 {
        1000.0
    }
    fn glyph(&self, cp: u32) -> u32 {
        self.cmap.get(&cp).copied().unwrap_or(0)
    }
    fn advance(&self, gid: u32) -> f64 {
        self.adv.get(&gid).copied().unwrap_or(0.0)
    }
    fn outline(&self, gid: u32) -> Vec<Vec<Pt3>> {
        self.outlines.get(&gid).cloned().unwrap_or_default()
    }
}
fn contour(v: &Value) -> Vec<Pt3> {
    v.as_array().unwrap().iter().map(|q| [fl(&q[0]), fl(&q[1]), fl(&q[2])]).collect()
}
fn pts(v: &[Pt]) -> Value {
    Value::Array(v.iter().map(|p| json!({"x": p[0], "y": p[1]})).collect())
}

#[test]
fn glyph_paths_against_javascript() {
    let d: Value = serde_json::from_str(include_str!("data/glyph_paths_oracle.json")).unwrap();
    let cs = d["contours"].as_object().unwrap();
    let get = |k: &str| -> Vec<Vec<Pt3>> { cs[k].as_array().unwrap().iter().map(contour).collect() };
    let fs: [&dyn Fn(f64, f64) -> Pt; 2] = [&|x, y| [x, y], &|x, y| [x * 0.01 + 5.0, -y * 0.01]];
    for c in d["flatten"].as_array().unwrap() {
        let id = c["id"].as_str().unwrap();
        let src: Vec<Pt3> = match id {
            "empty" => vec![],
            "one" => vec![[1.0, 2.0, 1.0]],
            _ => get(id).remove(0),
        };
        let r = flatten_contour(&src, fs[c["fi"].as_u64().unwrap() as usize], c["steps"].as_u64().unwrap() as u32);
        same(&pts(&r), &c["out"], &format!("flatten {id}"));
    }
    let mut outlines: HashMap<u32, Vec<Vec<Pt3>>> = HashMap::new();
    for k in 1..=8u32 {
        outlines.insert(k, get(&k.to_string()));
    }
    // glyph 9: glyph 1, then glyph 4 scaled by 0.5 and placed at (200, 700)
    let mut g9 = outlines[&1].clone();
    for c in &outlines[&4] {
        g9.push(c.iter().map(|q| [q[0] * 0.5 + 200.0, q[1] * 0.5 + 700.0, q[2]]).collect());
    }
    outlines.insert(9, g9);
    let cmap: HashMap<u32, u32> =
        d["cmap"].as_object().unwrap().iter().map(|(k, v)| (k.chars().next().unwrap() as u32, v.as_u64().unwrap() as u32)).collect();
    let adv: HashMap<u32, f64> = d["adv"].as_object().unwrap().iter().map(|(k, v)| (k.parse().unwrap(), fl(v))).collect();
    let face = Mock { cmap, adv, outlines };
    let lays: Vec<Layout> = d["lays"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| Layout {
            lines: l["lines"].as_array().unwrap().iter().map(|s| s.as_str().unwrap().to_string()).collect(),
            widths: l["widths"].as_array().unwrap().iter().map(fl).collect(),
            baselines: l["baselines"].as_array().unwrap().iter().map(fl).collect(),
            dx: l.get("dx").map(|a| a.as_array().unwrap().iter().map(fl).collect()),
            runs: l.get("runs").map(|rs| {
                rs.as_array()
                    .unwrap()
                    .iter()
                    .map(|r| {
                        r.as_array()
                            .unwrap()
                            .iter()
                            .map(|q| RunIn {
                                tab: q["tab"].as_bool().unwrap_or(false),
                                stack: q["stack"].as_bool().unwrap_or(false),
                                text: q["text"].as_str().unwrap().into(),
                                x: fl(&q["x"]),
                                hf: q.get("hf").map(fl),
                                w: q.get("st").map(|s| fl(&s["w"])),
                            })
                            .collect()
                    })
                    .collect()
            }),
        })
        .collect();
    let tes: Vec<TextIn> = d["tes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| TextIn {
            x: fl(&t["x"]),
            y: fl(&t["y"]),
            h: fl(&t["h"]),
            rot: t.get("rot").map(fl),
            obl: t.get("obl").map(fl),
            wf: t.get("wf").map(fl),
            ha: t["ha"].as_str().map(String::from),
        })
        .collect();
    let texts = d["text"].as_array().unwrap();
    assert!(texts.len() >= 60);
    for c in texts {
        let (li, ti) = (c["li"].as_u64().unwrap() as usize, c["ti"].as_u64().unwrap() as usize);
        let r = ttf_text_paths(&face, &tes[ti], &lays[li], c["steps"].as_u64().unwrap() as u32, fl(&c["size"]));
        let got: Vec<Value> = r
            .iter()
            .map(|g| json!({"points": pts(&g.points), "closed": true, "fill": true, "glyph": g.glyph, "char": g.ch.to_string()}))
            .collect();
        same(&Value::Array(got), &c["out"], &format!("text lay {li} te {ti} {c}"));
    }
}
