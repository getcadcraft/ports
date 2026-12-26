//! io/view-svg.js `viewSvg` (and `cleanPens` of view-pens.js, which it calls) against the JavaScript's own results: the whole
//! SVG text, the info and a summary of the drawing data.
//!
//! The oracle: `tests/data/view_render_oracle.json`, written by `node gen-viewsvg.mjs` (a script that imports
//! `modelcraft-0.16.0/app/io/view-svg.js` and runs `viewSvg` on models it builds: two boxes (one a library-material colour, one
//! mirrored), a tall box in front, a floor with a tent, a hidden placement; 23 views): parallel and perspective, front, top (degenerate
//! axes), rolled up vector, paper sizes, hidden edges dashed, shadows with the sun up, down and absent, section planes with and
//! without hatches (solid, diagonal, crossed, brick), white faces, custom pens (including wrong ones), labels and a title with
//! markup characters, hard angles, a camera inside the model, an empty model, a cancelled view, a drawing too big for its page.

use cc_io_m3d::view_svg::{CamJson, HatchSpec, ViewOpts, view_svg};
use serde_json::{Value, json};

mod common;
use common::same;

const ORACLE: &str = include_str!("data/view_render_oracle.json");

fn p3(v: &Value) -> [f64; 3] {
    [v[0].as_f64().expect("x"), v[1].as_f64().expect("y"), v[2].as_f64().expect("z")]
}
fn fnv(s: &str) -> f64 {
    let mut h = 2_166_136_261u32;
    for u in s.encode_utf16() {
        h ^= u32::from(u);
        h = h.wrapping_mul(16_777_619);
    }
    f64::from(h)
}
fn sum_segs(a: &[cc_io_m3d::view_svg::ObjLines]) -> Value {
    let (mut n, mut s) = (0.0, 0.0);
    for g in a {
        for q in &g.segs {
            n += 1.0;
            s += q[0] + q[1] * 2.0 + q[2] * 3.0 + q[3] * 4.0;
        }
    }
    json!([n, s])
}

