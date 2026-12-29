//! wallmount.js (0.17.0) against the JS: `node tests/wallmount_oracle.mjs <partcraft-0.17.0>/app > tests/data/wallmount_oracle.json`.
//! The oracle lists features and, for each call, the feature's index and the JS answer. The `boardpanel` kind is asked without and with a `holeOf` (`wallmountProblemBoard`).

mod p1common;

use cc_part::jv;
use cc_part::slotback;
use cc_part::wallmount as w;
use p1common::{report, same};
use serde_json::{Value, json};

const DATA: &str = include_str!("data/wallmount_oracle.json");

fn un(v: &Value) -> Value {
    match v {
        Value::String(s) if s == "NaN" => jv::num(f64::NAN),
        Value::String(s) if s == "Inf" => jv::num(f64::INFINITY),
        Value::String(s) if s == "-Inf" => jv::num(f64::NEG_INFINITY),
        Value::Array(a) => Value::Array(a.iter().map(un).collect()),
        Value::Object(o) => Value::Object(o.iter().map(|(k, x)| (k.clone(), un(x))).collect()),
        other => other.clone(),
    }
}
fn strs(v: &Value) -> Vec<String> {
    jv::arr(Some(v)).iter().map(|x| x.as_str().unwrap_or("").to_string()).collect()
}

