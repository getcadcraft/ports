//! floor-shape.js and carryHeights (floor-falls-model.js) of BimCraft 0.17.0 against the release's own answers
//! (tests/data/fp21b3_shape_oracle.json, made by tests/fp21b3_shape_oracle.mjs).
mod common_e;
use cc_bim::draw::writer::W;
use cc_bim::floor_falls_heights::{HLine, HPoint, Slope};
use cc_bim::floor_falls_model::rigid_map;
use cc_bim::floor_shape as fs;
use common_e::{close, f, load, run_op};
use serde_json::{Value as J, json};

type Pt = [f64; 2];
fn pt(v: &J) -> Pt {
    [f(&v[0]), f(&v[1])]
}
fn ring(v: &J) -> Vec<Pt> {
    v.as_array().unwrap().iter().map(pt).collect()
}
fn shape_of(v: &J) -> fs::Shape {
    let d = fs::Shape::default();
    fs::Shape {
        under: v.get("under").and_then(J::as_str).map_or(d.under, String::from),
        least: v.get("least").map_or(d.least, f),
        points: v
            .get("points")
            .and_then(J::as_array)
            .map_or(Vec::new(), |a| a.iter().map(|q| HPoint { p: pt(&q["p"]), h: f(&q["h"]) }).collect()),
        corners: v
            .get("corners")
            .and_then(J::as_array)
            .map_or(Vec::new(), |a| a.iter().map(|c| if c.is_null() { None } else { Some(f(c)) }).collect()),
        lines: v.get("lines").and_then(J::as_array).map_or(Vec::new(), |a| {
            a.iter().map(|l| HLine { a: l["a"].as_str().unwrap().into(), b: l["b"].as_str().unwrap().into() }).collect()
        }),
        rings: v.get("rings").and_then(J::as_array).map_or(Vec::new(), |a| a.iter().map(ring).collect()),
    }
}
fn shape_json(s: &fs::Shape, rings: bool) -> J {
    let mut o = json!({"under": s.under, "least": s.least,
        "points": s.points.iter().map(|q| json!({"p": q.p, "h": q.h})).collect::<Vec<_>>(),
        "corners": s.corners, "lines": s.lines.iter().map(|l| json!({"a": l.a, "b": l.b})).collect::<Vec<_>>()});
    if rings {
        o["rings"] = json!(s.rings);
    }
    o
}
fn floor_of(v: &J) -> fs::ShapeFloor {
    fs::ShapeFloor {
        points: ring(&v["points"]),
        openings: v["openings"].as_array().unwrap().iter().map(|o| ring(&o["points"])).collect(),
        fa: v.get("fa").is_some_and(|x| !x.is_null() && x != &json!(false)),
        construction: v["frame"].get("construction").and_then(J::as_str).map(String::from),
        thickness: f(&v["thickness"]),
        offset: f(&v["offset"]),
        shape: v.get("shape").filter(|s| !s.is_null()).map(shape_of),
    }
}

