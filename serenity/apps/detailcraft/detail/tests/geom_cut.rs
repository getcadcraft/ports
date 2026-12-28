//! geom.js `cutFace` and `faceCut` against the JS run under node. Oracle data: tests/data/geom_cut_oracle.json, made with
//! `node --import ./reg.mjs o_geom.mjs geom_cut_oracle.json` (o_geom.mjs imports app/geom.js of DetailCraft 0.17.0: nine member frames
//! (level, vertical, nearly vertical, random), plumb and skew cuts at both ends with and without setback, and faces moved a little off
//! the cuts they came from; every expected value is what the JS returned; "@undef" is the JS `undefined`, a square end).

mod common;
use cc_detail::geom::{CutFace, FaceCut, Frame, cut_face, face_cut};
use common::{arr, deq, n, v3};
use serde_json::{Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/geom_cut_oracle.json")).unwrap_or(Value::Null)
}
fn frame(f: &Value) -> Frame {
    Frame { o: v3(&f["o"]), x: v3(&f["x"]), u: v3(&f["u"]), v: v3(&f["v"]), len: n(&f["len"]) }
}

#[test]
fn faces_and_cuts() {
    let o = oracle();
    for r in arr(&o["cut"]) {
        let got = cut_face(&r["c"], &frame(&r["f"]), n(&r["w"]), n(&r["h"]), n(&r["x"]));
        deq(&json!(got.map(|c| json!({ "c": c.c, "ku": c.ku, "kv": c.kv }))), &r["r"], &format!("cutFace {}", r["c"]));
    }
    let (mut cuts, mut none, mut square) = (0, 0, 0);
    for r in arr(&o["face"]) {
        let face = CutFace { c: n(&r["F"]["c"]), ku: n(&r["F"]["ku"]), kv: n(&r["F"]["kv"]) };
        let got = face_cut(&face, r["end"].as_str().unwrap_or(""), &frame(&r["f"]), n(&r["w"]), n(&r["h"]), n(&r["x"]));
        let j = match got {
            FaceCut::No => {
                none += 1;
                Value::Null
            }
            FaceCut::Square => {
                square += 1;
                json!("@undef")
            }
            FaceCut::Cut(c) => {
                cuts += 1;
                c
            }
        };
        // JSON drops a member that is `undefined`: a square end is a record with no "r"
        let want = if r.get("r").is_none() { json!("@undef") } else { r["r"].clone() };
        deq(&j, &want, &format!("faceCut {}", r["F"]));
    }
    assert!(cuts > 200 && none > 200 && square > 20, "{cuts} {none} {square}");
}
