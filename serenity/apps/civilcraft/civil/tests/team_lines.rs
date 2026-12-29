//! team-lines.js (0.17.0): `cleanShared`, `toGeometry`, `fromGeometry` and a `createTeamLines` session over a scripted stand-in
//! `request`, against the module run under Node. Expected values are the JavaScript's own:
//!   node.sh tl_oracle.mjs > tests/data/team_lines_oracle.json
//! The session records every request the client made; they must be the same calls with the same bodies. Where the JS throws
//! a TypeError on a malformed reply (`threw` in the oracle), the Rust answers `{ ok: false, code: "invalid" }` and makes the
//! same requests.

mod oracle_util;
use cc_civil::geo::P3;
use cc_civil::team_lines as tl;
use oracle_util::assert_same;
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/team_lines_oracle.json")).expect("oracle")
}
fn feature(f: &Value, shared: Option<Value>) -> tl::TeamFeature {
    let pts = f["pts"].as_array().cloned().unwrap_or_default();
    tl::TeamFeature {
        name: f["name"].as_str().unwrap_or("").to_string(),
        pts: pts
            .iter()
            .map(|p| P3 { x: p["x"].as_f64().unwrap_or(0.0), y: p["y"].as_f64().unwrap_or(0.0), z: p["z"].as_f64().unwrap_or(0.0) })
            .collect(),
        bulges: pts.iter().map(|p| p["b"].as_f64().unwrap_or(0.0)).collect(),
        closed: f["closed"].as_bool().unwrap_or(false),
        shared,
    }
}
fn pts_j(p: &[P3]) -> Value {
    Value::Array(p.iter().map(|p| json!({"x": p.x, "y": p.y, "z": p.z})).collect())
}

#[test]
fn shared_geometry_and_chords() {
    let o = oracle();
    for (s, want) in o["shareds"].as_array().expect("s").iter().zip(o["clean"].as_array().expect("c")) {
        let got = tl::clean_shared(if s.is_null() { None } else { Some(s) });
        assert_same(want, &got.unwrap_or(Value::Null), &format!("cleanShared {s}"));
    }
    for g in o["geom"].as_array().expect("geom") {
        let f = feature(&o["feats"][g["k"].as_str().unwrap_or("")], None);
        let units = g["u"].as_str().unwrap_or("ft");
        let (geometry, chords) = tl::to_geometry(&f, units);
        assert_same(&g["g"]["geometry"], &geometry, &format!("toGeometry {} {}", g["k"], g["u"]));
        assert_eq!(g["g"]["chords"].as_bool(), Some(chords), "chords {}", g["k"]);
    }
    let geos = o["geos"].as_array().expect("geos");
    let mut k = 0;
    for geo in geos {
        for units in ["ft", "m", "ft"] {
            // the third round is the JS default (units omitted = feet)
            let got = tl::from_geometry(if geo.is_null() { None } else { Some(geo) }, units);
            let want = &o["from"][k];
            k += 1;
            let got = got.map_or(Value::Null, |(p, c)| json!({"pts": pts_j(&p), "closed": c}));
            assert_same(want, &got, &format!("fromGeometry {geo} {units}"));
        }
    }
}

struct Replay {
    queue: Rc<RefCell<VecDeque<Value>>>,
    calls: Rc<RefCell<Vec<Value>>>,
}
impl tl::Transport for Replay {
    fn request(&mut self, r: &tl::Request) -> Result<tl::Response, tl::TransportError> {
        let body = r.body.as_ref().map_or(Value::Null, |b| serde_json::from_slice(b).expect("json body"));
        self.calls.borrow_mut().push(json!({"method": r.method, "path": r.path, "body": body, "contentType": r.content_type}));
        let x = self.queue.borrow_mut().pop_front().unwrap_or_else(|| json!({"status": 599, "json": null}));
        if let Some(t) = x.get("throw") {
            return Err(tl::TransportError {
                code: t["code"].as_str().map(str::to_string),
                message: t["message"].as_str().unwrap_or("").to_string(),
            });
        }
        let json = if x["badjson"].as_bool() == Some(true) { None } else { Some(x["json"].clone()) };
        Ok(tl::Response { status: u16::try_from(x["status"].as_u64().unwrap_or(0)).unwrap_or(0), json })
    }
}

#[test]
fn sessions_make_the_same_requests_and_answers() {
    let o = oracle();
    for s in o["sessions"].as_array().expect("sessions") {
        let name = s["name"].as_str().unwrap_or("");
        let queue = Rc::new(RefCell::new(s["responses"].as_array().cloned().unwrap_or_default().into_iter().collect::<VecDeque<_>>()));
        let calls = Rc::new(RefCell::new(Vec::new()));
        let units = s["units"].as_str().unwrap_or("ft").to_string();
        let mut t = tl::TeamLines::new(
            Some(Replay { queue: queue.clone(), calls: calls.clone() }),
            s["drawing"].as_str().unwrap_or(""),
            Box::new(move || units.clone()),
        );
        assert_eq!(t.drawing(), s["drawingId"].as_str().unwrap_or(""), "{name}: drawing");
        assert!(t.available());
        for (i, step) in s["steps"].as_array().expect("steps").iter().enumerate() {
            let op = step[0].as_str().unwrap_or("");
            let before = calls.borrow().len();
            let f = |step: &Value| {
                feature(&o["feats"][step[1].as_str().unwrap_or("")], if step[2].is_null() { None } else { Some(step[2].clone()) })
            };
            let got = match op {
                "context" => t.context(),
                "list" => t.list(),
                "place" => t.place(step[1].as_str().unwrap_or("")),
                "share" => t.share(&f(step)),
                "push" => t.push(&f(step)),
                "pull" => t.pull(&f(step)),
                "stop" => t.stop(&f(step)),
                other => panic!("op {other}"),
            };
            let want = &s["results"][i];
            if want["r"].get("threw").is_some() {
                assert_eq!(got["ok"], false, "{name} step {i} ({op}): the JS throws");
            } else {
                assert_same(&want["r"], &got, &format!("{name} step {i} ({op})"));
            }
            let made: Vec<Value> = calls.borrow()[before..].to_vec();
            assert_same(&want["calls"], &Value::Array(made), &format!("{name} step {i} ({op}) requests"));
        }
    }
}

#[test]
fn no_request_function_is_offline() {
    let id = "0a1b2c3d-1111-4222-8333-444455556666";
    let mut t: tl::TeamLines<Replay> = tl::TeamLines::new(None, id, Box::new(|| "ft".into()));
    assert!(!t.available());
    let r = t.context();
    assert_eq!(r["code"], "offline");
    assert_eq!(r["message"], "Not signed in here.");
}
