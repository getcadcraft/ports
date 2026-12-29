//! landscape/hardscape.js (0.17.0) against the module run under Node, with `meanGround` and `planeZ` (grade.js), `offsetLine` and
//! `inside` (planting.js) and `cleanLink` (links.js):
//!   node hs_oracle.mjs > tests/data/hardscape_oracle.json
//! (hostile and clean lists in feet and metres; paving, wall, ramp, steps and path layouts on a rolling surface, a flat one and
//! none; wall patches; IFC elements; quantities; paths cut by roads). Long arrays in the expected values are summarised in both
//! the JS and here: count, first, last and the sum of every number in them.

mod oracle_util;
use cc_civil::geo::P2;
use cc_civil::hardscape as hs;
use cc_civil::js::JsMath;
use oracle_util::assert_same;
use serde_json::{Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/hardscape_oracle.json")).expect("oracle")
}
fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn leaf(v: &Value) -> f64 {
    match v {
        Value::Number(n) => n.as_f64().filter(|x| x.is_finite()).unwrap_or(0.0),
        Value::Array(a) => a.iter().map(leaf).sum(),
        Value::Object(o) => o.values().map(leaf).sum(),
        _ => 0.0,
    }
}
fn sm(v: &Value) -> Value {
    match v {
        Value::Array(a) if a.len() > 12 => json!({ "n": a.len(), "first": sm(&a[0]), "last": sm(&a[a.len() - 1]), "sum": leaf(v) }),
        Value::Array(a) => Value::Array(a.iter().map(sm).collect()),
        Value::Object(o) => Value::Object(o.iter().map(|(k, x)| (k.clone(), sm(x))).collect()),
        // the JS file has `null` where a number is not finite
        Value::String(s) if s == "$Inf" || s == "$-Inf" || s == "$NaN" => Value::Null,
        x => x.clone(),
    }
}
fn hill(x: f64, y: f64) -> Option<f64> {
    if !(-50.0..=500.0).contains(&x) { None } else { Some(100.0 + 0.05 * x + 0.02 * y + 0.3 * (x / 7.0).jsin()) }
}
fn flat(_x: f64, _y: f64) -> Option<f64> {
    Some(50.0)
}
fn pts(v: &Value) -> Vec<P2> {
    list(v).iter().map(|p| P2 { x: p["x"].as_f64().unwrap_or(0.0), y: p["y"].as_f64().unwrap_or(0.0) }).collect()
}
fn pv(v: &[P2]) -> Value {
    Value::Array(v.iter().map(|p| json!({ "x": p.x, "y": p.y })).collect())
}

type Surf<'a> = Option<&'a dyn Fn(f64, f64) -> Option<f64>>;

#[test]
fn clean_and_defaults() {
    let o = oracle();
    let raw = o["in"]["raw"].clone();
    let got = json!({
        "ft": hs::clean_hardscape(Some(&raw), "ft"), "m": hs::clean_hardscape(Some(&raw), "m"),
        "notList": [hs::clean_hardscape(None, "ft"), hs::clean_hardscape(Some(&json!("x")), "ft"), hs::clean_hardscape(Some(&json!({})), "m")],
    });
    assert_same(&sm(&o["clean"]), &sm(&got), "clean");
    assert_same(&o["defaults"], &json!([hs::hard_defaults("ft"), hs::hard_defaults("m")]), "defaults");
    let links: Vec<Value> = list(&o["in"]["links"]).iter().map(|l| hs::clean_link(Some(l)).unwrap_or(Value::Null)).collect();
    let want: Vec<Value> = list(&o["links"]).iter().flat_map(list).collect();
    assert_same(&json!(want), &json!(links), "links");
}

#[test]
fn layouts() {
    let o = oracle();
    let raw = o["in"]["raw"].clone();
    let sets = [(hs::clean_hardscape(Some(&raw), "ft"), "ft"), (hs::clean_hardscape(Some(&raw), "m"), "m")];
    let surfs: [(&str, Surf); 3] = [("hill", Some(&hill)), ("flat", Some(&flat)), ("none", None)];
    let (mut paving, mut wall, mut ramp, mut steps, mut strip, mut patch, mut elements, mut qty) =
        (vec![], vec![], vec![], vec![], vec![], vec![], vec![], vec![]);
    for (_, s) in surfs {
        for (c, u) in &sets {
            let of = |k: &str| -> Vec<&Value> { c.iter().filter(|h| h["kind"] == json!(k)).collect() };
            paving.push(json!(of("paving").iter().map(|p| hs::paving_surface(p, s).to_json()).collect::<Vec<_>>()));
            wall.push(json!(of("wall").iter().map(|w| hs::wall_layout(w, s, u).to_json()).collect::<Vec<_>>()));
            ramp.push(json!(of("ramp").iter().map(|r| hs::ramp_layout(r, s, u)).collect::<Vec<_>>()));
            steps.push(json!(of("steps").iter().map(|r| hs::steps_layout(r, s, u)).collect::<Vec<_>>()));
            strip.push(json!(of("path").iter().map(|p| hs::path_strip(p, s, None).to_json()).collect::<Vec<_>>()));
            patch.push(json!(of("wall").iter().map(|w| hs::wall_patch(w, s, u)).collect::<Vec<_>>()));
            let ls = json!({ "hardscape": c });
            elements.push(json!(hs::hard_elements(Some(&ls), s, u)));
            qty.push(json!(hs::hard_quantities(Some(&ls), s, u)));
        }
    }
    elements.push(json!(hs::hard_elements(None, Some(&hill), "ft")));
    elements.push(json!(hs::hard_quantities(None, Some(&hill), "ft")));
    for (name, got) in [
        ("paving", paving),
        ("wall", wall),
        ("ramp", ramp),
        ("steps", steps),
        ("strip", strip),
        ("patch", patch),
        ("elements", elements),
        ("qty", qty),
    ] {
        assert_same(&sm(&o[name]), &sm(&Value::Array(got)), name);
    }
}

