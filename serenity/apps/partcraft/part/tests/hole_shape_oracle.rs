//! hole-shape.js (0.17.0) against the JS: `node tests/oracle_js/hole_shape.mjs <partcraft-0.17.0>/app > tests/data/hole_shape_oracle.json`.
//! (`readHoleShape` is `readers::read_hole_shape`, covered by the readDesign oracle.)

mod p1common;

use cc_part::hole_shape as h;
use p1common::{report, same};
use serde_json::{Value, json};

const DATA: &str = include_str!("data/hole_shape_oracle.json");

fn v3(v: &Value) -> [f64; 3] {
    let a = v.as_array().unwrap();
    [a[0].as_f64().unwrap(), a[1].as_f64().unwrap(), a[2].as_f64().unwrap()]
}
fn shape(v: &Value) -> h::ShapeAt {
    let shape = match v["shape"].as_str().unwrap() {
        "round" => "round",
        "teardrop" => "teardrop",
        _ => "flatroof",
    };
    h::ShapeAt { shape, why: "", point: v["point"].as_f64().unwrap(), tip: v["tip"].as_f64().unwrap() }
}

#[test]
fn hole_shape_against_js() {
    let root: Value = serde_json::from_str(DATA).unwrap();
    let mut bad = Vec::new();
    let k = &root["consts"];
    same(&k["up"], &json!(h::PRINT_UP), "up", &mut bad);
    same(&k["shapes"], &json!(h::HOLE_SHAPES), "shapes", &mut bad);
    same(
        &json!([k["tip"], k["min"], k["max"], k["upto"]]),
        &json!([h::ROOF_TIP, h::ROOF_MIN, h::ROOF_MAX, h::ROUND_UP_TO]),
        "limits",
        &mut bad,
    );
    for (i, c) in root["uses"].as_array().unwrap().iter().enumerate() {
        same(&c["r"]["r"], &json!(h::uses_hole_shape(&c["part"])), &format!("uses[{i}]"), &mut bad);
    }
    for (i, c) in root["problem"].as_array().unwrap().iter().enumerate() {
        let got = h::hole_shape_problem(&c["f"]).map_or(Value::Null, |k| json!([k]));
        same(&c["r"]["r"], &got, &format!("problem[{i}] {}", c["f"]), &mut bad);
    }
    for (i, c) in root["at"].as_array().unwrap().iter().enumerate() {
        let fr = &c["frame"];
        let frame = h::AxisFrame { n: v3(&fr["n"]), x: v3(&fr["x"]), y: v3(&fr["y"]) };
        let d = c.get("dArg").map(|d| d.as_f64());
        let want = &c["r"]["r"];
        let got = h::hole_shape_at(&c["f"], &frame, d.flatten()).to_json();
        same(want, &got, &format!("at[{i}] {} frame {}", c["f"], c["i"]), &mut bad);
    }
    for (i, c) in root["outline"].as_array().unwrap().iter().enumerate() {
        let got = h::hole_outline(&shape(&c["s"]), c["d"].as_f64().unwrap(), c["n"].as_f64().unwrap_or(64.0));
        same(
            &c["r"]["r"],
            &json!({"poly": got.poly, "flats": got.flats, "reach": got.reach}),
            &format!("outline[{i}] {} {} {}", c["s"], c["d"], c["n"]),
            &mut bad,
        );
    }
    for (i, c) in root["area"].as_array().unwrap().iter().enumerate() {
        same(&c["r"]["r"], &json!(h::hole_shape_area(&shape(&c["s"]), c["d"].as_f64().unwrap())), &format!("area[{i}]"), &mut bad);
    }
    report("hole_shape", &bad);
}
