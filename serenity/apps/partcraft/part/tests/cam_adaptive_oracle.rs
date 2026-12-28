//! cam-adaptive.js (0.17.0) against the JS: `tests/cam_adaptive_oracle.mjs` ran it under node and saved what it answered
//! (`tests/data/cam_adaptive_oracle.json`); every case is replayed here and compared, numbers at 1e-9 (relative).

use cc_part::cam_adaptive as ad;
use cc_part::cam_offset as o;
use cc_part::jv;
use serde_json::Value;

const DATA: &str = include_str!("data/cam_adaptive_oracle.json");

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
fn pts(v: Option<&Value>) -> Vec<[f64; 2]> {
    jv::arr(v).iter().map(|p| pt(Some(p))).collect()
}
fn lps(v: Option<&Value>) -> Vec<Vec<Value>> {
    jv::arr(v).iter().map(|l| jv::arr(Some(l)).to_vec()).collect()
}
fn opt(v: &Value, k: &str) -> Option<f64> {
    match v.get(k) {
        Some(x) if !x.is_null() => jv::as_num(Some(x)),
        _ => None,
    }
}
fn summ(ps: &[Vec<[f64; 2]>]) -> Value {
    Value::Array(
        ps.iter()
            .map(|q| {
                jv::obj(vec![
                    ("n", jv::unum(q.len())),
                    ("sx", jv::num(q.iter().fold(0.0, |s, p| s + p[0]))),
                    ("sy", jv::num(q.iter().fold(0.0, |s, p| s + p[1]))),
                    ("first", q.first().map(|p| jv::pt2(*p)).unwrap_or(Value::Null)),
                    ("last", q.last().map(|p| jv::pt2(*p)).unwrap_or(Value::Null)),
                ])
            })
            .collect(),
    )
}
fn bools(b: &[bool]) -> Value {
    Value::Array(b.iter().map(|&x| Value::Bool(x)).collect())
}
fn opts_of(o: &Value) -> ad::AdaptiveOpts {
    let mut a = ad::AdaptiveOpts::new(n(o, "R"), n(o, "w"));
    a.leave = opt(o, "leave").unwrap_or(0.0);
    a.helix_r = opt(o, "helixR");
    a.h = opt(o, "h");
    a.max_cells = opt(o, "maxCells").unwrap_or(300_000.0);
    a.entry = o.get("entry").map(|e| (pt(e.get("c")), n(e, "r")));
    a
}
fn ada_json(r: &ad::Adaptive) -> Value {
    jv::obj(vec![
        ("passes", summ(&r.passes)),
        ("closed", bools(&r.closed)),
        ("links", Value::Array(r.links.iter().map(|s| Value::String((*s).to_string())).collect())),
        ("firstLink", r.first_link.map(|s| Value::String(s.to_string())).unwrap_or(Value::Null)),
        ("entry", jv::obj(vec![("c", jv::pt2(r.entry_c)), ("r", jv::num(r.entry_r))])),
        ("cell", jv::num(r.cell)),
        (
            "stats",
            jv::obj(vec![
                ("passes", jv::unum(r.stats_passes)),
                ("rows", jv::unum(r.stats_rows)),
                ("cols", jv::unum(r.stats_cols)),
                ("leftover", jv::num(r.stats_leftover)),
            ]),
        ),
    ])
}
fn nums(v: &[f64]) -> Value {
    Value::Array(v.iter().map(|&x| jv::num(x)).collect())
}
fn u8s(v: &Value) -> Vec<u8> {
    jv::arr(Some(v)).iter().map(|x| jv::as_num(Some(x)).unwrap_or(0.0) as u8).collect()
}
fn f64s(v: Option<&Value>) -> Vec<f64> {
    jv::arr(v).iter().map(|x| jv::as_num(Some(x)).unwrap_or(f64::NAN)).collect()
}
fn run_json(rs: &[ad::Run]) -> Value {
    Value::Array(
        rs.iter()
            .map(|r| jv::obj(vec![("pts", Value::Array(r.pts.iter().map(|p| jv::pt2(*p)).collect())), ("closed", Value::Bool(r.closed))]))
            .collect(),
    )
}
fn ras_of(spec: &Value) -> ad::RegionRaster {
    let cols = n(spec, "cols") as usize;
    let rows = n(spec, "rows") as usize;
    let mut allowed = vec![0u8; cols * rows];
    let mut cleared = vec![0u8; cols * rows];
    let boxes = |k: &str| -> Vec<[f64; 4]> {
        jv::arr(spec.get(k))
            .iter()
            .map(|b| {
                let a = f64s(Some(b));
                [a[0], a[1], a[2], a[3]]
            })
            .collect()
    };
    let discs: Vec<Vec<f64>> = jv::arr(spec.get("discs")).iter().map(|d| f64s(Some(d))).collect();
    let bx = boxes("boxes");
    let cl = boxes("clear");
    for j in 0..rows {
        for i in 0..cols {
            let (fi, fj) = (i as f64, j as f64);
            for d in &discs {
                if (fi - d[0]) * (fi - d[0]) + (fj - d[1]) * (fj - d[1]) <= d[2] * d[2] {
                    allowed[j * cols + i] = 1;
                }
            }
            for b in &bx {
                if fi >= b[0] && fi <= b[2] && fj >= b[1] && fj <= b[3] {
                    allowed[j * cols + i] = 1;
                }
            }
            for b in &cl {
                if fi >= b[0] && fi <= b[2] && fj >= b[1] && fj <= b[3] {
                    cleared[j * cols + i] = 1;
                }
            }
        }
    }
    ad::RegionRaster { cols, rows, cell: n(spec, "cell"), x0: n(spec, "x0"), y0: n(spec, "y0"), allowed, cleared }
}

