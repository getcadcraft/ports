//! model-floors.js (the half that writes) of BimCraft 0.17.0 against the release's own answers (tests/data/fp21b3_floors_oracle.json and
//! fp21b3_floors_ops{0,1,2}.json, made by tests/fp21b3_floors_oracle.mjs on the base model tests/data/fp21b3_base.ifc):
//!   node tests/fp21b3_floors_oracle.mjs tests/data <scratch dir> <release folder>
mod common_e;
use cc_bim::draw::model_floor_ops as fo;
use cc_bim::draw::wall_ops::{Ctx, PlainHost};
use cc_bim::draw::wall_write::Hooks;
use cc_bim::draw::writer::W;
use cc_bim::floor_falls_heights::{HLine, HPoint};
use cc_bim::floor_frame::{Frame, clean_frame};
use cc_bim::floor_shape as fs;
use common_e::{close, f, load, run_op};
use fo::{Floor, FloorArea, FloorChange, FloorSpec, Ground, GroundChange};
use serde_json::{Value as J, json};

type Pt = [f64; 2];
fn base() -> String {
    std::fs::read_to_string(format!("{}/tests/data/fp21b3_base.ifc", env!("CARGO_MANIFEST_DIR"))).unwrap()
}
fn pt(v: &J) -> Pt {
    [f(&v[0]), f(&v[1])]
}
fn ring(v: &J) -> Vec<Pt> {
    v.as_array().unwrap().iter().map(pt).collect()
}
fn n(v: &J) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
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
fn shape_json(s: &fs::Shape) -> J {
    json!({"under": s.under, "least": s.least, "points": s.points.iter().map(|q| json!({"p": q.p, "h": q.h})).collect::<Vec<_>>(),
        "corners": s.corners, "lines": s.lines.iter().map(|l| json!({"a": l.a, "b": l.b})).collect::<Vec<_>>(), "rings": s.rings})
}
fn strip(x: &Floor, known: &[String]) -> J {
    let b = &x.base;
    let gm = |g: &str| if known.iter().any(|k| k == g) { g.to_string() } else { "*".to_string() };
    json!({"id": b.id, "guid": gm(&b.guid), "storey": b.storey, "points": b.points, "kind": b.kind, "use": b.use_, "thickness": b.thickness, "offset": b.offset,
        "area": b.area, "typeKey": b.type_key,
        "openings": b.openings.iter().map(|o| json!({"id": o.id, "guid": gm(&o.guid), "points": o.points})).collect::<Vec<_>>(),
        "fa": x.fa.as_ref().map(|a| json!({"host": a.host, "step": a.step, "edge": a.edge, "hostTop": a.host_top, "hostBottom": a.host_bottom})),
        "ground": x.ground.as_ref().map(|g| json!({"measure": g.measure, "above": g.above, "levelOffset": g.level_offset, "state": g.state})),
        "hadGround": x.had_ground, "construction": x.frame.as_ref().map(Frame::construction), "shape": x.shape.as_ref().map(shape_json)})
}
fn ground_of(v: &J) -> Ground {
    Ground {
        measure: v["measure"].as_str().unwrap_or("high").into(),
        above: v.get("above").map_or(0.0, n),
        level_offset: v.get("levelOffset").map_or(0.0, n),
        state: String::new(),
    }
}
fn spec_of(v: &J, storey: &str) -> FloorSpec {
    let s = |k: &str| v.get(k).and_then(J::as_str).map(String::from);
    FloorSpec {
        storey: storey.into(),
        points: ring(&v["points"]),
        kind: s("kind").unwrap_or_else(|| "concrete".into()),
        use_: s("use").unwrap_or_else(|| "floor".into()),
        thickness: v.get("thickness").map_or(f64::NAN, n),
        offset: v.get("offset").map_or(0.0, n),
        guid: s("guid"),
        type_key: s("typeKey"),
        frame: v.get("frame").cloned(),
        ground: v.get("ground").filter(|g| !g.is_null()).map(ground_of),
        shape: v.get("shape").filter(|g| !g.is_null()).map(shape_of),
    }
}
fn change_of(v: &J) -> FloorChange {
    let s = |k: &str| v.get(k).and_then(J::as_str).map(String::from);
    FloorChange {
        kind: s("kind"),
        use_: s("use"),
        thickness: v.get("thickness").map(n),
        offset: v.get("offset").map(n),
        points: v.get("points").map(ring),
        type_key: s("typeKey"),
        ground: v.get("ground").map(|g| {
            if g.is_null() {
                None
            } else {
                Some(GroundChange {
                    measure: g.get("measure").and_then(J::as_str).map(String::from),
                    above: g.get("above").map(n),
                    level_offset: g.get("levelOffset").map(n),
                })
            }
        }),
        frame: v.get("frame").map(|x| if x.is_null() { None } else { clean_frame(x) }),
        shape: v.get("shape").map(|x| if x.is_null() { None } else { Some(shape_of(x)) }),
    }
}
fn known_of(read: &J) -> Vec<String> {
    let mut k = Vec::new();
    for f in read.as_array().unwrap() {
        k.push(f["guid"].as_str().unwrap().to_string());
        for o in f["openings"].as_array().unwrap() {
            k.push(o["guid"].as_str().unwrap().to_string());
        }
    }
    k
}
fn floor_at(w: &mut W<'_>, i: u64) -> Floor {
    fo::read_floors(w, None).unwrap().into_iter().nth(i as usize).expect("floor")
}

