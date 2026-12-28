// Oracle test for res_stair_layout (the layout half of res-stair.js): the expected values come from the JavaScript
// (node tests/fp19f2_e_oracle.mjs tests/data/fp19f2_e_oracle.json <bimcraft-0.17.0 folder> <scratch dir>), never from the Rust.
mod fp19f_common;
use cc_bim::jsv::{get, jnum, num};
use cc_bim::res_stair_layout as rs;
use rs::Limits;
use serde_json::{Value as J, json};

const DOC: &str = include_str!("data/fp19f2_e_oracle.json");

fn arr(v: Option<&J>) -> &[J] {
    v.and_then(J::as_array).map_or(&[], Vec::as_slice)
}
/// A JSON null is a NaN the oracle's JSON round trip made of a number.
fn nn(v: Option<&J>) -> f64 {
    match v {
        None | Some(J::Null) => f64::NAN,
        other => num(other),
    }
}
fn sum(it: impl Iterator<Item = f64>) -> f64 {
    it.fold(0.0, |a, b| a + b)
}
fn poly_sum(p: &[J]) -> f64 {
    sum(p.iter().enumerate().map(|(i, q)| (i as f64 + 1.0) * (nn(q.get(0)) + 2.0 * nn(q.get(1)))))
}
/// The digest the oracle makes of a layout.
fn dig(l: &J) -> J {
    if get(l, "error").is_some() {
        return l.clone();
    }
    let pcs: Vec<J> = arr(get(l, "pieces"))
        .iter()
        .map(|pc| {
            let kind = get(pc, "kind").and_then(J::as_str).unwrap_or("");
            let es: Vec<&J> = if kind == "landing" { vec![pc] } else { arr(get(pc, "treads")).iter().collect() };
            let post = if kind == "post" { json!([get(pc, "c"), get(pc, "r"), get(pc, "z0"), get(pc, "z1")]) } else { J::Null };
            json!([
                kind,
                es.len(),
                jnum(sum(es.iter().map(|e| nn(get(e, "z"))))),
                jnum(sum(es.iter().map(|e| poly_sum(arr(get(e, "poly")))))),
                sum(es.iter().map(|e| arr(get(e, "solids")).len() as f64)),
                jnum(sum(es
                    .iter()
                    .flat_map(|e| arr(get(e, "solids")).iter())
                    .map(|b| nn(get(b, "z0")) + nn(get(b, "h")) + poly_sum(arr(get(b, "poly")))))),
                post,
                get(pc, "risers").cloned().unwrap_or(J::Null),
                get(pc, "n").cloned().unwrap_or(J::Null),
            ])
        })
        .collect();
    let sides: Vec<J> = arr(get(l, "sides"))
        .iter()
        .map(|s| {
            let a = s.as_array().map_or(&[][..], Vec::as_slice);
            json!([a.len(), jnum(sum(a.iter().map(|q| nn(q.get(0)) + 2.0 * nn(q.get(1)) + 3.0 * nn(q.get(2)))))])
        })
        .collect();
    let outline: Vec<J> = arr(get(l, "outline")).iter().map(|o| jnum(poly_sum(o.as_array().map_or(&[][..], Vec::as_slice)))).collect();
    let g = |k: &str| get(l, k).cloned().unwrap_or(J::Null);
    json!({ "n": g("n"), "riser": g("riser"), "tread": g("tread"), "treads": g("treads"), "run": g("run"), "pcs": pcs, "sides": sides, "outline": outline, "walk": g("walk"),
        "checks": g("checks"), "built": g("built"), "base": g("base"), "winders": g("winders"), "spiral": g("spiral"), "curved": g("curved") })
}
fn pts(v: Option<&J>) -> Vec<[f64; 2]> {
    arr(v).iter().map(|q| [num(q.get(0)), num(q.get(1))]).collect()
}
fn p2(p: [f64; 2]) -> J {
    json!([jnum(p[0]), jnum(p[1])])
}
fn lim_of(v: Option<&J>) -> Limits {
    Limits::use_limits(v.filter(|x| !x.is_null()))
}
fn run(name: &str, a: &[J]) -> Option<J> {
    let a0 = a.first();
    let throws = || json!({ "$throws": true });
    Some(match name {
        "stairLayout" | "stairLayoutDigest" => match rs::stair_layout(a.get(1)?, &lim_of(a0)) {
            Ok(l) => {
                if name == "stairLayout" {
                    l
                } else {
                    dig(&l)
                }
            }
            Err(_) => throws(),
        },
        "frontEdge" => {
            let prev = a.get(1).filter(|x| !x.is_null()).map(|x| pts(Some(x)));
            let foot = a.get(2)?;
            match rs::front_edge(&pts(a0), prev.as_deref(), [num(foot.get(0)), num(foot.get(1))]) {
                Some((x, y, n)) => json!({ "a": p2(x), "b": p2(y), "n": p2(n) }),
                None => json!({ "$throws": true }),
            }
        }
        "meanOf" => p2(rs::mean_of(&pts(a0))),
        "findStairFoot" => {
            let g = a.get(2)?.clone();
            let ground = move |x: f64, y: f64| -> Option<f64> {
                if g.get("none").is_some_and(|v| v == &J::Bool(true)) {
                    return None;
                }
                let f = |k: &str| g.get(k).filter(|v| !v.is_null()).map_or(0.0, |v| num(Some(v)));
                let v = f("g0") + f("gx") * x + f("gy") * y;
                if g.get("nullBelow").is_some_and(|b| !b.is_null()) && x < num(g.get("nullBelow")) {
                    return None;
                }
                Some(v)
            };
            rs::find_stair_foot(a0?, num(a.get(1)), &ground, &Limits::standard()).unwrap_or(J::Null)
        }
        "atLevel" => rs::at_level(a0?),
        "turnTreadsOf" => jnum(rs::turn_treads_of(a0?)),
        "canFootOnGround" => J::Bool(rs::can_foot_on_ground(a0.and_then(J::as_str))),
        "stairErrorKey" if a0.is_none_or(J::is_null) => J::Null,
        "stairErrorKey" => json!(rs::stair_error_key(a0.and_then(J::as_str).unwrap_or(""), a.get(1).and_then(J::as_str))),
        "defaultArc" => rs::default_arc(a0?),
        "stairLimits" => lim_of(a0).to_json(),
        _ => return None,
    })
}

#[test]
fn fp19f2_e_res_stair_layout() {
    let doc: J = serde_json::from_str(DOC).expect("the oracle file is JSON");
    let bad = fp19f_common::check(DOC, &run);
    assert!(bad.is_empty(), "{} differ:\n{}", bad.len(), bad.iter().take(25).cloned().collect::<Vec<_>>().join("\n"));
    assert!(doc["cases"].as_array().map_or(0, Vec::len) > 500);
}
