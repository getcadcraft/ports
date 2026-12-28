//! rc/placed.js against the JS run under node. Oracle data: tests/data/rc_placed_oracle.json, made with
//! `node --import ./reg.mjs o_placed.mjs rc_placed_oracle.json` (o_placed.mjs imports app/rc/placed.js and elements.js (beamFrame,
//! columnFrame) of DetailCraft 0.17.0; 17 random beams and columns (seeded) with one or two dapped ends and corbels on any faces,
//! over-deep and over-long dap sizes, two design codes; every expected value is what the JS returned).

mod common;
use cc_detail::rc::placed as pl;
use cc_detail::rc::v3::V3;
use cc_detail::rebar::{Bar, bar};
use common::{arr, deq, n};
use serde_json::{Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/rc_placed_oracle.json")).unwrap_or(Value::Null)
}
fn bars(name: &str) -> Option<Bar> {
    bar(name).cloned()
}
struct Rec(Vec<Value>);
impl pl::Sink for Rec {
    fn add(&mut self, role: &str, b: &Bar, shape: &str, pts: &[V3], rc: f64) {
        self.0.push(json!({ "role": role, "bn": b.name, "shape": shape, "pts": pts, "rc": rc }));
    }
}

#[test]
fn hosted_faces_limits() {
    let o = oracle();
    for r in arr(&o["hosted"]) {
        deq(&pl::hosted(&r["rec"], &r["el"], r["kind"].as_str().unwrap_or("")), &r["r"], "hosted");
    }
    for r in arr(&o["faces"]) {
        let fc = n(&r["face"]);
        assert!(common::close(pl::face_width(&r["col"], fc), n(&r["w"])));
        assert!(common::close(pl::face_depth(&r["col"], fc), n(&r["d"])));
        let f = pl::face_frame(&r["col"], fc, &r["G"]);
        deq(&json!({ "n": f.n, "s": f.s, "o": f.o, "half": f.half, "width": f.width }), &r["f"], "face frame");
    }
    for r in arr(&o["limits"]) {
        let got = pl::dap_limits(&r["el"], &r["placed"], n(&r["L"]), n(&r["cover"]), n(&r["db"]));
        let j: Vec<Value> = got.iter().map(|g| g.map_or(Value::Null, |g| json!({ "x": g.x, "face": g.face, "dn": g.dn }))).collect();
        deq(&json!(j), &r["r"], "limits");
    }
}

#[test]
fn body_and_bars() {
    let o = oracle();
    let (mut with_issues, mut solids) = (0, 0);
    for r in arr(&o["body"]) {
        let got = pl::placed_body(&r["el"], &r["placed"], &r["F"]);
        if let Some(g) = &got {
            if !arr(&g["issues"]).is_empty() {
                with_issues += 1;
            }
            solids += arr(&g["solids"]).len();
        }
        deq(&json!(got), &r["r"], "body");
    }
    assert!(with_issues > 5 && solids > 40, "{with_issues} {solids}");
    let mut groups = 0;
    for r in arr(&o["bars"]) {
        let s = json!({ "code": if r["k"] == 0 { "aci" } else { "ec2" } });
        let mut sink = Rec(vec![]);
        let ctx = pl::Ctx { bars: &bars, settings: &s };
        pl::placed_bars(&r["el"], &r["placed"], &mut sink, &ctx, &r["F"]).unwrap_or_default();
        groups += sink.0.len();
        deq(&Value::Array(sink.0), &r["r"], &format!("bars {}", r["el"]["kind"]));
    }
    assert!(groups > 300, "{groups}");
}

#[test]
fn seats() {
    let o = oracle();
    let mut tied = 0;
    for r in arr(&o["seat"]) {
        let s = pl::seat_of(&r["beam"], &r["F"], &r["dap"], &r["column"], &r["G"], &r["corbel"]);
        if s.tied {
            tied += 1;
        }
        deq(
            &json!({ "tied": s.tied, "along": s.along, "across": s.across, "dz": s.dz, "overhang": s.overhang, "narrow": s.narrow, "at": s.at }),
            &r["r"],
            "seat",
        );
    }
    assert_eq!(tied, 11);
}
