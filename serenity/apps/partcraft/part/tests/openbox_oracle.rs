//! openbox.js (0.17.0) against the JS: `node tests/openbox_oracle.mjs <partcraft-0.17.0>/app <manifold-3d>/manifold.js > tests/data/openbox_oracle.json`.
//! The solids were built under node on the real manifold-3d wasm and are compared by volume, triangle and vertex counts, bounds and surface area.

mod p1common;

use cc_manifold::Manifold;
use cc_part::jv;
use cc_part::openbox as o;
use p1common::{report, same, solid_summary};
use serde_json::{Value, json};

const DATA: &str = include_str!("data/openbox_oracle.json");

fn un(v: &Value) -> Value {
    match v {
        Value::String(t) if t == "NaN" => jv::num(f64::NAN),
        Value::String(t) if t == "Inf" => jv::num(f64::INFINITY),
        Value::String(t) if t == "-Inf" => jv::num(f64::NEG_INFINITY),
        Value::Array(a) => Value::Array(a.iter().map(un).collect()),
        Value::Object(m) => Value::Object(m.iter().map(|(k, x)| (k.clone(), un(x))).collect()),
        other => other.clone(),
    }
}
fn nf(f: &Value, k: &str) -> f64 {
    jv::n(f, k)
}

/// The hollow rectangle box the oracle gave as `plain`.
fn plain(f: &Value) -> Manifold {
    let (l, w, h, wall, bottom) = (nf(f, "length"), nf(f, "width"), nf(f, "height"), nf(f, "wall"), nf(f, "bottom"));
    Manifold::cube([l, w, h], false)
        .translate([-l / 2.0, -w / 2.0, 0.0])
        .subtract(&Manifold::cube([l - 2.0 * wall, w - 2.0 * wall, h], false).translate([-l / 2.0 + wall, -w / 2.0 + wall, bottom]))
}

#[test]
fn openbox_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let mut bad = Vec::new();
    let c = &root["consts"];
    same(&c["BOX_OUTLINES"], &json!(o::BOX_OUTLINES), "BOX_OUTLINES", &mut bad);
    same(&c["BOX_WALLS"], &json!(o::BOX_WALLS), "BOX_WALLS", &mut bad);
    same(&c["BOX_NUMBERS"], &json!(o::BOX_NUMBERS), "BOX_NUMBERS", &mut bad);
    for w in o::BOX_WALLS {
        same(&c["BOX_WALL_TURN"][w], &json!(o::box_wall_turn(w)), &format!("BOX_WALL_TURN.{w}"), &mut bad);
    }
    for (k, v) in [
        ("LABEL_SIDE", o::LABEL_SIDE),
        ("LABEL_LIP", o::LABEL_LIP),
        ("LABEL_FACE", o::LABEL_FACE),
        ("LABEL_PLAY", o::LABEL_PLAY),
        ("LABEL_PLAY_T", o::LABEL_PLAY_T),
    ] {
        same(&c[k], &json!(v), k, &mut bad);
    }
    for k in ["round", "label", "grip"] {
        same(&c["BOX_DEFAULTS"][k], &o::box_defaults(k), &format!("BOX_DEFAULTS.{k}"), &mut bad);
    }
    let feats = root["feats"].as_array().expect("feats");
    let mut done = 0;
    for (n, c) in root["calls"].as_array().expect("calls").iter().enumerate() {
        if c["out"].get("threw").is_some() {
            continue;
        }
        let f = un(&feats[c["i"].as_u64().unwrap_or(0) as usize]);
        let arg = c["arg"].as_str().unwrap_or("");
        let name = c["fn"].as_str().unwrap_or("");
        let got = match name {
            "openboxExtrasProblem" => o::openbox_extras_problem(&f).unwrap_or(Value::Null),
            "labelGeometry" => o::label_geometry(&f).to_json(),
            "labelVolume" => json!(jv::num(o::label_volume(&f))),
            "notchGeometry" => {
                let (r, area) = o::notch_geometry(&f);
                json!({"r": jv::num(r), "area": jv::num(area)})
            }
            "cupArea" => json!(jv::num(o::cup_area(&f))),
            "openboxWalls" => Value::Array(o::openbox_walls(&f)),
            "notchMax" => json!(jv::num(o::notch_max(&f, arg))),
            "wallFace" => o::wall_face(&f, arg).to_json(),
            "openboxShows" => json!(o::openbox_shows(&f, arg)),
            other => {
                bad.push(format!("call {n}: unknown function {other}"));
                continue;
            }
        };
        done += 1;
        same(&c["out"], &got, &format!("#{n} {name} {arg} {f}"), &mut bad);
    }
    assert!(done > 1000, "only {done} calls compared");
    let mut solids = 0;
    for s in root["solids"].as_array().expect("solids") {
        if s["out"].get("threw").is_some() {
            continue;
        }
        let f = un(&s["f"]);
        let res = s["res"].as_u64().unwrap_or(8) as usize;
        let p = if o::is_round(&f) { None } else { Some(plain(&f)) };
        match o::openbox_extras_solid(&f, p, res) {
            Ok(m) => {
                solids += 1;
                same(&s["out"], &solid_summary(&m), &format!("solid res {res} {f}"), &mut bad);
            }
            Err(e) => bad.push(format!("solid {f}: {e}")),
        }
    }
    assert!(solids >= 40, "only {solids} solids compared");
    for r in root["read"].as_array().expect("read") {
        let mut out = json!({});
        let res: Result<(), String> =
            o::read_openbox_extras(&r["f"], &mut out, &mut |ok| if ok { Ok(()) } else { Err("bad".to_string()) }, &|v| {
                v.as_f64().is_some_and(|x| x.is_finite() && (0.0..1000.0).contains(&x))
            });
        same(&r["out"], &out, &format!("readOpenboxExtras {}", r["f"]), &mut bad);
        if r["err"].is_null() != res.is_ok() {
            bad.push(format!("readOpenboxExtras {}: JS threw {} but Rust gave {:?}", r["f"], r["err"], res));
        }
    }
    report("openbox", &bad);
}
