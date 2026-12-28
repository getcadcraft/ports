//! The stand-alone parts of cam-finish.js (0.17.0) against the JS: `tests/cam_finish_oracle.mjs` ran them under node and
//! saved what they answered (`tests/data/cam_finish_oracle.json`); every case is replayed here and compared, numbers at 1e-9
//! (relative).

use cc_part::cam_finish as fi;
use cc_part::cam_paths::Path;
use cc_part::jv;
use serde_json::Value;

const DATA: &str = include_str!("data/cam_finish_oracle.json");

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
        Some(x) if !x.is_null() => jv::as_num(Some(x)),
        _ => None,
    }
}
fn p3(v: Option<&Value>) -> [f64; 3] {
    let a = jv::arr(v);
    let g = |i: usize| a.get(i).and_then(|x| jv::as_num(Some(x))).unwrap_or(f64::NAN);
    [g(0), g(1), g(2)]
}
fn p3s(v: Option<&Value>) -> Vec<[f64; 3]> {
    jv::arr(v).iter().map(|p| p3(Some(p))).collect()
}
fn p3_json(l: &[[f64; 3]]) -> Value {
    Value::Array(l.iter().map(|p| jv::nums(p)).collect())
}

struct Dr {
    r: f64,
    cx: f64,
    cy: f64,
    rad2: f64,
    wave: f64,
}
impl fi::CutDropper for Dr {
    fn r(&self) -> f64 {
        self.r
    }
    fn ok(&self, x: f64, y: f64) -> bool {
        (x - self.cx) * (x - self.cx) + (y - self.cy) * (y - self.cy) < self.rad2
    }
    fn tip(&self, x: f64, y: f64) -> f64 {
        2.0 + 0.03 * x * y - 0.012 * x * x + 0.008 * y * y + self.wave * ((x - self.cx) % 3.0 - 1.5).abs()
    }
}
fn dr_of(v: &Value) -> Dr {
    let a = jv::arr(Some(v));
    let g = |i: usize| jv::as_num(a.get(i)).unwrap_or(f64::NAN);
    Dr { r: g(0), cx: g(1), cy: g(2), rad2: g(3), wave: g(4) }
}
fn model_h(name: &str) -> (fn(f64, f64) -> f64, [f64; 3], [f64; 3]) {
    match name {
        "hill" => (
            |x, y| {
                if (x - 10.0).powi(2) + (y - 8.0).powi(2) < 49.0 {
                    6.0 - 0.04 * ((x - 10.0) * (x - 10.0) + (y - 8.0) * (y - 8.0))
                } else {
                    f64::NEG_INFINITY
                }
            },
            [0.0, 0.0, 0.0],
            [20.0, 16.0, 6.0],
        ),
        "box" => (|_, _| 4.0, [0.0, 0.0, 0.0], [12.0, 9.0, 4.0]),
        "ring" => (
            |x, y| {
                let r2 = (x - 10.0) * (x - 10.0) + (y - 10.0) * (y - 10.0);
                if r2 < 81.0 && r2 > 16.0 { 3.0 + 0.01 * x } else { f64::NEG_INFINITY }
            },
            [0.0, 0.0, 0.0],
            [20.0, 20.0, 4.0],
        ),
        _ => (|x, y| if x < 15.0 { 0.3 * x + 0.1 * y } else { f64::NEG_INFINITY }, [0.0, 0.0, 0.0], [20.0, 10.0, 6.0]),
    }
}

