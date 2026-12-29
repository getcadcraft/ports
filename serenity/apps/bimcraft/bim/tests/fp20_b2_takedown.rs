//! load-takedown-read.js: expected values come from the JavaScript (BimCraft 0.17.0), recorded in
//! data/fp20_b2_takedown_oracle.json by:
//!   node tests/fp20_b2_takedown_oracle.mjs tests/data <scratch dir> <bimcraft-0.17.0 release folder>
mod common_e;
use std::collections::{HashMap, HashSet};

use cc_bim::draw::writer::W;
use cc_bim::load_takedown_read as t;
use common_e::{close, load, open, run_op};
use serde_json::{Value as J, json};

fn text_of(d: &J, name: &str) -> String {
    d["texts"][name].as_str().unwrap().to_string()
}
fn done(r: t::OpDone) -> J {
    json!({"id": r.id, "ids": r.ids})
}
fn nums(o: &[(String, f64)]) -> J {
    J::Object(o.iter().map(|(k, v)| (k.clone(), json!(v))).collect())
}
fn load_of(v: &J) -> t::Load {
    let member = v["member"].as_str().unwrap().to_string();
    if v["type"] == "udl" {
        t::Load::Udl { member, w: v["w"].as_f64().unwrap() }
    } else {
        t::Load::Point { member, p: v["P"].as_f64().unwrap(), a: v["a"].as_f64().unwrap() }
    }
}

#[test]
fn settings_read_back_as_the_javascript_reads_them() {
    let d = load("fp20_b2_takedown_oracle.json");
    for r in d["reads"].as_array().unwrap() {
        let mut api = open(text_of(&d, r["text"].as_str().unwrap()));
        let mut w = W::new(&mut api).unwrap();
        let s = t::read_takedown_settings(&mut w).unwrap();
        let got = json!({"live": nums(&s.live), "weights": nums(&s.weights), "put": s.put});
        close(&got, &r["result"], r["name"].as_str().unwrap());
    }
}

#[test]
fn the_write_ops_change_the_model_as_the_javascript_does() {
    let d = load("fp20_b2_takedown_oracle.json");
    let mut threw = 0;
    for op in d["ops"].as_array().unwrap() {
        let text = text_of(&d, op["text"].as_str().unwrap());
        threw += usize::from(op["threw"].is_string());
        let v = &op["value"];
        let val = v.as_f64().filter(|x| x.is_finite());
        match op["kind"].as_str().unwrap() {
            "use" => run_op(text, op, |w| t::set_use_load(w, op["use"].as_str().unwrap(), val).map(done)),
            "weight" => run_op(text, op, |w| t::set_weight(w, op["guid"].as_str().unwrap(), val).map(done)),
            "room" => run_op(text, op, |w| t::set_room_use(w, op["guid"].as_str().unwrap(), op["use"].as_str().unwrap()).map(done)),
            "rooms" => {
                let g: Vec<String> = op["guids"].as_array().unwrap().iter().map(|x| x.as_str().unwrap().to_string()).collect();
                run_op(text, op, |w| t::set_rooms_use(w, &g, op["use"].as_str().unwrap()).map(done))
            }
            "put" => {
                let put: Vec<t::PutEntry> = op["put"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|e| t::PutEntry { case: e["case"].clone(), load: load_of(&e["load"]) })
                    .collect();
                run_op(text, op, |w| t::write_put(w, op["analysis"].as_str().unwrap(), &put).map(done))
            }
            k => panic!("{k}"),
        }
    }
    assert!(threw >= 10 && d["ops"].as_array().unwrap().len() >= 100);
}

#[test]
fn frame_loads_are_planned_and_put_as_the_javascript_does() {
    let d = load("fp20_b2_takedown_oracle.json");
    let supports: Vec<t::Support> = d["supports"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| t::Support {
            id: s["id"].as_str().unwrap().into(),
            kind: s["kind"].as_str().unwrap().into(),
            self_: s["self"].as_f64().unwrap_or(f64::NAN),
        })
        .collect();
    let results: HashMap<String, (f64, f64)> = d["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| (r[0].as_str().unwrap().to_string(), (r[1]["dead"].as_f64().unwrap(), r[1]["live"].as_f64().unwrap())))
        .collect();
    let lengths: HashMap<String, f64> =
        d["lengths"].as_array().unwrap().iter().map(|r| (r[0].as_str().unwrap().to_string(), r[1].as_f64().unwrap())).collect();
    let mut planned_1 = vec![];
    for p in d["plans"].as_array().unwrap() {
        let from_top: HashSet<String> = p["fromTop"].as_array().unwrap().iter().map(|x| x.as_str().unwrap().to_string()).collect();
        let (loads, members) = t::plan_frame_loads(&results, &supports, &lengths, &from_top);
        let got: Vec<J> = loads.iter().map(|l| json!({"kind": l.kind, "load": l.load.json()})).collect();
        close(&J::Array(got), &p["result"]["loads"], "plan loads");
        assert_eq!(json!(members), p["result"]["members"]);
        if from_top.len() == 1 {
            planned_1 = loads;
        }
    }
    let names: HashMap<String, String> = [("dead", "Dead"), ("live", "Live")].iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
    let mut threw = 0;
    for p in d["puts"].as_array().unwrap() {
        let prev: Vec<J> = p["previous"].as_array().cloned().unwrap_or_default();
        let r = t::put_on_frame(&p["analysis"], &planned_1, &prev, &names);
        match (&r, p["threw"].as_str()) {
            (Ok(r), None) => {
                close(&r.settings, &p["result"]["settings"], "settings");
                let put: Vec<J> = r.put.iter().map(|e| json!({"case": e.case, "load": e.load.json()})).collect();
                close(&J::Array(put), &p["result"]["put"], "put");
            }
            (Err(_), Some(_)) => threw += 1,
            (a, b) => panic!("{a:?} vs {b:?} for {}", p["analysis"]),
        }
    }
    assert!(threw >= 1);
    assert!((t::k_pa(200.0, 2400.0) - 4.70717).abs() < 1e-4);
}
