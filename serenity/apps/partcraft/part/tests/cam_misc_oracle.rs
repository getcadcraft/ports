//! The triangular tabs of cam-tabs.js, cam-helix.js, cam-order.js and cam-hold.js (0.17.0) against the JS:
//! `tests/cam_misc_oracle.mjs` ran them under node and saved what they answered (`tests/data/cam_misc_oracle.json`);
//! every case is replayed here and compared, numbers at 1e-9 (relative).

use cc_part::cam_helix as hx;
use cc_part::cam_hold as hd;
use cc_part::cam_offset as o;
use cc_part::cam_order as or;
use cc_part::cam_paths::Path;
use cc_part::cam_tabs as tb;
use cc_part::jv;
use serde_json::Value;

const DATA: &str = include_str!("data/cam_misc_oracle.json");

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
fn tri_of(v: &Value) -> tb::Tri {
    tb::Tri {
        centres: jv::arr(v.get("centres")).iter().map(|x| jv::as_num(Some(x)).unwrap_or(f64::NAN)).collect(),
        l: n(v, "L"),
        tw: n(v, "tw"),
        flat: n(v, "flat"),
        base: n(v, "base"),
        peak: n(v, "peak"),
    }
}
fn num_or(v: &Value, k: &str, d: f64) -> f64 {
    match v.get(k) {
        Some(x) if !x.is_null() => jv::as_num(Some(x)).unwrap_or(d),
        _ => d,
    }
}
fn p2v(p: [f64; 2]) -> Value {
    jv::pt2(p)
}
fn pieces_json(ps: Vec<tb::TriPiece>) -> Value {
    Value::Array(
        ps.into_iter()
            .map(|p| {
                jv::obj(vec![
                    ("prims", Value::Array(p.prims)),
                    ("z0", jv::num(p.z0)),
                    ("z1", jv::num(p.z1)),
                    ("lifted", Value::Bool(p.lifted)),
                ])
            })
            .collect(),
    )
}
fn tri_tabs() -> Vec<tb::TriTab> {
    let t = |c: [f64; 2], t: [f64; 2], tw: f64, base: f64, peak: f64, reach: f64| tb::TriTab { c, t, tw, base, peak, reach };
    vec![
        t([10.0, 0.0], [1.0, 0.0], 4.0, -3.0, -1.0, 8.0),
        t([10.0, 10.0], [0.0, 1.0], 6.0, -2.0, 0.0, 9.0),
        t([30.0, 0.0], [0.6, 0.8], 2.0, -4.0, -2.0, 5.0),
    ]
}
fn path_json(pa: &Path) -> Value {
    jv::obj(vec![("moves", Value::Array(pa.moves.clone())), ("pos", pa.pos.map(|p| jv::pt3(p)).unwrap_or(Value::Null))])
}