fn answer(c: &Value, ctx: &Value) -> Result<Value, String> {
    let f = c.get("fn").and_then(Value::as_str).unwrap_or("");
    let i = dec(c.get("input").unwrap_or(&Value::Null));
    Ok(match f {
        "grownTool" => fi::grown_tool(
            &i["tool"],
            match i.get("leave") {
                Some(v) => jv::as_num(Some(v)).unwrap_or(f64::NAN),
                None => f64::NAN,
            },
        ),
        "cuspHeight" => jv::num(fi::cusp_height(n(&i, "R"), n(&i, "s"))),
        "spacingFor" => jv::num(fi::spacing_for(n(&i, "R"), n(&i, "h"))),
        "perpDeviation" => jv::num(fi::perp_deviation(p3(i.get("a")), p3(i.get("b")), p3(i.get("p")))),
        "simplify" => p3_json(&fi::simplify(&p3s(i.get("pts")), n(&i, "eps"))),
        "thin" => p3_json(&fi::thin(&p3s(i.get("pts")), n(&i, "eps"))),
        "finishHeights" => {
            let h = fi::finish_heights(&i["params"], n(&i, "top"), opt(&i, "clampZ"));
            jv::obj(vec![("clearance", jv::num(h.clearance)), ("retract", jv::num(h.retract)), ("floor", jv::num(h.floor))])
        }
        "cutLine" => {
            let dr = dr_of(&ctx["drs"][i["name"].as_str().unwrap_or("")]);
            let a = p3(i.get("a"));
            let b = p3(i.get("b"));
            let r = fi::cut_line(&dr, [a[0], a[1]], [b[0], b[1]], n(&i, "tol"), n(&i, "ds"));
            Value::Array(r.iter().map(|l| p3_json(l)).collect())
        }
        "emitRuns" => {
            let dr = dr_of(&ctx["drs"][if i["dn"] == "smooth" { "smooth" } else { "rough" }]);
            let runs: Vec<Vec<[f64; 3]>> =
                jv::arr(ctx["runsets"].get(i["rn"].as_str().unwrap_or(""))).iter().map(|r| p3s(Some(r))).collect();
            let mut pa = Path::new();
            if i["withPos"] == Value::Bool(true) {
                pa.rapid(0.0, 0.0, 9.0);
            }
            let sk = n(&i, "sk") as usize;
            let stock = move |x: f64, _y: f64, _r: f64| match sk {
                0 => 10.0,
                1 => 2.5,
                _ => 3.4 + 0.1 * x,
            };
            let ectx = fi::EmitCtx { feed: 800.0, plunge: 200.0, tool_d: 2.0 * dr.r, retract: 6.0, clearance: 12.0, stock_at: &stock };
            let warn = fi::emit_runs(&runs, &ectx, &mut pa, &dr, 0.02, n(&i, "linkMax"));
            jv::obj(vec![
                ("moves", Value::Array(pa.moves.clone())),
                ("pos", pa.pos.map(|p| jv::nums(&p)).unwrap_or(Value::Null)),
                ("warns", Value::Array(warn.into_iter().map(Value::String).collect())),
            ])
        }
        "surfaceDistance" | "isoLines" => {
            let mn = i["mn"].as_str().unwrap_or("");
            if mn == "capped" {
                let (hf, lo, hi) = model_h("box");
                let r = fi::surface_distance(lo, hi, &hf, 0.05, true, 5000.0);
                return Ok(jv::obj(vec![("nx", jv::unum(r.nx)), ("ny", jv::unum(r.ny)), ("c", jv::num(r.c))]));
            }
            let (hf, lo, hi) = model_h(mn);
            let r = fi::surface_distance(lo, hi, &hf, n(&i, "c"), i["from"] == "top", 1.5e6);
            if f == "surfaceDistance" {
                let fin: Vec<f64> = r.g.iter().copied().filter(|v| *v < f64::INFINITY).collect();
                let len = r.g.len();
                jv::obj(vec![
                    ("nx", jv::unum(r.nx)),
                    ("ny", jv::unum(r.ny)),
                    ("c", jv::num(r.c)),
                    ("x0", jv::num(r.x0)),
                    ("y0", jv::num(r.y0)),
                    ("top", jv::num(r.top)),
                    ("nfin", jv::unum(fin.len())),
                    ("sum", jv::num(fin.iter().fold(0.0, |s, v| s + v))),
                    ("max", jv::num(fin.iter().fold(f64::NEG_INFINITY, |s, &v| s.max(v)))),
                    ("sample", jv::nums(&[0usize, 7, 33, 100, 211].iter().map(|k| r.g[k % len]).collect::<Vec<_>>())),
                    ("hsum", jv::num(r.h.iter().filter(|v| **v > f64::NEG_INFINITY).fold(0.0, |s, v| s + v))),
                ])
            } else {
                let ls = fi::iso_lines(&r, n(&i, "level"));
                let pj = |p: &[f64; 2]| jv::pt2(*p);
                let all = if !ls.is_empty() && ls.len() <= 2 && ls[0].len() < 80 {
                    Value::Array(ls.iter().map(|l| Value::Array(l.iter().map(pj).collect())).collect())
                } else {
                    Value::Null
                };
                jv::obj(vec![
                    ("n", jv::unum(ls.len())),
                    ("lens", jv::nums(&ls.iter().map(|l| l.len() as f64).collect::<Vec<_>>())),
                    (
                        "sums",
                        Value::Array(
                            ls.iter()
                                .map(|l| jv::pt2([l.iter().fold(0.0, |s, p| s + p[0]), l.iter().fold(0.0, |s, p| s + p[1])]))
                                .collect(),
                        ),
                    ),
                    ("first", Value::Array(ls.iter().map(|l| pj(&l[0])).collect())),
                    ("last", Value::Array(ls.iter().map(|l| pj(&l[l.len() - 1])).collect())),
                    ("all", all),
                ])
            }
        }
        _ => return Err(format!("unknown fn {f}")),
    })
}

#[test]
fn cam_finish_matches_the_js() {
    let cases: Vec<Value> = serde_json::from_str(DATA).expect("oracle json");
    let find = |name: &str| {
        cases
            .iter()
            .find(|c| c.get("fn").and_then(Value::as_str) == Some(name))
            .map(|c| dec(&c["out"])["ok"].clone())
            .unwrap_or(Value::Null)
    };
    let ctx = jv::obj(vec![("drs", find("drs")), ("runsets", find("runsets"))]);
    let mut bad = Vec::new();
    let mut checked = 0;
    for (k, c) in cases.iter().enumerate() {
        let fname = c.get("fn").and_then(Value::as_str).unwrap_or("");
        if matches!(fname, "drs" | "runsets") {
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
    assert!(checked > 330, "only {checked} cases");
    bad.truncate(25);
    assert!(bad.is_empty(), "{} mismatches:\n{}", bad.len(), bad.join("\n"));
}