#[test]
fn wallmount_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let mut bad = Vec::new();
    // the tables
    let c = &root["consts"];
    let eq = |name: &str, want: &Value, got: Value, bad: &mut Vec<String>| same(want, &got, name, bad);
    eq("KINDS", &c["WALLMOUNT_KINDS"], json!(w::WALLMOUNT_KINDS), &mut bad);
    eq("SLOT_MAX", &c["SLOT_MAX"], json!(w::SLOT_MAX), &mut bad);
    eq("CLEAT_SIDES", &c["CLEAT_SIDES"], json!(w::CLEAT_SIDES), &mut bad);
    eq("ZIP_STYLES", &c["ZIP_STYLES"], json!(w::ZIP_STYLES), &mut bad);
    eq("BEVEL", &c["BEVEL_MIN"], json!(w::BEVEL_MIN), &mut bad);
    eq("BEVEL", &c["BEVEL_MAX"], json!(w::BEVEL_MAX), &mut bad);
    eq("PEG_STYLES", &c["PEG_STYLES"], json!(w::PEG_STYLES), &mut bad);
    eq("PEG_MIN_D", &c["PEG_MIN_D"], json!(w::PEG_MIN_D), &mut bad);
    eq("WIRE_MIN_WALL", &c["WIRE_MIN_WALL"], json!(w::WIRE_MIN_WALL), &mut bad);
    eq("PEG_MAX_COLUMNS", &c["PEG_MAX_COLUMNS"], json!(w::PEG_MAX_COLUMNS), &mut bad);
    eq("JOIN_FOR", &c["JOIN_FOR"], json!(w::JOIN_FOR), &mut bad);
    eq("JOIN_STYLES", &c["JOIN_STYLES"], json!(w::JOIN_STYLES), &mut bad);
    eq("JOIN_MIN_WALL", &c["JOIN_MIN_WALL"], json!(w::JOIN_MIN_WALL), &mut bad);
    eq("JOIN_MAX_ROWS", &c["JOIN_MAX_ROWS"], json!(w::JOIN_MAX_ROWS), &mut bad);
    eq("JOIN_PEG_SHARE", &c["JOIN_PEG_SHARE"], json!(w::JOIN_PEG_SHARE), &mut bad);
    eq("JOIN_LEAD_IN", &c["JOIN_LEAD_IN"], json!(w::JOIN_LEAD_IN), &mut bad);
    eq("JOIN_SLOT_DEFAULTS", &c["JOIN_SLOT_DEFAULTS"], w::join_slot_defaults(), &mut bad);
    eq("SLOT_BOARD_DEFAULTS", &c["SLOT_BOARD_DEFAULTS"], w::slot_board_defaults(), &mut bad);
    eq("TONGUE_DEFAULTS", &c["TONGUE_DEFAULTS"], w::tongue_defaults(), &mut bad);
    eq("LOCK_DEFAULTS", &c["LOCK_DEFAULTS"], w::lock_defaults(), &mut bad);
    eq("TURN_DIRS", &c["TURN_DIRS"], json!(w::TURN_DIRS), &mut bad);
    eq("PEG_MAX_ROWS", &c["PEG_MAX_ROWS"], json!(w::PEG_MAX_ROWS), &mut bad);
    eq("PLACE_KINDS", &c["PLACE_KINDS"], json!(w::PLACE_KINDS.map(|x| x.to_string())), &mut bad);
    eq("NUMBERS", &c["WALLMOUNT_NUMBERS"], json!(w::wallmount_numbers()), &mut bad);
    // the English table (JS object: key -> text)
    let en: Vec<(&str, &str)> = w::PEG_PLACE_EN.iter().chain(w::PEG_PLACE_EN_MORE.iter()).copied().collect();
    let want_en = c["PEG_PLACE_EN"].as_object().expect("PEG_PLACE_EN");
    if want_en.len() != en.len() {
        bad.push(format!("PEG_PLACE_EN: {} entries in the JS, {} in Rust", want_en.len(), en.len()));
    }
    for (k, t) in &en {
        if want_en.get(*k).and_then(Value::as_str) != Some(t) {
            bad.push(format!("PEG_PLACE_EN[{k}] differs"));
        }
    }
    for k in strs(&c["WALLMOUNT_KINDS"]) {
        let f = &root["fields"][&k];
        let got = w::wallmount_fields(&k).map(|l| json!(l)).unwrap_or(Value::Null);
        same(&f["fields"], &got, &format!("fields.{k}"), &mut bad);
        same(&f["defaults"], &w::wallmount_defaults(&k).unwrap_or(Value::Null), &format!("defaults.{k}"), &mut bad);
    }
    // tidyPlaces
    for t in root["tidy"].as_array().expect("tidy") {
        if t["out"].get("threw").is_some() {
            continue;
        }
        let a = t["args"].as_array().expect("args");
        let num = |i: usize| a[i].as_f64();
        let was = if a[3].is_null() { None } else { num(3) };
        let got = w::tidy_places(a[0].as_str().map(|_| &a[0]), num(1).unwrap_or(0.0), num(2).unwrap_or(0.0), was);
        same(&t["out"], &json!(got), &format!("tidy{}", t["args"]), &mut bad);
    }
    // the calls
    let feats = root["feats"].as_array().expect("feats");
    let mut done = 0;
    for (n, c) in root["calls"].as_array().expect("calls").iter().enumerate() {
        if c["out"].get("threw").is_some() {
            continue;
        }
        let f = un(&feats[c["i"].as_u64().unwrap_or(0) as usize]);
        let name = c["fn"].as_str().unwrap_or("");
        let arg = &c["arg"];
        let got: Value = match name {
            "wallmountProblem" => w::wallmount_problem(&f, false).unwrap_or(Value::Null),
            "wallmountProblemBoard" => w::wallmount_problem(&f, true).unwrap_or(Value::Null),
            "wallmountVolume" => json!(jv::num(w::wallmount_volume(&f, arg.as_f64().unwrap_or(f64::NAN)))),
            "wallmountOps" => json!(w::wallmount_ops(&f)),
            "wallmountShows" => json!(w::wallmount_shows(&f, arg.as_str().unwrap_or(""))),
            "pegGeometry" => w::peg_geometry(&f),
            "lockGeometry" => w::lock_geometry(&f),
            "tongueGeometry" => w::tongue_geometry(&f),
            "wireGeometry" => w::wire_geometry(&f),
            "joinPlateGeometry" => w::join_plate_geometry(&f),
            "joinSlotGeometry" => w::join_slot_geometry(&f),
            "joinClipGeometry" => w::join_clip_geometry(&f),
            "cleatGeometry" => w::cleat_geometry(&f),
            "zipGeometry" => w::zip_geometry(&f),
            "keyholeGeometry" => w::keyhole_value(&slotback::keyhole_geometry(&f)),
            "placesOf" => w::places_of(&f).value(),
            "pegPlaceList" => {
                json!(w::peg_place_list(&f, arg.as_f64().unwrap_or(f64::NAN)).iter().map(w::Place::value).collect::<Vec<_>>())
            }
            "pegLocked" => json!(w::peg_locked(&f)),
            other => {
                bad.push(format!("call {n}: unknown function {other}"));
                continue;
            }
        };
        done += 1;
        same(&c["out"], &got, &format!("#{n} {name} {}", f), &mut bad);
    }
    assert!(done > 3000, "only {done} calls compared");
    report("wallmount", &bad);
}
