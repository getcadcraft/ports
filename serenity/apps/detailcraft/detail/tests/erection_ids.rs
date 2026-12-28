//! erection.js crane ids and box helpers against the JS run under node. Oracle data: tests/data/erection_ids_oracle.json, made with
//! `node --import ./reg.mjs o_erect.mjs erection_ids_oracle.json` (o_erect.mjs imports erection.js of DetailCraft 0.17.0 with its private `ownIds`,
//! `middleOf` and `topOf` exported; crane lists with equal ids, `cleanSetup` of hostile setups, boxes of rolled and turned parts).

use cc_detail::erection::{ErBox, clean_setup, free_crane_id, middle_of, own_ids, top_of};
use serde_json::Value;

fn arr(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn num(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
fn p3(v: &Value) -> [f64; 3] {
    [num(&v[0]), num(&v[1]), num(&v[2])]
}
fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * (1.0 + b.abs())
}
fn ids(v: &[Value]) -> Vec<String> {
    v.iter().map(|c| c["id"].as_str().unwrap_or("").to_string()).collect()
}

#[test]
fn cranes_have_ids_of_their_own() {
    let d: Value = serde_json::from_str(include_str!("data/erection_ids_oracle.json")).unwrap_or(Value::Null);
    assert_eq!(arr(&d["ids"]).len(), 8);
    for x in arr(&d["ids"]) {
        let l = arr(&x["l"]);
        assert_eq!(free_crane_id(&l), x["free"].as_str().unwrap_or(""), "{x}");
        assert_eq!(ids(&own_ids(l)), ids(&arr(&x["own"])), "{x}");
    }
    assert_eq!(arr(&d["clean"]).len(), 7);
    for x in arr(&d["clean"]) {
        let s = if x["s"].is_null() { None } else { Some(&x["s"]) };
        let got = clean_setup(s);
        assert_eq!(ids(&arr(&got["cranes"])), ids(&arr(&x["r"]["cranes"])), "{x}");
    }
}

#[test]
fn the_middle_and_the_top_of_boxes() {
    let d: Value = serde_json::from_str(include_str!("data/erection_ids_oracle.json")).unwrap_or(Value::Null);
    assert_eq!(arr(&d["mt"]).len(), 4);
    for x in arr(&d["mt"]) {
        let boxes: Vec<ErBox> = arr(&x["l"])
            .iter()
            .map(|b| ErBox {
                a: p3(&b["a"]),
                b: p3(&b["b"]),
                u: p3(&b["u"]),
                v: p3(&b["v"]),
                w: num(&b["w"]),
                d: num(&b["d"]),
                voff: num(&b["voff"]),
            })
            .collect();
        let m = middle_of(&boxes);
        assert!(m.iter().zip(p3(&x["mid"])).all(|(a, b)| close(*a, b)), "{x}");
        for (b, w) in boxes.iter().zip(arr(&x["tops"])) {
            assert!(close(top_of(b), num(&w)), "{x}");
        }
    }
}
