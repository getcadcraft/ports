//! cpu-raster.js (0.17.0) against the JS run under node. Oracle data: tests/data/cpu_raster_oracle.json, made with
//! `JSAPP=<0.17.0 app folder> node cr.mjs > cpu_raster_oracle.json`: twelve small scenes (depth, sides and flip, light and vertex colours, opacity,
//! near-plane clipping, section planes, lines in three modes, points, stencil operations, hostile input) drawn by `rasterizeNow`, and `stencilPass` /
//! `stencilDo` (not exported by the JS; run from a copy of the file with an export line added). Every expected byte is what the JS drew.

use std::collections::HashMap;

use cc_geom::cpu_raster::{Buffers, Geometry, Item, Job, Kind, Mode, Stencil, rasterize, rasterize_now, stencil_do, stencil_pass};
use serde_json::Value;

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/cpu_raster_oracle.json")).unwrap_or(Value::Null)
}
fn num(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
fn arr(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn nums<const N: usize>(v: &Value, d: f64) -> [f64; N] {
    let mut o = [d; N];
    for (i, x) in arr(v).iter().enumerate() {
        if let Some(s) = o.get_mut(i) {
            *s = num(x);
        }
    }
    o
}
fn f32s(v: &Value) -> Vec<f32> {
    arr(v).iter().map(|x| num(x) as f32).collect()
}
fn flag(v: &Value) -> bool {
    v.as_bool().unwrap_or(false)
}
fn item(i: &Value) -> Item {
    let mode = match i["mode"].as_str() {
        Some("strip") => Mode::Strip,
        Some("loop") => Mode::Loop,
        _ => Mode::Soup,
    };
    let kind = match i["kind"].as_str() {
        Some("line") => Kind::Line,
        Some("point") => Kind::Point,
        _ => Kind::Tri,
    };
    let stencil = i["stencil"].as_object().map(|s| {
        let n = |k: &str| s.get(k).and_then(Value::as_i64).unwrap_or(0);
        Stencil { func: n("func"), ref_: n("ref"), mask: n("mask"), fail: n("fail"), zfail: n("zfail"), zpass: n("zpass") }
    });
    Item {
        g: i["g"].as_str().unwrap_or("").to_string(),
        kind,
        mode,
        mv: nums(&i["mv"], 0.0),
        model: nums(&i["model"], 0.0),
        planes: arr(&i["planes"]).iter().map(|p| nums::<4>(p, 0.0)).collect(),
        any: flag(&i["any"]),
        start: i["start"].as_u64().unwrap_or(0) as usize,
        count: i["count"].as_u64().map(|c| c as usize),
        color: nums(&i["color"], 0.0),
        opacity: num(&i["opacity"]),
        vc: flag(&i["vc"]),
        lit: flag(&i["lit"]),
        side: i["side"].as_u64().unwrap_or(0) as u8,
        flip: flag(&i["flip"]),
        width: num(&i["width"]),
        depth_test: flag(&i["depthTest"]),
        depth_write: flag(&i["depthWrite"]),
        color_write: flag(&i["colorWrite"]),
        stencil,
        clear_stencil: flag(&i["clearStencil"]),
        clear_stencil_before: flag(&i["clearStencilBefore"]),
    }
}

#[test]
fn scenes_match_the_js_byte_for_byte() {
    let o = oracle();
    let scenes = arr(&o["scenes"]);
    assert_eq!(scenes.len(), 12);
    for s in &scenes {
        let name = s["name"].as_str().unwrap_or("?");
        let j = &s["job"];
        let job = Job {
            w: j["w"].as_u64().unwrap_or(0) as usize,
            h: j["h"].as_u64().unwrap_or(0) as usize,
            clear: nums(&j["clear"], 0.0),
            proj: nums(&j["proj"], 0.0),
            items: arr(&j["items"]).iter().map(item).collect(),
        };
        let geoms: HashMap<String, Geometry> = s["geoms"]
            .as_object()
            .map(|m| {
                m.iter()
                    .map(|(k, g)| {
                        let index = g["index"].as_array().map(|a| a.iter().map(|x| x.as_u64().unwrap_or(0) as u32).collect());
                        let color = if g["color"].is_null() { None } else { Some(f32s(&g["color"])) };
                        (k.clone(), Geometry { pos: f32s(&g["pos"]), index, color })
                    })
                    .collect()
            })
            .unwrap_or_default();
        let mut buf = Buffers::default();
        let (w, h) = rasterize_now(&job, &geoms, &mut buf);
        assert_eq!((w, h), (job.w, job.h), "{name}");
        let want: Vec<u8> = arr(&s["data"]).iter().map(|x| x.as_u64().unwrap_or(0) as u8).collect();
        assert_eq!(buf.data.len(), want.len(), "{name}: size");
        let bad: Vec<usize> = buf.data.iter().zip(&want).enumerate().filter(|(_, (a, b))| a != b).map(|(i, _)| i).take(8).collect();
        assert!(bad.is_empty(), "{name}: bytes differ at {bad:?}");
        // the slice callback fires every `step` primitives and leaves the picture as it was
        let mut calls = 0usize;
        let mut again = Buffers::default();
        rasterize(&job, &geoms, &mut again, Some(1), &mut |_| calls += 1);
        assert_eq!(again.data, buf.data, "{name}: stepped run");
        assert!(calls > 0 || name == "hostile", "{name}: slices");
    }
}

#[test]
fn stencil_functions_match_the_js() {
    let o = oracle();
    for c in arr(&o["stencilPass"]) {
        let (f, r, v) = (c["f"].as_i64().unwrap_or(0), c["r"].as_i64().unwrap_or(0), c["v"].as_i64().unwrap_or(0));
        assert_eq!(Value::Bool(stencil_pass(f, r, v)), c["out"], "stencilPass {f} {r} {v}");
    }
    for c in arr(&o["stencilDo"]) {
        let (op, r, v) = (c["op"].as_i64().unwrap_or(0), c["r"].as_i64().unwrap_or(0), c["v"].as_i64().unwrap_or(0));
        assert_eq!(stencil_do(op, r, v), c["out"].as_i64().unwrap_or(-999), "stencilDo {op} {r} {v}");
    }
}