#[test]
fn floors_pure_and_read() {
    let o = load("fp21b3_floors_oracle.json");
    let got: Vec<J> = o["pure"]["samples"].as_array().unwrap().iter().map(|_| J::Null).collect();
    let _ = got;
    let polys = [
        vec![[0.0, 0.0], [6000.0, 0.0], [6000.0, 4000.0], [0.0, 4000.0]],
        vec![[0.0, 0.0], [100.0, 0.0], [100.0, 100.0], [0.0, 100.0]],
        vec![[0.0, 0.0], [60000.0, 0.0], [60000.0, 40000.0], [0.0, 40000.0]],
        vec![[0.0, 0.0], [3000.0, 0.0], [0.0, 3000.0]],
    ];
    for (i, p) in polys.iter().enumerate() {
        close(&json!(fo::ground_samples(p)), &o["pure"]["samples"][i], &format!("samples {i}"));
    }
    let gr = |x: f64, y: f64| if x < 3000.0 { Some(100.0 + x * 0.1 + y * 0.05) } else { None };
    for c in o["pure"]["under"].as_array().unwrap() {
        let got = fo::ground_under(&ring(&c["p"]), c["m"].as_str().unwrap(), &gr);
        close(&json!(got), &c["r"], &format!("under {} {}", c["p"], c["m"]));
    }
    for c in o["pure"]["bands"].as_array().unwrap() {
        let d = &c[0];
        let mut fl = Floor::new(1.0, None, vec![]);
        fl.base.offset = f(&d["offset"]);
        fl.base.thickness = f(&d["thickness"]);
        if !d["fa"].is_null() {
            fl.fa = Some(FloorArea {
                host: String::new(),
                step: 0.0,
                edge: 0.0,
                host_top: f(&d["fa"]["hostTop"]),
                host_bottom: f(&d["fa"]["hostBottom"]),
            });
        }
        close(&json!(fo::edge_bands(&fl)), &c[1], "bands");
    }
    for c in o["pure"]["span"].as_array().unwrap() {
        let mut fl = Floor::new(1.0, None, vec![]);
        fl.base.offset = f(&c[0]["offset"]);
        fl.base.thickness = f(&c[0]["thickness"]);
        let sol = if c[1].is_null() {
            None
        } else {
            Some(fs::Solid {
                points: vec![],
                tris: vec![],
                volume: 0.0,
                gross_volume: 0.0,
                z_min: f(&c[1]["zMin"]),
                z_max: f(&c[1]["zMax"]),
                thinnest: 0.0,
                thickest: 0.0,
            })
        };
        let (a, b) = fo::cut_span(&fl, sol.as_ref());
        close(&json!([a, b]), &c[2], "span");
    }
    for (k, v) in o["pure"]["uses"].as_object().unwrap() {
        let (a, b) = fo::floor_use(k);
        assert_eq!(json!([a, b]), *v, "use {k}");
    }
    // the reader
    let text = base();
    let want = o["read"].clone();
    let known = known_of(&want);
    run_op(text, &json!({"name": "read", "result": {"journal": {"created": [], "before": []}}, "changed": {}, "deleted": []}), move |w| {
        let got: Vec<J> = fo::read_floors(w, None)?.iter().map(|x| strip(x, &known)).collect();
        close(&json!(got), &want, "read");
        Ok(J::Null)
    });
}

