//! model-write.js atomic() of BimCraft 0.17.0 against the release's own answers (tests/data/fp21b3_atomic_oracle.json, made by
//! tests/fp21b3_atomic_oracle.mjs).
mod common_e;
use cc_bim::api::{JsErr, R};
use cc_bim::draw::writer::{W, atomic};
use cc_bim::wapi::{Api, JV};
use common_e::{load, open};
use serde_json::{Value as J, json};

fn pt(api: &mut Api, fail: bool) -> R<()> {
    let mut w = W::new(api)?;
    w.run(|w| {
        w.make("IFCCARTESIANPOINT", vec![JV::L(vec![JV::Num(1.0), JV::Num(2.0), JV::Num(3.0)])])?;
        if fail {
            return Err(JsErr("inner".into()));
        }
        Ok(())
    })?;
    Ok(())
}
fn count(api: &Api) -> usize {
    api.ids("IFCCARTESIANPOINT", false).len()
}

#[test]
fn atomic_runs() {
    let o = load("fp21b3_atomic_oracle.json");
    let text = std::fs::read_to_string(format!("{}/tests/data/fp21b3_base.ifc", env!("CARGO_MANIFEST_DIR"))).unwrap();
    for c in o.as_array().unwrap() {
        let name = c["name"].as_str().unwrap();
        let mut api = open(text.clone());
        let before = count(&api);
        let boom = |m: &str| -> R<()> { Err(JsErr(m.into())) };
        let r: R<()> = atomic(&mut api, |api| match name {
            "ok" => {
                pt(api, false)?;
                pt(api, false)
            }
            "fail after two runs" => {
                pt(api, false)?;
                pt(api, false)?;
                boom("boom")
            }
            "fail inside a run" => {
                pt(api, false)?;
                pt(api, true)
            }
            "nested ok then outer fail" => {
                atomic(api, |a| pt(a, false))?;
                pt(api, false)?;
                boom("outer")
            }
            "nested fail caught" => {
                pt(api, false)?;
                let _ = atomic(api, |a| {
                    pt(a, false)?;
                    boom("n")
                });
                pt(api, false)
            }
            "nested fail uncaught" => {
                atomic(api, |a| {
                    pt(a, false)?;
                    pt(a, false)
                })?;
                atomic(api, |a| {
                    pt(a, false)?;
                    boom("n2")
                })
            }
            other => panic!("{other}"),
        });
        let threw: J = match &r {
            Ok(()) => J::Null,
            Err(e) => json!(e.0),
        };
        let want = if c["threw"].is_null() { J::Null } else { json!(c["threw"].as_str().unwrap()) };
        assert_eq!(threw, want, "{name}: threw");
        assert_eq!(count(&api) as i64 - before as i64, c["delta"].as_i64().unwrap(), "{name}: points made");
    }
}