#[test]
fn view_svg_matches() {
    let o: Value = serde_json::from_str(ORACLE).expect("oracle");
    let mut models = std::collections::HashMap::new();
    for (k, j) in o["models"].as_object().expect("models") {
        let mut m = cc_m3d::Model::new();
        m.load(j, false).expect("load");
        models.insert(k.clone(), m);
    }
    assert_eq!(o["cases"].as_array().expect("cases").len(), 23);
    for c in o["cases"].as_array().expect("cases") {
        let label = c["label"].as_str().expect("label");
        let model = &models[c["model"].as_str().expect("model")];
        let cam = CamJson {
            eye: p3(&c["cam"]["eye"]),
            target: p3(&c["cam"]["target"]),
            fov: c["cam"]["fov"].as_f64().expect("fov"),
            persp: c["cam"]["persp"].as_bool().expect("persp"),
            up: c["cam"].get("up").filter(|u| !u.is_null()).map(p3),
        };
        let op = &c["opts"];
        let mut vo = ViewOpts::default();
        if let Some(x) = op["scale"].as_f64() {
            vo.scale = x;
        }
        if let Some(x) = op["page"].as_str() {
            vo.page = x.to_string();
        }
        if let Some(x) = op["hidden"].as_str() {
            vo.hidden = x.to_string();
        }
        vo.shadows = op["shadows"].as_bool().unwrap_or(false);
        vo.sun = op["sun"].as_array().map(|a| a.iter().map(|x| x.as_f64().expect("sun")).collect());
        vo.shade = op["shade"].as_bool().unwrap_or(true);
        vo.white = op["white"].as_bool().unwrap_or(false);
        if let Some(x) = op["hardAngle"].as_f64() {
            vo.hard_angle = x;
        }
        if let Some(x) = op["shadowOpacity"].as_f64() {
            vo.shadow_opacity = x;
        }
        if let Some(t) = op["title"].as_str() {
            vo.title = t.to_string();
        }
        vo.root_name = op["rootName"].as_str().map(str::to_string);
        if !op["pens"].is_null() {
            vo.pens = Some(op["pens"].clone());
        }
        if let Some(l) = op["labels"].as_object() {
            for (k, v) in l {
                let v = v.as_str().expect("label").to_string();
                match k.as_str() {
                    "faces" => vo.labels.faces = v,
                    "hidden" => vo.labels.hidden = v,
                    _ => panic!("label {k}"),
                }
            }
        }
        vo.planes = op["planes"]
            .as_array()
            .map(|a| a.iter().map(|p| cc_io_m3d::view_cut::Plane { n: p3(&p["n"]), d: p["d"].as_f64().expect("d") }).collect())
            .unwrap_or_default();
        let hm = op["hatchMap"].clone();
        let hatch = |id: Option<&str>| -> Option<HatchSpec> {
            let spec = hm.get(id.unwrap_or("null"))?;
            Some(HatchSpec {
                kind: spec["kind"].as_str()?.to_string(),
                color: spec["color"].as_str()?.to_string(),
                scale: spec["scale"].as_f64()?,
                lines: None,
            })
        };
        if !hm.is_null() {
            vo.hatch = Some(&hatch);
        }
        let always = || true;
        if op["cancel"].as_bool() == Some(true) {
            vo.cancel = Some(&always);
        }
        let got = match view_svg(model, &cam, &vo) {
            Err(e) => json!({"err": e}),
            Ok(r) => {
                let i = &r.info;
                let info = json!({
                    "faces": i.faces, "merged": i.merged, "visible": i.visible, "hiddenFaces": i.hidden_faces, "objects": i.objects,
                    "width": i.width, "height": i.height, "scale": i.scale, "method": "painter", "cycles": i.cycles, "behind": i.behind,
                    "warnings": i.warnings,
                });
                let mut info = info;
                if r.drawing.is_some() {
                    info["pageName"] = json!(i.page_name);
                    info["cut"] = json!(i.cut);
                }
                let draw = r.drawing.as_ref().map_or(Value::Null, |d| {
                    json!({
                        "w": d.width, "h": d.height,
                        "faces": d.faces.iter().map(|f| json!([f.obj, f.name, f.paths.len(), f.paths.first().map(|p| p.color.clone())])).collect::<Vec<_>>(),
                        "fills": d.fills.iter().map(|f| json!([f.obj, f.kind, f.hatch_color, f.hatch.len(), f.paths.len(), f.paths.first().map(|p| p.color.clone())])).collect::<Vec<_>>(),
                        "crease": sum_segs(&d.crease), "outline": sum_segs(&d.outline), "cut": sum_segs(&d.cut), "hidden": sum_segs(&d.hidden),
                        "shadows": d.shadows.iter().map(|s| json!([s.obj, s.loops.len()])).collect::<Vec<_>>(),
                        "pens": {
                            "cut": {"w": d.pens.cut.w, "style": d.pens.cut.style, "color": d.pens.cut.color},
                            "outline": {"w": d.pens.outline.w, "style": d.pens.outline.style, "color": d.pens.outline.color},
                            "crease": {"w": d.pens.crease.w, "style": d.pens.crease.style, "color": d.pens.crease.color},
                            "hidden": {"w": d.pens.hidden.w, "style": d.pens.hidden.style, "color": d.pens.hidden.color},
                            "fill": {"color": d.pens.fill_color},
                        },
                        "labels": {"ground": d.labels.ground, "faces": d.labels.faces, "fill": d.labels.fill, "edges": d.labels.edges, "outline": d.labels.outline, "cut": d.labels.cut, "hidden": d.labels.hidden},
                    })
                });
                json!({"ok": {"svgLen": r.svg.encode_utf16().count(), "fnv": fnv(&r.svg), "svg": r.svg, "info": info, "draw": draw}})
            }
        };
        // a JS drawing's `fills[].kind` / `hatchColor` is null when there is no hatch; faces carry no such fields
        if let Err(e) = same(&c["r"], &got, label) {
            panic!("{e}");
        }
    }
}
