// Oracle test for fence_bim_ops (the pure parts of app/fence-bim.js). The expected values come from the JavaScript (BimCraft 0.17.0),
// recorded in data/fp21b4_k_oracle.json by:
//   node tests/fp21b4_k_oracle.mjs tests/data <bimcraft-0.17.0 release folder>
mod fp19f_common;
use cc_bim::draw_advice::AdviceLog;
use cc_bim::fence_bim_ops as o;
use cc_bim::jsv::{get, num, sval};
use serde_json::{Value as J, json};

const DOC: &str = include_str!("data/fp21b4_k_oracle.json");

fn pts(v: &J) -> Vec<[f64; 2]> {
    v.as_array().map(|a| a.iter().map(|p| [num(p.get(0)), num(p.get(1))]).collect()).unwrap_or_default()
}
fn ground(z: &J) -> Option<Box<dyn Fn(f64, f64) -> Option<f64>>> {
    let kind = z.get("kind")?.as_str()?.to_string();
    let g = |n: &str| num(z.get(n));
    let (a, b, c, x0) = (g("a"), g("b"), g("c"), g("x"));
    Some(match kind.as_str() {
        "plane" => Box::new(move |x, y| Some(a * x + b * y + c)),
        "hole" => Box::new(move |x, _| if x > x0 { None } else { Some(0.01 * x) }),
        _ => Box::new(|_, _| Some(0.0)),
    })
}
fn run(name: &str, a: &[J]) -> Option<J> {
    let arg = |i: usize| a.get(i).cloned().unwrap_or(J::Null);
    Some(match name {
        "fenceRecord" => {
            let op = arg(1);
            let opts = o::RecordOpts {
                id: op.get("id").and_then(J::as_str).map(String::from),
                name: op.get("name").and_then(J::as_str).map(String::from),
                closed: op.get("closed") == Some(&json!(true)),
                style: op.get("style").and_then(J::as_str).map(String::from),
                height: op.get("height").and_then(J::as_f64),
                gates: get(&op, "gates")
                    .and_then(J::as_array)
                    .map(|g| {
                        g.iter()
                            .map(|q| (num(q.get("s")), num(q.get("width")), q.get("name").and_then(J::as_str).unwrap_or("").to_string()))
                            .collect()
                    })
                    .unwrap_or_default(),
                terrain: op.get("terrain").and_then(J::as_str).map(String::from),
                bulges: get(&op, "bulges").and_then(J::as_array).map(|b| b.iter().map(|v| v.as_f64().unwrap_or(0.0)).collect()),
                smooth: op.get("smooth") == Some(&json!(true)),
            };
            o::fence_record(&pts(&arg(0)), &opts)
        }
        "buildFence" => match ground(&arg(1)) {
            Some(g) => o::build_fence(&arg(0), Some(g.as_ref())),
            None => o::build_fence(&arg(0), None),
        },
        "partsMm" => {
            let it = arg(1);
            let item = if it.is_null() { None } else { Some(&it) };
            let r = match ground(&arg(2)) {
                Some(g) => o::parts_mm(&arg(0), item, Some(g.as_ref())),
                None => o::parts_mm(&arg(0), item, None),
            };
            match r {
                Ok(v) => v,
                Err(k) => json!({ "throws": k }),
            }
        }
        "fenceAdvice" => {
            let mut log = AdviceLog::new();
            let about = arg(1);
            let made = o::fence_advice(&mut log, &arg(0), if about.is_null() { None } else { Some(&about) });
            J::Array(made.iter().map(|m| json!({ "code": m.rec.code, "kind": m.rec.kind, "vars": m.rec.vars })).collect())
        }
        "radiusThrough" => {
            let (p, q, s) = (pts(&json!([arg(0), arg(1), arg(3)])), 0, 0);
            let _ = (q, s);
            o::radius_through(p[0], p[1], num(a.get(2)), p[2])
                .map_or(J::Null, |m| json!([cc_bim::jsv::jnum(m[0]), cc_bim::jsv::jnum(m[1])]))
        }
        "pathPieces" => {
            let bl = arg(1);
            let b: Option<Vec<f64>> = bl.as_array().map(|x| x.iter().map(|v| num(Some(v))).collect());
            let n = num(a.get(4)) as usize;
            let _ = sval(None);
            o::path_pieces(&pts(&arg(0)), b.as_deref(), arg(2) == json!(true), arg(3) == json!(true), n).unwrap_or(J::Null)
        }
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
