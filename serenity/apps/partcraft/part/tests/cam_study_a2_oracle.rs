//! The 0.17.0 tables and readers of cam.js against the JS (`tests/cam_study_a2_oracle.mjs`): operation types, groups, OP_PARAMS,
//! defaultParams, readParams, readSetup. Numbers at 1e-9.

mod a2_common;
use a2_common::replay;
use cc_part::cam;
use cc_part::jv;
use serde_json::Value;

const DATA: &str = include_str!("data/cam_study_a2_oracle.json");

fn answer(f: &str, i: &Value) -> Result<Value, String> {
    let ty = jv::s(i, "ty");
    Ok(match f {
        "types" => Value::Array(cam::OP_TYPE_KEYS.iter().map(|k| (*k).into()).collect()),
        "groups" => {
            let mut o = jv::obj(vec![]);
            for k in cam::OP_TYPE_KEYS {
                if let Some(g) = cam::op_group(k) {
                    jv::set(&mut o, k, g.into());
                }
            }
            o
        }
        "params" => {
            let mut o = jv::obj(vec![]);
            for k in cam::OP_TYPE_KEYS {
                if let Some(p) = cam::op_params_json(k) {
                    jv::set(&mut o, k, p);
                }
            }
            o
        }
        "defaultParams" => cam::default_params(ty),
        "canTilt" => Value::Bool(cam::can_tilt(ty)),
        "readParams" => cam::read_params(ty, i.get("p"))?,
        "newSetup" => cam::new_setup(),
        "readSetup" => cam::read_setup(i.get("j"))?,
        other => return Err(format!("unknown fn {other}")),
    })
}

#[test]
fn study_tables_match_the_js() {
    let (n, bad) = replay(DATA, &answer);
    assert!(n > 500, "cases: {n}");
    assert!(bad.is_empty(), "{} differ, first: {:#?}", bad.len(), bad.iter().take(10).collect::<Vec<_>>());
}
