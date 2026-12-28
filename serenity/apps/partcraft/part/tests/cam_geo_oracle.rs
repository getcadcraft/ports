//! The geometry helpers of cam.js and the helpers of cam-setup-sheet.js (0.17.0) against the JS: `tests/cam_geo_oracle.mjs` ran
//! them under node and saved what they answered (`tests/data/cam_geo_oracle.json`); every case is replayed here and compared,
//! numbers at 1e-9 (relative). `chainOpen` of a first prim that meets nothing never returns in the JS: the oracle records those
//! as `chainOpenHang` and the port answers None.

use cc_part::cam_geo as ge;
use cc_part::cam_setup_sheet as ss;
use cc_part::jv;
use serde_json::Value;

const DATA: &str = include_str!("data/cam_geo_oracle.json");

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
fn p2(v: Option<&Value>) -> [f64; 2] {
    let a = jv::arr(v);
    [jv::as_num(a.first()).unwrap_or(f64::NAN), jv::as_num(a.get(1)).unwrap_or(f64::NAN)]
}
fn p2s(v: Option<&Value>) -> Vec<[f64; 2]> {
    jv::arr(v).iter().map(|p| p2(Some(p))).collect()
}
fn circs(v: Option<&Value>) -> Vec<ge::EdgeCircle> {
    jv::arr(v)
        .iter()
        .map(|c| ge::EdgeCircle { c: p2(c.get("c")), r: n(c, "r"), a: p2(c.get("a")), b: p2(c.get("b")), at: p2(c.get("at")) })
        .collect()
}
fn opt_list(v: Option<Vec<Value>>) -> Value {
    v.map_or(Value::Null, Value::Array)
}