#[test]
fn floors_ops() {
    let o = load("fp21b3_floors_oracle.json");
    let info = o["info"].clone();
    let known = known_of(&o["read"]);
    let text = base();
    let mut all: Vec<J> = Vec::new();
    for k in 0..o["parts"].as_u64().unwrap() {
        all.extend(load(&format!("fp21b3_floors_ops{k}.json")).as_array().unwrap().iter().cloned());
    }
    for op in &all {
        let steps = op["steps"].as_array().unwrap().clone();
        let info = info.clone();
        let known = known.clone();
        run_op(text.clone(), op, move |w| {
            let mut out: Vec<J> = Vec::new();
            for st in &steps {
                let r: J = match st["fn"].as_str().unwrap() {
                    "read" => {
                        let list: Vec<J> = fo::read_floors(w, None)?.iter().map(|x| strip(x, &known)).collect();
                        json!({"floors": list})
                    }
                    "place" => {
                        let lv = st.get("lv").and_then(J::as_u64).unwrap_or(1) as usize;
                        let sp = spec_of(&st["spec"], info["levels"][lv]["guid"].as_str().unwrap());
                        let p = fo::write_drawn_floor(w, &sp)?;
                        json!({"id": p.id, "ids": p.ids, "n": p.made.len()})
                    }
                    "change" => {
                        let g = floor_at(w, st["fl"].as_u64().unwrap()).base.guid;
                        let id = fo::change_drawn_floor_in(w, &g, &change_of(&st["c"]))?;
                        json!({"id": id, "ids": [id]})
                    }
                    "addOpening" => {
                        let g = floor_at(w, st["fl"].as_u64().unwrap()).base.guid;
                        let mut og = None;
                        let id = fo::add_floor_opening_in(w, &g, &ring(&st["points"]), &mut og)?;
                        json!({"id": id, "ids": [id]})
                    }
                    "removeOpenings" => {
                        let fl = floor_at(w, st["fl"].as_u64().unwrap());
                        let gs: Vec<String> = st["k"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .map(|k| {
                                k.as_u64().and_then(|k| fl.base.openings.get(k as usize)).map_or("nope".to_string(), |o| o.guid.clone())
                            })
                            .collect();
                        let ids = fo::remove_floor_openings_in(w, &gs)?;
                        json!({"id": ids.first(), "ids": ids})
                    }
                    "removeFloors" | "removeDrawn" => {
                        let list = fo::read_floors(w, None)?;
                        let gs: Vec<String> = st["fls"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .map(|i| {
                                i.as_i64()
                                    .filter(|i| *i >= 0)
                                    .and_then(|i| list.get(i as usize))
                                    .map_or("nope".to_string(), |x| x.base.guid.clone())
                            })
                            .collect();
                        if st["fn"] == "removeFloors" {
                            fo::remove_drawn_floors_in(w, &gs)?;
                            json!({"id": J::Null, "ids": []})
                        } else {
                            let mut host = PlainHost;
                            let mut ctx = Ctx { wall: Hooks::default(), host: &mut host, starter_lod: None };
                            fo::remove_drawn_in(w, &mut ctx, &gs)?;
                            json!({})
                        }
                    }
                    "shift" => {
                        let fl = floor_at(w, st["fl"].as_u64().unwrap());
                        fo::shift_drawn_floor(w, &fl, f(&st["dx"]), f(&st["dy"]))?;
                        json!({})
                    }
                    "xform" => {
                        let fl = floor_at(w, st["fl"].as_u64().unwrap());
                        if st["kind"] == "rot" {
                            fo::xform_drawn_floor(w, &fl, &|q| [-q[1], q[0]])?;
                        } else {
                            fo::xform_drawn_floor(w, &fl, &|q| [q[0], -q[1]])?;
                        }
                        json!({})
                    }
                    "write" => {
                        let mut fl = floor_at(w, st["fl"].as_u64().unwrap());
                        let ov = &st["over"];
                        if let Some(t) = ov.get("thickness") {
                            fl.base.thickness = n(t);
                        }
                        if let Some(t) = ov.get("kind").and_then(J::as_str) {
                            fl.base.kind = t.into();
                        }
                        if let Some(t) = ov.get("use").and_then(J::as_str) {
                            fl.base.use_ = t.into();
                        }
                        if let Some(t) = ov.get("offset") {
                            fl.base.offset = n(t);
                        }
                        if let Some(a) = ov.get("fa") {
                            fl.fa = Some(FloorArea {
                                host: a["host"].as_str().unwrap().into(),
                                step: f(&a["step"]),
                                edge: f(&a["edge"]),
                                host_top: f(&a["hostTop"]),
                                host_bottom: f(&a["hostBottom"]),
                            });
                        }
                        fo::write_floor_shape(w, &fl)?;
                        json!({})
                    }
                    "rebuild" => json!({"n": fo::rebuild_floors_on_ground(w, None)?}),
                    "gap" => {
                        let fl = floor_at(w, st["fl"].as_u64().unwrap());
                        json!({"g": fo::gap_under_corner(w, &fl)?})
                    }
                    "top" => {
                        let fl = floor_at(w, st["fl"].as_u64().unwrap());
                        json!({"t": fo::ground_top(w, &fl)?.map(|t| json!({"offset": t.offset, "state": t.state}))})
                    }
                    other => panic!("step {other}"),
                };
                out.push(r);
            }
            Ok(json!({"steps": out}))
        });
    }
}
