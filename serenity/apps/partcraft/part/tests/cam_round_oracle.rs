//! The stand-alone parts of cam-radial.js and cam-bore.js (0.17.0) against the JS: `tests/cam_round_oracle.mjs` ran them under
//! node and saved what they answered (`tests/data/cam_round_oracle.json`); every case is replayed here and compared, numbers
//! at 1e-9 (relative). Error texts are the catalog key when the Rust catalogs lack the key, as the JS (given the same
//! catalogs) answers.

use cc_part::cam_bore as bo;
use cc_part::cam_finish::CutDropper;
use cc_part::cam_paths::Path;
use cc_part::cam_radial as ra;
use cc_part::jv;
use serde_json::Value;

const DATA: &str = include_str!("data/cam_round_oracle.json");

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
fn opt(v: &Value, k: &str) -> Option<f64> {
    match v.get(k) {
        Some(x) if !x.is_null() && x.as_str() != Some("$undef") => jv::as_num(Some(x)),
        _ => None,
    }
}
fn p2(v: Option<&Value>) -> [f64; 2] {
    let a = jv::arr(v);
    [jv::as_num(a.first()).unwrap_or(f64::NAN), jv::as_num(a.get(1)).unwrap_or(f64::NAN)]
}
fn nums_of(v: Option<&Value>) -> Vec<f64> {
    jv::arr(v).iter().map(|x| jv::as_num(Some(x)).unwrap_or(f64::NAN)).collect()
}

struct Dr {
    cx: f64,
    cy: f64,
    rad2: f64,
    wave: f64,
}
impl CutDropper for Dr {
    fn r(&self) -> f64 {
        0.0
    }
    fn ok(&self, x: f64, y: f64) -> bool {
        (x - self.cx) * (x - self.cx) + (y - self.cy) * (y - self.cy) < self.rad2
    }
    fn tip(&self, x: f64, y: f64) -> f64 {
        2.0 + 0.03 * x * y - 0.012 * x * x + 0.008 * y * y + self.wave * ((x - self.cx) % 3.0 - 1.5).abs()
    }
}

fn curve(name: &str) -> Box<dyn Fn(f64) -> [f64; 2]> {
    match name {
        "circle" => Box::new(|u| [10.0 + 8.0 * (2.0 * std::f64::consts::PI * u).cos(), 8.0 + 8.0 * (2.0 * std::f64::consts::PI * u).sin()]),
        "line" => Box::new(|u| [-5.0 + 40.0 * u, 8.0]),
        "wave" => Box::new(|u| [30.0 * u, 8.0 + 5.0 * (12.0 * u).sin()]),
        _ => {
            let s = ra::spiral_curve([10.0, 8.0], 0.0, 12.0, 1.5, 1.0).expect("spiral");
            Box::new(move |u| s.at(u))
        }
    }
}

