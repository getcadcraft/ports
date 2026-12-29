//! type-values.js of BimCraft 0.17.0 against the release's own answers (tests/data/fp21b5_tv_oracle.json, made by tests/fp21b5_tv_oracle.mjs on the base
//! model tests/data/fp21b3_base.ifc): cleaning untrusted input, names, the formulas worked out, with/without a value, the property set and the reader.
//!   node tests/fp21b5_tv_oracle.mjs tests/data <scratch dir> <release folder> > tests/data/fp21b5_tv_oracle.json
mod common_e;
#[allow(unused_imports)]
use cc_bim::draw::type_values as tv;
use cc_bim::draw::writer::W;
use common_e::{close, load, open, run_op};
use serde_json::{Value as J, json};

fn base() -> String {
    std::fs::read_to_string(format!("{}/tests/data/fp21b3_base.ifc", env!("CARGO_MANIFEST_DIR"))).unwrap()
}
fn vals(v: &J) -> Vec<tv::TypeValue> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|x| tv::TypeValue {
            name: x["name"].as_str().unwrap().to_string(),
            expr: x["expr"].as_str().unwrap().to_string(),
            unit: x["unit"].as_str().unwrap().to_string(),
        })
        .collect()
}
fn dims(d: &J, names: &[&'static str]) -> Vec<(&'static str, f64)> {
    names.iter().filter_map(|n| d.get(*n).and_then(J::as_f64).map(|v| (*n, v))).collect()
}
fn problem(p: Option<tv::Problem>) -> J {
    match p {
        None => J::Null,
        Some(p) => {
            let mut o = json!({"code": p.code});
            if let Some(n) = p.name {
                o["name"] = n.into();
            }
            o
        }
    }
}
fn edited(r: tv::Edited) -> J {
    match r {
        Ok(l) => json!({"values": l.iter().map(tv::TypeValue::to_json).collect::<Vec<_>>()}),
        Err(e) => json!({"error": e}),
    }
}

#[test]
fn pure_type_values() {
    let o = load("fp21b5_tv_oracle.json");
    let p = &o["pure"];
    for (r, want) in p["raws"].as_array().unwrap().iter().zip(p["clean"].as_array().unwrap()) {
        let m = tv::clean_type_values(Some(r));
        let l = tv::list_type_values(&m);
        let n = l.len();
        let got = json!({"n": n, "list": l.iter().take(5).collect::<Vec<_>>(), "last": l.last().cloned().unwrap_or(J::Null)});
        close(&got, want, &format!("clean {r}"));
    }
    for e in p["names"].as_array().unwrap() {
        let n = e[0].as_str().unwrap();
        let got = problem(tv::value_name_problem(n));
        let want = if e[1].is_null() { J::Null } else { e[1].clone() };
        close(&got, &want, &format!("name {n:?}"));
    }
    for e in p["same"].as_array().unwrap() {
        assert_eq!(tv::same_value_name(e[0].as_str().unwrap(), e[1].as_str().unwrap()), e[2].as_bool().unwrap(), "same {e}");
    }
    for e in p["work"].as_array().unwrap() {
        let kind = e["kind"].as_str().unwrap();
        let names = tv::value_fields(kind).unwrap_or(["width", "height", "sill"]);
        let got: Vec<J> = tv::work_out(kind, &vals(&e["vals"]), &dims(&e["d"], &names), None).iter().map(tv::Calc::to_json).collect();
        close(&json!(got), &e["r"], &format!("work {kind} {} {}", e["vals"], e["d"]));
    }
    for e in p["problem"].as_array().unwrap() {
        let got = tv::values_problem(e[0].as_str().unwrap(), &vals(&e[1])).unwrap_or(J::Null);
        close(&got, &e[2], &format!("problem {}", e[0]));
    }
    // withValue: the cases in the oracle's order
    let k = |i: usize| p["with"][i].clone();
    let eight: Vec<tv::TypeValue> = (0..8).map(|i| tv::TypeValue { name: format!("n{i}"), expr: "1".into(), unit: "m".into() }).collect();
    let v = |n: &str, e: &str, u: &str| json!({"name": n, "expr": e, "unit": u});
    let one = vec![tv::TypeValue { name: "Clear".into(), expr: "width * height".into(), unit: "m".into() }];
    let long = "z".repeat(501);
    let cases: Vec<J> = vec![
        edited(tv::with_value("door", &[], &v("Clear", "width * height", "m"))),
        edited(tv::with_value("door", &one, &v(" clear ", "width", "ft"))),
        edited(tv::with_value("door", &[], &v("", "1", "m"))),
        edited(tv::with_value("door", &[], &v("width", "1", "m"))),
        edited(tv::with_value("door", &[], &v("a", "", "m"))),
        edited(tv::with_value("door", &[], &v("a", &long, "m"))),
        edited(tv::with_value("door", &[], &v("a", "width + 1", "m"))),
        edited(tv::with_value("door", &eight, &v("extra", "1", "m"))),
        edited(tv::with_value("door", &eight, &v("n3", "2", "m"))),
        edited(tv::with_value("door", &[], &v("a", "width", "bogus"))),
        edited(tv::with_value("wall", &[], &v("a", "length * 2", "cm"))),
    ];
    assert_eq!(cases.len(), p["with"].as_array().unwrap().len());
    for (i, c) in cases.iter().enumerate() {
        close(c, &k(i), &format!("with {i}"));
    }
    let a = vec![
        tv::TypeValue { name: "a".into(), expr: "width".into(), unit: "m".into() },
        tv::TypeValue { name: "b".into(), expr: "a * 2".into(), unit: "m".into() },
    ];
    let a1 = vec![a[0].clone()];
    let without = [
        edited(tv::without_value("door", &a, "a")),
        edited(tv::without_value("door", &a, "b")),
        edited(tv::without_value("door", &a1, " A ")),
        edited(tv::without_value("door", &a1, "zz")),
    ];
    for (i, c) in without.iter().enumerate() {
        close(c, &p["without"][i], &format!("without {i}"));
    }
    let mk = |kind: &str, key: &str, vs: &[(&str, &str)]| json!({"kind": kind, "key": key, "values": vs.iter().map(|(n, e)| v(n, e, "m")).collect::<Vec<_>>()});
    let raw = json!([
        mk("door", "D", &[("Area", "width * height"), ("Wd", "width"), ("Num", "3")]),
        mk("window", "F", &[("Area", "width * height"), ("Wd", "width * height")]),
        mk("wall", "W", &[("Wd", "length"), ("Bad", "length + 1")])
    ]);
    let types: Vec<J> = tv::type_value_types(&tv::clean_type_values(Some(&raw))).into_iter().map(|(k, t)| json!([k, t])).collect();
    close(&json!(types), &p["types"], "typeValueTypes");
}

#[test]
fn property_set_and_reader() {
    let o = load("fp21b5_tv_oracle.json");
    let walls = o["walls"].as_array().unwrap().clone();
    let wk = o["wk"].as_str().unwrap().to_string();
    for op in o["ops"].as_array().unwrap() {
        let steps = op["steps"].as_array().unwrap().clone();
        let (walls, wk) = (walls.clone(), wk.clone());
        run_op(base(), op, move |w| {
            let mut out: Vec<J> = Vec::new();
            let mut reader: Option<tv::TypeValueReader> = None;
            for s in &steps {
                let r: J = match s["fn"].as_str().unwrap() {
                    "save" => {
                        let key = if s["key"].as_str() == Some(wk.as_str()) { wk.clone() } else { s["key"].as_str().unwrap().to_string() };
                        let id = tv::save_type_values_in(w, s["kind"].as_str().unwrap(), &key, &s["values"])?;
                        json!({"id": id})
                    }
                    "read" => json!({"list": tv::list_type_values(&tv::read_type_values(w))}),
                    "reader" => {
                        let rd = reader.get_or_insert_with(|| tv::TypeValueReader::new(w, None));
                        let mut got = Vec::new();
                        for q in s["q"].as_array().unwrap() {
                            let id = walls[q[0].as_u64().unwrap() as usize]["id"].as_f64().unwrap();
                            got.push(match rd.read(w, id, q[1].as_str().unwrap())? {
                                None => J::Null,
                                Some(x) => json!({"value": x.number.map_or(J::from(x.text.clone()), J::from), "type": "TYPEVALUE", "from": x.name, "name": x.name, "own": false, "calc": x.calc.to_json()}),
                            });
                        }
                        json!({"got": got})
                    }
                    other => panic!("{other}"),
                };
                out.push(r);
            }
            Ok(json!({"steps": out}))
        });
    }
}
