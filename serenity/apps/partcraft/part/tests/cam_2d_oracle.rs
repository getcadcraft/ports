//! cam-2d.js (0.17.0) against the JS: `tests/cam_2d_oracle.mjs` ran the module under node and saved what it answered
//! (`tests/data/cam_2d_oracle.json`); every case is replayed here and compared, numbers at 1e-9 (relative).

use cc_part::cam_2d as c2;
use cc_part::cam_offset as o;
use cc_part::jv;
use serde_json::Value;

const DATA: &str = include_str!("data/cam_2d_oracle.json");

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
fn pt(v: Option<&Value>) -> [f64; 2] {
    let a = jv::arr(v);
    [a.first().and_then(|x| jv::as_num(Some(x))).unwrap_or(f64::NAN), a.get(1).and_then(|x| jv::as_num(Some(x))).unwrap_or(f64::NAN)]
}
fn lp(v: Option<&Value>) -> Vec<Value> {
    jv::arr(v).to_vec()
}
fn lps(v: Option<&Value>) -> Vec<Vec<Value>> {
    jv::arr(v).iter().map(|l| lp(Some(l))).collect()
}
fn summ_prims(prims: &[Value]) -> Value {
    jv::obj(vec![
        ("n", jv::unum(prims.len())),
        ("len", jv::num(o::loop_length(prims))),
        ("first", prims.first().cloned().unwrap_or(Value::Null)),
        ("last", prims.last().cloned().unwrap_or(Value::Null)),
    ])
}
fn summ_found(r: &Value) -> Value {
    let fix = |list: &Value| -> Value {
        Value::Array(
            jv::arr(Some(list))
                .iter()
                .map(|l| {
                    let mut o2 = l.clone();
                    jv::set(&mut o2, "prims", summ_prims(jv::arr(l.get("prims"))));
                    o2
                })
                .collect(),
        )
    };
    jv::obj(vec![
        ("open", r["open"].clone()),
        ("branched", r["branched"].clone()),
        ("loops", fix(&r["loops"])),
        ("chains", fix(&r["chains"])),
    ])
}
fn pieces(rows: &[Vec<c2::Piece>]) -> Value {
    Value::Array(rows.iter().map(|r| Value::Array(r.iter().map(|p| Value::Array(vec![jv::pt2(p[0]), jv::pt2(p[1])])).collect())).collect())
}
fn link(t: f64) -> impl Fn([f64; 2], [f64; 2]) -> bool {
    move |a, b| js_hyp(a, b) < t
}
fn js_hyp(a: [f64; 2], b: [f64; 2]) -> f64 {
    cc_part::js::hypot2(a[0] - b[0], a[1] - b[1])
}