fn answer(c: &Value) -> Result<Value, String> {
    let f = c.get("fn").and_then(Value::as_str).unwrap_or("");
    let i = dec(c.get("input").unwrap_or(&Value::Null));
    Ok(match f {
        "roundArea" => {
            let b = &i["box"];
            let mut p = i["p"].clone();
            if let Value::Object(m) = &mut p {
                m.retain(|_, v| v.as_str() != Some("$undef"));
            }
            let a = ra::round_area(nums3(b.get("min")), nums3(b.get("max")), &p)?;
            jv::obj(vec![("c", jv::pt2(a.c)), ("rIn", jv::num(a.r_in)), ("rOut", jv::num(a.r_out))])
        }
        "radialSpokes" => {
            let sp = ra::radial_spokes(
                n(&i, "angle"),
                n(&i, "rOut"),
                n(&i, "rIn"),
                n(&i, "s"),
                opt(&i, "start").unwrap_or(0.0),
                opt(&i, "sweep").unwrap_or(360.0),
            )?;
            Value::Array(sp.iter().map(|s| jv::obj(vec![("a", jv::num(s.a)), ("r0", jv::num(s.r0))])).collect())
        }
        "spiralCurve" => {
            let s = ra::spiral_curve(p2(i.get("c")), n(&i, "rIn"), n(&i, "rOut"), n(&i, "pitch"), n(&i, "sense"))?;
            jv::obj(vec![
                ("total", jv::num(s.total)),
                ("turns", jv::num(s.turns)),
                ("at", Value::Array([0.0, 0.01, 0.1, 0.33, 0.5, 0.77, 0.999, 1.0].iter().map(|&u| jv::pt2(s.at(u))).collect())),
                ("radius", jv::nums(&[0.0, 0.5, 1.0, 2.0, 3.7, 40.0, 1e4].iter().map(|&w| s.radius(w)).collect::<Vec<_>>())),
            ])
        }
        "cutCurve" => {
            let d = nums_of(i.get("dr"));
            let dr = Dr { cx: d[1], cy: d[2], rad2: d[3], wave: d[4] };
            let tol = opt(&i, "tol").unwrap_or(0.01);
            let cv = curve(i["cn"].as_str().unwrap_or(""));
            let out = ra::cut_curve(&dr, &*cv, n(&i, "n"), tol);
            Value::Array(out.iter().map(|l| Value::Array(l.iter().map(|p| jv::nums(p)).collect())).collect())
        }
        "minorDiameter" => jv::num(bo::minor_diameter(n(&i, "d"), n(&i, "p"), jv::truthy(i.get("inside")))),
        "boreRadii" => jv::nums(&bo::bore_radii(n(&i, "f"), n(&i, "c"), n(&i, "s"))),
        "levelsOf" => {
            let p = &i["params"];
            let l = bo::levels_of(p, n(&i, "st"), n(&i["h"], "top"), n(&i["h"], "bottom"), opt(&i, "clamp"));
            jv::obj(vec![
                ("clearance", jv::num(l.clearance)),
                ("retract", jv::num(l.retract)),
                ("top", jv::num(l.top)),
                ("bottom", jv::num(l.bottom)),
                ("feed", jv::num(l.feed)),
            ])
        }
        "pickedRounds" => {
            let infos = jv::arr(i.get("infos"));
            let faces: Vec<Value> = jv::arr(i.get("names")).iter().map(|nm| jv::obj(vec![("name", nm.clone())])).collect();
            let idx = |r: &Value| if jv::s(r, "name") == "gone" { -1 } else { jv::s(r, "name").parse::<i64>().unwrap_or(-1) };
            let info = |k: i64| infos.get(k as usize).filter(|v| !v.is_null()).cloned();
            let out = bo::picked_rounds(&faces, jv::truthy(i.get("bosses")), &idx, &info)?;
            Value::Array(out)
        }
        "leadHalf" => {
            let mut pa = Path::new();
            pa.rapid(0.0, 0.0, 5.0);
            bo::lead_half(
                &mut pa,
                p2(i.get("c")),
                n(&i, "rho"),
                n(&i, "a"),
                n(&i, "z"),
                jv::truthy(i.get("ccw")),
                n(&i, "f"),
                jv::truthy(i.get("out")),
            );
            jv::obj(vec![("moves", Value::Array(pa.moves.clone())), ("pos", pa.pos.map(|p| jv::nums(&p)).unwrap_or(Value::Null))])
        }
        _ => return Err(format!("unknown fn {f}")),
    })
}
fn nums3(v: Option<&Value>) -> [f64; 3] {
    let a = nums_of(v);
    [a[0], a[1], a[2]]
}

#[test]
fn cam_round_matches_the_js() {
    let cases: Vec<Value> = serde_json::from_str(DATA).expect("oracle json");
    let mut bad = Vec::new();
    let mut checked = 0;
    for (k, c) in cases.iter().enumerate() {
        let fname = c.get("fn").and_then(Value::as_str).unwrap_or("");
        if fname == "curves" {
            continue;
        }
        checked += 1;
        let expect = dec(c.get("out").unwrap_or(&Value::Null));
        match (expect.get("error"), answer(c)) {
            (Some(e), Err(g)) => {
                if e.as_str() != Some(g.as_str()) {
                    bad.push(format!("case {k} {fname}: error {g} != {e}"));
                }
            }
            (Some(e), Ok(v)) => bad.push(format!("case {k} {fname}: JS threw {e}, Rust gave {v}")),
            (None, Err(e)) => bad.push(format!("case {k} {fname}: Rust error {e}")),
            (None, Ok(v)) => close(&v, expect.get("ok").unwrap_or(&Value::Null), &format!("case {k} {fname}"), &mut bad),
        }
    }
    assert!(checked > 90, "only {checked} cases");
    bad.truncate(25);
    assert!(bad.is_empty(), "{} mismatches:\n{}", bad.len(), bad.join("\n"));
}
