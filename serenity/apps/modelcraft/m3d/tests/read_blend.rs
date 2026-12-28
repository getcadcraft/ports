//! JS-oracle test for `cc_m3d::read_blend::read_blend` (and the `meshfmt_core` pieces it stands on) against
//! io/meshfmt/read-blend.js at modelcraft-0.17.0, run under Node. Expected values are the Node output in
//! `data/read_blend_oracle.json`, made with
//!   node --no-warnings oracle_blend.mjs > apps/modelcraft/m3d/tests/data/read_blend_oracle.json
//! The script writes 14 .blend files itself (legacy MPoly/MLoop, MFace, 4.x layers + poly offsets, 4 and 8 byte pointers, both
//! byte orders, the 17-byte header, world matrix or loc/rot/size, a mirror, a parent, non-mesh objects, 210 objects that merge,
//! no ENDB, modifiers), gzip and zstd wrapped copies, non-.blend inputs, and about 500 damaged copies (given as recipes:
//! cut, bytes set, bytes deleted). The expected result per case is the scene (a summary: counts, notes, info, geometry or its
//! hash) or the error's name, text and code.

use cc_m3d::read_blend::read_blend;
use serde_json::Value;

const ORACLE: &str = include_str!("data/read_blend_oracle.json");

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
fn close(a: f64, b: f64) -> bool {
    a == b || (a.is_nan() && b.is_nan()) || (a - b).abs() <= 1e-9 * (1.0 + b.abs())
}
fn hash_u32(it: impl Iterator<Item = u32>) -> u32 {
    let mut h = 0x811c9dc5u32;
    for x in it {
        h ^= x;
        h = h.wrapping_mul(0x01000193);
    }
    h
}
/// `num(a, lim)`: the array, or {n, sum, asum}
fn cmp_num(got: &[f64], want: &Value, what: &str) -> Result<(), String> {
    if let Some(w) = want.as_array() {
        if w.len() != got.len() || !w.iter().zip(got).all(|(w, g)| w.as_f64().is_none_or(|w| close(*g, w))) {
            return Err(format!("{what}: {got:?} vs {want}"));
        }
        return Ok(());
    }
    let sum: f64 = got.iter().sum();
    let asum: f64 = got.iter().map(|x| x.abs()).sum();
    let ok = want["n"].as_u64() == Some(got.len() as u64)
        && close(sum, want["sum"].as_f64().unwrap_or(f64::NAN))
        && close(asum, want["asum"].as_f64().unwrap_or(f64::NAN));
    if ok { Ok(()) } else { Err(format!("{what}: n={} sum={sum} vs {want}", got.len())) }
}
fn cmp_ints(got: &[i32], want: &Value, what: &str) -> Result<(), String> {
    if let Some(w) = want.as_array() {
        let g: Vec<Value> = got.iter().map(|x| Value::from(*x)).collect();
        if *w != g {
            return Err(format!("{what}: {got:?} vs {want}"));
        }
        return Ok(());
    }
    let h = hash_u32(got.iter().map(|x| *x as u32));
    if want["n"].as_u64() == Some(got.len() as u64) && want["fnv"].as_u64() == Some(u64::from(h)) {
        Ok(())
    } else {
        Err(format!("{what}: n={} fnv={h} vs {want}", got.len()))
    }
}
fn cmp_f32(got: &Option<Vec<f32>>, want: &Value, what: &str) -> Result<(), String> {
    match got {
        None => {
            if want.is_null() {
                Ok(())
            } else {
                Err(format!("{what}: none vs {want}"))
            }
        }
        Some(g) => {
            if let Some(w) = want.as_array() {
                let ok = w.len() == g.len() && w.iter().zip(g).all(|(w, g)| w.as_f64().is_none_or(|w| close(f64::from(*g), w)));
                return if ok { Ok(()) } else { Err(format!("{what}: {g:?} vs {want}")) };
            }
            let h = hash_u32(g.iter().map(|x| x.to_bits()));
            if want["n"].as_u64() == Some(g.len() as u64) && want["fnv"].as_u64() == Some(u64::from(h)) {
                Ok(())
            } else {
                Err(format!("{what}: n={} fnv={h} vs {want}", g.len()))
            }
        }
    }
}
fn check(z: &[u8], want: &Value) -> Result<(), String> {
    match read_blend(z) {
        Ok(s) => {
            if want["ok"] != true {
                return Err(format!("ok ({} meshes), JS threw {}", s.meshes.len(), want["kind"]));
            }
            let w = &want["S"];
            if w["format"] != s.format.as_str() || w["up"] != s.up.as_str() || w["unit"].as_f64() != s.unit {
                return Err(format!("header {} {} {:?} vs {w}", s.format, s.up, s.unit));
            }
            let info = Value::Object(s.info.clone());
            if w["info"] != info {
                return Err(format!("info {info} vs {}", w["info"]));
            }
            let wn = w["notes"].as_array().cloned().unwrap_or_default();
            let same =
                wn.len() == s.notes.len() && wn.iter().zip(&s.notes).all(|(w, (t, n))| w[0] == t.as_str() && w[1].as_f64() == Some(*n));
            if !same {
                return Err(format!("notes {:?} vs {}", s.notes, w["notes"]));
            }
            if !w["points"].is_null() || s.points.is_some() {
                return Err("points".into());
            }
            let ws = w["meshes"].as_array().cloned().unwrap_or_default();
            if ws.len() != s.meshes.len() {
                return Err(format!("{} meshes vs {}", s.meshes.len(), ws.len()));
            }
            for (i, (m, w)) in s.meshes.iter().zip(&ws).enumerate() {
                if w["name"] != m.name.as_str() || w["nv"].as_u64() != Some((m.p.len() / 3) as u64) {
                    return Err(format!("mesh {i}: {} {} vs {w}", m.name, m.p.len() / 3));
                }
                cmp_num(&m.p, &w["P"], &format!("mesh {i} P"))?;
                cmp_ints(&m.counts, &w["counts"], &format!("mesh {i} counts"))?;
                cmp_ints(&m.idx, &w["idx"], &format!("mesh {i} idx"))?;
                cmp_f32(&m.face_colors, &w["fc"], &format!("mesh {i} fc"))?;
                cmp_f32(&m.colors, &w["col"], &format!("mesh {i} col"))?;
            }
        }
        Err(e) => {
            if want["ok"] == true {
                return Err(format!("{e}, JS read it"));
            }
            let msg = if e.kind == "MeshFmtError" { Value::from(e.message.clone()) } else { Value::Null };
            let code = e.code.map_or(Value::Null, Value::from);
            let kind = if e.kind == "MeshFmtError" { "MeshFmtError" } else { e.kind };
            if want["kind"] != kind || want["msg"] != msg || want["code"] != code {
                return Err(format!("{e} (code {code}) vs {} {} {}", want["kind"], want["msg"], want["code"]));
            }
        }
    }
    Ok(())
}

#[test]
fn read_blend_matches_the_js_oracle() {
    let root: Value = serde_json::from_str(ORACLE).unwrap_or(Value::Null);
    let bases: Vec<Vec<u8>> =
        root["bases"].as_array().map(|a| a.iter().map(|b| b64(b["b"].as_str().unwrap_or(""))).collect()).unwrap_or_default();
    let cases = root["cases"].as_array().cloned().unwrap_or_default();
    assert!(cases.len() > 500, "{} cases", cases.len());
    let mut bad = Vec::new();
    let mut oks = 0;
    for (i, c) in cases.iter().enumerate() {
        let base = c["base"].as_u64().unwrap_or(0) as usize;
        let z = apply_ops(&bases[base], &c["ops"]);
        if c["out"]["ok"] == true {
            oks += 1;
        }
        if let Err(e) = check(&z, &c["out"]) {
            bad.push(format!("case {i} (base {}): {e}", root["bases"][base]["name"]));
        }
    }
    assert!(oks > 150, "{oks} files read");
    assert!(bad.is_empty(), "{} of {} cases differ; first: {:?}", bad.len(), cases.len(), &bad[..bad.len().min(6)]);
}
