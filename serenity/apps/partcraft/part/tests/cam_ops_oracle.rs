//! The helpers of cam-paths.js (0.17.0) the operations stand on, against the JS: `tests/cam_ops_oracle.mjs` ran them under
//! node (model queries are plain arithmetic mocks, rebuilt here from the case's input) and saved what they answered
//! (`tests/data/cam_ops_oracle.json`); every case is replayed here and compared, numbers at 1e-9 (relative).

use cc_part::cam_ops as op;
use cc_part::jv;
use serde_json::Value;

const DATA: &str = include_str!("data/cam_ops_oracle.json");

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
fn region(regions: &Value, name: &str) -> Vec<Vec<Value>> {
    jv::arr(regions.get(name)).iter().map(|l| jv::arr(Some(l)).to_vec()).collect()
}
fn loops_json(l: &[Vec<Value>]) -> Value {
    Value::Array(l.iter().map(|x| Value::Array(x.clone())).collect())
}
fn clamp_z(i: &Value) -> Option<f64> {
    match i.get("clampZ") {
        Some(v) if v.as_str() != Some("$undef") && !v.is_null() => jv::as_num(Some(v)),
        _ => None,
    }
}
fn h_at(x: f64, y: f64) -> f64 {
    if (x - 12.0).powi(2) + (y - 12.0).powi(2) < 36.0 { 5.0 } else { f64::NEG_INFINITY }
}

struct Ctx {
    regions: Value,
    pin: Value,
    drill_in: Value,
    drilled_in: Value,
}

fn with_model<R>(ctx: &Ctx, f: impl FnOnce(&op::DrillModel) -> R) -> R {
    let (infos, holes) = (jv::arr(ctx.drill_in.get("infos")).to_vec(), jv::arr(ctx.drill_in.get("holes")).to_vec());
    let fi = |r: &Value| if jv::s(r, "name") == "gone" { -1 } else { jv::s(r, "name").parse::<i64>().unwrap_or(-1) };
    let ci = |i: i64| infos.get(i as usize).filter(|v| !v.is_null()).cloned();
    let ho = || holes.to_vec();
    f(&op::DrillModel { face_index: &fi, cylinder_info: &ci, holes: &ho })
}
fn pin_list(ctx: &Ctx, study: &Value, tool: &Value) -> Result<Vec<Value>, String> {
    let sides = jv::obj(vec![("pins", Value::Array(vec![jv::pt2([30.0, 5.0])])), ("pinDia", jv::num(6.0))]);
    op::pin_hole_list(study, &sides, &ctx.pin["mainModel"], tool, &h_at)
}

