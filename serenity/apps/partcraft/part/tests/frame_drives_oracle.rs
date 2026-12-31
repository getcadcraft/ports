//! frame-drives.js (0.17.0) against the JS: `node tests/oracle_js/frame_drives.mjs <partcraft-0.17.0>/app > tests/data/frame_drives_oracle.json`.
//! The oracle runs without a catalog: a size part or a problem is its language key there, so Rust's is compared with `t(key, vars)`
//! (`weld.drive.size.*` is a 0.17.0 key, which `t` does not read yet, so it stays the key on both sides).

mod p1common;

use cc_part::frame_drives as fd;
use cc_part::i18n::{F, t};
use p1common::{report, same};
use serde_json::{Value, json};

const DATA: &str = include_str!("data/frame_drives_oracle.json");

fn num(v: &Value) -> f64 {
    match v {
        Value::String(s) if s == "NaN" => f64::NAN,
        Value::String(s) if s == "Inf" => f64::INFINITY,
        x => x.as_f64().unwrap_or(f64::NAN),
    }
}
fn drive(v: &Value) -> fd::Drive {
    let g = |k: &str| v.get(k).map_or(f64::NAN, num);
    fd::Drive {
        module: g("module"),
        teeth: g("teeth"),
        mate_teeth: g("mateTeeth"),
        pitch: g("pitch"),
        centre: g("centre"),
        width: g("width"),
    }
}
fn infos<'a>(root: &'a Value, k: &str) -> Option<&'a Value> {
    root["infos"].get(k).filter(|v| !v.is_null())
}

