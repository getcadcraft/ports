//! cs-lib-io.js (0.17.0) against the JS: `tests/cs_lib_io_oracle.mjs` saved every answer.
//!   node tests/cs_lib_io_oracle.mjs <app dir> tests/data/cs_lib_io_oracle.json

mod fp19b;

use cc_part::cs_lib_io as IO;
use cc_part::jv;
use fp19b::{arr3 as _, replay};
use serde_json::Value;

const DATA: &str = include_str!("data/cs_lib_io_oracle.json");

fn nums(v: Option<&Value>) -> Vec<f64> {
    fp19b::nums(v)
}
fn bytes(b: Vec<u8>) -> Value {
    Value::Array(b.into_iter().map(|x| jv::num(f64::from(x))).collect())
}
fn model(m: IO::Model) -> Value {
    jv::obj(vec![
        ("t", "model".into()),
        ("source", m.source.into()),
        ("ref", m.ref_.into()),
        ("nodes", jv::nums(&m.nodes)),
        ("elems", jv::nums(&m.elems.iter().map(|x| f64::from(*x)).collect::<Vec<_>>())),
        ("triFace", m.tri_face.map_or(Value::Null, |f| jv::nums(&f.iter().map(|x| f64::from(*x)).collect::<Vec<_>>()))),
        ("faces", m.faces.unwrap_or(Value::Null)),
    ])
}
fn err(e: String) -> Value {
    jv::obj(vec![("error", e.into())])
}

fn run(fname: &str, i: &Value) -> Option<Value> {
    Some(match fname {
        "writeCsv" => {
            let n = jv::n(i, "n") as usize;
            let m = jv::n(i, "m") as usize;
            let headers: Vec<String> = match i.get("headers") {
                Some(Value::Array(a)) => a.iter().map(|x| x.as_str().unwrap_or("").to_string()).collect(),
                Some(Value::String(s)) => s.chars().map(String::from).collect(),
                _ => vec![],
            };
            bytes(IO::write_csv(&nums(i.get("data")), n, m, &headers))
        }
        "writeStl" => {
            let m = i.get("mesh").cloned().unwrap_or(Value::Null);
            let mesh = IO::TriMesh { nodes: nums(m.get("nodes")), elems: nums(m.get("elems")).iter().map(|x| IO::to_int32(*x)).collect() };
            let name = i.get("name").and_then(Value::as_str).unwrap_or("model");
            match IO::write_stl(&mesh, name) {
                Ok(b) => bytes(b),
                Err(e) => err(e),
            }
        }
        "modelFromMesh" => {
            let m = i.get("m").cloned().unwrap_or(Value::Null);
            let o = i.get("o").cloned().unwrap_or(Value::Null);
            let tf = m.get("triFace").map(|v| nums(Some(v)));
            let source = o.get("source").and_then(Value::as_str).unwrap_or("file").to_string();
            let reference = match o.get("ref") {
                Some(Value::String(s)) => s.clone(),
                Some(v) => cc_part::js::str_of(Some(v)),
                None => String::new(),
            };
            match IO::model_from_mesh(
                &nums(m.get("positions")),
                &nums(m.get("indices")),
                tf.as_deref(),
                &source,
                &reference,
                o.get("faces"),
            ) {
                Ok(r) => model(r),
                Err(e) => err(e),
            }
        }
        "cleanName" => match IO::clean_name(i.as_str()) {
            Ok(s) => s.into(),
            Err(e) => err(e),
        },
        "vendorUrl" => {
            let mut u = IO::VendorUrls::default();
            if let Some(o) = i.get("over").filter(|o| o.is_object()) {
                u.set(o);
            }
            let base = "file:///APP/cs-lib-io.js";
            let v = u.vendor_url(jv::s(i, "key"), base, "");
            // the JS resolves against the app dir four levels up: only the tail after the app dir's own prefix is compared
            let tail = |s: &str| s.replace("file:///APP/", "APP/");
            jv::obj(vec![("url", tail(&v.url).into()), ("path", tail(&v.path.replace("/APP/", "APP/")).into())])
        }
        "memoryFs" => {
            let mut fs = IO::MemoryFs::default();
            let mut out: Vec<Value> = Vec::new();
            let ok = |v: Value| jv::obj(vec![("ok", v)]);
            let res = |r: Result<(), String>| match r {
                Ok(()) => ok(Value::Null),
                Err(e) => err(e),
            };
            out.push(res(fs.put(" a.txt ", &[1, 2])));
            out.push(res(fs.put("", &[1])));
            out.push(match fs.read_file("a.txt") {
                Ok(b) => ok(b.map_or(Value::Null, |b| jv::nums(&b.iter().map(|x| f64::from(*x)).collect::<Vec<_>>()))),
                Err(e) => err(e),
            });
            out.push(match fs.read_file("nope") {
                Ok(b) => ok(b.map_or(Value::Null, |_| 1.into())),
                Err(e) => err(e),
            });
            out.push(match fs.read_file("x\0") {
                Ok(_) => ok(Value::Null),
                Err(e) => err(e),
            });
            out.push(res(fs.write_file("b.csv", &[9], Some("text/csv"))));
            out.push(res(fs.write_file("a.txt", &[7], None)));
            out.push(ok(Value::Array(fs.list_files().into_iter().map(Value::String).collect())));
            out.push(match fs.read_file("a.txt") {
                Ok(b) => ok(b.map_or(Value::Null, |b| jv::nums(&b.iter().map(|x| f64::from(*x)).collect::<Vec<_>>()))),
                Err(e) => err(e),
            });
            let w: Vec<Value> = fs
                .written
                .iter()
                .map(|(n, b, m)| {
                    Value::Array(vec![
                        n.clone().into(),
                        jv::nums(&b.iter().map(|x| f64::from(*x)).collect::<Vec<_>>()),
                        m.clone().map_or(Value::Null, Value::String),
                    ])
                })
                .collect();
            jv::obj(vec![("out", Value::Array(out)), ("w", Value::Array(w))])
        }
        _ => return None,
    })
}

#[test]
fn cs_lib_io_matches_the_js() {
    let (n, bad) = replay(DATA, &run);
    assert!(bad.is_empty(), "{} of {n} cases differ:\n{}", bad.len(), bad.iter().take(25).cloned().collect::<Vec<_>>().join("\n"));
    assert!(n > 100);
}
