//! cam-sim.js (0.17.0) against the JS: `tests/cam_sim_oracle.mjs` ran it under node and saved what it answered
//! (`tests/data/cam_sim_oracle.json`); every case is replayed here and compared, numbers at 1e-9 (relative).

use cc_part::cam_sim as sm;
use cc_part::jv;
use serde_json::Value;

const DATA: &str = include_str!("data/cam_sim_oracle.json");

fn close(a: &Value, b: &Value, path: &str, bad: &mut Vec<String>) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap_or(f64::NAN), y.as_f64().unwrap_or(f64::NAN));
            if x == y || (x.is_nan() && y.is_nan()) {
                return;
            }
            if (x - y).abs() > 1e-9 * 1.0_f64.max(x.abs()).max(y.abs()) || x.is_nan() != y.is_nan() {
                bad.push(format!("{path}: {x} != {y}"));
            }
        }
        (Value::Array(x), Value::Array(y)) => {
            if x.len() != y.len() {
                bad.push(format!("{path}: length {} != {}", x.len(), y.len()));
                return;
            }
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                close(p, q, &format!("{path}[{i}]"), bad);
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            let mut kx: Vec<&String> = x.keys().collect();
            let mut ky: Vec<&String> = y.keys().collect();
            kx.sort();
            ky.sort();
            if kx != ky {
                bad.push(format!("{path}: keys {kx:?} != {ky:?}"));
                return;
            }
            for (k, v) in x {
                if let Some(w) = y.get(k) {
                    close(v, w, &format!("{path}.{k}"), bad);
                }
            }
        }
        _ => {
            if a != b {
                bad.push(format!("{path}: {a} != {b}"));
            }
        }
    }
}

/// The oracle's spelling back to values: "$NaN" … to numbers.
fn dec(v: &Value) -> Value {
    match v {
        Value::String(s) if s == "$NaN" => jv::num(f64::NAN),
        Value::String(s) if s == "$Inf" => jv::num(f64::INFINITY),
        Value::String(s) if s == "$-Inf" => jv::num(f64::NEG_INFINITY),
        Value::Array(a) => Value::Array(a.iter().map(|x| if x.as_str() == Some("$undef") { Value::Null } else { dec(x) }).collect()),
        Value::Object(m) => {
            Value::Object(m.iter().filter(|(_, x)| x.as_str() != Some("$undef")).map(|(k, x)| (k.clone(), dec(x))).collect())
        }
        _ => v.clone(),
    }
}
fn n(v: &Value, k: &str) -> f64 {
    jv::n(v, k)
}
fn f64s(v: Option<&Value>) -> Vec<f64> {
    jv::arr(v).iter().map(|x| jv::as_num(Some(x)).unwrap_or(f64::NAN)).collect()
}
fn p3(v: Option<&Value>) -> [f64; 3] {
    let a = f64s(v);
    [a[0], a[1], a[2]]
}
fn grid_of(g: &Value) -> sm::SimGrid {
    sm::SimGrid {
        nx: n(g, "nx") as usize,
        ny: n(g, "ny") as usize,
        x0: n(g, "x0"),
        y0: n(g, "y0"),
        cell: n(g, "cell"),
        top: n(g, "top"),
        bottom: n(g, "bottom"),
        tol_v: n(g, "tolV"),
        z: f64s(g.get("z")),
        in_stock: f64s(g.get("inStock")).iter().map(|&v| v as u8).collect(),
        part_heights: f64s(g.get("hp")),
    }
}
fn nums_json<T: Copy + Into<f64>>(v: &[T]) -> Value {
    Value::Array(v.iter().map(|&x| jv::num(x.into())).collect())
}
fn mesh_json(m: &sm::Mesh) -> Value {
    let mut o = jv::obj(vec![("positions", nums_json(&m.positions)), ("indices", nums_json(&m.indices))]);
    if let Some(c) = &m.colors {
        jv::set(&mut o, "colors", nums_json(c));
    }
    o
}