#[test]
fn frame_drives_against_js() {
    let root: Value = serde_json::from_str(DATA).unwrap();
    let mut bad = Vec::new();
    let mut unported = 0;
    same(&root["consts"]["wide"], &json!(fd::BELT_WIDE), "wide", &mut bad);
    let (b, g) = (&root["consts"]["belt"], &root["consts"]["gear"]);
    same(
        &json!([b["teeth"], b["mateTeeth"], b["pitch"], b["centre"]]),
        &json!([fd::BELT_START.teeth, fd::BELT_START.mate_teeth, fd::BELT_START.pitch, fd::BELT_START.centre]),
        "belt start",
        &mut bad,
    );
    same(
        &json!([g["module"], g["teeth"], g["mateTeeth"], g["width"]]),
        &json!([fd::GEAR_START.module, fd::GEAR_START.teeth, fd::GEAR_START.mate_teeth, fd::GEAR_START.width]),
        "gear start",
        &mut bad,
    );
    let empty = json!({});
    for (i, c) in root["faces"].as_array().unwrap().iter().enumerate() {
        let info = infos(&root, c["k"].as_str().unwrap()).unwrap_or(&empty);
        same(
            &c["r"]["r"],
            &Value::Array(fd::face_list(info, c["i"].as_u64().unwrap() as usize)),
            &format!("faces[{i}] {} {}", c["k"], c["i"]),
            &mut bad,
        );
    }
    for (i, c) in root["reach"].as_array().unwrap().iter().enumerate() {
        let r = fd::drive_reach(c["kind"].as_str().unwrap(), &drive(&c["n"]));
        same(&c["r"]["r"], &r.to_json(), &format!("reach[{i}] {} {}", c["kind"], c["n"]), &mut bad);
    }
    for (i, c) in root["longest"].as_array().unwrap().iter().enumerate() {
        let info = infos(&root, c["k"].as_str().unwrap()).unwrap_or(&empty);
        let got = fd::longest_centre(info, c["i"].as_u64().unwrap() as usize, num(&c["d"]), c["r2"].as_f64().unwrap_or(0.0));
        same(&c["r"]["r"], &cc_part::jv::num(got), &format!("longest[{i}]"), &mut bad);
    }
    for (i, c) in root["whole"].as_array().unwrap().iter().enumerate() {
        let got = fd::whole_centre(num(&c["t1"]), num(&c["t2"]), num(&c["p"]), c["w"].as_f64().unwrap_or(fd::BELT_START.centre));
        same(&c["r"]["r"], &cc_part::jv::num(got), &format!("whole[{i}] {} {} {} {}", c["t1"], c["t2"], c["p"], c["w"]), &mut bad);
    }
    for (i, c) in root["cover"].as_array().unwrap().iter().enumerate() {
        let info = infos(&root, c["k"].as_str().unwrap()).unwrap();
        let (mi, fi) = (c["i"].as_u64().unwrap() as usize, c["fi"].as_u64().unwrap() as usize);
        let face = &info["drive"]["faces"][mi][fi];
        let got = fd::cover_at(info, mi, face, num(&c["from"]), num(&c["to"]));
        same(&c["r"]["r"], &json!(got), &format!("cover[{i}] {} {mi} {fi} {} {}", c["k"], c["from"], c["to"]), &mut bad);
    }
    let reaches = [
        None,
        Some(fd::Reach { centre: 100.0, r1: 20.0, r2: 20.0 }),
        Some(fd::Reach { centre: 250.0, r1: 10.0, r2: 10.0 }),
        Some(fd::Reach { centre: 60.0, r1: 8.0, r2: 12.0 }),
        Some(fd::Reach { centre: 300.0, r1: 0.0, r2: 0.0 }),
    ];
    for (i, c) in root["spot"].as_array().unwrap().iter().enumerate() {
        let info = infos(&root, c["k"].as_str().unwrap()).unwrap_or(&empty);
        let reach = reaches[c["ri"].as_u64().unwrap() as usize];
        let got = fd::drive_spot(info, c["i"].as_u64().unwrap() as usize, num(&c["d"]), c["dir"].as_str().unwrap(), reach.as_ref());
        same(&c["r"]["r"], &got, &format!("spot[{i}] {} {} {} {} {}", c["k"], c["i"], c["dir"], c["d"], c["ri"]), &mut bad);
    }
    for (i, c) in root["belt"].as_array().unwrap().iter().enumerate() {
        match fd::new_belt_drive(&c["s"], &drive(&c["n"])) {
            Ok(got) => same(&c["r"]["r"], &got, &format!("belt[{i}]"), &mut bad),
            Err(e) if e.0.contains("pulley") => unported += 1, // hardware.rs does not hold the pulley's starting values
            Err(e) => bad.push(format!("belt[{i}]: {}", e.0)),
        }
    }
    for (i, c) in root["gearPair"].as_array().unwrap().iter().enumerate() {
        same(&c["r"]["r"], &fd::new_gear_pair(&c["s"], &drive(&c["n"])), &format!("gearPair[{i}]"), &mut bad);
    }
    for (i, c) in root["problem"].as_array().unwrap().iter().enumerate() {
        match fd::drive_problem(c["kind"].as_str().unwrap(), &c["props"]) {
            Ok(got) => {
                let key = if c["kind"] == "gear" { &c["key"] } else { &c["hp"] };
                let want = match key.as_array() {
                    None => String::new(),
                    Some(k) => {
                        let vars: Vec<(&str, F)> = k
                            .get(1)
                            .and_then(Value::as_object)
                            .map(|o| {
                                o.iter()
                                    .map(|(n, v)| (n.as_str(), v.as_f64().map_or_else(|| F::S(v.as_str().unwrap_or("").to_string()), F::N)))
                                    .collect()
                            })
                            .unwrap_or_default();
                        t(k[0].as_str().unwrap(), &vars)
                    }
                };
                same(&json!(want), &json!(got), &format!("problem[{i}] {}", c["kind"]), &mut bad);
            }
            Err(e) if e.0.contains("pulley") || e.0.contains("Pulley") => unported += 1,
            Err(e) => bad.push(format!("problem[{i}]: {}", e.0)),
        }
    }
    for (i, c) in root["size"].as_array().unwrap().iter().enumerate() {
        same(&c["r"]["r"], &json!(fd::drive_size_text(&json!({"size": c["s"]}))), &format!("size[{i}] {}", c["s"]), &mut bad);
    }
    eprintln!("frame_drives: {unported} belt cases left to the JS (the pulley kind is not in hardware.rs)");
    report("frame_drives", &bad);
}
