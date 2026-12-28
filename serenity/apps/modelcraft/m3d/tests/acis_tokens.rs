//! JS-oracle tests for `cc_m3d::acis_tokens` (acis/tokens.js at modelcraft-0.17.0, run under Node). Expected values are
//! the Node output in `data/acis_tokens_oracle.json`, made with
//!   node oracle_tokens.mjs > apps/modelcraft/m3d/tests/data/acis_tokens_oracle.json
//! (the script runs `tokenize` on the ACIS test solids of the 0.17.0 tree (`tests/tools/acis/fixtures.mjs`) as SAT text and
//! SAB bytes in versions 400, 700 and 21500, on hand-made texts (headers, sequence numbers, `@` strings, numbers, braces,
//! limits) and on 180 damaged copies of four of them (bytes cut, changed, deleted or inserted)). Each result is compared
//! as a header summary (ok, format, version, strings, reals, history, cut, why) and a digest of every record: the
//! records written as text (`name|seq|fields`, numbers as JS prints them) and hashed with FNV-1a over UTF-16 units.

use cc_m3d::acis_tokens::*;
use cc_m3d::js;
use serde_json::Value;

const ORACLE: &str = include_str!("data/acis_tokens_oracle.json");

fn b64(s: &str) -> Vec<u8> {
    let mut out = Vec::new();
    let (mut acc, mut n) = (0u32, 0);
    for c in s.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => continue,
        };
        acc = (acc << 6) | u32::from(v);
        n += 6;
        if n >= 8 {
            n -= 8;
            out.push(((acc >> n) & 0xFF) as u8);
        }
    }
    out
}
fn latin1_bytes(s: &str) -> Vec<u8> {
    s.chars().map(|c| c as u32 as u8).collect()
}

fn apply_ops(base: &[u8], ops: &Value) -> Vec<u8> {
    let mut b = base.to_vec();
    for o in ops.as_array().map(|a| a.as_slice()).unwrap_or(&[]) {
        if let Some(k) = o["cut"].as_u64() {
            b.truncate(k as usize);
        } else if let Some(a) = o["set"].as_array() {
            let pos = a[0].as_u64().unwrap_or(0) as usize;
            for (i, v) in a[1].as_array().map(|x| x.as_slice()).unwrap_or(&[]).iter().enumerate() {
                if let Some(slot) = b.get_mut(pos + i) {
                    *slot = v.as_u64().unwrap_or(0) as u8;
                }
            }
        } else if let Some(a) = o["del"].as_array() {
            let pos = (a[0].as_u64().unwrap_or(0) as usize).min(b.len());
            let n = (a[1].as_u64().unwrap_or(0) as usize).min(b.len() - pos);
            b.drain(pos..pos + n);
        } else if let Some(a) = o["ins"].as_array() {
            let pos = (a[0].as_u64().unwrap_or(0) as usize).min(b.len());
            let s = latin1_bytes(a[1].as_str().unwrap_or(""));
            b.splice(pos..pos, s);
        }
    }
    b
}

fn fnv(s: &str) -> u32 {
    let mut h: u32 = 0x811c_9dc5;
    for u in s.encode_utf16() {
        h ^= u32::from(u);
        h = h.wrapping_mul(0x0100_0193);
    }
    h
}
fn fe(f: &Field) -> String {
    match f {
        Field::Ptr(i) => format!("p{i}"),
        Field::Open(n) => format!("o{n}"),
        Field::Close => "c".to_string(),
        Field::Num(x) => format!("n{}", js::num_str(*x)),
        Field::Str(s) => format!("s{s}"),
        Field::Bool(true) => "T".to_string(),
        Field::Bool(false) => "F".to_string(),
        Field::Vec3(v) => format!("v{} {} {}", js::num_str(v[0]), js::num_str(v[1]), js::num_str(v[2])),
    }
}
fn canon(t: &Tokens) -> String {
    let recs: Vec<String> =
        t.records
            .iter()
            .map(|r| {
                // a record the re-indexing made up (no name) has no sequence number in the JS
                let seq = if r.name.is_empty() { "u".to_string() } else { r.seq.to_string() };
                format!("{}|{}|{}", r.name, seq, r.f.iter().map(fe).collect::<Vec<_>>().join(","))
            })
            .collect();
    let subs: Vec<String> = t.subtypes.iter().map(|s| format!("{}:{}", s.rec, s.at)).collect();
    format!("{}\n#{}", recs.join("\n"), subs.join(","))
}

fn same_num(v: &Value, x: f64) -> bool {
    match v {
        Value::Null => x.is_nan(),
        Value::String(s) if s == "NaN" => x.is_nan(),
        _ => v.as_f64().is_some_and(|e| (e - x).abs() <= 1e-9 * e.abs().max(1.0)),
    }
}

