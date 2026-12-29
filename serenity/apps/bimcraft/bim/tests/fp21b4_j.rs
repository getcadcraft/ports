// Oracle test for fence_gen (app/fence/index.js, the fence generator). The expected values come from the JavaScript (BimCraft 0.17.0),
// recorded in data/fp21b4_j_oracle.json by:
//   node tests/fp21b4_j_oracle.mjs tests/data <bimcraft-0.17.0 release folder>
mod fp19f_common;
use cc_bim::fence_gen as f;
use cc_bim::jsv::{jnum, num, sval};
use serde_json::{Value as J, json};

const DOC: &str = include_str!("data/fp21b4_j_oracle.json");

type Z = Box<dyn Fn(f64, f64) -> Option<f64>>;
fn zfn(z: &J) -> Option<Z> {
    let k = z.get("kind")?.as_str()?.to_string();
    let g = |n: &str| num(z.get(n));
    let (a, b, c, amp, w, x0, z0) = (g("a"), g("b"), g("c"), g("amp"), g("w"), g("x"), g("z"));
    Some(match k.as_str() {
        "flat" => Box::new(move |_, _| Some(z0)),
        "plane" => Box::new(move |x, y| Some(a * x + b * y + c)),
        "wave" => Box::new(move |x, y| Some(amp * (x / w).sin() + 0.1 * y)),
        "hole" => Box::new(move |x, _| if x > x0 { None } else { Some(0.2 * x) }),
        "nan" => Box::new(move |x, _| if x > x0 { None } else { Some(0.0) }),
        _ => return None,
    })
}
fn seg_json(g: &f::Seg) -> J {
    let pt = |p: [f64; 2]| json!({ "x": jnum(p[0]), "y": jnum(p[1]) });
    let pts: Vec<J> = [0.0, 0.1, 0.25, 0.5, 0.9, 1.0, -1.0, 2.0].iter().map(|t| pt(g.pt(*t))).collect();
    let tans: Vec<J> = [0.0, 0.3, 0.5, 1.0].iter().map(|t| jnum(g.tan(*t))).collect();
    json!({ "a": pt(g.a), "b": pt(g.b), "l": jnum(g.l), "curved": g.curved, "pt": pts, "tan": tans })
}

fn run(name: &str, a: &[J]) -> Option<J> {
    let arg = |i: usize| a.get(i).cloned().unwrap_or(J::Null);
    // the layout a case works on: built here with the same ground
    let layout = || -> J {
        let units = sval(a.get(2));
        let z = zfn(&arg(1));
        match &z {
            Some(zz) => f::build(&arg(0), Some(zz.as_ref()), &units),
            None => f::build(&arg(0), None, &units),
        }
    };
    Some(match name {
        "defaults" => f::defaults(&sval(a.first())),
        "clean" => f::clean(&arg(0), &sval(a.get(1))).map_or(J::Null, |r| r.to_json()),
        "pathSegs" => {
            let r = f::PathRec::from_json(&arg(0));
            J::Array(f::path_segs(&r).iter().map(seg_json).collect())
        }
        "carryGates" => f::carry_gates(&arg(0), &arg(1), &arg(2)),
        "build" => layout(),
        "schedule" => f::schedule(&layout(), &sval(a.get(2))),
        "scheduleCsv" => J::String(f::schedule_csv(&layout(), &sval(a.get(2)))),
        "planItems" => f::plan_items(&layout()),
        "ifcModel" => f::ifc_model(&layout()),
        "pickets" => f::pickets(&layout(), &arg(0)),
        "parts" => f::parts(&layout(), &arg(0)),
        "typeFromItem" => f::type_from_item(&arg(0), &sval(a.get(1))).unwrap_or(J::Null),
        "typeFromFile" => f::type_from_file(&sval(a.first())).unwrap_or(J::Null),
        _ => return None,
    })
}

#[test]
fn matches_the_javascript() {
    let bad = fp19f_common::check(DOC, &run);
    assert!(
        bad.is_empty(),
        "{} of the cases differ:\n{}",
        bad.len(),
        bad.iter().take(10).map(|s| s.chars().take(700).collect::<String>()).collect::<Vec<_>>().join("\n")
    );
}
