//! print-objects.js (0.17.0) against the JS: `node tests/oracle_js/print_objects.mjs <partcraft-0.17.0>/app > tests/data/print_objects_oracle.json`.

mod p1common;

use cc_part::print_objects as po;
use p1common::{report, same};
use serde_json::{Value, json};

const DATA: &str = include_str!("data/print_objects_oracle.json");

fn mesh(root: &Value, key: &str) -> (Vec<f64>, Vec<u32>) {
    let m = &root["meshes"][key];
    let p = m["positions"].as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect();
    let i = m["indices"].as_array().unwrap().iter().map(|x| x.as_u64().unwrap() as u32).collect();
    (p, i)
}
fn body(root: &Value, id: &str, key: &str) -> po::Body {
    let (positions, indices) = mesh(root, key);
    po::Body { id: id.into(), positions, indices }
}
/// The objects of one set with their meshes put back.
fn objects(root: &Value, name: &str) -> Vec<Value> {
    root["objectSets"][name]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| {
            let mut o = o.clone();
            if let Some(k) = o["mesh"].as_str().map(str::to_string) {
                let m = &root["meshes"][k.as_str()];
                o["positions"] = m["positions"].clone();
                o["indices"] = m["indices"].clone();
            }
            o.as_object_mut().unwrap().remove("mesh");
            // a key the JS did not have is a null here
            let nulls: Vec<String> = o.as_object().unwrap().iter().filter(|(_, v)| v.is_null()).map(|(k, _)| k.clone()).collect();
            for k in nulls {
                o.as_object_mut().unwrap().remove(&k);
            }
            o
        })
        .collect()
}
fn sum(list: &[Value]) -> Value {
    Value::Array(
        list.iter()
            .map(|o| {
                json!({"id": o.get("id").cloned().unwrap_or(Value::Null), "name": o.get("name").cloned().unwrap_or(Value::Null), "color": o.get("color").cloned().unwrap_or(Value::Null),
                    "triColors": o.get("triColors").cloned().unwrap_or(Value::Null), "parts": o.get("parts").and_then(Value::as_array).map_or(Value::Null, |p| sum(p))})
            })
            .collect(),
    )
}
fn opt(c: &Value, k: &str) -> Option<Value> {
    if c["undef"].as_bool() == Some(true) { None } else { Some(c[k].clone()) }
}

#[test]
fn print_objects_against_js() {
    let root: Value = serde_json::from_str(DATA).unwrap();
    let mut bad = Vec::new();
    same(&root["consts"]["tol"], &json!(po::TOL), "tol", &mut bad);
    same(&root["consts"]["share"], &json!(po::FLAT_SHARE), "share", &mut bad);
    for (i, c) in root["find"].as_array().unwrap().iter().enumerate() {
        let name = c["set"].as_str().unwrap();
        let tol = c["tol"].as_f64().unwrap_or(po::TOL);
        let got = match name {
            "mesh-key" => {
                let a = Value::Object(serde_json::Map::from_iter([
                    ("id".to_string(), json!("a")),
                    (
                        "mesh".to_string(),
                        json!({"positions": root["meshes"]["host"]["positions"], "indices": root["meshes"]["host"]["indices"]}),
                    ),
                ]));
                let b = Value::Object(serde_json::Map::from_iter([
                    ("id".to_string(), json!("b")),
                    (
                        "mesh".to_string(),
                        json!({"positions": root["meshes"]["inlay"]["positions"], "indices": root["meshes"]["inlay"]["indices"]}),
                    ),
                ]));
                po::find_groups(&[po::Body::from_value(&a), po::Body::from_value(&b)], tol)
            }
            "null" => Vec::new(),
            "pair-shuffled" => po::find_groups(&[body(&root, "b", "inlay"), body(&root, "a", "host")], tol),
            _ => {
                let list: Vec<po::Body> = root["sets"][name]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|p| body(&root, p[0].as_str().unwrap(), p[1].as_str().unwrap()))
                    .collect();
                po::find_groups(&list, tol)
            }
        };
        same(&c["r"]["r"], &Value::Array(got), &format!("find[{i}] {name} {}", c["tol"]), &mut bad);
    }
    for (i, c) in root["clean"].as_array().unwrap().iter().enumerate() {
        let raw = opt(c, "raw");
        same(&c["r"]["r"], &po::clean_print_objects(raw.as_ref()).unwrap_or(Value::Null), &format!("clean[{i}] {}", c["raw"]), &mut bad);
    }
    for (i, c) in root["apply"].as_array().unwrap().iter().enumerate() {
        let groups: Vec<Value> = c["groups"].as_array().cloned().unwrap_or_default();
        let ch = opt(c, "choice");
        let ids: Option<Vec<String>> = c["ids"].as_array().map(|a| a.iter().map(|x| x.as_str().unwrap().to_string()).collect());
        let got = po::apply_choice(&groups, ch.as_ref().filter(|v| !v.is_null()), ids.as_deref());
        same(&c["r"]["r"], &Value::Array(got), &format!("apply[{i}] {} {}", c["set"], c["choice"]), &mut bad);
    }
    for (i, c) in root["entries"].as_array().unwrap().iter().enumerate() {
        let list = objects(&root, c["set"].as_str().unwrap());
        if c.get("groups").is_some() {
            same(&c["groups"]["r"], &Value::Array(po::auto_groups(&list)), &format!("autoGroups[{i}] {}", c["set"]), &mut bad);
        } else {
            let g = po::auto_groups(&list);
            same(&c["grouped"]["r"], &sum(&po::group_entries(&list, Some(&g))), &format!("groupEntries[{i}] {}", c["set"]), &mut bad);
            same(&c["none"]["r"], &sum(&po::group_entries(&list, Some(&[]))), &format!("groupEntries none[{i}] {}", c["set"]), &mut bad);
            same(&c["nullG"]["r"], &sum(&po::group_entries(&list, None)), &format!("groupEntries null[{i}] {}", c["set"]), &mut bad);
        }
    }
    for (i, c) in root["modes"].as_array().unwrap().iter().enumerate() {
        let list = objects(&root, c["set"].as_str().unwrap());
        let ch = opt(c, "choice").filter(|v| !v.is_null());
        let nm = c["name"].as_str().unwrap_or("part");
        let id = format!("modes[{i}] {} {}", c["set"], c["choice"]);
        same(&c["mode"], &json!(po::objects_mode(ch.as_ref())), &format!("{id} mode"), &mut bad);
        same(&c["auto"]["r"], &sum(&po::auto_entries(&list, ch.as_ref(), nm)), &format!("{id} auto"), &mut bad);
        same(&c["modeE"]["r"], &sum(&po::mode_entries(&list, ch.as_ref(), nm)), &format!("{id} modeEntries"), &mut bad);
        same(&c["one"]["r"], &sum(&po::one_entry(&list, nm)), &format!("{id} one"), &mut bad);
    }
    for (i, c) in root["with"].as_array().unwrap().iter().enumerate() {
        let part = opt(c, "part").filter(|v| !v.is_null());
        same(
            &c["r"]["r"],
            &po::with_objects_mode(part.as_ref(), c["mode"].as_str().unwrap()),
            &format!("with[{i}] {} {}", c["part"], c["mode"]),
            &mut bad,
        );
    }
    report("print_objects", &bad);
}
