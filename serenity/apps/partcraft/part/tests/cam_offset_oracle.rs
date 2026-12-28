//! cam-offset.js (0.17.0) against the JS: `tests/cam_offset_oracle.mjs` ran the module under node (a copy with its
//! private functions exported) on hostile and ordinary inputs and saved what it answered
//! (`tests/data/cam_offset_oracle.json`); every case is replayed here and compared, numbers at 1e-9 (relative). A JS
//! throw is expected as `None`/`Err` here.

use cc_part::cam_offset as o;
use cc_part::jv;
use serde_json::Value;

const DATA: &str = include_str!("data/cam_offset_oracle.json");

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
        Value::Array(a) => Value::Array(a.iter().map(dec).collect()),
        Value::Object(m) => Value::Object(m.iter().map(|(k, x)| (k.clone(), dec(x))).collect()),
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
fn loops_val(ls: &[Vec<Value>]) -> Value {
    Value::Array(ls.iter().map(|l| Value::Array(l.clone())).collect())
}
fn summ(ls: &[Vec<Value>]) -> Value {
    Value::Array(
        ls.iter()
            .map(|l| {
                let g = |i: usize| l.get(i).cloned().unwrap_or(Value::Null);
                jv::obj(vec![
                    ("n", jv::unum(l.len())),
                    ("len", jv::num(o::loop_length(l))),
                    ("area", jv::num(o::loop_area(l))),
                    ("first", g(0)),
                    ("last", l.len().checked_sub(1).map_or(Value::Null, g)),
                    ("mid", g(l.len() >> 1)),
                ])
            })
            .collect(),
    )
}
fn grid(a: &[f64]) -> Value {
    let fin = |x: &f64| x.is_finite();
    let sum: f64 = a.iter().filter(|x| fin(x)).sum();
    let wsum: f64 = a.iter().enumerate().map(|(i, x)| if x.is_finite() { x * js_f(i % 17 + 1) } else { 0.0 }).sum();
    jv::obj(vec![
        ("n", jv::unum(a.len())),
        ("sum", jv::num(sum)),
        ("wsum", jv::num(wsum)),
        ("min", jv::num(a.iter().copied().fold(f64::INFINITY, f64::min))),
        ("max", jv::num(a.iter().copied().fold(f64::NEG_INFINITY, f64::max))),
        ("first", a.first().map_or(Value::Null, |x| jv::num(*x))),
        ("last", a.last().map_or(Value::Null, |x| jv::num(*x))),
    ])
}
fn js_f(n: usize) -> f64 {
    cc_part::js::f(n)
}
fn hits(h: Vec<o::Hit>) -> Value {
    Value::Array(h.into_iter().map(|x| jv::obj(vec![("ta", jv::num(x.ta)), ("tb", jv::num(x.tb)), ("p", jv::pt2(x.p))])).collect())
}
/// The grid of query points the oracle used for a region (same loops as in the input are not stored: the JS summary
/// is by region name, so the regions are rebuilt from the saved `regions` case).
fn qgrid() -> Vec<[f64; 2]> {
    let mut qs = Vec::new();
    let mut x = -14.0_f64;
    while x <= 62.0 {
        let mut y = -14.0_f64;
        while y <= 44.0 {
            qs.push([x, y]);
            y += 3.1;
        }
        x += 3.7;
    }
    qs
}
fn r3(x: f64) -> f64 {
    (x * 1e6).round() / 1e6
}

