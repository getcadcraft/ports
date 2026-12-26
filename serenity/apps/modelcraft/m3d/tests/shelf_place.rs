//! JS-oracle tests for `cc_m3d::shelf_place` (shapes-shelf-place.js and shapes-shelf-touch.js at modelcraft-v0.16.0,
//! Node): the size handles of every recipe the 0.14 port has, `handlePoint`, `middleRate`, `sizeFromDrag` (snap, rate,
//! limits), `localDrag` (a scaled and a degenerate matrix), `meshSig`, `keepMiddle`, the stored switch and the
//! press-and-hold touch rule on seven event scripts.
//! Oracle: `node place.mjs > data/shelf_place_oracle.json` (run in the sandbox).

mod m4common;
use cc_m3d::mesh_ws::Bounds;
use cc_m3d::shapesextra::MineStorage;
use cc_m3d::shelf_place::*;
use m4common::{oracle, same, sizes};
use serde_json::{Value, json};
use std::collections::HashMap;

const ORACLE: &str = include_str!("data/shelf_place_oracle.json");

fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn f(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
fn v3(v: &Value) -> [f64; 3] {
    [f(&v[0]), f(&v[1]), f(&v[2])]
}
fn bounds(v: &Value) -> Option<Bounds> {
    if v.is_null() { None } else { Some(Bounds { min: v3(&v["min"]), max: v3(&v["max"]) }) }
}
fn opt(x: Option<f64>) -> Value {
    x.map_or(Value::Null, |v| json!(v))
}

#[test]
fn handles_middle_and_drag() {
    let o = oracle(ORACLE);
    for r in list(&o["handles"]) {
        let id = r[0].as_str().unwrap_or("");
        let hs: Vec<Value> = handle_sizes(id).iter().map(|h| json!([h.k, h.dir.to_string(), h.half, h.min, h.max])).collect();
        if id == "nope" {
            assert!(hs.is_empty());
            continue;
        }
        same(&Value::Array(hs), &r[1], &format!("handles {id}"));
    }
    for r in list(&o["middle"]) {
        let (id, k) = (r[0].as_str().unwrap_or(""), r[1].as_str().unwrap_or(""));
        let d: HashMap<String, f64> = sizes(&r[2]);
        let pt = handle_point(id, &d, k).map(|p| json!(p.to_vec())).unwrap_or(Value::Null);
        same(&pt, &r[3], &format!("point {id}.{k}"));
        let hs = handle_sizes(id);
        let h = hs.iter().find(|h| h.k == k);
        let (mn, mx) = h.map_or((0.0, 0.0), |h| (h.min, h.max));
        let mut hi = d.clone();
        hi.insert(k.to_string(), mx);
        let mut lo = d.clone();
        lo.insert(k.to_string(), mn);
        same(&opt(middle_rate(id, &d, k)), &r[4], &format!("rate {id}.{k}"));
        same(&opt(middle_rate(id, &hi, k)), &r[5], &format!("rate max {id}.{k}"));
        same(&opt(middle_rate(id, &lo, k)), &r[6], &format!("rate min {id}.{k}"));
    }
    for r in list(&o["drag"]) {
        let (id, k) = (r[0].as_str().unwrap_or(""), r[1].as_str().unwrap_or(""));
        let d = cc_m3d::shapeshelf::default_sizes(id).unwrap_or_default();
        let rate = r[4].as_f64();
        let got = size_from_drag(id, k, &d, v3(&r[2]), f(&r[3]), rate);
        same(&opt(got), &r[5], &format!("drag {id}.{k}"));
    }
}

#[test]
fn sig_local_keep_store() {
    let o = oracle(ORACLE);
    for r in list(&o["sig"]) {
        let b = bounds(&r[0]);
        assert_eq!(json!(mesh_sig(8, 6, b.as_ref())), r[1]);
    }
    for r in list(&o["local"]) {
        let m: Vec<f64> = list(&r[0]).iter().map(f).collect();
        let mut mm = [0.0; 16];
        mm.copy_from_slice(&m);
        same(&json!(local_drag([1.0, 2.0, 3.0], &mm).to_vec()), &r[1], "local");
    }
    for r in list(&o["keep"]) {
        let (a, b) = (bounds(&r[0][0]), bounds(&r[0][1]));
        let l = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 1.0, 2.0, 3.0, 1.0];
        let got = keep_middle_of(&l, middle_of_bounds(a.as_ref()), middle_of_bounds(b.as_ref()));
        same(&json!(got.to_vec()), &r[1], "keep");
        same(&json!(middle_of_bounds(a.as_ref()).to_vec()), &r[2], "middle");
    }
    #[derive(Default)]
    struct St {
        m: HashMap<String, String>,
        fail: bool,
    }
    impl MineStorage for St {
        fn get_item(&self, k: &str) -> Option<String> {
            self.m.get(k).cloned()
        }
        fn set_item(&mut self, k: &str, v: &str) -> bool {
            if self.fail {
                return false;
            }
            self.m.insert(k.into(), v.into());
            true
        }
    }
    let mut s = St::default();
    let got = vec![
        load_from_middle(&s),
        save_from_middle(&mut s, true),
        load_from_middle(&s),
        save_from_middle(&mut s, false),
        load_from_middle(&s),
        {
            s.fail = true;
            save_from_middle(&mut s, true)
        },
    ];
    assert_eq!(json!(got), o["store"]);
}

#[test]
fn touch_rule() {
    for r in list(&oracle(ORACLE)["touch"]) {
        let hold = r[0]["holdMs"].as_f64().unwrap_or(250.0);
        let slop = r[0]["slop"].as_f64().unwrap_or(10.0);
        let mut t = TouchDrag::new(hold, slop);
        let mut got: Vec<Value> = Vec::new();
        for ev in list(&r[1]) {
            let (kind, a, b, c) = (ev[0].as_str().unwrap_or(""), f(&ev[1]), f(&ev[2]), f(&ev[3]));
            let w = match kind {
                "down" => t.down(a, b, c).word().to_string(),
                "move" => t.mv(a, b, c).word().to_string(),
                "up" => t.up(a, b, c).word().to_string(),
                "arm" => t.arm(a).to_string(),
                _ => t.cancel().word().to_string(),
            };
            got.push(if kind == "arm" { json!(w == "true") } else { json!(w) });
        }
        got.push(json!(match t.state {
            TouchState::Idle => "idle",
            TouchState::Holding => "holding",
            TouchState::Armed => "armed",
            TouchState::Done => "done",
        }));
        assert_eq!(Value::Array(got), r[2], "{:?}", r[1]);
    }
}
