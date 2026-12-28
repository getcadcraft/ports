//! fcf.rs (fcf.js; CadCraft 0.17.0) against the JavaScript. `tests/data/fcf_oracle.json` was made by running the reference
//! under node: `node fcf_oracle.mjs > cad-geom/tests/data/fcf_oracle.json` (the script calls each exported function on the inputs
//! recorded in the file; strings, models and entities are in the file itself).
mod h3common;
use cc_cad_geom::fcf::*;
use h3common::{obj, same};
use serde_json::{Value, json};

#[test]
fn fcf_against_javascript() {
    let cases: Vec<Value> = serde_json::from_str(include_str!("data/fcf_oracle.json")).unwrap();
    assert!(cases.len() > 200);
    for (n, c) in cases.iter().enumerate() {
        let name = c["name"].as_str().unwrap();
        let want = &c["out"];
        let got: Value = match name {
            "cellItems" => items_value(&cell_items(c["raw"].as_str().unwrap_or(""))),
            "parseFcf" => parse_fcf(c["s"].as_str().unwrap()).to_value(),
            "formatFcf" => json!(format_fcf(&FcfModel::from_value(&c["model"]))),
            "fcfSizes" => {
                let (h, gap) = fcf_sizes(&obj(&c["e"]));
                json!({"h": h, "gap": gap})
            }
            "fcfLayout" => layout_json(&fcf_layout(&obj(&c["e"]))),
            "fcfGeometry" => Value::Array(fcf_geometry(&obj(&c["e"])).into_iter().map(Value::Object).collect()),
            "fcfMirror" => {
                let which = c["which"].as_u64().unwrap();
                let p = move |x: f64, y: f64| match which {
                    0 => (-x + 10.0, y),
                    1 => (x, -y),
                    2 => (y, x),
                    _ => (-x, -y),
                };
                let (x, y, rot) = fcf_mirror(&obj(&c["e"]), p);
                json!({"x": x, "y": y, "rot": rot})
            }
            "fcfStyle" => Value::Object(fcf_style(&obj(&c["dim"]))),
            "leaderFrame" => Value::Object(leader_frame(&obj(&c["e"]), (c["end"]["x"].as_f64().unwrap(), c["end"]["y"].as_f64().unwrap()))),
            "fcfDstyle" => Value::Array(fcf_dstyle(&obj(&c["vars"]))),
            "joinLeaderFrames" => {
                let list: Vec<Value> = c["list"].as_array().unwrap().clone();
                Value::Array(join_leader_frames(&list, |l| (l["ex"].as_f64().unwrap(), l["ey"].as_f64().unwrap())))
            }
            other => panic!("unknown {other}"),
        };
        same(&got, want, &format!("#{n} {name}"));
    }
}

fn layout_json(l: &Layout) -> Value {
    json!({
        "w": l.w, "up": l.up, "down": l.down, "h": l.h, "gap": l.gap,
        "rows": l.rows.iter().map(|r| json!({"y": r.y, "cells": r.cells.iter().map(|c| json!({
            "x": c.x, "w": c.w, "items": items_value(&c.items), "first": items_value(&c.first), "rows": c.rows
        })).collect::<Vec<_>>()})).collect::<Vec<_>>()
    })
}

#[test]
fn symbols_and_limits() {
    assert_eq!(CHARACTERISTICS.len(), 14);
    assert_eq!(MAX_STRING, 2048);
    for l in SYMBOL_LETTERS {
        assert!(!figures(l).is_empty(), "{l}");
    }
}
