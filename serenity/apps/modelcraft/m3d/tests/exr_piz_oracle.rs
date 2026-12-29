//! JS-oracle test for `cc_m3d::exr_piz` (the decoding side of exr/piz.js of the 0.17.0 tree, run under Node): 17 shapes (1×1 to
//! 100×20, one to three planes, half and float widths; gradients, noise, constants, sparse and few-valued data) encoded by the JS
//! `pizEncode`, decoded again, and each block damaged 25 ways (cut at 0..half its length, one byte changed). The expected values are
//! Node output (`data/exr_piz_oracle.json`), made with
//!   JSAPP=<app folder of the 0.17.0 JS> node g_piz.mjs > tests/data/exr_piz_oracle.json
//! including the JS's exact error texts. A decoded plane is compared by its count, sum, FNV hash, first and last four words.

use cc_m3d::exr_piz::{PizPlaneMut, piz_decode};
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/exr_piz_oracle.json");

fn unb64(s: &str) -> Vec<u8> {
    let val = |c: u8| -> u32 {
        match c {
            b'A'..=b'Z' => (c - b'A') as u32,
            b'a'..=b'z' => (c - b'a') as u32 + 26,
            b'0'..=b'9' => (c - b'0') as u32 + 52,
            b'+' => 62,
            b'/' => 63,
            _ => 0,
        }
    };
    let mut out = Vec::new();
    let b: Vec<u8> = s.bytes().filter(|c| *c != b'=').collect();
    for ch in b.chunks(4) {
        let mut v = 0u32;
        for (i, c) in ch.iter().enumerate() {
            v |= val(*c) << (18 - 6 * i);
        }
        out.push((v >> 16) as u8);
        if ch.len() > 2 {
            out.push((v >> 8) as u8);
        }
        if ch.len() > 3 {
            out.push(v as u8);
        }
    }
    out
}

fn fnv(a: &[u16]) -> u64 {
    let mut h: u32 = 2166136261;
    for &x in a {
        h ^= (x & 255) as u32;
        h = h.wrapping_mul(16777619);
        h ^= (x >> 8) as u32;
        h = h.wrapping_mul(16777619);
    }
    h as u64
}

fn summary(bufs: &[Vec<u16>]) -> Value {
    Value::Array(
        bufs.iter()
            .map(|d| {
                json!({ "n": d.len(), "sum": d.iter().map(|x| *x as u64).sum::<u64>(), "fnv": fnv(d), "head": d.iter().take(4).collect::<Vec<_>>(),
                    "tail": d[d.len().saturating_sub(4)..].to_vec() })
            })
            .collect(),
    )
}

fn run(shape: &[(usize, usize, usize)], bytes: &[u8]) -> Value {
    let mut bufs: Vec<Vec<u16>> = shape.iter().map(|(nx, ny, w)| vec![0u16; nx * ny * w]).collect();
    let res = {
        let mut planes: Vec<PizPlaneMut> =
            bufs.iter_mut().zip(shape).map(|(d, (nx, ny, w))| PizPlaneMut { data: d, nx: *nx, ny: *ny, w: *w }).collect();
        piz_decode(bytes, &mut planes)
    };
    match res {
        Ok(()) => json!({ "ok": summary(&bufs) }),
        Err(e) => json!({ "err": e }),
    }
}

#[test]
fn piz_decodes_like_js() {
    let w: Value = serde_json::from_str(ORACLE).unwrap_or(Value::Null);
    let cases = w["cases"].as_array().cloned().unwrap_or_default();
    assert!(cases.len() >= 17);
    let mut bad: Vec<String> = Vec::new();
    let mut n_err = 0;
    for (n, c) in cases.iter().enumerate() {
        let shape: Vec<(usize, usize, usize)> = c["shape"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|s| {
                        (s[0].as_u64().unwrap_or(0) as usize, s[1].as_u64().unwrap_or(0) as usize, s[2].as_u64().unwrap_or(0) as usize)
                    })
                    .collect()
            })
            .unwrap_or_default();
        let Some(enc) = c["enc"].as_str() else { continue };
        let enc = unb64(enc);
        let got = run(&shape, &enc);
        let want = &c["r"];
        if got.get("ok") != want.get("ok") {
            bad.push(format!("case {n} ({}): {got} != {want}", c["kind"]));
        }
        for t in c["bad"].as_array().cloned().unwrap_or_default() {
            let b: Vec<u8> = if let Some(cut) = t["cut"].as_u64() {
                enc[..(cut as usize).min(enc.len())].to_vec()
            } else {
                let (at, val) = (t["at"].as_u64().unwrap_or(0) as usize, t["val"].as_u64().unwrap_or(0) as u8);
                enc.iter().enumerate().map(|(i, x)| if i == at { val } else { *x }).collect()
            };
            let got = run(&shape, &b);
            if got.get("err").is_some() {
                n_err += 1;
            }
            if got != t["r"] {
                bad.push(format!("case {n} ({}) damaged {t}: {got} != {}", c["kind"], t["r"]));
            }
        }
    }
    assert!(n_err >= 100, "only {n_err} damaged blocks were refused");
    assert!(bad.is_empty(), "{} differences:\n{}", bad.len(), bad.iter().take(10).cloned().collect::<Vec<_>>().join("\n"));
}