fn answer(c: &Value, ctx: &Ctx) -> Result<Value, String> {
    let f = c.get("fn").and_then(Value::as_str).unwrap_or("");
    let i = dec(c.get("input").unwrap_or(&Value::Null));
    Ok(match f {
        "safeLink" => Value::Bool(op::safe_link(
            p2(i.get("a")),
            p2(i.get("b")),
            &region(&ctx.regions, jv::s(&i, "rn")),
            n(&i, "dmin"),
            jv::truthy(i.get("grow")),
        )),
        "insideAlong" => Value::Bool(op::inside_along(p2(i.get("a")), p2(i.get("b")), &region(&ctx.regions, jv::s(&i, "rn")))),
        "lifted" => jv::num(op::lifted(clamp_z(&i), n(&i, "z"))),
        "endZ" => jv::num(op::end_z(clamp_z(&i), n(&i, "top"), &jv::obj(vec![("clearance", jv::num(n(&i, "clearance")))]))),
        "offsetTree" => Value::Array(op::offset_tree(&region(&ctx.regions, jv::s(&i, "rn")), n(&i, "d0"), n(&i, "s"))),
        "rasterPasses" => {
            let r = op::raster_passes(&region(&ctx.regions, jv::s(&i, "rn")), n(&i, "d0"), n(&i, "step"), n(&i, "angle"));
            let runs = Value::Array(
                r.runs
                    .iter()
                    .map(|run| Value::Array(run.iter().map(|pc| Value::Array(vec![jv::pt2(pc[0]), jv::pt2(pc[1])])).collect()))
                    .collect(),
            );
            jv::obj(vec![("core", loops_json(&r.core)), ("runs", runs), ("passes", jv::num(r.passes))])
        }
        "hasDetail" => Value::Bool(op::has_detail(&i["st"], &i["st"]["ops"][0])),
        "detailOf" => {
            let st = &i["st"];
            let r = op::detail_of(st, &st["ops"][1], n(&i, "toolD"))?;
            jv::obj(vec![("main", r.main), ("tool", r.tool), ("op", r.op)])
        }
        "clampFloor" => {
            let mut study = jv::obj(vec![("setup", i["setup"].clone()), ("ops", i["ops"].clone())]);
            // the oracle's study carries `machine: {}` unless the case sets one
            if study["setup"].get("machine").is_none() {
                jv::set(&mut study["setup"], "machine", jv::obj(vec![]));
            }
            let m = &i["model"];
            let o = jv::arr(m.get("origin"));
            let origin = [jv::as_num(o.first()).unwrap_or(0.0), jv::as_num(o.get(1)).unwrap_or(0.0), jv::as_num(o.get(2)).unwrap_or(0.0)];
            op::clamp_floor(&study, jv::truthy(m.get("sheet")), origin).map_or(Value::String("$undef".into()), jv::num)
        }
        "pinHoleList" => {
            let study = &ctx.pin["pinStudy"];
            Value::Array(op::pin_hole_list(study, &i["sides"], &ctx.pin["mainModel"], &i["tool"], &h_at)?)
        }
        "drillList" => {
            let study = &ctx.pin["pinStudy"];
            let tool = jv::obj(vec![("d", jv::num(5.0))]);
            Value::Array(with_model(ctx, |m| op::drill_list(&i["op"], m, &|| pin_list(ctx, study, &tool)))?)
        }
        "drilledHoles" => {
            let mut st = ctx.drilled_in["hStudy"].clone();
            let id = jv::s(&i, "opId").to_string();
            let found = jv::arr(st.get("ops")).iter().position(|x| jv::s(x, "id") == id);
            let o = match found {
                Some(k) => {
                    if let (Some(Value::Object(patch)), Some(Value::Array(ops))) = (i["over"].get("op"), st.get_mut("ops")) {
                        for (kk, v) in patch {
                            jv::set(&mut ops[k], kk, v.clone());
                        }
                    }
                    jv::arr(st.get("ops"))[k].clone()
                }
                None => jv::obj(vec![("id", id.as_str().into()), ("type", "pocket".into())]),
            };
            Value::Array(with_model(ctx, |m| {
                let list_of = |d: &Value, tool: &Value| op::drill_list(d, m, &|| pin_list(ctx, &ctx.pin["pinStudy"], tool));
                op::drilled_holes(&o, &st, n(&i, "toolD"), &list_of)
            }))
        }
        _ => return Err(format!("unknown fn {f}")),
    })
}

#[test]
fn cam_ops_match_the_js() {
    let cases: Vec<Value> = serde_json::from_str(DATA).expect("oracle json");
    let find = |name: &str| {
        cases
            .iter()
            .find(|c| c.get("fn").and_then(Value::as_str) == Some(name))
            .map(|c| dec(&c["out"])["ok"].clone())
            .unwrap_or(Value::Null)
    };
    let ctx = Ctx {
        regions: find("regions"),
        pin: jv::obj(vec![("pinStudy", find("pinStudy")["pinStudy"].clone()), ("mainModel", find("pinStudy")["mainModel"].clone())]),
        drill_in: find("drillIn"),
        drilled_in: find("drilledIn"),
    };
    let mut bad = Vec::new();
    let mut checked = 0;
    for (k, c) in cases.iter().enumerate() {
        let fname = c.get("fn").and_then(Value::as_str).unwrap_or("");
        if matches!(fname, "regions" | "pinStudy" | "drillIn" | "drilledIn") {
            continue;
        }
        checked += 1;
        let expect = dec(c.get("out").unwrap_or(&Value::Null));
        // a JS `undefined` answer (clampFloor off) is dropped by dec() from the expected object: compare as "$undef"
        let want = match expect.get("ok") {
            Some(v) => v.clone(),
            None => Value::String("$undef".into()),
        };
        match (expect.get("error"), answer(c, &ctx)) {
            (Some(e), Err(g)) => {
                if e.as_str() != Some(g.as_str()) {
                    bad.push(format!("case {k} {fname}: error {g} != {e}"));
                }
            }
            (Some(e), Ok(v)) => bad.push(format!("case {k} {fname}: JS threw {e}, Rust gave {v}")),
            (None, Err(e)) => bad.push(format!("case {k} {fname}: Rust error {e}")),
            (None, Ok(v)) => close(&v, &want, &format!("case {k} {fname}"), &mut bad),
        }
    }
    assert!(checked >= 100, "only {checked} cases");
    bad.truncate(25);
    assert!(bad.is_empty(), "{} mismatches:\n{}", bad.len(), bad.join("\n"));
}
