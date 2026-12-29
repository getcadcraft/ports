//! print-warp.js (0.17.0) against the JS: `tests/print_warp_oracle.mjs` ran the Warp estimate, its helpers and hostile inputs under
//! node: `node tests/print_warp_oracle.mjs <partcraft-0.17.0>/app > tests/data/print_warp_oracle.json`.
//! Long arrays are compared by their summary (count, NaN count, sum, weighted sum, min, max, first and last five).

mod common;

use cc_part::print_warp as pw;
use cc_part::voxel::TriMesh;
use common::compare;
use serde_json::{Map, Value, json};

const DATA: &str = include_str!("data/print_warp_oracle.json");

fn nj(x: f64) -> Value {
    if x.is_finite() { json!(x) } else { Value::Null }
}
fn arr(v: &[f64]) -> Value {
    Value::Array(v.iter().map(|&x| nj(x)).collect())
}
fn summ(v: &[f64]) -> Value {
    let fin: Vec<f64> = v.iter().copied().filter(|x| x.is_finite()).collect();
    let (mut sum, mut w) = (0.0, 0.0);
    for (i, &x) in v.iter().enumerate() {
        if x.is_finite() {
            sum += x;
            w += x * ((i % 7) + 1) as f64;
        }
    }
    let mn = fin.iter().copied().fold(f64::INFINITY, f64::min);
    let mx = fin.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    json!({"n": v.len(), "nan": v.len() - fin.len(), "sum": sum, "wsum": w,
        "min": if fin.is_empty() { Value::Null } else { json!(mn) }, "max": if fin.is_empty() { Value::Null } else { json!(mx) },
        "first": arr(&v[..v.len().min(5)]), "last": arr(&v[v.len().saturating_sub(5)..])})
}
fn s32(v: &[f32]) -> Value {
    summ(&v.iter().map(|&x| f64::from(x)).collect::<Vec<_>>())
}
fn at(a: Option<[f64; 3]>) -> Value {
    a.map_or(Value::Null, |p| arr(&p))
}
fn mesh_of(v: &Value) -> TriMesh {
    let f =
        |k: &str| -> Vec<f64> { v[k].as_array().map(|a| a.iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect()).unwrap_or_default() };
    TriMesh { positions: f("positions"), indices: f("indices").iter().map(|&x| x as usize).collect(), tri_face: None }
}
fn own_figures(v: &Value) -> [Option<f64>; 5] {
    let g = |k: &str| v.get(k).and_then(Value::as_f64);
    [g("E"), g("nu"), g("alpha"), g("tset"), g("bed")]
}
fn opts_run(a: &Value) -> Result<Value, String> {
    let mesh = mesh_of(&a["mesh"]);
    let o = a.get("opts").cloned().unwrap_or(json!({}));
    let mut opts = pw::WarpOpts::default();
    match o.get("material") {
        Some(Value::String(s)) => opts.material = pw::MaterialSpec::Key(s.clone()),
        Some(m @ Value::Object(_)) => opts.material = pw::MaterialSpec::Own(own_figures(m)),
        _ => {}
    }
    if let Some(f) = o.get("figures") {
        // a figure that is not a number is as good as missing
        opts.figures = Some(own_figures(f));
    }
    let num = |k: &str| o.get(k).and_then(Value::as_f64);
    if let Some(x) = num("layer") {
        opts.layer = x;
    }
    if let Some(x) = num("roomT") {
        opts.room_t = x;
    }
    if let Some(x) = num("bedT") {
        opts.bed_t = Some(x);
    }
    if let Some(x) = num("steps") {
        opts.steps = x;
    }
    if let Some(x) = num("cell") {
        opts.cell = x;
    }
    if let Some(x) = num("maxElements") {
        opts.max_elements = x as usize;
    }
    if let Some(s) = o.get("hold").and_then(Value::as_str) {
        opts.hold = s.to_string();
    }
    let c = a.get("shrinkConst").and_then(Value::as_f64);
    let ramp = a.get("shrinkRamp").and_then(Value::as_bool).unwrap_or(false);
    let f_const = move |_b: usize, _z: f64| c.unwrap_or(0.0);
    let f_ramp = |b: usize, z: f64| 20.0 - 3.0 * b as f64 + z;
    if c.is_some() {
        opts.shrink = Some(&f_const);
    }
    if ramp {
        opts.shrink = Some(&f_ramp);
    }
    pw::warp_estimate(&mesh, &opts, None, None).map(|r| res(&r))
}
fn res(r: &pw::Warp) -> Value {
    let mut o = Map::new();
    o.insert("estimate".into(), json!(true));
    o.insert("material".into(), json!(r.material));
    o.insert(
        "figures".into(),
        json!({"E": r.figures.e, "nu": r.figures.nu, "alpha": r.figures.alpha, "tset": r.figures.tset, "bed": r.figures.bed}),
    );
    o.insert("bedT".into(), nj(r.bed_t));
    o.insert("roomT".into(), nj(r.room_t));
    o.insert("hold".into(), json!(r.hold));
    o.insert("cell".into(), nj(r.cell));
    o.insert("bands".into(), json!(r.bands));
    o.insert("layer".into(), nj(r.layer));
    o.insert("layersPerBand".into(), nj(r.layers_per_band));
    o.insert("cubes".into(), json!(r.cubes));
    o.insert("nodes".into(), json!(r.nodes));
    o.insert("floating".into(), json!(r.floating));
    o.insert("size".into(), arr(&r.size));
    o.insert("longest".into(), nj(r.longest));
    o.insert("bend".into(), nj(r.bend));
    o.insert("bendShare".into(), nj(r.bend_share));
    o.insert("bendAt".into(), at(r.bend_at));
    o.insert("flatness".into(), nj(r.flatness));
    o.insert("move".into(), nj(r.movement));
    o.insert("maxStressOn".into(), nj(r.max_stress_on));
    o.insert("maxStressOff".into(), nj(r.max_stress_off));
    o.insert("maxStressAt".into(), at(r.max_stress_at));
    let b = &r.bed;
    o.insert(
        "bed".into(),
        json!({"nodes": summ(&b.nodes.iter().map(|&n| n as f64).collect::<Vec<_>>()), "pull": s32(&b.pull), "maxPull": nj(b.max_pull), "at": at(b.at),
            "tensionShare": nj(b.tension_share), "cornerPull": nj(b.corner_pull), "cornerAt": at(b.corner_at), "limit": nj(b.limit), "loose": b.loose}),
    );
    o.insert(
        "steps".into(),
        Value::Array(
            r.steps
                .iter()
                .map(|s| {
                    json!({"band": s.band, "z": nj(s.z), "drop": nj(s.drop), "cubes": s.cubes, "bend": nj(s.bend), "bendAt": at(s.bend_at), "move": nj(s.movement),
                        "maxStressOn": nj(s.max_stress_on), "maxStressOff": nj(s.max_stress_off), "onU": s32(&s.on.u), "onStress": s32(&s.on.stress),
                        "offU": s32(&s.off.u), "offStress": s32(&s.off.stress)})
                })
                .collect(),
        ),
    );
    o.insert("iterations".into(), json!(r.iterations));
    o.insert(
        "grid".into(),
        json!({"h": nj(r.grid_h), "nx": r.grid_n[0], "ny": r.grid_n[1], "nz": r.grid_n[2], "origin": arr(&r.grid_origin)}),
    );
    o.insert("bandOf".into(), summ(&r.band_of.iter().map(|&x| f64::from(x)).collect::<Vec<_>>()));
    Value::Object(o)
}
fn plate() -> TriMesh {
    let q =
        [0.0, 0.0, 0.0, 30.0, 0.0, 0.0, 30.0, 10.0, 0.0, 0.0, 10.0, 0.0, 0.0, 0.0, 2.0, 30.0, 0.0, 2.0, 30.0, 10.0, 2.0, 0.0, 10.0, 2.0];
    let quads = [[0usize, 4, 7, 3], [1, 2, 6, 5], [0, 1, 5, 4], [3, 7, 6, 2], [0, 3, 2, 1], [4, 5, 6, 7]];
    let mut idx = Vec::new();
    for [a, b, c, d] in quads {
        idx.extend_from_slice(&[a, b, c, a, c, d]);
    }
    TriMesh { positions: q.to_vec(), indices: idx, tri_face: None }
}

