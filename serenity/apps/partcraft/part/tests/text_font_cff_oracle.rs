//! text-font-cff.js (0.17.0) against the JS: `node tests/oracle_js/text_font_cff.mjs <partcraft-0.17.0>/app > tests/data/text_font_cff_oracle.json`.
//! The fonts are built byte by byte by the oracle script (name-keyed and CID-keyed, every Type 2 operator, hostile charstrings, damaged
//! containers, byte flips and cuts); the expected values are what the JS reader answers on them.

use cc_part::text_font_cff::{CffError, CffFont, flatten_cubic, read_cff, sfnt_tables};
use serde_json::Value;

const DATA: &str = include_str!("data/text_font_cff_oracle.json");

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap_or(0)).collect()
}
fn num(v: &Value) -> f64 {
    match v {
        Value::String(t) if t == "NaN" => f64::NAN,
        Value::String(t) if t == "Inf" => f64::INFINITY,
        Value::String(t) if t == "-Inf" => f64::NEG_INFINITY,
        other => other.as_f64().unwrap_or(f64::NAN),
    }
}
fn close(a: f64, b: f64) -> bool {
    (a.is_nan() && b.is_nan()) || a == b || (a - b).abs() <= 1e-9 * (1.0 + a.abs().max(b.abs()))
}
fn threw(e: &CffError) -> &str {
    &e.code
}

/// What the oracle recorded for one font, compared with the Rust reader; every mismatch is pushed to `bad`.
fn compare(name: &str, bytes: &[u8], want: &Value, tols: &[f64], cps: &[u32], bad: &mut Vec<String>) {
    let font = match (read_cff(bytes), want.get("threw")) {
        (Err(e), Some(w)) => {
            if w.as_str() != Some(threw(&e)) {
                bad.push(format!("{name}: error {} want {w}", e.code));
            }
            return;
        }
        (Err(e), None) => return bad.push(format!("{name}: threw {} but the JS read it", e.what)),
        (Ok(_), Some(w)) => return bad.push(format!("{name}: read, the JS threw {w}")),
        (Ok(f), None) => f,
    };
    if want["upem"].as_u64() != Some(u64::from(font.units_per_em)) || want["ng"].as_u64() != u64::try_from(font.num_glyphs).ok() {
        bad.push(format!("{name}: upem / glyph count"));
    }
    for (i, cp) in cps.iter().enumerate() {
        if want["glyph"][i].as_u64() != Some(font.glyph(*cp)) {
            bad.push(format!("{name}: glyph({cp})"));
        }
    }
    for (i, g) in [0usize, 1, 2, 5, 9, 1000].iter().enumerate() {
        let w = &want["adv"][i];
        match (font.advance(*g), w.get("threw")) {
            (Ok(a), None) => {
                if w.as_u64() != Some(u64::from(a)) {
                    bad.push(format!("{name}: advance({g})"));
                }
            }
            (Err(_), Some(_)) => {}
            _ => bad.push(format!("{name}: advance({g}) threw / not")),
        }
    }
    for (i, tag) in ["head", "CFF ", "zzzz"].iter().enumerate() {
        if want["table"][i].as_u64() != font.table(tag).map(|t| t.len() as u64) {
            bad.push(format!("{name}: table {tag}"));
        }
    }
    let mut at = 0;
    for g in -1..=i64::try_from(font.num_glyphs).unwrap_or(0) {
        for tol in tols {
            let w = &want["contours"][at];
            at += 1;
            check_glyph(name, &font, g, *tol, w, bad);
        }
    }
}

fn check_glyph(name: &str, font: &CffFont, g: i64, tol: f64, w: &Value, bad: &mut Vec<String>) {
    let id = format!("{name} g{g} tol{tol}");
    if w["g"].as_i64() != Some(g) {
        return bad.push(format!("{id}: order"));
    }
    match (font.contours(g, tol), w.get("threw")) {
        (Err(e), Some(c)) => {
            if c.as_str() != Some(threw(&e)) {
                bad.push(format!("{id}: error {} want {c}", e.code));
            }
        }
        (Ok(c), None) => {
            if let Some(full) = w.get("c").and_then(Value::as_array) {
                let same = full.len() == c.len()
                    && full.iter().zip(&c).all(|(l, m)| {
                        let l = l.as_array().map_or(&[][..], Vec::as_slice);
                        l.len() == m.len() && l.iter().zip(m).all(|(p, q)| close(num(&p[0]), q[0]) && close(num(&p[1]), q[1]))
                    });
                if !same {
                    bad.push(format!("{id}: contours differ"));
                }
            } else {
                let (mut n, mut sx, mut sy) = (0u64, 0.0, 0.0);
                for l in &c {
                    for p in l {
                        n += 1;
                        sx += p[0];
                        sy += p[1];
                    }
                }
                let ok = w["k"].as_u64() == Some(c.len() as u64)
                    && w["n"].as_u64() == Some(n)
                    && close(num(&w["sx"]), sx)
                    && close(num(&w["sy"]), sy);
                if !ok {
                    bad.push(format!("{id}: summary {} {n} {sx} {sy}", c.len()));
                }
            }
        }
        (Err(e), None) => bad.push(format!("{id}: threw {} but the JS drew it", e.what)),
        (Ok(_), Some(c)) => bad.push(format!("{id}: drew, the JS threw {c}")),
    }
}