fn answer(c: &Value, regions: &Value) -> Result<Value, String> {
    let f = c.get("fn").and_then(Value::as_str).unwrap_or("");
    let i = dec(c.get("input").unwrap_or(&Value::Null));
    let reg = |k: &str| lps(regions.get(i.get(k).and_then(Value::as_str).unwrap_or("")));
    let name = i.get("name").and_then(Value::as_str).unwrap_or("");
    Ok(match f {
        "offsetRegion" | "offsetRegionTol" | "offsetRegionFull" => {
            let r = reg("name");
            let tol = if f == "offsetRegionTol" { n(&i, "tol") } else { o::TOL };
            let out = o::offset_region(&r, n(&i, "d"), tol);
            if f == "offsetRegionFull" { loops_val(&out) } else { summ(&out) }
        }
        "offsetOpen" => {
            let ch = lp(i.get("chain"));
            match o::offset_open(&ch, n(&i, "d")) {
                Ok(p) => jv::obj(vec![("path", Value::Array(p))]),
                Err(e) => jv::obj(vec![("error", Value::String(e.to_string()))]),
            }
        }
        "orientRegion" => loops_val(&o::orient_region(&lps(i.get("loops")))),
        "loopArea" => jv::num(o::loop_area(&lp(Some(&i)))),
        "boxOfLoops" => jv::nums(&o::box_of_loops(&lps(i.get("loops")))),
        "boxOf" => jv::nums(&o::box_of(&i)),
        "windingGrid" => {
            let r = reg("name");
            Value::Array(qgrid().iter().map(|q| jv::num(js_f_i(o::winding(&r, *q)))).collect())
        }
        "insideGrid" => {
            let r = reg("name");
            Value::Array(qgrid().iter().map(|q| jv::num(if o::inside(&r, *q) { 1.0 } else { 0.0 })).collect())
        }
        "distToLoopsGrid" => {
            let r = reg("name");
            grid(&qgrid().iter().map(|q| o::dist_to_loops(*q, &r, f64::NEG_INFINITY)).collect::<Vec<_>>())
        }
        "distToLoopsStop" => {
            let r = reg("name");
            let v: Vec<f64> = qgrid().iter().map(|q| r3(o::dist_to_loops(*q, &r, 3.0))).collect();
            Value::Array(v.iter().enumerate().filter(|(k, _)| k % 7 == 0).map(|(_, x)| jv::num(*x)).collect())
        }
        "windingEdge" => jv::num(js_f_i(o::winding(&reg("name"), pt(i.get("q"))))),
        "monotonePieces" => Value::Array(
            o::monotone_pieces(&i)
                .iter()
                .map(|m| jv::obj(vec![("s", jv::pt2(m.s)), ("e", jv::pt2(m.e)), ("a0", jv::num(m.a0)), ("sw", jv::num(m.sw))]))
                .collect(),
        ),
        "intersect" => hits(o::intersect(i.get("a").unwrap_or(&Value::Null), i.get("b").unwrap_or(&Value::Null))),
        "llx" => hits(o::llx(i.get("a").unwrap_or(&Value::Null), i.get("b").unwrap_or(&Value::Null))),
        "lax" => hits(o::lax(i.get("a").unwrap_or(&Value::Null), i.get("b").unwrap_or(&Value::Null))),
        "aax" => hits(o::aax(i.get("a").unwrap_or(&Value::Null), i.get("b").unwrap_or(&Value::Null))),
        "rawOffset" | "rawOffsetOpen" => {
            if f == "rawOffsetOpen" && name.starts_with("chain-") {
                Value::Array(o::raw_offset(&lp(i.get("chain")), n(&i, "d"), true))
            } else {
                let r = reg("name");
                summ(&[o::raw_offset(r.first().map_or(&[][..], Vec::as_slice), n(&i, "d"), f == "rawOffsetOpen")])
            }
        }
        "splitAll" => Value::Array(o::split_all(&lp(i.get("pieces")))),
        "dropOpposed" => Value::Array(o::drop_opposed(&lp(i.get("pieces")))),
        "chain" => {
            let pieces = if let Some(rest) = name.strip_prefix("sq-") { lps(regions.get(rest)).concat() } else { lp(i.get("pieces")) };
            summ(&o::chain(&pieces))
        }
        "mergeLoop" => Value::Array(o::merge_loop(&lp(i.get("loop")))),
        "distToLineInf" => jv::num(o::dist_to_line_inf(pt(i.get("q")), i.get("p").unwrap_or(&Value::Null))),
        "mod" => jv::num(o::md(n(&i, "a"), n(&i, "m"))),
        "startNearest" => match o::start_nearest(&lp(i.get("loop")), pt(i.get("q"))) {
            Some((l, d)) => jv::obj(vec![("d", jv::num(d)), ("loop", summ(&[l]).get(0).cloned().unwrap_or(Value::Null))]),
            None => return Err("TypeError".into()),
        },
        "limitArcs" => {
            let ms = i.get("ms").and_then(|v| jv::as_num(Some(v))).unwrap_or(std::f64::consts::PI);
            summ(&[o::limit_arcs(&lp(i.get("loop")), ms)]).get(0).cloned().unwrap_or(Value::Null)
        }
        "samplePrim" => {
            let tol = i.get("tol").and_then(|v| jv::as_num(Some(v))).unwrap_or(0.01);
            let ms = i.get("ms").and_then(|v| jv::as_num(Some(v))).unwrap_or(f64::INFINITY);
            let a = o::sample_prim(i.get("p").unwrap_or(&Value::Null), tol, ms);
            let g = |k: usize| a.get(k).map_or(Value::Null, |p| jv::pt2(*p));
            jv::obj(vec![
                ("n", jv::unum(a.len())),
                ("first", g(0)),
                ("last", a.len().checked_sub(1).map_or(Value::Null, g)),
                ("mid", g(a.len() >> 1)),
            ])
        }
        _ => return Err(format!("unknown fn {f}")),
    })
}
fn js_f_i(w: i64) -> f64 {
    f64::from(i32::try_from(w).unwrap_or(0))
}

#[test]
fn cam_offset_matches_the_js() {
    let cases: Vec<Value> = serde_json::from_str(DATA).expect("oracle json");
    let regions = cases
        .iter()
        .find(|c| c.get("fn").and_then(Value::as_str) == Some("regions"))
        .map(|c| dec(c.get("out").unwrap_or(&Value::Null)))
        .unwrap_or(Value::Null);
    let regions = regions.get("ok").cloned().unwrap_or(Value::Null);
    assert!(regions.is_object(), "regions case missing");
    let mut bad = Vec::new();
    let mut seen = 0;
    for (k, c) in cases.iter().enumerate() {
        if c.get("fn").and_then(Value::as_str) == Some("regions") {
            continue;
        }
        let expect = dec(c.get("out").unwrap_or(&Value::Null));
        let got = answer(c, &regions);
        seen += 1;
        match (expect.get("error"), got) {
            (Some(_), Err(_)) => {}
            (Some(e), Ok(v)) => bad.push(format!("case {k} {}: JS threw {e}, Rust gave {v}", c["fn"])),
            (None, Err(e)) => bad.push(format!("case {k} {}: Rust error {e}", c["fn"])),
            (None, Ok(v)) => close(&v, expect.get("ok").unwrap_or(&Value::Null), &format!("case {k} {}", c["fn"]), &mut bad),
        }
    }
    assert!(seen > 1500, "only {seen} cases");
    bad.truncate(25);
    assert!(bad.is_empty(), "{} mismatches:\n{}", bad.len(), bad.join("\n"));
}
