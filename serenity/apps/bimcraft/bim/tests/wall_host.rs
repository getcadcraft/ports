//! wall-host.js, the pure parts (draw/wall_host.rs): ties, where a hosted wall stands, the host's openings through it, the checks, and
//! what the tie writes into the file. Expected values come from the JavaScript (BimCraft 0.17.0), recorded in
//! data/wall_host_oracle.json by:
//!   node tests/wall_host_oracle.mjs tests/data <scratch-dir> <bimcraft-0.17.0 release folder>
mod common_e;
use cc_bim::draw::wall_host as wh;
use cc_bim::draw::wall_model::{HostTie, ModelWall, StackMark};
use cc_bim::draw::wall_outlines::Off;
use cc_bim::draw::walls::Wall;
use cc_bim::draw::writer::W;
use common_e::{close, edits, f, load, open, read_op, run_op};
use serde_json::{Value as J, json};

fn v2(v: &J) -> [f64; 2] {
    [f(&v[0]), f(&v[1])]
}
fn wall(j: &J) -> ModelWall {
    let base = Wall {
        id: 0.0,
        guid: j["guid"].as_str().unwrap().to_string(),
        storey: j["storey"].as_f64(),
        a: v2(&j["a"]),
        b: v2(&j["b"]),
        len: 0.0,
        t: f(&j["t"]),
        z: 0.0,
        base_offset: f(&j["baseOffset"]),
        top_level: String::new(),
        top_offset: 0.0,
        fixed_height: 0.0,
        type_key: String::new(),
        type_name: String::new(),
        ext_side: "left".into(),
        lp: 0.0,
        name: String::new(),
        height: f(&j["height"]),
    };
    ModelWall {
        base,
        bulge: f(&j["bulge"]),
        justification: "center",
        join_off: Off::default(),
        show_on: None,
        show_as: None,
        mark: None,
        reference_issue: None,
        assembly_layers: None,
        assembly: None,
        ts: j["ts"].as_f64(),
        te: None,
        fix: None,
        taper_issue: None,
        half: None,
        shape: j
            .get("shape")
            .filter(|s| !s.is_null())
            .map(|s| [String::new(), String::new(), String::new(), s["slant"].as_str().unwrap_or("").to_string()]),
        opt: None,
        stack_mark: j.get("stackMark").filter(|s| !s.is_null()).map(|_| StackMark { id: "s".into(), ty: String::new(), k: 0.0, n: 0.0 }),
        stack: j.get("stack").is_some_and(|s| !s.is_null()),
        host_tie: j.get("hostTie").filter(|s| !s.is_null()).map(|h| HostTie {
            host: h["host"].as_str().unwrap().to_string(),
            side: None,
            gap: None,
            start: None,
            end: None,
            dir: 1,
        }),
        keynote: None,
        joins: None,
    }
}
fn tie(j: &J) -> wh::Tie {
    wh::Tie {
        host: j["host"].as_str().unwrap().to_string(),
        side: j["side"].as_i64().unwrap() as i32,
        gap: f(&j["gap"]),
        start: f(&j["start"]),
        end: f(&j["end"]),
        dir: j["dir"].as_i64().unwrap() as i32,
    }
}
fn tie_json(t: &Option<wh::Tie>) -> J {
    match t {
        Some(t) => json!({ "host": t.host, "side": t.side, "gap": t.gap, "start": t.start, "end": t.end, "dir": t.dir }),
        None => J::Null,
    }
}
fn ok(v: J) -> J {
    json!({ "ok": v })
}