fn answer(c: &Value, ctx: &Value) -> Result<Value, String> {
    let f = c.get("fn").and_then(Value::as_str).unwrap_or("");
    let i = dec(c.get("input").unwrap_or(&Value::Null));
    let grid = |k: &str| grid_of(&ctx["grids"][i[k].as_str().unwrap_or("")]);
    Ok(match f {
        "bothSides" | "bothSidesMesh" => {
            let (a, b) = (grid("a"), grid("b"));
            let about = i["about"].as_str().unwrap_or("x");
            let r = sm::both_sides(&a, &b, about);
            if f == "bothSides" {
                jv::obj(vec![
                    ("remaining", jv::num(r.remaining)),
                    ("maxLeft", jv::num(r.max_left)),
                    ("volume", jv::num(r.volume)),
                    ("empty", jv::unum(r.empty)),
                ])
            } else {
                let step = n(&i, "step") as usize;
                let m = r.mesh(&a, step, i["colors"] == Value::Bool(true), n(&i, "scale"));
                if step == 1 {
                    jv::obj(vec![
                        ("npos", jv::unum(m.positions.len())),
                        ("nidx", jv::unum(m.indices.len())),
                        ("sumPos", jv::num(m.positions.iter().fold(0.0, |s, &v| s + f64::from(v)))),
                        ("sumIdx", jv::num(m.indices.iter().fold(0.0, |s, &v| s + f64::from(v)))),
                    ])
                } else {
                    mesh_json(&m)
                }
            }
        }
        "mirrorCell" => {
            let g = grid("a");
            jv::unum(sm::mirror_cell(g.nx, g.ny, n(&i, "i") as usize, n(&i, "j") as usize, i["about"].as_str().unwrap_or("x")))
        }
        "colorAt" => {
            let g = grid("a");
            jv::nums(&g.color_at(n(&i, "dev"), n(&i, "scale")))
        }
        "cornerSpeed" => jv::num(sm::corner_speed(p3(i.get("into")), p3(i.get("out")), n(&i, "accel"), n(&i, "tol"))),
        "planRun" => {
            let run: Vec<sm::RunMove> = jv::arr(i.get("mv"))
                .iter()
                .map(|m| sm::RunMove { l: n(m, "L"), v: n(m, "v"), into: p3(m.get("into")), out: p3(m.get("out")) })
                .collect();
            jv::nums(&sm::plan_run(&run, n(&i, "accel"), n(&i, "tol")))
        }
        "planLimits" => {
            let m = i.get("m").filter(|v| !v.is_null());
            // `'5' > 0` is true in JS: numeric strings count (the decoder gives them as strings)
            let m2 = m.map(|m| {
                let mut o = m.clone();
                for k in ["accel", "cornerTol"] {
                    if let Some(s) = m.get(k).and_then(Value::as_str) {
                        jv::set(&mut o, k, jv::num(s.parse::<f64>().unwrap_or(f64::NAN)));
                    }
                }
                o
            });
            match sm::plan_limits(m2.as_ref()) {
                Some((a, t)) => {
                    // a numeric string passes `> 0` in the JS and is handed back as the string it was
                    let was_str = m.and_then(|m| m.get("accel")).is_some_and(Value::is_string);
                    let (va, vt) = if was_str { (Value::String(js_str(a)), Value::String(js_str(t))) } else { (jv::num(a), jv::num(t)) };
                    jv::obj(vec![("accel", va), ("tol", vt)])
                }
                None => Value::Null,
            }
        }
        "tangents" => {
            let s = &i["s"];
            let (a, b) = (p3(s.get("a")), p3(s.get("b")));
            let l0 = js_hyp3(b[0] - a[0], b[1] - a[1], b[2] - a[2]);
            let l1 = if l0 == 0.0 { 1.0 } else { l0 };
            let l = if s["k"] == "arc" { l1 + 1.0 } else { l1 };
            let (x, y) = sm::tangents(s, l);
            Value::Array(vec![jv::nums(&x), jv::nums(&y)])
        }
        "cycleTime" => {
            let prog = &ctx["progs"][i["pn"].as_str().unwrap_or("")];
            let setup = jv::obj(vec![("machine", ctx["machines"][i["mn"].as_str().unwrap_or("")].clone())]);
            sm::cycle_time(prog, &setup).map_err(|e| format!("{e:?}"))?
        }
        "plannedMinutes" | "plainMinutes" => {
            let prog = &ctx["progs"][i["pn"].as_str().unwrap_or("")];
            let ph = &jv::arr(prog.get("paths"))[n(&i, "k") as usize];
            let segs = cc_part::cam_paths::segments_017(std::slice::from_ref(ph), None).map_err(|e| format!("{e:?}"))?;
            if f == "plannedMinutes" {
                let (fd, rp) = sm::planned_minutes(ph, &segs, 5000.0, (n(&i, "accel"), n(&i, "tol")));
                jv::obj(vec![("feed", jv::num(fd)), ("rap", jv::num(rp))])
            } else {
                let s = &segs[n(&i, "i") as usize];
                jv::num(sm::plain_minutes(ph, s, cc_part::cam_paths::seg_length(s)))
            }
        }
        _ => return Err(format!("unknown fn {f}")),
    })
}
fn js_str(x: f64) -> String {
    cc_part::js::num_str(x)
}
fn js_hyp3(a: f64, b: f64, c: f64) -> f64 {
    cc_part::js::hypot3(a, b, c)
}

