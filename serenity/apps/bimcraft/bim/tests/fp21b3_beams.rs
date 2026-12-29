//! model-beams.js of BimCraft 0.17.0 against the release's own answers (tests/data/fp21b3_beams_oracle.json and fp21b3_beams_ops<N>.json, made by
//! tests/fp21b3_beams_oracle.mjs on the base model tests/data/fp21b3_base.ifc made by tests/fp21b3_bases.mjs).
mod common_e;
use cc_bim::beam_blockouts::tidy_json;
use cc_bim::draw::model_beam_ops as mb;
use cc_bim::draw::model_columns::read_columns;
use cc_bim::draw::writer::W;
use common_e::{close, f, load, open, run_op};
use serde_json::{Value as J, json};

fn base() -> String {
    std::fs::read_to_string(format!("{}/tests/data/fp21b3_base.ifc", env!("CARGO_MANIFEST_DIR"))).unwrap()
}
fn n(v: &J) -> f64 {
    match v {
        J::Null => f64::NAN,
        x => x.as_f64().unwrap_or(f64::NAN),
    }
}
fn s(v: &J) -> String {
    v.as_str().unwrap_or("").to_string()
}
fn pt(v: &J) -> [f64; 2] {
    [n(&v[0]), n(&v[1])]
}
fn beam_json(b: &mb::Beam) -> J {
    use cc_bim::jsv::jnum;
    let bo: Vec<J> = b
        .blockouts
        .iter()
        .map(|k| json!({"along": k.along, "length": k.length, "width": k.width, "depth": k.depth, "across": k.across, "down": k.down}))
        .collect();
    json!({"id": b.id, "guid": b.guid, "storey": b.storey, "a": b.a, "b": b.b, "shape": b.shape, "profileId": b.profile_id, "width": b.width, "depth": b.depth,
        "section": b.section, "material": b.material, "topLevel": b.top_level, "topOffset": b.top_offset, "height": b.height, "typeName": b.type_name,
        "cutA": b.cut_a, "cutB": b.cut_b, "bulge": b.bulge, "blockouts": bo, "systemPart": b.system_part, "chord": b.chord, "len": b.len,
        "pieces": b.pieces, "netLen": b.net_len, "top": b.top, "endRise": b.end_rise, "topB": b.top_b, "trueLen": b.true_len, "_": jnum(0.0)})
}
fn strip(mut v: J) -> J {
    if let Some(o) = v.as_object_mut() {
        o.remove("_");
    }
    v
}
fn change_of(v: &J) -> mb::BeamChange {
    let g = |k: &str| v.get(k).map(n);
    let p = |k: &str| v.get(k).filter(|x| x.is_array()).map(pt);
    mb::BeamChange {
        a: p("a"),
        b: p("b"),
        shape: v.get("shape").map(s),
        profile_id: v.get("profileId").map(s),
        width: g("width"),
        depth: g("depth"),
        section: v.get("section").map(s),
        material: v.get("material").map(s),
        top_level: v.get("topLevel").map(s),
        top_offset: g("topOffset"),
        height: g("height"),
        bulge: g("bulge"),
        end_rise: g("endRise"),
        cut_a: v.get("cutA").map(s),
        cut_b: v.get("cutB").map(s),
        blockouts: v.get("blockouts").cloned(),
    }
}
fn beam_at(w: &mut W<'_>, i: usize) -> mb::Beam {
    mb::read_beams(w, None).unwrap()[i].clone()
}

#[test]
fn beams_read() {
    let o = load("fp21b3_beams_oracle.json");
    let info = load("fp21b3_base_info.json");
    for r in o["read"].as_array().unwrap() {
        let name = r["name"].as_str().unwrap();
        let mut api = open(base());
        let mut w = W::new(&mut api).unwrap();
        let lv = |i: usize| f(&info["levels"][i]["id"]);
        let got: J = match name {
            "all" => json!(mb::read_beams(&mut w, None).unwrap().iter().map(|b| strip(beam_json(b))).collect::<Vec<_>>()),
            "l1" => json!(mb::read_beams(&mut w, Some(lv(0))).unwrap().iter().map(|b| strip(beam_json(b))).collect::<Vec<_>>()),
            "l2" => json!(mb::read_beams(&mut w, Some(lv(1))).unwrap().iter().map(|b| strip(beam_json(b))).collect::<Vec<_>>()),
            "none" => json!(mb::read_beams(&mut w, Some(9999.0)).unwrap().iter().map(|b| strip(beam_json(b))).collect::<Vec<_>>()),
            "cuts" => {
                let (cut, gap) = mb::read_beam_cuts_w(&mut w).unwrap();
                json!({"cut": cut, "gap": gap})
            }
            "columnsAt" => {
                let beams = mb::read_beams(&mut w, None).unwrap();
                let cols = read_columns(&mut w, None).unwrap();
                let levels = cc_bim::draw::levels::read_levels(&mut w).unwrap();
                json!(
                    beams
                        .iter()
                        .map(|b| mb::columns_at(&mut w, b, &cols, &levels)
                            .iter()
                            .map(|c| json!({"guid": c.guid, "at": c.at, "angle": c.angle, "shape": if c.round { "round" } else { "rect" }, "width": c.width, "depth": c.depth}))
                            .collect::<Vec<_>>())
                        .collect::<Vec<_>>()
                )
            }
            "blockoutVolume" => {
                let beams = mb::read_beams(&mut w, None).unwrap();
                json!(beams.iter().map(|b| mb::blockout_volume(&mut w, b)).collect::<Vec<_>>())
            }
            _ => panic!("{name}"),
        };
        close(&got, &r["r"], name);
    }
}

