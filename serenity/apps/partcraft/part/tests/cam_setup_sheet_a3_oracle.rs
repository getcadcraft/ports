//! `sheetData` and `sheetHtml` of cam-setup-sheet.js (0.17.0), the part-units helpers they use (`num`, `sentence`, `words`,
//! `markOf`, `isMm`, `isImperial`) and the i18n helpers `locale` / `isRtl`, against the JS run under node on programs the
//! unchanged `generateProgram` wrote and on hand-edited copies of them (`tests/cam_setup_sheet_a3_oracle.mjs`, data in
//! `tests/data/cam_setup_sheet_a3_oracle.json`). Numbers at 1e-9 (relative); a page is compared by length, FNV-1a-64 hash, the hash of its
//! style sheet and its text without the style sheet. An error case needs an error from the Rust (the message is the JS engine's).
//!   node tests/cam_setup_sheet_a3_oracle.mjs <app dir of PartCraft 0.17.0> tests/data/cam_setup_sheet_a3_oracle.json

use cc_part::cam_setup_sheet::{Picture, sheet_data, sheet_html};
use cc_part::drawing_units::{Units, read_units};
use cc_part::{i18n, jv, part_units as pu};
use serde_json::Value;

const DATA: &str = include_str!("data/cam_setup_sheet_a3_oracle.json");

fn close(a: &Value, b: &Value, path: &str, bad: &mut Vec<String>) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap_or(f64::NAN), y.as_f64().unwrap_or(f64::NAN));
            if x != y && (x - y).abs() > 1e-9 * 1.0_f64.max(x.abs()).max(y.abs()) {
                bad.push(format!("{path}: {x} != {y}"));
            }
        }
        (Value::Array(x), Value::Array(y)) => {
            if x.len() != y.len() {
                bad.push(format!("{path}: length {} != {}", x.len(), y.len()));
                return;
            }
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                close(p, q, &format!("{path}[{i}]"), bad);
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            let mut kx: Vec<&String> = x.keys().collect();
            let mut ky: Vec<&String> = y.keys().collect();
            kx.sort();
            ky.sort();
            if kx != ky {
                bad.push(format!("{path}: keys {kx:?} != {ky:?}"));
                return;
            }
            for (k, v) in x {
                if let Some(w) = y.get(k) {
                    close(v, w, &format!("{path}.{k}"), bad);
                }
            }
        }
        _ => {
            if a != b {
                bad.push(format!("{path}: {a} != {b}"));
            }
        }
    }
}

