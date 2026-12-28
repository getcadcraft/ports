//! `rotateAxisXf`, `handPoints`, `movedHand`, `curveThrough`, `coneOver` and `plantMoves` (transform.js) against the JS run under
//! node. Oracle data: tests/data/transform_hand_oracle.json, made with `node --import ./reg.mjs o_xf.mjs transform_hand_oracle.json`
//! (o_xf.mjs imports transform.js of DetailCraft 0.17.0, and through a copy that exports them (expose.mjs) the private
//! `curveThrough`, `coneOver` and `plantMoves`): fifteen axes (plumb, tilted, hostile), six placed bars through six transforms,
//! curves through the transforms and frames, six countersinks, and seven member selections on a rack and a platform through eleven
//! transforms. Every expected value is what the JS returned.

mod common;
use cc_detail::geom::frame;
use cc_detail::store::State;
use cc_detail::transform::{apply_pt, cone_over, curve_through, hand_points, moved_hand, plant_moves, rotate_axis_xf, xf_of};
use common::{arr, deq, v3};
use serde_json::{Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/transform_hand_oracle.json")).unwrap_or(Value::Null)
}
fn xf(spec: &[Value]) -> cc_detail::transform::Xf {
    xf_of(&json!({ "kind": spec[0], "args": spec[1] })).expect("xf")
}

#[test]
fn axes_and_hands() {
    let o = oracle();
    let (mut ok, mut refused) = (0, 0);
    for r in arr(&o["axis"]) {
        let got = rotate_axis_xf(&arr(&r["p1"]), &arr(&r["p2"]), Some(&r["deg"]));
        match (&got, r["r"].get("threw")) {
            (Ok(x), None) => {
                deq(&x.j(), &r["r"], &format!("{} {} {}", r["p1"], r["p2"], r["deg"]));
                ok += 1;
            }
            (Err(e), Some(w)) => {
                assert_eq!(e, w.as_str().unwrap_or(""), "{} {}", r["p1"], r["p2"]);
                refused += 1;
            }
            _ => panic!("{} {} {}: {got:?} vs {}", r["p1"], r["p2"], r["deg"], r["r"]),
        }
    }
    assert_eq!((ok, refused), (10, 5));
    for r in arr(&o["hand"]) {
        deq(&hand_points(&r["b"]), &r["r"], "handPoints");
    }
    let mut n = 0;
    for r in arr(&o["moved"]) {
        let x = xf(&arr(&json!([r["xf"][0], r["xf"][1]])));
        match (moved_hand(&r["b"], &x), r["r"].get("threw")) {
            (Ok(g), None) => deq(&g, &r["r"], &format!("{} {}", r["b"]["id"], r["xf"])),
            (Err(_), Some(_)) => {}
            (g, _) => panic!("{} {}: {g:?} vs {}", r["b"]["id"], r["xf"], r["r"]),
        }
        n += 1;
    }
    assert_eq!(n, 36);
}

#[test]
fn curves_cones_plants() {
    let o = oracle();
    for r in arr(&o["curve"]) {
        let x = xf(&arr(&json!([r["x"][0], r["x"][1]])));
        let (s, e) = (v3(&r["s"]), v3(&r["e"]));
        let f = frame(s, e, common::n(&r["rot"]));
        let nf = frame(apply_pt(&x, s), apply_pt(&x, e), common::n(&r["r2"]));
        deq(&curve_through(&r["c"], &f, &x, &nf), &r["r"], &format!("{} {} {}", r["c"], r["x"], r["r2"]));
    }
    for r in arr(&o["cone"]) {
        let mut h = r["h"].clone();
        cone_over(&mut h);
        deq(&h, &r["r"], "coneOver");
    }
    let state = State::from_value(o["state"].clone());
    let (mut whole, mut loose) = (0, 0);
    for r in arr(&o["plant"]) {
        let refs: Vec<Value> = arr(&r["ids"]).iter().map(|id| json!({ "kind": "member", "id": id })).collect();
        let x = xf(&arr(&json!([r["xf"][0], r["xf"][1]])));
        let got = plant_moves(&state, &refs, &x);
        deq(&got, &r["r"], &format!("{} {}", r["ids"], r["xf"]));
        whole += got["whole"].as_array().map_or(0, Vec::len);
        loose += got["loose"].as_array().map_or(0, Vec::len);
    }
    assert!(whole >= 30 && loose >= 30, "{whole} {loose}");
}