#[test]
fn walls_roads_helpers() {
    let o = oracle();
    let w2 = hs::clean_hardscape(Some(&o["in"]["w2"]), "ft");
    let got: Vec<Value> = w2
        .iter()
        .map(|w| json!({ "lay": hs::wall_layout(w, Some(&hill), "ft").to_json(), "patch": hs::wall_patch(w, Some(&hill), "ft") }))
        .collect();
    assert_same(&sm(&o["wall2"]), &sm(&json!(got)), "wall2");
    let roads: Vec<Vec<P2>> = list(&o["in"]["roads"]).iter().map(|r| pts(&r["poly"])).collect();
    let pth = o["in"]["pth"].clone();
    let mut p5 = pth.clone();
    p5["pts"] = json!([{ "x": 11, "y": 20 }, { "x": 12, "y": 30 }]);
    let mut p6 = pth.clone();
    p6["pts"] = json!([{ "x": 0, "y": 0 }, { "x": 0, "y": 0 }]);
    let got = vec![
        hs::path_strip(&pth, Some(&hill), Some(&roads)).to_json(),
        hs::path_strip(&pth, Some(&hill), Some(&roads[..1])).to_json(),
        hs::path_strip(&pth, Some(&hill), Some(&[])).to_json(),
        hs::path_strip(&pth, Some(&hill), None).to_json(),
        hs::path_strip(&p5, Some(&hill), Some(&roads)).to_json(),
        hs::path_strip(&p6, Some(&hill), None).to_json(),
    ];
    assert_same(&sm(&o["roads"]), &sm(&json!(got)), "roads");
    let sq = vec![P2 { x: 0.0, y: 0.0 }, P2 { x: 10.0, y: 0.0 }, P2 { x: 10.0, y: 10.0 }, P2 { x: 0.0, y: 10.0 }];
    let far = vec![P2 { x: 600.0, y: 0.0 }, P2 { x: 700.0, y: 0.0 }];
    let off = vec![P2 { x: 0.0, y: 0.0 }, P2 { x: 600.0, y: 0.0 }];
    let n = |x: Option<f64>| x.map_or(Value::Null, |v| json!(v));
    let mean = json!([
        n(hs::mean_ground(Some(&hill), &sq)),
        n(hs::mean_ground(None, &sq)),
        n(hs::mean_ground(Some(&hill), &far)),
        n(hs::mean_ground(Some(&hill), &off))
    ]);
    assert_same(&o["mean"], &mean, "mean");
    let p3 = |v: Vec<cc_civil::geo::P3>| Value::Array(v.iter().map(|p| json!({ "x": p.x, "y": p.y, "z": p.z })).collect());
    let plane =
        json!([p3(hs::plane_z(&sq, 5.0, None)), p3(hs::plane_z(&sq, 5.0, Some((2.0, 30.0)))), p3(hs::plane_z(&sq, 5.0, Some((0.0, 0.0))))]);
    assert_same(&o["planeZ"], &plane, "planeZ");
    let p = |a: &[(f64, f64)]| a.iter().map(|q| P2 { x: q.0, y: q.1 }).collect::<Vec<_>>();
    let offs = json!([
        pv(&hs::offset_line(&sq, 1.0)),
        pv(&hs::offset_line(&sq[..2], -1.0)),
        pv(&hs::offset_line(&p(&[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0)]), 0.5)),
        pv(&hs::offset_line(&p(&[(0.0, 0.0), (10.0, 0.0), (0.0, 0.5)]), 2.0)),
        pv(&hs::offset_line(&p(&[(0.0, 0.0), (0.0, 0.0)]), 1.0)),
        "throws",
    ]);
    assert_same(&o["offset"], &offs, "offset");
    let ins: Vec<bool> = [(5.0, 5.0), (15.0, 5.0), (0.0, 5.0), (10.0, 10.0), (5.0, -1.0), (f64::NAN, 0.0)]
        .iter()
        .map(|(x, y)| hs::inside(*x, *y, &sq))
        .collect();
    assert_same(&o["inside"], &json!(ins), "inside");
}
