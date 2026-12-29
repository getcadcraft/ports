//! cellgrid.js (0.17.0) against the JS: `node tests/cellgrid_oracle.mjs <partcraft-0.17.0>/app > tests/data/cellgrid_oracle.json`.

mod p1common;

use cc_part::cellgrid as c;
use cc_part::jv;
use p1common::{report, same};
use serde_json::{Value, json};

const DATA: &str = include_str!("data/cellgrid_oracle.json");

fn pts(p: &[[f64; 2]]) -> Value {
    Value::Array(p.iter().map(|q| json!([jv::num(q[0]), jv::num(q[1])])).collect())
}
fn sum(p: &[[f64; 2]]) -> Value {
    let k = p.len();
    json!({"n": k, "first": pts(&p[..k.min(3)]), "last": pts(&p[k.saturating_sub(3)..]), "sx": p.iter().map(|q| q[0]).sum::<f64>(), "sy": p.iter().map(|q| q[1]).sum::<f64>()})
}
fn arr(v: &Value) -> Vec<[f64; 2]> {
    v.as_array()
        .map_or_else(Vec::new, |a| a.iter().map(|p| [p[0].as_f64().unwrap_or(f64::NAN), p[1].as_f64().unwrap_or(f64::NAN)]).collect())
}

#[test]
fn cellgrid_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let mut bad = Vec::new();
    for k in root["cases"].as_array().expect("cases") {
        let f = &k["f"];
        let o = &k["out"];
        let tag = |s: &str| format!("#{} {s}", k["i"]);
        same(&o["problem"], &c::cellgrid_problem(f).unwrap_or(Value::Null), &tag("problem"), &mut bad);
        same(&o["counts"], &json!([c::has_counts(f), c::counts_layout(f)]), &tag("counts"), &mut bad);
        same(&o["wallOf"], &jv::num(c::wall_of(f)), &tag("wallOf"), &mut bad);
        same(&o["stag"], &json!(c::is_staggered(f)), &tag("stag"), &mut bad);
        same(&o["pitch"], &c::pitch_of(f), &tag("pitch"), &mut bad);
        same(&o["reach"], &jv::num(c::cell_reach(f)), &tag("reach"), &mut bad);
        same(&o["area"], &jv::num(c::cell_area(f)), &tag("area"), &mut bad);
        for (key, nf) in [("shape", 64.0), ("shape16", 16.0), ("shapeOdd", 7.5)] {
            let (poly, walls) = c::cell_shape(f, nf);
            let want = &o[key];
            if key == "shape" {
                same(want, &json!({"poly": pts(&poly), "walls": walls}), &tag(key), &mut bad);
            } else {
                same(&want["poly"], &pts(&poly), &tag(key), &mut bad);
                same(&want["walls"], &Value::Array(walls), &tag(key), &mut bad);
            }
        }
        same(&o["facet"], &json!([jv::num(c::facet_area(f, 64.0)), jv::num(c::facet_area(f, 8.0))]), &tag("facet"), &mut bad);
        let s = jv::n(f, "size");
        let gaps = [
            c::cell_gap(f, 0.0, 0.0, 64.0),
            c::cell_gap(f, s * 0.5, 0.0, 64.0),
            c::cell_gap(f, s * 1.2, 0.3 * s, 64.0),
            c::cell_gap(f, 3.0 * s, 2.0 * s, 64.0),
            c::cell_gap(f, s + 1.0, 0.0, 16.0),
        ];
        same(&o["gap"], &Value::Array(gaps.iter().map(|x| jv::num(*x)).collect()), &tag("gap"), &mut bad);
    }
    let ids = |x: &str| x == "sk1" || x == "f1";
    let good = |n: &Value| n.as_str().is_some_and(|s| !s.is_empty() && s.len() < 40);
    let feats = |n: &Value| vec![n.as_str().unwrap_or("").split(':').next().unwrap_or("").to_string()];
    let ctx = c::ReadCtx { ids: &ids, good_name: &good, name_features: &feats };
    for r in root["reads"].as_array().expect("reads") {
        let mut g = json!({"name": "G"});
        let res = c::read_cellgrid(&r["f"], &mut g, &ctx);
        let out = &r["out"];
        match (out.get("err"), res) {
            (Some(e), Err(k)) => same(e, &json!(k), &format!("read #{} error", r["i"]), &mut bad),
            (None, Ok(())) => {}
            (e, got) => bad.push(format!("read #{}: JS {e:?}, Rust {got:?}", r["i"])),
        }
        if out.get("err").is_none() {
            same(&out["g"], &g, &format!("read #{} g", r["i"]), &mut bad);
        }
    }
    for p in root["parts"].as_array().expect("parts") {
        let pt = &p["p"];
        let got = json!([
            c::uses_cellgrid_counts(pt),
            c::uses_cellgrid_wall(pt),
            c::uses_cellgrid(pt),
            c::uses_perforate(pt),
            c::uses_cellgrid_more(pt)
        ]);
        same(&p["out"], &got, "parts", &mut bad);
    }
    for r in root["rngs"].as_array().expect("rngs") {
        let seed = r["seed"].as_f64().unwrap_or(f64::NAN);
        let mut g = c::rng(seed);
        let got: Vec<Value> = (0..6).map(|_| json!(g())).collect();
        same(&r["a"], &Value::Array(got), &format!("rng {seed}"), &mut bad);
    }
    for p in root["poisson"].as_array().expect("poisson") {
        let b = &p["box"];
        let bx = [b[0].as_f64().unwrap_or(0.0), b[1].as_f64().unwrap_or(0.0), b[2].as_f64().unwrap_or(0.0), b[3].as_f64().unwrap_or(0.0)];
        let acc = p["acc"].as_str().unwrap_or("all").to_string();
        let accept = move |q: [f64; 2]| match acc.as_str() {
            "disc" => q[0] * q[0] + q[1] * q[1] < 400.0,
            "half" => q[0] > 0.0,
            _ => true,
        };
        let got = c::poisson_points(
            p["seed"].as_f64().unwrap_or(0.0),
            bx,
            p["D"].as_f64().unwrap_or(1.0),
            &accept,
            p["max"].as_f64(),
            p["tries"].as_f64(),
        );
        same(&p["out"], &sum(&got), &format!("poisson seed {}", p["seed"]), &mut bad);
    }
    for v in root["vor"].as_array().expect("vor") {
        let seeds = arr(&v["seeds"]);
        let polys = c::voronoi_polys(&seeds, v["D"].as_f64().unwrap_or(1.0));
        let area: f64 = polys.iter().map(|p| js_area(p)).sum();
        let got = json!({"n": polys.len(), "polys": Value::Array(polys.iter().take(6).map(|p| pts(p)).collect()), "area": area, "lens": polys.iter().take(40).map(Vec::len).collect::<Vec<_>>()});
        same(&v["out"], &got, "voronoi", &mut bad);
    }
    for p in root["pointed"].as_array().expect("pointed") {
        let got = c::pointed_top(&arr(&p["poly"]), p["up"].as_f64().unwrap_or(0.0), p["oh"].as_f64().unwrap_or(0.0));
        same(&p["out"], &pts(&got), &format!("pointed up {} oh {}", p["up"], p["oh"]), &mut bad);
    }
    for p in root["clips"].as_array().expect("clips") {
        let got =
            c::clip_half(&arr(&p["poly"]), p["a"].as_f64().unwrap_or(0.0), p["b"].as_f64().unwrap_or(0.0), p["c"].as_f64().unwrap_or(0.0));
        same(&p["out"], &pts(&got), "clip", &mut bad);
    }
    let k = &root["consts"];
    same(&k["S"], &json!(c::CELL_SHAPES), "S", &mut bad);
    same(&k["L"], &json!(c::CELL_LAYOUTS), "L", &mut bad);
    same(&k["E"], &json!(c::CELL_EDGES), "E", &mut bad);
    same(&k["N"], &json!(c::CELL_ENDS), "N", &mut bad);
    same(&k["D"], &json!(c::CELL_SIDES), "D", &mut bad);
    same(&k["M"], &json!(c::MAX_CELLS), "M", &mut bad);
    same(&k["more"], &c::cellgrid_more(), "more", &mut bad);
    same(&k["defaults"], &c::cellgrid_defaults(), "defaults", &mut bad);
    same(&k["perf"], &c::perforate_defaults(), "perf", &mut bad);
    report("cellgrid", &bad);
}

fn js_area(p: &[[f64; 2]]) -> f64 {
    let mut a = 0.0;
    for i in 0..p.len() {
        let q = p[(i + 1) % p.len()];
        a += p[i][0] * q[1] - q[0] * p[i][1];
    }
    a.abs() / 2.0
}