fn answer(c: &Value, ctx: &Value) -> Result<Value, String> {
    let f = c.get("fn").and_then(Value::as_str).unwrap_or("");
    let i = dec(c.get("input").unwrap_or(&Value::Null));
    let name_loop = || lp(ctx["loops"].get(i.get("name").and_then(Value::as_str).unwrap_or("")));
    Ok(match f {
        "triHeight" => jv::num(tb::tri_height(&tri_of(&i["tri"]), n(&i, "u"))),
        "followTri" => {
            let full = name_loop();
            let tri = tri_of(&i["tri"]);
            if i.get("tri").is_none() {
                return Ok(pieces_json(tb::follow_tri(
                    &[],
                    -3.0,
                    -3.0,
                    &tri_of(&jv::obj(vec![
                        ("centres", Value::Array(vec![jv::num(5.0)])),
                        ("L", jv::num(10.0)),
                        ("tw", jv::num(4.0)),
                        ("flat", jv::num(6.0)),
                        ("base", jv::num(-5.0)),
                        ("peak", jv::num(-2.0)),
                    ])),
                )));
            }
            let prims = if i["part"] == "half" {
                o::split_at_lengths(&full, &[o::loop_length(&full) / 2.0]).into_iter().next().unwrap_or_default()
            } else {
                full
            };
            pieces_json(tb::follow_tri(&prims, n(&i, "z0"), n(&i, "z1"), &tri))
        }
        "tangentAtArc" => {
            let l = if i.get("name").and_then(Value::as_str) == Some("one") { vec![o::line([0.0, 0.0], [3.0, 4.0])] } else { name_loop() };
            p2v(tb::tangent_at_arc(&l, n(&i, "u")))
        }
        "triFloor" => {
            let tabs = if i.get("none").is_some() { Vec::new() } else { tri_tabs() };
            jv::num(tb::tri_floor(&tabs, pt(i.get("q")), n(&i, "R")))
        }
        "feedAtCentre" => {
            jv::num(hx::feed_at_centre(n(&i, "e"), n(&i, "rho"), n(&i, "R"), i.get("inside").and_then(Value::as_bool).unwrap_or(true)))
        }
        "onCircle" => p2v(hx::on_circle(pt(i.get("c")), n(&i, "r"), n(&i, "a"))),
        "helix" => {
            let h = &i["h"];
            let mut pa = Path::new();
            if i["start"] == Value::Bool(true) {
                let c = pt(h.get("c"));
                pa.rapid(c[0] + n(h, "r"), c[1], 5.0);
            }
            let hh = hx::Helix {
                c: pt(h.get("c")),
                r: n(h, "r"),
                z0: n(h, "z0"),
                z1: n(h, "z1"),
                turns: num_or(h, "turns", 1.0),
                ccw: h.get("ccw").and_then(Value::as_bool).unwrap_or(true),
                f: n(h, "f"),
                a0: num_or(h, "a0", 0.0),
            };
            let a = hx::helix(&mut pa, &hh);
            let mut r = path_json(&pa);
            jv::set(&mut r, "a", jv::num(a));
            r
        }
        "orderByTool" | "toolChanges" => {
            let ops = lp(ctx["sets"].get(i["name"].as_str().unwrap_or("")));
            let skip_b = |o: &Value| o["id"] == "b";
            let skip_da = |o: &Value| o["id"] == "d" || o["id"] == "a";
            let sk = i.get("sk").and_then(Value::as_str).unwrap_or("none");
            let skip: Option<&dyn Fn(&Value) -> bool> = match sk {
                "b" => Some(&skip_b),
                "d" => Some(&skip_da),
                _ => None,
            };
            let sides = i.get("sides").and_then(Value::as_bool).unwrap_or(false);
            if f == "toolChanges" {
                let refs: Vec<&Value> = ops.iter().collect();
                jv::unum(or::tool_changes(&refs, skip, sides))
            } else {
                let r = or::order_by_tool(&ops, skip, sides);
                jv::obj(vec![
                    ("order", Value::Array(r.order.iter().map(|&k| ops[k].clone()).collect())),
                    ("before", jv::unum(r.before)),
                    ("after", jv::unum(r.after)),
                    ("moved", jv::unum(r.moved)),
                ])
            }
        }
        "holdKey" => {
            let s = match i["n"].as_str().unwrap_or("") {
                "nul" => None,
                _ => Some(&i["s"]),
            };
            Value::String(hd::hold_key(s))
        }
        "postProblems" => {
            let rn = i["rn"].as_str().unwrap_or("");
            let sn = i["sn"].as_str().unwrap_or("");
            let res = ctx["fx"]["RES"].get(rn).filter(|v| !v.is_null());
            let stu = |k: &str| ctx["fx"]["STU"].get(k);
            let (study, made) = match sn {
                "study4made" => (stu("study"), stu("study4")),
                "study2" | "study3" => (stu(sn), stu("study")),
                _ => (stu(sn), None),
            };
            let travel = if i["tn"] == "travel" { lp(ctx["fx"].get("travel")) } else { Vec::new() };
            let name_of = |id: &Value| -> Option<String> {
                match id.as_str() {
                    Some("a") => Some("From callback".to_string()),
                    _ => None,
                }
            };
            let cb: Option<&dyn Fn(&Value) -> Option<String>> = if i.get("plain").is_some() { None } else { Some(&name_of) };
            hd::post_problems(res, study, made, &travel, i["pc"] == Value::Bool(true), cb)
        }
        "holdNote" => match hd::hold_note(n(&i, "n") as usize, i["stale"] == Value::Bool(true)) {
            Some(s) => Value::String(s),
            None => Value::Null,
        },
        _ => return Err(format!("unknown fn {f}")),
    })
}

#[test]
fn cam_misc_matches_the_js() {
    let cases: Vec<Value> = serde_json::from_str(DATA).expect("oracle json");
    let find = |name: &str| {
        cases
            .iter()
            .find(|c| c.get("fn").and_then(Value::as_str) == Some(name))
            .and_then(|c| c["out"].get("ok"))
            .cloned()
            .unwrap_or(Value::Null)
    };
    let ctx = jv::obj(vec![("loops", find("loops")), ("sets", find("sets")), ("fx", find("holdFx"))]);
    let mut bad = Vec::new();
    for (k, c) in cases.iter().enumerate() {
        let fname = c.get("fn").and_then(Value::as_str).unwrap_or("");
        if matches!(fname, "loops" | "sets" | "holdFx") {
            continue;
        }
        let expect = dec(c.get("out").unwrap_or(&Value::Null));
        match (expect.get("error"), answer(c, &ctx)) {
            (Some(_), Err(_)) => {}
            (Some(e), Ok(v)) => bad.push(format!("case {k} {fname}: JS threw {e}, Rust gave {v}")),
            (None, Err(e)) => bad.push(format!("case {k} {fname}: Rust error {e}")),
            (None, Ok(v)) => close(&v, expect.get("ok").unwrap_or(&Value::Null), &format!("case {k} {fname}"), &mut bad),
        }
    }
    assert!(cases.len() > 700, "only {} cases", cases.len());
    bad.truncate(25);
    assert!(bad.is_empty(), "{} mismatches:\n{}", bad.len(), bad.join("\n"));
}