fn answer(c: &Value, ctx: &Value) -> Result<Value, String> {
    let f = c.get("fn").and_then(Value::as_str).unwrap_or("");
    let i = dec(c.get("input").unwrap_or(&Value::Null));
    let sk = |k: &str| ctx["sketches"].get(i.get(k).and_then(Value::as_str).unwrap_or("")).cloned().unwrap_or(Value::Null);
    let reg = |k: &str| lps(ctx["regions"].get(i.get(k).and_then(Value::as_str).unwrap_or("")));
    Ok(match f {
        "loopsOf" => {
            let tol = i.get("tol").and_then(Value::as_f64).unwrap_or(c2::FLAT_TOL);
            summ_found(&c2::loops_of(&sk("name"), tol))
        }
        "loopsOfFull" => c2::loops_of(&sk("name"), c2::FLAT_TOL),
        "idRank" => {
            let v = match i.get("id") {
                Some(Value::String(s)) if s == "$undef" => Value::String("undefined".into()),
                Some(x) => x.clone(),
                None => Value::Null,
            };
            jv::num(c2::id_rank(&v))
        }
        "placeLoop" => {
            let m = &i["map"];
            Value::Array(c2::place_loop(&lp(i.get("prims")), pt(m.get("o")), pt(m.get("u")), pt(m.get("v"))))
        }
        "sheetOf" => {
            let frames = ctx["frames"].clone();
            let list: Vec<Value> = if i.get("name").is_some() {
                return Ok(Value::Null);
            } else {
                jv::arr(i.get("list"))
                    .iter()
                    .enumerate()
                    .map(|(k, name)| {
                        let nm = name.as_str().unwrap_or("");
                        jv::obj(vec![
                            ("id", Value::String(format!("s{k}"))),
                            ("sketch", ctx["sketches"].get(nm).cloned().unwrap_or(Value::Null)),
                            ("frame", frames[k].clone()),
                        ])
                    })
                    .collect()
            };
            c2::sheet_of(&list).unwrap_or(Value::Null)
        }
        "scanRows" => pieces(&c2::scan_rows(&reg("name"), n(&i, "step"), n(&i, "deg"))),
        "zigzag" => {
            let rows = c2::scan_rows(&reg("name"), n(&i, "step"), n(&i, "deg"));
            let lk = link(n(&i, "T"));
            pieces(&c2::zigzag(&rows, &lk))
        }
        "beyond" => {
            let passes = ctx["passes"].clone();
            let (passes, core, reach) = if i.get("cn").and_then(Value::as_str) == Some("circlePass") {
                (vec![vec![o::circle([20.0, 15.0], 12.0, true, 0.0)]], lps(ctx["cores"].get("rect")), 2.0)
            } else {
                (lps(Some(&passes)), lps(ctx["cores"].get(i["cn"].as_str().unwrap_or(""))), n(&i, "reach"))
            };
            let kind = i.get("keepKind").and_then(Value::as_str).unwrap_or("none");
            let right = |m: [f64; 2]| m[0] > 15.0;
            let low = |m: [f64; 2]| m[1] < 20.0;
            let keep: Option<&dyn Fn([f64; 2]) -> bool> = match kind {
                "right" => Some(&right),
                "low" => Some(&low),
                _ => None,
            };
            Value::Array(c2::beyond(&passes, &core, reach, keep))
        }
        "clipLoops" => {
            let closed = i.get("closed").and_then(Value::as_bool).unwrap_or(true);
            let wk = i.get("wk").and_then(Value::as_str).unwrap_or("all");
            let cutters = lp(Some(&ctx["cutters"]));
            let passes = lps(Some(&ctx["passes"]));
            let loops: Vec<Vec<Value>> = match (wk, i.get("mode").and_then(Value::as_str)) {
                ("empty", _) => Vec::new(),
                ("emptyLoop", _) => vec![Vec::new()],
                (_, Some("open")) => vec![vec![o::line([0.0, 15.0], [40.0, 15.0])]],
                _ if closed => passes.clone(),
                _ => vec![passes[0][..3].to_vec()],
            };
            let cut = if i.get("mode").is_some() {
                cutters[..1].to_vec()
            } else if wk == "nocutters" {
                Vec::new()
            } else {
                cutters
            };
            let wanted = move |m: [f64; 2]| match wk {
                "none" => false,
                "left" => m[0] < 20.0,
                "upper" => m[1] > 15.0,
                _ => true,
            };
            Value::Array(c2::clip_loops(&loops, &cut, &wanted, closed))
        }
        _ => return Err(format!("unknown fn {f}")),
    })
}

fn run_case(c: &Value, ctx: &Value, bad: &mut Vec<String>, k: usize) {
    let expect = dec(c.get("out").unwrap_or(&Value::Null));
    let got = answer(c, ctx);
    match (expect.get("error"), got) {
        (Some(_), Err(_)) => {}
        (Some(e), Ok(v)) => bad.push(format!("case {k} {}: JS threw {e}, Rust gave {v}", c["fn"])),
        (None, Err(e)) => bad.push(format!("case {k} {}: Rust error {e}", c["fn"])),
        (None, Ok(v)) => close(&v, expect.get("ok").unwrap_or(&Value::Null), &format!("case {k} {}", c["fn"]), bad),
    }
}

