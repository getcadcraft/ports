//! landscape/hardscape.js (0.17.0) `patternLines`, `insetPoly`, `hardSceneItems`, `hardGradeItems`, and landscape/paving-patterns.js
//! `pavingSegments`, against the modules run under Node:
//!   node hs2_oracle.mjs > tests/data/hardscape_scene_oracle.json
//! (every pattern kind over a rectangle and a triangle, with a turn of the angle, capped and uncapped; the plan items of every
//! kind of object in feet and metres, on a surface and without; the graded-surface patches, with and without road bodies).
//! Long arrays in the expected values are summarised in both the JS and here: count, first, last and the sum of every number.

mod oracle_util;
use cc_civil::geo::P2;
use cc_civil::hardscape as hs;
use cc_civil::js::{JsMath, to_fixed};
use cc_civil::paving_patterns as pp;
use oracle_util::assert_same;
use serde_json::{Value, json};

type Surf<'a> = Option<&'a dyn Fn(f64, f64) -> Option<f64>>;

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/hardscape_scene_oracle.json")).expect("oracle")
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
        Value::String(s) if s == "$Inf" || s == "$-Inf" || s == "$NaN" => Value::Null,
        x => x.clone(),
    }
}
fn hill(x: f64, y: f64) -> Option<f64> {
    if !(-50.0..=500.0).contains(&x) { None } else { Some(100.0 + 0.05 * x + 0.02 * y + 0.3 * (x / 7.0).jsin()) }
}
fn pj(p: &P2) -> Value {
    json!({ "x": p.x, "y": p.y })
}
fn seg(a: &P2, b: &P2) -> Value {
    json!([pj(a), pj(b)])
}

#[test]
fn paving_segments() {
    let o = oracle();
    let boxes = list(&o["in"]["boxes"]);
    let mut got: Vec<Value> = Vec::new();
    for kind in pp::NEW_KINDS {
        for b in &boxes {
            for cap in [None, Some(7usize)] {
                let g = |k: &str| b[k].as_f64().unwrap_or(0.0);
                let mut segs: Vec<Value> = Vec::new();
                let mut n = 0usize;
                let ret = pp::paving_segments(kind, g("x0"), g("y0"), g("x1"), g("y1"), g("w"), g("l"), g("joint"), &mut |u, v| {
                    let c = cap.unwrap_or(usize::MAX);
                    let over = n >= c;
                    n += 1;
                    if over {
                        return false;
                    }
                    segs.push(seg(&u, &v));
                    true
                });
                got.push(json!({ "kind": kind, "cap": cap, "ret": ret, "n": segs.len(), "segs": segs }));
            }
        }
    }
    let b = &boxes[0];
    let g = |k: &str| b[k].as_f64().unwrap_or(0.0);
    got.push(json!({ "kind": "zz", "ret": pp::paving_segments("zz", g("x0"), g("y0"), g("x1"), g("y1"), g("w"), g("l"), g("joint"), &mut |_, _| true) }));
    assert_same(&sm(&o["seg"]), &sm(&json!(got)), "pavingSegments");
}

#[test]
fn lines_inset_scene_grade() {
    let o = oracle();
    let all = Value::Array(list(&o["in"]["list"]));
    let sq = |a: &[(f64, f64)]| a.iter().map(|q| P2 { x: q.0, y: q.1 }).collect::<Vec<_>>();
    let inset = vec![
        hs::inset_poly(&sq(&[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)]), 1.0),
        hs::inset_poly(&sq(&[(0.0, 0.0), (0.0, 10.0), (10.0, 10.0), (10.0, 0.0)]), 1.0),
        hs::inset_poly(&sq(&[(0.0, 0.0), (10.0, 0.0), (5.0, 8.0)]), 0.5),
    ];
    let inset: Vec<Value> = inset.iter().map(|v| Value::Array(v.iter().map(pj).collect())).collect();
    assert_same(&o["inset"], &json!(inset), "inset");
    let (mut scene, mut grade, mut lines) = (Vec::new(), Vec::new(), Vec::new());
    for units in ["ft", "m"] {
        let c = hs::clean_hardscape(Some(&all), units);
        let ls = json!({ "hardscape": c });
        let road = || vec![sq(&[(10.0, 15.0), (14.0, 15.0), (14.0, 40.0), (10.0, 40.0)])];
        let fixed1 = |v: f64| to_fixed(v, 1);
        let fixed2 = |v: f64| to_fixed(v, 2);
        let surfs: [Surf; 2] = [Some(&hill), None];
        for s in surfs {
            scene.push(json!(hs::hard_scene_items(Some(&ls), s, units, 0.05, &fixed2)));
            scene.push(json!(hs::hard_scene_items(Some(&ls), s, units, 5.0, &fixed1)));
            let items = hs::hard_grade_items(Some(&ls), units, Some(&road));
            grade.push(json!(
                items.iter().map(|it| json!({ "id": it.id, "kind": it.kind, "name": it.name, "patch": (it.patch)(s) })).collect::<Vec<_>>()
            ));
            let items = hs::hard_grade_items(Some(&ls), units, None);
            grade.push(json!(items.iter().map(|it| json!({ "id": it.id, "kind": it.kind, "patch": (it.patch)(s) })).collect::<Vec<_>>()));
        }
        let pavings: Vec<&Value> = c.iter().filter(|h| h["kind"] == json!("paving")).collect();
        let pl = |p: &Value, max: usize| Value::Array(hs::pattern_lines(p, max).iter().map(|s| seg(&s[0], &s[1])).collect());
        lines.push(Value::Array(pavings.iter().map(|p| pl(p, 8000)).collect()));
        lines.push(Value::Array(pavings.iter().take(6).map(|p| pl(p, 30)).collect()));
    }
    grade.push(json!(hs::hard_grade_items(None, "ft", None).len()));
    grade.push(json!(hs::hard_grade_items(Some(&json!({})), "ft", None).len()));
    assert_same(&sm(&o["lines"]), &sm(&json!(lines)), "patternLines");
    assert_same(&sm(&o["scene"]), &sm(&json!(scene)), "hardSceneItems");
    assert_same(&sm(&o["grade"]), &sm(&json!(grade)), "hardGradeItems");
}
