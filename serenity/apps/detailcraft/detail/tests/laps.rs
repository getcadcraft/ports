//! `laps(a, b)` (constructability.js, private: read through a copy that exports it) against the JS run under node. Oracle data:
//! tests/data/laps_oracle.json, made with `node --import ./reg.mjs o_laps.mjs laps_oracle.json`: 700 pairs of a plate or flat and a
//! plate, flat, I, angle, tube or channel section (square-on and turned frames; the second part's middle put at the exact touching
//! distance, within 2 mm either way, further off, and slid along the first), and two pairs without a frame. Expected values are what
//! the JS returned.

mod common;
use cc_detail::constructability::{LapPart, laps};
use common::{arr, n, v3};
use serde_json::Value;

fn part(p: &Value) -> Option<LapPart> {
    let f = p.get("frame").filter(|f| f.is_object())?;
    let pr = &p["profile"];
    let g = |k: &str| pr.get(k).map_or(f64::NAN, n);
    Some(LapPart {
        kind: pr["kind"].as_str().unwrap_or("").to_string(),
        t: g("t"),
        width: g("width"),
        depth: g("depth"),
        tw: g("tw"),
        o: v3(&f["o"]),
        x: v3(&f["x"]),
        u: v3(&f["u"]),
        v: v3(&f["v"]),
        length: n(&p["length"]),
        voff: p.get("voff").map_or(0.0, n),
    })
}

#[test]
fn parts_lie_face_on_face_as_the_js_says() {
    let cases = arr(&serde_json::from_str::<Value>(include_str!("data/laps_oracle.json")).unwrap_or(Value::Null));
    assert_eq!(cases.len(), 702);
    let mut yes = 0;
    for (i, c) in cases.iter().enumerate() {
        let got = match (part(&c["a"]), part(&c["b"])) {
            (Some(a), Some(b)) => laps(&a, &b),
            _ => false,
        };
        assert_eq!(got, c["r"] == Value::Bool(true), "case {i}");
        yes += usize::from(got);
    }
    assert_eq!(yes, 170);
}