#[test]
fn beams_ops() {
    let o = load("fp21b3_beams_oracle.json");
    let info = load("fp21b3_base_info.json");
    let text = base();
    for part in 0..o["parts"].as_u64().unwrap() {
        let ops = load(&format!("fp21b3_beams_ops{part}.json"));
        for op in ops.as_array().unwrap() {
            let steps = op["steps"].as_array().unwrap().clone();
            let info = info.clone();
            run_op(text.clone(), op, move |w| {
                let mut out: Vec<J> = Vec::new();
                for st in &steps {
                    let lv = |i: u64| f(&info["levels"][i as usize]["id"]);
                    let r: J = match st["fn"].as_str().unwrap() {
                        "write" => {
                            let mut b = match st.get("beam") {
                                Some(i) => beam_at(w, i.as_u64().unwrap() as usize),
                                None => mb::Beam {
                                    storey: Some(lv(st["lv"].as_u64().unwrap_or(0))),
                                    a: [100.0, 100.0],
                                    b: [3100.0, 100.0],
                                    ..mb::Beam::default()
                                },
                            };
                            let ov = &st["over"];
                            b = b.with(&change_of(ov));
                            if let Some(k) = ov.get("blockouts").and_then(J::as_array) {
                                b.blockouts = k.iter().map(tidy_json).collect();
                            }
                            if let Some(g) = ov.get("guid") {
                                b.guid = Some(s(g));
                            }
                            if ov.get("part").is_some() {
                                b.part = true;
                            }
                            if st.get("fresh").is_some() {
                                b.id = None;
                            }
                            json!({"id": mb::write_beam(w, &b)?})
                        }
                        "remake" => {
                            let b = beam_at(w, st["beam"].as_u64().unwrap() as usize).with(&change_of(&st["over"]));
                            json!({"id": mb::remake_beam(w, &b)?})
                        }
                        "writeIn" => {
                            let b = mb::Beam {
                                storey: Some(lv(st["lv"].as_u64().unwrap_or(0))),
                                a: [100.0, 100.0],
                                b: [3100.0, 600.0],
                                ..mb::Beam::default()
                            }
                            .with(&change_of(&st["over"]));
                            json!({"id": mb::write_beam_in(w, &b)?})
                        }
                        "place" => {
                            let spec = &st["spec"];
                            let segs: Vec<mb::BeamSeg> = spec["segs"]
                                .as_array()
                                .unwrap()
                                .iter()
                                .map(|g| mb::BeamSeg { a: pt(&g["a"]), b: pt(&g["b"]), bulge: g.get("bulge").map_or(0.0, n) })
                                .collect();
                            let g = s(&info["levels"][st["lv"].as_u64().unwrap_or(0) as usize]["guid"]);
                            let r = mb::place_beams_in(w, &g, &change_of(spec), &segs, &mut Vec::new())?;
                            json!({"id": r.id, "ids": r.ids, "n": r.made.len()})
                        }
                        "change" => {
                            let g = beam_at(w, st["beam"].as_u64().unwrap() as usize).guid.unwrap();
                            let id = mb::change_beam_in(w, &g, &change_of(&st["ch"]))?;
                            json!({"id": id, "ids": [id]})
                        }
                        "changeGone" => {
                            mb::change_beam_in(w, "nope", &mb::BeamChange::default())?;
                            json!({})
                        }
                        "remove" => {
                            let gs: Vec<String> = st["beams"]
                                .as_array()
                                .unwrap()
                                .iter()
                                .map(|i| beam_at(w, i.as_u64().unwrap() as usize).guid.unwrap())
                                .collect();
                            mb::remove_beams_in(w, &gs)?;
                            json!({})
                        }
                        "sync" => json!({"n": mb::sync_beams(w)?}),
                        "syncCuts" => json!({"n": mb::sync_beam_cuts(w)?}),
                        "setCuts" => {
                            mb::set_beam_cuts_in(w, st["ch"].get("cut").and_then(J::as_bool), st["ch"].get("gap").map(n))?;
                            json!({})
                        }
                        "poke" => {
                            let id = beam_at(w, st["beam"].as_u64().unwrap() as usize).id.unwrap();
                            w.upsert_pset(
                                id,
                                "CadCraft_Beam",
                                &[cc_bim::draw::writer::row("UsedTop", "IFCLENGTHMEASURE", cc_bim::wapi::P::Num(1.0))],
                            )?;
                            json!({})
                        }
                        "readAll" => json!({"r": mb::read_beams(w, None)?.iter().map(|b| strip(beam_json(b))).collect::<Vec<_>>()}),
                        other => panic!("{other}"),
                    };
                    out.push(r);
                }
                Ok(json!({"steps": out}))
            });
        }
    }
}
