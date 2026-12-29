//! render-bim.js (BimCraft 0.17.0): bimSite, fixturesOf, bimLamps (with stripLampsOf) and bimIes. Expected values come from the JavaScript,
//! recorded in data/fp20_b2_lamps_oracle.json by:
//!   node tests/fp20_b2_lamps_oracle.mjs tests/data <scratch dir> <bimcraft-0.17.0 release folder>
mod common_e;
use std::collections::HashSet;

use cc_bim::render_bim_lamps as rl;
use cc_bim::wapi::P;
use common_e::{close, load, open};
use serde_json::{Value as J, json};

fn pj(p: &P) -> J {
    match p {
        P::Undef => J::Null,
        P::Null => J::Null,
        P::Bool(b) => json!(b),
        P::Num(n) => json!(n),
        P::Str(s) => json!(s.lossy()),
        P::Arr(_) | P::Obj => J::Null,
    }
}

#[test]
fn the_site_is_read_as_the_javascript_reads_it() {
    let d = load("fp20_b2_lamps_oracle.json");
    for s in d["sites"].as_array().unwrap() {
        let api = open(s["text"].as_str().unwrap().to_string());
        let got = rl::bim_site(&api).map_or(J::Null, |x| json!({"lat": x.lat, "lon": x.lon, "north": x.north}));
        close(&got, &s["result"], s["name"].as_str().unwrap());
    }
}

#[test]
fn the_fixtures_are_found_as_the_javascript_finds_them() {
    let d = load("fp20_b2_lamps_oracle.json");
    let mut total = 0;
    for f in d["fixtures"].as_array().unwrap() {
        let name = f["name"].as_str().unwrap();
        let api = open(d["variants"][name].as_str().unwrap().to_string());
        let got: Vec<J> = rl::fixtures_of(&api)
            .unwrap()
            .iter()
            .map(|x| {
                let own = x
                    .own
                    .as_ref()
                    .map_or(J::Null, |o| J::Object(o.iter().filter(|(_, v)| **v != P::Undef).map(|(k, v)| (k.clone(), pj(v))).collect()));
                json!([x.id, {"name": x.name, "own": own, "watts": x.watts}])
            })
            .collect();
        total += got.len();
        close(&J::Array(got), &f["result"], name);
    }
    assert!(total > 200);
}

struct View {
    hidden: HashSet<u64>,
    missing: HashSet<u64>,
    layer1: bool,
}
impl rl::LampView for View {
    fn layer_shown(&self, mi: u32) -> bool {
        mi == 0 || (mi == 1 && self.layer1)
    }
    fn solid(&self, key: f64) -> bool {
        !self.hidden.contains(&(key as u64))
    }
    fn key_bounds(&self, key: f64) -> Option<rl::Bounds> {
        if self.missing.contains(&(key as u64)) {
            return None;
        }
        let i = (key as u64 % 97) as f64;
        let k = (i % 7.0) * 0.4;
        Some(rl::Bounds {
            min: [i * 0.3 - 2.0, 1.0 + k, -i * 0.2],
            max: [i * 0.3 - 2.0 + 0.1 + (i % 5.0) * 0.8, 1.2 + k + 0.3, -i * 0.2 + 0.05 + (i % 3.0) * 0.7],
        })
    }
}
fn keys(v: &J) -> HashSet<u64> {
    v.as_array().unwrap().iter().map(|k| k.as_f64().unwrap() as u64).collect()
}

#[test]
fn the_lamps_are_made_as_the_javascript_makes_them() {
    let d = load("fp20_b2_lamps_oracle.json");
    let mut any = 0;
    for l in d["lamps"].as_array().unwrap() {
        let name = l["variant"].as_str().unwrap();
        let tag = format!("{name}/{}", l["mode"]);
        let text = d["variants"][name].as_str().unwrap().to_string();
        assert!(l["threw"].is_null(), "{tag}");
        let view = View { hidden: keys(&l["view"]["hidden"]), missing: keys(&l["view"]["missing"]), layer1: l["mode"] != "layer1-hidden" };
        let (mut a0, mut a1, mut a2) = (open(text.clone()), open(text.clone()), open(text));
        let mut models = [
            rl::LampModel { mi: 0, api: &mut a0, key_base: 0.0 },
            rl::LampModel { mi: 1, api: &mut a1, key_base: 100_000.0 },
            rl::LampModel { mi: 2, api: &mut a2, key_base: 0.0 },
        ];
        let got: Vec<J> = rl::bim_lamps(&view, &mut models).unwrap().iter().map(rl::Lamp::json).collect();
        any += got.len();
        close(&J::Array(got), &l["result"], &tag);
    }
    assert!(any > 400, "{any}");
}

#[test]
fn the_light_webs_are_read_as_the_javascript_reads_them() {
    let d = load("fp20_b2_lamps_oracle.json");
    let mut seen = 0;
    for r in d["ies"].as_array().unwrap() {
        let name = r["variant"].as_str().unwrap();
        let text = d["variants"][name].as_str().unwrap().to_string();
        let api = open(text);
        let cap = r["opts"]["cap"].as_u64().unwrap_or(32) as usize;
        let max = r["opts"]["maxText"].as_u64().unwrap_or(262_144) as usize;
        let got = rl::bim_ies(&[&api, &api], cap, max).unwrap();
        let obj: J = J::Object(got.iter().map(|(k, f, t)| (k.clone(), json!({"file": f, "text": t}))).collect());
        seen += got.len();
        close(&obj, &r["result"], &format!("{name} {}", r["opts"]));
    }
    assert!(seen > 50);
}