const CPS: [u32; 18] = [0, 32, 65, 66, 67, 68, 69, 70, 71, 72, 0xb4, 0xc1, 0x1f600, 0x1f601, 0x20, 0x21, 90, 0x10ffff];

#[test]
fn fonts_match_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let mut bad = Vec::new();
    let (mut read, mut refused) = (0, 0);
    for c in root["cases"].as_array().expect("cases") {
        let name = c["name"].as_str().unwrap_or("?");
        let opts = &c["opts"];
        let tols: Vec<f64> = opts.get("tols").and_then(Value::as_array).map_or(vec![1.0, 0.05], |a| a.iter().map(num).collect());
        let cps: Vec<u32> = opts
            .get("cps")
            .and_then(Value::as_array)
            .map_or(CPS.to_vec(), |a| a.iter().filter_map(|x| x.as_u64().and_then(|v| u32::try_from(v).ok())).collect());
        if c["want"].get("threw").is_some() {
            refused += 1;
        } else {
            read += 1;
        }
        compare(name, &unhex(c["font"].as_str().unwrap_or("")), &c["want"], &tols, &cps, &mut bad);
    }
    assert!(read >= 55 && refused >= 20, "{read} read, {refused} refused");
    assert!(bad.is_empty(), "{} mismatches, first: {:#?}", bad.len(), &bad[..bad.len().min(12)]);
}

#[test]
fn damaged_fonts_match_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let mut bad = Vec::new();
    let (mut ok, mut err) = (0, 0);
    for m in root["mutants"].as_array().expect("mutants") {
        let mut b = unhex(root["bases"][m["base"].as_str().unwrap_or("name")].as_str().unwrap_or(""));
        if let Some(cut) = m.get("cut").and_then(Value::as_u64) {
            b.truncate(usize::try_from(cut).unwrap_or(0));
        } else if let (Some(pos), Some(val)) = (m["pos"].as_u64(), m["val"].as_u64()) {
            if let Some(x) = b.get_mut(usize::try_from(pos).unwrap_or(usize::MAX)) {
                *x = u8::try_from(val).unwrap_or(0);
            }
        }
        let cps: &[u32] = if m.get("cut").is_some() { &[65] } else { &[65, 66] };
        let id = format!("{} {} {}", m["base"], m["pos"], m["cut"]);
        if m["want"].get("threw").is_some() {
            err += 1;
        } else {
            ok += 1;
        }
        compare(&id, &b, &m["want"], &[1.0], cps, &mut bad);
    }
    assert!(ok > 100 && err > 50, "{ok} read, {err} refused");
    assert!(bad.is_empty(), "{} mismatches, first: {:#?}", bad.len(), &bad[..bad.len().min(12)]);
}

#[test]
fn tables_and_flattening_match_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    for t in root["tables"].as_array().expect("tables") {
        let b = unhex(t["font"].as_str().unwrap_or(""));
        match (sfnt_tables(&b), t.get("threw")) {
            (Ok(got), None) => {
                let want = t["tables"].as_array().expect("rows");
                assert_eq!(got.len(), want.len());
                for r in want {
                    let key = r[0].as_str().unwrap_or("");
                    assert_eq!(
                        got.get(key).map(|(o, l)| (*o as u64, *l as u64)),
                        Some((r[1].as_u64().unwrap_or(0), r[2].as_u64().unwrap_or(0))),
                        "{key}"
                    );
                }
            }
            (Err(e), Some(w)) => assert_eq!(w.as_str(), Some(e.code.as_str())),
            (g, w) => panic!("{g:?} vs {w:?}"),
        }
    }
    for f in root["flats"].as_array().expect("flats") {
        let p: Vec<[f64; 2]> = (0..4).map(|i| [num(&f["p"][i][0]), num(&f["p"][i][1])]).collect();
        let mut out = Vec::new();
        flatten_cubic(p[0], p[1], p[2], p[3], num(&f["p"][4]), &mut out);
        let want = f["out"].as_array().expect("out");
        assert_eq!(out.len(), want.len(), "{}", f["p"]);
        for (q, w) in out.iter().zip(want) {
            assert!(close(num(&w[0]), q[0]) && close(num(&w[1]), q[1]), "{} {q:?} {w}", f["p"]);
        }
    }
}
