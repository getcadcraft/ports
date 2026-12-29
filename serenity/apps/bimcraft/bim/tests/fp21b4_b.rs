// Oracle test for draw_advice and ground_followers. The expected values come from the JavaScript (BimCraft 0.17.0), recorded in
// data/fp21b4_b_oracle.json by:
//   node tests/fp21b4_b_oracle.mjs tests/data <bimcraft-0.17.0 release folder>
mod fp19f_common;
use std::cell::RefCell;
use std::rc::Rc;

use cc_bim::draw_advice as da;
use cc_bim::ground_followers::GroundFollowers;
use cc_bim::jsv::{jnum, num};
use serde_json::{Value as J, json};

const DOC: &str = include_str!("data/fp21b4_b_oracle.json");

fn adv(a: da::Advice) -> J {
    J::Array(a.into_iter().map(|(c, v)| json!([c, v])).collect())
}
fn strict(v: Option<&J>) -> Option<f64> {
    match v {
        Some(J::Number(x)) => x.as_f64(),
        _ => None,
    }
}

fn run(f: &str, a: &[J]) -> Option<J> {
    let arg = |i: usize| a.get(i).cloned().unwrap_or(J::Null);
    Some(match f {
        "stairAdvice" => adv(da::stair_advice(&arg(0))),
        "columnAdvice" => adv(da::column_advice(&arg(0), strict(a.get(1)))),
        "rampAdvice" => adv(da::ramp_advice(&arg(0))),
        "openingAdvice" => adv(da::opening_advice(&arg(0))),
        "gridAdvice" => adv(da::grid_advice(num(a.first()))),
        "wallAdvice" => adv(da::wall_advice(num(a.first()))),
        "levelAdvice" => adv(da::level_advice(strict(a.first()))),
        "dormerAdvice" => adv(da::dormer_advice(&arg(0))),
        "spiralAdvice" => adv(da::spiral_advice(&arg(0))),
        "padAdvice" => adv(da::pad_advice(&arg(0))),
        "modelAdvice" => {
            let cap = if a.len() > 1 { num(a.get(1)) as usize } else { 40 };
            let r = da::model_advice(&arg(0), cap);
            if a.first().is_some_and(|m| m.get("walls").and_then(J::as_array).is_some_and(|w| w.len() == 50)) {
                json!({ "n": r.len(), "first": r.first().map(da::Rec::to_json), "last": r.last().map(da::Rec::to_json) })
            } else {
                J::Array(r.iter().map(da::Rec::to_json).collect())
            }
        }
        "log" => {
            let heard: Rc<RefCell<Vec<usize>>> = Rc::new(RefCell::new(Vec::new()));
            let mut log = da::AdviceLog::new();
            let mut steps: Vec<J> = Vec::new();
            let snap = |log: &da::AdviceLog, what: &str, heard: &Rc<RefCell<Vec<usize>>>| json!({ "what": what, "advice": log.advice().iter().map(da::Logged::to_json).collect::<Vec<_>>(), "heard": heard.borrow().len() });
            let it = |w: &str, v: J| (w.to_string(), v);
            log.clear_advice();
            steps.push(snap(&log, "start", &heard));
            let h = heard.clone();
            let off = log.on_advice(Box::new(move |l| h.borrow_mut().push(l.len())));
            let made = log.advise(
                "stair",
                &[it("width", json!({ "is": 400, "lo": 500, "hi": 5000 })), it("riser", json!({ "is": 320 }))],
                Some(&json!({ "id": "S1", "label": "Stair" })),
            );
            steps.push(json!({ "what": "advise1", "made": made.iter().map(da::Logged::to_json).collect::<Vec<_>>() }));
            steps.push(snap(&log, "after1", &heard));
            log.advise(
                "stair",
                &[it("width", json!({ "is": 400, "lo": 500, "hi": 5000 }))],
                Some(&json!({ "id": "S1", "label": "Stair" })),
            );
            steps.push(snap(&log, "same again", &heard));
            log.advise("column", &[it("across", json!({ "is": 40 }))], None);
            steps.push(snap(&log, "no about", &heard));
            log.advise("column", &[], None);
            steps.push(snap(&log, "empty", &heard));
            log.advise("wall", &[], None);
            steps.push(snap(&log, "null items", &heard));
            log.advise("wall", &[it("short", json!({ "is": 1 }))], Some(&json!({ "id": 7 })));
            steps.push(snap(&log, "numeric id", &heard));
            log.advise("wall", &[it("short", json!({ "is": 1 }))], Some(&json!({ "id": 0, "label": "z" })));
            steps.push(snap(&log, "zero id", &heard));
            for i in 0..70 {
                log.advise("grid", &[it("short", json!({ "is": i }))], Some(&json!({ "id": format!("G{i}") })));
            }
            steps.push(snap(&log, "many", &heard));
            log.off_advice(off);
            log.advise("pad", &[it("slope", json!({ "is": 0.1 }))], None);
            steps.push(snap(&log, "after off", &heard));
            log.clear_advice();
            steps.push(snap(&log, "cleared", &heard));
            log.clear_advice();
            steps.push(snap(&log, "cleared twice", &heard));
            log.advise("pad", &[it("slope", json!({ "is": 0.2 }))], None);
            let recs: Vec<da::Rec> = log.advice().into_iter().map(|l| l.rec).collect();
            let t = |k: &str, v: &J| format!("{k}/{}", cc_bim::jsv::stringify(v));
            steps.push(json!({ "what": "problems", "out": da::advice_problems(&recs, &t), "dflt": da::advice_problems(&recs, &|k, _| k.to_string()), "none": da::advice_problems(&[], &t) }));
            J::Array(steps)
        }
        "followers" => {
            type W = Vec<&'static str>;
            fn f1(w: &mut W) -> f64 {
                w.push("f1");
                2.0
            }
            fn f2(w: &mut W) -> f64 {
                w.push("f2");
                3.0
            }
            fn f3(w: &mut W) -> f64 {
                w.push("f3");
                f64::NAN
            }
            fn f4(w: &mut W) -> f64 {
                w.push("f4");
                f64::NAN
            }
            fn f5(w: &mut W) -> f64 {
                w.push("f5");
                1.0
            }
            let mut g: GroundFollowers<W> = GroundFollowers::new();
            for f in [f1, f2, f1, f3, f4, f5] {
                g.add_ground_follower(f);
            }
            let mut w: W = Vec::new();
            let r1 = g.run_ground_followers(&mut w);
            let l1 = std::mem::take(&mut w);
            let r2 = g.run_level_followers(&mut w);
            let l2 = std::mem::take(&mut w);
            g.add_level_follower(f2);
            g.add_level_follower(f2);
            let r3 = g.run_level_followers(&mut w);
            json!({ "r1": jnum(r1), "l1": l1, "r2": jnum(r2), "l2": l2, "r3": jnum(r3), "l3": w })
        }
        _ => return None,
    })
}

#[test]
fn matches_the_javascript() {
    let bad = fp19f_common::check(DOC, &run);
    assert!(bad.is_empty(), "{} of the cases differ:\n{}", bad.len(), bad.iter().take(15).cloned().collect::<Vec<_>>().join("\n"));
}
