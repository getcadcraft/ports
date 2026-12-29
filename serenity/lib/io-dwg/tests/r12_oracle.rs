//! JS-oracle test for `cc_io_dwg::read_r12` (dwg/read-r12.js of the 0.17.0 tree) and its use by `read_dwg`.
//!
//! Expected values are the Node output of the real JS reader (`tests/r12_oracle.mjs`, `data/r12_oracle.json`):
//!   node tests/r12_oracle.mjs <modelcraft-0.17.0 app folder> [file.dwg ...] > tests/data/r12_oracle.json
//! * `synthetic`: small R10 / R12 files built by that script (their bytes are in the JSON): the whole model is compared, numbers to 1e-9
//!   (relative), text and structure exactly, and a hash of the canonical form besides.
//! * `samples`: real R10 / R12 files (not kept in the repo: their origin is unknown). Only the size, a summary and a 64-bit hash of the
//!   canonical model were kept. When the environment variable `CC_R12_SAMPLES` names a folder with those files, every file of it is read
//!   and must match a sample of the JSON by size and hash; without it that part of the test is skipped.

use cc_io_dwg::value::{Obj, V, js_num, json_str};
use cc_io_dwg::{ReadOpts, read_dwg};
use serde_json::Value;

const ORACLE: &str = include_str!("data/r12_oracle.json");

fn canon(v: &V, out: &mut String) {
    match v {
        V::Null => out.push_str("null"),
        V::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        V::Num(n) => js_num(*n, out),
        V::Str(s) => json_str(s, out),
        V::Bytes(_) => out.push_str("null"),
        V::Arr(a) => {
            out.push('[');
            for (i, x) in a.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                canon(x, out);
            }
            out.push(']');
        }
        V::Obj(o) => canon_obj(o, out),
    }
}
fn canon_obj(o: &Obj, out: &mut String) {
    let mut ks: Vec<&(std::borrow::Cow<'static, str>, V)> = o.0.iter().collect();
    ks.sort_by(|a, b| a.0.encode_utf16().cmp(b.0.encode_utf16()));
    out.push('{');
    for (i, (k, v)) in ks.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        json_str(k, out);
        out.push(':');
        canon(v, out);
    }
    out.push('}');
}
fn fnv(s: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325; // FNV-1a, 64 bit
    for b in s.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{h:016x}")
}
fn stripped(m: &Obj) -> Obj {
    let mut c = m.clone();
    if let Some(r) = c.obj_mut("report") {
        r.remove("ms");
    }
    c
}
fn hash_of(m: &Obj) -> String {
    let mut s = String::new();
    canon_obj(&stripped(m), &mut s);
    fnv(&s)
}
fn hex_bytes(h: &str) -> Vec<u8> {
    (0..h.len() / 2).map(|i| u8::from_str_radix(&h[i * 2..i * 2 + 2], 16).unwrap()).collect()
}

fn diff(path: &str, got: &Value, want: &Value, out: &mut Vec<String>) {
    match (got, want) {
        (Value::Number(a), Value::Number(b)) => {
            let (a, b) = (a.as_f64().unwrap_or(f64::NAN), b.as_f64().unwrap_or(f64::NAN));
            if !matches!((a - b).abs().partial_cmp(&(1e-9 * b.abs().max(1.0))), Some(std::cmp::Ordering::Less | std::cmp::Ordering::Equal))
            {
                out.push(format!("{path}: {a} != {b}"));
            }
        }
        (Value::Array(a), Value::Array(b)) => {
            if a.len() != b.len() {
                out.push(format!("{path}: length {} != {}", a.len(), b.len()));
                return;
            }
            for (i, (x, y)) in a.iter().zip(b).enumerate() {
                diff(&format!("{path}[{i}]"), x, y, out);
            }
        }
        (Value::Object(a), Value::Object(b)) => {
            for (k, y) in b {
                match a.get(k) {
                    Some(x) => diff(&format!("{path}.{k}"), x, y, out),
                    None => out.push(format!("{path}.{k}: missing")),
                }
            }
            for k in a.keys() {
                if !b.contains_key(k) {
                    out.push(format!("{path}.{k}: extra"));
                }
            }
        }
        (a, b) => {
            if a != b {
                out.push(format!("{path}: {a} != {b}"));
            }
        }
    }
}

fn to_value(o: &Obj) -> Value {
    serde_json::from_str(&V::Obj(stripped(o)).to_json()).unwrap()
}

#[test]
fn synthetic_r10_and_r12_files_match_the_js() {
    let o: Value = serde_json::from_str(ORACLE).unwrap();
    let list = o["synthetic"].as_array().unwrap();
    let (mut models, mut errors) = (0, 0);
    for c in list {
        let name = c["name"].as_str().unwrap();
        let bytes = hex_bytes(c["hex"].as_str().unwrap());
        if let Some(want) = c.get("err").and_then(|e| e.as_str()) {
            let e = cc_io_dwg::read_r12::read_r12(&bytes).expect_err(name);
            assert_eq!(e.message(), want, "{name}");
            assert_eq!(matches!(e, cc_io_dwg::read_r12::R12Error::Unsupported(_)), c["unsupported"] == "UnsupportedDwg", "{name}");
            errors += 1;
            continue;
        }
        let m = if c["how"] == "readDwg" { read_dwg(&bytes, &ReadOpts::default()) } else { cc_io_dwg::read_r12::read_r12(&bytes).unwrap() };
        let mut d = Vec::new();
        diff(name, &to_value(&m), &c["model"], &mut d);
        assert!(d.is_empty(), "{} differences:\n{}", d.len(), d.iter().take(25).cloned().collect::<Vec<_>>().join("\n"));
        assert_eq!(hash_of(&m), c["hash"].as_str().unwrap(), "{name}: canonical hash");
        models += 1;
    }
    assert!(models >= 6 && errors >= 3, "ran {models} models and {errors} errors");
}

#[test]
fn real_r10_and_r12_files_match_the_js_when_they_are_at_hand() {
    let o: Value = serde_json::from_str(ORACLE).unwrap();
    let samples = o["samples"].as_array().unwrap();
    assert!(samples.len() >= 10);
    let Some(dir) = std::env::var_os("CC_R12_SAMPLES") else {
        eprintln!("CC_R12_SAMPLES not set: the real-file part is skipped ({} samples in the oracle)", samples.len());
        return;
    };
    let mut n = 0;
    for ent in std::fs::read_dir(dir).unwrap() {
        let p = ent.unwrap().path();
        let Ok(bytes) = std::fs::read(&p) else { continue };
        let m = cc_io_dwg::read_r12::read_r12(&bytes).unwrap();
        let hash = hash_of(&m);
        let hit = samples.iter().find(|s| s["size"].as_u64() == Some(bytes.len() as u64) && s["hash"] == hash.as_str());
        assert!(hit.is_some(), "file of {} bytes: hash {hash} is in no sample", bytes.len());
        let want = hit.unwrap();
        let notes: Vec<String> =
            m.obj("report").and_then(|r| r.arr("notes")).unwrap().iter().map(|x| x.as_str().unwrap().to_string()).collect();
        assert_eq!(serde_json::json!(notes), want["notes"]);
        let mut d = Vec::new();
        let counts =
            serde_json::from_str::<Value>(&m.obj("report").unwrap().obj("counts").map(|c| V::Obj(c.clone()).to_json()).unwrap()).unwrap();
        diff("counts", &counts, &want["counts"], &mut d);
        assert!(d.is_empty(), "{d:?}");
        n += 1;
    }
    assert!(n >= 5, "only {n} files");
}