fn fnv(s: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.as_bytes() {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{h:x}")
}

fn dec_num(v: &Value) -> f64 {
    match v.as_str() {
        Some("$NaN") => f64::NAN,
        Some("$Inf") => f64::INFINITY,
        Some("$-Inf") => f64::NEG_INFINITY,
        _ => v.as_f64().unwrap_or(f64::NAN),
    }
}

fn units_of(v: &Value) -> Option<Units> {
    if v.is_null() { None } else { read_units(Some(v)) }
}

#[test]
fn setup_sheet_matches_js() {
    let cases: Vec<Value> = serde_json::from_str(DATA).unwrap_or_default();
    assert!(cases.len() > 400, "oracle data missing");
    let mut bad: Vec<String> = Vec::new();
    let mut counts = std::collections::BTreeMap::new();
    for (n, c) in cases.iter().enumerate() {
        let f = jv::s(c, "fn").to_string();
        let inp = &c["input"];
        let want = &c["out"];
        let tag = format!("{f}#{n} {}", inp.to_string().chars().take(70).collect::<String>());
        *counts.entry(f.clone()).or_insert(0usize) += 1;
        let mut b = Vec::new();
        match f.as_str() {
            "sheetData" => {
                let namer = |x: &Value| -> String {
                    let nm = if jv::truthy(x.get("name")) { format!("/{}", cc_part::js::str_of(x.get("name"))) } else { String::new() };
                    format!("N{}{}", cc_part::js::str_of(x.get("number")), nm)
                };
                let r = if inp["namer"].as_bool() == Some(true) {
                    sheet_data(&inp["study"], &inp["result"], &inp["opts"], Some(&namer))
                } else {
                    sheet_data(&inp["study"], &inp["result"], &inp["opts"], None)
                };
                if want.get("error").is_some() {
                    if r.is_ok() {
                        b.push(format!("{tag}: the JS failed ({}), the Rust did not", want["error"]));
                    }
                } else {
                    match r {
                        Ok(v) => close(&want["ok"], &jv::canon_marks(&jv::json_copy(&v)), &tag, &mut b),
                        Err(e) => b.push(format!("{tag}: Rust error {e}")),
                    }
                }
            }
            "sheetHtml" => {
                let pics: Vec<Picture> = jv::arr(inp.get("pictures"))
                    .iter()
                    .map(|p| Picture { src: jv::s(p, "src").to_string(), caption: jv::s(p, "caption").to_string() })
                    .collect();
                let h = sheet_html(&inp["data"], &pics);
                let w = &want["ok"];
                let (a, z) = (h.find("<style>").unwrap_or(0) + 7, h.find("</style>").unwrap_or(0));
                let css = &h[a..z];
                let stripped = format!("{}{}", &h[..a], &h[z..]);
                if w["len"].as_u64() != Some(h.encode_utf16().count() as u64) {
                    b.push(format!("{tag}: length {} != {}", w["len"], h.encode_utf16().count()));
                }
                if w["css"].as_str() != Some(fnv(css).as_str()) {
                    b.push(format!("{tag}: css differs"));
                }
                if w["text"].as_str() != Some(stripped.as_str()) {
                    let want_t = w["text"].as_str().unwrap_or("");
                    let k = want_t.bytes().zip(stripped.bytes()).position(|(x, y)| x != y).unwrap_or(want_t.len().min(stripped.len()));
                    let lo = k.saturating_sub(60);
                    b.push(format!(
                        "{tag}: text differs at {k}: want ...{} got ...{}",
                        want_t.get(lo..(k + 80).min(want_t.len())).unwrap_or(""),
                        stripped.get(lo..(k + 80).min(stripped.len())).unwrap_or("")
                    ));
                }
                if w["hash"].as_str() != Some(fnv(&h).as_str()) {
                    b.push(format!("{tag}: hash differs"));
                }
            }
            "num" => {
                let u = units_of(&inp["u"]);
                let got = pu::num(dec_num(&inp["v"]), jv::s(inp, "k"), u.as_ref(), inp["dp"].as_u64().unwrap_or(3) as usize);
                if want["ok"].as_str() != Some(got.as_str()) {
                    b.push(format!("{tag}: want {} got {got}", want["ok"]));
                }
            }
            "markOf" | "isMm" | "isImperial" => {
                let u = units_of(&inp["u"]);
                let got: Value = match f.as_str() {
                    "markOf" => pu::mark_of(u.as_ref()).into(),
                    "isMm" => pu::is_mm(u.as_ref()).into(),
                    _ => pu::is_imperial(u.as_ref()).into(),
                };
                if want["ok"] != got {
                    b.push(format!("{tag}: want {} got {got}", want["ok"]));
                }
            }
            "sentence" | "words" => {
                let u = units_of(&inp["u"]);
                let text = jv::s(inp, "text");
                let got = if f == "sentence" { pu::sentence(text, u.as_ref()) } else { pu::words(text, u.as_ref()) };
                if want["ok"].as_str() != Some(got.as_str()) {
                    b.push(format!("{tag}: want {} got {got}", want["ok"]));
                }
            }
            "isRtl" => {
                let got = i18n::is_rtl(jv::s(inp, "loc"));
                if want["ok"].as_bool() != Some(got) {
                    b.push(format!("{tag}: want {} got {got}", want["ok"]));
                }
            }
            "locale" => {
                if want["ok"].as_str() != Some(i18n::locale().as_str()) {
                    b.push(format!("{tag}: locale {}", want["ok"]));
                }
            }
            _ => b.push(format!("{tag}: unknown function")),
        }
        bad.extend(b);
    }
    assert!(bad.is_empty(), "{} differences, first: {:#?}", bad.len(), &bad[..bad.len().min(12)]);
    assert!(counts.len() >= 10, "all functions ran: {counts:?}");
}