#[test]
fn cam_sim_matches_the_js() {
    let cases: Vec<Value> = serde_json::from_str(DATA).expect("oracle json");
    let find = |name: &str| {
        cases
            .iter()
            .find(|c| c.get("fn").and_then(Value::as_str) == Some(name))
            .and_then(|c| dec(&c["out"])["ok"].clone().into())
            .unwrap_or(Value::Null)
    };
    let machines = jv::obj(vec![
        ("plain", jv::obj(vec![("rapid", jv::num(5000.0)), ("toolChange", jv::num(12.0))])),
        (
            "accel",
            jv::obj(vec![
                ("rapid", jv::num(5000.0)),
                ("toolChange", jv::num(12.0)),
                ("accel", jv::num(800.0)),
                ("cornerTol", jv::num(0.05)),
            ]),
        ),
        (
            "soft",
            jv::obj(vec![("rapid", jv::num(8000.0)), ("toolChange", jv::num(6.0)), ("accel", jv::num(100.0)), ("cornerTol", jv::num(1.0))]),
        ),
        ("half", jv::obj(vec![("rapid", jv::num(3000.0)), ("toolChange", jv::num(0.0)), ("accel", jv::num(500.0))])),
    ]);
    let ctx = jv::obj(vec![("grids", find("grids")), ("progs", find("progs")), ("machines", machines)]);
    let mut bad = Vec::new();
    let mut checked = 0;
    for (k, c) in cases.iter().enumerate() {
        let fname = c.get("fn").and_then(Value::as_str).unwrap_or("");
        if matches!(fname, "grids" | "progs") {
            continue;
        }
        checked += 1;
        let expect = dec(c.get("out").unwrap_or(&Value::Null));
        match (expect.get("error"), answer(c, &ctx)) {
            (Some(_), Err(_)) => {}
            (Some(e), Ok(v)) => bad.push(format!("case {k} {fname}: JS threw {e}, Rust gave {v}")),
            (None, Err(e)) => bad.push(format!("case {k} {fname}: Rust error {e}")),
            (None, Ok(v)) => close(&v, expect.get("ok").unwrap_or(&Value::Null), &format!("case {k} {fname}"), &mut bad),
        }
    }
    assert!(checked > 350, "only {checked} cases");
    bad.truncate(25);
    assert!(bad.is_empty(), "{} mismatches:\n{}", bad.len(), bad.join("\n"));
}
