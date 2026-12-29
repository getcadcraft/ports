//! loose-joints.js `looseJoints` against the JS run under node. Oracle data: tests/data/recognize_oracle.json, made with
//! `DC_APP=<DetailCraft 0.17.0 app folder> node --import ./reg.mjs o_recog.mjs recognize_oracle.json` (o_recog.mjs imports model.js, build.js, marks.js,
//! loose-joints.js and recognize.js of DetailCraft 0.17.0: beams on a column through plates welded to it with loose bolts, anchor rods, a bolt far
//! off, a frame of every kind of connection taken apart into plates, holes and bolts, and that frame with one thing changed).

use cc_detail::build::build;
use cc_detail::loose_joints::loose_joints;
use cc_detail::marks::mark_parts;
use cc_detail::model::read_model_json;
use serde_json::Value;

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * (1.0 + b.abs())
}
fn num(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
fn cases() -> Vec<Value> {
    serde_json::from_str::<Value>(include_str!("data/recognize_oracle.json")).ok().and_then(|v| v.as_array().cloned()).unwrap_or_default()
}

#[test]
fn loose_bolts_make_joints_as_the_js_makes_them() {
    let all = cases();
    assert_eq!(all.len(), 12);
    let (mut joints, mut bolts) = (0, 0);
    for c in &all {
        let name = c["name"].as_str().unwrap_or("");
        let (state, _) = read_model_json(c["text"].as_str().unwrap_or("")).expect("read");
        let b = build(&state).expect("build");
        let marks = mark_parts(&b, 1.0, false);
        let got = loose_joints(&b, &marks);
        let want = c["joints"].as_array().cloned().unwrap_or_default();
        assert_eq!(got.len(), want.len(), "{name}: joints");
        for (g, w) in got.iter().zip(&want) {
            assert_eq!(g.id, w["id"].as_str().unwrap_or(""), "{name}");
            let ids = |l: &[usize]| l.iter().map(|&i| b.parts[i].id.clone()).collect::<Vec<_>>();
            let wl = |k: &str| {
                w[k].as_array().map(|a| a.iter().map(|x| x.as_str().unwrap_or("").to_string()).collect::<Vec<_>>()).unwrap_or_default()
            };
            assert_eq!(ids(&g.parts), wl("parts"), "{name}: parts");
            assert_eq!(ids(&g.plates), wl("plates"), "{name}: plates");
            let wb = w["bolts"].as_array().cloned().unwrap_or_default();
            assert_eq!(g.bolts.len(), wb.len(), "{name}: bolts");
            for (x, y) in g.bolts.iter().zip(&wb) {
                assert_eq!(x.loose.as_deref().unwrap_or(""), y["loose"].as_str().unwrap_or(""), "{name}");
                assert!(close(x.grip, num(&y["grip"])), "{name}: grip {} {}", x.grip, y["grip"]);
                assert!(close(x.d, num(&y["d"])) && close(x.length, num(&y["length"])), "{name}");
                for k in 0..3 {
                    assert!(close(x.head[k], num(&y["head"][k])), "{name}: head");
                }
            }
            bolts += g.bolts.len();
        }
        joints += got.len();
    }
    assert!(joints >= 40 && bolts >= 100, "{joints} {bolts}");
}
