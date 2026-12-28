//! powerline/pack.js and powerline/landscape-obstacles.js (0.17.0) against the modules run under Node. Expected values
//! are the JavaScript's own:
//!   node pk_oracle.mjs > tests/data/powerline_pack_oracle.json
//! (packs written with odd names, licences and rules; packs, plain rule sets and plain libraries read, with wrong
//! versions and non-files; obstacles from a landscape with plants of unknown species, a species whose size is not a
//! number, hedges, beds, walls with stations; in metres and feet; with and without the rule for trees or walls).

mod oracle_util;
use cc_civil::powerline_obstacles as ob;
use cc_civil::powerline_pack as pk;
use oracle_util::assert_same;
use serde_json::{Value, json};
use std::collections::HashMap;

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/powerline_pack_oracle.json")).expect("oracle")
}
fn items() -> Value {
    json!([{"key":"t1","kind":"trench","name":"T","depth_m":1,"width_m":0.5,"cover_m":0.8},
        {"key":"c1","kind":"cable","name":"Cab","cores":3,"area_mm2":95,"voltage_kV":1,"diameter_mm":30,"r20_ohm_km":0.3,"ampacity_A":200,"category":"Under/LV"}])
}

#[test]
fn packs() {
    let o = oracle();
    let rules = cc_civil::powerline_model::example_rules("mild");
    let w1 = pk::write_pack(
        &json!({"name":" My pack ","region":"Fr\u{1}ance","description":"d","author":"a","license":"MIT","rules":rules,"items":items()}),
    );
    let item0 = items()[0].clone();
    let w3 = pk::write_pack(&json!({"name":5,"license":"bad license!","rules":{"cases":[{"id":"a"}]},"items":[item0]}));
    assert_same(&o["write"], &json!([w1, pk::write_pack(&Value::Null), w3, pk::write_pack(&json!({}))]), "write");
    let file = pk::write_pack(&json!({"name":"Pk","rules":rules,"items":items()}));
    let with = |k: &str, v: Value| {
        let mut f = file.clone();
        f[k] = v;
        f
    };
    let mut nov = file.clone();
    if let Some(m) = nov.as_object_mut() {
        m.remove("version");
    }
    let got = json!([
        pk::read_pack(&file),
        pk::read_pack(&with("version", json!(2))),
        pk::read_pack(&nov),
        pk::read_pack(&json!({"format":"cadcraft-line-pack","version":1})),
        pk::read_pack(&json!({"format":"cadcraft-line-rules","rules":rules})),
        pk::read_pack(&json!({"cases":[{"id":"q"}],"clearances":[{"id":"z"}]})),
        pk::read_pack(&json!({"format":"cadcraft-lines","version":1,"name":"Lib","description":"D","items":items()})),
        pk::read_pack(&json!({"format":"cadcraft-lines","version":3,"items":[{"kind":"x"}]})),
        pk::read_pack(&json!([])),
        pk::read_pack(&Value::Null),
        pk::read_pack(&json!("x")),
        pk::read_pack(&json!({})),
        pk::read_pack(&json!({"format":"cadcraft-line-pack","version":1,"library":{"format":"zz"},"rules":{"cases":[]}})),
    ]);
    assert_same(&o["read"], &got, "read");
}

