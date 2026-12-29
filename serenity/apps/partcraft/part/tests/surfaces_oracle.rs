//! surfaces.js against the JS: `tests/surfaces_oracle.mjs` ran the 0.17.0 module under node (records of every kind, random and
//! hostile points, curvature radii, B-spline basis and derivatives, the reader on damaged records) and saved what it answered
//! (`tests/data/surfaces_oracle.json`); every case is replayed, numbers at 1e-9.

mod a2_common;
use a2_common::replay;
use cc_part::jv;
use cc_part::surfaces as k;
use serde_json::{Value, json};

const DATA: &str = include_str!("data/surfaces_oracle.json");

fn num(v: &Value) -> f64 {
    jv::as_num(Some(v)).unwrap_or(f64::NAN)
}
fn v3(v: &Value) -> [f64; 3] {
    [num(&v[0]), num(&v[1]), num(&v[2])]
}
fn nums(v: &Value) -> Vec<f64> {
    jv::arr(Some(v)).iter().map(num).collect()
}
fn p3(p: [f64; 3]) -> Value {
    json!([jv::num(p[0]), jv::num(p[1]), jv::num(p[2])])
}
fn rec(v: &Value) -> Result<k::Surface, String> {
    k::read_surface(v).ok_or_else(|| "the record was refused".to_string())
}
fn curve(v: &Value) -> Result<k::Curve, String> {
    let s = json!({"type": "revolution", "o": [0, 0, 0], "d": [0, 0, 1], "curve": v, "range": [0, 1, 0, 1]});
    match rec(&s)?.kind {
        k::Kind::Revolution { curve, .. } => Ok(curve),
        _ => Err("not a curve".into()),
    }
}

#[test]
fn surfaces_match_the_js() {
    let (n, bad) = replay(DATA, &|f, i| match f {
        "closest" => {
            let c = k::closest_on_surface(&rec(&i["s"])?, v3(&i["p"]));
            let mut o = json!({"p": p3(c.p), "n": p3(c.n), "d": jv::num(c.d)});
            if let Some(uv) = c.uv {
                jv::set(&mut o, "uv", json!([jv::num(uv[0]), jv::num(uv[1])]));
            }
            Ok(o)
        }
        "curv" => Ok(jv::num(k::curvature_radius(&rec(&i["s"])?, v3(&i["p"]), num(&i["step"])))),
        "dist" => Ok(jv::num(k::surface_distance(&rec(&i["s"])?, [3.0, 3.0, 3.0]))),
        "d2" => {
            let s = rec(&i["s"])?;
            let k::Kind::BSpline(b) = &s.kind else { return Err("not a B-spline".into()) };
            let d = k::bspline_d2(b, num(&i["u"]), num(&i["v"]));
            Ok(json!({"P": p3(d.p), "Su": p3(d.su), "Sv": p3(d.sv), "Suu": p3(d.suu), "Suv": p3(d.suv), "Svv": p3(d.svv)}))
        }
        "curve" => {
            let [c, c1, c2] = k::curve_d2(&curve(&i["c"])?, num(&i["t"]));
            Ok(json!([p3(c), p3(c1), p3(c2)]))
        }
        "span" => Ok(json!(k::find_span(num(&i["n"]) as usize, num(&i["p"]) as usize, num(&i["u"]), &nums(&i["U"])))),
        "ders" => {
            let d = k::ders_basis(num(&i["i"]) as usize, num(&i["u"]), num(&i["p"]) as usize, num(&i["nd"]) as usize, &nums(&i["U"]));
            Ok(Value::Array(d.iter().map(|r| Value::Array(r.iter().map(|&x| jv::num(x)).collect())).collect()))
        }
        "read" => Ok(k::read_surface(&i["s"]).map_or(Value::Null, |s| json!(s.type_name()))),
        other => Err(format!("unknown {other}")),
    });
    assert!(bad.is_empty(), "{} cases, {} wrong:\n{}", n, bad.len(), bad.join("\n"));
    assert!(n > 550);
}
