//! JS-oracle test for `cc_m3d::fzstd` (io/meshfmt/fzstd.js at modelcraft-0.17.0, run under Node). Expected values are the
//! Node output in `data/fzstd_oracle.json`, made with
//!   node --no-warnings oracle_zstd.mjs > apps/modelcraft/m3d/tests/data/fzstd_oracle.json
//! The script compresses 30 inputs with Node's own zstd (text, random, runs, floats, mixes, up to 400 KB; levels 1 to 19;
//! with and without checksum, content size and a 1 KB window; several frames; skippable frames) and runs fzstd's
//! `decompress` on them, and on damaged copies (given as recipes: a cut, a byte set, bytes deleted). The expected result is
//! the output length and an FNV-1a hash of the bytes, or the error's name and `code`.

use cc_m3d::fzstd::decompress;
use serde_json::Value;

const ORACLE: &str = include_str!("data/fzstd_oracle.json");

fn b64(s: &str) -> Vec<u8> {
    cc_m3d::acis_dxf::b64_to_bytes(s)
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
            let at = (a[0].as_u64().unwrap_or(0) as usize).min(b.len());
            let n = (a[1].as_u64().unwrap_or(0) as usize).min(b.len() - at);
            b.drain(at..at + n);
        }
    }
    b
}
fn fnv(d: &[u8]) -> u32 {
    let mut h = 0u32;
    for x in d {
        h = (h ^ u32::from(*x)).wrapping_mul(0x01000193);
    }
    h
}
fn check(z: &[u8], want: &Value) -> Result<(), String> {
    match decompress(z) {
        Ok(d) => {
            if want["ok"] != true {
                return Err(format!("ok, JS threw {want}"));
            }
            if d.len() as u64 != want["len"].as_u64().unwrap_or(u64::MAX) || u64::from(fnv(&d)) != want["fnv"].as_u64().unwrap_or(u64::MAX)
            {
                return Err(format!("output differs: {} bytes hash {} vs {want}", d.len(), fnv(&d)));
            }
        }
        Err(e) => {
            if want["ok"] == true {
                return Err(format!("{e:?}, JS gave {want}"));
            }
            let code = e.code.map_or(Value::Null, Value::from);
            if want["kind"] != e.kind || want["code"] != code {
                return Err(format!("{e:?} vs {want}"));
            }
        }
    }
    Ok(())
}

#[test]
fn fzstd_matches_the_js_oracle() {
    let root: Value = serde_json::from_str(ORACLE).unwrap_or(Value::Null);
    let bases: Vec<Vec<u8>> =
        root["bases"].as_array().map(|a| a.iter().map(|b| b64(b["z"].as_str().unwrap_or(""))).collect()).unwrap_or_default();
    let mut bad = Vec::new();
    for (i, b) in root["bases"].as_array().map(|a| a.as_slice()).unwrap_or(&[]).iter().enumerate() {
        if let Err(e) = check(&bases[i], &b["full"]) {
            bad.push(format!("base {} {}: {e}", i, b["name"]));
        }
    }
    let cases = root["cases"].as_array().cloned().unwrap_or_default();
    assert!(cases.len() > 300, "{} cases", cases.len());
    let (mut ok, mut failed) = (0, 0);
    for (k, c) in cases.iter().enumerate() {
        let z = apply_ops(&bases[c["base"].as_u64().unwrap_or(0) as usize], &c["ops"]);
        if let Err(e) = check(&z, &c["out"]) {
            bad.push(format!("case {k} base {}: {e}", c["base"]));
        }
        if c["out"]["ok"] == true { ok += 1 } else { failed += 1 }
    }
    assert!(ok > 50 && failed > 100, "{ok} ok, {failed} damaged");
    let shown: Vec<_> = bad.iter().take(15).cloned().collect();
    assert!(bad.is_empty(), "{} differ:\n{}", bad.len(), shown.join("\n"));
}
