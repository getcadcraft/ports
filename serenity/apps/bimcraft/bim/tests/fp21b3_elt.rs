//! element-types.js and quantity-method.js of BimCraft 0.17.0 against the release's own answers (tests/data/fp21b3_elt_oracle.json, made by
//! tests/fp21b3_elt_oracle.mjs on the base model tests/data/fp21b3_base.ifc made by tests/fp21b3_bases.mjs).
mod common_e;
use cc_bim::draw::element_types as et;
use cc_bim::draw::writer::W;
use cc_bim::qty_methods as qm;
use cc_bim::quantity_method as qmeth;
use common_e::{close, f, load, open, run_op};
use serde_json::{Value as J, json};

fn base() -> String {
    std::fs::read_to_string(format!("{}/tests/data/fp21b3_base.ifc", env!("CARGO_MANIFEST_DIR"))).unwrap()
}
fn s(v: &J) -> String {
    v.as_str().unwrap_or("").to_string()
}

#[test]
fn element_types_pure() {
    let o = load("fp21b3_elt_oracle.json");
    let p = &o["pure"];
    let mut starters = Vec::new();
    for k in et::ELEMENT_KINDS {
        let l: Vec<J> = et::element_starters(k).iter().map(|x| et::starter_recipe(k, x.key).unwrap().unwrap()).collect();
        starters.push(json!([k, l]));
    }
    close(&json!(starters), &p["starters"], "starters");
    for r in p["recipes"].as_array().unwrap() {
        let key = s(&r[0]);
        let kind = key.split('-').next().unwrap();
        close(&et::starter_recipe(kind, &key).unwrap().unwrap_or(J::Null), &r[1], &format!("recipe {key}"));
    }
    let tot: Vec<f64> =
        [json!({"layers": [{"t": 10}, {"t": 2.5}]}), json!({"layers": []}), json!({}), J::Null].iter().map(et::type_total).collect();
    close(&json!(tot), &p["totals"], "totals");
    for r in p["ifc"].as_array().unwrap() {
        let got = et::type_ifc(r[0].as_str().unwrap()).map_or(json!({"threw": "x"}), |(c, d)| json!({"class": c, "predefined": d}));
        if r[1].get("threw").is_some() {
            assert_eq!(got, json!({"threw": "x"}), "ifc {r}");
        } else {
            close(&got, &r[1], &format!("ifc {r}"));
        }
    }
    let mut api = open(base());
    let mut w = W::new(&mut api).unwrap();
    for r in p["elementType"].as_array().unwrap() {
        let got = et::element_type(&s(&r[0]), &s(&r[1]), et::Source::Writer(&mut w)).unwrap();
        close(&got.unwrap_or(J::Null), &r[2], &format!("elementType {r:?}"));
    }
    for r in p["elementTypes"].as_array().unwrap() {
        let k = s(&r[0]);
        let got: Vec<String> = et::element_types(&mut w, &k).unwrap().iter().map(|x| s(&x["key"])).collect();
        close(&json!(got), &r[1], &format!("elementTypes {k}"));
    }
    // quantity method
    let ids: Vec<String> = qm::builtin_methods().iter().map(|m| s(&m["id"])).collect();
    close(&json!(ids), &p["methodIds"], "method ids");
    let st = qmeth::read_method_setting(Some(&mut w));
    close(&json!({"id": st.id, "own": st.own, "missing": st.missing, "name": st.method["name"]}), &p["setting0"], "setting0");
    for (i, q) in ["wall.side", "floor", "finish.wall", "finish.ceiling"].iter().enumerate() {
        close(&qmeth::rule_of(&mut w, q).unwrap_or(J::Null), &p["rule0"][i], q);
    }
    assert_eq!(qmeth::read_method_setting(None).id, s(&p["nullW"]));
}

#[test]
fn element_types_ops() {
    let o = load("fp21b3_elt_oracle.json");
    let info = load("fp21b3_base_info.json");
    let own = o["own"].clone();
    for op in o["ops"].as_array().unwrap() {
        let steps = op["steps"].as_array().unwrap().clone();
        let (info, own) = (info.clone(), own.clone());
        run_op(base(), op, move |w: &mut W<'_>| {
            let mut out: Vec<J> = Vec::new();
            for st in &steps {
                let fl = |i: u64| f(&info["floors"][i as usize]["id"]);
                let r = match st["fn"].as_str().unwrap() {
                    "ensure" => match et::ensure_type_line(w, &s(&st["kind"]), &s(&st["key"])) {
                        Ok(t) => {
                            json!({"id": t.id, "set": t.set, "key": t.ty["key"], "name": t.ty["name"], "layers": t.ty["layers"].as_array().map(Vec::len), "lod": t.ty["lod"]})
                        }
                        Err(e) => json!({"threw": e.0}),
                    },
                    "assign" => match et::assign_type(w, fl(st["fl"].as_u64().unwrap()), &s(&st["kind"]), &s(&st["key"])) {
                        Ok(t) => json!({"key": t["key"], "name": t["name"]}),
                        Err(e) => json!({"threw": e.0}),
                    },
                    "release" => {
                        et::release_type(w, fl(st["fl"].as_u64().unwrap()))?;
                        json!({})
                    }
                    "write" => {
                        let m = qmeth::write_method_setting(w, &s(&st["id"]), if st.get("own").is_some() { Some(&own) } else { None })?;
                        json!({"name": m["name"]})
                    }
                    "read" => {
                        let r = qmeth::read_method_setting(Some(&mut *w));
                        let rules: Vec<J> = ["wall.side", "floor", "finish.wall", "finish.ceiling"]
                            .iter()
                            .map(|q| qmeth::rule_of(w, q).unwrap_or(J::Null))
                            .collect();
                        json!({"id": r.id, "missing": r.missing, "own": r.own.as_ref().map(|m| m["id"].clone()), "rules": rules})
                    }
                    other => panic!("{other}"),
                };
                out.push(r);
            }
            Ok(json!({"steps": out}))
        });
    }
}
