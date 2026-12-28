//! cam-machcheck.js and cam-machview.js against the JS (`tests/cam_machcheck_a2_oracle.mjs`): `machinePlace`, `travelCheck`,
//! `kindOfPath`, `fixOf`, `machineShapes`. Numbers at 1e-9.

mod a2_common;
use a2_common::{dec, replay};
use cc_part::cam_machcheck as mc;
use cc_part::cam_machview as mv;
use cc_part::jv;
use serde_json::{Value, json};

const DATA: &str = include_str!("data/cam_machcheck_a2_oracle.json");

fn def(extra: &[(&str, Value)]) -> Value {
    let mut d = json!({"name": "Test", "kind": "mill", "travel": [300, 200, 150], "rotary": {"a": [-30, 120], "b": null, "c": null}, "pockets": 3, "feedMax": 1500});
    for (k, v) in extra {
        jv::set(&mut d, k, v.clone());
    }
    d
}
fn setup(mn: &str, mcs: &Value) -> Value {
    let mut m = json!({"post": "grbl", "kin": "none", "rotaryIn": "table", "def": def(&[])});
    if let Some(o) = mcs.get(mn).and_then(Value::as_object) {
        for (k, v) in o {
            if v.as_str() == Some("$undef") {
                jv::del(&mut m, k);
            } else {
                jv::set(&mut m, k, v.clone());
            }
        }
    }
    if mn == "none" {
        // `{def: undefined}` in the JS: the oracle's JSON drops it
        jv::del(&mut m, "def");
    }
    json!({ "machine": m })
}
fn pt(v: &Value) -> Option<[f64; 3]> {
    let a = v.as_array()?;
    if a.len() != 3 {
        return None;
    }
    Some([a[0].as_f64()?, a[1].as_f64()?, a[2].as_f64()?])
}

/// A JS typed array in JSON: an object keyed by index.
fn typed(v: &[u32]) -> Value {
    Value::Object(v.iter().enumerate().map(|(k, x)| (k.to_string(), jv::num(f64::from(*x)))).collect())
}

fn answer(fix: &Value, f: &str, i: &Value) -> Result<Value, String> {
    let (progs, mcs) = (&fix["progs"], &fix["mcs"]);
    let stock = json!({"min": [0, 0, -10], "max": [100, 60, 0]});
    let fixt = json!([{"name": "Vise", "min": [-20, 10, -30], "max": [50, 50, -10]}, {"min": [250, 0, -5], "max": [320, 40, 0]}, {"name": "Bad", "min": [1, 2], "max": [3, 4]}]);
    let paths_of = |pn: &str| -> Vec<Value> { jv::arr(progs.get(pn)).to_vec() };
    Ok(match f {
        "progs" | "mcs" => fix[if f == "progs" { "progs" } else { "mcs" }].clone(),
        "machinePlace" => {
            let st = if jv::truthy(i.get("stk")) { Some(&stock) } else { None };
            match mc::machine_place(&paths_of(jv::s(i, "pn")), &setup(jv::s(i, "mn"), mcs), st)? {
                Some(a) => jv::pt3(a),
                None => Value::Null,
            }
        }
        "travelCheck" => {
            let st = if jv::truthy(i.get("stk")) { Some(&stock) } else { None };
            let fx: Vec<Value> = if jv::truthy(i.get("fx")) { jv::arr(Some(&fixt)).to_vec() } else { vec![] };
            Value::Array(mc::travel_check(&paths_of(jv::s(i, "pn")), &setup(jv::s(i, "mn"), mcs), st, &fx)?)
        }
        "noSetup" => {
            let a = mc::machine_place(&[], &Value::Null, None)?.map_or(Value::Null, jv::pt3);
            let b = mc::machine_place(&[], &json!({}), None)?.map_or(Value::Null, jv::pt3);
            let c = Value::Array(mc::travel_check(&[], &Value::Null, None, &[])?);
            let d = Value::Array(mc::travel_check(&paths_of("inside"), &json!({}), None, &[])?);
            json!([a, b, c, d])
        }
        "fixOf" => {
            let r = |v: Option<Value>| -> Value {
                let o = mc::fix_of(v);
                jv::obj(o)
            };
            json!([r(None), r(None), r(Some(json!({"kind": "x"}))), r(Some(json!(0))), r(Some(json!("s")))])
        }
        "kindOfPath" => {
            let lathe = paths_of("lathe");
            let k = |l: &[Value], id: &str| mc::kind_of_path(l, Some(&json!(id))).unwrap_or(Value::Null);
            json!([k(&lathe, "a"), k(&lathe, "zz"), k(&[], "a"), k(&paths_of("inside"), "a")])
        }
        "machineShapes" => {
            let d = i.get("d").filter(|v| !v.is_null());
            let place = i.get("place").and_then(pt);
            let o = i.get("o");
            let (st, fx): (Option<&Value>, Vec<Value>) = match o {
                Some(o) => (o.get("stock"), jv::arr(o.get("fixtures")).to_vec()),
                None => (None, vec![]),
            };
            match mv::machine_shapes(d, place, st, &fx) {
                None => Value::Null,
                Some(s) => jv::obj(vec![
                    ("table", jv::obj(vec![("positions", jv::nums(&s.positions)), ("indices", typed(&s.indices))])),
                    ("outline", Value::Array(s.outline.iter().map(|p| jv::pt3(*p)).collect())),
                    (
                        "over",
                        Value::Array(
                            s.over
                                .iter()
                                .map(|o| jv::obj(vec![("what", o.what.clone().into()), ("side", o.side.into()), ("by", jv::num(o.by))]))
                                .collect(),
                        ),
                    ),
                ]),
            }
        }
        other => return Err(format!("unknown fn {other}")),
    })
}

#[test]
fn machcheck_matches_the_js() {
    let cases: Vec<Value> = serde_json::from_str(DATA).unwrap_or_default();
    let get = |name: &str| dec(&cases.iter().find(|c| c["fn"] == name).map(|c| c["out"]["ok"].clone()).unwrap_or(Value::Null));
    // the programs have `moves: undefined` in one path: the oracle's "$undef" is dropped by dec
    let fix = json!({"progs": get("progs"), "mcs": get("mcs")});
    let (n, bad) = replay(DATA, &|f, i| answer(&fix, f, i));
    assert!(n > 800, "cases: {n}");
    assert!(bad.is_empty(), "{} differ, first: {:#?}", bad.len(), bad.iter().take(6).collect::<Vec<_>>());
}