#[test]
fn cam_2d_matches_the_js() {
    let cases: Vec<Value> = serde_json::from_str(DATA).expect("oracle json");
    let find = |name: &str| {
        cases
            .iter()
            .find(|c| c.get("fn").and_then(Value::as_str) == Some(name))
            .and_then(|c| c["out"].get("ok"))
            .cloned()
            .unwrap_or(Value::Null)
    };
    let sketches = find("sketches");
    let regions = find("regions");
    let mk = |s: &str| jv::parse(s).unwrap_or(Value::Null);
    let rectloop = |x0: f64, y0: f64, x1: f64, y1: f64| {
        Value::Array(vec![
            o::line([x0, y0], [x1, y0]),
            o::line([x1, y0], [x1, y1]),
            o::line([x1, y1], [x0, y1]),
            o::line([x0, y1], [x0, y0]),
        ])
    };
    let passes = Value::Array(vec![rectloop(2.0, 2.0, 38.0, 28.0)]);
    let cores = jv::obj(vec![
        ("none", Value::Array(Vec::new())),
        ("rect", Value::Array(vec![rectloop(6.0, 6.0, 34.0, 24.0)])),
        ("small", Value::Array(vec![Value::Array(vec![o::circle([20.0, 15.0], 6.0, true, 0.0)])])),
        ("big", Value::Array(vec![rectloop(-5.0, -5.0, 60.0, 50.0)])),
    ]);
    let cutters = Value::Array(vec![
        o::line([20.0, -5.0], [20.0, 40.0]),
        o::line([-5.0, 15.0], [50.0, 15.0]),
        o::circle([20.0, 15.0], 8.0, true, 0.0),
    ]);
    let xy = mk(r#"{"o":[0,0,0],"x":[1,0,0],"y":[0,1,0],"n":[0,0,1]}"#);
    // the frames each sheetOf case used, in the order the oracle listed them
    let fr = |o_: &str, x: &str, y: &str, n_: &str| mk(&format!(r#"{{"o":{o_},"x":{x},"y":{y},"n":{n_}}}"#));
    let per_case: Vec<Vec<Value>> = vec![
        vec![xy.clone()],
        vec![xy.clone(), fr("[100,0,5]", "[1,0,0]", "[0,1,0]", "[0,0,1]")],
        vec![xy.clone(), fr("[0,0,10]", "[1,0,0]", "[0,0,1]", "[0,-1,0]")],
        vec![fr("[0,0,3]", "[0,1,0]", "[-1,0,0]", "[0,0,1]"), xy.clone()],
        vec![xy.clone()],
        vec![xy.clone(), fr("[50,50,0]", "[1,0,0]", "[0,1,0]", "[0,0,-1]")],
        vec![xy.clone()],
        vec![],
        vec![xy.clone()],
        vec![xy.clone()],
        vec![xy.clone(), xy.clone()],
        vec![fr("[1,2,3]", "[1,0,0]", "[0,-1,0]", "[0,0,-1]")],
    ];
    let mut bad = Vec::new();
    let mut sheet_no = 0;
    for (k, c) in cases.iter().enumerate() {
        let fname = c.get("fn").and_then(Value::as_str).unwrap_or("");
        if fname == "sketches" || fname == "regions" {
            continue;
        }
        let frames_v = if fname == "sheetOf" && c["input"].get("list").is_some() {
            let fv = Value::Array(per_case.get(sheet_no).cloned().unwrap_or_default());
            sheet_no += 1;
            fv
        } else {
            Value::Null
        };
        let ctx = jv::obj(vec![
            ("sketches", sketches.clone()),
            ("regions", regions.clone()),
            ("passes", passes.clone()),
            ("cores", cores.clone()),
            ("cutters", cutters.clone()),
            ("frames", frames_v),
        ]);
        run_case(c, &ctx, &mut bad, k);
    }
    assert!(cases.len() > 250, "only {} cases", cases.len());
    bad.truncate(25);
    assert!(bad.is_empty(), "{} mismatches:\n{}", bad.len(), bad.join("\n"));
}