fn answer(c: &Value, ctx: &Value) -> Result<Value, String> {
    let f = c.get("fn").and_then(Value::as_str).unwrap_or("");
    let i = dec(c.get("input").unwrap_or(&Value::Null));
    let loops = || lps(ctx["regions"].get(i["name"].as_str().unwrap_or("")));
    Ok(match f {
        "dt1" => {
            // the 1-D transform is private; `edt` over a 1 x n column is the same transform followed by the square root
            let fs = f64s(i.get("f"));
            let src: Vec<u8> = fs.iter().map(|&x| u8::from(x == 0.0)).collect();
            let g = ad::edt(&src, 1, fs.len());
            let sq: Vec<f64> = g.iter().map(|x| x * x).collect();
            nums(&sq)
        }
        "edt" => nums(&ad::edt(&u8s(&i["src"]), n(&i, "cols") as usize, n(&i, "rows") as usize)),
        "simplify" => Value::Array(ad::simplify(&pts(i.get("lp")), n(&i, "tol")).into_iter().map(jv::pt2).collect()),
        "contours" => return Err("contours is private".into()),
        "engagedRuns" => {
            let nn = n(&i, "n") as usize;
            let lp: Vec<[f64; 2]> = (0..nn)
                .map(|k| {
                    [
                        10.0 * (2.0 * std::f64::consts::PI * k as f64 / nn as f64).cos(),
                        10.0 * (2.0 * std::f64::consts::PI * k as f64 / nn as f64).sin(),
                    ]
                })
                .collect();
            let pn = i["pn"].as_str().unwrap_or("");
            let pred = move |p: [f64; 2]| match pn {
                "all" => true,
                "none" => false,
                "right" => p[0] > 2.0,
                "top" => p[1] > 8.0,
                "thin" => (p[0] - 5.0).abs() < 0.5 && p[1] > 0.0,
                _ => p[0] > 9.0 || p[0] < -9.0,
            };
            run_json(&ad::engaged_runs(&lp, &pred, n(&i, "ext")))
        }
        "adaptivePasses" | "adaptivePassesFull" => {
            let r = ad::adaptive_passes(&loops(), &opts_of(&i["o"]))?;
            if f == "adaptivePasses" {
                ada_json(&r)
            } else {
                jv::obj(vec![
                    (
                        "passes",
                        Value::Array(r.passes.iter().take(3).map(|q| Value::Array(q.iter().map(|p| jv::pt2(*p)).collect())).collect()),
                    ),
                    ("closed", bools(&r.closed[..r.closed.len().min(3)])),
                    ("links", Value::Array(r.links.iter().take(20).map(|s| Value::String((*s).to_string())).collect())),
                ])
            }
        }
        "engagementCheck" => {
            let lp = loops();
            let (r, h, variant) = if i.get("variant").and_then(Value::as_str) == Some("nopasses") {
                (None, 0.5, "nopasses")
            } else if i.get("variant").and_then(Value::as_str) == Some("defaults") {
                (Some(ad::adaptive_passes(&lp, &opts_of(&i["o"]))?), 0.5, "defaults")
            } else {
                (Some(ad::adaptive_passes(&lp, &opts_of(&i["o"]))?), n(&i["o"], "R") / 8.0, "full")
            };
            let rr = n(&i["o"], "R");
            let leave = opt(&i["o"], "leave").unwrap_or(0.0);
            let finish: Vec<Vec<Value>> = if variant == "full" && leave != 0.3 {
                o::offset_region(&lp, rr + leave, o::TOL).into_iter().take(1).collect()
            } else {
                Vec::new()
            };
            let links: Vec<&str> = match &r {
                Some(r) if variant == "full" && !r.links.is_empty() => std::iter::once("x").chain(r.links.iter().copied()).collect(),
                _ => Vec::new(),
            };
            let (passes, closed, ec, er) = match &r {
                Some(r) => (r.passes.clone(), r.closed.clone(), r.entry_c, r.entry_r),
                None => (Vec::new(), Vec::new(), [10.0, 10.0], 0.0),
            };
            let cin = ad::CheckIn {
                r: rr,
                entry_c: ec,
                entry_r: er,
                passes: &passes,
                closed: if variant == "full" { Some(&closed) } else { None },
                links: if links.is_empty() { None } else { Some(&links) },
                leave,
                finish: &finish,
                h: Some(h),
            };
            let k = ad::engagement_check(&lp, &cin);
            jv::obj(vec![
                ("angle", jv::num(k.angle)),
                ("width", jv::num(k.width)),
                ("meanAngle", jv::num(k.mean_angle)),
                ("uncut", jv::num(k.uncut)),
                ("gouge", jv::num(k.gouge)),
                ("at", k.at.map(|(p, q)| jv::obj(vec![("pass", jv::unum(p)), ("p", jv::pt2(q))])).unwrap_or(Value::Null)),
                ("pathLen", jv::num(k.path_len)),
                ("inCut", jv::num(k.in_cut)),
            ])
        }
        "regionPasses" => {
            let ras = ras_of(&ctx["rspecs"][i["name"].as_str().unwrap_or("")]);
            let rg = ad::region_passes(&ras, n(&i, "R"), n(&i, "w"), opt(&i, "helixR"))?;
            jv::obj(vec![
                (
                    "regions",
                    Value::Array(
                        rg.regions
                            .iter()
                            .map(|g| {
                                jv::obj(vec![
                                    ("passes", summ(&g.passes)),
                                    ("closed", bools(&g.closed)),
                                    ("down", bools(&g.down)),
                                    (
                                        "entry",
                                        g.entry.map(|(c, r)| jv::obj(vec![("c", jv::pt2(c)), ("r", jv::num(r))])).unwrap_or(Value::Null),
                                    ),
                                    ("box", Value::Array(g.box_.iter().map(|&x| jv::num(x as f64)).collect())),
                                ])
                            })
                            .collect(),
                    ),
                ),
                (
                    "tight",
                    Value::Array(
                        rg.tight
                            .iter()
                            .map(|q| {
                                jv::obj(vec![
                                    ("box", Value::Array(q.box_.iter().map(|&x| jv::num(x as f64)).collect())),
                                    ("area", jv::num(q.area)),
                                    ("maskSum", jv::num(q.mask.iter().map(|&m| f64::from(m)).sum())),
                                    ("maskLen", jv::unum(q.mask.len())),
                                ])
                            })
                            .collect(),
                    ),
                ),
                ("leftover", jv::num(rg.leftover)),
            ])
        }
        _ => return Err(format!("unknown fn {f}")),
    })
}