fn check(name: &str, t: &Tokens, e: &Value) {
    assert_eq!(t.ok, e["ok"].as_bool().unwrap_or(false), "{name} ok");
    assert_eq!(t.format.map(|f| f.name()), e["format"].as_str(), "{name} format");
    if !e["version"].is_null() {
        assert_eq!(t.version, e["version"].as_i64().unwrap_or(-1), "{name} version");
        assert_eq!(t.product.as_deref(), e["product"].as_str(), "{name} product");
        assert_eq!(t.acis_version.as_deref(), e["acisVersion"].as_str(), "{name} acisVersion");
        assert_eq!(t.date.as_deref(), e["date"].as_str(), "{name} date");
    }
    if !e["mm"].is_null() {
        assert!(same_num(&e["mm"], t.mm_per_unit), "{name} mm");
        assert!(same_num(&e["resabs"], t.resabs), "{name} resabs");
        assert!(same_num(&e["resnor"], t.resnor), "{name} resnor");
    }
    assert_eq!(t.history, e["history"].as_bool().unwrap_or(false), "{name} history");
    assert_eq!(t.cut, e["cut"].as_bool().unwrap_or(false), "{name} cut");
    assert_eq!(t.why, e["why"].as_str(), "{name} why");
    assert_eq!(t.records.len() as u64, e["nrec"].as_u64().unwrap_or(u64::MAX), "{name} nrec");
    assert_eq!(t.subtypes.len() as u64, e["nsub"].as_u64().unwrap_or(u64::MAX), "{name} nsub");
    assert_eq!(u64::from(fnv(&canon(t))), e["digest"].as_u64().unwrap_or(u64::MAX), "{name} digest");
    if let Some(recs) = e["records"].as_array() {
        for (i, (r, x)) in t.records.iter().zip(recs).enumerate() {
            assert_eq!(r.name, x["name"].as_str().unwrap_or("?"), "{name} record {i} name");
            let fs = x["f"].as_array().map(|a| a.as_slice()).unwrap_or(&[]);
            assert_eq!(r.f.len(), fs.len(), "{name} record {i} fields");
            for (f, g) in r.f.iter().zip(fs) {
                let ok = match (f, g[0].as_str().unwrap_or("")) {
                    (Field::Ptr(i), "p") => g[1].as_i64() == Some(*i),
                    (Field::Open(n), "o") => g[1].as_u64() == Some(*n as u64),
                    (Field::Close, "c") => true,
                    (Field::Num(x), "n") => same_num(&g[1], *x),
                    (Field::Str(s), "s") => g[1].as_str() == Some(s.as_str()),
                    (Field::Bool(b), "b") => g[1].as_bool() == Some(*b),
                    (Field::Vec3(v), "v") => (0..3).all(|k| same_num(&g[1][k], v[k])),
                    _ => false,
                };
                assert!(ok, "{name} record {i} field {f:?} vs {g}");
            }
        }
    }
}

#[test]
fn tokens_match_the_js() {
    let doc: Value = serde_json::from_str(ORACLE).unwrap_or(Value::Null);
    let bases = &doc["baseList"];
    let cases = doc["cases"].as_array().map(|a| a.as_slice()).unwrap_or(&[]);
    assert!(cases.len() > 150);
    for c in cases {
        let name = c["name"].as_str().unwrap_or("?");
        let kind = c["kind"].as_str().unwrap_or("");
        let (kind, data) = match c["base"].as_str() {
            Some(b) => (bases[b]["kind"].as_str().unwrap_or(""), bases[b]["data"].as_str().unwrap_or("")),
            None => (kind, c["data"].as_str().unwrap_or("")),
        };
        let mut bytes = if kind == "sab" { b64(data) } else { latin1_bytes(data) };
        if c["base"].is_string() {
            bytes = apply_ops(&bytes, &c["ops"]);
        }
        let t = if kind == "string" || kind == "text" { tokenize(Input::Text(data)) } else { tokenize(Input::Bytes(&bytes)) };
        check(name, &t, &c["expect"]);
    }
}

#[test]
fn small_helpers() {
    assert!(is_sab_head(b"ACIS BinaryFile and more"));
    assert!(is_sab_head(b"ASM BinaryFile4"));
    assert!(!is_sab_head(b"ACIS BinaryFil"));
    assert!(!is_sab_head(b"700 0 1 0\n8 CadCraft"));
    assert!(is_close(&Field::Close));
    assert!(!is_close(&Field::Open(0)));
    assert!(is_open(&Field::Open(3)));
}