#[test]
fn the_pure_parts() {
    let d = load("wall_host_oracle.json");
    let c = &d["cases"];
    for e in c["tieFrom"].as_array().unwrap() {
        close(&ok(tie_json(&wh::tie_from(&wall(&e["host"]), &wall(&e["wall"])))), &e["out"], "tieFrom");
    }
    for e in c["placeFrom"].as_array().unwrap() {
        let got =
            wh::place_from(&wall(&e["host"]), &tie(&e["tie"]), f(&e["thickness"])).map_or(J::Null, |(a, b)| json!({ "a": a, "b": b }));
        close(&ok(got), &e["out"], "placeFrom");
    }
    for e in c["fullTie"].as_array().unwrap() {
        let stored = e["stored"].as_object().map(|s| HostTie {
            host: s["host"].as_str().unwrap().to_string(),
            side: s["side"].as_i64().map(|v| v as i32),
            gap: s["gap"].as_f64(),
            start: s["start"].as_f64(),
            end: s["end"].as_f64(),
            dir: s["dir"].as_i64().unwrap() as i32,
        });
        let host = e["host"].as_object().map(|_| wall(&e["host"]));
        let got = wh::full_tie(stored.as_ref(), host.as_ref(), &wall(&e["wall"]));
        close(&ok(tie_json(&got)), &e["out"], "fullTie");
    }
    for e in c["project"].as_array().unwrap() {
        let sources: Vec<wh::Source> = e["sources"]
            .as_array()
            .unwrap()
            .iter()
            .map(|o| wh::Source {
                guid: o["guid"].as_str().unwrap().to_string(),
                wall_guid: o["wallGuid"].as_str().unwrap().to_string(),
                offset: f(&o["offset"]),
                width: f(&o["width"]),
                sill: f(&o["sill"]),
                height: f(&o["height"]),
                head: o.get("head").cloned(),
            })
            .collect();
        let got: Vec<J> = wh::project_openings(&wall(&e["host"]), &wall(&e["wall"]), &sources)
            .into_iter()
            .map(|p| {
                let mut o = json!({ "of": p.of, "offset": p.offset, "width": p.width, "sill": p.sill, "height": p.height });
                if let (Some(h), Some(m)) = (p.head, o.as_object_mut()) {
                    m.insert("head".into(), h);
                }
                o
            })
            .collect();
        close(&ok(J::Array(got)), &e["out"], "project");
    }
    for e in c["check"].as_array().unwrap() {
        let walls: Vec<ModelWall> = e["walls"].as_array().unwrap().iter().map(wall).collect();
        let got = match wh::check_host(&walls, &wall(&e["wall"]), &wall(&e["host"])) {
            Ok(()) => json!({ "ok": null }),
            Err(er) => json!({ "threw": er.0 }),
        };
        close(&got, &e["out"], "check");
    }
    for e in c["face"].as_array().unwrap() {
        assert_eq!(wh::face_at(&wall(&e["host"]), v2(&e["p"])), e["out"].as_str().unwrap());
    }
    for e in c["hosted"].as_array().unwrap() {
        let walls: Vec<ModelWall> = e["walls"].as_array().unwrap().iter().map(wall).collect();
        let gs: Vec<String> = e["guids"].as_array().unwrap().iter().map(|g| g.as_str().unwrap().to_string()).collect();
        close(&json!(wh::hosted_of(&walls, &gs)), &e["out"], "hosted");
    }
}

#[test]
fn the_file() {
    let d = load("wall_host_oracle.json");
    let text = d["text"].as_str().unwrap();
    let _ = (edits, open);
    for op in d["ops"].as_array().unwrap() {
        let id = f(&op["id"]);
        let name = op["name"].as_str().unwrap().to_string();
        run_op(text.to_string(), op, |w: &mut W<'_>| {
            match name.as_str() {
                "writeTie" => wh::write_tie(w, id, &tie(&op["tie"]))?,
                "writeTie-twice" => {
                    wh::write_tie(w, id, &wh::Tie { host: "H".into(), side: 1, gap: 20.0, start: 1.0, end: 2.0, dir: 1 })?;
                    wh::write_tie(w, id, &wh::Tie { host: "H".into(), side: -1, gap: 5.0, start: 3.0, end: 4.0, dir: -1 })?;
                }
                "clearTie" => wh::clear_tie(w, id)?,
                "clearTie-after-write" => {
                    wh::write_tie(w, id, &wh::Tie { host: "H".into(), side: 1, gap: 20.0, start: 1.0, end: 2.0, dir: 1 })?;
                    wh::clear_tie(w, id)?;
                }
                "writeMarkOn" => wh::write_mark_on(w, id, "GUID-OF-SOURCE")?,
                "writeMarkOn-twice" => {
                    wh::write_mark_on(w, id, "a")?;
                    wh::write_mark_on(w, id, "b")?;
                }
                "readMark-after" => wh::write_mark_on(w, id, "SRC")?,
                "readMark-empty" => wh::write_mark_on(w, id, "")?,
                other => panic!("{other}"),
            }
            if name.starts_with("readMark") {
                return Ok(json!({ "mark": wh::read_mark(w, id)? }));
            }
            Ok(json!({ "ok": 1 }))
        });
    }
    for op in d["reads"].as_array().unwrap() {
        let id = f(&op["id"]);
        read_op(text.to_string(), op, |w: &mut W<'_>| Ok(json!(wh::read_mark(w, id)?)));
    }
}