#[test]
fn print_warp_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let cases = root["cases"].as_array().expect("cases");
    let mut bad = Vec::new();
    let mut missing = 0usize;
    for (i, c) in cases.iter().enumerate() {
        let op = c["op"].as_str().unwrap_or("");
        let a = &c["args"];
        let got: Result<Value, String> = match (op, c["name"].as_str().unwrap_or("")) {
            ("warp", _) => opts_run(a),
            (_, "autoCell") => Ok(json!([
                pw::auto_cell(800.0, [30.0, 10.0, 2.0]),
                pw::auto_cell(1e6, [100.0, 100.0, 100.0]),
                pw::auto_cell(5.0, [1.0, 1.0, 5.0]),
                pw::auto_cell(1234.5, [10.0, 10.0, 12.345])
            ])),
            (_, "settleTemperature") => Ok(json!([
                pw::settle_temperature(0.0, 60.0, 23.0),
                pw::settle_temperature(5.0, 60.0, 23.0),
                pw::settle_temperature(20.0, 100.0, 20.0),
                pw::settle_temperature(-3.0, 60.0, 23.0)
            ])),
            (_, "figuresOf") => {
                let f = |x: Option<pw::Figures>| {
                    x.map_or(Value::Null, |f| json!({"E": f.e, "nu": f.nu, "alpha": f.alpha, "tset": f.tset, "bed": f.bed}))
                };
                let key = |k: &str| pw::MaterialSpec::Key(k.into());
                Ok(json!([
                    f(pw::figures_of(&key("PLA"), None)),
                    f(pw::figures_of(&key("X"), None)),
                    f(pw::figures_of(&pw::MaterialSpec::Own([Some(1.0), Some(0.0), Some(0.0), Some(-60.0), Some(200.0)]), None)),
                    f(pw::figures_of(&pw::MaterialSpec::Own([Some(0.0); 5]), None)),
                    f(pw::figures_of(&key("ABS"), Some(&[Some(5000.0), None, None, None, Some(500.0)]))),
                    f(pw::figures_of(&key("PC"), Some(&[None, Some(f64::NAN), None, Some(f64::INFINITY), None]))),
                ]))
            }
            (_, "meshVolume") => {
                let m = mesh_of(&a["mesh"]);
                let two = {
                    let mut t = plate();
                    t.positions = vec![
                        0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 2.0, 0.0, 0.0, 2.0, 0.0, 0.0, 0.0, 3.0, 1.0, 0.0, 3.0, 1.0, 2.0, 3.0, 0.0, 2.0,
                        3.0,
                    ];
                    t
                };
                let both = {
                    let mut t = two.clone();
                    let o = t.positions.len() / 3;
                    t.positions.extend_from_slice(&[
                        5.0, 5.0, 5.0, 6.0, 5.0, 5.0, 6.0, 6.0, 5.0, 5.0, 6.0, 5.0, 5.0, 5.0, 6.0, 6.0, 5.0, 6.0, 6.0, 6.0, 6.0, 5.0, 6.0,
                        6.0,
                    ]);
                    let idx2: Vec<usize> = two.indices.iter().map(|&i| i + o).collect();
                    t.indices.extend(idx2);
                    t
                };
                Ok(json!([pw::mesh_volume(&m), pw::mesh_volume(&both), pw::warp_signature(&m)]))
            }
            (_, "warpSummary") => {
                let mut opts = pw::WarpOpts::default();
                opts.cell = 1.0;
                opts.steps = 3.0;
                pw::warp_estimate(&plate(), &opts, None, None).map(|r| pw::warp_summary(&r))
            }
            (_, "recallWarp") => {
                pw::remember_warp("a", json!({"x": 1}), "sig");
                pw::remember_warp("b", json!({"x": 2}), "sig2");
                let r = |k: &str, s: &str| pw::recall_warp(k, s).unwrap_or(Value::Null);
                Ok(json!([r("a", "sig"), r("a", "other"), r("b", "sig2"), r("zz", "sig")]))
            }
            (o, n) => Err(format!("unknown op {o} {n}")),
        };
        compare(i, &format!("{op} {}", c["name"].as_str().unwrap_or("")), &c["out"], got, &mut bad, &mut missing);
    }
    eprintln!("error texts that differ only in wording (catalog keys missing from the Rust catalogs): {missing}");
    assert!(bad.is_empty(), "{} differences, first: {:#?}", bad.len(), &bad[..bad.len().min(15)]);
    assert!(cases.len() >= 25, "{} cases", cases.len());
}