#[test]
fn cam_adaptive_matches_the_js() {
    let cases: Vec<Value> = serde_json::from_str(DATA).expect("oracle json");
    let find = |name: &str| {
        cases
            .iter()
            .find(|c| c.get("fn").and_then(Value::as_str) == Some(name))
            .and_then(|c| c["out"].get("ok"))
            .cloned()
            .unwrap_or(Value::Null)
    };
    let ctx = jv::obj(vec![("regions", find("regions")), ("rspecs", find("rspecs"))]);
    let mut bad = Vec::new();
    let mut checked = 0;
    for (k, c) in cases.iter().enumerate() {
        let fname = c.get("fn").and_then(Value::as_str).unwrap_or("");
        if matches!(fname, "regions" | "rspecs" | "contours") {
            continue;
        }
        checked += 1;
        let expect = dec(c.get("out").unwrap_or(&Value::Null));
        match (expect.get("error"), answer(c, &ctx)) {
            (Some(e), Err(m)) => {
                if e.as_str() != Some(m.as_str()) {
                    bad.push(format!("case {k} {fname}: JS error {e}, Rust error {m}"));
                }
            }
            (Some(e), Ok(v)) => bad.push(format!("case {k} {fname}: JS threw {e}, Rust gave {v}")),
            (None, Err(e)) => bad.push(format!("case {k} {fname}: Rust error {e}")),
            (None, Ok(v)) => close(&v, expect.get("ok").unwrap_or(&Value::Null), &format!("case {k} {fname}"), &mut bad),
        }
    }
    assert!(checked > 200, "only {checked} cases");
    bad.truncate(25);
    assert!(bad.is_empty(), "{} mismatches:\n{}", bad.len(), bad.join("\n"));
}