fn answer(c: &Value, sets: &Value) -> Result<Value, String> {
    let f = c.get("fn").and_then(Value::as_str).unwrap_or("");
    let i = dec(c.get("input").unwrap_or(&Value::Null));
    Ok(match f {
        "mod" => jv::num(ge::modulo(n(&i, "a"), n(&i, "m"))),
        "crossDist" => jv::num(ge::cross_dist(p2(i.get("p")), p2(i.get("a")), p2(i.get("b")))),
        "circum" => match ge::circum(p2(i.get("a")), p2(i.get("b")), p2(i.get("c"))) {
            Some((c, r)) => jv::obj(vec![("c", jv::pt2(c)), ("r", jv::num(r))]),
            None => Value::Null,
        },
        "arcThrough" => ge::arc_through(p2(i.get("c")), n(&i, "r"), p2(i.get("s")), p2(i.get("m")), p2(i.get("e"))),
        "snapLoop" => {
            let (pts, ends, cs, tol) = if i.get("name").is_some() {
                let nm = i["name"].as_str().unwrap_or("");
                match nm {
                    "poly" => (
                        vec![[0.0, 0.0], [5.0, 0.0], [5.0, 5.0], [0.0, 5.0]],
                        vec![[0.0, 0.0], [5.0, 0.0], [5.0, 5.0], [0.0, 5.0]],
                        vec![],
                        0.01,
                    ),
                    "free" => (
                        vec![[0.0, 0.0], [2.0, 0.5], [4.0, 0.2], [6.0, 0.0], [6.0, 4.0], [0.0, 4.0]],
                        vec![[0.0, 0.0], [6.0, 0.0], [6.0, 4.0], [0.0, 4.0]],
                        vec![],
                        0.01,
                    ),
                    "nocorner" => (vec![[0.0, 0.0], [5.0, 0.0], [5.0, 5.0]], vec![[100.0, 100.0]], vec![], 0.01),
                    "tworound" => (
                        vec![[1.0, 0.0], [-1.0, 0.0]],
                        vec![[1.0, 0.0], [-1.0, 0.0]],
                        vec![ge::EdgeCircle { c: [0.0, 0.0], r: 1.0, a: [1.0, 0.0], b: [-1.0, 0.0], at: [0.0, 1.0] }],
                        0.01,
                    ),
                    _ => (
                        vec![[0.0, 0.0], [0.001, 0.0], [5.0, 0.0], [5.0, 5.0], [0.0, 5.0]],
                        vec![[0.0, 0.0], [5.0, 0.0], [5.0, 5.0], [0.0, 5.0]],
                        vec![],
                        0.01,
                    ),
                }
            } else {
                // the stadium of the oracle: the points are read from its expected answer
                let me = dec(c.get("out").unwrap_or(&Value::Null));
                (p2s(me["ok"].get("pts")), p2s(i.get("ends")), circs(i.get("circs")), n(&i, "tol"))
            };
            let loop_ = ge::snap_loop(&pts, &ends, &cs, tol);
            jv::obj(vec![("pts", Value::Array(pts.iter().map(|p| jv::pt2(*p)).collect())), ("loop", Value::Array(loop_))])
        }
        "chainLine" | "chainOpen" | "chainOpenHang" => {
            let prims: Vec<Value> = jv::arr(sets.get(i["name"].as_str().unwrap_or(""))).to_vec();
            let tol = n(&i, "tol");
            match f {
                "chainLine" => opt_list(ge::chain_line(&prims, tol)),
                "chainOpen" => opt_list(ge::chain_open(&prims, tol)),
                _ => {
                    if ge::chain_open(&prims, tol).is_some() {
                        return Err("chainOpen answered where the JS never returns".into());
                    }
                    Value::String("hang".into())
                }
            }
        }
        "stockLoop" => Value::Array(ge::stock_loop(&i["stock"], opt_n(&i, "grow").unwrap_or(0.0))),
        "smallestBlock" => {
            let b = &i["box"];
            let s = &i["stock"];
            let g = |k: &str, idx: usize| jv::as_num(jv::arr(b.get(k)).get(idx)).unwrap_or(f64::NAN);
            let text = match i.get("text") {
                Some(Value::String(t)) => t.clone(),
                _ => String::new(),
            };
            let r = ge::smallest_block(
                [g("min", 0), g("min", 1), g("min", 2)],
                [g("max", 0), g("max", 1), g("max", 2)],
                n(s, "side"),
                n(s, "top"),
                n(s, "bottom"),
                &text,
            );
            jv::obj(vec![("size", r.size.map_or(Value::Null, |z| jv::nums(&z))), ("read", jv::unum(r.read))])
        }
        "wholeSeconds" => {
            let list: Vec<f64> = jv::arr(i.get("list")).iter().map(|x| jv::as_num(Some(x)).unwrap_or(f64::NAN)).collect();
            jv::nums(&ss::whole_seconds(&list, opt_n(&i, "total")))
        }
        "margins" => ss::margins(i.get("stock"), i.get("bx")).unwrap_or(Value::Null),
        "escapeHtml" => {
            let s = match i.get("s") {
                Some(Value::String(s)) if s != "$undef" => s.clone(),
                Some(Value::Number(x)) => cc_part::js::num_str(x.as_f64().unwrap_or(f64::NAN)),
                _ => String::new(),
            };
            Value::String(ss::escape_html(&s))
        }
        "timeWords" => Value::String(ss::time_words(n(&i, "s"))),
        _ => return Err(format!("unknown fn {f}")),
    })
}
fn opt_n(v: &Value, k: &str) -> Option<f64> {
    match v.get(k) {
        Some(x) if !x.is_null() && x.as_str() != Some("$undef") => jv::as_num(Some(x)),
        _ => None,
    }
}

#[test]
fn cam_geo_matches_the_js() {
    let cases: Vec<Value> = serde_json::from_str(DATA).expect("oracle json");
    let sets = cases
        .iter()
        .find(|c| c.get("fn").and_then(Value::as_str) == Some("sets"))
        .map(|c| dec(&c["out"])["ok"].clone())
        .unwrap_or(Value::Null);
    let mut bad = Vec::new();
    let mut checked = 0;
    for (k, c) in cases.iter().enumerate() {
        let fname = c.get("fn").and_then(Value::as_str).unwrap_or("");
        if fname == "sets" {
            continue;
        }
        checked += 1;
        let expect = dec(c.get("out").unwrap_or(&Value::Null));
        match (expect.get("error"), answer(c, &sets)) {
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
    assert!(checked > 150, "only {checked} cases");
    bad.truncate(25);
    assert!(bad.is_empty(), "{} mismatches:\n{}", bad.len(), bad.join("\n"));
}