#[test]
fn obstacles() {
    let o = oracle();
    let index: HashMap<String, Value> = [
        ("oak", json!({"key":"oak","botanical":"Quercus","names":{"en":"Oak"},"size":{"mature":{"h":20,"s":12}}})),
        ("box", json!({"key":"box","botanical":"Buxus","size":{"mature":{"h":1.2,"s":1}}})),
        ("nokey", json!({"botanical":"Nobody","size":{"mature":{"h":"x","s":2}}})),
        ("tall", json!({"key":"tall","names":{"en":""},"botanical":"","size":{"mature":{"h":30,"s":5}}})),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v))
    .collect();
    let ls = json!({"plants":[{"id":"l1","key":"oak","x":10,"y":10},{"id":"l2","key":"oak","x":20,"y":5,"z":104.5},{"id":"l3","key":"nope","x":1,"y":1},{"id":"l4","key":"oak","x":"a","y":1},{"key":"tall","x":50,"y":50},{"id":"l6","key":"box","x":1,"y":2}],
        "hedges":[{"id":"l7","key":"box","name":"","pts":[{"x":0,"y":0},{"x":30,"y":0}]},{"id":"l8","key":"box","name":"Hedge","pts":[{"x":0,"y":0}]},{"id":"l9","key":"oak","pts":[{"x":0,"y":1},{"x":5,"y":1},null]}],
        "beds":[{"id":"l10","name":"Bed","pts":[{"x":0,"y":0},{"x":10,"y":0},{"x":10,"y":10}],"mix":[{"key":"box"},{"key":"oak"},{"key":"zz"}]},{"id":"l11","pts":[{"x":0,"y":0},{"x":1,"y":0}],"mix":[{"key":"oak"}]},{"id":"l12","pts":[{"x":0,"y":0},{"x":10,"y":0},{"x":10,"y":10}],"mix":[{"key":"zz"}]}],
        "hardscape":[{"id":"l13","kind":"wall","name":"W","pts":[{"x":0,"y":0},{"x":10,"y":0}],"height":2.5,"top":110},{"id":"l14","kind":"wall","pts":[{"x":0,"y":0},{"x":10,"y":0}]},{"id":"l15","kind":"path","pts":[{"x":0,"y":0},{"x":1,"y":1}]},{"id":"l16","kind":"wall","pts":[{"x":0,"y":0}]}]});
    let gnd = |x: f64, y: f64| -> Option<f64> {
        let _ = y;
        if x > 40.0 { None } else { Some(100.0 + x * 0.1) }
    };
    let wl = |w: &Value| -> Value {
        if w["id"] == json!("l13") {
            json!({"stations":[{"x":0,"y":0,"ground":100,"top":103},{"x":5,"y":0,"ground":100,"top":105.5},{"top":"x"}]})
        } else {
            json!({"stations":null})
        }
    };
    let name_of = |sp: &Value| format!("N:{}", sp["key"].as_str().unwrap_or("undefined"));
    let empty: HashMap<String, Value> = HashMap::new();
    let mut got: Vec<Value> = Vec::new();
    for units in ["m", "ft"] {
        let base = |rules: &'static Value| ob::Opts {
            index: Some(&index),
            units,
            rules: Some(rules),
            ground_at: Some(&gnd),
            wall_layout: Some(&wl),
            name_of: None,
        };
        let r1: &'static Value = Box::leak(Box::new(json!({"lsTrees":"veg","lsWalls":"bld"})));
        let r2: &'static Value = Box::leak(Box::new(json!({"lsTrees":"veg","lsWalls":null})));
        let r3: &'static Value = Box::leak(Box::new(json!({"lsTrees":null,"lsWalls":"bld"})));
        let r4: &'static Value = Box::leak(Box::new(json!({})));
        let r5: &'static Value = Box::leak(Box::new(json!({"lsTrees":"v","lsWalls":"w"})));
        got.push(Value::Array(ob::landscape_obstacles(&ls, &base(r1))));
        got.push(Value::Array(ob::landscape_obstacles(&ls, &base(r2))));
        got.push(Value::Array(ob::landscape_obstacles(&ls, &base(r3))));
        got.push(Value::Array(ob::landscape_obstacles(&ls, &base(r4))));
        let mut named = base(r5);
        named.name_of = Some(&name_of);
        got.push(Value::Array(ob::landscape_obstacles(&ls, &named)));
        got.push(Value::Array(ob::landscape_obstacles(
            &ls,
            &ob::Opts { index: Some(&empty), units, rules: Some(r5), ..Default::default() },
        )));
        got.push(Value::Array(ob::landscape_obstacles(&Value::Null, &ob::Opts::default())));
        got.push(Value::Array(ob::landscape_obstacles(&json!("x"), &ob::Opts::default())));
        let r6: &'static Value = Box::leak(Box::new(json!({"lsTrees":"v"})));
        got.push(Value::Array(ob::landscape_obstacles(&json!({"plants":"x"}), &ob::Opts { rules: Some(r6), ..Default::default() })));
    }
    assert_same(&o["obs"], &Value::Array(got), "obs");
    assert_eq!(o["misc"], json!([ob::LS_LIMIT]));
}