#[test]
fn shape_pure() {
    let o = load("fp21b3_shape_oracle.json");
    for c in o["check"].as_array().unwrap() {
        let name = format!("check {} {}", c["f"], c["s"]);
        let got = match fs::check_shape(&shape_of(&c["shape"]), &floor_of(&c["floor"])) {
            Ok(s) => json!({"clean": shape_json(&s, false)}),
            Err(e) => {
                let mut x = json!({"key": e.key, "what": e.what, "n": e.n});
                if let Some(h) = e.have {
                    x["have"] = json!(h);
                }
                json!({"err": x})
            }
        };
        close(&got, &c["r"], &name);
    }
    for c in o["solid"].as_array().unwrap() {
        let name = format!("solid {} {}", c["f"], c["s"]);
        let ff = floor_of(&c["ff"]);
        let x = fs::solid_of(&ff).unwrap();
        let sz: f64 = x.points.iter().map(|p| p[2]).sum();
        let sx: f64 = x.points.iter().enumerate().map(|(i, p)| p[0] * (1 + i % 7) as f64 + p[1] * (1 + i % 5) as f64).sum();
        let st: f64 = x.tris.iter().enumerate().map(|(i, q)| (q[0] * 3 + q[1] * 5 + q[2] * 7) as f64 * (1 + i % 11) as f64).sum();
        let got = json!({"np": x.points.len(), "nt": x.tris.len(), "sz": sz, "sx": sx, "st": st, "volume": x.volume, "grossVolume": x.gross_volume, "zMin": x.z_min, "zMax": x.z_max, "thinnest": x.thinnest, "thickest": x.thickest});
        close(&got, &c["sol"], &name);
    }
    for c in o["height"].as_array().unwrap() {
        let ff = floor_of(&c["ff"]);
        for h in c["h"].as_array().unwrap() {
            close(&json!(fs::height_of(&ff, pt(&h[0]))), &h[1], &format!("height {} {} {}", c["f"], c["s"], h[0]));
        }
    }
    for c in o["carry"].as_array().unwrap() {
        let nf = floor_of(&c["nf"]);
        let rings: Vec<Vec<Pt>> = c["rings"].as_array().unwrap().iter().map(ring).collect();
        let r = fs::carry_shape(&shape_of(&c["shape"]), &rings, &nf);
        close(
            &shape_json(&r, false),
            &c["r"].as_object().map(|_| J::Null).map_or(c["r"].clone(), |_| strip(&c["r"])),
            &format!("carry {}", c["n"]),
        );
    }
    for c in o["carryHeights"].as_array().unwrap() {
        let nf = floor_of(&c["nf"]);
        let rings: Vec<Vec<Pt>> = c["rings"].as_array().unwrap().iter().map(ring).collect();
        let after: Vec<Vec<Pt>> = std::iter::once(nf.points.clone()).chain(nf.openings.iter().cloned()).collect();
        let t = rigid_map(&rings, &after);
        assert_eq!(t.is_some(), c["withT"].as_bool().unwrap(), "rigid {}", c["n"]);
        let s = shape_of(&c["falls"]);
        for (k, range, slope) in [("r", None, true), ("r2", Some((-2000.0, 2000.0)), false)] {
            let falls = fs::Falls {
                edge: Some(f(&c["falls"]["edge"])),
                least: Some(f(&c["falls"]["least"])),
                points: s.points.clone(),
                corners: s.corners.clone(),
                lines: s.lines.clone(),
                slope: if slope { Some(Slope { edge: 1, fall: 0.02 }) } else { None },
            };
            let r = fs::carry_heights(&falls, &rings, &nf.points, &nf.openings, t.as_ref(), range);
            let mut got = json!({"edge": r.edge, "points": r.points.iter().map(|q| json!({"p": q.p, "h": q.h})).collect::<Vec<_>>(), "corners": r.corners,
                "lines": r.lines.iter().map(|l| json!({"a": l.a, "b": l.b})).collect::<Vec<_>>()});
            if let Some(sl) = r.slope {
                got["slope"] = json!({"edge": sl.edge, "fall": sl.fall});
            }
            let mut want = c[k].clone();
            if want.get("slope").is_some_and(J::is_null) {
                want.as_object_mut().unwrap().remove("slope");
            }
            close(&got, &want, &format!("carryHeights {} {k}", c["n"]));
        }
    }
}
fn strip(v: &J) -> J {
    let mut v = v.clone();
    if let Some(o) = v.as_object_mut() {
        o.remove("rings");
    }
    v
}

#[test]
fn shape_file() {
    let o = load("fp21b3_shape_oracle.json");
    let info = load("fp21b3_base_info.json");
    let text = std::fs::read_to_string(format!("{}/tests/data/fp21b3_base.ifc", env!("CARGO_MANIFEST_DIR"))).unwrap();
    for op in o["ops"].as_array().unwrap() {
        let steps = op["steps"].as_array().unwrap().clone();
        let info = info.clone();
        run_op(text.clone(), op, move |w: &mut W<'_>| {
            let mut out = Vec::new();
            for s in &steps {
                let id = f(&info["floors"][s["fl"].as_u64().unwrap() as usize]["id"]);
                let r = match s["fn"].as_str().unwrap() {
                    "write" => {
                        let sh = if s["shape"].is_null() { None } else { Some(shape_of(&s["shape"])) };
                        let rings: Vec<Vec<Pt>> = s["rings"].as_array().unwrap().iter().map(ring).collect();
                        fs::write_shape(w, id, sh.as_ref(), &rings)?;
                        json!({})
                    }
                    "read" => json!({"r": fs::read_shape(w, id)?.map(|x| shape_json(&x, true))}),
                    other => panic!("{other}"),
                };
                out.push(r);
            }
            Ok(json!({"steps": out}))
        });
    }
}
