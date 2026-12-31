//! gif-write.js (0.17.0) against the JS (`tests/oracle_js/gif_write_oracle.mjs`, data in `tests/data/gif_write_oracle.json`): `gifDelays`,
//! `gifPalette` (the frames' own colours, median cut, transparent), `gifEncoder` (own delays, no loop block, transparent, errors) and
//! `gifBytes` on frames made by the same generator as the JS's; a file by its length, an FNV-1a of its bytes and its first and last 24 bytes.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic, clippy::cast_possible_truncation)]

use cc_m3d::gif_write::{GifEncoder, gif_bytes, gif_delays, gif_palette};
use serde_json::{Value, json};

fn frames(r: &Value) -> Vec<Vec<u8>> {
    let u = |k: &str| r[k].as_u64().unwrap_or(0) as u32;
    let (w, h, n, kinds) = (u("w"), u("h"), u("n"), r["kind"].as_str().unwrap());
    let seed = if r["seed"].as_u64().unwrap_or(0) == 0 { 1 } else { u("seed") };
    let k = if u("k") == 0 { 3 } else { u("k") };
    let mut s = seed;
    let mut next = move || {
        s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        s
    };
    let tab: Vec<[u32; 3]> = (0..k)
        .map(|_| {
            let a = next();
            [a >> 24, (a >> 16) & 255, (a >> 8) & 255]
        })
        .collect();
    let mut out = Vec::new();
    for f in 0..n {
        let mut b = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let i = ((y * w + x) * 4) as usize;
                let px: [u32; 4] = match kinds {
                    "flat" => {
                        let t = tab[(f % k) as usize];
                        [t[0], t[1], t[2], 255]
                    }
                    "gradient" => [255 * x / (w - 1).max(1), 255 * y / (h - 1).max(1), (f * 40) & 255, 255],
                    "noise" => {
                        let a = next();
                        [a >> 24, (a >> 16) & 255, (a >> 8) & 255, 255]
                    }
                    "noisea" => {
                        let a = next();
                        let c = next();
                        [a >> 24, (a >> 16) & 255, (a >> 8) & 255, c >> 24]
                    }
                    "few" => {
                        let t = tab[((next() >> 16) % k) as usize];
                        [t[0], t[1], t[2], 255]
                    }
                    "fewa" => {
                        let t = tab[((next() >> 16) % k) as usize];
                        let q = (next() >> 16) % 4;
                        [t[0], t[1], t[2], [0, 127, 128, 255][q as usize]]
                    }
                    "blocks" => [((x >> 3) * 37 + f * 11) & 255, ((y >> 3) * 53) & 255, ((x >> 3) * 17 + (y >> 3) * 29) & 255, 255],
                    "transparent" => [10, 20, 30, 0],
                    _ => [0, 0, 0, 255],
                };
                for j in 0..4 {
                    b[i + j] = px[j] as u8;
                }
            }
        }
        out.push(b);
    }
    out
}
fn fnv(u: &[u8]) -> u32 {
    let mut h: u32 = 0x811c_9dc5;
    for &b in u {
        h ^= u32::from(b);
        h = h.wrapping_mul(0x0100_0193);
    }
    h
}
fn hexs(u: &[u8]) -> String {
    u.iter().map(|b| format!("{b:02x}")).collect()
}
fn sum(u: &[u8]) -> Value {
    json!({ "len": u.len(), "fnv": fnv(u), "head": hexs(&u[..24.min(u.len())]), "tail": hexs(&u[u.len().saturating_sub(24)..]) })
}
fn num(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}

#[test]
fn gif_write_matches_the_js_under_node() {
    let data: Value = serde_json::from_str(include_str!("data/gif_write_oracle.json")).unwrap();
    let cases = data["cases"].as_array().unwrap();
    assert!(cases.len() >= 70);
    let mut bad: Vec<String> = Vec::new();
    for c in cases {
        let name = c["name"].as_str().unwrap();
        let got: Value = match c["api"].as_str().unwrap() {
            "delays" => json!(gif_delays(c["n"].as_u64().unwrap() as usize, num(&c["ms"]))),
            "palette" => {
                let fr = frames(&c["recipe"]);
                let refs: Vec<&[u8]> = fr.iter().map(Vec::as_slice).collect();
                json!(gif_palette(&refs, c["transparent"].as_bool().unwrap()))
            }
            "bytes" => {
                let fr = frames(&c["recipe"]);
                let refs: Vec<&[u8]> = fr.iter().map(Vec::as_slice).collect();
                let r = &c["recipe"];
                match gif_bytes(&refs, num(&r["w"]), num(&r["h"]), num(&c["ms"]), Some(num(&c["loop"]))) {
                    Ok(b) => sum(&b),
                    Err(e) => json!({ "error": e }),
                }
            }
            _ => {
                let fr = frames(&c["recipe"]);
                let o = &c["opts"];
                let r = &c["recipe"];
                let transparent = o["transparent"].as_bool().unwrap_or(false);
                let palette: Vec<[u8; 3]> = match o.get("palette") {
                    Some(p) => p
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|e| [e[0].as_u64().unwrap() as u8, e[1].as_u64().unwrap() as u8, e[2].as_u64().unwrap() as u8])
                        .collect(),
                    None => {
                        let refs: Vec<&[u8]> = fr.iter().map(Vec::as_slice).collect();
                        gif_palette(&refs, transparent)
                    }
                };
                let lp = match o.get("loop") {
                    Some(Value::Null) => None,
                    Some(v) => Some(num(v)),
                    None => Some(0.0),
                };
                let w = o.get("w").map_or(num(&r["w"]), num);
                let h = o.get("h").map_or(num(&r["h"]), num);
                let delay = o.get("delayMs").map_or(100.0, |v| if v.is_null() { f64::NAN } else { num(v) });
                let own = c["own"].as_array();
                let res = GifEncoder::new(w, h, &palette, delay, lp, transparent).and_then(|mut e| {
                    for (i, f) in fr.iter().enumerate() {
                        let ms = own.and_then(|a| a.get(i)).and_then(Value::as_f64);
                        e.add(f, ms)?;
                    }
                    Ok(e.finish())
                });
                match res {
                    Ok(b) => {
                        let mut s = sum(&b);
                        s["palette"] = json!(palette.len());
                        s
                    }
                    Err(e) => json!({ "error": e }),
                }
            }
        };
        let want = &c["out"];
        // a NaN delay is JSON null on the JS side
        let ok = if c["api"] == "delays" {
            let (g, w) = (got.as_array().unwrap(), want.as_array().unwrap());
            g.len() == w.len() && g.iter().zip(w).all(|(a, b)| a.as_f64() == b.as_f64() || (a.is_null() && b.is_null()))
        } else {
            &got == want
        };
        if !ok {
            bad.push(format!("{name}: got {got} want {want}"));
        }
    }
    assert!(bad.is_empty(), "{} differences, first:\n{}", bad.len(), bad.iter().take(8).cloned().collect::<Vec<_>>().join("\n"));
}
